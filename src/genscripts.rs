//! Tasks > Generate Scripts...: the SSMS wizard (Introduction, Choose Objects,
//! Set Scripting Options with Advanced, Summary, Save Scripts).

use eframe::egui::{self, RichText};

use crate::app::{Dest, ObjType, ScriptKind, ScriptObj};
use crate::db::Table;
use crate::format::{lit, qi};
use crate::props::{self, Prop};
use crate::scripting::{self, DataMode, DropCreate, Options};
use crate::security::Step as SStep;
use crate::tasks::{Out, TaskForm};

pub fn load_sql(db: &str) -> String {
    format!(
        "EXEC {}.sys.sp_executesql {};",
        qi(db),
        lit("SELECT s.name AS schema_name, o.name, RTRIM(o.type) AS type FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id \
             WHERE o.is_ms_shipped = 0 AND o.type IN ('U', 'V', 'P', 'FN', 'IF', 'TF') ORDER BY s.name, o.name;\n\
             SELECT name FROM sys.schemas WHERE schema_id BETWEEN 5 AND 16383 ORDER BY name;\n\
             SELECT name, type FROM sys.database_principals WHERE principal_id > 4 AND is_fixed_role = 0 AND type IN ('S', 'U', 'G', 'R') \
             AND name NOT LIKE '##%' ORDER BY name;")
    )
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum GenKind {
    Schema,
    User,
    Role,
    Table,
    Function,
    View,
    Procedure,
}

impl GenKind {
    const ALL: [GenKind; 7] = [GenKind::Table, GenKind::View, GenKind::Procedure, GenKind::Function, GenKind::Schema, GenKind::User, GenKind::Role];

    fn folder(self) -> &'static str {
        match self {
            GenKind::Schema => "Schemas",
            GenKind::User => "Users",
            GenKind::Role => "Database Roles",
            GenKind::Table => "Tables",
            GenKind::Function => "User-Defined Functions",
            GenKind::View => "Views",
            GenKind::Procedure => "Stored Procedures",
        }
    }

    fn file_word(self) -> &'static str {
        match self {
            GenKind::Schema => "Schema",
            GenKind::User => "User",
            GenKind::Role => "Role",
            GenKind::Table => "Table",
            GenKind::Function => "UserDefinedFunction",
            GenKind::View => "View",
            GenKind::Procedure => "StoredProcedure",
        }
    }
}

struct Item {
    kind: GenKind,
    schema: String,
    name: String,
    selected: bool,
}

impl Item {
    fn label(&self) -> String {
        if self.schema.is_empty() { self.name.clone() } else { format!("{}.{}", self.schema, self.name) }
    }
}

/// One object's pieces, gathered as its answers arrive.
#[derive(Default, Clone)]
struct Piece {
    drop: String,
    create: String,
    data: String,
    fks: String,
}

pub struct GenForm {
    db: String,
    page: usize,
    entire: bool,
    items: Vec<Item>,
    output: u8,
    one_per_object: bool,
    path: String,
    unicode: bool,
    overwrite: bool,
    advanced: Option<Vec<Prop>>,
    opts: Vec<Prop>,
    sel: usize,
    // Generation.
    queue: Vec<usize>,
    pieces: Vec<Piece>,
    log: Vec<(String, String)>,
    running: bool,
    finished: bool,
    tables: Vec<Table>,
}

fn default_path(db: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    format!("{home}/Documents/{db}.sql")
}

