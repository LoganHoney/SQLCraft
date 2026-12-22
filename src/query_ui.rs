//! A query window: the editor, the results pane and its status bar.

use eframe::egui::{self, Align, Color32, Id, Key, Layout, Modifiers, RichText, Sense, TextStyle, text::CCursor, text_selection::CCursorRange};
use egui_extras::{Column, TableBuilder};

use crate::app::{App, Item, Outcome, QueryTab, ResultSet, ResultsMode, ResultsView};
use crate::grid::{GridSel, Pick};
use crate::theme::{self, Palette};
use crate::tsql;

enum FindAction {
    Next,
    Replace,
    ReplaceAll,
    Close,
}

impl App {
    pub(crate) fn query_pane(&mut self, ui: &mut egui::Ui, id: u64) {
        let p = theme::palette(self.settings.theme);
        let custom = self.tab(id).and_then(|t| self.status_color(t));
        let server = self.tab(id).and_then(|t| self.server_name(t));
        let mut save = None;
        let grid_opts = GridOpts { headers: self.settings.grid_headers, retain_crlf: self.settings.retain_crlf };
        let mut find_action = None;
        self.completion_keys(ui.ctx(), id);
        let typed = ui.input(|i| i.events.iter().rev().find_map(|e| if let egui::Event::Text(t) = e { t.chars().last() } else { None }));
        let before = self.tab(id).map(|t| t.sql.len());
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return };

        egui::Panel::bottom(Id::unique(("status", id)))
            .exact_size(24.0)
            .frame(egui::Frame::new().fill(custom.unwrap_or(p.query_status)).inner_margin(egui::Margin::symmetric(6, 2)))
            .show(ui, |ui| status_bar(ui, tab, server.as_deref(), custom));

        if tab.show_results {
            egui::Panel::bottom(Id::unique(("results", id)))
                .resizable(true)
                .default_size(ui.available_height() * 0.45)
                .min_size(80.0)
                .show(ui, |ui| results_ui(ui, tab, &p, grid_opts, &mut save));
        }
        if tab.find.is_some() {
            egui::Panel::top(Id::unique(("find", id))).show(ui, |ui| find_action = find_bar(ui, tab));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| editor_ui(ui, tab, &p));

        let changed = self.tab(id).map(|t| t.sql.len()) != before;
        self.completion_after_edit(ui.ctx(), id, changed, typed);
        if let Some(set) = save {
            self.save_results(id, set);
        }
        match find_action {
            Some(FindAction::Next) => self.find_next(),
            Some(FindAction::Replace) => self.replace_one(),
            Some(FindAction::ReplaceAll) => self.replace_all(),
            Some(FindAction::Close) => {
                if let Some(t) = self.tab_mut(id) {
                    t.find = None;
                    t.focus_editor = true;
                }
            }
            None => {}
        }
    }
}

fn find_bar(ui: &mut egui::Ui, tab: &mut QueryTab) -> Option<FindAction> {
    let mut action = None;
    let f = tab.find.as_mut()?;
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut f.needle).hint_text("Find…").desired_width(220.0));
        if f.focus {
            r.request_focus();
            f.focus = false;
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            action = Some(FindAction::Next);
            r.request_focus();
        }
        if ui.button("Find Next").on_hover_text("F3").clicked() {
            action = Some(FindAction::Next);
        }
        ui.toggle_value(&mut f.match_case, "Aa").on_hover_text("Match case");
        if f.replace.is_none() && ui.small_button("⇄").on_hover_text("Toggle replace (Ctrl+H)").clicked() {
            f.replace = Some(String::new());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.small_button("🗙").on_hover_text("Close (Esc)").clicked() {
                action = Some(FindAction::Close);
            }
        });
    });
    if let Some(rep) = &mut f.replace {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(rep).hint_text("Replace…").desired_width(220.0));
            if ui.button("Replace").clicked() {
                action = Some(FindAction::Replace);
            }
            if ui.button("Replace All").clicked() {
                action = Some(FindAction::ReplaceAll);
            }
        });
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        action = Some(FindAction::Close);
    }
    ui.add_space(2.0);
    action
}

