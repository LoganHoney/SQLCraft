//! SSMS-style dialogs: the shell ("Select a page", Connection, Progress, the
//! Script menu, OK / Cancel) and the task dialogs that live in it: Delete
//! Object, Detach, Shrink, Attach, Execute Procedure, Back Up and Restore.
//! The properties dialogs are in `dbprops.rs`, the wizard in `genscripts.rs`.

use eframe::egui::{self, Id, RichText};

use crate::app::{Action, App, Dest, ObjType, ScriptObj};
use crate::db::Table;
use crate::explorer::Kind;
use crate::format::{lit, qi};
use crate::icons::{self, Icon};
use crate::props::RED;
use crate::security::{self, Step as SStep};

/// What a dialog is for.
pub(crate) enum Task {
    ExecProc(ScriptObj),
    ServerProps,
    DbProps { db: String },
    NewDb,
    Attach,
    Detach { db: String },
    Shrink { db: String, files: bool },
    Backup { db: String },
    Restore { db: Option<String> },
    GenScripts { db: String },
    /// Table, View, Stored Procedure or Function Properties.
    ObjProps { db: String, schema: String, name: String, kind: crate::security::ObjKind },
}

/// Another dialog a page asks to open at its Permissions page.
pub(crate) enum Open {
    ServerPerms,
    SchemaPerms { db: String, schema: String },
}

/// Which request of a dialog a fetch answers.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Step {
    Load,
    Sub(u32),
    Apply,
}

/// What a page asks the shell to do.
#[derive(Default)]
pub(crate) struct Out {
    /// Run this SQL and hand the answer to `fetched` with this number.
    pub fetch: Option<(u32, String)>,
    /// Hand this script to a query window / file / clipboard.
    pub deliver: Option<(String, Dest, bool)>,
    pub close: bool,
    pub notify: Option<String>,
    pub open: Option<Open>,
}

pub(crate) trait TaskForm {
    fn pages(&self) -> Vec<&'static str>;
    fn ui(&mut self, ui: &mut egui::Ui, page: usize, out: &mut Out);
    /// The statements OK runs and the Script menu writes.
    fn steps(&self) -> Result<Vec<SStep>, String>;
    /// What to say once OK has run.
    fn done(&self) -> String {
        String::new()
    }
    fn fetched(&mut self, _n: u32, _r: Result<Vec<Table>, String>, _out: &mut Out) {}
    /// OK opens this script in a query window and runs it, instead of running `steps`.
    fn ok_script(&self) -> Option<String> {
        None
    }
    /// The wizard draws its own buttons.
    fn wizard(&self) -> bool {
        false
    }
    /// Object Explorer folders to refresh after OK.
    fn refresh(&self) -> Vec<Kind> {
        Vec::new()
    }
    fn wizard_page(&self) -> usize {
        0
    }
}

pub(crate) struct Dialog {
    pub id: u64,
    pub server: u64,
    pub title: String,
    pub page: usize,
    pub task: Option<Task>,
    pub form: Option<Box<dyn TaskForm>>,
    pub busy: bool,
    pub error: Option<String>,
    pub server_name: String,
    pub login: String,
    /// A node to refresh after OK (Delete refreshes the folder it came from).
    pub refresh_node: Option<u64>,
    /// The page to show once the form has loaded ("Permissions").
    pub start_page: Option<String>,
}

impl Task {
    fn title(&self) -> String {
        match self {
            Task::ExecProc(ScriptObj::Object { schema, name, .. }) => format!("Execute Procedure - {schema}.{name}"),
            Task::ExecProc(_) => "Execute Procedure".into(),
            Task::ServerProps => "Server Properties".into(),
            Task::DbProps { db } => format!("Database Properties - {db}"),
            Task::NewDb => "New Database".into(),
            Task::Attach => "Attach Databases".into(),
            Task::Detach { .. } => "Detach Database".into(),
            Task::Shrink { db, files: false } => format!("Shrink Database - {db}"),
            Task::Shrink { db, files: true } => format!("Shrink File - {db}"),
            Task::Backup { db } => format!("Back Up Database - {db}"),
            Task::Restore { db: Some(db) } => format!("Restore Database - {db}"),
            Task::Restore { db: None } => "Restore Database".into(),
            Task::GenScripts { db } => format!("Generate and Publish Scripts - {db}"),
            Task::ObjProps { name, kind, .. } => format!("{} Properties - {name}", crate::objprops::title_noun(*kind)),
        }
    }

    fn load_sql(&self) -> Option<String> {
        Some(match self {
            Task::ExecProc(ScriptObj::Object { db, schema, name, .. }) => format!(
                "EXEC {}.sys.sp_executesql N'SELECT p.name, TYPE_NAME(p.user_type_id) AS type_name, p.max_length, p.precision, p.scale, CAST(p.is_output AS int) AS is_output, CAST(p.has_default_value AS int) AS has_default \
                 FROM sys.parameters p WHERE p.object_id = OBJECT_ID(@o) AND p.parameter_id > 0 ORDER BY p.parameter_id; SELECT o.type FROM sys.objects o WHERE o.object_id = OBJECT_ID(@o);', N'@o nvarchar(600)', @o = {}",
                qi(db),
                lit(&format!("{}.{}", qi(schema), qi(name)))
            ),
            Task::ExecProc(_) => return None,
            Task::ServerProps => crate::dbprops::server_load_sql(),
            Task::DbProps { db } => crate::dbprops::db_load_sql(db),
            Task::NewDb => crate::dbprops::new_db_load_sql(),
            Task::Attach => "SELECT SUSER_SNAME() AS login;".into(),
            Task::Detach { db } => format!(
                "SELECT COUNT(*) AS n FROM sys.dm_exec_sessions WHERE database_id = DB_ID({}) AND session_id <> @@SPID;",
                lit(db)
            ),
            Task::Shrink { db, .. } => format!(
                "EXEC {}.sys.sp_executesql N'SELECT f.file_id, f.name, f.type_desc, ISNULL(fg.name, N''Not Applicable'') AS filegroup, f.physical_name, \
                 f.size / 128.0 AS size_mb, CAST(FILEPROPERTY(f.name, ''SpaceUsed'') AS int) / 128.0 AS used_mb \
                 FROM sys.database_files f LEFT JOIN sys.filegroups fg ON fg.data_space_id = f.data_space_id ORDER BY f.type, f.file_id';",
                qi(db)
            ),
            Task::Backup { .. } => "SELECT name, recovery_model_desc FROM sys.databases WHERE name <> N'tempdb' ORDER BY name;\n\
                 SELECT CAST(SERVERPROPERTY('InstanceDefaultBackupPath') AS nvarchar(4000)) AS path, \
                 (SELECT CAST(value_in_use AS int) FROM sys.configurations WHERE name = N'backup compression default') AS compression;"
                .into(),
            Task::Restore { .. } => "SELECT DISTINCT database_name AS name FROM msdb.dbo.backupset WHERE database_name IS NOT NULL ORDER BY database_name;\n\
                 SELECT CAST(SERVERPROPERTY('InstanceDefaultDataPath') AS nvarchar(4000)) AS data_path, CAST(SERVERPROPERTY('InstanceDefaultLogPath') AS nvarchar(4000)) AS log_path, \
                 CAST(SERVERPROPERTY('InstanceDefaultBackupPath') AS nvarchar(4000)) AS backup_path;\n\
                 SELECT name, recovery_model_desc FROM sys.databases ORDER BY name;"
                .into(),
            Task::GenScripts { db } => crate::genscripts::load_sql(db),
            Task::ObjProps { db, schema, name, kind } => crate::objprops::load_sql(db, schema, name, *kind),
        })
    }

    fn build(self, tables: &[Table], server_name: &str) -> Result<Box<dyn TaskForm>, String> {
        let t = |i: usize| tables.get(i).cloned().unwrap_or_default();
        Ok(match self {
            Task::ExecProc(obj) => Box::new(ExecForm::new(obj, &t(0), &t(1))),
            Task::ServerProps => Box::new(crate::dbprops::ServerForm::parse(server_name, tables)?),
            Task::DbProps { db } => Box::new(crate::dbprops::DbForm::parse(&db, tables)?),
            Task::NewDb => Box::new(crate::dbprops::NewDbForm::parse(tables)),
            Task::Attach => Box::new(AttachForm { rows: Vec::new(), path: String::new(), selected: 0, default_owner: t(0).get(0, "login").to_string() }),
            Task::Detach { db } => {
                let n: u32 = t(0).get(0, "n").parse().unwrap_or(0);
                Box::new(DetachForm { db, connections: n, drop: false, update_stats: false })
            }
            Task::Shrink { db, files } => Box::new(ShrinkForm::new(db, files, &t(0))),
            Task::Backup { db } => Box::new(BackupForm::new(db, &t(0), &t(1))),
            Task::Restore { db } => Box::new(RestoreForm::new(db, &t(0), &t(1), &t(2))),
            Task::GenScripts { db } => Box::new(crate::genscripts::GenForm::new(db, tables)),
            Task::ObjProps { db, schema, name, kind } => Box::new(crate::objprops::ObjPropsForm::parse(&db, &schema, &name, kind, server_name, tables)?),
        })
    }
}

// ----- Opening and answering ---------------------------------------------------

impl App {
    pub(crate) fn open_task(&mut self, server: u64, task: Task) {
        let id = self.id();
        let (server_name, login) = self
            .server(server)
            .map(|s| (s.session.info.server.trim().to_string(), s.info.as_ref().map(|i| i.login.clone()).unwrap_or_default()))
            .unwrap_or_default();
        let title = task.title();
        let sql = task.load_sql();
        let mut d = Dialog { id, server, title, page: 0, task: Some(task), form: None, busy: true, error: None, server_name, login, refresh_node: None, start_page: None };
        match sql {
            Some(sql) => {
                self.dialogs.push(d);
                self.fetch_for_dialog(server, sql, id, Step::Load);
            }
            None => {
                d.busy = false;
                if let Some(task) = d.task.take() {
                    match task.build(&[], &d.server_name) {
                        Ok(f) => d.form = Some(f),
                        Err(e) => d.error = Some(e),
                    }
                }
                self.dialogs.push(d);
            }
        }
    }