fn advanced_props(entire: bool) -> Vec<Prop> {
    let o = Options::wizard(entire);
    let tfp = |cat: &'static str, name: &'static str, on: bool| Prop::flag(cat, name, on, "x");
    vec![
        tfp("General", "ANSI Padding", o.ansi_padding),
        Prop::ro("General", "Append to File", "False"),
        tfp("General", "Check for object existence", o.check_exists),
        tfp("General", "Continue scripting on Error", false),
        Prop::ro("General", "Convert UDDTs to Base Types", "False"),
        Prop::ro("General", "Generate Script for Dependent Objects", "False"),
        tfp("General", "Include Descriptive Headers", o.headers),
        Prop::ro("General", "Include unsupported statements", "False"),
        tfp("General", "Schema qualify object names.", o.schema_qualify),
        Prop::ro("General", "Script Bindings", "False"),
        tfp("General", "Script Collation", o.collation),
        tfp("General", "Script Defaults", o.defaults),
        Prop::choice("General", "Script DROP and CREATE", &DropCreate::ALL.map(|d| (d.label(), d.label())), o.drop_create.label(), "x"),
        tfp("General", "Script Extended Properties", o.extended_properties),
        Prop::choice(
            "General",
            "Script for Server Version",
            &[("SQL Server 2016", "13"), ("SQL Server 2017", "14"), ("SQL Server 2019", "15"), ("SQL Server 2022", "16"), ("SQL Server 2025", "17")],
            "16",
            "x",
        ),
        Prop::ro("General", "Script for the database engine type", "Stand-alone instance"),
        tfp("General", "Script Logins", o.logins),
        tfp("General", "Script Object-Level Permissions", o.permissions),
        Prop::ro("General", "Script Owner", "False"),
        Prop::ro("General", "Script Statistics", "Do not script statistics"),
        tfp("General", "Script USE DATABASE", o.use_database),
        Prop::choice("General", "Types of data to script", &DataMode::ALL.map(|d| (d.label(), d.label())), o.data.label(), "x"),
        Prop::ro("Table/View Options", "Script Change Tracking", "False"),
        tfp("Table/View Options", "Script Check Constraints", o.check_constraints),
        tfp("Table/View Options", "Script Data Compression Options", o.data_compression),
        tfp("Table/View Options", "Script Foreign Keys", o.foreign_keys),
        Prop::ro("Table/View Options", "Script Full-Text Indexes", "False"),
        tfp("Table/View Options", "Script Indexes", o.indexes),
        tfp("Table/View Options", "Script Primary Keys", o.primary_keys),
        tfp("Table/View Options", "Script Triggers", o.triggers),
        tfp("Table/View Options", "Script Unique Keys", o.unique_keys),
    ]
}

fn to_options(props: &[Prop]) -> (Options, bool) {
    let get = |name: &str| props.iter().find(|p| p.name == name).map(|p| p.value.clone()).unwrap_or_default();
    let on = |name: &str| get(name) == "True";
    let o = Options {
        use_database: on("Script USE DATABASE"),
        headers: on("Include Descriptive Headers"),
        check_exists: on("Check for object existence"),
        indexes: on("Script Indexes"),
        triggers: on("Script Triggers"),
        extended_properties: on("Script Extended Properties"),
        primary_keys: on("Script Primary Keys"),
        unique_keys: on("Script Unique Keys"),
        foreign_keys: on("Script Foreign Keys"),
        check_constraints: on("Script Check Constraints"),
        defaults: on("Script Defaults"),
        permissions: on("Script Object-Level Permissions"),
        collation: on("Script Collation"),
        schema_qualify: on("Schema qualify object names."),
        data: DataMode::ALL.into_iter().find(|d| d.label() == get("Types of data to script")).unwrap_or(DataMode::SchemaOnly),
        drop_create: DropCreate::ALL.into_iter().find(|d| d.label() == get("Script DROP and CREATE")).unwrap_or(DropCreate::Create),
        logins: on("Script Logins"),
        ansi_padding: on("ANSI Padding"),
        data_compression: on("Script Data Compression Options"),
        target_version: props
            .iter()
            .find(|p| p.name == "Script for Server Version")
            .map(|p| p.sql_value().parse().unwrap_or(16))
            .unwrap_or(16),
    };
    (o, on("Continue scripting on Error"))
}

impl GenForm {
    pub fn new(db: String, tables: &[Table]) -> Self {
        let objs = tables.first().cloned().unwrap_or_default();
        let schemas = tables.get(1).cloned().unwrap_or_default();
        let princ = tables.get(2).cloned().unwrap_or_default();
        let mut items = Vec::new();
        for r in 0..objs.rows.len() {
            let kind = match objs.get(r, "type") {
                "U" => GenKind::Table,
                "V" => GenKind::View,
                "P" => GenKind::Procedure,
                _ => GenKind::Function,
            };
            items.push(Item { kind, schema: objs.get(r, "schema_name").into(), name: objs.get(r, "name").into(), selected: false });
        }
        for r in 0..schemas.rows.len() {
            items.push(Item { kind: GenKind::Schema, schema: String::new(), name: schemas.get(r, "name").into(), selected: false });
        }
        for r in 0..princ.rows.len() {
            let kind = if princ.get(r, "type") == "R" { GenKind::Role } else { GenKind::User };
            items.push(Item { kind, schema: String::new(), name: princ.get(r, "name").into(), selected: false });
        }
        Self {
            path: default_path(&db),
            db,
            page: 0,
            entire: true,
            items,
            output: 0,
            one_per_object: false,
            unicode: true,
            overwrite: true,
            advanced: None,
            opts: advanced_props(true),
            sel: 0,
            queue: Vec::new(),
            pieces: Vec::new(),
            log: Vec::new(),
            running: false,
            finished: false,
            tables: Vec::new(),
        }
    }