fn editor_ui(ui: &mut egui::Ui, tab: &mut QueryTab, p: &Palette) {
    let font = TextStyle::Monospace.resolve(ui.style());
    let id = tab.editor_id();
    if let Some((a, b)) = tab.set_selection.take() {
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        state.store(ui.ctx(), id);
        tab.selection = Some((a, b));
        tab.focus_editor = true;
        tab.scroll_to_cursor = true;
    }
    let palette = *p;
    let layout_font = font.clone();
    let mut layouter = move |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
        let mut job = tsql::highlight(text.as_str(), &palette, layout_font.clone());
        job.wrap.max_width = f32::INFINITY;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let lines = tab.sql.matches('\n').count() + 1;
    egui::Frame::new().fill(p.editor_bg).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        egui::ScrollArea::both().id_salt(("editor", tab.id)).auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let gutter: String = (1..=lines).map(|n| format!("{n:>5}\n")).collect();
                ui.add(egui::Label::new(RichText::new(gutter.trim_end()).font(font.clone()).color(p.gutter)).selectable(false).wrap_mode(egui::TextWrapMode::Extend));
                ui.add_space(6.0);
                let out = egui::TextEdit::multiline(&mut tab.sql)
                    .id(id)
                    .code_editor()
                    .frame(egui::Frame::NONE)
                    .background_color(p.editor_bg)
                    .desired_width(ui.available_width())
                    .desired_rows(30)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui);
                if tab.focus_editor {
                    out.response.request_focus();
                    tab.focus_editor = false;
                }
                if let Some(range) = out.cursor_range {
                    let caret = out.galley.pos_from_cursor(range.primary).translate(out.galley_pos.to_vec2());
                    tab.caret = Some(caret.left_top());
                    let [a, b] = range.sorted_cursors();
                    tab.selection = Some((a.index.into(), b.index.into()));
                    if tab.scroll_to_cursor {
                        let rect = out.galley.pos_from_cursor(range.primary).translate(out.galley_pos.to_vec2());
                        ui.scroll_to_rect(rect.expand(30.0), Some(Align::Center));
                        tab.scroll_to_cursor = false;
                    }
                }
            });
        });
    });
}

fn status_bar(ui: &mut egui::Ui, tab: &QueryTab, server: Option<&str>, custom: Option<Color32>) {
    let fg = custom.map(theme::contrast).unwrap_or_else(|| ui.visuals().text_color());
    let ok = if custom.is_some() { fg } else { Color32::from_rgb(56, 163, 82) };
    let bad = if custom.is_some() { fg } else { Color32::from_rgb(214, 66, 56) };
    ui.horizontal_centered(|ui| {
        let (icon, text, color) = if tab.running {
            ("⏳", "Executing query...", fg)
        } else if let Some(e) = &tab.connect_error {
            ("⚠", e.lines().next().unwrap_or(""), bad)
        } else {
            match tab.outcome {
                Some(Outcome::Success) => ("✔", "Query executed successfully.", ok),
                Some(Outcome::Errors) => ("⚠", "Query completed with errors.", bad),
                Some(Outcome::Cancelled) => ("⏹", "Query was canceled by user.", bad),
                None if tab.session.is_none() => ("○", "Disconnected.", fg),
                None if tab.server_info.is_none() => ("…", "Connecting…", fg),
                None => ("●", "Connected. (1/1)", ok),
            }
        };
        ui.label(RichText::new(icon).color(color));
        ui.label(RichText::new(text).color(color));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let elapsed = if tab.running { tab.started.map(|s| s.elapsed()) } else { tab.elapsed };
            let rows = tab.total_rows();
            ui.label(RichText::new(format!("{rows} rows")).color(fg));
            ui.separator();
            let s = elapsed.map_or(0, |e| e.as_secs());
            ui.label(RichText::new(format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)).color(fg));
            ui.separator();
            if let Some(info) = &tab.server_info {
                ui.label(RichText::new(&tab.database).color(fg));
                ui.separator();
                ui.label(RichText::new(format!("{} ({})", info.login, info.spid)).color(fg));
                ui.separator();
                ui.label(RichText::new(format!("{} ({})", server.unwrap_or(&info.server_name), info.version)).color(fg)).on_hover_text(&info.edition);
            }
        });
    });
}

