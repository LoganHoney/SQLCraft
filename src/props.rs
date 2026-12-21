//! Building blocks of the SSMS properties dialogs: the categorised property
//! grid (Database Properties > Options, Server Properties > Advanced), the
//! label/field form used on other pages, and the Permissions page.

use eframe::egui::{self, Color32, RichText};

use crate::db::Table;
use crate::format::{lit, qi};
use crate::security::Step;

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    ReadOnly,
    Bool,
    /// (shown, SQL) pairs.
    Choice(Vec<(String, String)>),
    Int { min: i64, max: i64 },
    /// A bit mask shown as check boxes: (label, bit).
    Flags(Vec<(&'static str, u32)>),
}

/// One row of a property grid or form.
#[derive(Clone, Debug)]
pub struct Prop {
    pub cat: &'static str,
    pub name: &'static str,
    pub edit: Edit,
    /// What is shown: "True"/"False", a choice's text, digits.
    pub value: String,
    pub original: String,
    /// The statement that sets it: `{v}` is the value in SQL, `{db}` the quoted database.
    /// A statement without `{db}` runs inside the database.
    pub sql: &'static str,
    /// SQL for True and False.
    pub on_off: (&'static str, &'static str),
}

pub fn tf(b: bool) -> String {
    if b { "True".into() } else { "False".into() }
}

pub fn bit(v: &str) -> bool {
    matches!(v, "1" | "True" | "true")
}

impl Prop {
    pub fn ro(cat: &'static str, name: &'static str, value: impl Into<String>) -> Self {
        let value = value.into();
        Self { cat, name, edit: Edit::ReadOnly, original: value.clone(), value, sql: "", on_off: ("ON", "OFF") }
    }

    pub fn flag(cat: &'static str, name: &'static str, on: bool, sql: &'static str) -> Self {
        Self { cat, name, edit: Edit::Bool, value: tf(on), original: tf(on), sql, on_off: ("ON", "OFF") }
    }

    pub fn flag_as(cat: &'static str, name: &'static str, on: bool, sql: &'static str, on_off: (&'static str, &'static str)) -> Self {
        Self { on_off, ..Self::flag(cat, name, on, sql) }
    }

    /// `current` is the SQL value (or the shown text) of the current setting.
    pub fn choice(cat: &'static str, name: &'static str, options: &[(&str, &str)], current: &str, sql: &'static str) -> Self {
        let opts: Vec<(String, String)> = options.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let shown = opts
            .iter()
            .find(|(d, s)| s.eq_ignore_ascii_case(current) || d.eq_ignore_ascii_case(current))
            .map(|(d, _)| d.clone())
            .unwrap_or_else(|| current.to_string());
        Self { cat, name, edit: Edit::Choice(opts), original: shown.clone(), value: shown, sql, on_off: ("ON", "OFF") }
    }

    pub fn int(cat: &'static str, name: &'static str, v: &str, min: i64, max: i64, sql: &'static str) -> Self {
        let v = if v.is_empty() { "0".to_string() } else { v.to_string() };
        Self { cat, name, edit: Edit::Int { min, max }, original: v.clone(), value: v, sql, on_off: ("ON", "OFF") }
    }

    pub fn flags(cat: &'static str, name: &'static str, v: &str, bits: Vec<(&'static str, u32)>, sql: &'static str) -> Self {
        let v = if v.is_empty() { "0".to_string() } else { v.to_string() };
        Self { cat, name, edit: Edit::Flags(bits), original: v.clone(), value: v, sql, on_off: ("ON", "OFF") }
    }

    pub fn changed(&self) -> bool {
        self.value != self.original && self.edit != Edit::ReadOnly
    }

    /// The value as it goes into the statement.
    pub fn sql_value(&self) -> String {
        match &self.edit {
            Edit::Bool => (if self.value == "True" { self.on_off.0 } else { self.on_off.1 }).to_string(),
            Edit::Choice(o) => o.iter().find(|(d, _)| *d == self.value).map(|(_, s)| s.clone()).unwrap_or_else(|| self.value.clone()),
            _ => self.value.clone(),
        }
    }
}

/// The statements for every changed property. `db` is None for server settings.
pub fn changes(props: &[Prop], db: Option<&str>) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut configure = Vec::new();
    for p in props.iter().filter(|p| p.changed() && !p.sql.is_empty()) {
        let times60 = (p.value.parse::<i64>().unwrap_or(0) * 60).to_string();
        let sql = p.sql.replace("{v*60}", &times60).replace("{v}", &p.sql_value()).replace("{db}", &db.map(qi).unwrap_or_default());
        if p.sql.contains("sp_configure") {
            configure.push(sql);
        } else {
            let in_db = db.is_some() && !p.sql.contains("{db}");
            steps.push(Step { db: if in_db { db.map(str::to_string) } else { None }, sql });
        }
    }
    if !configure.is_empty() {
        steps.push(Step { db: None, sql: "EXEC sys.sp_configure N'show advanced options', N'1'  RECONFIGURE WITH OVERRIDE".into() });
        for c in configure {
            steps.push(Step { db: None, sql: c });
        }
        steps.push(Step { db: None, sql: "RECONFIGURE WITH OVERRIDE".into() });
        steps.push(Step { db: None, sql: "EXEC sys.sp_configure N'show advanced options', N'0'  RECONFIGURE WITH OVERRIDE".into() });
    }
    steps
}

fn value_widget(ui: &mut egui::Ui, id: &str, p: &mut Prop, width: f32) {
    let changed = p.changed();
    match &p.edit {
        Edit::ReadOnly => {
            ui.add_enabled(false, egui::Label::new(&p.value).truncate());
        }
        Edit::Bool => {
            egui::ComboBox::from_id_salt(id).width(width).selected_text(&p.value).show_ui(ui, |ui| {
                ui.selectable_value(&mut p.value, "True".to_string(), "True");
                ui.selectable_value(&mut p.value, "False".to_string(), "False");
            });
        }
        Edit::Choice(opts) => {
            let opts = opts.clone();
            egui::ComboBox::from_id_salt(id).width(width).selected_text(&p.value).show_ui(ui, |ui| {
                for (d, _) in &opts {
                    ui.selectable_value(&mut p.value, d.clone(), d);
                }
            });
        }
        Edit::Int { min, max } => {
            let mut n: i64 = p.value.parse().unwrap_or(0);
            if ui.add_sized([width, 18.0], egui::DragValue::new(&mut n).range(*min..=*max)).changed() {
                p.value = n.to_string();
            }
        }
        Edit::Flags(bits) => {
            let bits = bits.clone();
            let mut v: u32 = p.value.parse().unwrap_or(0);
            ui.vertical(|ui| {
                for (label, b) in bits {
                    let mut on = v & b != 0;
                    if ui.checkbox(&mut on, label).changed() {
                        v = if on { v | b } else { v & !b };
                    }
                }
            });
            p.value = v.to_string();
        }
    }
    let _ = changed;
}

/// The SSMS property grid: categories, name / value columns and the
/// description of the selected row underneath.
pub fn grid_ui(ui: &mut egui::Ui, id: &str, props: &mut [Prop], selected: &mut usize) {
    let width = ui.available_width();
    let name_w = (width * 0.55).max(200.0);
    let value_w = (width - name_w - 30.0).max(120.0);
    let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let sel_bg = ui.visuals().selection.bg_fill;
    let height = (ui.available_height() - 70.0).max(160.0);
    egui::ScrollArea::vertical().id_salt(format!("{id}_scroll")).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
        let mut last_cat = "";
        for (i, p) in props.iter_mut().enumerate() {
            let cat = p.cat;
            if cat != last_cat {
                last_cat = cat;
                let r = ui.horizontal(|ui| {
                    ui.add_space(2.0);
                    ui.label(RichText::new("⊟").weak());
                    ui.strong(cat);
                });
                ui.painter().hline(r.response.rect.x_range(), r.response.rect.bottom() + 1.0, (1.0, line));
            }
            let row = ui.horizontal(|ui| {
                ui.add_space(18.0);
                let text = if p.changed() { RichText::new(p.name).strong() } else { RichText::new(p.name) };
                let resp = list_item(ui, *selected == i, text, name_w - 18.0);
                if resp.clicked() {
                    *selected = i;
                }
                value_widget(ui, &format!("{id}_{i}"), p, value_w);
            });
            if *selected == i {
                let r = row.response.rect;
                ui.painter().rect_stroke(r, 0.0, (1.0, sel_bg), egui::StrokeKind::Inside);
            }
        }
    });
    ui.separator();
    if let Some(p) = props.get(*selected) {
        ui.strong(p.name);
        ui.label(describe(p));
    }
}

