//! Login, user, role and object (table, view, procedure, function) properties dialogs, laid out as a page list
//! on the left, the page on the right, Script / OK / Cancel along the bottom.

use eframe::egui::{self, Color32, Id, RichText};

use crate::app::App;
use crate::security::{self, AddPerm, Choices, ExtProp, Form, LoginForm, ObjKind, ObjectForm, Perm, PermState, RoleForm, SchemaForm, SecDialog, UserForm};

const RED: Color32 = Color32::from_rgb(214, 66, 56);
const FIELD: f32 = 320.0;

impl App {
    pub(crate) fn security_dialog(&mut self, ctx: &egui::Context) {
        let pane = crate::theme::chrome(self.settings.theme).dialog_pane;
        let Some(server) = self.security.as_ref().map(|d| d.server) else { return };
        let (server_name, login) = self
            .server(server)
            .map(|s| (s.session.info.server.trim().to_string(), s.info.as_ref().map(|i| i.login.clone()).unwrap_or_default()))
            .unwrap_or_default();
        let Some(d) = &mut self.security else { return };
        let title = d.target.title();
        let (mut close, mut script, mut ok) = (false, false, false);
        let mut script_dest = crate::app::Dest::Window;
        let mut open = true;
        egui::Window::new(&title)
            .id(Id::unique(("security_dialog", d.id)))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([980.0, 640.0])
            .min_width(700.0)
            .min_height(460.0)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let SecDialog { form, page, loading, applying, error, add, mapping_row, new_member, .. } = &mut *d;
                let height = ui.available_height() - 44.0;
                let pages: Vec<&'static str> = form.as_ref().map(|f| f.pages().to_vec()).unwrap_or_default();
                ui.horizontal_top(|ui| {
                    ui.allocate_ui(egui::vec2(192.0, height), |ui| {
                        crate::tasks::left_pane_ui(ui, pane, &pages, page, true, &server_name, &login, *loading || *applying)
                    });
                    ui.vertical(|ui| {
                        ui.set_height(height);
                        let ready = form.is_some() && !*applying;
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(ready, |ui| {
                                ui.menu_button("📜 Script ▾", |ui| {
                                    for (label, dest) in [
                                        ("Script Action to New Query Window", crate::app::Dest::Window),
                                        ("Script Action to File", crate::app::Dest::File),
                                        ("Script Action to Clipboard", crate::app::Dest::Clipboard),
                                    ] {
                                        if ui.button(label).clicked() {
                                            script = true;
                                            script_dest = dest;
                                            ui.close();
                                        }
                                    }
                                    ui.add_enabled(false, egui::Button::new("Script Action to Job"));
                                });
                            });
                            crate::icons::text_button(ui, crate::icons::Icon::Help, "Help", "Help", false);
                        });
                        ui.separator();
                        if let Some(e) = error.as_ref() {
                            ui.add(egui::Label::new(RichText::new(e).color(RED)).wrap());
                            ui.separator();
                        }
                        if *loading {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("Loading...");
                            });
                        } else if let Some(f) = form.as_mut() {
                            let page = (*page).min(pages.len().saturating_sub(1));
                            egui::ScrollArea::both().id_salt("security_page").auto_shrink([false, false]).show(ui, |ui| {
                                ui.add_enabled_ui(!*applying, |ui| match f {
                                    Form::Login(f) => login_page(ui, f, page, add, mapping_row),
                                    Form::User(f) => user_page(ui, f, page, add),
                                    Form::Role(f) => role_page(ui, f, page, add, new_member),
                                    Form::Object(f) => object_page(ui, f, page, add),
                                    Form::Schema(f) => schema_page(ui, f, page),
                                });
                            });
                        }
                    });
                });
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_sized([80.0, 24.0], egui::Button::new("Cancel")).clicked() {
                        close = true;
                    }
                    let ready = form.is_some() && !*applying;
                    if ui.add_enabled(ready, egui::Button::new("OK").min_size(egui::vec2(80.0, 24.0))).clicked() {
                        ok = true;
                    }
                });
            });
        if !open && !d.applying {
            close = true;
        }
        if close {
            self.security = None;
            return;
        }
        if !(script || ok) {
            return;
        }
        let build = if script { Form::script_steps } else { Form::steps };
        let steps = match d.form.as_ref().map(build) {
            Some(Ok(steps)) => steps,
            Some(Err(e)) => {
                d.error = Some(e);
                return;
            }
            None => return,
        };
        let server = d.server;
        if ok && d.form.as_ref().is_some_and(Form::sends_password) {
            let unencrypted = self.server(server).is_some_and(|s| s.session.info.encrypt == crate::db::Encrypt::Off);
            if unencrypted {
                if let Some(d) = &mut self.security {
                    d.error = Some(
                        "This connection uses Encrypt: Off (login only), so the password would cross the network unencrypted. \
                         Reconnect with Encrypt set to Mandatory or Strict, or use Script and run it over an encrypted connection."
                            .into(),
                    );
                }
                return;
            }
        }
        if steps.is_empty() {
            if ok {
                self.security = None;
            } else {
                self.notify("Nothing has changed, so there is nothing to script.", false);
            }
        } else if script {
            let text = security::script_text(&steps);
            self.deliver(ctx, server, "master".into(), text, script_dest, false);
            if script_dest == crate::app::Dest::Window {
                self.notify("The script is in a new query window behind this dialog.", false);
            }
        } else {
            self.security_apply(security::exec_batch(&steps));
        }
    }
}