fn results_ui(ui: &mut egui::Ui, tab: &mut QueryTab, p: &Palette, opts: GridOpts, save: &mut Option<usize>) {
    ui.horizontal(|ui| {
        let label = match tab.mode {
            ResultsMode::Grid => "▦ Results",
            ResultsMode::Text => "≡ Results",
            ResultsMode::File => "🖹 Results",
        };
        if tab.mode != ResultsMode::File || !tab.results.is_empty() {
            ui.selectable_value(&mut tab.view, ResultsView::Results, label);
        }
        let errors = tab.messages.iter().any(|m| m.is_error);
        let msg = if errors { RichText::new("💬 Messages").color(Color32::from_rgb(214, 66, 56)) } else { RichText::new("💬 Messages") };
        ui.selectable_value(&mut tab.view, ResultsView::Messages, msg);
    });
    ui.separator();
    match tab.view {
        ResultsView::Messages => {
            egui::ScrollArea::both().id_salt(("msgs", tab.id)).auto_shrink([false, false]).stick_to_bottom(tab.running).show(ui, |ui| {
                for m in &tab.messages {
                    let text = RichText::new(&m.text).monospace();
                    let text = if m.is_error { text.color(Color32::from_rgb(214, 66, 56)) } else { text };
                    ui.add(egui::Label::new(text).selectable(true));
                }
            });
        }
        ResultsView::Results if tab.mode == ResultsMode::Grid => {
            let n = tab.results.len();
            if n == 0 {
                return;
            }
            // SSMS stacks every result set's grid, each with its own scroll bar.
            let each = ((ui.available_height() - 4.0 * n as f32) / n as f32).max(140.0);
            let pressed = ui.input(|i| i.pointer.any_pressed());
            let mut hit = false;
            egui::ScrollArea::vertical().id_salt(("grids", tab.id)).auto_shrink([false, false]).show(ui, |ui| {
                for i in 0..n {
                    ui.allocate_ui(egui::vec2(ui.available_width(), each), |ui| {
                        ui.set_height(each);
                        grid_ui(ui, tab.id, i, &tab.results[i], &mut tab.grid_sel, &mut tab.grid_active, &mut hit, opts, p, save);
                    });
                    if i + 1 < n {
                        ui.separator();
                    }
                }
            });
            // A click anywhere else (the editor, Object Explorer) takes the keys away from the grid,
            // but not a click in the grid's own context menu.
            if pressed && !hit && !egui::Popup::is_any_open(ui.ctx()) {
                tab.grid_active = false;
            }
        }
        ResultsView::Results => {
            // Results to Text, with messages in the order they arrived.
            let mut text = String::new();
            for item in &tab.order {
                match *item {
                    Item::Set(i) => {
                        text.push_str(&tab.results[i].to_text());
                        text.push('\n');
                    }
                    Item::Message(i) => {
                        text.push_str(&tab.messages[i].text);
                        text.push('\n');
                    }
                }
            }
            egui::ScrollArea::both().id_salt(("text", tab.id)).auto_shrink([false, false]).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(text).monospace()).selectable(true).wrap_mode(egui::TextWrapMode::Extend));
            });
        }
    }
}

/// Draws a cell's grid lines and puts a click area over what is visible of
/// it, on top of the label inside so the label does not take the clicks.
fn cell_end(ui: &mut egui::Ui, id: Id, line: Color32) -> egui::Response {
    let r = ui.max_rect();
    let stroke = egui::Stroke::new(1.0, line);
    ui.painter().line_segment([r.right_top(), r.right_bottom()], stroke);
    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], stroke);
    ui.interact(r.intersect(ui.clip_rect()), id, Sense::click())
}

/// Results to Grid options that change what Copy and Save write.
#[derive(Clone, Copy)]
pub(crate) struct GridOpts {
    pub headers: bool,
    pub retain_crlf: bool,
}

enum GridAct {
    Copy(bool),
    SelectAll,
    Save,
}