fn describe(p: &Prop) -> String {
    match &p.edit {
        Edit::ReadOnly => "This value cannot be changed here.".into(),
        Edit::Bool => format!("{} (True or False).", p.name),
        Edit::Choice(o) => format!("One of: {}.", o.iter().map(|(d, _)| d.as_str()).collect::<Vec<_>>().join(", ")),
        Edit::Int { min, max } => format!("A number from {min} to {max}."),
        _ => String::new(),
    }
}

/// Label / field rows, as on Server Properties > Memory.
pub fn form_ui(ui: &mut egui::Ui, id: &str, props: &mut [Prop]) {
    let mut last_cat = "";
    let mut i = 0;
    while i < props.len() {
        let cat = props[i].cat;
        if cat != last_cat {
            last_cat = cat;
            if !cat.is_empty() {
                ui.add_space(6.0);
                ui.strong(cat);
            }
        }
        let start = i;
        while i < props.len() && props[i].cat == cat {
            i += 1;
        }
        egui::Grid::new(format!("{id}_{start}")).num_columns(2).spacing([16.0, 6.0]).min_col_width(260.0).show(ui, |ui| {
            for (j, p) in props[start..i].iter_mut().enumerate() {
                if let Edit::Bool = p.edit {
                    let mut on = p.value == "True";
                    if ui.checkbox(&mut on, p.name).changed() {
                        p.value = tf(on);
                    }
                    ui.label("");
                } else {
                    ui.label(format!("{}:", p.name));
                    value_widget(ui, &format!("{id}_{start}_{j}"), p, 240.0);
                }
                ui.end_row();
            }
        });
    }
}