/// `SQL_LOGIN` -> "SQL login", `WINDOWS_GROUP` -> "Windows group".
fn pretty(type_desc: &str) -> String {
    let s = type_desc.to_lowercase().replace('_', " ");
    s.replace("sql ", "SQL ").replace("windows", "Windows").replace("external", "Microsoft Entra")
}

fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[String], blank: Option<&str>) {
    let shown = if value.is_empty() { blank.unwrap_or("").to_string() } else { value.clone() };
    egui::ComboBox::from_id_salt(id).width(FIELD).selected_text(shown).show_ui(ui, |ui| {
        if let Some(b) = blank {
            ui.selectable_value(value, String::new(), b);
        }
        for o in options {
            ui.selectable_value(value, o.clone(), o);
        }
    });
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).strong());
    ui.add_space(4.0);
}

// ----- Login --------------------------------------------------------------------

fn login_page(ui: &mut egui::Ui, f: &mut LoginForm, page: usize, add: &mut AddPerm, row: &mut usize) {
    match page {
        0 => login_general(ui, f),
        1 => {
            heading(ui, "Server roles");
            ui.weak("Server roles grant server-wide privileges. Every login is in public.");
            ui.add_space(6.0);
            for m in &mut f.server_roles {
                let public = m.name == "public";
                ui.add_enabled(!public, egui::Checkbox::new(&mut m.member, &m.name));
            }
        }
        2 => login_mapping(ui, f, row),
        3 => {
            heading(ui, "Server permissions");
            perms_ui(ui, &mut f.perms, &f.choices, add, "");
        }
        _ => {
            heading(ui, "Status");
            egui::Grid::new("login_status").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Allowed to connect:");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut f.connect, true, "Grant");
                    ui.radio_value(&mut f.connect, false, "Deny");
                });
                ui.end_row();
                ui.label("Login:");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut f.enabled, true, "Enabled");
                    ui.radio_value(&mut f.enabled, false, "Disabled");
                });
                ui.end_row();
                if !f.windows {
                    ui.label("Password sign-in:");
                    ui.add_enabled(f.orig.locked, egui::Checkbox::new(&mut f.locked, "Login is locked out"))
                        .on_disabled_hover_text("Only a locked-out login can be unlocked");
                    ui.end_row();
                }
            });
        }
    }
}