#[allow(clippy::too_many_arguments)]
fn grid_ui(ui: &mut egui::Ui, tab_id: u64, set_idx: usize, set: &ResultSet, sel: &mut Option<GridSel>, active: &mut bool, hit: &mut bool, opts: GridOpts, p: &Palette, save: &mut Option<usize>) {
    let row_h = ui.text_style_height(&TextStyle::Monospace) + 6.0;
    let (nrows, ncols) = (set.rows.len(), set.columns.len());
    let mine = sel.as_ref().is_some_and(|s| s.set == set_idx);
    // SSMS: accent blue with white text while the grid has focus, grey after.
    let sel_bg = if *active { p.accent } else { ui.visuals().widgets.inactive.weak_bg_fill };
    let sel_fg = if *active { Color32::WHITE } else { ui.visuals().strong_text_color() };
    let (pressed, secondary, released, mods, hover) = ui.input(|i| {
        (i.pointer.primary_pressed(), i.pointer.secondary_pressed(), !i.pointer.primary_down(), i.modifiers, i.pointer.hover_pos())
    });
    // Only the pointer over the grid itself counts, not over a menu or window on top of it.
    let layer = ui.layer_id();
    let hover = hover.filter(|h| ui.ctx().layer_id_at(*h) == Some(layer));
    if released && let Some(s) = sel.as_mut() {
        s.dragging = false;
    }

    // Keys go to the grid that was clicked last, while no text field has focus.
    let mut act = None;
    let mut scroll_to = None;
    if mine && *active && ui.memory(|m| m.focused().is_none()) {
        let page = ((ui.available_height() / row_h) as isize - 2).max(1);
        ui.input_mut(|i| {
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            if i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, Key::C) {
                act = Some(GridAct::Copy(true));
            } else if copy {
                act = Some(GridAct::Copy(opts.headers));
            } else if i.consume_key(Modifiers::COMMAND, Key::A) {
                act = Some(GridAct::SelectAll);
            }
            let Some(s) = sel.as_mut() else { return };
            let far = isize::MAX / 2;
            // Each key with the modifiers it was pressed with.
            let keys: Vec<(Key, Modifiers)> = i.events.iter().filter_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            }).collect();
            for (key, m) in keys {
                let (dr, dc) = match key {
                    Key::ArrowUp => (-1, 0),
                    Key::ArrowDown => (1, 0),
                    Key::ArrowLeft => (0, -1),
                    Key::ArrowRight => (0, 1),
                    Key::PageUp => (-page, 0),
                    Key::PageDown => (page, 0),
                    Key::Home if m.command => (-far, -far),
                    Key::Home => (0, -far),
                    Key::End if m.command => (far, far),
                    Key::End => (0, far),
                    _ => continue,
                };
                s.step(dr, dc, m.shift, nrows, ncols);
                scroll_to = Some(s.cursor.0);
            }
        });
    }

    let max_height = (ui.available_height() - row_h - 10.0).max(row_h);
    let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let mut table = TableBuilder::new(ui)
        .id_salt(("grid", tab_id, set_idx))
        .resizable(true)
        .auto_shrink([false, false])
        .min_scrolled_height(0.0)
        .max_scroll_height(max_height)
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(52.0));
    if let Some(r) = scroll_to {
        table = table.scroll_to_row(r, None);
    }
    for w in &set.widths {
        table = table.column(Column::initial(*w).at_least(30.0).clip(true).resizable(true));
    }
    // A press, a right-click or a drag over a cell, row number or header.
    let mut press: Option<(Pick, (usize, usize), bool)> = None;
    let mut drag: Option<(usize, usize)> = None;
    let cur = sel.clone().filter(|s| s.set == set_idx);
    let menu = |r: &egui::Response, act: &mut Option<GridAct>| {
        r.context_menu(|ui| {
            if ui.add(egui::Button::new("Copy").shortcut_text("Ctrl+C")).clicked() {
                *act = Some(GridAct::Copy(opts.headers));
            }
            if ui.add(egui::Button::new("Copy with Headers").shortcut_text("Ctrl+Shift+C")).clicked() {
                *act = Some(GridAct::Copy(true));
            }
            if ui.add(egui::Button::new("Select All").shortcut_text("Ctrl+A")).clicked() {
                *act = Some(GridAct::SelectAll);
            }
            ui.separator();
            if ui.button("Save Results As...").clicked() {
                *act = Some(GridAct::Save);
            }
            ui.separator();
            ui.add_enabled(false, egui::Button::new("Page Setup..."));
            ui.add_enabled(false, egui::Button::new("Print...").shortcut_text("Ctrl+P"));
        });
    };
    let mut hit_test = |resp: &egui::Response, pick: Pick, at: (usize, usize), act: &mut Option<GridAct>| {
        let over = hover.is_some_and(|h| resp.rect.contains(h));
        if over && pressed {
            press = Some((pick, at, false));
        } else if over && secondary {
            press = Some((pick, at, true));
        } else if over && cur.as_ref().is_some_and(|s| s.dragging) {
            drag = Some(at);
        }
        menu(resp, act);
    };
    let header_bg = p.grid_header;
    table
        .header(row_h + 2.0, |mut header| {
            let mut hr = None;
            header.col(|ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, header_bg);
                hr = Some(cell_end(ui, Id::unique(("gcorner", tab_id, set_idx)), line));
            });
            let Some(resp) = hr else { return };
            if hover.is_some_and(|h| resp.rect.contains(h)) && (pressed || secondary) {
                act = Some(GridAct::SelectAll);
            }
            menu(&resp, &mut act);
            for (c, col) in set.columns.iter().enumerate() {
                let on = cur.as_ref().is_some_and(|s| s.col_selected(c, nrows));
                let mut hr = None;
                header.col(|ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, if on { sel_bg } else { header_bg });
                    let text = RichText::new(&col.name);
                    ui.add(egui::Label::new(if on { text.color(sel_fg) } else { text }).truncate().selectable(false));
                    hr = Some(cell_end(ui, Id::unique(("ghead", tab_id, set_idx, c)), line));
                });
                if let Some(resp) = hr {
                    let resp = resp.on_hover_text(col.type_name);
                    hit_test(&resp, Pick::Col, (0, c), &mut act);
                }
            }
        })
        .body(|body| {
            body.rows(row_h, nrows, |mut row| {
                let r = row.index();
                let on = cur.as_ref().is_some_and(|s| s.row_selected(r, ncols));
                let mut hr = None;
                row.col(|ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, if on { sel_bg } else { header_bg });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let n = RichText::new(format!("{}", r + 1));
                        if on { ui.label(n.color(sel_fg)) } else { ui.weak(n) };
                    });
                    hr = Some(cell_end(ui, Id::unique(("grow", tab_id, set_idx, r)), line));
                });
                if let Some(resp) = hr {
                    hit_test(&resp, Pick::Row, (r, 0), &mut act);
                }
                for (c, value) in set.rows[r].iter().enumerate() {
                    let numeric = set.columns.get(c).is_some_and(|x| x.numeric);
                    let picked = cur.as_ref().is_some_and(|s| s.contains(r, c));
                    let is_cursor = *active && cur.as_ref().is_some_and(|s| s.cursor == (r, c));
                    let mut hr = None;
                    row.col(|ui| {
                        let bg = ui.max_rect();
                        if picked {
                            ui.painter().rect_filled(bg, 0.0, sel_bg);
                        } else if value.is_none() {
                            ui.painter().rect_filled(bg, 0.0, p.null_bg);
                        }
                        if is_cursor {
                            ui.painter().rect_stroke(bg.shrink(1.0), 0.0, egui::Stroke::new(1.0, ui.visuals().strong_text_color()), egui::StrokeKind::Inside);
                        }
                        let layout = if numeric { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
                        let color = |t: RichText| if picked { t.color(sel_fg) } else { t };
                        ui.with_layout(layout, |ui| match value {
                            None => {
                                ui.label(color(RichText::new("NULL").monospace()));
                            }
                            Some(v) => {
                                let shown: String = v.chars().take(400).map(|ch| if matches!(ch, '\n' | '\r' | '\t') { ' ' } else { ch }).collect();
                                ui.add(egui::Label::new(color(RichText::new(shown).monospace())).truncate().selectable(false));
                            }
                        });
                        hr = Some(cell_end(ui, Id::unique(("gcell", tab_id, set_idx, r, c)), line));
                    });
                    if let Some(resp) = hr {
                        hit_test(&resp, Pick::Cell, (r, c), &mut act);
                    }
                }
            });
        });

    if let Some((pick, at, right)) = press {
        *hit = true;
        *active = true;
        // A right-click inside the selection keeps it, as SSMS does.
        let keep = right && cur.as_ref().is_some_and(|s| match pick {
            Pick::Cell => s.contains(at.0, at.1),
            Pick::Row => s.row_selected(at.0, ncols),
            Pick::Col => s.col_selected(at.1, nrows),
        });
        if !keep {
            let mut s = GridSel::press(sel.as_ref(), set_idx, pick, at, mods.shift && !right, mods.command && !right, (nrows, ncols));
            s.dragging = !right;
            *sel = Some(s);
        }
        ui.memory_mut(|m| {
            if let Some(f) = m.focused() {
                m.surrender_focus(f);
            }
        });
    } else if let (Some(at), Some(s)) = (drag, sel.as_mut()) {
        if s.set == set_idx && s.cursor != at {
            s.drag_to(at, nrows, ncols);
        }
    } else if pressed && hover.is_some_and(|h| ui.min_rect().contains(h)) {
        *hit = true;
    }
    match act {
        Some(GridAct::SelectAll) => {
            *sel = Some(GridSel::all(set_idx, nrows, ncols));
            *active = true;
            *hit = true;
        }
        Some(GridAct::Copy(headers)) => {
            if let Some(s) = sel.as_ref().filter(|s| s.set == set_idx) {
                let text = s.copy_text(set, headers, opts.retain_crlf);
                // Screenshot automation: `SQLCRAFT_TEST_CLIP` also writes what was copied to a file.
                #[cfg(feature = "test-hooks")]
                if let Ok(path) = std::env::var("SQLCRAFT_TEST_CLIP") {
                    let _ = std::fs::write(path, &text);
                }
                ui.ctx().copy_text(text);
            }
        }
        Some(GridAct::Save) => *save = Some(set_idx),
        None => {}
    }
}