// ----- Permissions page ---------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum St {
    None,
    Grant,
    WithGrant,
    Deny,
}

impl St {
    pub fn from_code(c: &str) -> Self {
        match c {
            "G" => St::Grant,
            "W" => St::WithGrant,
            "D" => St::Deny,
            _ => St::None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PermEntry {
    pub principal: String,
    pub permission: String,
    pub grantor: String,
    pub original: St,
    pub state: St,
}

/// Server Properties > Permissions and Database Properties > Permissions.
#[derive(Default)]
pub struct PermGrid {
    /// (name, type)
    pub principals: Vec<(String, String)>,
    pub builtin: Vec<String>,
    pub entries: Vec<PermEntry>,
    pub selected: usize,
    /// None for server permissions.
    pub db: Option<String>,
    pub scope_name: String,
}

impl PermGrid {
    /// SQL for principals, permissions and built-in permissions (three result sets).
    pub fn load_sql(db: Option<&str>) -> String {
        match db {
            None => "SELECT name, type_desc FROM sys.server_principals WHERE type IN ('S','U','G','R','E','X','C','K') AND name NOT LIKE '##%' ORDER BY name;\n\
                     SELECT pr.name AS principal, p.permission_name, p.state, g.name AS grantor FROM sys.server_permissions p \
                     JOIN sys.server_principals pr ON pr.principal_id = p.grantee_principal_id JOIN sys.server_principals g ON g.principal_id = p.grantor_principal_id WHERE p.class = 100;\n\
                     SELECT permission_name FROM sys.fn_builtin_permissions(N'SERVER') ORDER BY permission_name;"
                .into(),
            Some(db) => format!(
                "EXEC {}.sys.sp_executesql N'SELECT name, type_desc FROM sys.database_principals WHERE type IN (''S'',''U'',''G'',''R'',''A'',''E'',''X'',''C'',''K'') AND name NOT IN (''sys'', ''INFORMATION_SCHEMA'') ORDER BY name;\n\
                 SELECT pr.name AS principal, p.permission_name, p.state, g.name AS grantor FROM sys.database_permissions p \
                 JOIN sys.database_principals pr ON pr.principal_id = p.grantee_principal_id JOIN sys.database_principals g ON g.principal_id = p.grantor_principal_id WHERE p.class = 0;\n\
                 SELECT permission_name FROM sys.fn_builtin_permissions(N''DATABASE'') ORDER BY permission_name;';",
                qi(db)
            ),
        }
    }

    pub fn parse(db: Option<&str>, scope_name: &str, t: &[Table]) -> Self {
        let p = t.first().cloned().unwrap_or_default();
        let e = t.get(1).cloned().unwrap_or_default();
        let b = t.get(2).cloned().unwrap_or_default();
        Self {
            principals: (0..p.rows.len()).map(|r| (p.get(r, "name").to_string(), pretty_type(p.get(r, "type_desc")))).collect(),
            builtin: (0..b.rows.len()).map(|r| b.get(r, "permission_name").to_string()).collect(),
            entries: (0..e.rows.len())
                .map(|r| {
                    let st = St::from_code(e.get(r, "state"));
                    PermEntry {
                        principal: e.get(r, "principal").to_string(),
                        permission: e.get(r, "permission_name").to_string(),
                        grantor: e.get(r, "grantor").to_string(),
                        original: st,
                        state: st,
                    }
                })
                .collect(),
            selected: 0,
            db: db.map(str::to_string),
            scope_name: scope_name.to_string(),
        }
    }

    pub fn steps(&self) -> Vec<Step> {
        let mut out = Vec::new();
        for e in self.entries.iter().filter(|e| e.state != e.original) {
            let (perm, who) = (&e.permission, qi(&e.principal));
            let cascade = if e.original == St::WithGrant { " CASCADE" } else { "" };
            let sql = match e.state {
                St::None => format!("REVOKE {perm} TO {who}{cascade}"),
                St::Grant if e.original == St::WithGrant => format!("REVOKE GRANT OPTION FOR {perm} TO {who} CASCADE"),
                St::Grant => format!("GRANT {perm} TO {who}"),
                St::WithGrant => format!("GRANT {perm} TO {who} WITH GRANT OPTION"),
                St::Deny => format!("DENY {perm} TO {who}{cascade}"),
            };
            out.push(Step { db: self.db.clone(), sql });
        }
        out
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let server = self.db.is_none();
        ui.horizontal(|ui| {
            ui.label(if server { "Server name:" } else { "Database name:" });
            ui.add_enabled(false, egui::TextEdit::singleline(&mut self.scope_name.clone()).desired_width(360.0));
        });
        ui.add_enabled(false, egui::Link::new(if server { "View server permissions" } else { "View database permissions" }));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(if server { "Logins or roles:" } else { "Users or roles:" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled(false, egui::Button::new("Search..."));
            });
        });
        egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("perm_principals").max_height(120.0).auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("perm_principals_grid").num_columns(2).striped(true).min_col_width(200.0).show(ui, |ui| {
                    ui.strong("Name");
                    ui.strong("Type");
                    ui.end_row();
                    for (i, (n, t)) in self.principals.iter().enumerate() {
                        if ui.selectable_label(self.selected == i, n).clicked() {
                            self.selected = i;
                        }
                        ui.label(t);
                        ui.end_row();
                    }
                });
            });
        });
        ui.add_space(6.0);
        let Some((who, _)) = self.principals.get(self.selected).cloned() else {
            ui.weak("No principals to show.");
            return;
        };
        ui.label(format!("Permissions for {who}:"));
        ui.horizontal(|ui| {
            let _ = ui.selectable_label(true, "Explicit");
            ui.add_enabled(false, egui::Button::selectable(false, "Effective"));
        });
        egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("perm_grid").max_height(220.0).auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("perm_explicit").num_columns(5).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
                    for h in ["Permission", "Grantor", "Grant", "With Grant", "Deny"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for perm in self.builtin.clone() {
                        let idx = self.entries.iter().position(|e| e.principal == who && e.permission == perm);
                        let (state, grantor) = idx.map(|i| (self.entries[i].state, self.entries[i].grantor.clone())).unwrap_or((St::None, String::new()));
                        ui.label(&perm);
                        ui.label(grantor);
                        let mut grant = matches!(state, St::Grant | St::WithGrant);
                        let mut with = state == St::WithGrant;
                        let mut deny = state == St::Deny;
                        let mut next = state;
                        if ui.checkbox(&mut grant, "").changed() {
                            next = if grant { St::Grant } else { St::None };
                        }
                        if ui.checkbox(&mut with, "").changed() {
                            next = if with { St::WithGrant } else if grant { St::Grant } else { St::None };
                        }
                        if ui.checkbox(&mut deny, "").changed() {
                            next = if deny { St::Deny } else { St::None };
                        }
                        ui.end_row();
                        if next != state {
                            match idx {
                                Some(i) => self.entries[i].state = next,
                                None => self.entries.push(PermEntry {
                                    principal: who.clone(),
                                    permission: perm.clone(),
                                    grantor: String::new(),
                                    original: St::None,
                                    state: next,
                                }),
                            }
                        }
                    }
                });
            });
        });
    }
}