    fn obj(&self, i: usize) -> ScriptObj {
        let it = &self.items[i];
        let db = self.db.clone();
        let o = |what| ScriptObj::Object { db: db.clone(), schema: it.schema.clone(), name: it.name.clone(), what };
        match it.kind {
            GenKind::Schema => ScriptObj::Schema { db, name: it.name.clone() },
            GenKind::User => ScriptObj::User { db, name: it.name.clone() },
            GenKind::Role => ScriptObj::DbRole { db, name: it.name.clone() },
            GenKind::Table => o(ObjType::Table),
            GenKind::View => o(ObjType::View),
            GenKind::Procedure => o(ObjType::Procedure),
            GenKind::Function => o(ObjType::Function),
        }
    }

    fn chosen(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.items.len()).filter(|&i| self.entire || self.items[i].selected).collect();
        v.sort_by_key(|&i| self.items[i].kind);
        v
    }

    fn start(&mut self, out: &mut Out) {
        self.queue = self.chosen();
        self.pieces = vec![Piece::default(); self.queue.len()];
        self.log = vec![(format!("Getting the list of objects from '{}'.", self.db), "Success".into())];
        self.running = true;
        self.finished = false;
        self.page = 4;
        self.request(0, 0, out);
    }

    fn request(&mut self, pos: usize, phase: u32, out: &mut Out) {
        let Some(&i) = self.queue.get(pos) else {
            self.finish(out);
            return;
        };
        let (o, _) = to_options(&self.opts);
        let obj = self.obj(i);
        if phase == 0 {
            self.log.push((format!("Preparing {}", self.items[i].label()), String::new()));
            let kind = ScriptKind::Create;
            match scripting::fetch_sql(&obj, kind) {
                Some(sql) => out.fetch = Some(((pos as u32) << 1, sql)),
                None => self.fetched((pos as u32) << 1, Ok(Vec::new()), out),
            }
        } else {
            let wants_data = o.data != DataMode::SchemaOnly && self.items[i].kind == GenKind::Table;
            let sql = if wants_data { self.tables.get(1).and_then(|cols| scripting::data_select_sql(&self.items[i].schema, &self.items[i].name, cols)) } else { None };
            match sql {
                Some(sql) => out.fetch = Some((((pos as u32) << 1) | 1, format!("EXEC {}.sys.sp_executesql {};", qi(&self.db), lit(&sql)))),
                None => self.request(pos + 1, 0, out),
            }
        }
    }

    fn render(&mut self, pos: usize, tables: &[Table]) -> Result<(), String> {
        let i = self.queue[pos];
        let (o, _) = to_options(&self.opts);
        let local = Options { use_database: false, ..o.clone() };
        let obj = self.obj(i);
        let schema_part = o.data != DataMode::DataOnly;
        let mut p = Piece::default();
        if schema_part && matches!(o.drop_create, DropCreate::Drop | DropCreate::DropAndCreate) {
            p.drop = scripting::render(&obj, ScriptKind::Drop, tables, &local)?;
        }
        if schema_part && o.drop_create != DropCreate::Drop {
            if self.items[i].kind == GenKind::Table {
                let no_fk = Options { foreign_keys: false, ..local.clone() };
                p.create = scripting::render(&obj, ScriptKind::Create, tables, &no_fk)?;
                if o.check_exists {
                    p.create = guard_table(&self.items[i].schema, &self.items[i].name, &p.create);
                }
                if o.foreign_keys {
                    p.fks = scripting::foreign_keys_script(&format!("{}.{}", qi(&self.items[i].schema), qi(&self.items[i].name)), tables);
                }
            } else {
                p.create = scripting::render(&obj, ScriptKind::Create, tables, &local)?;
            }
        }
        self.pieces[pos] = p;
        Ok(())
    }

    fn finish(&mut self, out: &mut Out) {
        self.running = false;
        self.finished = true;
        let (o, _) = to_options(&self.opts);
        let head = if o.use_database { format!("USE {}\nGO\n", qi(&self.db)) } else { String::new() };
        let mut drops = String::new();
        for p in self.pieces.iter().rev() {
            drops.push_str(&p.drop);
            if !p.drop.is_empty() {
                drops.push('\n');
            }
        }
        let join = |f: &dyn Fn(&Piece) -> &str| self.pieces.iter().map(|p| f(p).to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        let creates = join(&|p| &p.create);
        let data = join(&|p| &p.data);
        let fks = join(&|p| &p.fks);
        let mut script = head.clone();
        for part in [drops, creates, data, fks] {
            if !part.trim().is_empty() {
                script.push_str(&part);
                if !script.ends_with('\n') {
                    script.push('\n');
                }
            }
        }
        let action = match self.output {
            0 => {
                let res = if self.one_per_object { self.write_per_object(&head) } else { self.write_file(&self.path, &script) };
                ("Save to file".to_string(), res.map(|_| "Success".to_string()).unwrap_or_else(|e| format!("Error: {e}")))
            }
            1 => {
                out.deliver = Some((script, Dest::Clipboard, false));
                ("Save to clipboard".to_string(), "Success".to_string())
            }
            _ => {
                out.deliver = Some((script, Dest::Window, false));
                ("Open in new query window".to_string(), "Success".to_string())
            }
        };
        self.log.push(action);
    }

    fn write_file(&self, path: &str, text: &str) -> Result<(), String> {
        let path = std::path::Path::new(path.trim());
        if path.exists() && !self.overwrite {
            return Err(format!("{} already exists.", path.display()));
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let bytes: Vec<u8> = if self.unicode {
            // SSMS writes Unicode text as UTF-16 LE with a byte order mark.
            let mut b = vec![0xFF, 0xFE];
            for u in text.encode_utf16() {
                b.extend_from_slice(&u.to_le_bytes());
            }
            b
        } else {
            text.as_bytes().to_vec()
        };
        std::fs::write(path, bytes).map_err(|e| e.to_string())
    }

    fn write_per_object(&self, head: &str) -> Result<(), String> {
        let dir = std::path::Path::new(self.path.trim());
        let dir = if dir.extension().is_some() { dir.parent().unwrap_or(dir) } else { dir };
        for (pos, &i) in self.queue.iter().enumerate() {
            let it = &self.items[i];
            let p = &self.pieces[pos];
            let name = if it.schema.is_empty() { format!("{}.{}.sql", it.name, it.kind.file_word()) } else { format!("{}.{}.{}.sql", it.schema, it.name, it.kind.file_word()) };
            let text = format!("{head}{}{}{}{}", p.drop, p.create, p.data, p.fks);
            self.write_file(&dir.join(name).to_string_lossy(), &text)?;
        }
        Ok(())
    }
}

/// `IF NOT EXISTS (...) BEGIN CREATE TABLE ... END` for "Check for object existence".
fn guard_table(schema: &str, name: &str, create: &str) -> String {
    let full = format!("{}.{}", qi(schema), qi(name));
    let Some(at) = create.find("CREATE TABLE") else { return create.to_string() };
    let end = create[at..].find("\nGO").map(|e| at + e).unwrap_or(create.len());
    format!(
        "{}IF NOT EXISTS (SELECT * FROM sys.objects WHERE object_id = OBJECT_ID({}) AND type in (N'U'))\nBEGIN\n{}\nEND{}",
        &create[..at],
        lit(&full),
        &create[at..end],
        &create[end..]
    )
}

impl TaskForm for GenForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["Introduction", "Choose Objects", "Set Scripting Options", "Summary", "Save Scripts"]
    }

    fn wizard(&self) -> bool {
        true
    }

    fn wizard_page(&self) -> usize {
        self.page
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        Ok(Vec::new())
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, out: &mut Out) {
        if page == usize::MAX {
            self.buttons(ui, out);
            return;
        }
        if let Some(adv) = self.advanced.as_mut() {
            ui.heading("Advanced Scripting Options");
            ui.label("Choose how objects should be scripted.");
            props::grid_ui(ui, "gen_adv", adv, &mut self.sel);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked()
                    && let Some(a) = self.advanced.take()
                {
                    self.opts = a;
                }
                if ui.button("Cancel").clicked() {
                    self.advanced = None;
                }
            });
            return;
        }
        match self.page {
            0 => {
                ui.heading("Introduction");
                ui.add_space(8.0);
                ui.label("This wizard generates scripts for the objects in a database.");
                ui.add_space(6.0);
                ui.label("The process has these steps:");
                for s in ["Select database objects.", "Specify scripting or publishing options.", "Review your selections.", "Generate scripts and save or publish them."] {
                    ui.label(format!("    •  {s}"));
                }
            }
            1 => {
                ui.heading("Choose Objects");
                ui.label("Select the database objects to script.");
                ui.add_space(6.0);
                ui.radio_value(&mut self.entire, true, "Script entire database and all database objects");
                ui.radio_value(&mut self.entire, false, "Select specific database objects");
                ui.add_enabled_ui(!self.entire, |ui| {
                    egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(4.0).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("gen_tree").max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                            for k in GenKind::ALL {
                                let idx: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].kind == k).collect();
                                if idx.is_empty() {
                                    continue;
                                }
                                let all = idx.iter().all(|&i| self.items[i].selected);
                                ui.horizontal(|ui| {
                                    let mut a = all;
                                    if ui.checkbox(&mut a, "").changed() {
                                        for &i in &idx {
                                            self.items[i].selected = a;
                                        }
                                    }
                                    egui::CollapsingHeader::new(k.folder()).id_salt(("gen_k", k as u8)).show(ui, |ui| {
                                        for &i in &idx {
                                            let label = self.items[i].label();
                                            ui.checkbox(&mut self.items[i].selected, label);
                                        }
                                    });
                                });
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Select All").clicked() {
                            self.items.iter_mut().for_each(|i| i.selected = true);
                        }
                        if ui.button("Deselect All").clicked() {
                            self.items.iter_mut().for_each(|i| i.selected = false);
                        }
                    });
                });
            }
            2 => {
                ui.heading("Set Scripting Options");
                ui.label("Specify how scripts should be saved or published.");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Output Type");
                    let _ = ui.radio(true, "Save scripts to a specific location");
                    ui.add_enabled(false, egui::RadioButton::new(false, "Publish to Web service"));
                });
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Advanced").clicked() {
                            self.advanced = Some(self.opts.clone());
                        }
                    });
                });
                ui.radio_value(&mut self.output, 0, "Save as script file");
                ui.add_enabled_ui(self.output == 0, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.radio_value(&mut self.one_per_object, false, "Single script file");
                        ui.radio_value(&mut self.one_per_object, true, "One script file per object");
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.label(if self.one_per_object { "Directory name:" } else { "File name:" });
                        ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(420.0));
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.checkbox(&mut self.overwrite, "Overwrite existing file");
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.label("Save as:");
                        ui.radio_value(&mut self.unicode, true, "Unicode text");
                        ui.radio_value(&mut self.unicode, false, "ANSI text");
                    });
                });
                ui.radio_value(&mut self.output, 1, "Save to Clipboard");
                ui.radio_value(&mut self.output, 2, "Open in new query window");
            }
            3 => {
                ui.heading("Summary");
                ui.label("Review your selections.");
                ui.add_space(6.0);
                egui::CollapsingHeader::new("Source").default_open(true).show(ui, |ui| {
                    ui.label(format!("Database: {}", self.db));
                });
                egui::CollapsingHeader::new("Target").default_open(true).show(ui, |ui| {
                    ui.label(match self.output {
                        0 if self.one_per_object => format!("Directory: {}", self.path),
                        0 => format!("File name: {}", self.path),
                        1 => "Clipboard".into(),
                        _ => "New query window".into(),
                    });
                });
                egui::CollapsingHeader::new("Options").default_open(false).show(ui, |ui| {
                    for p in &self.opts {
                        ui.label(format!("{}: {}", p.name, p.value));
                    }
                });
                egui::CollapsingHeader::new("Objects").default_open(true).show(ui, |ui| {
                    if self.entire {
                        ui.label("Script entire database and all database objects");
                    } else {
                        for i in self.chosen() {
                            ui.label(format!("{}: {}", self.items[i].kind.folder(), self.items[i].label()));
                        }
                    }
                });
            }
            _ => {
                ui.heading("Save Scripts");
                ui.label(if self.running { "Saving scripts..." } else { "Saving or publishing scripts." });
                ui.add_space(6.0);
                egui::Grid::new("gen_log").num_columns(2).striped(true).spacing([30.0, 3.0]).show(ui, |ui| {
                    ui.strong("Action");
                    ui.strong("Result");
                    ui.end_row();
                    for (a, r) in &self.log {
                        ui.label(a);
                        let text = if r.is_empty() && self.running { RichText::new("In progress") } else if r.starts_with("Error") { RichText::new(r).color(props::RED) } else { RichText::new(r) };
                        ui.label(text);
                        ui.end_row();
                    }
                });
            }
        }
    }

    fn fetched(&mut self, n: u32, r: Result<Vec<Table>, String>, out: &mut Out) {
        let pos = (n >> 1) as usize;
        let phase = n & 1;
        let (_, keep_going) = to_options(&self.opts);
        let fail = |s: &mut Self, e: String, out: &mut Out| {
            if let Some(l) = s.log.last_mut() {
                l.1 = format!("Error: {e}");
            }
            if keep_going {
                s.request(pos + 1, 0, out);
            } else {
                s.running = false;
                s.finished = true;
            }
        };
        match r {
            Err(e) => fail(self, e, out),
            Ok(tables) if phase == 0 => match self.render(pos, &tables) {
                Ok(()) => {
                    if let Some(l) = self.log.last_mut() {
                        l.1 = "Success".into();
                    }
                    self.tables = tables;
                    self.request(pos, 1, out);
                }
                Err(e) => fail(self, e, out),
            },
            Ok(tables) => {
                let rows = tables.first().cloned().unwrap_or_default();
                let i = self.queue[pos];
                let full = format!("{}.{}", qi(&self.items[i].schema), qi(&self.items[i].name));
                let identity = self.tables.get(1).is_some_and(|c| (0..c.rows.len()).any(|r| c.get(r, "is_identity") == "1"));
                let mut s = String::new();
                if !rows.rows.is_empty() {
                    if identity {
                        s.push_str(&format!("SET IDENTITY_INSERT {full} ON \nGO\n"));
                    }
                    for r in 0..rows.rows.len() {
                        s.push_str(rows.get(r, "stmt"));
                        s.push_str("\nGO\n");
                    }
                    if identity {
                        s.push_str(&format!("SET IDENTITY_INSERT {full} OFF\nGO\n"));
                    }
                }
                self.pieces[pos].data = s;
                self.request(pos + 1, 0, out);
            }
        }
    }
}

