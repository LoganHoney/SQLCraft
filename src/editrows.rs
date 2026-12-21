//! Edit Top 200 Rows: the Query Designer results grid. Cells are edited in
//! place; a row is written when you leave it (or press Enter), like SSMS.

use eframe::egui::{self, Key, RichText};

use crate::app::{App, Pane, ScriptObj};
use crate::db::Table;
use crate::format::{lit, qi};
use crate::props::RED;

#[derive(Clone, Debug)]
pub(crate) struct Col {
    pub name: String,
    pub ty: String,
    pub editable: bool,
    pub key: bool,
    pub comparable: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum RowState {
    Clean,
    Dirty,
    New,
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub orig: Vec<Option<String>>,
    pub cur: Vec<Option<String>>,
    pub state: RowState,
    pub error: Option<String>,
}

pub(crate) struct Editor {
    pub id: u64,
    pub server: u64,
    pub server_name: String,
    pub db: String,
    pub schema: String,
    pub name: String,
    pub top: u32,
    pub cols: Vec<Col>,
    pub rows: Vec<Row>,
    /// (row, column) being edited and its text.
    pub editing: Option<(usize, usize, String)>,
    pub current: usize,
    pub loading: bool,
    pub saving: Option<usize>,
    pub error: Option<String>,
    pub show_sql: bool,
    pub confirm_delete: Option<usize>,
}

impl Editor {
    pub fn caption(&self) -> String {
        format!("{}.{} - {}.{}", self.server_name, self.db, self.schema, self.name)
    }

    pub fn select_sql(&self) -> String {
        let cols: Vec<String> = if self.cols.is_empty() { vec!["*".into()] } else { self.cols.iter().map(|c| qi(&c.name)).collect() };
        format!("SELECT TOP ({}) {}\nFROM {}.{}", self.top, cols.join(", "), qi(&self.schema), qi(&self.name))
    }

    fn load_sql(&self) -> String {
        let cols = format!(
            "SELECT c.name, TYPE_NAME(c.user_type_id) AS type_name, c.max_length, c.precision, c.scale, CAST(c.is_identity AS int) AS is_identity, \
             CAST(c.is_computed AS int) AS is_computed, CAST(c.is_nullable AS int) AS is_nullable, \
             CASE WHEN EXISTS (SELECT 1 FROM sys.index_columns ic JOIN sys.indexes i ON i.object_id = ic.object_id AND i.index_id = ic.index_id \
               WHERE i.is_primary_key = 1 AND ic.object_id = c.object_id AND ic.column_id = c.column_id) THEN 1 ELSE 0 END AS is_key \
             FROM sys.columns c WHERE c.object_id = OBJECT_ID({}) ORDER BY c.column_id",
            lit(&format!("{}.{}", qi(&self.schema), qi(&self.name)))
        );
        format!(
            "EXEC {db}.sys.sp_executesql {};\nSELECT TOP ({}) * FROM {db}.{}.{};",
            lit(&cols),
            self.top,
            qi(&self.schema),
            qi(&self.name),
            db = qi(&self.db)
        )
    }

    fn literal(col: &Col, v: &Option<String>) -> String {
        let Some(v) = v else { return "NULL".into() };
        let t = col.ty.to_lowercase();
        let numeric = ["int", "bigint", "smallint", "tinyint", "decimal", "numeric", "float", "real", "money", "smallmoney"].iter().any(|n| t.starts_with(n));
        if t == "bit" {
            return match v.to_lowercase().as_str() {
                "true" | "1" => "1".into(),
                _ => "0".into(),
            };
        }
        if numeric && v.trim().parse::<f64>().is_ok() {
            return v.trim().to_string();
        }
        if (t.contains("binary") || t == "image" || t == "timestamp") && v.starts_with("0x") {
            return v.clone();
        }
        lit(v)
    }

    fn where_clause(&self, r: &Row) -> String {
        let keys: Vec<&Col> = if self.cols.iter().any(|c| c.key) { self.cols.iter().filter(|c| c.key).collect() } else { self.cols.iter().filter(|c| c.comparable).collect() };
        let parts: Vec<String> = keys
            .iter()
            .map(|c| {
                let i = self.cols.iter().position(|x| x.name == c.name).unwrap_or(0);
                match r.orig.get(i).cloned().flatten() {
                    None => format!("{} IS NULL", qi(&c.name)),
                    v => format!("{} = {}", qi(&c.name), Self::literal(c, &v)),
                }
            })
            .collect();
        parts.join(" AND ")
    }