    /// Delete Object for the node, as in SSMS.
    pub(crate) fn open_delete(&mut self, server: u64, node: u64) {
        let id = self.id();
        let Some(s) = self.server(server) else { return };
        let Some(n) = s.root.find(node) else { return };
        let parent = s.root.parent_of(node).map(|p| p.id);
        let Some(item) = DelItem::from_kind(&n.kind, &n.label) else {
            self.notify("This item cannot be deleted from Object Explorer.", true);
            return;
        };
        let server_name = s.session.info.server.trim().to_string();
        let login = s.info.as_ref().map(|i| i.login.clone()).unwrap_or_default();
        let is_db = matches!(n.kind, Kind::Database { .. });
        self.dialogs.push(Dialog {
            id,
            server,
            title: "Delete Object".into(),
            page: 0,
            task: None,
            form: Some(Box::new(DeleteForm { items: vec![item], history: is_db, close_connections: false, is_db })),
            busy: false,
            error: None,
            server_name,
            login,
            refresh_node: parent,
            start_page: None,
        });
    }

    pub(crate) fn fetch_for_dialog(&mut self, server: u64, sql: String, id: u64, step: Step) {
        self.fetch(server, sql, crate::app::Pending::Dialog { id, step });
    }

    pub(crate) fn dialog_fetched(&mut self, ctx: &egui::Context, id: u64, step: Step, result: Result<Vec<Table>, String>) {
        let Some(i) = self.dialogs.iter().position(|d| d.id == id) else { return };
        let mut out = Out::default();
        let d = &mut self.dialogs[i];
        match step {
            Step::Load => {
                d.busy = false;
                match (result, d.task.take()) {
                    (Ok(tables), Some(task)) => match task.build(&tables, &d.server_name) {
                        Ok(f) => {
                            if let Some(p) = d.start_page.take() {
                                d.page = f.pages().iter().position(|x| *x == p).unwrap_or(0);
                            }
                            d.form = Some(f);
                        }
                        Err(e) => d.error = Some(e),
                    },
                    (Err(e), _) => d.error = Some(e),
                    _ => {}
                }
            }
            Step::Sub(n) => {
                d.busy = false;
                if let Some(f) = d.form.as_mut() {
                    f.fetched(n, result, &mut out);
                }
            }
            Step::Apply => {
                d.busy = false;
                match result {
                    Ok(_) => {
                        let msg = d.form.as_ref().map(|f| f.done()).unwrap_or_default();
                        let kinds = d.form.as_ref().map(|f| f.refresh()).unwrap_or_default();
                        let (server, node) = (d.server, d.refresh_node);
                        self.dialogs.remove(i);
                        self.notify(if msg.is_empty() { "The operation completed successfully.".to_string() } else { msg }, false);
                        let mut ids: Vec<u64> = node.into_iter().collect();
                        if let Some(s) = self.server(server) {
                            crate::app::find_loaded(&s.root, &kinds, &mut ids);
                        }
                        for node in ids {
                            self.apply(ctx, Action::Refresh { server, node });
                        }
                        return;
                    }
                    Err(e) => d.error = Some(e),
                }
            }
        }
        self.dialog_out(ctx, i, out);
    }

    fn dialog_out(&mut self, ctx: &egui::Context, i: usize, out: Out) {
        let Some(d) = self.dialogs.get_mut(i) else { return };
        let (server, id) = (d.server, d.id);
        if let Some((n, sql)) = out.fetch {
            d.busy = true;
            d.error = None;
            self.fetch_for_dialog(server, sql, id, Step::Sub(n));
        }
        if let Some(msg) = out.notify {
            self.notify(msg, false);
        }
        if let Some((sql, dest, run)) = out.deliver {
            self.deliver(ctx, server, "master".into(), sql, dest, run);
        }
        if out.close {
            self.dialogs.retain(|d| d.id != id);
        }
        match out.open {
            Some(Open::ServerPerms) => self.open_task_at(server, Task::ServerProps, "Permissions"),
            Some(Open::SchemaPerms { db, schema }) => {
                self.apply(ctx, Action::Security { server, target: crate::security::Target::Schema { db, name: Some(schema) } });
                if let Some(d) = self.security.as_mut() {
                    d.page = 1;
                }
            }
            None => {}
        }
    }

    /// Opens a task with `page` showing (once its form has loaded).
    pub(crate) fn open_task_at(&mut self, server: u64, task: Task, page: &str) {
        self.open_task(server, task);
        if let Some(d) = self.dialogs.last_mut() {
            d.start_page = Some(page.to_string());
        }
    }

    /// Draws every open dialog; the last one opened is on top.
    pub(crate) fn task_dialogs(&mut self, ctx: &egui::Context) {
        let pane = crate::theme::chrome(self.settings.theme).dialog_pane;
        let mut events = Vec::new();
        let n = self.dialogs.len();
        for (i, d) in self.dialogs.iter_mut().enumerate() {
            let mut open = true;
            let mut ev = DialogEvent::default();
            let wizard = d.form.as_ref().is_some_and(|f| f.wizard());
            egui::Window::new(&d.title)
                .id(Id::unique(("task_dialog", d.id)))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([980.0, 640.0])
                .min_width(640.0)
                .min_height(420.0)
                .order(if i + 1 == n { egui::Order::Foreground } else { egui::Order::Middle })
                .show(ctx, |ui| {
                    if wizard {
                        wizard_shell(ui, d, pane, &mut ev);
                    } else {
                        shell(ui, d, pane, &mut ev);
                    }
                });
            if !open {
                ev.cancel = true;
            }
            events.push((d.id, ev));
        }
        for (id, ev) in events {
            let Some(i) = self.dialogs.iter().position(|d| d.id == id) else { continue };
            if ev.cancel {
                self.dialogs.remove(i);
                continue;
            }
            if let Some(dest) = ev.script {
                self.dialog_script(ctx, i, dest);
            } else if ev.ok {
                self.dialog_ok(ctx, i);
            }
            self.dialog_out(ctx, i, ev.out);
        }
    }

    fn dialog_script(&mut self, ctx: &egui::Context, i: usize, dest: Dest) {
        let d = &mut self.dialogs[i];
        let Some(f) = d.form.as_ref() else { return };
        let text = match f.ok_script() {
            Some(s) => Ok(s),
            None => f.steps().map(|s| security::script_text(&s)),
        };
        match text {
            Ok(t) if t.trim().is_empty() => self.notify("There are no changes to script.", false),
            Ok(t) => {
                let server = d.server;
                self.deliver(ctx, server, "master".into(), t, dest, false);
                if dest == Dest::Window {
                    self.notify("The script is in a new query window.", false);
                }
            }
            Err(e) => d.error = Some(e),
        }
    }

    fn dialog_ok(&mut self, ctx: &egui::Context, i: usize) {
        let d = &mut self.dialogs[i];
        let Some(f) = d.form.as_ref() else {
            self.dialogs.remove(i);
            return;
        };
        if let Some(sql) = f.ok_script() {
            let server = d.server;
            self.dialogs.remove(i);
            let tab = self.new_query(ctx, Some(server), None, &sql);
            self.execute(ctx, tab);
            return;
        }
        match f.steps() {
            Ok(steps) if steps.is_empty() => {
                self.dialogs.remove(i);
            }
            Ok(steps) => {
                d.busy = true;
                d.error = None;
                let (server, id) = (d.server, d.id);
                self.fetch_for_dialog(server, security::exec_batch(&steps), id, Step::Apply);
            }
            Err(e) => d.error = Some(e),
        }
    }
}

#[derive(Default)]
struct DialogEvent {
    ok: bool,
    cancel: bool,
    script: Option<Dest>,
    out: Out,
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(6.0);
    let r = ui.label(RichText::new(text).strong());
    let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
    ui.painter().hline(r.rect.left()..=r.rect.left() + 170.0, r.rect.bottom() + 1.0, (1.0, line));
    ui.add_space(2.0);
}

/// The left column of an SSMS dialog: "Select a page", Connection, Progress.
#[allow(clippy::too_many_arguments)]
pub(crate) fn left_pane_ui(ui: &mut egui::Ui, pane: egui::Color32, pages: &[&'static str], page: &mut usize, clickable: bool, server: &str, login: &str, busy: bool) {
    egui::Frame::NONE.fill(pane).inner_margin(6.0).show(ui, |ui| {
        ui.set_width(180.0);
        ui.set_min_height(ui.available_height());
        ui.vertical(|ui| {
            section(ui, if clickable { "Select a page" } else { "" });
            for (i, p) in pages.iter().enumerate() {
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Page);
                    let r = crate::props::list_item(ui, *page == i, *p, 150.0);
                    if r.clicked() && clickable {
                        *page = i;
                    }
                });
            }
            ui.add_space((ui.available_height() - 170.0).max(10.0));
            section(ui, "Connection");
            ui.label(RichText::new("Server:").weak());
            ui.label(server);
            ui.label(RichText::new("Connection:").weak());
            ui.label(login);
            ui.add_enabled(false, egui::Link::new("View connection properties"));
            section(ui, "Progress");
            ui.horizontal(|ui| {
                if busy {
                    ui.spinner();
                    ui.label("Executing");
                } else {
                    ui.label("Ready");
                }
            });
        });
    });
}