fn pretty_type(t: &str) -> String {
    match t {
        "SQL_LOGIN" => "Login".into(),
        "WINDOWS_LOGIN" => "Login".into(),
        "WINDOWS_GROUP" => "Windows group".into(),
        "SERVER_ROLE" => "Server role".into(),
        "SQL_USER" | "WINDOWS_USER" | "EXTERNAL_USER" => "User".into(),
        "DATABASE_ROLE" => "Database role".into(),
        "APPLICATION_ROLE" => "Application role".into(),
        other => other.to_lowercase().replace('_', " "),
    }
}

// ----- Extended properties (database level) --------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ExtProps {
    /// (name, original value, value, delete)
    pub rows: Vec<(String, Option<String>, String, bool)>,
}

impl ExtProps {
    pub fn parse(t: &Table) -> Self {
        Self {
            rows: (0..t.rows.len())
                .map(|r| {
                    let v = t.get(r, "value").to_string();
                    (t.get(r, "name").to_string(), Some(v.clone()), v, false)
                })
                .collect(),
        }
    }

    pub fn steps(&self, db: &str) -> Vec<Step> {
        let mut out = Vec::new();
        for (name, orig, value, delete) in &self.rows {
            let n = lit(name.trim());
            let sql = match (orig, delete) {
                (None, true) => continue,
                (_, false) if name.trim().is_empty() => continue,
                (Some(_), true) => format!("EXEC sys.sp_dropextendedproperty @name={n}"),
                (None, false) => format!("EXEC sys.sp_addextendedproperty @name={n}, @value={}", lit(value)),
                (Some(o), false) if o != value => format!("EXEC sys.sp_updateextendedproperty @name={n}, @value={}", lit(value)),
                _ => continue,
            };
            out.push(Step { db: Some(db.to_string()), sql });
        }
        out
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, db: &str, collation: &str) {
        egui::Grid::new("ep_head").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Database:");
            ui.label(db);
            ui.end_row();
            ui.label("Collation:");
            ui.label(collation);
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.label("Properties:");
        egui::Grid::new("ep_rows").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.strong("Name");
            ui.strong("Value");
            ui.label("");
            ui.end_row();
            for (name, orig, value, delete) in &mut self.rows {
                if *delete {
                    continue;
                }
                ui.add_enabled(orig.is_none(), egui::TextEdit::singleline(name).desired_width(200.0));
                ui.add(egui::TextEdit::singleline(value).desired_width(300.0));
                if ui.small_button("Delete").clicked() {
                    *delete = true;
                }
                ui.end_row();
            }
        });
        if ui.button("Add").clicked() {
            self.rows.push((String::new(), None, String::new(), false));
        }
    }
}

/// A left-aligned list row: selection colour when selected, a faint fill on hover.
pub fn list_item(ui: &mut egui::Ui, selected: bool, text: impl Into<egui::WidgetText>, width: f32) -> egui::Response {
    let h = ui.spacing().interact_size.y.max(20.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::click());
    let v = ui.visuals();
    if selected {
        ui.painter().rect_filled(rect, 0.0, v.selection.bg_fill);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, v.widgets.hovered.weak_bg_fill);
    }
    let color = if selected { v.selection.stroke.color } else { v.text_color() };
    let galley = text.into().into_galley(ui, Some(egui::TextWrapMode::Truncate), width - 8.0, egui::TextStyle::Body);
    ui.painter().galley(egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y / 2.0), galley, color);
    resp
}

pub const RED: Color32 = Color32::from_rgb(214, 66, 56);
