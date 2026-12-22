//! The SSMS-style shell: menu bar, toolbars, docked tool windows and the
//! status bar.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Color32, Id, Key, KeyboardShortcut, Layout, Modifiers, RichText, collapsing_header::CollapsingState,
};
use egui_dock::{DockArea, DockState, TabViewer, tab_viewer::OnCloseResponse};

use crate::app::{Action, App, Cmd, Confirm, Dest, Pane, Rename, ResultsMode, ScriptKind, ScriptObj, ServerState, node_ui_id};
use crate::explorer::{self, Kind, Node};
use crate::icons::{self, Icon};
use crate::security::Target;
use crate::templates::TEMPLATES;
use crate::theme;

/// Keyboard shortcuts, matching SSMS's defaults.
const KEYS: &[(Modifiers, Key, Cmd)] = &[
    (Modifiers::CTRL, Key::N, Cmd::NewQuery),
    (Modifiers::CTRL, Key::O, Cmd::OpenFile),
    (Modifiers::CTRL.plus(Modifiers::SHIFT), Key::S, Cmd::SaveAll),
    (Modifiers::CTRL, Key::S, Cmd::Save),
    (Modifiers::CTRL, Key::F4, Cmd::Close),
    (Modifiers::CTRL, Key::F5, Cmd::Parse),
    (Modifiers::NONE, Key::F5, Cmd::Execute),
    (Modifiers::CTRL, Key::E, Cmd::Execute),
    (Modifiers::ALT, Key::X, Cmd::Execute),
    (Modifiers::ALT, Key::Pause, Cmd::Cancel),
    (Modifiers::CTRL, Key::R, Cmd::ToggleResults),
    (Modifiers::CTRL, Key::D, Cmd::ResultsToGrid),
    (Modifiers::CTRL, Key::T, Cmd::ResultsToText),
    (Modifiers::CTRL.plus(Modifiers::SHIFT), Key::F, Cmd::ResultsToFile),
    (Modifiers::CTRL.plus(Modifiers::SHIFT), Key::M, Cmd::TemplateParams),
    (Modifiers::CTRL.plus(Modifiers::SHIFT), Key::U, Cmd::Upper),
    (Modifiers::CTRL.plus(Modifiers::SHIFT), Key::L, Cmd::Lower),
    (Modifiers::CTRL, Key::F, Cmd::Find),
    (Modifiers::CTRL, Key::H, Cmd::Replace),
    (Modifiers::NONE, Key::F3, Cmd::FindNext),
    (Modifiers::CTRL, Key::G, Cmd::GoTo),
    (Modifiers::NONE, Key::F8, Cmd::ShowObjectExplorer),
    (Modifiers::NONE, Key::F4, Cmd::ShowProperties),
    (Modifiers::CTRL.plus(Modifiers::ALT), Key::T, Cmd::ShowTemplates),
    (Modifiers::CTRL.plus(Modifiers::ALT), Key::O, Cmd::ShowOutput),
    (Modifiers::SHIFT.plus(Modifiers::ALT), Key::Enter, Cmd::FullScreen),
    (Modifiers::ALT, Key::F1, Cmd::SpHelp),
    (Modifiers::CTRL, Key::Num1, Cmd::SpWho),
    (Modifiers::CTRL, Key::Num2, Cmd::SpLock),
    (Modifiers::CTRL, Key::Tab, Cmd::NextDocument),
    (Modifiers::CTRL.plus(Modifiers::ALT), Key::A, Cmd::ActivityMonitor),
];

/// The shortcut shown next to a menu item.
fn shortcut_text(cmd: Cmd) -> &'static str {
    match cmd {
        Cmd::NewQuery => "Ctrl+N",
        Cmd::OpenFile => "Ctrl+O",
        Cmd::Save => "Ctrl+S",
        Cmd::SaveAll => "Ctrl+Shift+S",
        Cmd::Close => "Ctrl+F4",
        Cmd::Exit => "Alt+F4",
        Cmd::Undo => "Ctrl+Z",
        Cmd::Redo => "Ctrl+Y",
        Cmd::Cut => "Ctrl+X",
        Cmd::Copy => "Ctrl+C",
        Cmd::SelectAll => "Ctrl+A",
        Cmd::Find => "Ctrl+F",
        Cmd::Replace => "Ctrl+H",
        Cmd::FindNext => "F3",
        Cmd::GoTo => "Ctrl+G",
        Cmd::Comment => "Ctrl+K, Ctrl+C",
        Cmd::Uncomment => "Ctrl+K, Ctrl+U",
        Cmd::Upper => "Ctrl+Shift+U",
        Cmd::Lower => "Ctrl+Shift+L",
        Cmd::Indent => "Tab",
        Cmd::Unindent => "Shift+Tab",
        Cmd::ShowObjectExplorer => "F8",
        Cmd::ShowProperties => "F4",
        Cmd::ShowOutput => "Ctrl+Alt+O",
        Cmd::ShowTemplates => "Ctrl+Alt+T",
        Cmd::FullScreen => "Shift+Alt+Enter",
        Cmd::Execute => "F5",
        Cmd::Parse => "Ctrl+F5",
        Cmd::Cancel => "Alt+Break",
        Cmd::ResultsToGrid => "Ctrl+D",
        Cmd::ResultsToText => "Ctrl+T",
        Cmd::ResultsToFile => "Ctrl+Shift+F",
        Cmd::ToggleResults => "Ctrl+R",
        Cmd::TemplateParams => "Ctrl+Shift+M",
        Cmd::SpHelp => "Alt+F1",
        Cmd::SpWho => "Ctrl+1",
        Cmd::SpLock => "Ctrl+2",
        Cmd::NextDocument => "Ctrl+Tab",
        Cmd::ActivityMonitor => "Ctrl+Alt+A",
        _ => "",
    }
}

fn item(ui: &mut egui::Ui, label: &str, cmd: Cmd, enabled: bool, cmds: &mut Vec<Cmd>) {
    let b = egui::Button::new(label).shortcut_text(shortcut_text(cmd));
    if ui.add_enabled(enabled, b).clicked() {
        cmds.push(cmd);
        ui.close();
    }
}

/// An SSMS menu entry SQLCraft does not have yet, shown greyed out so the menus match.
fn not_yet(ui: &mut egui::Ui, label: &str, shortcut: &str) {
    ui.add_enabled(false, egui::Button::new(label).shortcut_text(shortcut));
}

fn check_item(ui: &mut egui::Ui, label: &str, cmd: Cmd, checked: bool, enabled: bool, cmds: &mut Vec<Cmd>) {
    let b = egui::Button::new(label).selected(checked).shortcut_text(shortcut_text(cmd));
    if ui.add_enabled(enabled, b).clicked() {
        cmds.push(cmd);
        ui.close();
    }
}