fn left_pane(ui: &mut egui::Ui, d: &mut Dialog, pane: egui::Color32, pages: &[&'static str], clickable: bool) {
    let (server, login, busy) = (d.server_name.clone(), d.login.clone(), d.busy);
    left_pane_ui(ui, pane, pages, &mut d.page, clickable, &server, &login, busy);
}

fn script_menu(ui: &mut egui::Ui, enabled: bool, ev: &mut DialogEvent) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.menu_button("📜 Script ▾", |ui| {
            if ui.button("Script Action to New Query Window").clicked() {
                ev.script = Some(Dest::Window);
                ui.close();
            }
            if ui.button("Script Action to File").clicked() {
                ev.script = Some(Dest::File);
                ui.close();
            }
            if ui.button("Script Action to Clipboard").clicked() {
                ev.script = Some(Dest::Clipboard);
                ui.close();
            }
            ui.add_enabled(false, egui::Button::new("Script Action to Job"));
        });
    });
    icons::text_button(ui, Icon::Help, "Help", "Help", false);
}

fn shell(ui: &mut egui::Ui, d: &mut Dialog, pane: egui::Color32, ev: &mut DialogEvent) {
    let pages = d.form.as_ref().map(|f| f.pages()).unwrap_or_default();
    let height = ui.available_height() - 44.0;
    ui.horizontal_top(|ui| {
        ui.allocate_ui(egui::vec2(192.0, height), |ui| left_pane(ui, d, pane, &pages, true));
        ui.vertical(|ui| {
            ui.set_height(height);
            ui.horizontal(|ui| script_menu(ui, d.form.is_some() && !d.busy, ev));
            ui.separator();
            if let Some(e) = &d.error {
                ui.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
                ui.separator();
            }
            match d.form.as_mut() {
                Some(f) => {
                    let page = d.page.min(pages.len().saturating_sub(1));
                    egui::ScrollArea::both().id_salt(("task_page", d.id)).auto_shrink([false, false]).show(ui, |ui| {
                        ui.add_enabled_ui(!d.busy, |ui| f.ui(ui, page, &mut ev.out));
                    });
                }
                None if d.busy => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Loading...");
                    });
                }
                None => {}
            }
        });
    });
    ui.separator();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add_sized([80.0, 24.0], egui::Button::new("Cancel")).clicked() {
            ev.cancel = true;
        }
        if ui.add_enabled(d.form.is_some() && !d.busy, egui::Button::new("OK").min_size(egui::vec2(80.0, 24.0))).clicked() {
            ev.ok = true;
        }
    });
}

fn wizard_shell(ui: &mut egui::Ui, d: &mut Dialog, pane: egui::Color32, ev: &mut DialogEvent) {
    let pages = d.form.as_ref().map(|f| f.pages()).unwrap_or_default();
    let height = ui.available_height() - 44.0;
    if let Some(f) = d.form.as_ref() {
        d.page = f.wizard_page();
    }
    ui.horizontal_top(|ui| {
        ui.allocate_ui(egui::vec2(192.0, height), |ui| left_pane(ui, d, pane, &pages, false));
        ui.vertical(|ui| {
            ui.set_height(height);
            if let Some(e) = &d.error {
                ui.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
            }
            if let Some(f) = d.form.as_mut() {
                let page = d.page;
                egui::ScrollArea::both().id_salt(("wizard_page", d.id)).auto_shrink([false, false]).show(ui, |ui| {
                    f.ui(ui, page, &mut ev.out);
                });
            }
        });
    });
    ui.separator();
    // The wizard's own buttons come through `ui` as negative page numbers.
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.add_sized([80.0, 24.0], egui::Button::new("Cancel")).clicked() {
            ev.cancel = true;
        }
        if let Some(f) = d.form.as_mut() {
            f.ui(ui, usize::MAX, &mut ev.out);
        }
    });
    if ev.out.close {
        ev.cancel = true;
        ev.out.close = false;
    }
}

fn grid_frame(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).inner_margin(4.0).show(ui, add);
}

// ----- Delete Object ----------------------------------------------------------

struct DelItem {
    name: String,
    kind: &'static str,
    owner: String,
    step: SStep,
    refresh: Kind,
}

impl DelItem {
    fn from_kind(k: &Kind, label: &str) -> Option<Self> {
        let in_db = |db: &str, sql: String| SStep { db: Some(db.to_string()), sql };
        let master = |sql: String| SStep { db: None, sql };
        let obj = |db: &str, schema: &str, name: &str, what: ObjType| {
            let word = what.word();
            in_db(db, format!("DROP {word} {}.{}", qi(schema), qi(name)))
        };
        Some(match k {
            Kind::Database { db } => DelItem { name: db.clone(), kind: "Database", owner: String::new(), step: master(format!("DROP DATABASE {}", qi(db))), refresh: Kind::DatabasesFolder },
            Kind::Table { db, schema, name } => DelItem { name: name.clone(), kind: "Table", owner: schema.clone(), step: obj(db, schema, name, ObjType::Table), refresh: Kind::TablesFolder { db: db.clone() } },
            Kind::View { db, schema, name } => DelItem { name: name.clone(), kind: "View", owner: schema.clone(), step: obj(db, schema, name, ObjType::View), refresh: Kind::ViewsFolder { db: db.clone() } },
            Kind::Procedure { db, schema, name } => DelItem {
                name: name.clone(),
                kind: "Stored Procedure",
                owner: schema.clone(),
                step: obj(db, schema, name, ObjType::Procedure),
                refresh: Kind::ProceduresFolder { db: db.clone() },
            },
            Kind::Function { db, schema, name, .. } => DelItem {
                name: name.clone(),
                kind: "User-Defined Function",
                owner: schema.clone(),
                step: obj(db, schema, name, ObjType::Function),
                refresh: Kind::FunctionsFolder { db: db.clone() },
            },
            Kind::Login { name, .. } => DelItem { name: name.clone(), kind: "Login", owner: String::new(), step: master(format!("DROP LOGIN {}", qi(name))), refresh: Kind::LoginsFolder },
            Kind::ServerRole { name, .. } => DelItem { name: name.clone(), kind: "Server Role", owner: String::new(), step: master(format!("DROP SERVER ROLE {}", qi(name))), refresh: Kind::ServerRolesFolder },
            Kind::User { db, name } => DelItem { name: name.clone(), kind: "User", owner: String::new(), step: in_db(db, format!("DROP USER {}", qi(name))), refresh: Kind::UsersFolder { db: db.clone() } },
            Kind::DbRole { db, name, .. } => DelItem { name: name.clone(), kind: "Database Role", owner: String::new(), step: in_db(db, format!("DROP ROLE {}", qi(name))), refresh: Kind::DbRolesFolder { db: db.clone() } },
            Kind::Schema { db, name } => DelItem { name: name.clone(), kind: "Schema", owner: String::new(), step: in_db(db, format!("DROP SCHEMA {}", qi(name))), refresh: Kind::SchemasFolder { db: db.clone() } },
            Kind::Index { db, schema, table, name } => {
                let t = format!("{}.{}", qi(schema), qi(table));
                DelItem {
                    name: name.clone(),
                    kind: "Index",
                    owner: schema.clone(),
                    step: in_db(
                        db,
                        format!(
                            "IF EXISTS (SELECT 1 FROM sys.indexes WHERE object_id = OBJECT_ID({}) AND name = {} AND (is_primary_key = 1 OR is_unique_constraint = 1))\n    ALTER TABLE {t} DROP CONSTRAINT {}\nELSE\n    DROP INDEX {} ON {t}",
                            lit(&t),
                            lit(name),
                            qi(name),
                            qi(name)
                        ),
                    ),
                    refresh: Kind::DatabasesFolder,
                }
            }
            Kind::Job { name, .. } => DelItem {
                name: name.clone(),
                kind: "Job",
                owner: String::new(),
                step: SStep { db: Some("msdb".into()), sql: format!("EXEC msdb.dbo.sp_delete_job @job_name={}, @delete_unused_schedule=1", lit(name)) },
                refresh: Kind::JobsFolder,
            },
            _ => {
                let _ = label;
                return None;
            }
        })
    }
}

struct DeleteForm {
    items: Vec<DelItem>,
    history: bool,
    close_connections: bool,
    is_db: bool,
}

impl TaskForm for DeleteForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _page: usize, _out: &mut Out) {
        ui.label("Object to be deleted");
        grid_frame(ui, |ui| {
            egui::Grid::new("delete_objects").num_columns(5).striped(true).spacing([18.0, 4.0]).min_col_width(80.0).show(ui, |ui| {
                for h in ["Object Name", "Object Type", "Owner", "Status", "Message"] {
                    ui.strong(h);
                }
                ui.end_row();
                for it in &self.items {
                    ui.label(&it.name);
                    ui.label(it.kind);
                    ui.label(&it.owner);
                    ui.label("");
                    ui.label("");
                    ui.end_row();
                }
            });
        });
        ui.add_space(8.0);
        if self.is_db {
            ui.checkbox(&mut self.history, "Delete backup and restore history information for databases");
            ui.checkbox(&mut self.close_connections, "Close existing connections");
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let mut out = Vec::new();
        for it in &self.items {
            if self.is_db {
                if self.history {
                    out.push(SStep { db: Some("msdb".into()), sql: format!("EXEC msdb.dbo.sp_delete_database_backuphistory @database_name = {}", lit(&it.name)) });
                }
                if self.close_connections {
                    out.push(SStep { db: None, sql: format!("ALTER DATABASE {} SET  SINGLE_USER WITH ROLLBACK IMMEDIATE", qi(&it.name)) });
                }
            }
            out.push(SStep { db: it.step.db.clone(), sql: it.step.sql.clone() });
        }
        Ok(out)
    }

    fn done(&self) -> String {
        match self.items.as_slice() {
            [one] => format!("Deleted {} '{}'.", one.kind.to_lowercase(), one.name),
            _ => "The objects were deleted.".into(),
        }
    }

    fn refresh(&self) -> Vec<Kind> {
        self.items.iter().map(|i| i.refresh.clone()).collect()
    }
}