    /// The statement that writes row `i`, checked to touch exactly one row.
    pub fn save_sql(&self, i: usize, delete: bool) -> Option<String> {
        let r = self.rows.get(i)?;
        let full = format!("{}.{}", qi(&self.schema), qi(&self.name));
        let stmt = if delete {
            format!("DELETE FROM {full} WHERE {}", self.where_clause(r))
        } else if r.state == RowState::New {
            let (names, vals): (Vec<String>, Vec<String>) = self
                .cols
                .iter()
                .zip(&r.cur)
                .filter(|(c, v)| c.editable && v.is_some())
                .map(|(c, v)| (qi(&c.name), Self::literal(c, v)))
                .unzip();
            if names.is_empty() {
                format!("INSERT INTO {full} DEFAULT VALUES")
            } else {
                format!("INSERT INTO {full} ({}) VALUES ({})", names.join(", "), vals.join(", "))
            }
        } else {
            let sets: Vec<String> = self
                .cols
                .iter()
                .enumerate()
                .filter(|(j, c)| c.editable && r.cur.get(*j) != r.orig.get(*j))
                .map(|(j, c)| format!("{} = {}", qi(&c.name), Self::literal(c, &r.cur[j])))
                .collect();
            if sets.is_empty() {
                return None;
            }
            format!("UPDATE {full} SET {} WHERE {}", sets.join(", "), self.where_clause(r))
        };
        let body = format!(
            "SET XACT_ABORT ON; BEGIN TRANSACTION; {stmt}; DECLARE @n int = @@ROWCOUNT; \
             IF @n <> 1 BEGIN ROLLBACK TRANSACTION; RAISERROR(N'The row value(s) updated or deleted either do not make the row unique or they alter multiple rows (%d rows).', 16, 1, @n); END ELSE COMMIT TRANSACTION;"
        );
        Some(format!("EXEC {}.sys.sp_executesql {};", qi(&self.db), lit(&body)))
    }

    pub fn loaded(&mut self, result: Result<Vec<Table>, String>) {
        self.loading = false;
        let tables = match result {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let c = tables.first().cloned().unwrap_or_default();
        self.cols = (0..c.rows.len())
            .map(|r| {
                let ty = c.get(r, "type_name").to_lowercase();
                let generated = c.get(r, "is_identity") == "1" || c.get(r, "is_computed") == "1" || ty == "timestamp" || ty == "rowversion";
                Col {
                    name: c.get(r, "name").into(),
                    ty: ty.clone(),
                    editable: !generated,
                    key: c.get(r, "is_key") == "1",
                    comparable: !["text", "ntext", "image", "xml", "geography", "geometry", "hierarchyid", "sql_variant"].contains(&ty.as_str()) && c.get(r, "max_length") != "-1",
                }
            })
            .collect();
        let d = tables.get(1).cloned().unwrap_or_default();
        self.rows = d.rows.into_iter().map(|r| Row { orig: r.clone(), cur: r, state: RowState::Clean, error: None }).collect();
        self.error = None;
        self.editing = None;
    }

    fn blank(&self) -> Row {
        let n = self.cols.len();
        Row { orig: vec![None; n], cur: vec![None; n], state: RowState::New, error: None }
    }
}

impl App {
    pub(crate) fn open_editor(&mut self, _ctx: &egui::Context, server: u64, obj: ScriptObj) {
        let ScriptObj::Object { db, schema, name, .. } = obj else { return };
        let id = self.id();
        let server_name = self.server(server).map(|s| s.session.info.server.trim().to_string()).unwrap_or_default();
        let e = Editor {
            id,
            server,
            server_name,
            db,
            schema,
            name,
            top: 200,
            cols: Vec::new(),
            rows: Vec::new(),
            editing: None,
            current: 0,
            loading: true,
            saving: None,
            error: None,
            show_sql: false,
            confirm_delete: None,
        };
        let sql = e.load_sql();
        self.editors.push(e);
        self.fetch(server, sql, crate::app::Pending::Editor { id, save: None });
        self.show_document(Pane::EditRows(id));
    }

