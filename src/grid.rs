//! The results grid's selection and clipboard, as SSMS does them.
//!
//! Click a cell, a row number or a column header; drag to extend; Shift+click
//! extends from the anchor; Ctrl+click adds another range; the corner selects
//! everything. Copy gives tab-separated text, one line per row, NULL as
//! `NULL`, and only the rows and columns the selection touches.

use crate::app::ResultSet;

/// What a press started on, which decides how a drag or Shift+click grows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Cell,
    Row,
    Col,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GridSel {
    /// Which result set of the window the selection is in.
    pub set: usize,
    /// Inclusive `[row0, col0, row1, col1]`, already ordered.
    pub ranges: Vec<[usize; 4]>,
    pub anchor: (usize, usize),
    pub cursor: (usize, usize),
    pub pick: Pick,
    /// A button is down and the selection follows the pointer.
    pub dragging: bool,
}

fn span(pick: Pick, a: (usize, usize), b: (usize, usize), rows: usize, cols: usize) -> [usize; 4] {
    let (r0, r1) = (a.0.min(b.0), a.0.max(b.0));
    let (c0, c1) = (a.1.min(b.1), a.1.max(b.1));
    match pick {
        Pick::Cell => [r0, c0, r1, c1],
        Pick::Row => [r0, 0, r1, cols.saturating_sub(1)],
        Pick::Col => [0, c0, rows.saturating_sub(1), c1],
    }
}

impl GridSel {
    pub fn cell(set: usize, r: usize, c: usize) -> Self {
        Self { set, ranges: vec![[r, c, r, c]], anchor: (r, c), cursor: (r, c), pick: Pick::Cell, dragging: false }
    }

    pub fn all(set: usize, rows: usize, cols: usize) -> Self {
        let mut s = Self::cell(set, 0, 0);
        if rows > 0 && cols > 0 {
            s.ranges = vec![[0, 0, rows - 1, cols - 1]];
        } else {
            s.ranges.clear();
        }
        s
    }

    pub fn contains(&self, r: usize, c: usize) -> bool {
        self.ranges.iter().any(|g| r >= g[0] && r <= g[2] && c >= g[1] && c <= g[3])
    }

    pub fn row_selected(&self, r: usize, cols: usize) -> bool {
        cols > 0 && self.ranges.iter().any(|g| r >= g[0] && r <= g[2] && g[1] == 0 && g[3] + 1 >= cols)
    }

    pub fn col_selected(&self, c: usize, rows: usize) -> bool {
        rows > 0 && self.ranges.iter().any(|g| c >= g[1] && c <= g[3] && g[0] == 0 && g[2] + 1 >= rows)
    }

    /// A press on a cell, row number or column header.
    pub fn press(prev: Option<&GridSel>, set: usize, pick: Pick, at: (usize, usize), shift: bool, ctrl: bool, (rows, cols): (usize, usize)) -> Self {
        let prev = prev.filter(|p| p.set == set);
        match prev {
            Some(p) if shift => {
                let mut s = p.clone();
                let range = span(s.pick, s.anchor, at, rows, cols);
                match s.ranges.last_mut() {
                    Some(last) => *last = range,
                    None => s.ranges.push(range),
                }
                s.cursor = at;
                s.dragging = true;
                s
            }
            Some(p) if ctrl => {
                let mut s = p.clone();
                s.ranges.push(span(pick, at, at, rows, cols));
                s.anchor = at;
                s.cursor = at;
                s.pick = pick;
                s.dragging = true;
                s
            }
            _ => Self { set, ranges: vec![span(pick, at, at, rows, cols)], anchor: at, cursor: at, pick, dragging: true },
        }
    }

    /// The pointer moved over another cell while the button is down.
    pub fn drag_to(&mut self, at: (usize, usize), rows: usize, cols: usize) {
        let range = span(self.pick, self.anchor, at, rows, cols);
        if let Some(last) = self.ranges.last_mut() {
            *last = range;
        }
        self.cursor = at;
    }

    /// Arrow keys, Home/End, Page Up/Down: move the current cell, or with
    /// Shift grow the selection to it.
    pub fn step(&mut self, dr: isize, dc: isize, shift: bool, rows: usize, cols: usize) {
        if rows == 0 || cols == 0 {
            return;
        }
        let r = self.cursor.0.saturating_add_signed(dr).min(rows - 1);
        let c = self.cursor.1.saturating_add_signed(dc).min(cols - 1);
        if shift {
            self.pick = Pick::Cell;
            self.drag_to((r, c), rows, cols);
        } else {
            *self = Self::cell(self.set, r, c);
        }
    }

    /// Rows and columns the selection touches, in order.
    fn extent(&self) -> (Vec<usize>, Vec<usize>) {
        let mut rows: Vec<usize> = Vec::new();
        let mut cols: Vec<usize> = Vec::new();
        for g in &self.ranges {
            rows.extend(g[0]..=g[2]);
            cols.extend(g[1]..=g[3]);
        }
        rows.sort_unstable();
        rows.dedup();
        cols.sort_unstable();
        cols.dedup();
        (rows, cols)
    }