/// A greyed-out entry for SSMS features that are not built yet.
impl App {
    pub(crate) fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        #[cfg(feature = "test-hooks")]
        {
            self.test_expand_step(&ctx);
            if !self.test_clicks.is_empty() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
        #[cfg(feature = "test-hooks")]
        if let Some((at, chars)) = &mut self.test_type {
            if std::time::Instant::now() >= *at {
                match chars.pop_front() {
                    Some('\n') => self.inject.push(egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }),
                    Some(c @ '\u{E000}'..='\u{E006}') => {
                        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
                        let (k, m) = (egui::Key::ArrowDown, egui::Modifiers::NONE);
                        let ev = match c {
                            '\u{E000}' => egui::Event::Copy,
                            '\u{E001}' => key(egui::Key::C, egui::Modifiers::CTRL | egui::Modifiers::SHIFT),
                            '\u{E002}' => key(egui::Key::A, egui::Modifiers::COMMAND),
                            '\u{E003}' => key(k, m),
                            '\u{E004}' => key(k, egui::Modifiers::SHIFT),
                            '\u{E005}' => key(egui::Key::ArrowRight, m),
                            _ => key(egui::Key::ArrowRight, egui::Modifiers::SHIFT),
                        };
                        self.inject.push(ev);
                    }
                    Some(c) => self.inject.push(egui::Event::Text(c.to_string())),
                    None => self.test_type = None,
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        if !self.inject.is_empty() {
            let events = std::mem::take(&mut self.inject);
            ctx.input_mut(|i| i.events.extend(events));
        }
        self.pump(&ctx);
        let mut cmds = Vec::new();
        self.shortcuts(&ctx, &mut cmds);

        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_quit
            && self.tabs.iter().any(|t| t.dirty() && !t.sql.trim().is_empty() && t.path.is_some()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm = Some(Confirm::Quit);
            }

        let title = match self.current_tab() {
            Some(t) => format!("{} - SQLCraft", t.caption(self.server_name(t).as_deref())),
            None => "SQLCraft".to_string(),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));

        egui::Panel::top("menu").show(ui, |ui| {
            self.menu_bar(ui, &mut cmds);
            self.toolbars(ui, &mut cmds);
            ui.add_space(2.0);
        });
        self.main_status_bar(ui);

        let mut dock = std::mem::replace(&mut self.dock, DockState::new(Vec::new()));
        let mut viewer = Viewer { app: self, actions: Vec::new(), cmds: Vec::new() };
        let mut style = egui_dock::Style::from_egui(ui.style());
        let c = theme::chrome(viewer.app.settings.theme);
        style.tab_bar.bg_fill = c.frame;
        style.tab.inactive.bg_fill = c.tab_inactive;
        style.tab.hovered.bg_fill = c.tab_hover;
        style.tab.hovered.text_color = Color32::WHITE;
        style.tab.active.bg_fill = c.tool_title;
        style.tab.focused.bg_fill = c.tool_title_active;
        style.tab.focused.text_color = c.tree_selected_text;
        style.tab.tab_body.bg_fill = c.tool;
        egui::CentralPanel::no_frame().show(ui, |ui| {
            DockArea::new(&mut dock)
                .id(Id::unique("dock"))
                .style(style)
                .show_leaf_collapse_buttons(false)
                .show_leaf_close_all_buttons(false)
                .show_inside(ui, &mut viewer);
        });
        let Viewer { actions, cmds: pane_cmds, .. } = viewer;
        self.dock = dock;
        cmds.extend(pane_cmds);
        for a in actions {
            self.apply(&ctx, a);
        }
        for c in cmds {
            self.command(&ctx, c);
        }
        self.tidy_dock();

        self.connect_dialog(&ctx);
        self.confirm_dialog(&ctx);
        self.about_dialog(&ctx);
        self.options_dialog(&ctx);
        self.goto_dialog(&ctx);
        self.filter_dialog(&ctx);
        self.template_params_dialog(&ctx);
        self.security_dialog(&ctx);
        self.query_options_dialog(&ctx);
        self.task_dialogs(&ctx);
        self.toast_ui(&ctx);

        if self.tabs.iter().any(|t| t.running) {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context, cmds: &mut Vec<Cmd>) {
        if self.connect.is_some() || self.confirm.is_some() || self.goto.is_some() || self.template_params.is_some() || self.show_options || self.query_options.is_some() {
            return;
        }
        // Ctrl+K, Ctrl+C / Ctrl+K, Ctrl+U chords. Ctrl+C arrives as a Copy event.
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
            self.chord = Some(Instant::now());
        } else if let Some(t) = self.chord {
            if t.elapsed() > Duration::from_secs(3) {
                self.chord = None;
            } else {
                let copied = ctx.input_mut(|i| {
                    let had = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
                    i.events.retain(|e| !matches!(e, egui::Event::Copy));
                    had
                });
                if copied {
                    cmds.push(Cmd::Comment);
                    self.chord = None;
                } else if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::U)) {
                    cmds.push(Cmd::Uncomment);
                    self.chord = None;
                } else if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))) {
                    self.chord = None;
                }
            }
        }
        // Tab / Shift+Tab indent a multi-line selection instead of replacing it.
        if let Some(tab) = self.current_tab() {
            let focused = ctx.memory(|m| m.has_focus(tab.editor_id()));
            let multiline = tab.selection.is_some_and(|(a, b)| a != b && tab.sql.chars().skip(a).take(b - a).any(|c| c == '\n'));
            if focused && multiline {
                if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
                    cmds.push(Cmd::Unindent);
                } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                    cmds.push(Cmd::Indent);
                }
            } else if focused && ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
                cmds.push(Cmd::Unindent);
            }
        }
        for (m, k, cmd) in KEYS {
            if ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(*m, *k))) {
                cmds.push(*cmd);
            }
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, cmds: &mut Vec<Cmd>) {
        let has_tab = self.current.is_some();
        let (mode, show_results, running) =
            self.current_tab().map_or((ResultsMode::Grid, false, false), |t| (t.mode, t.show_results, t.running));
        let doc = self.current_tab().map(|t| t.title.clone()).unwrap_or_default();
        let has_server = !self.servers.is_empty();
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                ui.menu_button("New", |ui| {
                    not_yet(ui, "Project...", "Ctrl+Shift+N");
                    item(ui, "Query with Current Connection", Cmd::NewQuery, true, cmds);
                    ui.separator();
                    item(ui, "Database Engine Query", Cmd::NewEngineQuery, true, cmds);
                });
                ui.menu_button("Open", |ui| {
                    not_yet(ui, "Project/Solution...", "Ctrl+Shift+O");
                    not_yet(ui, "Folder...", "");
                    item(ui, "File...", Cmd::OpenFile, true, cmds);
                });
                ui.separator();
                item(ui, "Close", Cmd::Close, has_tab, cmds);
                not_yet(ui, "Close Solution", "");
                ui.separator();
                item(ui, "Connect Object Explorer...", Cmd::ConnectObjectExplorer, true, cmds);
                item(ui, "Disconnect Object Explorer", Cmd::DisconnectObjectExplorer, has_server, cmds);
                ui.separator();
                let name = if doc.is_empty() { "Selected Items".to_string() } else { doc.clone() };
                item(ui, &format!("Save {name}"), Cmd::Save, has_tab, cmds);
                item(ui, &format!("Save {name} As..."), Cmd::SaveAs, has_tab, cmds);
                item(ui, "Save All", Cmd::SaveAll, has_tab, cmds);
                let has_results = self.current_tab().is_some_and(|t| !t.results.is_empty());
                item(ui, "Save Results As...", Cmd::SaveResults, has_results, cmds);
                ui.separator();
                not_yet(ui, "Page Setup...", "");
                not_yet(ui, "Print...", "Ctrl+P");
                ui.separator();
                let recent = self.settings.recent_files.clone();
                ui.menu_button("Recent Files", |ui| {
                    if recent.is_empty() {
                        ui.add_enabled(false, egui::Button::new("(Empty)"));
                    }
                    for (i, p) in recent.iter().enumerate() {
                        if ui.button(format!("{} {}", i + 1, p.display())).clicked() {
                            self.open_recent(p.clone());
                            ui.close();
                        }
                    }
                });
                ui.separator();
                item(ui, "Exit", Cmd::Exit, true, cmds);
            });
            ui.menu_button("Edit", |ui| {
                item(ui, "Undo", Cmd::Undo, has_tab, cmds);
                item(ui, "Redo", Cmd::Redo, has_tab, cmds);
                ui.separator();
                item(ui, "Cut", Cmd::Cut, has_tab, cmds);
                item(ui, "Copy", Cmd::Copy, has_tab, cmds);
                not_yet(ui, "Paste", "Ctrl+V");
                ui.separator();
                item(ui, "Select All", Cmd::SelectAll, has_tab, cmds);
                ui.separator();
                ui.menu_button("Find and Replace", |ui| {
                    item(ui, "Quick Find", Cmd::Find, has_tab, cmds);
                    item(ui, "Quick Replace", Cmd::Replace, has_tab, cmds);
                    item(ui, "Find Next", Cmd::FindNext, has_tab, cmds);
                    not_yet(ui, "Find in Files", "Ctrl+Shift+F");
                    not_yet(ui, "Replace in Files", "Ctrl+Shift+H");
                });
                ui.menu_button("Go To", |ui| {
                    item(ui, "Go To Line...", Cmd::GoTo, has_tab, cmds);
                });
                ui.separator();
                ui.menu_button("IntelliSense", |ui| {
                    item(ui, "List Members", Cmd::Complete, has_tab, cmds);
                    item(ui, "Refresh Local Cache", Cmd::RefreshIntelliSense, true, cmds);
                });
                ui.menu_button("Advanced", |ui| {
                    item(ui, "Make Uppercase", Cmd::Upper, has_tab, cmds);
                    item(ui, "Make Lowercase", Cmd::Lower, has_tab, cmds);
                    ui.separator();
                    item(ui, "Increase Line Indent", Cmd::Indent, has_tab, cmds);
                    item(ui, "Decrease Line Indent", Cmd::Unindent, has_tab, cmds);
                    ui.separator();
                    item(ui, "Comment Selection", Cmd::Comment, has_tab, cmds);
                    item(ui, "Uncomment Selection", Cmd::Uncomment, has_tab, cmds);
                });
            });
            ui.menu_button("View", |ui| {
                item(ui, "Object Explorer", Cmd::ShowObjectExplorer, true, cmds);
                not_yet(ui, "Object Explorer Details", "F7");
                not_yet(ui, "Registered Servers", "Ctrl+Alt+G");
                item(ui, "Template Browser", Cmd::ShowTemplates, true, cmds);
                not_yet(ui, "Solution Explorer", "Ctrl+Alt+L");
                ui.separator();
                item(ui, "Properties Window", Cmd::ShowProperties, true, cmds);
                item(ui, "Output", Cmd::ShowOutput, true, cmds);
                ui.separator();
                item(ui, "Full Screen", Cmd::FullScreen, true, cmds);
            });
            if has_tab {
                ui.menu_button("Query", |ui| {
                    ui.menu_button("Connection", |ui| {
                        item(ui, "Connect...", Cmd::ChangeConnection, true, cmds);
                        item(ui, "Disconnect", Cmd::Disconnect, !running, cmds);
                        item(ui, "Disconnect All Queries", Cmd::DisconnectAllQueries, true, cmds);
                        item(ui, "Change Connection...", Cmd::ChangeConnection, true, cmds);
                    });
                    ui.separator();
                    item(ui, "Execute", Cmd::Execute, !running, cmds);
                    not_yet(ui, "Debug", "Alt+F5");
                    item(ui, "Cancel Executing Query", Cmd::Cancel, running, cmds);
                    item(ui, "Parse", Cmd::Parse, !running, cmds);
                    ui.separator();
                    not_yet(ui, "Display Estimated Execution Plan", "Ctrl+L");
                    not_yet(ui, "Include Actual Execution Plan", "Ctrl+M");
                    not_yet(ui, "Include Live Query Statistics", "");
                    not_yet(ui, "Include Client Statistics", "Shift+Alt+S");
                    ui.separator();
                    check_item(ui, "IntelliSense Enabled", Cmd::ToggleIntelliSense, self.settings.intellisense, true, cmds);
                    ui.menu_button("Results To", |ui| {
                        check_item(ui, "Results to Text", Cmd::ResultsToText, mode == ResultsMode::Text, true, cmds);
                        check_item(ui, "Results to Grid", Cmd::ResultsToGrid, mode == ResultsMode::Grid, true, cmds);
                        check_item(ui, "Results to File", Cmd::ResultsToFile, mode == ResultsMode::File, true, cmds);
                    });
                    check_item(ui, "Show Results Pane", Cmd::ToggleResults, show_results, true, cmds);
                    ui.separator();
                    not_yet(ui, "SQLCMD Mode", "");
                    item(ui, "Query Options...", Cmd::QueryOptions, true, cmds);
                    ui.separator();
                    item(ui, "Specify Values for Template Parameters...", Cmd::TemplateParams, true, cmds);
                    not_yet(ui, "Design Query in Editor...", "Ctrl+Shift+Q");
                });
            }
            ui.menu_button("Tools", |ui| {
                not_yet(ui, "SQL Server Profiler", "Ctrl+Alt+P");
                not_yet(ui, "Database Engine Tuning Advisor", "");
                ui.separator();
                item(ui, "Activity Monitor", Cmd::ActivityMonitor, has_server, cmds);
                ui.separator();
                not_yet(ui, "Code Snippets Manager...", "Ctrl+K, Ctrl+B");
                not_yet(ui, "External Tools...", "");
                ui.separator();
                not_yet(ui, "Import and Export Settings...", "");
                not_yet(ui, "Customize...", "");
                item(ui, "Options...", Cmd::Options, true, cmds);
            });
            ui.menu_button("Window", |ui| {
                item(ui, "Reset Window Layout", Cmd::ResetLayout, true, cmds);
                item(ui, "Close All Documents", Cmd::CloseAll, has_tab, cmds);
                item(ui, "Next Document", Cmd::NextDocument, has_tab, cmds);
                if !self.tabs.is_empty() {
                    ui.separator();
                }
                let docs: Vec<(u64, String)> = self.tabs.iter().map(|t| (t.id, t.caption(self.server_name(t).as_deref()))).collect();
                for (i, (id, caption)) in docs.into_iter().enumerate() {
                    if ui.add(egui::Button::new(format!("{} {caption}", i + 1)).selected(self.current == Some(id))).clicked() {
                        self.current = Some(id);
                        if let Some(path) = self.dock.find_tab(&Pane::Query(id)) {
                            let _ = self.dock.set_active_tab(path);
                        }
                        ui.close();
                    }
                }
            });
            ui.menu_button("Help", |ui| {
                item(ui, "Keyboard Shortcuts", Cmd::About, true, cmds);
                ui.separator();
                item(ui, "About", Cmd::About, true, cmds);
            });
        });
    }

    fn toolbars(&mut self, ui: &mut egui::Ui, cmds: &mut Vec<Cmd>) {
        let has_tab = self.current.is_some();
        let (running, mode, server, db) = self.current_tab().map_or((false, ResultsMode::Grid, None, String::new()), |t| {
            (t.running, t.mode, t.server.filter(|_| t.session.is_some()), t.database.clone())
        });
        let sep = |ui: &mut egui::Ui| {
            ui.add_space(3.0);
            ui.add(egui::Separator::default().vertical().spacing(2.0));
            ui.add_space(3.0);
        };
        // Standard toolbar.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.add_space(4.0);
            if icons::text_button(ui, Icon::NewQuery, "New Query", "New Query (Ctrl+N)", true) {
                cmds.push(Cmd::NewQuery);
            }
            if icons::tool_button(ui, Icon::Database, "Database Engine Query", true) {
                cmds.push(Cmd::NewEngineQuery);
            }
            sep(ui);
            if icons::tool_button(ui, Icon::Open, "Open File (Ctrl+O)", true) {
                cmds.push(Cmd::OpenFile);
            }
            if icons::tool_button(ui, Icon::Save, "Save (Ctrl+S)", has_tab) {
                cmds.push(Cmd::Save);
            }
            if icons::tool_button(ui, Icon::SaveAll, "Save All (Ctrl+Shift+S)", has_tab) {
                cmds.push(Cmd::SaveAll);
            }
            sep(ui);
            if icons::tool_button(ui, Icon::Undo, "Undo (Ctrl+Z)", has_tab) {
                cmds.push(Cmd::Undo);
            }
            if icons::tool_button(ui, Icon::Redo, "Redo (Ctrl+Y)", has_tab) {
                cmds.push(Cmd::Redo);
            }
            sep(ui);
            if icons::tool_button(ui, Icon::Server, "Object Explorer (F8)", true) {
                cmds.push(Cmd::ShowObjectExplorer);
            }
            if icons::tool_button(ui, Icon::Script, "Template Browser (Ctrl+Alt+T)", true) {
                cmds.push(Cmd::ShowTemplates);
            }
            if icons::tool_button(ui, Icon::Properties, "Properties Window (F4)", true) {
                cmds.push(Cmd::ShowProperties);
            }
            if icons::tool_button(ui, Icon::Job, "Activity Monitor (Ctrl+Alt+A)", !self.servers.is_empty()) {
                cmds.push(Cmd::ActivityMonitor);
            }

            // SQL Editor toolbar.
            sep(ui);
            let dbs = server.and_then(|s| self.server(s)).map(|s| s.databases.clone()).unwrap_or_default();
            let mut chosen = None;
            ui.add_enabled_ui(has_tab && !running && server.is_some(), |ui| {
                egui::ComboBox::from_id_salt("dbpick")
                    .width(150.0)
                    .selected_text(if db.is_empty() { String::new() } else { db.clone() })
                    .show_ui(ui, |ui| {
                        for d in &dbs {
                            if ui.selectable_label(*d == db, d).clicked() {
                                chosen = Some(d.clone());
                            }
                        }
                    })
                    .response
                    .on_hover_text("Available Databases (Ctrl+U)");
            });
            if let (Some(d), Some(id)) = (chosen, self.current) {
                self.change_database(id, d);
            }
            ui.add_space(4.0);
            if icons::text_button(ui, Icon::Execute, "Execute", "Execute (F5)", has_tab && !running) {
                cmds.push(Cmd::Execute);
            }
            if icons::tool_button(ui, Icon::Stop, "Cancel Executing Query (Alt+Break)", running) {
                cmds.push(Cmd::Cancel);
            }
            if icons::tool_button(ui, Icon::Parse, "Parse (Ctrl+F5)", has_tab && !running) {
                cmds.push(Cmd::Parse);
            }
            icons::tool_button(ui, Icon::EstimatedPlan, "Display Estimated Execution Plan (Ctrl+L)", false);
            if icons::tool_button(ui, Icon::QueryOptions, "Query Options...", has_tab) {
                cmds.push(Cmd::QueryOptions);
            }
            sep(ui);
            icons::tool_button(ui, Icon::ActualPlan, "Include Actual Execution Plan (Ctrl+M)", false);
            sep(ui);
            for (icon, tip, cmd, m) in [
                (Icon::ResultsText, "Results to Text (Ctrl+T)", Cmd::ResultsToText, ResultsMode::Text),
                (Icon::ResultsGrid, "Results to Grid (Ctrl+D)", Cmd::ResultsToGrid, ResultsMode::Grid),
                (Icon::ResultsFile, "Results to File (Ctrl+Shift+F)", Cmd::ResultsToFile, ResultsMode::File),
            ] {
                if has_tab && mode == m {
                    let r = ui.cursor();
                    let rect = egui::Rect::from_min_size(r.min, egui::vec2(22.0, 22.0));
                    ui.painter().rect_filled(rect, 0.0, ui.visuals().selection.bg_fill);
                }
                if icons::tool_button(ui, icon, tip, has_tab) {
                    cmds.push(cmd);
                }
            }
            sep(ui);
            for (icon, tip, cmd) in [
                (Icon::CommentOut, "Comment out the selected lines. (Ctrl+K, Ctrl+C)", Cmd::Comment),
                (Icon::Uncomment, "Uncomment the selected lines. (Ctrl+K, Ctrl+U)", Cmd::Uncomment),
                (Icon::Outdent, "Decrease Indent", Cmd::Unindent),
                (Icon::Indent, "Increase Indent", Cmd::Indent),
            ] {
                if icons::tool_button(ui, icon, tip, has_tab) {
                    cmds.push(cmd);
                }
            }
            sep(ui);
            if icons::tool_button(ui, Icon::TemplateValues, "Specify Values for Template Parameters (Ctrl+Shift+M)", has_tab) {
                cmds.push(Cmd::TemplateParams);
            }
        });
    }

    fn main_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(self.settings.theme);
        let running = self.tabs.iter().any(|t| t.running);
        let (line, col, ch) = self
            .current_tab()
            .and_then(|t| t.selection.map(|(_, b)| (t, b)))
            .map_or((1, 1, 1), |(t, b)| {
                let (l, c) = crate::tsql::line_col(&t.sql, b);
                let ch = t.sql.chars().take(b).collect::<String>().rsplit('\n').next().map_or(0, |s| s.chars().count()) + 1;
                (l, c, ch)
            });
        let bar = if running { theme::hex_rgb(0xCA5100) } else { p.status_bar };
        egui::Panel::bottom("statusbar")
            .exact_size(22.0)
            .frame(egui::Frame::new().fill(bar).inner_margin(egui::Margin::symmetric(8, 2)))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let text = if running { "Executing query..." } else { "Ready" };
                    ui.label(RichText::new(text).color(p.status_text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.current.is_some() {
                            ui.add_space(16.0);
                            ui.label(RichText::new("INS").color(p.status_text));
                            ui.add_space(30.0);
                            ui.label(RichText::new(format!("Ch {ch}")).color(p.status_text));
                            ui.add_space(30.0);
                            ui.label(RichText::new(format!("Col {col}")).color(p.status_text));
                            ui.add_space(30.0);
                            ui.label(RichText::new(format!("Ln {line}")).color(p.status_text));
                        }
                    });
                });
            });
    }

    // ----- Tool windows -------------------------------------------------

    fn object_explorer(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>, cmds: &mut Vec<Cmd>) {
        let c = theme::chrome(self.settings.theme);
        egui::Frame::new().fill(c.frame).inner_margin(egui::Margin::symmetric(2, 1)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                ui.menu_button("Connect ⏷", |ui| {
                    if ui.button("Database Engine...").clicked() {
                        cmds.push(Cmd::ConnectObjectExplorer);
                        ui.close();
                    }
                    ui.add_enabled(false, egui::Button::new("Analysis Services..."));
                    ui.add_enabled(false, egui::Button::new("Integration Services..."));
                    ui.add_enabled(false, egui::Button::new("Azure-SSIS Integration Runtime..."));
                });
                let sel = self.selected_node;
                if icons::tool_button(ui, Icon::Connect, "Connect Object Explorer", true) {
                    cmds.push(Cmd::ConnectObjectExplorer);
                }
                if icons::tool_button(ui, Icon::Disconnect, "Disconnect", sel.is_some())
                    && let Some((server, _)) = sel {
                        actions.push(Action::Disconnect { server });
                    }
                icons::tool_button(ui, Icon::Stop, "Stop", false);
                let can_filter = sel.and_then(|(sv, n)| self.servers.iter().find(|s| s.id == sv)?.root.find(n)).is_some_and(|n| explorer::filterable(&n.kind));
                if icons::tool_button(ui, Icon::Filter, "Filter", can_filter)
                    && let Some((server, node)) = sel {
                        actions.push(Action::FilterSettings { server, node });
                    }
                if icons::tool_button(ui, Icon::Refresh, "Refresh", sel.is_some())
                    && let Some((server, node)) = sel {
                        actions.push(Action::Refresh { server, node });
                    }
                if icons::tool_button(ui, Icon::CollapseAll, "Collapse All", !self.servers.is_empty()) {
                    actions.push(Action::CollapseAll);
                }
            });
        });
        let focused_tree = ui.ui_contains_pointer() || self.tree_focused;
        egui::Frame::new().fill(c.tool).show(ui, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().indent = 16.0;
                for s in &mut self.servers {
                    match &s.state {
                        ServerState::Connecting => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(format!("Connecting to {}...", s.session.info.server.trim()));
                            });
                        }
                        ServerState::Failed(_) => {}
                        ServerState::Connected => {
                            let mut ctx = TreeCtx { server: s.id, selected: &mut self.selected_node, rename: &mut self.renaming, actions, chrome: &c, focused: focused_tree };
                            node_ui(ui, &mut ctx, &mut s.root);
                        }
                    }
                }
            });
        });
        if ui.input(|i| i.pointer.any_pressed()) {
            self.tree_focused = ui.ui_contains_pointer();
        }
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        if self.props.node.is_none() {
            return;
        }
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.strong(&self.props.title);
        });
        ui.separator();
        if self.props.loading {
            ui.spinner();
            return;
        }
        let c = theme::chrome(self.settings.theme);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new(&self.props.category).strong()).default_open(true).show(ui, |ui| {
                egui::Grid::new("props").num_columns(2).striped(true).spacing([12.0, 3.0]).min_col_width(120.0).show(ui, |ui| {
                    for (k, v) in &self.props.rows {
                        ui.label(k);
                        ui.add(egui::Label::new(v).truncate()).on_hover_text(v);
                        ui.end_row();
                    }
                });
            });
            let _ = c;
        });
    }

    fn output(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Show output from:");
            egui::ComboBox::from_id_salt("output_from").selected_text("Object Explorer").show_ui(ui, |ui| {
                let _ = ui.selectable_label(true, "Object Explorer");
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Clear All").clicked() {
                    self.output.clear();
                }
            });
        });
        ui.separator();
        egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
            for line in &self.output {
                ui.add(egui::Label::new(RichText::new(line).monospace()).selectable(true));
            }
        });
    }

    fn template_browser(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("SQL Server Templates").strong());
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let mut folders: Vec<&str> = TEMPLATES.iter().map(|t| t.folder).collect();
            folders.dedup();
            for folder in folders {
                let id = ui.make_persistent_id(("tfolder", folder));
                CollapsingState::load_with_default_open(ui.ctx(), id, false)
                    .show_header(ui, |ui| {
                        icons::show(ui, Icon::Folder);
                        ui.label(folder);
                    })
                    .body(|ui| {
                        for (i, t) in TEMPLATES.iter().enumerate().filter(|(_, t)| t.folder == folder) {
                            let r = ui.horizontal(|ui| {
                                icons::show(ui, Icon::Script);
                                ui.selectable_label(false, t.name)
                            });
                            let r = r.inner;
                            if r.double_clicked() {
                                actions.push(Action::OpenTemplate(i));
                            }
                            r.context_menu(|ui| {
                                if ui.button("Open").clicked() {
                                    actions.push(Action::OpenTemplate(i));
                                    ui.close();
                                }
                            });
                        }
                    });
            }
        });
    }

    fn start_page(&mut self, ui: &mut egui::Ui, _cmds: &mut Vec<Cmd>) {
        // SSMS leaves the document area empty until a query window opens.
        let c = theme::chrome(self.settings.theme);
        ui.painter().rect_filled(ui.max_rect(), 0.0, c.frame);
        ui.allocate_space(ui.available_size());
    }
}