    pub(crate) fn editor_fetched(&mut self, id: u64, save: Option<(usize, bool)>, result: Result<Vec<Table>, String>) {
        let Some(e) = self.editors.iter_mut().find(|e| e.id == id) else { return };
        match save {
            None => e.loaded(result),
            Some((i, delete)) => {
                e.saving = None;
                match result {
                    Ok(_) if delete => {
                        if i < e.rows.len() {
                            e.rows.remove(i);
                        }
                        e.current = e.current.min(e.rows.len().saturating_sub(1));
                    }
                    Ok(_) => {
                        let reload = e.rows.get(i).is_some_and(|r| r.state == RowState::New);
                        if let Some(r) = e.rows.get_mut(i) {
                            r.orig = r.cur.clone();
                            r.state = RowState::Clean;
                            r.error = None;
                        }
                        if reload {
                            // Pick up identity and default values the server filled in.
                            e.loading = true;
                            let (server, sql) = (e.server, e.load_sql());
                            self.fetch(server, sql, crate::app::Pending::Editor { id, save: None });
                        }
                    }
                    Err(err) => {
                        if let Some(r) = e.rows.get_mut(i) {
                            r.error = Some(err.clone());
                        }
                        e.error = Some(format!("No row was updated.\n\nThe data in row {} was not committed.\nError Message: {err}\n\nCorrect the errors and retry or press ESC to cancel the change(s).", i + 1));
                    }
                }
            }
        }
    }

    fn editor_save(&mut self, id: u64, row: usize, delete: bool) {
        let Some(e) = self.editors.iter_mut().find(|e| e.id == id) else { return };
        if e.saving.is_some() {
            return;
        }
        let Some(sql) = e.save_sql(row, delete) else {
            if let Some(r) = e.rows.get_mut(row)
                && r.state == RowState::Dirty
            {
                r.state = RowState::Clean;
            }
            return;
        };
        e.saving = Some(row);
        e.error = None;
        let server = e.server;
        self.fetch(server, sql, crate::app::Pending::Editor { id, save: Some((row, delete)) });
    }

