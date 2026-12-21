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

#[derive(Clone, Debug, PartialEq)]
pub struct PermEntry {
    pub principal: String,
    pub permission: String,
    /// Empty for the securable itself, else the column the permission is on.
    pub column: String,
    pub grantor: String,
    pub original: St,
    pub state: St,
}

/// The securable a Permissions page is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Scope {
    #[default]
    Server,
    Database,
    Schema(String),
    /// `noun` is "Table", "View", "Stored procedure" or "Function".
    Object { schema: String, name: String, noun: &'static str },
}

/// The fetch number the Effective tab asks for; forms hand that answer to `PermGrid::fetched`.
pub const EFFECTIVE: u32 = 9_000;

/// Permissions that can also be granted on single columns.
pub const COLUMN_PERMS: &[&str] = &["SELECT", "UPDATE", "REFERENCES", "UNMASK"];

/// "VIEW CHANGE TRACKING" -> "View change tracking", as SSMS lists permissions.
pub fn perm_label(p: &str) -> String {
    let lower = p.to_lowercase();
    let mut c = lower.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The Effective tab's answer: whose it is, then (permission, column) rows or the error.
type Effective = (String, Result<Vec<(String, String)>, String>);

/// Select Users or Roles (and its Browse for Objects list).
#[derive(Default)]
struct Search {
    text: String,
    error: Option<String>,
    /// Ticks for `PermGrid::principals` while Browse for Objects is open.
    browse: Option<Vec<bool>>,
}

/// The Column Permissions dialog for one permission; `before` restores Cancel.
struct ColumnEdit {
    permission: String,
    before: Vec<PermEntry>,
}

/// The SSMS Permissions page: Users or roles, then Explicit / Effective
/// permissions of the selected one. Used by Server, Database, Schema and
/// object (table, view, procedure, function) properties.
#[derive(Default)]
pub struct PermGrid {
    /// Everyone who could be listed: (name, type).
    pub principals: Vec<(String, String)>,
    /// Names in the Users or roles list.
    pub listed: Vec<String>,
    pub builtin: Vec<String>,
    /// Columns of a table or view, for Column Permissions.
    pub columns: Vec<String>,
    pub entries: Vec<PermEntry>,
    /// Index into `listed`.
    pub selected: usize,
    /// None for server permissions.
    pub db: Option<String>,
    pub scope_name: String,
    pub scope: Scope,
    /// The permission row picked in the Explicit grid.
    perm_row: Option<String>,
    effective_tab: bool,
    /// (principal, (permission, column) rows or the error).
    effective: Option<Effective>,
    asked: Option<String>,
    search: Option<Search>,
    column_edit: Option<ColumnEdit>,
    /// "View ... permissions" was clicked; the form opens the parent's Permissions page.
    pub open_parent: bool,
}

/// Principals that a database-level Permissions page can list.
const DB_PRINCIPALS: &str = "SELECT name, type_desc FROM sys.database_principals WHERE type IN ('S','U','G','R','A','E','X','C','K') AND name NOT IN ('sys', 'INFORMATION_SCHEMA') ORDER BY name;";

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
                "EXEC {}.sys.sp_executesql {};",
                qi(db),
                lit(&format!(
                    "{DB_PRINCIPALS}\n\
                     SELECT pr.name AS principal, p.permission_name, p.state, g.name AS grantor FROM sys.database_permissions p \
                     JOIN sys.database_principals pr ON pr.principal_id = p.grantee_principal_id JOIN sys.database_principals g ON g.principal_id = p.grantor_principal_id WHERE p.class = 0;\n\
                     SELECT permission_name FROM sys.fn_builtin_permissions(N'DATABASE') ORDER BY permission_name;"
                ))
            ),
        }
    }

    /// The same three result sets for a schema or object, run inside its
    /// database where `@id` holds the schema or object id.
    pub fn scoped_sql(schema: bool) -> String {
        let (class, kind) = if schema { (3, "SCHEMA") } else { (1, "OBJECT") };
        format!(
            "{DB_PRINCIPALS}\n\
             SELECT pr.name AS principal, p.permission_name, p.state, g.name AS grantor, ISNULL(c.name, N'') AS column_name FROM sys.database_permissions p \
             JOIN sys.database_principals pr ON pr.principal_id = p.grantee_principal_id JOIN sys.database_principals g ON g.principal_id = p.grantor_principal_id \
             LEFT JOIN sys.columns c ON p.class = 1 AND c.object_id = p.major_id AND c.column_id = p.minor_id \
             WHERE p.class = {class} AND p.major_id = @id ORDER BY pr.name, p.permission_name;\n\
             SELECT permission_name FROM sys.fn_builtin_permissions(N'{kind}') ORDER BY permission_name;"
        )
    }

    /// Server or database permissions: every principal is listed.
    pub fn parse(db: Option<&str>, scope_name: &str, t: &[Table]) -> Self {
        let scope = if db.is_some() { Scope::Database } else { Scope::Server };
        let mut g = Self::parse_scoped(db, scope, scope_name, t, Vec::new(), |_| true);
        g.listed = g.principals.iter().map(|(n, _)| n.clone()).collect();
        g
    }

    /// A schema or object: only principals with a permission are listed, as
    /// in SSMS; Search adds others. `keep` filters the built-in permissions.
    pub fn parse_scoped(db: Option<&str>, scope: Scope, scope_name: &str, t: &[Table], columns: Vec<String>, keep: impl Fn(&str) -> bool) -> Self {
        let p = t.first().cloned().unwrap_or_default();
        let e = t.get(1).cloned().unwrap_or_default();
        let b = t.get(2).cloned().unwrap_or_default();
        let entries: Vec<PermEntry> = (0..e.rows.len())
            .map(|r| {
                let st = St::from_code(e.get(r, "state"));
                PermEntry {
                    principal: e.get(r, "principal").to_string(),
                    permission: e.get(r, "permission_name").to_string(),
                    column: e.get(r, "column_name").to_string(),
                    grantor: e.get(r, "grantor").to_string(),
                    original: st,
                    state: st,
                }
            })
            .collect();
        let mut listed: Vec<String> = Vec::new();
        for en in &entries {
            if !listed.contains(&en.principal) {
                listed.push(en.principal.clone());
            }
        }
        listed.sort_by_key(|n| n.to_lowercase());
        Self {
            principals: (0..p.rows.len()).map(|r| (p.get(r, "name").to_string(), pretty_type(p.get(r, "type_desc")))).collect(),
            listed,
            builtin: (0..b.rows.len()).map(|r| b.get(r, "permission_name").to_string()).filter(|x| keep(x)).collect(),
            columns,
            entries,
            db: db.map(str::to_string),
            scope_name: scope_name.to_string(),
            scope,
            ..Default::default()
        }
    }

    /// ` ON [dbo].[Orders] ([Total])`, ` ON SCHEMA::[Sales]`, or nothing for the server and database.
    fn on(&self, column: &str) -> String {
        match &self.scope {
            Scope::Server | Scope::Database => String::new(),
            Scope::Schema(s) => format!(" ON SCHEMA::{}", qi(s)),
            Scope::Object { schema, name, .. } if column.is_empty() => format!(" ON {}.{}", qi(schema), qi(name)),
            Scope::Object { schema, name, .. } => format!(" ON {}.{} ({})", qi(schema), qi(name), qi(column)),
        }
    }

    pub fn steps(&self) -> Vec<Step> {
        let mut out = Vec::new();
        for e in self.entries.iter().filter(|e| e.state != e.original) {
            let (perm, who, on) = (&e.permission, qi(&e.principal), self.on(&e.column));
            let cascade = if e.original == St::WithGrant { " CASCADE" } else { "" };
            let sql = match e.state {
                St::None => format!("REVOKE {perm}{on} TO {who}{cascade}"),
                St::Grant if e.original == St::WithGrant => format!("REVOKE GRANT OPTION FOR {perm}{on} TO {who} CASCADE"),
                St::Grant => format!("GRANT {perm}{on} TO {who}"),
                St::WithGrant => format!("GRANT {perm}{on} TO {who} WITH GRANT OPTION"),
                St::Deny => format!("DENY {perm}{on} TO {who}{cascade}"),
            };
            out.push(Step { db: self.db.clone(), sql });
        }
        out
    }

    /// What the Effective tab runs for `who`: `fn_my_permissions` while impersonating them.
    pub fn effective_sql(&self, who: &str) -> String {
        let (exec, target, class) = match &self.scope {
            Scope::Server => ("LOGIN", "NULL".to_string(), "SERVER"),
            Scope::Database => ("USER", "NULL".to_string(), "DATABASE"),
            Scope::Schema(s) => ("USER", lit(&qi(s)), "SCHEMA"),
            Scope::Object { schema, name, .. } => ("USER", lit(&format!("{}.{}", qi(schema), qi(name))), "OBJECT"),
        };
        let body = format!(
            "EXECUTE AS {exec} = {};\nBEGIN TRY\n    SELECT permission_name, ISNULL(subentity_name, N'') AS column_name FROM sys.fn_my_permissions({target}, N'{class}') ORDER BY subentity_name, permission_name;\nEND TRY\nBEGIN CATCH\n    REVERT;\n    THROW;\nEND CATCH;\nREVERT;",
            lit(who)
        );
        let db = self.db.as_deref().unwrap_or("master");
        format!("EXEC {}.sys.sp_executesql {};", qi(db), lit(&body))
    }

    /// The answer to an `EFFECTIVE` fetch.
    pub fn fetched(&mut self, r: Result<Vec<Table>, String>) {
        let Some(who) = self.asked.take() else { return };
        let rows = r.map(|t| {
            let t = t.into_iter().next().unwrap_or_default();
            (0..t.rows.len()).map(|i| (t.get(i, "permission_name").to_string(), t.get(i, "column_name").to_string())).collect()
        });
        self.effective = Some((who, rows));
    }

    fn type_of(&self, name: &str) -> String {
        self.principals.iter().find(|(n, _)| n == name).map(|(_, t)| t.clone()).unwrap_or_default()
    }

    fn noun(&self) -> &'static str {
        match &self.scope {
            Scope::Object { noun, .. } => noun,
            _ => "Object",
        }
    }

    /// The page. A fetch the Effective tab needs goes into `fetch`.
    pub fn ui(&mut self, ui: &mut egui::Ui, fetch: &mut Option<(u32, String)>) {
        self.header(ui);
        ui.add_space(4.0);
        let server = self.scope == Scope::Server;
        ui.horizontal(|ui| {
            ui.label(if server { "Logins or roles:" } else { "Users or roles:" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Search...").clicked() {
                    self.search = Some(Search::default());
                }
            });
        });
        self.principal_list(ui);
        ui.add_space(6.0);
        let Some(who) = self.listed.get(self.selected).cloned() else {
            ui.label("Permissions:");
            ui.weak("Click Search... to pick a user or role to give permissions to.");
            self.dialogs(ui);
            return;
        };
        ui.horizontal(|ui| {
            ui.label(format!("Permissions for {who}:"));
            if matches!(self.scope, Scope::Object { .. }) && !self.columns.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = !self.effective_tab && self.perm_row.as_deref().is_some_and(|p| COLUMN_PERMS.contains(&p));
                    if ui.add_enabled(ok, egui::Button::new("Column Permissions...")).clicked()
                        && let Some(p) = self.perm_row.clone()
                    {
                        self.column_edit = Some(ColumnEdit { permission: p, before: self.entries.clone() });
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.effective_tab, "Explicit").clicked() {
                self.effective_tab = false;
            }
            if ui.selectable_label(self.effective_tab, "Effective").clicked() {
                self.effective_tab = true;
            }
        });
        egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
            let height = (ui.available_height() - 8.0).max(140.0);
            egui::ScrollArea::vertical().id_salt("perm_grid").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                if self.effective_tab {
                    self.effective_ui(ui, &who, fetch);
                } else {
                    self.explicit_ui(ui, &who);
                }
            });
        });
        self.dialogs(ui);
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let field = |ui: &mut egui::Ui, v: &str| {
            ui.add_enabled(false, egui::TextEdit::singleline(&mut v.to_string()).desired_width(300.0).min_size(egui::vec2(300.0, 0.0)));
        };
        let link = match &self.scope {
            Scope::Server => None,
            Scope::Database => Some("View server permissions"),
            Scope::Schema(_) => Some("View database permissions"),
            Scope::Object { .. } => Some("View schema permissions"),
        };
        egui::Grid::new("perm_header").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
            match &self.scope {
                Scope::Server => {
                    ui.label("Server name:");
                    field(ui, &self.scope_name);
                }
                Scope::Database => {
                    ui.label("Database name:");
                    field(ui, &self.scope_name);
                }
                Scope::Schema(s) => {
                    ui.label("Schema name:");
                    field(ui, s);
                }
                Scope::Object { schema, .. } => {
                    ui.label("Schema:");
                    field(ui, schema);
                }
            }
            if let Some(l) = link
                && ui.link(l).clicked()
            {
                self.open_parent = true;
            }
            ui.end_row();
            if let Scope::Object { name, noun, .. } = &self.scope {
                ui.label(format!("{noun} name:"));
                field(ui, name);
                ui.end_row();
            }
        });
    }

    fn principal_list(&mut self, ui: &mut egui::Ui) {
        egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("perm_principals").max_height(120.0).min_scrolled_height(120.0).auto_shrink([false, false]).show(ui, |ui| {
                let w = (ui.available_width() / 2.0 - 8.0).max(160.0);
                ui.horizontal(|ui| {
                    for h in ["Name", "Type"] {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(w, 20.0), egui::Sense::hover());
                        let color = ui.visuals().strong_text_color();
                        ui.painter().text(r.left_center() + egui::vec2(4.0, 0.0), egui::Align2::LEFT_CENTER, h, egui::TextStyle::Body.resolve(ui.style()), color);
                    }
                });
                for i in 0..self.listed.len() {
                    let name = self.listed[i].clone();
                    let kind = self.type_of(&name);
                    ui.horizontal(|ui| {
                        if list_item(ui, self.selected == i, name.as_str(), w).clicked() && self.selected != i {
                            self.selected = i;
                            self.perm_row = None;
                        }
                        ui.label(kind);
                    });
                }
            });
        });
    }

    fn explicit_ui(&mut self, ui: &mut egui::Ui, who: &str) {
        egui::Grid::new("perm_explicit").num_columns(5).striped(true).spacing([14.0, 2.0]).show(ui, |ui| {
            for h in ["Permission", "Grantor", "Grant", "With Grant", "Deny"] {
                ui.strong(h);
            }
            ui.end_row();
            for perm in self.builtin.clone() {
                let idx = self.entries.iter().position(|e| e.principal == who && e.permission == perm && e.column.is_empty());
                let (state, grantor) = idx.map(|i| (self.entries[i].state, self.entries[i].grantor.clone())).unwrap_or((St::None, String::new()));
                let picked = self.perm_row.as_deref() == Some(perm.as_str());
                if list_item(ui, picked, perm_label(&perm), 290.0).clicked() {
                    self.perm_row = Some(perm.clone());
                }
                ui.label(grantor);
                let next = ticks(ui, state);
                ui.end_row();
                if next != state {
                    self.perm_row = Some(perm.clone());
                    self.set(who, &perm, "", next, idx);
                }
            }
        });
    }

    fn set(&mut self, who: &str, perm: &str, column: &str, state: St, idx: Option<usize>) {
        match idx {
            Some(i) => self.entries[i].state = state,
            None => self.entries.push(PermEntry {
                principal: who.to_string(),
                permission: perm.to_string(),
                column: column.to_string(),
                grantor: String::new(),
                original: St::None,
                state,
            }),
        }
    }

    fn effective_ui(&mut self, ui: &mut egui::Ui, who: &str, fetch: &mut Option<(u32, String)>) {
        let have = self.effective.as_ref().is_some_and(|(w, _)| w == who);
        if !have && self.asked.as_deref() != Some(who) && fetch.is_none() {
            self.asked = Some(who.to_string());
            *fetch = Some((EFFECTIVE, self.effective_sql(who)));
        }
        match &self.effective {
            Some((w, Ok(rows))) if w == who => {
                egui::Grid::new("perm_effective").num_columns(2).striped(true).spacing([40.0, 2.0]).min_col_width(200.0).show(ui, |ui| {
                    ui.strong("Permission");
                    ui.strong("Column");
                    ui.end_row();
                    for (p, c) in rows {
                        ui.label(perm_label(p));
                        ui.label(c);
                        ui.end_row();
                    }
                });
            }
            Some((w, Err(e))) if w == who => {
                ui.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading...");
                });
            }
        }
    }

    /// Select Users or Roles, Browse for Objects and Column Permissions.
    fn dialogs(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.search.is_some() {
            self.search_ui(&ctx);
        }
        if self.column_edit.is_some() {
            self.column_ui(&ctx);
        }
    }

    fn search_ui(&mut self, ctx: &egui::Context) {
        let server = self.scope == Scope::Server;
        let (title, types) = if server {
            ("Select Logins or Roles", "Logins, Server roles")
        } else {
            ("Select Users or Roles", "Users, Database roles, Application roles")
        };
        let mut done: Option<bool> = None;
        let mut browse_done: Option<bool> = None;
        let Some(s) = self.search.as_mut() else { return };
        egui::Modal::new(egui::Id::unique("perm_search")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading(title);
            ui.add_space(6.0);
            ui.label("Select these object types:");
            ui.horizontal(|ui| {
                ui.add_enabled(false, egui::TextEdit::singleline(&mut types.to_string()).desired_width(380.0));
                ui.add_enabled(false, egui::Button::new("Object Types..."));
            });
            ui.add_space(6.0);
            ui.label("Enter the object names to select (examples):");
            ui.horizontal_top(|ui| {
                ui.add(egui::TextEdit::multiline(&mut s.text).desired_rows(4).desired_width(380.0));
                ui.vertical(|ui| {
                    if ui.add_sized([110.0, 22.0], egui::Button::new("Check Names")).clicked() {
                        let (_, err, text) = resolve(&self.principals, &s.text);
                        s.error = err;
                        s.text = text;
                    }
                    if ui.add_sized([110.0, 22.0], egui::Button::new("Browse...")).clicked() {
                        s.browse = Some(vec![false; self.principals.len()]);
                    }
                });
            });
            if let Some(e) = &s.error {
                ui.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled(false, egui::Button::new("Help"));
                    if ui.button("Cancel").clicked() {
                        done = Some(false);
                    }
                    if ui.button("OK").clicked() {
                        done = Some(true);
                    }
                });
            });
        });
        if let Some(ticks) = s.browse.as_mut() {
            egui::Modal::new(egui::Id::unique("perm_browse")).show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("Browse for Objects");
                ui.add_space(6.0);
                ui.label("Matching objects:");
                egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                        egui::Grid::new("perm_browse_grid").num_columns(3).striped(true).spacing([10.0, 2.0]).show(ui, |ui| {
                            ui.label("");
                            ui.strong("Name");
                            ui.strong("Type");
                            ui.end_row();
                            for (i, (n, t)) in self.principals.iter().enumerate() {
                                if let Some(b) = ticks.get_mut(i) {
                                    ui.checkbox(b, "");
                                }
                                ui.label(format!("[{n}]"));
                                ui.label(t);
                                ui.end_row();
                            }
                        });
                    });
                });
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled(false, egui::Button::new("Help"));
                    if ui.button("Cancel").clicked() {
                        browse_done = Some(false);
                    }
                    if ui.button("OK").clicked() {
                        browse_done = Some(true);
                    }
                });
            });
        }
        if let Some(ok) = browse_done {
            if ok && let Some(t) = &s.browse {
                let picked: Vec<String> = self.principals.iter().zip(t).filter(|(_, b)| **b).map(|((n, _), _)| format!("[{n}]")).collect();
                if !picked.is_empty() {
                    let mut text = s.text.trim().trim_end_matches(';').to_string();
                    if !text.is_empty() {
                        text.push_str("; ");
                    }
                    text.push_str(&picked.join("; "));
                    s.text = text;
                    s.error = None;
                }
            }
            s.browse = None;
        }
        match done {
            Some(true) => {
                let (names, err, text) = resolve(&self.principals, &s.text);
                s.text = text;
                if err.is_some() {
                    s.error = err;
                    return;
                }
                for n in &names {
                    if !self.listed.contains(n) {
                        self.listed.push(n.clone());
                    }
                }
                if let Some(last) = names.last() {
                    self.selected = self.listed.iter().position(|n| n == last).unwrap_or(0);
                    self.perm_row = None;
                }
                self.search = None;
            }
            Some(false) => self.search = None,
            None => {}
        }
    }

    fn column_ui(&mut self, ctx: &egui::Context) {
        let Some(edit) = self.column_edit.as_ref() else { return };
        let perm = edit.permission.clone();
        let Some(who) = self.listed.get(self.selected).cloned() else {
            self.column_edit = None;
            return;
        };
        let (schema, name) = match &self.scope {
            Scope::Object { schema, name, .. } => (schema.clone(), name.clone()),
            _ => (String::new(), String::new()),
        };
        let grantor = self.entries.iter().find(|e| e.principal == who && e.permission == perm && !e.grantor.is_empty()).map(|e| e.grantor.clone()).unwrap_or_default();
        let noun = self.noun();
        let mut done: Option<bool> = None;
        egui::Modal::new(egui::Id::unique("perm_columns")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading("Column Permissions");
            ui.add_space(6.0);
            egui::Grid::new("colperm_head").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                for (l, v) in [("Principal:", who.clone()), ("Grantor:", grantor), (&*format!("{noun} name:"), format!("{schema}.{name}")), ("Permission name:", perm_label(&perm))] {
                    ui.label(l);
                    ui.add_enabled(false, egui::TextEdit::singleline(&mut v.clone()).desired_width(340.0));
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label("Column permissions:");
            egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("colperm_grid").num_columns(4).striped(true).spacing([18.0, 2.0]).show(ui, |ui| {
                        for h in ["Column Name", "Grant", "With Grant", "Deny"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for col in self.columns.clone() {
                            let idx = self.entries.iter().position(|e| e.principal == who && e.permission == perm && e.column == col);
                            let state = idx.map(|i| self.entries[i].state).unwrap_or(St::None);
                            ui.label(&col);
                            let next = ticks(ui, state);
                            ui.end_row();
                            if next != state {
                                self.set(&who, &perm, &col, next, idx);
                            }
                        }
                    });
                });
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled(false, egui::Button::new("Help"));
                if ui.button("Cancel").clicked() {
                    done = Some(false);
                }
                if ui.button("OK").clicked() {
                    done = Some(true);
                }
            });
        });
        match done {
            Some(true) => self.column_edit = None,
            Some(false) => {
                if let Some(e) = self.column_edit.take() {
                    self.entries = e.before;
                }
            }
            None => {}
        }
    }
}