struct Viewer<'a> {
    app: &'a mut App,
    actions: Vec<Action>,
    cmds: Vec<Cmd>,
}

impl TabViewer for Viewer<'_> {
    type Tab = Pane;

    fn id(&mut self, tab: &mut Pane) -> Id {
        Id::unique(("pane", format!("{tab:?}")))
    }

    fn title(&mut self, tab: &mut Pane) -> egui::WidgetText {
        match tab {
            Pane::ObjectExplorer => "Object Explorer".into(),
            Pane::Properties => "Properties".into(),
            Pane::Output => "Output".into(),
            Pane::TemplateBrowser => "Template Browser".into(),
            Pane::Start => "".into(),
            Pane::Activity(id) => self.app.monitors.iter().find(|m| m.id == *id).map_or("Activity Monitor".into(), |m| m.title.clone().into()),
            Pane::EditRows(id) => self.app.editors.iter().find(|e| e.id == *id).map_or("Edit".into(), |e| e.caption().into()),
            Pane::Query(id) => match self.app.tab(*id) {
                Some(t) => t.caption(self.app.server_name(t).as_deref()).into(),
                None => "Query".into(),
            },
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Pane) {
        match tab {
            Pane::ObjectExplorer => self.app.object_explorer(ui, &mut self.actions, &mut self.cmds),
            Pane::Properties => self.app.properties(ui),
            Pane::Output => self.app.output(ui),
            Pane::TemplateBrowser => self.app.template_browser(ui, &mut self.actions),
            Pane::Start => self.app.start_page(ui, &mut self.cmds),
            Pane::Activity(id) => self.app.activity_pane(ui, *id),
            Pane::EditRows(id) => self.app.edit_rows_pane(ui, *id),
            Pane::Query(id) => {
                let id = *id;
                if ui.ui_contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
                    self.app.current = Some(id);
                }
                self.app.query_pane(ui, id);
            }
        }
    }

    fn on_close(&mut self, tab: &mut Pane) -> OnCloseResponse {
        if let Pane::Query(id) = tab
            && self.app.tab(*id).is_some_and(|t| t.dirty() && !t.sql.trim().is_empty()) {
                self.app.confirm = Some(Confirm::CloseTab(*id));
                return OnCloseResponse::Ignore;
            }
        OnCloseResponse::Close
    }

    fn is_closeable(&self, tab: &Pane) -> bool {
        !matches!(tab, Pane::Start)
    }

    fn scroll_bars(&self, _tab: &Pane) -> [bool; 2] {
        [false, false]
    }
}