    pub(crate) fn edit_rows_pane(&mut self, ui: &mut egui::Ui, id: u64) {
        let mut save: Option<(usize, bool)> = None;
        let mut reload = false;
        {
            let Some(e) = self.editors.iter_mut().find(|e| e.id == id) else { return };
            ui.horizontal(|ui| {
                if crate::icons::tool_button(ui, crate::icons::Icon::Execute, "Execute SQL (Ctrl+R)", !e.loading) {
                    reload = true;
                }
                ui.add_enabled(false, egui::Button::new("Verify SQL Syntax"));
                ui.separator();
                ui.toggle_value(&mut e.show_sql, "Show SQL Pane");
                ui.add_enabled(false, egui::Button::new("Show Diagram Pane"));
                ui.add_enabled(false, egui::Button::new("Show Criteria Pane"));
                if e.loading || e.saving.is_some() {
                    ui.spinner();
                }
            });
            if e.show_sql {
                let mut sql = e.select_sql();
                ui.add(egui::TextEdit::multiline(&mut sql).code_editor().desired_rows(3).desired_width(f32::INFINITY));
            }
            if let Some(err) = e.error.clone() {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new("Microsoft SQL Server Management Studio").strong());
                    ui.add(egui::Label::new(RichText::new(err).color(RED)).wrap());
                    if ui.button("OK").clicked() {
                        e.error = None;
                    }
                });
            }
            if let Some(i) = e.confirm_delete {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label("You are about to delete 1 row(s).");
                    ui.label("Click Yes to permanently delete these rows. You won't be able to undo those changes.");
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            save = Some((i, true));
                            e.confirm_delete = None;
                        }
                        if ui.button("No").clicked() {
                            e.confirm_delete = None;
                        }
                    });
                });
            }
            if !e.loading && e.cols.is_empty() {
                ui.weak("Loading…");
            }
            let row_h = 20.0;
            let ncols = e.cols.len();
            let leaving = |e: &Editor, to: usize| -> Option<(usize, bool)> {
                let cur = e.current;
                if cur != to && e.rows.get(cur).is_some_and(|r| r.state != RowState::Clean) { Some((cur, false)) } else { None }
            };
            egui::ScrollArea::both().id_salt(("edit_rows", id)).auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new(("edit_grid", id)).num_columns(ncols + 1).striped(true).spacing([1.0, 1.0]).min_row_height(row_h).show(ui, |ui| {
                    ui.label("");
                    for c in &e.cols {
                        ui.strong(&c.name);
                    }
                    ui.end_row();
                    let n = e.rows.len();
                    for i in 0..=n {
                        let is_new_slot = i == n;
                        let marker = if is_new_slot {
                            "*"
                        } else if e.rows[i].error.is_some() {
                            "❗"
                        } else if e.rows[i].state != RowState::Clean {
                            "✏"
                        } else if e.current == i {
                            "▶"
                        } else {
                            ""
                        };
                        let head = ui.add(egui::Button::selectable(e.current == i, marker).min_size(egui::vec2(22.0, row_h)));
                        if !is_new_slot {
                            head.context_menu(|ui| {
                                if ui.button("Delete").clicked() {
                                    e.confirm_delete = Some(i);
                                    ui.close();
                                }
                            });
                        }
                        for j in 0..ncols {
                            let editing_here = matches!(&e.editing, Some((r, c, _)) if *r == i && *c == j);
                            if editing_here {
                                let mut done = false;
                                if let Some((_, _, text)) = e.editing.as_mut() {
                                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(140.0));
                                    r.request_focus();
                                    if r.lost_focus() || ui.input(|i| i.key_pressed(Key::Enter)) {
                                        done = true;
                                    }
                                }
                                if done && let Some((r, c, text)) = e.editing.take() {
                                    if r == e.rows.len() {
                                        let b = e.blank();
                                        e.rows.push(b);
                                    }
                                    if let Some(row) = e.rows.get_mut(r) {
                                        let v = if text == "NULL" { None } else { Some(text) };
                                        if row.cur.get(c) != Some(&v) {
                                            row.cur[c] = v;
                                            if row.state == RowState::Clean {
                                                row.state = RowState::Dirty;
                                            }
                                        }
                                    }
                                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                                        save = Some((r, false));
                                    }
                                }
                                continue;
                            }
                            let value = if is_new_slot { None } else { e.rows[i].cur.get(j).cloned().flatten() };
                            let text = match &value {
                                Some(v) => RichText::new(v.replace('\n', " ")),
                                None if is_new_slot => RichText::new("NULL").weak().italics(),
                                None => RichText::new("NULL").italics(),
                            };
                            let r = crate::props::list_item(ui, false, text, 140.0);
                            if r.clicked() && e.cols[j].editable && e.saving.is_none() {
                                if let Some(s) = leaving(e, i) {
                                    save = Some(s);
                                }
                                e.current = i;
                                e.editing = Some((i, j, value.unwrap_or_else(|| "NULL".into())));
                            } else if r.clicked() {
                                if let Some(s) = leaving(e, i) {
                                    save = Some(s);
                                }
                                e.current = i;
                            }
                        }
                        ui.end_row();
                    }
                });
            });
            if ui.input(|i| i.key_pressed(Key::Escape)) && e.editing.is_none() {
                if let Some(r) = e.rows.get_mut(e.current) {
                    if r.state == RowState::Dirty {
                        r.cur = r.orig.clone();
                        r.state = RowState::Clean;
                        r.error = None;
                    } else if r.state == RowState::New {
                        let cur = e.current;
                        e.rows.remove(cur);
                    }
                }
                e.error = None;
            }
            ui.horizontal(|ui| {
                ui.label(format!("{} rows", e.rows.len()));
                ui.weak("Cell is Read Only for identity, computed and rowversion columns.");
            });
        }
        if reload {
            if let Some(e) = self.editors.iter_mut().find(|e| e.id == id) {
                e.loading = true;
                let (server, sql) = (e.server, e.load_sql());
                self.fetch(server, sql, crate::app::Pending::Editor { id, save: None });
            }
        } else if let Some((row, delete)) = save {
            self.editor_save(id, row, delete);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed() -> Editor {
        Editor {
            id: 1,
            server: 1,
            server_name: "s".into(),
            db: "AW".into(),
            schema: "dbo".into(),
            name: "T".into(),
            top: 200,
            cols: vec![
                Col { name: "Id".into(), ty: "int".into(), editable: false, key: true, comparable: true },
                Col { name: "Name".into(), ty: "nvarchar".into(), editable: true, key: false, comparable: true },
            ],
            rows: vec![Row { orig: vec![Some("1".into()), Some("a".into())], cur: vec![Some("1".into()), Some("b'c".into())], state: RowState::Dirty, error: None }],
            editing: None,
            current: 0,
            loading: false,
            saving: None,
            error: None,
            show_sql: false,
            confirm_delete: None,
        }
    }

    #[test]
    fn update_uses_the_key() {
        let s = ed().save_sql(0, false).unwrap();
        assert!(s.contains("UPDATE [dbo].[T] SET [Name] = N''b''''c'' WHERE [Id] = 1"), "{s}");
        let d = ed().save_sql(0, true).unwrap();
        assert!(d.contains("DELETE FROM [dbo].[T] WHERE [Id] = 1"), "{d}");
    }
}