impl GenForm {
    fn buttons(&mut self, ui: &mut egui::Ui, out: &mut Out) {
        if self.advanced.is_some() {
            return;
        }
        let last = self.page == 4;
        if last {
            if ui.add_enabled(!self.running, egui::Button::new("Finish").min_size(egui::vec2(80.0, 24.0))).clicked() {
                out.close = true;
            }
            return;
        }
        let can_next = !(self.page == 1 && !self.entire && !self.items.iter().any(|i| i.selected));
        if ui.add_enabled(self.page >= 2 && can_next, egui::Button::new("Finish").min_size(egui::vec2(80.0, 24.0))).clicked() {
            self.start(out);
            return;
        }
        if ui.add_enabled(can_next, egui::Button::new("Next >").min_size(egui::vec2(80.0, 24.0))).clicked() {
            if self.page == 1 {
                self.opts = advanced_props(self.entire);
            }
            if self.page == 3 {
                self.start(out);
            } else {
                self.page += 1;
            }
        }
        if ui.add_enabled(self.page > 0, egui::Button::new("< Previous").min_size(egui::vec2(80.0, 24.0))).clicked() {
            self.page -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_wraps_create_table() {
        let s = guard_table("dbo", "T", "SET ANSI_NULLS ON\nGO\nCREATE TABLE [dbo].[T](\n\t[a] [int] NULL\n) ON [PRIMARY]\nGO\n");
        assert_eq!(
            s,
            "SET ANSI_NULLS ON\nGO\nIF NOT EXISTS (SELECT * FROM sys.objects WHERE object_id = OBJECT_ID(N'[dbo].[T]') AND type in (N'U'))\nBEGIN\nCREATE TABLE [dbo].[T](\n\t[a] [int] NULL\n) ON [PRIMARY]\nEND\nGO\n"
        );
    }

    #[test]
    fn options_round_trip() {
        let (o, keep) = to_options(&advanced_props(true));
        assert!(o.indexes && !o.headers && !keep);
        assert_eq!(o.data, DataMode::SchemaOnly);
        assert_eq!(o.target_version, 16);
    }
}