// ----- Object Explorer tree ------------------------------------------------

struct TreeCtx<'a> {
    server: u64,
    selected: &'a mut Option<(u64, u64)>,
    rename: &'a mut Option<Rename>,
    actions: &'a mut Vec<Action>,
    chrome: &'a theme::Chrome,
    focused: bool,
}

/// One row of the tree: icon and label, highlighted like SSMS when selected.
fn tree_row(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, t: &TreeCtx) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_color = if selected && t.focused { t.chrome.tree_selected_text } else { ui.visuals().text_color() };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text_color);
    let size = egui::vec2(16.0 + 5.0 + galley.size().x + 6.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if selected {
        let fill = if t.focused { t.chrome.tree_selected } else { ui.visuals().widgets.inactive.bg_fill };
        ui.painter().rect_filled(rect, 0.0, fill);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let icon_rect = egui::Rect::from_min_size(egui::pos2(rect.min.x + 1.0, rect.center().y - 8.0), egui::vec2(16.0, 16.0));
    icons::paint(ui.painter(), icon_rect, icon, ui.visuals().dark_mode);
    ui.painter().galley(egui::pos2(rect.min.x + 21.0, rect.center().y - galley.size().y / 2.0), galley, text_color);
    resp
}

fn node_ui(ui: &mut egui::Ui, t: &mut TreeCtx, node: &mut Node) {
    let server = t.server;
    let is_selected = *t.selected == Some((server, node.id));
    let editing = t.rename.as_ref().is_some_and(|r| r.server == server && r.node == node.id);
    let header = |ui: &mut egui::Ui, node: &Node, t: &mut TreeCtx| {
        if editing && let Some(r) = t.rename.as_mut() {
            // Rename in place: Enter saves, Escape or clicking away cancels.
            let resp = ui.add(egui::TextEdit::singleline(&mut r.text).desired_width(240.0));
            if !r.focused {
                resp.request_focus();
                r.focused = true;
            } else if resp.lost_focus() {
                if ui.input(|i| i.key_pressed(Key::Enter)) {
                    t.actions.push(Action::Rename { server, node: node.id, to: r.text.clone() });
                }
                *t.rename = None;
            }
            return resp;
        }
        let r = tree_row(ui, node.kind.icon(), &node.label, is_selected, t);
        if r.clicked() || r.secondary_clicked() {
            *t.selected = Some((server, node.id));
        }
        if is_selected && ui.input(|i| i.key_pressed(Key::F2)) && ui.ctx().memory(|m| m.focused().is_none_or(|f| f == r.id)) {
            t.actions.push(Action::StartRename { server, node: node.id });
        }
        context_menu(&r, server, node, t.actions);
        r
    };
    if !node.kind.expandable() {
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().indent);
            let r = header(ui, node, t);
            if r.double_clicked() && !editing {
                if let Kind::Index { .. } = &node.kind {
                    t.actions.push(Action::Script { server, obj: ScriptObj::from_kind(&node.kind), kind: ScriptKind::Create, dest: Dest::Window });
                }
                if let Some(target) = security_target(&node.kind) {
                    t.actions.push(Action::Security { server, target });
                }
            }
        });
        return;
    }
    let state = CollapsingState::load_with_default_open(ui.ctx(), node_ui_id(server, node.id), false);
    if state.is_open() && node.children.is_none() && !node.loading {
        t.actions.push(Action::Expand { server, node: node.id });
    }
    let mut toggle = false;
    state
        .show_header(ui, |ui| {
            let r = header(ui, node, t);
            if r.double_clicked() && !editing {
                toggle = true;
            }
        })
        .body(|ui| {
            if node.loading {
                ui.horizontal(|ui| {
                    ui.add_space(ui.spacing().indent);
                    ui.weak("Loading items...");
                });
            }
            if let Some(e) = &node.error {
                ui.colored_label(Color32::from_rgb(220, 80, 70), e);
            }
            if let Some(children) = &mut node.children {
                for c in children {
                    node_ui(ui, t, c);
                }
            }
        });
    if toggle {
        let mut s = CollapsingState::load_with_default_open(ui.ctx(), node_ui_id(server, node.id), false);
        s.toggle(ui);
        s.store(ui.ctx());
    }
}

