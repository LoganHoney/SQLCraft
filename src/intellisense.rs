//! IntelliSense-style completion in query windows: keywords, functions,
//! databases, schemas, tables, views, routines and columns of the window's
//! database, listed under the caret as you type or on Ctrl+Space.

use std::collections::HashMap;

use eframe::egui::{self, Key, RichText};

use crate::app::App;
use crate::db::Table;
use crate::format::qi;
use crate::icons::{self, Icon};
use crate::tsql;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CandKind {
    Keyword,
    Function,
    Database,
    Schema,
    Table,
    View,
    Procedure,
    Routine,
    Column,
}

impl CandKind {
    fn icon(self) -> Icon {
        match self {
            CandKind::Keyword => Icon::Generic,
            CandKind::Function | CandKind::Routine => Icon::Function,
            CandKind::Database => Icon::Database,
            CandKind::Schema => Icon::Schema,
            CandKind::Table => Icon::Table,
            CandKind::View => Icon::View,
            CandKind::Procedure => Icon::Procedure,
            CandKind::Column => Icon::Column,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Cand {
    pub text: String,
    pub kind: CandKind,
}

/// The names of one database, loaded once per (server, database).
#[derive(Default, Clone)]
pub(crate) struct Names {
    pub schemas: Vec<String>,
    /// (schema, name, kind)
    pub objects: Vec<(String, String, CandKind)>,
    /// (schema, table, column)
    pub columns: Vec<(String, String, String)>,
}

pub(crate) struct Popup {
    pub tab: u64,
    /// Character index where the word being completed starts.
    pub start: usize,
    pub selected: usize,
    pub items: Vec<Cand>,
    pub at: egui::Pos2,
}

pub(crate) fn names_sql(db: &str) -> String {
    format!(
        "EXEC {}.sys.sp_executesql N'SELECT s.name AS schema_name, o.name, RTRIM(o.type) AS type FROM sys.objects o JOIN sys.schemas s ON s.schema_id = o.schema_id \
         WHERE o.type IN (''U'', ''V'', ''P'', ''FN'', ''IF'', ''TF'', ''SN'', ''PC''); \
         SELECT name FROM sys.schemas WHERE schema_id < 16384; \
         SELECT OBJECT_SCHEMA_NAME(c.object_id) AS schema_name, o.name AS tname, c.name FROM sys.columns c JOIN sys.objects o ON o.object_id = c.object_id \
         WHERE o.type IN (''U'', ''V'', ''IF'', ''TF'') AND o.is_ms_shipped = 0;';",
        qi(db)
    )
}

pub(crate) fn parse_names(tables: &[Table]) -> Names {
    let o = tables.first().cloned().unwrap_or_default();
    let s = tables.get(1).cloned().unwrap_or_default();
    let c = tables.get(2).cloned().unwrap_or_default();
    Names {
        schemas: (0..s.rows.len()).map(|r| s.get(r, "name").to_string()).collect(),
        objects: (0..o.rows.len())
            .map(|r| {
                let kind = match o.get(r, "type") {
                    "U" => CandKind::Table,
                    "V" => CandKind::View,
                    "P" | "PC" => CandKind::Procedure,
                    "SN" => CandKind::Table,
                    _ => CandKind::Routine,
                };
                (o.get(r, "schema_name").to_string(), o.get(r, "name").to_string(), kind)
            })
            .collect(),
        columns: (0..c.rows.len()).map(|r| (c.get(r, "schema_name").to_string(), c.get(r, "tname").to_string(), c.get(r, "name").to_string())).collect(),
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '@' || c == '#' || c == '$'
}

fn unbracket(s: &str) -> String {
    s.trim_matches(|c| c == '[' || c == ']' || c == '"').to_string()
}

/// The word before the caret and the dotted names before it: `dbo.Per` gives (["dbo"], "Per").
pub(crate) fn context(text: &str, caret: usize) -> (usize, Vec<String>, String) {
    let chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    let mut start = caret;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let word: String = chars[start..caret].iter().collect();
    let mut quals = Vec::new();
    let mut i = start;
    while i > 0 && chars[i - 1] == '.' {
        let end = i - 1;
        let mut s = end;
        if s > 0 && chars[s - 1] == ']' {
            while s > 0 && chars[s - 1] != '[' {
                s -= 1;
            }
            s = s.saturating_sub(1);
        } else {
            while s > 0 && is_word(chars[s - 1]) {
                s -= 1;
            }
        }
        quals.insert(0, unbracket(&chars[s..end].iter().collect::<String>()));
        i = s;
    }
    (start, quals, word)
}

/// `FROM Person.Person p` maps alias `p` to (Person, Person).
fn aliases(text: &str) -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    let toks: Vec<String> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')' || c == ';')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    for (i, t) in toks.iter().enumerate() {
        let up = t.to_uppercase();
        if (up == "FROM" || up == "JOIN" || up == "UPDATE" || up == "INTO") && i + 1 < toks.len() {
            let name = &toks[i + 1];
            let parts: Vec<String> = name.split('.').map(unbracket).collect();
            let (schema, table) = match parts.as_slice() {
                [t] => (String::new(), t.clone()),
                [.., s, t] => (s.clone(), t.clone()),
                _ => continue,
            };
            let mut j = i + 2;
            if toks.get(j).is_some_and(|a| a.eq_ignore_ascii_case("AS")) {
                j += 1;
            }
            if let Some(a) = toks.get(j) {
                let au = a.to_uppercase();
                let reserved = ["WHERE", "JOIN", "INNER", "LEFT", "RIGHT", "FULL", "CROSS", "ON", "GROUP", "ORDER", "SET", "WITH", "OUTER", "UNION", "GO", "VALUES", "SELECT"];
                if !reserved.contains(&au.as_str()) {
                    map.insert(a.to_lowercase(), (schema.clone(), table.clone()));
                }
            }
            map.insert(table.to_lowercase(), (schema, table));
        }
    }
    map
}

pub(crate) fn candidates(text: &str, caret: usize, names: Option<&Names>, dbs: &[String]) -> (usize, Vec<Cand>) {
    let (start, quals, word) = context(text, caret);
    let lw = word.to_lowercase();
    let keep = |s: &str| lw.is_empty() || s.to_lowercase().starts_with(&lw);
    let mut out: Vec<Cand> = Vec::new();
    let empty = Names::default();
    let n = names.unwrap_or(&empty);
    if let Some(q) = quals.last() {
        let ql = q.to_lowercase();
        // schema.  -> its objects
        let is_schema = n.schemas.iter().any(|s| s.to_lowercase() == ql);
        if is_schema {
            for (s, name, k) in &n.objects {
                if s.to_lowercase() == ql && keep(name) {
                    out.push(Cand { text: name.clone(), kind: *k });
                }
            }
        }
        // table or alias.  -> its columns
        let al = aliases(text);
        let by_name = || n.objects.iter().find(|(_, o, _)| o.to_lowercase() == ql).map(|(s, o, _)| (s.clone(), o.clone()));
        let target = al.get(&ql).cloned().filter(|(_, t)| !t.is_empty()).or_else(|| if is_schema { None } else { by_name() });
        if let Some((schema, table)) = target {
            for (s, t, c) in &n.columns {
                if t.eq_ignore_ascii_case(&table) && (schema.is_empty() || s.eq_ignore_ascii_case(&schema)) && keep(c) && !out.iter().any(|x| x.text == *c) {
                    out.push(Cand { text: c.clone(), kind: CandKind::Column });
                }
            }
        }
        // database.  -> schemas
        if dbs.iter().any(|d| d.to_lowercase() == ql) {
            for s in ["dbo", "sys", "INFORMATION_SCHEMA"] {
                if keep(s) {
                    out.push(Cand { text: s.into(), kind: CandKind::Schema });
                }
            }
        }
    } else {
        if lw.is_empty() {
            return (start, Vec::new());
        }
        // Columns of the tables named in the statement come first.
        let al = aliases(text);
        for (schema, table) in al.values() {
            for (s, t, c) in &n.columns {
                if t.eq_ignore_ascii_case(table) && (schema.is_empty() || s.eq_ignore_ascii_case(schema)) && keep(c) && !out.iter().any(|x| x.text == *c) {
                    out.push(Cand { text: c.clone(), kind: CandKind::Column });
                }
            }
        }
        for d in dbs {
            if keep(d) {
                out.push(Cand { text: d.clone(), kind: CandKind::Database });
            }
        }
        for s in &n.schemas {
            if keep(s) {
                out.push(Cand { text: s.clone(), kind: CandKind::Schema });
            }
        }
        for (_, name, k) in &n.objects {
            if keep(name) && !out.iter().any(|x| x.text == *name) {
                out.push(Cand { text: name.clone(), kind: *k });
            }
        }
        for f in tsql::FUNCTIONS {
            if keep(f) {
                out.push(Cand { text: f.to_string(), kind: CandKind::Function });
            }
        }
        for k in tsql::KEYWORDS {
            if keep(k) {
                out.push(Cand { text: k.to_string(), kind: CandKind::Keyword });
            }
        }
    }
    out.sort_by_key(|a| a.text.to_lowercase());
    out.dedup_by(|a, b| a.text.eq_ignore_ascii_case(&b.text) && a.kind == b.kind);
    (start, out)
}

impl App {
    pub(crate) fn intellisense_cache_clear(&mut self) {
        self.names.clear();
        self.notify("IntelliSense cache refreshed.", false);
    }

    /// Opens (or updates) the list for the tab's caret. `explicit` is Ctrl+Space.
    pub(crate) fn open_completion(&mut self, tab_id: u64, explicit: bool) {
        if !explicit && !self.settings.intellisense {
            return;
        }
        let Some(tab) = self.tab(tab_id) else { return };
        let caret = tab.selection.map(|s| s.1).unwrap_or(0);
        let db = tab.database.clone();
        let server = tab.server;
        let at = tab.caret.unwrap_or_default();
        let text = tab.sql.clone();
        if let Some(server) = server
            && !db.is_empty()
            && !self.names.contains_key(&(server, db.clone()))
        {
            self.names.insert((server, db.clone()), Names::default());
            self.fetch_names(server, db.clone());
        }
        let dbs = server.and_then(|s| self.server(s)).map(|s| s.databases.clone()).unwrap_or_default();
        let names = server.and_then(|s| self.names.get(&(s, db)));
        let (start, items) = candidates(&text, caret, names, &dbs);
        if items.is_empty() {
            self.completion = None;
            return;
        }
        let selected = self.completion.as_ref().filter(|p| p.tab == tab_id).map(|p| p.selected.min(items.len() - 1)).unwrap_or(0);
        self.completion = Some(Popup { tab: tab_id, start, selected, items, at });
    }

    /// Before the editor draws: arrow keys, Enter and Tab belong to the list while it is open.
    pub(crate) fn completion_keys(&mut self, ctx: &egui::Context, tab_id: u64) {
        let Some(p) = self.completion.as_mut().filter(|p| p.tab == tab_id) else { return };
        let (up, down, accept, esc, pgup, pgdn) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, Key::Enter) || i.consume_key(egui::Modifiers::NONE, Key::Tab),
                i.consume_key(egui::Modifiers::NONE, Key::Escape),
                i.consume_key(egui::Modifiers::NONE, Key::PageUp),
                i.consume_key(egui::Modifiers::NONE, Key::PageDown),
            )
        });
        let n = p.items.len();
        if up {
            p.selected = p.selected.saturating_sub(1);
        }
        if down {
            p.selected = (p.selected + 1).min(n.saturating_sub(1));
        }
        if pgup {
            p.selected = p.selected.saturating_sub(10);
        }
        if pgdn {
            p.selected = (p.selected + 10).min(n.saturating_sub(1));
        }
        if esc {
            self.completion = None;
        } else if accept {
            self.accept_completion();
        }
    }

    fn accept_completion(&mut self) {
        let Some(p) = self.completion.take() else { return };
        let Some(c) = p.items.get(p.selected).cloned() else { return };
        let Some(tab) = self.tab_mut(p.tab) else { return };
        let caret = tab.selection.map(|s| s.1).unwrap_or(0);
        let a = tsql::char_to_byte(&tab.sql, p.start);
        let b = tsql::char_to_byte(&tab.sql, caret);
        if a > b || b > tab.sql.len() {
            return;
        }
        let needs_brackets = c.kind != CandKind::Keyword && c.kind != CandKind::Function && c.text.chars().any(|ch| !(ch.is_alphanumeric() || ch == '_'));
        let text = if needs_brackets { qi(&c.text) } else { c.text.clone() };
        tab.sql.replace_range(a..b, &text);
        let pos = p.start + text.chars().count();
        tab.set_selection = Some((pos, pos));
    }

    /// After the editor: reopen or close the list as the text changes, and draw it.
    pub(crate) fn completion_after_edit(&mut self, ctx: &egui::Context, tab_id: u64, changed: bool, typed: Option<char>) {
        if changed {
            match typed {
                Some(c) if c == '.' || (is_word(c) && !c.is_ascii_digit()) => {
                    let (_, quals, word) = self.tab(tab_id).map(|t| context(&t.sql, t.selection.map(|s| s.1).unwrap_or(0))).unwrap_or_default();
                    if c == '.' || !quals.is_empty() || word.chars().count() >= 1 || self.completion.is_some() {
                        self.open_completion(tab_id, false);
                    }
                }
                _ => self.completion = None,
            }
        }
        let Some(p) = self.completion.as_ref().filter(|p| p.tab == tab_id) else { return };
        let mut clicked = None;
        egui::Area::new(egui::Id::unique(("completion", tab_id))).order(egui::Order::Foreground).fixed_pos(p.at + egui::vec2(0.0, 18.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(2.0).show(ui, |ui| {
                ui.set_width(300.0);
                // SSMS shows nine rows before it scrolls.
                let row = ui.spacing().interact_size.y.max(20.0) + ui.spacing().item_spacing.y;
                let height = (p.items.len().min(9) as f32 * row).max(row);
                egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
                    for (i, c) in p.items.iter().enumerate() {
                        let r = ui.horizontal(|ui| {
                            icons::show(ui, c.kind.icon());
                            let text = if c.kind == CandKind::Keyword { RichText::new(&c.text).weak() } else { RichText::new(&c.text) };
                            crate::props::list_item(ui, i == p.selected, text, 266.0)
                        });
                        if i == p.selected {
                            r.response.scroll_to_me(None);
                        }
                        if r.inner.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
            });
        });
        if let Some(i) = clicked {
            if let Some(p) = self.completion.as_mut() {
                p.selected = i;
            }
            self.accept_completion();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_reads_qualifiers() {
        let (start, q, w) = context("SELECT * FROM [Person].Pers", 27);
        assert_eq!((start, q, w), (23, vec!["Person".to_string()], "Pers".to_string()));
        let (_, q, w) = context("SELECT p.", 9);
        assert_eq!((q, w), (vec!["p".to_string()], String::new()));
    }

    #[test]
    fn alias_columns_are_offered() {
        let names = Names {
            schemas: vec!["Person".into()],
            objects: vec![("Person".into(), "Person".into(), CandKind::Table)],
            columns: vec![("Person".into(), "Person".into(), "FirstName".into()), ("Person".into(), "Person".into(), "LastName".into())],
        };
        let text = "SELECT p.F FROM Person.Person p";
        let (_, c) = candidates(text, 10, Some(&names), &[]);
        assert_eq!(c.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), vec!["FirstName"]);
        let (_, c) = candidates("SELECT * FROM Person.", 21, Some(&names), &[]);
        assert_eq!(c[0].text, "Person");
    }
}