// ----- Detach Database -------------------------------------------------------------

struct DetachForm {
    db: String,
    connections: u32,
    drop: bool,
    update_stats: bool,
}

impl TaskForm for DetachForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _page: usize, _out: &mut Out) {
        ui.label("Databases to detach:");
        grid_frame(ui, |ui| {
            egui::Grid::new("detach").num_columns(5).striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
                for h in ["Database Name", "Drop Connections", "Update Statistics", "Status", "Message"] {
                    ui.strong(h);
                }
                ui.end_row();
                ui.label(&self.db);
                ui.checkbox(&mut self.drop, "");
                ui.checkbox(&mut self.update_stats, "");
                let ready = self.connections == 0 || self.drop;
                ui.label(if ready { "Ready" } else { "Not ready" });
                ui.label(if self.connections > 0 { format!("{} Active connection(s)", self.connections) } else { String::new() });
                ui.end_row();
            });
        });
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let mut out = Vec::new();
        if self.drop {
            out.push(SStep { db: None, sql: format!("ALTER DATABASE {} SET  SINGLE_USER WITH ROLLBACK IMMEDIATE", qi(&self.db)) });
        }
        let checks = if self.update_stats { "false" } else { "true" };
        out.push(SStep { db: None, sql: format!("EXEC master.dbo.sp_detach_db @dbname = {}, @skipchecks = '{checks}'", lit(&self.db)) });
        Ok(out)
    }

    fn done(&self) -> String {
        format!("Database '{}' was detached.", self.db)
    }

    fn refresh(&self) -> Vec<Kind> {
        vec![Kind::DatabasesFolder]
    }
}

// ----- Shrink Database / Shrink File ----------------------------------------------------------

struct ShrinkFile {
    name: String,
    kind: String,
    filegroup: String,
    path: String,
    size: f64,
    used: f64,
}

struct ShrinkForm {
    db: String,
    files_mode: bool,
    files: Vec<ShrinkFile>,
    reorganize: bool,
    max_free: u32,
    file_type: String,
    file: usize,
    action: u8,
    target_mb: u32,
}

impl ShrinkForm {
    fn new(db: String, files_mode: bool, t: &Table) -> Self {
        let files: Vec<ShrinkFile> = (0..t.rows.len())
            .map(|r| ShrinkFile {
                name: t.get(r, "name").into(),
                kind: if t.get(r, "type_desc") == "LOG" { "Log".into() } else { "Data".into() },
                filegroup: t.get(r, "filegroup").into(),
                path: t.get(r, "physical_name").into(),
                size: t.get(r, "size_mb").parse().unwrap_or(0.0),
                used: t.get(r, "used_mb").parse().unwrap_or(0.0),
            })
            .collect();
        let target = files.first().map(|f| f.used.ceil() as u32).unwrap_or(0);
        Self { db, files_mode, files, reorganize: false, max_free: 0, file_type: "Data".into(), file: 0, action: 0, target_mb: target }
    }
}

impl TaskForm for ShrinkForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _page: usize, _out: &mut Out) {
        ui.label("The size of the database is reduced by shrinking individual files to release unallocated space.");
        ui.add_space(6.0);
        egui::Grid::new("shrink_db").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Database:");
            ui.add_enabled(false, egui::TextEdit::singleline(&mut self.db.clone()).desired_width(320.0));
            ui.end_row();
        });
        if !self.files_mode {
            let size: f64 = self.files.iter().map(|f| f.size).sum();
            let free: f64 = self.files.iter().map(|f| f.size - f.used).sum();
            section(ui, "Database size");
            egui::Grid::new("shrink_size").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                ui.label("Currently allocated space:");
                ui.label(format!("{size:.2} MB"));
                ui.end_row();
                ui.label("Available free space:");
                let pct = if size > 0.0 { free / size * 100.0 } else { 0.0 };
                ui.label(format!("{free:.2} MB ({pct:.0}%)"));
                ui.end_row();
            });
            section(ui, "Shrink action");
            ui.checkbox(&mut self.reorganize, "Reorganize files before releasing unused space. Selecting this option may affect performance.");
            ui.add_enabled_ui(self.reorganize, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.label("Maximum free space in files after shrinking:");
                    ui.add(egui::DragValue::new(&mut self.max_free).range(0..=99).suffix(" %"));
                });
            });
            return;
        }
        section(ui, "Database files and filegroups");
        egui::Grid::new("shrink_file").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("File type:");
            egui::ComboBox::from_id_salt("shrink_type").width(320.0).selected_text(&self.file_type).show_ui(ui, |ui| {
                for t in ["Data", "Log"] {
                    if ui.selectable_value(&mut self.file_type, t.to_string(), t).clicked() {
                        self.file = self.files.iter().position(|f| f.kind == t).unwrap_or(0);
                    }
                }
            });
            ui.end_row();
            let current = self.files.get(self.file);
            ui.label("Filegroup:");
            ui.add_enabled(false, egui::Label::new(current.map(|f| f.filegroup.as_str()).unwrap_or("")));
            ui.end_row();
            ui.label("File name:");
            let shown = current.map(|f| f.name.clone()).unwrap_or_default();
            egui::ComboBox::from_id_salt("shrink_name").width(320.0).selected_text(shown).show_ui(ui, |ui| {
                for (i, f) in self.files.iter().enumerate().filter(|(_, f)| f.kind == self.file_type) {
                    ui.selectable_value(&mut self.file, i, &f.name);
                }
            });
            ui.end_row();
            ui.label("Location:");
            ui.add_enabled(false, egui::Label::new(self.files.get(self.file).map(|f| f.path.as_str()).unwrap_or("")));
            ui.end_row();
            if let Some(f) = self.files.get(self.file) {
                ui.label("Currently allocated space:");
                ui.label(format!("{:.2} MB", f.size));
                ui.end_row();
                ui.label("Available free space:");
                let free = f.size - f.used;
                let pct = if f.size > 0.0 { free / f.size * 100.0 } else { 0.0 };
                ui.label(format!("{free:.2} MB ({pct:.0}%)"));
                ui.end_row();
            }
        });
        section(ui, "Shrink action");
        ui.radio_value(&mut self.action, 0, "Release unused space");
        ui.radio_value(&mut self.action, 1, "Reorganize pages before releasing unused space");
        let min = self.files.get(self.file).map(|f| f.used.ceil() as u32).unwrap_or(0);
        ui.add_enabled_ui(self.action == 1, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.label("Shrink file to:");
                ui.add(egui::DragValue::new(&mut self.target_mb).range(min..=u32::MAX).suffix(" MB"));
                ui.label(format!("(Minimum is {min} MB)"));
            });
        });
        ui.radio_value(&mut self.action, 2, "Empty file by migrating the data to other files in the same filegroup");
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let db = Some(self.db.clone());
        if !self.files_mode {
            let sql = if self.reorganize {
                format!("DBCC SHRINKDATABASE({}, {} )", lit(&self.db), self.max_free)
            } else {
                format!("DBCC SHRINKDATABASE({}, TRUNCATEONLY)", lit(&self.db))
            };
            return Ok(vec![SStep { db, sql }]);
        }
        let f = self.files.get(self.file).ok_or("Choose a file to shrink.")?;
        let arg = match self.action {
            0 => "TRUNCATEONLY".to_string(),
            1 => self.target_mb.to_string(),
            _ => "EMPTYFILE".to_string(),
        };
        Ok(vec![SStep { db, sql: format!("DBCC SHRINKFILE ({} , {arg})", lit(&f.name)) }])
    }

    fn done(&self) -> String {
        format!("Shrink of database '{}' completed.", self.db)
    }
}

// ----- Attach Databases ----------------------------------------------------------------

struct AttachRow {
    mdf: String,
    name: String,
    attach_as: String,
    owner: String,
    /// (original path, type, current path)
    files: Vec<(String, String, String)>,
}

struct AttachForm {
    rows: Vec<AttachRow>,
    path: String,
    selected: usize,
    default_owner: String,
}