fn login_general(ui: &mut egui::Ui, f: &mut LoginForm) {
    heading(ui, "General");
    egui::Grid::new("login_general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Login name:");
        let hint = if f.windows { r"DOMAIN\user or DOMAIN\group" } else { "" };
        ui.add_enabled(f.is_new, egui::TextEdit::singleline(&mut f.name).desired_width(FIELD).hint_text(hint));
        ui.end_row();
        if f.is_new {
            ui.label("Authentication:");
            ui.vertical(|ui| {
                ui.radio_value(&mut f.windows, true, "Windows account");
                ui.radio_value(&mut f.windows, false, "SQL Server login with a password");
            });
        } else {
            ui.label("Type:");
            ui.label(pretty(&f.type_desc));
        }
        ui.end_row();
        if !f.windows {
            let hint = if f.is_new { "" } else { "leave blank to keep the current password" };
            ui.label("Password:");
            ui.add(egui::TextEdit::singleline(&mut f.password).password(true).desired_width(FIELD).hint_text(hint));
            ui.end_row();
            ui.label("Confirm password:");
            ui.add(egui::TextEdit::singleline(&mut f.confirm).password(true).desired_width(FIELD));
            ui.end_row();
            ui.label("");
            ui.vertical(|ui| {
                ui.checkbox(&mut f.check_policy, "Require a strong password (password policy)");
                if !f.check_policy {
                    f.check_expiration = false;
                }
                ui.add_enabled(f.check_policy, egui::Checkbox::new(&mut f.check_expiration, "Make the password expire"));
                let can_force = f.check_expiration && !f.password.is_empty();
                if !can_force {
                    f.must_change = false;
                }
                ui.add_enabled(can_force, egui::Checkbox::new(&mut f.must_change, "Ask for a new password at next sign-in"))
                    .on_disabled_hover_text("Needs an expiring password and a new password");
            });
            ui.end_row();
        }
        ui.label("Default database:");
        combo(ui, "login_db", &mut f.default_db, &f.databases, None);
        ui.end_row();
        ui.label("Default language:");
        combo(ui, "login_lang", &mut f.default_lang, &f.languages, Some("<default>"));
        ui.end_row();
    });
}

fn login_mapping(ui: &mut egui::Ui, f: &mut LoginForm, row: &mut usize) {
    heading(ui, "Databases this login can open");
    if f.mappings.is_empty() {
        ui.weak("There are no databases you can open.");
        return;
    }
    let login = f.name.clone();
    egui::Grid::new("login_map").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
        ui.strong("Open");
        ui.strong("Database");
        ui.strong("User");
        ui.strong("Default schema");
        ui.end_row();
        for (i, m) in f.mappings.iter_mut().enumerate() {
            let dbo = m.is_dbo();
            ui.add_enabled(!dbo, egui::Checkbox::without_text(&mut m.mapped));
            if ui.selectable_label(*row == i, &m.db).clicked() {
                *row = i;
            }
            ui.add_enabled(m.mapped && m.original_user.is_none(), egui::TextEdit::singleline(&mut m.user).desired_width(150.0).hint_text(login.as_str()));
            ui.add_enabled(m.mapped && !dbo, egui::TextEdit::singleline(&mut m.default_schema).desired_width(130.0).hint_text("dbo"));
            ui.end_row();
        }
    });
    ui.add_space(10.0);
    let Some(m) = f.mappings.get_mut(*row) else { return };
    heading(ui, &format!("Roles in {}", m.db));
    if m.is_dbo() {
        ui.weak("This login owns the database, so it maps to dbo, which can do everything in it.");
        return;
    }
    if !m.mapped {
        ui.weak("Tick Open above to give this login a user in this database.");
    }
    let can = m.mapped;
    for r in &mut m.roles {
        ui.add_enabled(can, egui::Checkbox::new(&mut r.member, &r.name));
    }
}

// ----- Database user ------------------------------------------------------------