    /// The text Copy / Copy with Headers puts on the clipboard.
    pub fn copy_text(&self, set: &ResultSet, headers: bool, retain_crlf: bool) -> String {
        let (rows, cols) = self.extent();
        let cols: Vec<usize> = cols.into_iter().filter(|c| *c < set.columns.len()).collect();
        let mut lines = Vec::with_capacity(rows.len() + 1);
        if headers {
            lines.push(cols.iter().map(|c| set.columns[*c].name.as_str()).collect::<Vec<_>>().join("\t"));
        }
        for r in rows {
            let Some(row) = set.rows.get(r) else { continue };
            let line: Vec<String> = cols
                .iter()
                .map(|c| {
                    if !self.contains(r, *c) {
                        return String::new();
                    }
                    let v = row.get(*c).cloned().flatten().unwrap_or_else(|| "NULL".into());
                    if retain_crlf { v } else { v.replace("\r\n", " ").replace(['\r', '\n'], " ") }
                })
                .collect();
            lines.push(line.join("\t"));
        }
        lines.join(NEWLINE)
    }
}

/// SSMS ends copied lines with CR LF; elsewhere a bare LF pastes cleanly.
#[cfg(windows)]
pub const NEWLINE: &str = "\r\n";
#[cfg(not(windows))]
pub const NEWLINE: &str = "\n";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_set;

    fn set() -> ResultSet {
        test_set(&["Id", "Name", "Note"], &[&[Some("1"), Some("Ann"), None], &[Some("2"), Some("Bo"), Some("two\r\nlines")], &[Some("3"), Some("Cy"), Some("x")]])
    }

    #[test]
    fn copy_a_cell_and_with_headers() {
        let s = set();
        let sel = GridSel::cell(0, 0, 1);
        assert_eq!(sel.copy_text(&s, false, false), "Ann");
        assert_eq!(sel.copy_text(&s, true, false), ["Name", "Ann"].join(NEWLINE));
        let sel = GridSel::cell(0, 0, 2);
        assert_eq!(sel.copy_text(&s, false, false), "NULL");
    }

    #[test]
    fn drag_rows_columns_and_all() {
        let s = set();
        let mut sel = GridSel::press(None, 0, Pick::Cell, (0, 0), false, false, (3, 3));
        sel.drag_to((1, 1), 3, 3);
        assert_eq!(sel.copy_text(&s, true, false), ["Id\tName", "1\tAnn", "2\tBo"].join(NEWLINE));
        let sel = GridSel::press(None, 0, Pick::Row, (1, 0), false, false, (3, 3));
        assert_eq!(sel.copy_text(&s, false, false), "2\tBo\ttwo lines");
        assert_eq!(sel.copy_text(&s, false, true), "2\tBo\ttwo\r\nlines");
        assert!(sel.row_selected(1, 3));
        let sel = GridSel::press(None, 0, Pick::Col, (0, 1), false, false, (3, 3));
        assert_eq!(sel.copy_text(&s, false, false), ["Ann", "Bo", "Cy"].join(NEWLINE));
        assert!(sel.col_selected(1, 3));
        assert_eq!(GridSel::all(0, 3, 3).copy_text(&s, false, false).lines().count(), 3);
    }

    #[test]
    fn shift_extends_and_ctrl_adds() {
        let s = set();
        let a = GridSel::press(None, 0, Pick::Cell, (0, 0), false, false, (3, 3));
        let b = GridSel::press(Some(&a), 0, Pick::Cell, (2, 0), true, false, (3, 3));
        assert_eq!(b.copy_text(&s, false, false), ["1", "2", "3"].join(NEWLINE));
        // Ctrl+click Cy: rows 0-2, columns Id and Name; Ann and Bo were not picked.
        let c = GridSel::press(Some(&b), 0, Pick::Cell, (2, 1), false, true, (3, 3));
        assert_eq!(c.copy_text(&s, false, false), ["1\t", "2\t", "3\tCy"].join(NEWLINE));
        // A press in another result set starts over.
        assert_eq!(GridSel::press(Some(&c), 1, Pick::Cell, (0, 0), true, false, (3, 3)).ranges, vec![[0, 0, 0, 0]]);
    }

    #[test]
    fn keys_move_and_extend() {
        let mut sel = GridSel::cell(0, 0, 0);
        sel.step(1, 1, false, 3, 3);
        assert_eq!(sel.ranges, vec![[1, 1, 1, 1]]);
        sel.step(5, 0, true, 3, 3);
        assert_eq!(sel.ranges, vec![[1, 1, 2, 1]]);
        sel.step(-9, -9, false, 3, 3);
        assert_eq!(sel.cursor, (0, 0));
    }

    #[test]
    fn save_writes_csv_and_tab_text() {
        let s = set();
        let csv = s.save_text(true, true, false);
        assert_eq!(csv.lines().next(), Some("Id,Name,Note"));
        assert!(csv.contains("1,Ann,NULL\r\n2,Bo,two lines\r\n"), "{csv}");
        assert!(s.save_text(false, false, true).starts_with("1\tAnn\tNULL\r\n2\tBo\ttwo\r\nlines\r\n"));
    }
}