impl TaskForm for AttachForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _page: usize, out: &mut Out) {
        ui.label("Databases to attach:");
        grid_frame(ui, |ui| {
            egui::Grid::new("attach_rows").num_columns(6).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in ["MDF File Location", "Database Name", "Attach As", "Owner", "Status", "Message"] {
                    ui.strong(h);
                }
                ui.end_row();
                for (i, r) in self.rows.iter_mut().enumerate() {
                    if ui.selectable_label(self.selected == i, &r.mdf).clicked() {
                        self.selected = i;
                    }
                    ui.label(&r.name);
                    ui.add(egui::TextEdit::singleline(&mut r.attach_as).desired_width(140.0));
                    ui.add(egui::TextEdit::singleline(&mut r.owner).desired_width(110.0));
                    ui.label("");
                    ui.label("");
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label("MDF file on the server:");
            ui.add(egui::TextEdit::singleline(&mut self.path).desired_width(360.0).hint_text("/var/opt/mssql/data/MyDb.mdf"));
            if ui.add_enabled(!self.path.trim().is_empty(), egui::Button::new("Add...")).clicked() {
                let p = lit(self.path.trim());
                out.fetch = Some((0, format!("DBCC CHECKPRIMARYFILE ({p}, 2) WITH NO_INFOMSGS;\nDBCC CHECKPRIMARYFILE ({p}, 3) WITH NO_INFOMSGS;")));
            }
            if ui.add_enabled(!self.rows.is_empty(), egui::Button::new("Remove")).clicked() && self.selected < self.rows.len() {
                self.rows.remove(self.selected);
                self.selected = 0;
            }
        });
        ui.add_space(8.0);
        let name = self.rows.get(self.selected).map(|r| r.name.clone()).unwrap_or_default();
        ui.label(format!("\"{name}\" database details:"));
        grid_frame(ui, |ui| {
            egui::Grid::new("attach_files").num_columns(4).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in ["Original File Name", "File Type", "Current File Path", "Message"] {
                    ui.strong(h);
                }
                ui.end_row();
                if let Some(r) = self.rows.get_mut(self.selected) {
                    for (orig, ty, cur) in &mut r.files {
                        ui.label(std::path::Path::new(orig.as_str()).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                        ui.label(ty.as_str());
                        ui.add(egui::TextEdit::singleline(cur).desired_width(320.0));
                        ui.label("");
                        ui.end_row();
                    }
                }
            });
        });
    }

    fn fetched(&mut self, _n: u32, r: Result<Vec<Table>, String>, out: &mut Out) {
        let tables = match r {
            Ok(t) => t,
            Err(e) => {
                out.notify = Some(format!("Could not read the file: {e}"));
                return;
            }
        };
        let props = tables.first().cloned().unwrap_or_default();
        let mut name = String::new();
        for r in 0..props.rows.len() {
            if props.get(r, "property").eq_ignore_ascii_case("Database name") {
                name = props.get(r, "value").to_string();
            }
        }
        let f = tables.get(1).cloned().unwrap_or_default();
        let files = (0..f.rows.len())
            .map(|r| {
                let path = f.get(r, "filename").trim().to_string();
                let status: u32 = f.get(r, "status").parse().unwrap_or(0);
                let ty = if status & 0x40 != 0 || path.to_lowercase().ends_with(".ldf") { "Log" } else { "Data" };
                (path.clone(), ty.to_string(), path)
            })
            .collect();
        let mdf = self.path.trim().to_string();
        if name.is_empty() {
            name = std::path::Path::new(&mdf).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        self.rows.push(AttachRow { mdf, attach_as: name.clone(), name, owner: self.default_owner.clone(), files });
        self.selected = self.rows.len() - 1;
        self.path.clear();
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        if self.rows.is_empty() {
            return Err("Add the primary data file (.mdf) of a database to attach.".into());
        }
        let mut out = Vec::new();
        for r in &self.rows {
            let files: Vec<String> = r.files.iter().map(|(_, _, cur)| format!("( FILENAME = {} )", lit(cur))).collect();
            let files = if files.is_empty() { vec![format!("( FILENAME = {} )", lit(&r.mdf))] } else { files };
            out.push(SStep { db: None, sql: format!("CREATE DATABASE {} ON \n{}\n FOR ATTACH", qi(&r.attach_as), files.join(",\n")) });
            if !r.owner.trim().is_empty() {
                out.push(SStep { db: None, sql: format!("ALTER AUTHORIZATION ON DATABASE::{} TO {}", qi(&r.attach_as), qi(r.owner.trim())) });
            }
        }
        Ok(out)
    }

    fn done(&self) -> String {
        "The database was attached.".into()
    }

    fn refresh(&self) -> Vec<Kind> {
        vec![Kind::DatabasesFolder]
    }
}

// ----- Execute Procedure ---------------------------------------------------------------

struct ExecParam {
    name: String,
    ty: String,
    output: bool,
    null: bool,
    value: String,
}

struct ExecForm {
    db: String,
    full: String,
    function: bool,
    params: Vec<ExecParam>,
}

impl ExecForm {
    fn new(obj: ScriptObj, p: &Table, info: &Table) -> Self {
        let (db, full) = match &obj {
            ScriptObj::Object { db, schema, name, .. } => (db.clone(), format!("{}.{}", qi(schema), qi(name))),
            _ => (String::new(), String::new()),
        };
        let params = (0..p.rows.len())
            .map(|r| ExecParam {
                name: p.get(r, "name").into(),
                ty: crate::explorer::column_type(p.get(r, "type_name"), p.get(r, "max_length"), p.get(r, "precision"), p.get(r, "scale")),
                output: p.get(r, "is_output") == "1",
                null: false,
                value: String::new(),
            })
            .collect();
        let function = matches!(info.get(0, "type").trim(), "FN" | "IF" | "TF" | "FS" | "FT");
        Self { db, full, function, params }
    }

    fn literal(p: &ExecParam) -> String {
        if p.null {
            return "NULL".into();
        }
        let ty = p.ty.to_lowercase();
        let numeric = ["int", "bigint", "smallint", "tinyint", "bit", "decimal", "numeric", "float", "real", "money", "smallmoney"].iter().any(|t| ty.starts_with(t));
        if numeric && !p.value.trim().is_empty() {
            p.value.trim().to_string()
        } else if ty.starts_with('n') || ty.contains("xml") || ty.contains("sql_variant") {
            lit(&p.value)
        } else {
            format!("'{}'", p.value.replace('\'', "''"))
        }
    }

    fn script(&self) -> String {
        let mut s = format!("USE {}\nGO\n\n", qi(&self.db));
        if self.function {
            let args: Vec<String> = self.params.iter().map(Self::literal).collect();
            s.push_str(&format!("SELECT {}({})\n\nGO\n", self.full, args.join(", ")));
            return s;
        }
        let outs: Vec<&ExecParam> = self.params.iter().filter(|p| p.output).collect();
        let mut decl = vec!["@return_value int".to_string()];
        decl.extend(outs.iter().map(|p| format!("{} {}", p.name, p.ty)));
        s.push_str(&format!("DECLARE\t{}\n\n", decl.join(",\n\t\t")));
        for p in &outs {
            if !p.null && !p.value.is_empty() {
                s.push_str(&format!("SELECT\t{} = {}\n\n", p.name, Self::literal(p)));
            }
        }
        let args: Vec<String> = self
            .params
            .iter()
            .map(|p| if p.output { format!("{n} = {n} OUTPUT", n = p.name) } else { format!("{} = {}", p.name, Self::literal(p)) })
            .collect();
        s.push_str(&format!("EXEC\t@return_value = {}", self.full));
        if !args.is_empty() {
            s.push_str(&format!("\n\t\t{}", args.join(",\n\t\t")));
        }
        s.push_str("\n\n");
        if !outs.is_empty() {
            let sel: Vec<String> = outs.iter().map(|p| format!("{} as N'{}'", p.name, p.name)).collect();
            s.push_str(&format!("SELECT\t{}\n\n", sel.join(",\n\t\t")));
        }
        s.push_str("SELECT\t'Return Value' = @return_value\n\nGO\n");
        s
    }
}

impl TaskForm for ExecForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _page: usize, _out: &mut Out) {
        ui.label("Parameters:");
        grid_frame(ui, |ui| {
            egui::Grid::new("exec_params").num_columns(5).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
                for h in ["Parameter", "Data Type", "Output Parameter", "Pass Null Value", "Value"] {
                    ui.strong(h);
                }
                ui.end_row();
                for p in &mut self.params {
                    ui.label(&p.name);
                    ui.label(&p.ty);
                    ui.label(if p.output { "Yes" } else { "No" });
                    ui.checkbox(&mut p.null, "");
                    ui.add_enabled(!p.null, egui::TextEdit::singleline(&mut p.value).desired_width(220.0));
                    ui.end_row();
                }
            });
        });
        if self.params.is_empty() {
            ui.weak("This procedure has no parameters.");
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        Ok(Vec::new())
    }

    fn ok_script(&self) -> Option<String> {
        Some(self.script())
    }
}

// ----- Back Up Database ----------------------------------------------------------------

struct BackupForm {
    dbs: Vec<(String, String)>,
    db: String,
    kind: u8,
    copy_only: bool,
    paths: Vec<String>,
    selected_path: usize,
    new_path: String,
    overwrite: bool,
    check_expiry: bool,
    verify: bool,
    checksum: bool,
    continue_on_error: bool,
    tail: bool,
    name: String,
    description: String,
    expire_days: u32,
    compression: u8,
    default_dir: String,
}

impl BackupForm {
    fn new(db: String, dbs: &Table, info: &Table) -> Self {
        let dbs: Vec<(String, String)> = (0..dbs.rows.len()).map(|r| (dbs.get(r, "name").to_string(), dbs.get(r, "recovery_model_desc").to_string())).collect();
        let dir = info.get(0, "path").to_string();
        let mut f = Self {
            dbs,
            db: db.clone(),
            kind: 0,
            copy_only: false,
            paths: Vec::new(),
            selected_path: 0,
            new_path: String::new(),
            overwrite: false,
            check_expiry: false,
            verify: false,
            checksum: false,
            continue_on_error: false,
            tail: false,
            name: String::new(),
            description: String::new(),
            expire_days: 0,
            compression: 0,
            default_dir: dir,
        };
        f.reset_for_db();
        f
    }

    fn reset_for_db(&mut self) {
        let sep = if self.default_dir.contains('\\') { "\\" } else { "/" };
        let dir = self.default_dir.trim_end_matches(['/', '\\']);
        self.paths = vec![format!("{dir}{sep}{}.bak", self.db)];
        self.name = format!("{}-{} Database Backup", self.db, self.type_word());
    }

    fn type_word(&self) -> &'static str {
        match self.kind {
            0 => "Full",
            1 => "Differential",
            _ => "Transaction Log",
        }
    }

    fn recovery(&self) -> String {
        self.dbs.iter().find(|(n, _)| *n == self.db).map(|(_, r)| r.clone()).unwrap_or_default()
    }
}