fn user_page(ui: &mut egui::Ui, f: &mut UserForm, page: usize, add: &mut AddPerm) {
    match page {
        0 => {
            heading(ui, "General");
            egui::Grid::new("user_general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("User name:");
                ui.add_enabled(f.is_new, egui::TextEdit::singleline(&mut f.name).desired_width(FIELD));
                ui.end_row();
                if f.is_new {
                    ui.label("User type:");
                    egui::ComboBox::from_id_salt("user_type")
                        .width(FIELD)
                        .selected_text(if f.with_login { "SQL user with login" } else { "SQL user without login" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut f.with_login, true, "SQL user with login");
                            ui.selectable_value(&mut f.with_login, false, "SQL user without login");
                        });
                    ui.end_row();
                    if f.with_login {
                        ui.label("Login name:");
                        let before = f.login.clone();
                        combo(ui, "user_login", &mut f.login, &f.logins, None);
                        // Name the user after its login unless a name was typed.
                        if f.login != before && (f.name.is_empty() || f.name == before) {
                            f.name = f.login.clone();
                        }
                        ui.end_row();
                    }
                } else {
                    ui.label("Type:");
                    ui.label(pretty(&f.type_desc));
                    ui.end_row();
                    ui.label("Login name:");
                    ui.label(if f.login.is_empty() { "(none)" } else { f.login.as_str() });
                    ui.end_row();
                }
                ui.label("Default schema:");
                combo(ui, "user_schema", &mut f.default_schema, &f.choices.schemas, None);
                ui.end_row();
            });
        }
        1 => {
            heading(ui, "Schemas owned by this user");
            ui.weak("Ticking a schema makes this user its owner. To hand a schema to someone else, open that user.");
            ui.add_space(6.0);
            for s in &mut f.owned_schemas {
                ui.add_enabled(!s.original, egui::Checkbox::new(&mut s.member, &s.name));
            }
        }
        2 => {
            heading(ui, "Roles in this database");
            for r in &mut f.roles {
                ui.checkbox(&mut r.member, &r.name);
            }
        }
        _ => {
            heading(ui, "Permissions in this database");
            perms_ui(ui, &mut f.perms, &f.choices, add, &f.db);
        }
    }
}

// ----- Roles ------------------------------------------------------------------

fn role_page(ui: &mut egui::Ui, f: &mut RoleForm, page: usize, add: &mut AddPerm, new_member: &mut String) {
    if page == 1 {
        heading(ui, "Permissions");
        let db = f.db.clone().unwrap_or_default();
        perms_ui(ui, &mut f.perms, &f.choices, add, &db);
        return;
    }
    heading(ui, "General");
    egui::Grid::new("role_general").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Role name:");
        ui.add_enabled(f.is_new, egui::TextEdit::singleline(&mut f.name).desired_width(FIELD));
        ui.end_row();
        ui.label("Owner:");
        ui.add_enabled_ui(!f.fixed, |ui| combo(ui, "role_owner", &mut f.owner, &f.candidates, Some("<default>")));
        ui.end_row();
    });
    if f.fixed {
        ui.add_space(4.0);
        ui.weak("This is a fixed role: its permissions are built in, and only its members can change.");
    }
    ui.add_space(10.0);
    heading(ui, "Members of this role");
    let mut remove = None;
    if f.members.is_empty() {
        ui.weak("No members yet.");
    }
    egui::Grid::new("role_members").num_columns(2).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
        for (i, m) in f.members.iter().enumerate() {
            ui.label(m);
            if ui.small_button("Remove").clicked() {
                remove = Some(i);
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        f.members.remove(i);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let available: Vec<String> = f.candidates.iter().filter(|c| !f.members.contains(c)).cloned().collect();
        if !available.contains(new_member) {
            new_member.clear();
        }
        combo(ui, "role_add_member", new_member, &available, Some("Choose a member to add"));
        if ui.add_enabled(!new_member.is_empty(), egui::Button::new("Add")).clicked() {
            f.members.push(std::mem::take(new_member));
        }
    });
}

// ----- Permissions ---------------------------------------------------------------