fn button(ui: &mut egui::Ui, label: &str) -> bool {
    let clicked = ui.button(label).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn disabled(ui: &mut egui::Ui, label: &str) {
    ui.add_enabled(false, egui::Button::new(label));
}

/// "CREATE To ▸ New Query Editor Window / File... / Clipboard / Agent Job..."
fn script_to(ui: &mut egui::Ui, label: &str, mut pick: impl FnMut(Dest)) {
    ui.menu_button(label, |ui| {
        for (text, dest) in [("New Query Editor Window", Dest::Window), ("File...", Dest::File), ("Clipboard", Dest::Clipboard)] {
            if button(ui, text) {
                pick(dest);
            }
        }
        disabled(ui, "Agent Job...");
    });
}

/// The tail every SSMS object menu ends with.
fn tail(ui: &mut egui::Ui, server: u64, node: &Node, actions: &mut Vec<Action>, rename: bool, delete: bool, props: Option<Action>) {
    ui.separator();
    disabled(ui, "Policies");
    disabled(ui, "Facets");
    ui.separator();
    disabled(ui, "Start PowerShell");
    ui.separator();
    disabled(ui, "Reports");
    ui.separator();
    if rename && button(ui, "Rename") {
        actions.push(Action::StartRename { server, node: node.id });
    }
    if delete && button(ui, "Delete") {
        actions.push(Action::Delete { server, node: node.id });
    }
    if rename || delete {
        ui.separator();
    }
    if node.kind.expandable() && button(ui, "Refresh") {
        actions.push(Action::Refresh { server, node: node.id });
    }
    if let Some(a) = props
        && button(ui, "Properties") {
            actions.push(a);
        }
}

fn context_menu(r: &egui::Response, server: u64, node: &Node, actions: &mut Vec<Action>) {
    r.context_menu(|ui| {
        ui.set_min_width(220.0);
        let k = &node.kind;
        let obj = ScriptObj::from_kind(k);
        let script = |kind: ScriptKind, dest: Dest| Action::Script { server, obj: obj.clone(), kind, dest };
        match k {
            Kind::Server => {
                if button(ui, "Connect...") {
                    actions.push(Action::Connect);
                }
                if button(ui, "Disconnect") {
                    actions.push(Action::Disconnect { server });
                }
                disabled(ui, "Register...");
                if button(ui, "New Query") {
                    actions.push(Action::NewQuery { server, db: None });
                }
                if button(ui, "Activity Monitor") {
                    actions.push(Action::ActivityMonitor { server });
                }
                ui.separator();
                disabled(ui, "Start");
                disabled(ui, "Stop");
                disabled(ui, "Pause");
                disabled(ui, "Resume");
                disabled(ui, "Restart");
                tail(ui, server, node, actions, false, false, Some(Action::ServerProperties { server }));
            }
            Kind::DatabasesFolder => {
                if button(ui, "New Database...") {
                    actions.push(Action::NewDatabase { server });
                }
                if button(ui, "Attach...") {
                    actions.push(Action::Attach { server });
                }
                if button(ui, "Restore Database...") {
                    actions.push(Action::Restore { server, db: None });
                }
                disabled(ui, "Restore Files and Filegroups...");
                disabled(ui, "Deploy Data-tier Application...");
                disabled(ui, "Import Data-tier Application...");
                tail(ui, server, node, actions, false, false, None);
            }
            Kind::Database { db } => {
                if button(ui, "New Database...") {
                    actions.push(Action::NewDatabase { server });
                }
                if button(ui, "New Query") {
                    actions.push(Action::NewQuery { server, db: Some(db.clone()) });
                }
                ui.menu_button("Script Database as", |ui| {
                    script_to(ui, "CREATE To", |d| actions.push(script(ScriptKind::Create, d)));
                    disabled(ui, "ALTER To");
                    script_to(ui, "DROP To", |d| actions.push(script(ScriptKind::Drop, d)));
                    script_to(ui, "DROP And CREATE To", |d| actions.push(script(ScriptKind::DropAndCreate, d)));
                });
                ui.menu_button("Tasks", |ui| {
                    if button(ui, "Detach...") {
                        actions.push(Action::Detach { server, db: db.clone() });
                    }
                    if button(ui, "Take Offline") {
                        actions.push(Action::SetState { server, db: db.clone(), online: false });
                    }
                    if button(ui, "Bring Online") {
                        actions.push(Action::SetState { server, db: db.clone(), online: true });
                    }
                    ui.separator();
                    ui.menu_button("Shrink", |ui| {
                        if button(ui, "Database") {
                            actions.push(Action::Shrink { server, db: db.clone(), files: false });
                        }
                        if button(ui, "Files") {
                            actions.push(Action::Shrink { server, db: db.clone(), files: true });
                        }
                    });
                    if button(ui, "Back Up...") {
                        actions.push(Action::Backup { server, db: db.clone() });
                    }
                    ui.menu_button("Restore", |ui| {
                        if button(ui, "Database...") {
                            actions.push(Action::Restore { server, db: Some(db.clone()) });
                        }
                        disabled(ui, "Files and Filegroups...");
                        disabled(ui, "Transaction Log...");
                    });
                    ui.separator();
                    if button(ui, "Generate Scripts...") {
                        actions.push(Action::GenerateScripts { server, db: db.clone() });
                    }
                    disabled(ui, "Extract Data-tier Application...");
                    disabled(ui, "Export Data-tier Application...");
                    ui.separator();
                    disabled(ui, "Import Flat File...");
                    disabled(ui, "Import Data...");
                    disabled(ui, "Export Data...");
                });
                tail(ui, server, node, actions, true, true, Some(Action::DatabaseProperties { server, db: db.clone() }));
            }
            Kind::TablesFolder { db } | Kind::ViewsFolder { db } | Kind::ProceduresFolder { db } | Kind::FnFolder { db, .. } | Kind::SchemasFolder { db } => {
                let (label, template) = match k {
                    Kind::TablesFolder { .. } => ("Table...", "Create Table"),
                    Kind::ViewsFolder { .. } => ("View...", "Create View"),
                    Kind::ProceduresFolder { .. } => ("Stored Procedure...", "Create Procedure"),
                    Kind::SchemasFolder { .. } => ("Schema...", ""),
                    _ => ("Function...", "Create Function"),
                };
                if matches!(k, Kind::SchemasFolder { .. }) {
                    if button(ui, "New Schema...") {
                        actions.push(Action::Security { server, target: Target::Schema { db: db.clone(), name: None } });
                    }
                } else if matches!(k, Kind::TablesFolder { .. }) {
                    ui.menu_button("New", |ui| {
                        if button(ui, label) {
                            actions.push(Action::OpenScript { server, db: Some(db.clone()), sql: explorer::new_object_script(db, template), run: false });
                        }
                        disabled(ui, "Memory Optimized Table");
                        disabled(ui, "System-Versioned Table");
                        disabled(ui, "Graph Table");
                    });
                } else if button(ui, &format!("New {label}")) {
                    actions.push(Action::OpenScript { server, db: Some(db.clone()), sql: explorer::new_object_script(db, template), run: false });
                }
                ui.separator();
                if explorer::filterable(k) {
                    ui.menu_button("Filter", |ui| {
                        if button(ui, "Filter Settings") {
                            actions.push(Action::FilterSettings { server, node: node.id });
                        }
                        if ui.add_enabled(node.filter.is_some(), egui::Button::new("Remove Filter")).clicked() {
                            ui.close();
                            actions.push(Action::SetFilter { server, node: node.id, filter: None });
                        }
                    });
                } else {
                    disabled(ui, "Filter");
                }
                tail(ui, server, node, actions, false, false, None);
            }
            Kind::Table { db, .. } | Kind::View { db, .. } => {
                let table = matches!(k, Kind::Table { .. });
                let (noun, template) = if table { ("Table", "Create Table") } else { ("View", "Create View") };
                if button(ui, &format!("New {noun}...")) {
                    actions.push(Action::OpenScript { server, db: Some(db.clone()), sql: explorer::new_object_script(db, template), run: false });
                }
                disabled(ui, "Design");
                if button(ui, "Select Top 1000 Rows") {
                    actions.push(Action::SelectTop { server, obj: obj.clone() });
                }
                if button(ui, "Edit Top 200 Rows") {
                    actions.push(Action::EditTop { server, obj: obj.clone() });
                }
                ui.menu_button(format!("Script {noun} as"), |ui| {
                    script_to(ui, "CREATE To", |d| actions.push(script(ScriptKind::Create, d)));
                    if table {
                        disabled(ui, "ALTER To");
                    } else {
                        script_to(ui, "ALTER To", |d| actions.push(script(ScriptKind::Alter, d)));
                    }
                    script_to(ui, "DROP To", |d| actions.push(script(ScriptKind::Drop, d)));
                    script_to(ui, "DROP And CREATE To", |d| actions.push(script(ScriptKind::DropAndCreate, d)));
                    ui.separator();
                    script_to(ui, "SELECT To", |d| actions.push(script(ScriptKind::SelectTop(0), d)));
                    script_to(ui, "INSERT To", |d| actions.push(script(ScriptKind::Insert, d)));
                    script_to(ui, "UPDATE To", |d| actions.push(script(ScriptKind::Update, d)));
                    script_to(ui, "DELETE To", |d| actions.push(script(ScriptKind::Delete, d)));
                    disabled(ui, "EXECUTE To");
                });
                if button(ui, "View Dependencies") {
                    actions.push(Action::Dependencies { server, obj: obj.clone() });
                }
                if table {
                    disabled(ui, "Memory Optimization Advisor");
                    disabled(ui, "Encrypt Columns...");
                    ui.menu_button("Full-Text index", |ui| disabled(ui, "Define Full-Text Index..."));
                    ui.menu_button("Storage", |ui| {
                        disabled(ui, "Manage Compression...");
                        disabled(ui, "Create Partition...");
                    });
                }
                tail(ui, server, node, actions, true, true, Some(Action::ObjectProperties { server, obj: obj.clone() }));
            }
            Kind::Procedure { db, .. } => {
                if button(ui, "New Stored Procedure...") {
                    actions.push(Action::OpenScript { server, db: Some(db.clone()), sql: explorer::new_object_script(db, "Create Procedure"), run: false });
                }
                if button(ui, "Modify") {
                    actions.push(script(ScriptKind::Modify, Dest::Window));
                }
                if button(ui, "Execute Stored Procedure...") {
                    actions.push(Action::ExecuteProcedure { server, obj: obj.clone() });
                }
                ui.menu_button("Script Stored Procedure as", |ui| {
                    script_to(ui, "CREATE To", |d| actions.push(script(ScriptKind::Create, d)));
                    script_to(ui, "ALTER To", |d| actions.push(script(ScriptKind::Alter, d)));
                    script_to(ui, "DROP To", |d| actions.push(script(ScriptKind::Drop, d)));
                    script_to(ui, "DROP And CREATE To", |d| actions.push(script(ScriptKind::DropAndCreate, d)));
                    ui.separator();
                    script_to(ui, "EXECUTE To", |d| actions.push(script(ScriptKind::Execute, d)));
                    ui.separator();
                    script_to(ui, "CREATE OR ALTER To", |d| actions.push(script(ScriptKind::CreateOrAlter, d)));
                });
                if button(ui, "View Dependencies") {
                    actions.push(Action::Dependencies { server, obj: obj.clone() });
                }
                tail(ui, server, node, actions, true, true, Some(Action::ObjectProperties { server, obj: obj.clone() }));
            }
            Kind::Function { db, kind, .. } => {
                if button(ui, "New Function...") {
                    actions.push(Action::OpenScript { server, db: Some(db.clone()), sql: explorer::new_object_script(db, "Create Function"), run: false });
                }
                if button(ui, "Modify") {
                    actions.push(script(ScriptKind::Modify, Dest::Window));
                }
                ui.menu_button("Script Function as", |ui| {
                    script_to(ui, "CREATE To", |d| actions.push(script(ScriptKind::Create, d)));
                    script_to(ui, "ALTER To", |d| actions.push(script(ScriptKind::Alter, d)));
                    script_to(ui, "DROP To", |d| actions.push(script(ScriptKind::Drop, d)));
                    script_to(ui, "DROP And CREATE To", |d| actions.push(script(ScriptKind::DropAndCreate, d)));
                    ui.separator();
                    if kind.contains("TABLE") {
                        script_to(ui, "SELECT To", |d| actions.push(script(ScriptKind::SelectTop(0), d)));
                    }
                    script_to(ui, "CREATE OR ALTER To", |d| actions.push(script(ScriptKind::CreateOrAlter, d)));
                });
                if button(ui, "View Dependencies") {
                    actions.push(Action::Dependencies { server, obj: obj.clone() });
                }
                tail(ui, server, node, actions, true, true, Some(Action::ObjectProperties { server, obj: obj.clone() }));
            }
            Kind::Index { .. } => {
                ui.menu_button("Script Index as", |ui| {
                    script_to(ui, "CREATE To", |d| actions.push(script(ScriptKind::Create, d)));
                    script_to(ui, "DROP To", |d| actions.push(script(ScriptKind::Drop, d)));
                    script_to(ui, "DROP And CREATE To", |d| actions.push(script(ScriptKind::DropAndCreate, d)));
                });
                ui.separator();
                if button(ui, "Rebuild") {
                    actions.push(Action::IndexOp { server, obj: obj.clone(), op: "REBUILD" });
                }
                if button(ui, "Reorganize") {
                    actions.push(Action::IndexOp { server, obj: obj.clone(), op: "REORGANIZE" });
                }
                if button(ui, "Disable") {
                    actions.push(Action::IndexOp { server, obj: obj.clone(), op: "DISABLE" });
                }
                tail(ui, server, node, actions, false, true, None);
            }
            Kind::Job { name, enabled } => {
                if button(ui, "Start Job at Step...") {
                    actions.push(Action::JobOp { server, name: name.clone(), op: "start" });
                }
                if button(ui, "Stop Job") {
                    actions.push(Action::JobOp { server, name: name.clone(), op: "stop" });
                }
                ui.menu_button("Script Job as", |ui| {
                    script_to(ui, "CREATE To", |d| actions.push(script(ScriptKind::Create, d)));
                    script_to(ui, "DROP To", |d| actions.push(script(ScriptKind::Drop, d)));
                });
                ui.separator();
                if *enabled {
                    if button(ui, "Disable") {
                        actions.push(Action::JobOp { server, name: name.clone(), op: "disable" });
                    }
                } else if button(ui, "Enable") {
                    actions.push(Action::JobOp { server, name: name.clone(), op: "enable" });
                }
                if button(ui, "View History") {
                    actions.push(Action::JobOp { server, name: name.clone(), op: "history" });
                }
                tail(ui, server, node, actions, false, true, None);
            }
            Kind::JobsFolder => {
                disabled(ui, "New Job...");
                if button(ui, "View History") {
                    actions.push(Action::JobOp { server, name: String::new(), op: "history" });
                }
                tail(ui, server, node, actions, false, false, None);
            }
            _ => {
                if security_menu(ui, server, node, actions) {
                    return;
                }
                if k.database().is_some() && button(ui, "New Query") {
                    actions.push(Action::NewQuery { server, db: k.database().map(String::from) });
                }
                tail(ui, server, node, actions, false, false, None);
            }
        }
    });
}

/// The dialog a security node opens.
fn security_target(kind: &Kind) -> Option<Target> {
    Some(match kind {
        Kind::Login { name, .. } => Target::Login(Some(name.clone())),
        Kind::ServerRole { name, .. } => Target::ServerRole(Some(name.clone())),
        Kind::User { db, name } => Target::User { db: db.clone(), name: Some(name.clone()) },
        Kind::DbRole { db, name, .. } => Target::DbRole { db: db.clone(), name: Some(name.clone()) },
        Kind::Schema { db, name } => Target::Schema { db: db.clone(), name: Some(name.clone()) },
        _ => return None,
    })
}

/// New / Script as / Delete / Properties for logins, users, roles and schemas. False if the node is not one.
fn security_menu(ui: &mut egui::Ui, server: u64, node: &Node, actions: &mut Vec<Action>) -> bool {
    let kind = &node.kind;
    let new = match kind {
        Kind::LoginsFolder | Kind::Login { .. } => Some(("New Login...", Target::Login(None))),
        Kind::ServerRolesFolder | Kind::ServerRole { .. } => Some(("New Server Role...", Target::ServerRole(None))),
        Kind::UsersFolder { db } | Kind::User { db, .. } => Some(("New User...", Target::User { db: db.clone(), name: None })),
        Kind::DbRolesFolder { db } | Kind::DbRole { db, .. } => Some(("New Database Role...", Target::DbRole { db: db.clone(), name: None })),
        Kind::Schema { db, .. } => Some(("New Schema...", Target::Schema { db: db.clone(), name: None })),
        _ => None,
    };
    let Some((label, new_target)) = new else { return false };
    if button(ui, label) {
        actions.push(Action::Security { server, target: new_target });
    }
    let Some(target) = security_target(kind) else {
        ui.separator();
        disabled(ui, "Filter");
        tail(ui, server, node, actions, false, false, None);
        return true;
    };
    let noun = match kind {
        Kind::Login { .. } => "Login",
        Kind::User { .. } => "User",
        Kind::Schema { .. } => "Schema",
        Kind::ServerRole { .. } => "Server Role",
        _ => "Role",
    };
    let obj = ScriptObj::from_kind(kind);
    let fixed = matches!(kind, Kind::ServerRole { fixed: true, .. } | Kind::DbRole { fixed: true, .. });
    ui.menu_button(format!("Script {noun} as"), |ui| {
        let s = |k: ScriptKind, d: Dest| Action::Script { server, obj: obj.clone(), kind: k, dest: d };
        script_to(ui, "CREATE To", |d| actions.push(s(ScriptKind::Create, d)));
        script_to(ui, "DROP To", |d| actions.push(s(ScriptKind::Drop, d)));
        script_to(ui, "DROP And CREATE To", |d| actions.push(s(ScriptKind::DropAndCreate, d)));
    });
    tail(ui, server, node, actions, false, !fixed, Some(Action::Security { server, target }));
    true
}