impl TaskForm for BackupForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General", "Media Options", "Backup Options"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, _out: &mut Out) {
        match page {
            0 => {
                section(ui, "Source");
                egui::Grid::new("backup_source").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Database:");
                    let before = self.db.clone();
                    egui::ComboBox::from_id_salt("backup_db").width(320.0).selected_text(&self.db).show_ui(ui, |ui| {
                        for (n, _) in &self.dbs {
                            ui.selectable_value(&mut self.db, n.clone(), n);
                        }
                    });
                    if before != self.db {
                        self.reset_for_db();
                    }
                    ui.end_row();
                    ui.label("Recovery model:");
                    ui.add_enabled(false, egui::TextEdit::singleline(&mut self.recovery()).desired_width(320.0));
                    ui.end_row();
                    ui.label("Backup type:");
                    let simple = self.recovery() == "SIMPLE";
                    let before = self.kind;
                    egui::ComboBox::from_id_salt("backup_type").width(320.0).selected_text(self.type_word()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.kind, 0, "Full");
                        ui.selectable_value(&mut self.kind, 1, "Differential");
                        ui.add_enabled_ui(!simple, |ui| {
                            ui.selectable_value(&mut self.kind, 2, "Transaction Log");
                        });
                    });
                    if before != self.kind {
                        self.name = format!("{}-{} Database Backup", self.db, self.type_word());
                    }
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut self.copy_only, "Copy-only backup");
                    ui.end_row();
                    ui.label("Backup component:");
                    ui.horizontal(|ui| {
                        let _ = ui.radio(true, "Database");
                        ui.add_enabled(false, egui::RadioButton::new(false, "Files and filegroups"));
                    });
                    ui.end_row();
                });
                section(ui, "Destination");
                ui.horizontal(|ui| {
                    ui.label("Back up to:");
                    egui::ComboBox::from_id_salt("backup_to").width(200.0).selected_text("Disk").show_ui(ui, |ui| {
                        let _ = ui.selectable_label(true, "Disk");
                        ui.add_enabled(false, egui::Button::new("URL"));
                    });
                });
                grid_frame(ui, |ui| {
                    ui.set_min_height(90.0);
                    for (i, p) in self.paths.iter().enumerate() {
                        if ui.selectable_label(self.selected_path == i, p).clicked() {
                            self.selected_path = i;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_path).desired_width(380.0).hint_text("Backup file path on the server"));
                    if ui.add_enabled(!self.new_path.trim().is_empty(), egui::Button::new("Add...")).clicked() {
                        self.paths.push(self.new_path.trim().to_string());
                        self.new_path.clear();
                    }
                    if ui.add_enabled(!self.paths.is_empty(), egui::Button::new("Remove")).clicked() && self.selected_path < self.paths.len() {
                        self.paths.remove(self.selected_path);
                        self.selected_path = 0;
                    }
                    ui.add_enabled(false, egui::Button::new("Contents"));
                });
            }
            1 => {
                section(ui, "Overwrite media");
                ui.radio_value(&mut self.overwrite, false, "Back up to the existing media set");
                ui.add_enabled_ui(!self.overwrite, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        ui.vertical(|ui| {
                            ui.radio_value(&mut self.overwrite, false, "Append to the existing backup set");
                            ui.checkbox(&mut self.check_expiry, "Check media set name and backup set expiration");
                        });
                    });
                });
                ui.radio_value(&mut self.overwrite, true, "Overwrite all existing backup sets");
                ui.add_enabled(false, egui::RadioButton::new(false, "Back up to a new media set, and erase all existing backup sets"));
                section(ui, "Reliability");
                ui.checkbox(&mut self.verify, "Verify backup when finished");
                ui.checkbox(&mut self.checksum, "Perform checksum before writing to media");
                ui.checkbox(&mut self.continue_on_error, "Continue on error");
                section(ui, "Transaction log");
                ui.add_enabled_ui(self.kind == 2, |ui| {
                    ui.radio_value(&mut self.tail, false, "Truncate the transaction log");
                    ui.radio_value(&mut self.tail, true, "Back up the tail of the log, and leave the database in the restoring state");
                });
                section(ui, "Tape drive");
                ui.add_enabled(false, egui::Checkbox::new(&mut false, "Unload the tape after backup"));
            }
            _ => {
                section(ui, "Backup set");
                egui::Grid::new("backup_set").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Name:");
                    ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(360.0));
                    ui.end_row();
                    ui.label("Description:");
                    ui.add(egui::TextEdit::singleline(&mut self.description).desired_width(360.0));
                    ui.end_row();
                    ui.label("Backup set will expire:");
                    ui.horizontal(|ui| {
                        ui.label("After:");
                        ui.add(egui::DragValue::new(&mut self.expire_days).range(0..=99999));
                        ui.label("days");
                    });
                    ui.end_row();
                });
                section(ui, "Compression");
                ui.horizontal(|ui| {
                    ui.label("Set backup compression:");
                    let label = ["Use the default server setting", "Compress backup", "Do not compress backup"];
                    egui::ComboBox::from_id_salt("backup_comp").width(260.0).selected_text(label[self.compression as usize % 3]).show_ui(ui, |ui| {
                        for (i, l) in label.iter().enumerate() {
                            ui.selectable_value(&mut self.compression, i as u8, *l);
                        }
                    });
                });
                section(ui, "Encryption");
                ui.add_enabled(false, egui::Checkbox::new(&mut false, "Encrypt backup"));
            }
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        if self.paths.is_empty() {
            return Err("Add at least one backup destination.".into());
        }
        let disks: Vec<String> = self.paths.iter().map(|p| format!("DISK = {}", lit(p))).collect();
        let what = if self.kind == 2 { "LOG" } else { "DATABASE" };
        let mut with = Vec::new();
        if self.kind == 1 {
            with.push("DIFFERENTIAL ".to_string());
        }
        if self.copy_only {
            with.push("COPY_ONLY".into());
        }
        if !self.description.is_empty() {
            with.push(format!(" DESCRIPTION = {}", lit(&self.description)));
        }
        if self.kind == 2 && self.tail {
            with.push(" NO_TRUNCATE ".into());
        }
        if self.expire_days > 0 {
            with.push(format!(" RETAINDAYS = {}", self.expire_days));
        }
        with.push("NOFORMAT".into());
        with.push(if self.overwrite { "INIT" } else { "NOINIT" }.into());
        with.push(format!(" NAME = {}", lit(&self.name)));
        with.push(if self.check_expiry { "NOSKIP" } else { "SKIP" }.into());
        with.push("NOREWIND".into());
        with.push("NOUNLOAD".into());
        match self.compression {
            1 => with.push(" COMPRESSION".into()),
            2 => with.push(" NO_COMPRESSION".into()),
            _ => {}
        }
        if self.checksum {
            with.push(" CHECKSUM".into());
        }
        if self.continue_on_error {
            with.push(" CONTINUE_AFTER_ERROR".into());
        }
        if self.kind == 2 && self.tail {
            with.push(" NORECOVERY ".into());
        }
        with.push(" STATS = 10".into());
        let mut out = vec![SStep { db: None, sql: format!("BACKUP {what} {} TO  {} WITH {}", qi(&self.db), disks.join(",  "), with.join(", ")) }];
        if self.verify {
            let n = lit(&self.db);
            let first = lit(&self.paths[0]);
            out.push(SStep {
                db: None,
                sql: format!(
                    "declare @backupSetId as int\nselect @backupSetId = position from msdb..backupset where database_name={n} and backup_set_id=(select max(backup_set_id) from msdb..backupset where database_name={n} )\n\
                     if @backupSetId is null begin raiserror(N'Verify failed. Backup information for database ''{}'' not found.', 16, 1) end\n\
                     RESTORE VERIFYONLY FROM  DISK = {first} WITH  FILE = @backupSetId,  NOUNLOAD,  NOREWIND",
                    self.db.replace('\'', "''")
                ),
            });
        }
        Ok(out)
    }

    fn done(&self) -> String {
        format!("The backup of database '{}' completed successfully.", self.db)
    }
}

// ----- Restore Database ------------------------------------------------------------------

#[derive(Clone)]
struct BackupSet {
    restore: bool,
    name: String,
    kind: String,
    server: String,
    database: String,
    position: String,
    first_lsn: String,
    last_lsn: String,
    checkpoint_lsn: String,
    full_lsn: String,
    start: String,
    finish: String,
    size: String,
    user: String,
    devices: Vec<String>,
}

struct RestoreFile {
    logical: String,
    kind: String,
    original: String,
    restore_as: String,
}

struct RestoreForm {
    from_device: bool,
    source_dbs: Vec<String>,
    source_db: String,
    device: String,
    dest: String,
    existing: Vec<(String, String)>,
    sets: Vec<BackupSet>,
    files: Vec<RestoreFile>,
    data_path: String,
    log_path: String,
    relocate: bool,
    replace: bool,
    keep_replication: bool,
    restricted: bool,
    recovery: u8,
    standby_file: String,
    tail: bool,
    tail_path: String,
    close_connections: bool,
    loaded_for: String,
}

impl RestoreForm {
    fn new(db: Option<String>, sources: &Table, paths: &Table, existing: &Table) -> Self {
        let source_dbs: Vec<String> = (0..sources.rows.len()).map(|r| sources.get(r, "name").to_string()).collect();
        let source_db = db.clone().filter(|d| source_dbs.contains(d)).or_else(|| source_dbs.first().cloned()).unwrap_or_default();
        let backup = paths.get(0, "backup_path").to_string();
        Self {
            from_device: source_dbs.is_empty(),
            source_db: source_db.clone(),
            source_dbs,
            device: String::new(),
            dest: db.unwrap_or(source_db),
            existing: (0..existing.rows.len()).map(|r| (existing.get(r, "name").to_string(), existing.get(r, "recovery_model_desc").to_string())).collect(),
            sets: Vec::new(),
            files: Vec::new(),
            data_path: paths.get(0, "data_path").to_string(),
            log_path: paths.get(0, "log_path").to_string(),
            relocate: false,
            replace: false,
            keep_replication: false,
            restricted: false,
            recovery: 0,
            standby_file: String::new(),
            tail: false,
            tail_path: backup,
            close_connections: false,
            loaded_for: String::new(),
        }
    }