fn perms_ui(ui: &mut egui::Ui, perms: &mut Vec<Perm>, choices: &Choices, add: &mut AddPerm, db: &str) {
    if perms.is_empty() {
        ui.weak("No explicit permissions. Add one below.");
    } else {
        egui::Grid::new("perms").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
            ui.strong("Securable");
            ui.strong("Permission");
            ui.strong("State");
            ui.end_row();
            for (i, p) in perms.iter_mut().enumerate() {
                ui.label(p.on.label(db));
                ui.label(&p.permission);
                let changed = p.state != p.original;
                let text = if changed { RichText::new(format!("{} •", p.state.label())).strong() } else { RichText::new(p.state.label()) };
                egui::ComboBox::from_id_salt(("perm_state", i)).width(120.0).selected_text(text).show_ui(ui, |ui| {
                    for s in PermState::ALL {
                        ui.selectable_value(&mut p.state, s, s.label());
                    }
                });
                ui.end_row();
            }
        });
        ui.weak("• changed. Revoke removes the permission.");
    }
    ui.add_space(10.0);
    heading(ui, "Add a permission");
    let classes = choices.classes();
    if add.class >= classes.len() {
        add.class = 0;
    }
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("add_class").width(90.0).selected_text(classes[add.class]).show_ui(ui, |ui| {
            for (i, c) in classes.iter().enumerate() {
                if ui.selectable_value(&mut add.class, i, *c).clicked() {
                    add.target = 0;
                    add.permission = 0;
                }
            }
        });
        let targets = choices.targets(add.class);
        if targets.is_empty() {
            ui.weak("Nothing of this kind in the database.");
            return;
        }
        if add.target >= targets.len() {
            add.target = 0;
        }
        egui::ComboBox::from_id_salt("add_target").width(190.0).selected_text(targets[add.target].label(db)).show_ui(ui, |ui| {
            for (i, t) in targets.iter().enumerate() {
                ui.selectable_value(&mut add.target, i, t.label(db));
            }
        });
        let list = choices.permissions(targets[add.target].class());
        if list.is_empty() {
            ui.weak("No permissions apply.");
            return;
        }
        if add.permission >= list.len() {
            add.permission = 0;
        }
        egui::ComboBox::from_id_salt("add_perm").width(210.0).selected_text(list[add.permission]).show_ui(ui, |ui| {
            for (i, p) in list.iter().enumerate() {
                ui.selectable_value(&mut add.permission, i, *p);
            }
        });
        if add.state == PermState::None {
            add.state = PermState::Grant;
        }
        egui::ComboBox::from_id_salt("add_state").width(100.0).selected_text(add.state.label()).show_ui(ui, |ui| {
            for s in [PermState::Grant, PermState::WithGrant, PermState::Deny] {
                ui.selectable_value(&mut add.state, s, s.label());
            }
        });
        if ui.button("Add").clicked() {
            security::add_perm(perms, targets[add.target].clone(), list[add.permission], add.state);
        }
    });
}

// ----- Tables, views, procedures and functions -------------------------------------

