//! Modal dialogs: Connect to Server, Options, Go To Line, template parameters.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Id, Key, Layout, RichText};

use crate::app::{App, AppMsg, Confirm, apply_font_size};
use crate::db::{self, ConnectionInfo};
use crate::settings;
use crate::theme::{self, ThemeKind};

/// The OK / Cancel row along the bottom of a dialog, right-aligned and one
/// button high. A plain right-to-left layout takes all the height it is
/// offered, and in a dialog that sizes itself to its contents that makes the
/// dialog grow a little more every frame.
pub(crate) fn button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), add);
}

impl App {
    pub(crate) fn connect_dialog(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.connect
            && d.info.auth == db::Auth::Kerberos && d.principal.is_none() && !d.checking_principal {
                d.checking_principal = true;
                let tx = self.msg_tx.clone();
                self.rt.spawn_blocking(move || {
                    let _ = tx.send(AppMsg::Principal(crate::kerberos::current_principal()));
                });
            }
        let Some(d) = &mut self.connect else { return };
        let mut go = false;
        let mut cancel = false;
        let mut pick: Option<ConnectionInfo> = None;
        let mut forget: Option<String> = None;
        let recent = &self.settings.recent;
        let resp = egui::Modal::new(Id::unique("connect")).show(ctx, |ui| {
            ui.set_width(470.0);
            ui.label(RichText::new("Connect to Server").size(18.0));
            ui.add_space(8.0);
            egui::Grid::new("connect_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Server name:");
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut d.info.server).desired_width(244.0).hint_text(r"host, host\instance or host,port"));
                    if d.info.server.is_empty() && !r.has_focus() {
                        r.request_focus();
                    }
                    ui.menu_button("⏷", |ui| {
                        if recent.is_empty() {
                            ui.weak("No recent connections");
                        }
                        for c in recent {
                            ui.horizontal(|ui| {
                                if ui.button(c.display()).clicked() {
                                    pick = Some(c.clone());
                                    ui.close();
                                }
                                if ui.small_button("🗑").on_hover_text("Remove from list").clicked() {
                                    forget = Some(c.key());
                                }
                            });
                        }
                    });
                });
                ui.end_row();

                ui.label("Authentication:");
                egui::ComboBox::from_id_salt("auth").width(270.0).selected_text(d.info.auth.label()).show_ui(ui, |ui| {
                    for a in db::Auth::ALL {
                        ui.selectable_value(&mut d.info.auth, a, a.label());
                    }
                });
                ui.end_row();

                let kerberos = d.info.auth == db::Auth::Kerberos;
                let (user_label, user_hint, pw_hint) = match d.info.auth {
                    db::Auth::Kerberos => (
                        "User name:",
                        match &d.principal {
                            Some(Ok(p)) => p.clone(),
                            _ => "user@DOMAIN.COM".to_string(),
                        },
                        "blank = use current ticket",
                    ),
                    db::Auth::Windows => ("User name:", r"DOMAIN\user".to_string(), ""),
                    db::Auth::SqlServer => ("Login:", String::new(), ""),
                };
                ui.label(user_label);
                ui.add(egui::TextEdit::singleline(&mut d.info.user).hint_text(user_hint).desired_width(270.0));
                ui.end_row();

                ui.label("Password:");
                let pw = ui.add(egui::TextEdit::singleline(&mut d.info.password).password(true).hint_text(pw_hint).desired_width(270.0));
                if pw.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = true;
                }
                ui.end_row();

                ui.label("");
                ui.checkbox(&mut d.info.remember_password, "Remember password");
                ui.end_row();

                if kerberos {
                    ui.label("");
                    match &d.principal {
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.weak("Checking for a Kerberos ticket…");
                            });
                        }
                        Some(Ok(p)) => {
                            ui.label(RichText::new(format!("✔ Signed in to the domain as {p}")).color(Color32::from_rgb(56, 163, 82)));
                        }
                        Some(Err(e)) => {
                            let text = format!("No Kerberos ticket. Enter your domain user and password to sign in.\n{}", e.lines().next().unwrap_or(""));
                            ui.vertical(|ui| {
                                ui.set_max_width(300.0);
                                ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
                            });
                        }
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            egui::CollapsingHeader::new("More options").default_open(d.show_options).show(ui, |ui| {
                egui::Grid::new("connect_opts").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Connect to database:");
                    ui.add(egui::TextEdit::singleline(&mut d.info.database).hint_text("<default>").desired_width(240.0));
                    ui.end_row();
                    ui.label("Encryption:");
                    egui::ComboBox::from_id_salt("encrypt").width(240.0).selected_text(d.info.encrypt.label()).show_ui(ui, |ui| {
                        for e in db::Encrypt::ALL {
                            ui.selectable_value(&mut d.info.encrypt, e, e.label());
                        }
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.info.trust_cert, "Trust server certificate");
                    ui.end_row();
                    ui.label("Give up after:");
                    ui.add(egui::DragValue::new(&mut d.info.timeout_secs).range(1..=600).suffix(" seconds"));
                    ui.end_row();
                    ui.label("Application name:");
                    ui.add(egui::TextEdit::singleline(&mut d.info.app_name).desired_width(240.0));
                    ui.end_row();
                    if d.info.auth == db::Auth::Kerberos {
                        ui.label("Service principal (SPN):");
                        ui.add(egui::TextEdit::singleline(&mut d.info.spn).hint_text("automatic: MSSQLSvc/<fqdn>:<port>").desired_width(240.0));
                        ui.end_row();
                    }
                    ui.label("");
                    ui.horizontal(|ui| {
                        let mut use_color = d.info.color.is_some();
                        if ui.checkbox(&mut use_color, "Colour the status bar").changed() {
                            d.info.color = use_color.then_some([255, 200, 200]);
                        }
                        if let Some(c) = &mut d.info.color {
                            ui.color_edit_button_srgb(c).on_hover_text("Tints the query window status bar, e.g. red for production");
                        }
                    });
                    ui.end_row();
                });
            });
            ui.add_space(10.0);
            button_row(ui, |ui| {
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                let ok = !d.info.server.trim().is_empty();
                if ui.add_enabled(ok, egui::Button::new("Connect")).clicked() {
                    go = true;
                }
            });
        });
        if resp.should_close() {
            cancel = true;
        }
        if let (Some(mut p), Some(d)) = (pick, self.connect.as_mut()) {
            p.password.clear();
            let key = p.key();
            let remember = p.remember_password;
            d.info = p;
            d.principal = None;
            d.checking_principal = false;
            if remember {
                self.load_password(key);
            }
        }
        if let Some(key) = forget {
            self.settings.forget(&key);
            self.rt.spawn_blocking(move || settings::delete_password(&key));
        }
        if let Some(d) = self.connect.take_if(|d| go && !d.info.server.trim().is_empty()) {
            self.remember_connection(&d.info);
            match d.for_tab {
                Some(tab) => {
                    // Reuse an Object Explorer connection to the same server, or add one.
                    let key = d.info.key();
                    let existing = self.servers.iter().find(|s| s.session.info.key() == key).map(|s| s.id);
                    let server = existing.unwrap_or_else(|| self.connect_server(ctx, d.info.clone()));
                    if let Some(t) = self.tab_mut(tab) {
                        t.session = None;
                        t.database.clear();
                    }
                    let db = Some(d.info.database.clone()).filter(|d| !d.trim().is_empty());
                    self.attach_tab(ctx, tab, server, db);
                }
                None => {
                    let server = self.connect_server(ctx, d.info.clone());
                    if d.then_query {
                        self.new_query(ctx, Some(server), None, "");
                    }
                }
            }
        } else if cancel {
            self.connect = None;
        }
    }

    pub(crate) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.confirm else { return };
        let text = match c {
            Confirm::CloseTab(id) => {
                let name = self.tab(*id).map(|t| t.title.clone()).unwrap_or_default();
                format!("Save changes to the following items?\n\n{name}")
            }
            Confirm::Quit => "Some query windows have unsaved changes. Exit anyway?".to_string(),
        };
        let mut choice = None;
        egui::Modal::new(Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new("SQLCraft").strong());
            ui.add_space(6.0);
            ui.label(text);
            ui.add_space(12.0);
            button_row(ui, |ui| {
                if ui.button("Cancel").clicked() {
                    choice = Some(0);
                }
                match c {
                    Confirm::CloseTab(_) => {
                        if ui.button("No").clicked() {
                            choice = Some(1);
                        }
                        if ui.button("Yes").clicked() {
                            choice = Some(2);
                        }
                    }
                    Confirm::Quit => {
                        if ui.button("Exit").clicked() {
                            choice = Some(1);
                        }
                    }
                }
            });
        });
        let Some(choice) = choice else { return };
        let Some(c) = self.confirm.take() else { return };
        match (c, choice) {
            (_, 0) => {}
            (Confirm::CloseTab(id), 1) => self.close_tab(id),
            (Confirm::CloseTab(id), _) => self.save_tab(id, false),
            (Confirm::Quit, _) => {
                self.allow_quit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    pub(crate) fn options_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_options {
            return;
        }
        let mut close = false;
        let r = egui::Modal::new(Id::unique("options")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(RichText::new("Options").size(18.0));
            ui.add_space(8.0);
            egui::Grid::new("opts").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("Color theme:");
                egui::ComboBox::from_id_salt("theme").selected_text(self.settings.theme.label()).show_ui(ui, |ui| {
                    for t in ThemeKind::ALL {
                        if ui.selectable_value(&mut self.settings.theme, t, t.label()).clicked() {
                            theme::apply(ctx, t);
                        }
                    }
                });
                ui.end_row();
                ui.label("Font size:");
                if ui.add(egui::DragValue::new(&mut self.settings.font_size).range(9.0..=28.0).speed(0.2)).changed() {
                    apply_font_size(ctx, self.settings.font_size);
                }
                ui.end_row();
                ui.label("Default results:");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.settings.results_to_text, false, "Results as grid");
                    ui.radio_value(&mut self.settings.results_to_text, true, "Results as text");
                });
                ui.end_row();
                ui.label("Maximum rows per result:");
                ui.add(egui::DragValue::new(&mut self.settings.max_rows).range(100..=10_000_000).speed(1000));
                ui.end_row();
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Query Results > SQL Server > Results to Grid").strong());
            ui.checkbox(&mut self.settings.grid_headers, "Include column headers when copying or saving the results");
            ui.checkbox(&mut self.settings.retain_crlf, "Retain CR/LF on copy or save");
            ui.add_space(10.0);
            button_row(ui, |ui| {
                if ui.button("OK").clicked() {
                    close = true;
                }
            });
        });
        if close || r.should_close() {
            self.show_options = false;
            self.settings.save();
        }
    }

    pub(crate) fn goto_dialog(&mut self, ctx: &egui::Context) {
        let lines = self.current_tab().map_or(1, |t| t.sql.matches('\n').count() + 1);
        let Some(text) = &mut self.goto else { return };
        let mut go = None;
        let mut close = false;
        let r = egui::Modal::new(Id::unique("goto")).show(ctx, |ui| {
            ui.set_width(260.0);
            ui.label(RichText::new("Go To Line").strong());
            ui.add_space(6.0);
            ui.label(format!("Line number (1 - {lines}):"));
            let r = ui.text_edit_singleline(text);
            r.request_focus();
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                go = text.trim().parse::<usize>().ok();
            }
            ui.add_space(8.0);
            button_row(ui, |ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                if ui.button("OK").clicked() {
                    go = text.trim().parse::<usize>().ok();
                }
            });
        });
        if let Some(line) = go {
            if let Some(t) = self.current.and_then(|id| self.tab_mut(id)) {
                let at = crate::tsql::line_start(&t.sql, line.clamp(1, lines));
                t.set_selection = Some((at, at));
            }
            close = true;
        }
        if close || r.should_close() {
            self.goto = None;
        }
    }

    /// Object Explorer Filter Settings: a Property | Operator | Value grid,
    /// Clear Filter, and OK / Cancel.
    pub(crate) fn filter_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.filter_dialog else { return };
        let mut ok = false;
        let mut close = false;
        let r = egui::Modal::new(Id::unique("filter-settings")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new("Object Explorer Filter Settings").strong());
            ui.add_space(6.0);
            ui.label("Filter Criteria:");
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::Grid::new("filter-grid").num_columns(3).striped(true).min_col_width(120.0).show(ui, |ui| {
                    for h in ["Property", "Operator", "Value"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for (i, row) in d.filter.rows.iter_mut().enumerate() {
                        ui.label(row.property);
                        let ops = if row.property == "Creation Date" { crate::explorer::DATE_OPS } else { crate::explorer::TEXT_OPS };
                        egui::ComboBox::from_id_salt(("filter-op", i)).width(150.0).selected_text(row.op).show_ui(ui, |ui| {
                            for op in ops {
                                ui.selectable_value(&mut row.op, op, *op);
                            }
                        });
                        let two = matches!(row.op, "Between" | "Not between");
                        let hint = if row.property == "Creation Date" { "yyyy-mm-dd" } else { "" };
                        ui.horizontal(|ui| {
                            let w = if two { 110.0 } else { 240.0 };
                            ui.add(egui::TextEdit::singleline(&mut row.value).hint_text(hint).min_size(egui::vec2(w, 0.0)).desired_width(w));
                            if two {
                                ui.label("and");
                                ui.add(egui::TextEdit::singleline(&mut row.value2).hint_text(hint).min_size(egui::vec2(w, 0.0)).desired_width(w));
                            }
                        });
                        ui.end_row();
                    }
                });
            });
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Clear Filter").clicked() {
                    d.filter = crate::explorer::Filter::blank();
                    d.error = None;
                }
                button_row(ui, |ui| {
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui.button("OK").clicked() {
                        ok = true;
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                ok = true;
            }
        });
        if ok {
            match d.filter.condition("db") {
                Ok(_) => {
                    let (server, node, filter) = (d.server, d.node, d.filter.clone());
                    self.filter_dialog = None;
                    self.apply(ctx, crate::app::Action::SetFilter { server, node, filter: Some(filter) });
                    return;
                }
                Err(e) => d.error = Some(e),
            }
        }
        if close || r.should_close() {
            self.filter_dialog = None;
        }
    }

    pub(crate) fn template_params_dialog(&mut self, ctx: &egui::Context) {
        let Some((tab, params)) = &mut self.template_params else { return };
        let tab = *tab;
        let mut ok = false;
        let mut close = false;
        let r = egui::Modal::new(Id::unique("tparams")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new("Fill In Template Values").strong());
            ui.add_space(8.0);
            egui::Grid::new("tp").num_columns(3).striped(true).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.strong("Parameter");
                ui.strong("Type");
                ui.strong("Value");
                ui.end_row();
                for p in params.iter_mut() {
                    ui.label(&p.name);
                    ui.label(&p.ty);
                    ui.add(egui::TextEdit::singleline(&mut p.value).desired_width(240.0));
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            button_row(ui, |ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                if ui.button("OK").clicked() {
                    ok = true;
                }
            });
        });
        if ok {
            let values = params.clone();
            if let Some(t) = self.tab_mut(tab) {
                t.sql = crate::templates::fill(&t.sql, &values);
            }
            close = true;
        }
        if close || r.should_close() {
            self.template_params = None;
        }
    }

    pub(crate) fn about_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let r = egui::Modal::new(Id::unique("about")).show(ctx, |ui| {
            ui.label(RichText::new(format!("SQLCraft {}", env!("CARGO_PKG_VERSION"))).size(18.0));
            ui.label("A SQL Server tool for Linux.");
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
                    for (k, v) in [
                        ("F5 / Ctrl+E", "Execute (selection, or the whole script)"),
                        ("Ctrl+F5", "Check syntax"),
                        ("Alt+Break", "Stop the running query"),
                        ("Ctrl+N", "New query with current connection"),
                        ("Ctrl+O / Ctrl+S / Ctrl+Shift+S", "Open / Save / Save All"),
                        ("Ctrl+F4", "Close the query window"),
                        ("Ctrl+Tab", "Next query window"),
                        ("Ctrl+R", "Show / hide the results pane"),
                        ("Ctrl+D / Ctrl+T / Ctrl+Shift+F", "Results as grid / as text / to file"),
                        ("Ctrl+F / Ctrl+H / F3", "Find / Replace / Find next"),
                        ("Ctrl+G", "Go to line"),
                        ("Ctrl+K, Ctrl+C / Ctrl+K, Ctrl+U", "Comment / uncomment lines"),
                        ("Ctrl+Shift+U / Ctrl+Shift+L", "Make uppercase / lowercase"),
                        ("Tab / Shift+Tab", "Indent / outdent selected lines"),
                        ("Ctrl+Shift+M", "Fill in template values"),
                        ("Alt+F1", "sp_help on the selected object"),
                        ("Ctrl+1 / Ctrl+2", "sp_who / sp_lock"),
                        ("F8 / F4", "Servers / Properties"),
                        ("Ctrl+Alt+T / Ctrl+Alt+O", "Templates / Output"),
                        ("Shift+Alt+Enter", "Full screen"),
                    ] {
                        ui.monospace(k);
                        ui.label(v);
                        ui.end_row();
                    }
                });
            });
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                self.show_about = false;
            }
        });
        if r.should_close() {
            self.show_about = false;
        }
    }

    pub(crate) fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((text, error, at)) = &self.toast else { return };
        let at: Instant = *at;
        if at.elapsed() > Duration::from_secs(if *error { 10 } else { 4 }) {
            self.toast = None;
            return;
        }
        let mut close = false;
        egui::Area::new(Id::unique("toast")).anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -40.0]).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(440.0);
                ui.horizontal(|ui| {
                    let color = if *error { Color32::from_rgb(214, 66, 56) } else { Color32::from_rgb(56, 163, 82) };
                    ui.label(RichText::new(if *error { "⚠" } else { "✔" }).color(color));
                    ui.add(egui::Label::new(text.as_str()).wrap());
                    if ui.small_button("🗙").clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            self.toast = None;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

impl App {
    /// Query > Query Options...: the SET options this query window sends before each run.
    pub(crate) fn query_options_dialog(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.query_options else { return };
        let title = self.tabs.iter().find(|t| t.id == d.tab).map(|t| format!("Query Options - {}", t.title)).unwrap_or_else(|| "Query Options".into());
        let (mut ok, mut cancel) = (false, false);
        let resp = egui::Modal::new(Id::unique("query_options")).show(ctx, |ui| {
            ui.set_width(720.0);
            ui.label(RichText::new(title).size(16.0));
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    ui.label(RichText::new("Execution").strong());
                    for (i, p) in ["General", "Advanced", "ANSI"].iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            if ui.selectable_label(d.page == i, *p).clicked() {
                                d.page = i;
                            }
                        });
                    }
                    ui.label(RichText::new("Results").strong());
                    for (i, p) in ["Grid", "Text"].iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            if ui.selectable_label(d.page == i + 3, *p).clicked() {
                                d.page = i + 3;
                            }
                        });
                    }
                });
                ui.add_sized([8.0, 360.0], egui::Separator::default().vertical());
                ui.vertical(|ui| {
                    ui.set_min_height(360.0);
                    let o = &mut d.opts;
                    match d.page {
                        0 => {
                            ui.label("By default, SQL Server returns all rows and the full text of large columns. Use these options to limit results.");
                            ui.add_space(6.0);
                            egui::Grid::new("qo_general").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                                ui.label("SET ROWCOUNT:");
                                ui.add(egui::DragValue::new(&mut o.rowcount));
                                ui.end_row();
                                ui.label("SET TEXTSIZE:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut o.textsize));
                                    ui.label("bytes");
                                });
                                ui.end_row();
                                ui.label("Execution time-out:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut o.execution_timeout));
                                    ui.label("seconds");
                                });
                                ui.end_row();
                                ui.label("Batch separator:");
                                ui.add_enabled(false, egui::TextEdit::singleline(&mut "GO".to_string()).desired_width(80.0));
                                ui.end_row();
                            });
                        }
                        1 => {
                            ui.checkbox(&mut o.nocount, "SET NOCOUNT");
                            ui.checkbox(&mut o.noexec, "SET NOEXEC");
                            ui.add_enabled(false, egui::Checkbox::new(&mut false, "SET PARSEONLY"));
                            ui.checkbox(&mut o.concat_null_yields_null, "SET CONCAT_NULL_YIELDS_NULL");
                            ui.checkbox(&mut o.arithabort, "SET ARITHABORT");
                            ui.add_enabled(false, egui::Checkbox::new(&mut false, "SET SHOWPLAN_TEXT"));
                            ui.checkbox(&mut o.statistics_time, "SET STATISTICS TIME");
                            ui.checkbox(&mut o.statistics_io, "SET STATISTICS IO");
                            egui::Grid::new("qo_adv").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                                ui.label("SET TRANSACTION ISOLATION LEVEL:");
                                egui::ComboBox::from_id_salt("qo_iso").width(200.0).selected_text(o.isolation).show_ui(ui, |ui| {
                                    for l in ["READ UNCOMMITTED", "READ COMMITTED", "REPEATABLE READ", "SERIALIZABLE", "SNAPSHOT"] {
                                        ui.selectable_value(&mut o.isolation, l, l);
                                    }
                                });
                                ui.end_row();
                                ui.label("SET DEADLOCK_PRIORITY:");
                                egui::ComboBox::from_id_salt("qo_dl").width(200.0).selected_text(o.deadlock_priority).show_ui(ui, |ui| {
                                    for l in ["Low", "Normal", "High"] {
                                        ui.selectable_value(&mut o.deadlock_priority, l, l);
                                    }
                                });
                                ui.end_row();
                                ui.label("SET LOCK TIMEOUT:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut o.lock_timeout).range(-1..=i32::MAX));
                                    ui.label("milliseconds");
                                });
                                ui.end_row();
                            });
                            ui.checkbox(&mut o.xact_abort, "SET XACT_ABORT");
                        }
                        2 => {
                            ui.add_enabled(false, egui::Checkbox::new(&mut false, "SET ANSI_DEFAULTS"));
                            ui.checkbox(&mut o.quoted_identifier, "SET QUOTED_IDENTIFIER");
                            ui.add_enabled(false, egui::Checkbox::new(&mut true, "SET ANSI_NULL_DFLT_ON"));
                            ui.checkbox(&mut o.implicit_transactions, "SET IMPLICIT_TRANSACTIONS");
                            ui.checkbox(&mut o.cursor_close_on_commit, "SET CURSOR_CLOSE_ON_COMMIT");
                            ui.checkbox(&mut o.ansi_padding, "SET ANSI_PADDING");
                            ui.checkbox(&mut o.ansi_warnings, "SET ANSI_WARNINGS");
                            ui.checkbox(&mut o.ansi_nulls, "SET ANSI_NULLS");
                        }
                        _ => {
                            ui.label("Results options apply to all query windows and are set under Tools > Options.");
                        }
                    }
                });
            });
            ui.add_space(8.0);
            button_row(ui, |ui| {
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                if ui.button("OK").clicked() {
                    ok = true;
                }
                if ui.button("Reset").clicked() {
                    d.opts = crate::app::SetOptions::default();
                }
            });
        });
        if resp.should_close() {
            cancel = true;
        }
        if ok {
            let (tab, opts) = (d.tab, d.opts.clone());
            if let Some(t) = self.tab_mut(tab) {
                t.opts = opts;
            }
            self.query_options = None;
        } else if cancel {
            self.query_options = None;
        }
    }
}