    fn sets_sql(db: &str) -> String {
        format!(
            "SELECT bs.backup_set_id, bs.name, bs.type, bs.server_name, bs.database_name, bs.position, CAST(bs.first_lsn AS varchar(30)) AS first_lsn, \
             CAST(bs.last_lsn AS varchar(30)) AS last_lsn, CAST(bs.checkpoint_lsn AS varchar(30)) AS checkpoint_lsn, CAST(bs.database_backup_lsn AS varchar(30)) AS full_lsn, \
             CONVERT(varchar(30), bs.backup_start_date, 120) AS start_date, CONVERT(varchar(30), bs.backup_finish_date, 120) AS finish_date, bs.backup_size, bs.user_name, \
             CAST(bs.is_copy_only AS int) AS copy_only, mf.physical_device_name \
             FROM msdb.dbo.backupset bs JOIN msdb.dbo.backupmediafamily mf ON mf.media_set_id = bs.media_set_id \
             WHERE bs.database_name = {} ORDER BY bs.backup_finish_date, bs.backup_set_id, mf.family_sequence_number;\n\
             SELECT bf.backup_set_id, bf.logical_name, bf.file_type, bf.physical_name FROM msdb.dbo.backupfile bf \
             JOIN msdb.dbo.backupset bs ON bs.backup_set_id = bf.backup_set_id WHERE bs.database_name = {} ORDER BY bf.file_number;",
            lit(db),
            lit(db)
        )
    }

    fn device_sql(path: &str) -> String {
        format!("RESTORE HEADERONLY FROM DISK = {p};\nRESTORE FILELISTONLY FROM DISK = {p} WITH FILE = 1;", p = lit(path))
    }

    fn type_text(code: &str) -> &'static str {
        match code.trim() {
            "D" | "1" => "Full",
            "I" | "5" => "Differential",
            "L" | "2" => "Transaction Log",
            _ => "Other",
        }
    }

    fn sep(&self) -> &'static str {
        if self.data_path.contains('\\') { "\\" } else { "/" }
    }

    fn relocate_files(&mut self) {
        let sep = self.sep();
        for f in &mut self.files {
            let name = f.original.rsplit(['/', '\\']).next().unwrap_or(&f.original).to_string();
            let name = if self.dest.is_empty() { name } else { renamed(&name, &self.loaded_for, &self.dest) };
            let dir = if f.kind == "Log" { &self.log_path } else { &self.data_path };
            f.restore_as = format!("{}{sep}{name}", dir.trim_end_matches(['/', '\\']));
        }
    }
}

/// `AdventureWorks2022_log.ldf` restored as `Copy` becomes `Copy_log.ldf`.
fn renamed(file: &str, from: &str, to: &str) -> String {
    if !from.is_empty() && file.starts_with(from) { format!("{to}{}", &file[from.len()..]) } else { file.to_string() }
}