fn object_page(ui: &mut egui::Ui, f: &mut ObjectForm, page: usize, add: &mut AddPerm) {
    // Only tables have the Row Security page.
    let page = if f.kind != ObjKind::Table && page >= 2 { page + 1 } else { page };
    match page {
        0 => {
            heading(ui, "General");
            egui::Grid::new("object_general").num_columns(2).striped(true).spacing([16.0, 6.0]).show(ui, |ui| {
                for (label, value) in &f.general {
                    ui.label(*label);
                    ui.label(value);
                    ui.end_row();
                }
            });
        }
        1 => object_perms(ui, f, add),
        2 => {
            heading(ui, "Row-level security on this table");
            if f.filters.is_empty() {
                ui.weak("No row-level security policy filters or blocks rows of this table.");
                return;
            }
            egui::Grid::new("object_filters").num_columns(5).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                for h in ["Policy", "Kind", "Applies to", "Predicate", "On"] {
                    ui.strong(h);
                }
                ui.end_row();
                for r in &f.filters {
                    ui.label(&r.policy);
                    ui.label(&r.kind);
                    ui.label(if r.operation.is_empty() { "all" } else { r.operation.as_str() });
                    ui.add(egui::Label::new(RichText::new(&r.predicate).monospace()).wrap());
                    ui.label(if r.enabled { "Yes" } else { "No" });
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.weak("Policies are changed with CREATE / ALTER SECURITY POLICY in a query window.");
        }
        _ => object_props(ui, &mut f.props, f.kind.noun()),
    }
}

fn object_perms(ui: &mut egui::Ui, f: &mut ObjectForm, add: &mut AddPerm) {
    let noun = f.kind.noun().to_lowercase();
    heading(ui, &format!("Who can use this {noun}"));
    if f.perms.is_empty() {
        ui.weak(format!("No one has an explicit permission on this {noun}. Add one below."));
    } else {
        egui::Grid::new("object_perms").num_columns(4).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
            for h in ["User or role", "Permission", "Granted by", "State"] {
                ui.strong(h);
            }
            ui.end_row();
            for (i, p) in f.perms.iter_mut().enumerate() {
                ui.label(&p.grantee);
                ui.label(&p.perm.permission);
                ui.label(&p.grantor);
                let changed = p.perm.state != p.perm.original;
                let text = if changed { RichText::new(format!("{} •", p.perm.state.label())).strong() } else { RichText::new(p.perm.state.label()) };
                egui::ComboBox::from_id_salt(("object_perm_state", i)).width(120.0).selected_text(text).show_ui(ui, |ui| {
                    for s in PermState::ALL {
                        ui.selectable_value(&mut p.perm.state, s, s.label());
                    }
                });
                ui.end_row();
            }
        });
        ui.weak("• changed. Revoke removes the permission.");
    }
    if f.column_perms > 0 {
        ui.add_space(4.0);
        ui.weak(format!("{} column-level permission(s) are not listed here.", f.column_perms));
    }
    ui.add_space(10.0);
    heading(ui, "Add a permission");
    if f.principals.is_empty() || f.builtin.is_empty() {
        ui.weak("There are no users or roles to give permissions to.");
        return;
    }
    // `target` picks the user or role here; `permission` the permission.
    if add.target >= f.principals.len() {
        add.target = 0;
    }
    if add.permission >= f.builtin.len() {
        let usual = f.usual_permission();
        add.permission = f.builtin.iter().position(|p| p == usual).unwrap_or(0);
    }
    if add.state == PermState::None {
        add.state = PermState::Grant;
    }
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt("object_add_who").width(200.0).selected_text(&f.principals[add.target]).show_ui(ui, |ui| {
            for (i, p) in f.principals.iter().enumerate() {
                ui.selectable_value(&mut add.target, i, p);
            }
        });
        egui::ComboBox::from_id_salt("object_add_perm").width(190.0).selected_text(&f.builtin[add.permission]).show_ui(ui, |ui| {
            for (i, p) in f.builtin.iter().enumerate() {
                ui.selectable_value(&mut add.permission, i, p);
            }
        });
        egui::ComboBox::from_id_salt("object_add_state").width(100.0).selected_text(add.state.label()).show_ui(ui, |ui| {
            for s in [PermState::Grant, PermState::WithGrant, PermState::Deny] {
                ui.selectable_value(&mut add.state, s, s.label());
            }
        });
        if ui.button("Add").clicked() {
            let (who, perm) = (f.principals[add.target].clone(), f.builtin[add.permission].clone());
            f.add_perm(&who, &perm, add.state);
        }
    });
}