/// Grant / With Grant / Deny check boxes; returns the new state.
fn ticks(ui: &mut egui::Ui, state: St) -> St {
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
    next
}

/// Check Names: matches each `;`-separated name to a principal (any case,
/// brackets optional). Returns the names found, an error for the first one
/// that is not, and the text rewritten as `[a]; [b]`.
pub fn resolve(principals: &[(String, String)], text: &str) -> (Vec<String>, Option<String>, String) {
    let mut found = Vec::new();
    let mut shown = Vec::new();
    let mut err = None;
    for raw in text.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()) {
        let bare = raw.trim_start_matches('[').trim_end_matches(']');
        match principals.iter().find(|(n, _)| n.eq_ignore_ascii_case(bare)) {
            Some((n, _)) => {
                if !found.contains(n) {
                    found.push(n.clone());
                    shown.push(format!("[{n}]"));
                }
            }
            None => {
                if err.is_none() {
                    err = Some(format!("An object named \"{bare}\" cannot be found. Check the selected object types and the name, and try again."));
                }
                shown.push(raw.to_string());
            }
        }
    }
    (found, err, shown.join("; "))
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
        self.steps_on(db, "")
    }

    /// `target` names an object below the database, e.g.
    /// `, @level0type=N'SCHEMA', @level0name=N'dbo', @level1type=N'TABLE', @level1name=N'Orders'`.
    pub fn steps_on(&self, db: &str, target: &str) -> Vec<Step> {
        let mut out = Vec::new();
        for (name, orig, value, delete) in &self.rows {
            let n = lit(name.trim());
            let sql = match (orig, delete) {
                (None, true) => continue,
                (_, false) if name.trim().is_empty() => continue,
                (Some(_), true) => format!("EXEC sys.sp_dropextendedproperty @name={n}{target}"),
                (None, false) => format!("EXEC sys.sp_addextendedproperty @name={n}, @value={}{target}", lit(value)),
                (Some(o), false) if o != value => format!("EXEC sys.sp_updateextendedproperty @name={n}, @value={}{target}", lit(value)),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn principals() -> Vec<(String, String)> {
        vec![("app_read".into(), "Database role".into()), ("Clerk".into(), "User".into())]
    }

    #[test]
    fn check_names_resolves_like_ssms() {
        let (found, err, text) = resolve(&principals(), "[APP_READ]; clerk\napp_read");
        assert_eq!(found, ["app_read", "Clerk"]);
        assert!(err.is_none());
        assert_eq!(text, "[app_read]; [Clerk]");
        let (found, err, text) = resolve(&principals(), "clerk; nobody");
        assert_eq!(found, ["Clerk"]);
        assert!(err.is_some_and(|e| e.contains("\"nobody\"")));
        assert_eq!(text, "[Clerk]; nobody");
    }

    #[test]
    fn effective_impersonates_and_always_reverts() {
        let g = PermGrid {
            db: Some("Sh]op".into()),
            scope: Scope::Object { schema: "dbo".into(), name: "it's".into(), noun: "Table" },
            ..Default::default()
        };
        let sql = g.effective_sql("o'brien");
        assert!(sql.starts_with("EXEC [Sh]]op].sys.sp_executesql N'EXECUTE AS USER = N''o''''brien'';"), "{sql}");
        assert!(sql.contains("fn_my_permissions(N''[dbo].[it''''s]'', N''OBJECT'')"), "{sql}");
        // REVERT runs on success and before an error is rethrown.
        assert_eq!(sql.matches("REVERT;").count(), 2, "{sql}");
        let server = PermGrid::default().effective_sql("app");
        assert!(server.starts_with("EXEC [master].sys.sp_executesql N'EXECUTE AS LOGIN"), "{server}");
    }

    #[test]
    fn statements_name_the_securable() {
        let entry = |principal: &str, permission: &str, column: &str, original, state| PermEntry {
            principal: principal.into(),
            permission: permission.into(),
            column: column.into(),
            grantor: String::new(),
            original,
            state,
        };
        let mut g = PermGrid {
            db: Some("Shop".into()),
            scope: Scope::Schema("Sales".into()),
            entries: vec![entry("app", "SELECT", "", St::WithGrant, St::Grant), entry("app", "DELETE", "", St::None, St::Deny)],
            ..Default::default()
        };
        let sql: Vec<String> = g.steps().into_iter().map(|s| s.sql).collect();
        assert_eq!(sql, ["REVOKE GRANT OPTION FOR SELECT ON SCHEMA::[Sales] TO [app] CASCADE", "DENY DELETE ON SCHEMA::[Sales] TO [app]"]);
        g.scope = Scope::Object { schema: "dbo".into(), name: "Orders".into(), noun: "Table" };
        g.entries = vec![entry("app", "UPDATE", "Total", St::None, St::WithGrant)];
        assert_eq!(g.steps()[0].sql, "GRANT UPDATE ON [dbo].[Orders] ([Total]) TO [app] WITH GRANT OPTION");
        g.scope = Scope::Database;
        g.entries = vec![entry("app", "CREATE TABLE", "", St::Grant, St::None)];
        assert_eq!(g.steps()[0].sql, "REVOKE CREATE TABLE TO [app]");
    }

    #[test]
    fn permission_labels() {
        assert_eq!(perm_label("VIEW CHANGE TRACKING"), "View change tracking");
        assert_eq!(perm_label(""), "");
    }
}