impl TaskForm for RestoreForm {
    fn pages(&self) -> Vec<&'static str> {
        vec!["General", "Files", "Options"]
    }

    fn ui(&mut self, ui: &mut egui::Ui, page: usize, out: &mut Out) {
        match page {
            0 => {
                section(ui, "Source");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.from_device, false, "Database:");
                    ui.add_enabled_ui(!self.from_device, |ui| {
                        egui::ComboBox::from_id_salt("restore_src").width(320.0).selected_text(&self.source_db).show_ui(ui, |ui| {
                            for d in &self.source_dbs {
                                ui.selectable_value(&mut self.source_db, d.clone(), d);
                            }
                        });
                    });
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.from_device, true, "Device:");
                    ui.add_enabled(self.from_device, egui::TextEdit::singleline(&mut self.device).desired_width(320.0).hint_text("Backup file on the server"));
                });
                let key = if self.from_device { format!("dev:{}", self.device.trim()) } else { format!("db:{}", self.source_db) };
                ui.horizontal(|ui| {
                    if ui.add_enabled(key.len() > 4, egui::Button::new("Read backup sets")).clicked() || (self.loaded_for.is_empty() && !self.from_device && !self.source_db.is_empty() && self.sets.is_empty() && out.fetch.is_none()) {
                        out.fetch = Some(if self.from_device { (2, Self::device_sql(self.device.trim())) } else { (1, Self::sets_sql(&self.source_db)) });
                        self.loaded_for = if self.from_device { String::new() } else { self.source_db.clone() };
                        if !self.from_device {
                            self.dest = self.source_db.clone();
                        }
                    }
                });
                section(ui, "Destination");
                egui::Grid::new("restore_dest").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    ui.label("Database:");
                    egui::ComboBox::from_id_salt("restore_dest_db").width(320.0).selected_text(&self.dest).show_ui(ui, |ui| {
                        for (d, _) in &self.existing {
                            ui.selectable_value(&mut self.dest, d.clone(), d);
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.add(egui::TextEdit::singleline(&mut self.dest).desired_width(320.0).hint_text("or type a new database name"));
                    ui.end_row();
                    ui.label("Restore to:");
                    let last = self.sets.iter().rev().find(|s| s.restore).map(|s| format!("The last backup taken ({})", s.finish)).unwrap_or_default();
                    ui.add_enabled(false, egui::Label::new(last));
                    ui.end_row();
                });
                section(ui, "Restore plan");
                ui.label("Backup sets to restore:");
                grid_frame(ui, |ui| {
                    egui::ScrollArea::horizontal().id_salt("restore_sets").show(ui, |ui| {
                        egui::Grid::new("restore_sets_grid").num_columns(15).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                            for h in ["Restore", "Name", "Component", "Type", "Server", "Database", "Position", "First LSN", "Last LSN", "Checkpoint LSN", "Full LSN", "Start Date", "Finish Date", "Size", "User Name"] {
                                ui.strong(h);
                            }
                            ui.end_row();
                            for s in &mut self.sets {
                                ui.checkbox(&mut s.restore, "");
                                ui.label(&s.name);
                                ui.label("Database");
                                ui.label(&s.kind);
                                ui.label(&s.server);
                                ui.label(&s.database);
                                ui.label(&s.position);
                                ui.label(&s.first_lsn);
                                ui.label(&s.last_lsn);
                                ui.label(&s.checkpoint_lsn);
                                ui.label(&s.full_lsn);
                                ui.label(&s.start);
                                ui.label(&s.finish);
                                ui.label(&s.size);
                                ui.label(&s.user);
                                ui.end_row();
                            }
                        });
                    });
                });
                if self.sets.is_empty() {
                    ui.weak("No backup sets read yet.");
                }
            }
            1 => {
                ui.label("Restore database files as:");
                let before = self.relocate;
                ui.checkbox(&mut self.relocate, "Relocate all files to folder");
                ui.add_enabled_ui(self.relocate, |ui| {
                    egui::Grid::new("restore_folders").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        ui.label("Data file folder:");
                        let a = ui.add(egui::TextEdit::singleline(&mut self.data_path).desired_width(360.0)).changed();
                        ui.end_row();
                        ui.label("Log file folder:");
                        let b = ui.add(egui::TextEdit::singleline(&mut self.log_path).desired_width(360.0)).changed();
                        ui.end_row();
                        if a || b {
                            self.relocate_files();
                        }
                    });
                });
                if self.relocate && !before {
                    self.relocate_files();
                }
                grid_frame(ui, |ui| {
                    egui::Grid::new("restore_files").num_columns(4).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                        for h in ["Logical File Name", "File Type", "Original File Name", "Restore As"] {
                            ui.strong(h);
                        }
                        ui.end_row();
                        for f in &mut self.files {
                            ui.label(&f.logical);
                            ui.label(&f.kind);
                            ui.label(&f.original);
                            ui.add(egui::TextEdit::singleline(&mut f.restore_as).desired_width(320.0));
                            ui.end_row();
                        }
                    });
                });
            }
            _ => {
                section(ui, "Restore options");
                ui.checkbox(&mut self.replace, "Overwrite the existing database (WITH REPLACE)");
                ui.checkbox(&mut self.keep_replication, "Preserve the replication settings (WITH KEEP_REPLICATION)");
                ui.checkbox(&mut self.restricted, "Restrict access to the restored database (WITH RESTRICTED_USER)");
                ui.horizontal(|ui| {
                    ui.label("Recovery state:");
                    let labels = ["RESTORE WITH RECOVERY", "RESTORE WITH NORECOVERY", "RESTORE WITH STANDBY"];
                    egui::ComboBox::from_id_salt("restore_recovery").width(260.0).selected_text(labels[self.recovery as usize % 3]).show_ui(ui, |ui| {
                        for (i, l) in labels.iter().enumerate() {
                            ui.selectable_value(&mut self.recovery, i as u8, *l);
                        }
                    });
                });
                if self.recovery == 2 {
                    ui.horizontal(|ui| {
                        ui.label("Standby file:");
                        ui.add(egui::TextEdit::singleline(&mut self.standby_file).desired_width(360.0));
                    });
                }
                section(ui, "Tail-Log backup");
                let exists_full = self.existing.iter().any(|(n, r)| *n == self.dest && r != "SIMPLE");
                ui.add_enabled_ui(exists_full, |ui| {
                    ui.checkbox(&mut self.tail, "Take tail-log backup before restore");
                    ui.horizontal(|ui| {
                        ui.label("Backup file:");
                        ui.add(egui::TextEdit::singleline(&mut self.tail_path).desired_width(360.0));
                    });
                });
                section(ui, "Server connections");
                ui.checkbox(&mut self.close_connections, "Close existing connections to destination database");
                section(ui, "Prompt");
                ui.add_enabled(false, egui::Checkbox::new(&mut false, "Prompt before restoring each backup"));
            }
        }
    }

    fn fetched(&mut self, n: u32, r: Result<Vec<Table>, String>, out: &mut Out) {
        let tables = match r {
            Ok(t) => t,
            Err(e) => {
                out.notify = Some(e);
                return;
            }
        };
        let a = tables.first().cloned().unwrap_or_default();
        let b = tables.get(1).cloned().unwrap_or_default();
        self.sets.clear();
        self.files.clear();
        if n == 1 {
            // One row per media family: group by backup set.
            let mut ids: Vec<String> = Vec::new();
            let mut sets: Vec<(String, BackupSet, bool)> = Vec::new();
            for r in 0..a.rows.len() {
                let id = a.get(r, "backup_set_id").to_string();
                if let Some(s) = sets.iter_mut().find(|s| s.0 == id) {
                    s.1.devices.push(a.get(r, "physical_device_name").to_string());
                    continue;
                }
                ids.push(id.clone());
                sets.push((
                    id,
                    BackupSet {
                        restore: false,
                        name: a.get(r, "name").into(),
                        kind: Self::type_text(a.get(r, "type")).into(),
                        server: a.get(r, "server_name").into(),
                        database: a.get(r, "database_name").into(),
                        position: a.get(r, "position").into(),
                        first_lsn: a.get(r, "first_lsn").into(),
                        last_lsn: a.get(r, "last_lsn").into(),
                        checkpoint_lsn: a.get(r, "checkpoint_lsn").into(),
                        full_lsn: a.get(r, "full_lsn").into(),
                        start: a.get(r, "start_date").into(),
                        finish: a.get(r, "finish_date").into(),
                        size: a.get(r, "backup_size").into(),
                        user: a.get(r, "user_name").into(),
                        devices: vec![a.get(r, "physical_device_name").to_string()],
                    },
                    a.get(r, "copy_only") == "1",
                ));
            }
            // The plan: the last full backup, its last differential, then the logs after.
            let lsn = |s: &str| s.parse::<u128>().unwrap_or(0);
            let Some(full) = sets.iter().rposition(|s| s.1.kind == "Full") else {
                out.notify = Some("No full backup of this database was found in the backup history.".into());
                return;
            };
            let full_ckpt = sets[full].1.checkpoint_lsn.clone();
            let mut base = full;
            if let Some(d) = sets.iter().enumerate().skip(full).filter(|(_, s)| s.1.kind == "Differential" && s.1.full_lsn == full_ckpt).map(|(i, _)| i).next_back() {
                base = d;
            }
            let mut plan = vec![full];
            if base != full {
                plan.push(base);
            }
            let mut last = lsn(&sets[base].1.last_lsn);
            for (i, s) in sets.iter().enumerate().skip(base) {
                if s.1.kind == "Transaction Log" && !s.2 && lsn(&s.1.last_lsn) > last && lsn(&s.1.first_lsn) <= last {
                    plan.push(i);
                    last = lsn(&s.1.last_lsn);
                }
            }
            let full_id = sets[full].0.clone();
            for i in plan {
                sets[i].1.restore = true;
            }
            self.sets = sets.into_iter().filter(|s| s.1.restore).map(|s| s.1).collect();
            for r in 0..b.rows.len() {
                if b.get(r, "backup_set_id") != full_id {
                    continue;
                }
                let original = b.get(r, "physical_name").to_string();
                self.files.push(RestoreFile {
                    logical: b.get(r, "logical_name").into(),
                    kind: if b.get(r, "file_type") == "L" { "Log".into() } else { "Rows Data".into() },
                    restore_as: original.clone(),
                    original,
                });
            }
            let _ = ids;
        } else {
            for r in 0..a.rows.len() {
                let kind = Self::type_text(a.get(r, "BackupType"));
                self.sets.push(BackupSet {
                    restore: r == 0 || kind != "Full",
                    name: a.get(r, "BackupName").into(),
                    kind: kind.into(),
                    server: a.get(r, "ServerName").into(),
                    database: a.get(r, "DatabaseName").into(),
                    position: a.get(r, "Position").into(),
                    first_lsn: a.get(r, "FirstLSN").into(),
                    last_lsn: a.get(r, "LastLSN").into(),
                    checkpoint_lsn: a.get(r, "CheckpointLSN").into(),
                    full_lsn: a.get(r, "DatabaseBackupLSN").into(),
                    start: a.get(r, "BackupStartDate").into(),
                    finish: a.get(r, "BackupFinishDate").into(),
                    size: a.get(r, "BackupSize").into(),
                    user: a.get(r, "UserName").into(),
                    devices: vec![self.device.trim().to_string()],
                });
            }
            if let Some(first) = self.sets.first() {
                self.loaded_for = first.database.clone();
                if self.dest.is_empty() {
                    self.dest = first.database.clone();
                }
            }
            for r in 0..b.rows.len() {
                let original = b.get(r, "PhysicalName").to_string();
                self.files.push(RestoreFile {
                    logical: b.get(r, "LogicalName").into(),
                    kind: if b.get(r, "Type") == "L" { "Log".into() } else { "Rows Data".into() },
                    restore_as: original.clone(),
                    original,
                });
            }
        }
        if self.loaded_for != self.dest && !self.dest.is_empty() {
            self.relocate = true;
            self.relocate_files();
        }
    }

    fn steps(&self) -> Result<Vec<SStep>, String> {
        let chosen: Vec<&BackupSet> = self.sets.iter().filter(|s| s.restore).collect();
        if chosen.is_empty() {
            return Err("Read the backup sets and tick at least one to restore.".into());
        }
        if self.dest.trim().is_empty() {
            return Err("Enter the name of the database to restore to.".into());
        }
        let dest = qi(self.dest.trim());
        let mut out = Vec::new();
        let exists = self.existing.iter().any(|(n, _)| n == self.dest.trim());
        if self.tail && exists {
            let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
            let sep = self.sep();
            let file = format!("{}{sep}{}_LogBackup_{stamp}.bak", self.tail_path.trim_end_matches(['/', '\\']), self.dest.trim());
            out.push(SStep {
                db: None,
                sql: format!(
                    "BACKUP LOG {dest} TO  DISK = {} WITH NOFORMAT, NOINIT,  NAME = {}, NOSKIP, NOREWIND, NOUNLOAD,  NORECOVERY ,  STATS = 5",
                    lit(&file),
                    lit(&format!("{}_LogBackup_{stamp}", self.dest.trim()))
                ),
            });
        }
        if self.close_connections && exists {
            out.push(SStep { db: None, sql: format!("ALTER DATABASE {dest} SET SINGLE_USER WITH ROLLBACK IMMEDIATE") });
        }
        for (i, s) in chosen.iter().enumerate() {
            let last = i + 1 == chosen.len();
            let what = if s.kind == "Transaction Log" { "LOG" } else { "DATABASE" };
            let disks: Vec<String> = s.devices.iter().map(|d| format!("DISK = {}", lit(d))).collect();
            let mut with = vec![format!(" FILE = {}", s.position)];
            if i == 0 {
                for f in &self.files {
                    if f.restore_as != f.original {
                        with.push(format!("  MOVE {} TO {}", lit(&f.logical), lit(&f.restore_as)));
                    }
                }
            }
            if self.keep_replication {
                with.push("  KEEP_REPLICATION".into());
            }
            if self.restricted {
                with.push("  RESTRICTED_USER".into());
            }
            if !last || self.recovery == 1 {
                with.push("  NORECOVERY".into());
            } else if self.recovery == 2 {
                with.push(format!("  STANDBY = {}", lit(&self.standby_file)));
            }
            with.push("  NOUNLOAD".into());
            if i == 0 && self.replace {
                with.push("  REPLACE".into());
            }
            with.push("  STATS = 5".into());
            out.push(SStep { db: None, sql: format!("RESTORE {what} {dest} FROM  {} WITH {}", disks.join(",  "), with.join(",")) });
        }
        if self.close_connections && exists {
            out.push(SStep { db: None, sql: format!("ALTER DATABASE {dest} SET MULTI_USER") });
        }
        Ok(out)
    }

    fn done(&self) -> String {
        format!("Database '{}' restored successfully.", self.dest.trim())
    }

    fn refresh(&self) -> Vec<Kind> {
        vec![Kind::DatabasesFolder]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_procedure_script_like_ssms() {
        let f = ExecForm {
            db: "AdventureWorks2022".into(),
            full: "[dbo].[uspGetBillOfMaterials]".into(),
            function: false,
            params: vec![
                ExecParam { name: "@StartProductID".into(), ty: "int".into(), output: false, null: false, value: "749".into() },
                ExecParam { name: "@CheckDate".into(), ty: "datetime".into(), output: false, null: true, value: String::new() },
                ExecParam { name: "@Out".into(), ty: "nvarchar(50)".into(), output: true, null: false, value: String::new() },
            ],
        };
        let s = f.script();
        assert!(s.starts_with("USE [AdventureWorks2022]\nGO\n\nDECLARE\t@return_value int,\n\t\t@Out nvarchar(50)\n\nEXEC\t@return_value = [dbo].[uspGetBillOfMaterials]\n\t\t@StartProductID = 749,\n\t\t@CheckDate = NULL,\n\t\t@Out = @Out OUTPUT\n\nSELECT\t@Out as N'@Out'\n\nSELECT\t'Return Value' = @return_value\n\nGO\n"), "{s}");
    }

    #[test]
    fn backup_statement_like_ssms() {
        let dbs = Table { columns: vec!["name".into(), "recovery_model_desc".into()], rows: vec![vec![Some("AW".into()), Some("FULL".into())]] };
        let info = Table { columns: vec!["path".into()], rows: vec![vec![Some("/var/opt/mssql/data/".into())]] };
        let f = BackupForm::new("AW".into(), &dbs, &info);
        let s = f.steps().unwrap();
        assert_eq!(s[0].sql, "BACKUP DATABASE [AW] TO  DISK = N'/var/opt/mssql/data/AW.bak' WITH NOFORMAT, NOINIT,  NAME = N'AW-Full Database Backup', SKIP, NOREWIND, NOUNLOAD,  STATS = 10");
    }

    #[test]
    fn restore_renames_files() {
        assert_eq!(renamed("AW_log.ldf", "AW", "Copy"), "Copy_log.ldf");
        assert_eq!(renamed("other.mdf", "AW", "Copy"), "other.mdf");
    }
}