fn object_props(ui: &mut egui::Ui, props: &mut Vec<ExtProp>, noun: &str) {
    heading(ui, "Extended properties");
    ui.weak(format!("Name and value pairs stored with the {}, such as a description.", noun.to_lowercase()));
    ui.add_space(6.0);
    if !props.is_empty() {
        egui::Grid::new("object_props").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.strong("Name");
            ui.strong("Value");
            ui.label("");
            ui.end_row();
            for (i, p) in props.iter_mut().enumerate() {
                let is_new = p.original.is_none();
                ui.add_enabled(!p.delete && is_new, egui::TextEdit::singleline(&mut p.name).desired_width(170.0).id_salt(("prop_name", i)));
                ui.add_enabled(!p.delete, egui::TextEdit::singleline(&mut p.value).desired_width(300.0).id_salt(("prop_value", i)));
                let label = if p.delete { "Keep" } else { "Delete" };
                if ui.button(label).clicked() {
                    p.delete = !p.delete;
                }
                ui.end_row();
            }
        });
        ui.add_space(6.0);
    }
    if ui.button("Add a property").clicked() {
        props.push(ExtProp { name: String::new(), original: None, value: String::new(), delete: false });
    }
}

fn schema_page(ui: &mut egui::Ui, f: &mut SchemaForm, page: usize) {
    if page == 0 {
        heading(ui, "General");
        egui::Grid::new("schema_general").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Schema name:");
            ui.add_enabled(f.original.is_none(), egui::TextEdit::singleline(&mut f.name).desired_width(FIELD));
            ui.end_row();
            ui.label("Schema owner:");
            combo(ui, "schema_owner", &mut f.owner, &f.principals.clone(), Some(""));
            ui.end_row();
        });
    } else {
        object_props(ui, &mut f.props, "schema");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::{ObjPerm, Securable};

    fn form(kind: ObjKind) -> ObjectForm {
        ObjectForm {
            kind,
            db: "Shop".into(),
            schema: "dbo".into(),
            name: "vOrders".into(),
            general: vec![("Name", "vOrders".into()), ("Bound to its tables (schema binding)", "No".into())],
            perms: vec![ObjPerm {
                grantee: "app_read".into(),
                grantor: "dbo".into(),
                perm: Perm { on: Securable::Object { schema: "dbo".into(), name: "vOrders".into() }, permission: "SELECT".into(), original: PermState::Grant, state: PermState::Grant },
            }],
            column_perms: 0,
            principals: vec!["app_read".into(), "public".into()],
            builtin: vec!["SELECT".into(), "UPDATE".into()],
            filters: Vec::new(),
            props: vec![ExtProp { name: "MS_Description".into(), original: Some("x".into()), value: "x".into(), delete: false }],
        }
    }

    /// Lays the dialog out like `security_dialog` for many frames and returns the modal's size per frame.
    fn sizes(kind: ObjKind, page: usize) -> Vec<egui::Vec2> {
        let ctx = egui::Context::default();
        let mut f = Form::Object(form(kind));
        let mut add = AddPerm::default();
        let mut out = Vec::new();
        for _ in 0..30 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 1000.0))), ..Default::default() };
            let mut full = ctx.run_pass(input, |ctx| {
                let resp = egui::Modal::new(Id::unique("t")).show(ctx, |ui| {
                    ui.set_width(800.0);
                    ui.label(RichText::new("Table: dbo.Orders").size(18.0));
                    if let Form::Object(o) = &mut f {
                        object_page(ui, o, page, &mut add);
                    }
                    ui.add_space(10.0);
                    crate::dialogs::button_row(ui, |ui| {
                        let _ = ui.button("Cancel");
                        let _ = ui.button("OK");
                    });
                });
                out.push(resp.response.rect.size());
            });
            full.textures_delta.clear();
        }
        out
    }

    #[test]
    fn object_dialog_size_is_stable() {
        for kind in [ObjKind::Table, ObjKind::View, ObjKind::Procedure] {
            for page in 0..4 {
                let s = sizes(kind, page);
                assert_eq!(s[1], s[29], "{kind:?} page {page} keeps changing size");
                assert!(s[29].y < 700.0, "{kind:?} page {page} is {:?}", s[29]);
            }
        }
    }
}
