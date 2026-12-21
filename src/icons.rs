//! Small vector icons for Object Explorer, menus and dialogs, drawn with the
//! egui painter in the style of SSMS's 16x16 tree icons (drawn here, not
//! copied from any image file).

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Server,
    Folder,
    FolderSystem,
    Database,
    Table,
    View,
    Procedure,
    Function,
    Column,
    PrimaryKey,
    ForeignKey,
    Key,
    Index,
    Trigger,
    Constraint,
    Statistic,
    Login,
    LoginDisabled,
    User,
    Role,
    AppRole,
    Schema,
    Credential,
    Job,
    JobDisabled,
    Synonym,
    Type,
    Sequence,
    Assembly,
    Certificate,
    LinkedServer,
    Endpoint,
    Log,
    Agent,
    Operator,
    Alert,
    Snapshot,
    Page,
    Generic,
    // Toolbar commands
    NewQuery,
    Open,
    Save,
    SaveAll,
    Execute,
    Stop,
    Parse,
    EstimatedPlan,
    ActualPlan,
    QueryOptions,
    ResultsText,
    ResultsGrid,
    ResultsFile,
    CommentOut,
    Uncomment,
    Outdent,
    Indent,
    TemplateValues,
    Connect,
    Disconnect,
    Refresh,
    Filter,
    CollapseAll,
    Properties,
    Undo,
    Redo,
    Script,
    Help,
}

const FOLDER: Color32 = Color32::from_rgb(0xDC, 0xB6, 0x7A);
const FOLDER_DARK: Color32 = Color32::from_rgb(0xB8, 0x8F, 0x4C);
const BLUE: Color32 = Color32::from_rgb(0x1B, 0x76, 0xC9);
const DB_BODY: Color32 = Color32::from_rgb(0xC9, 0xD3, 0xDE);
const DB_EDGE: Color32 = Color32::from_rgb(0x4F, 0x62, 0x78);
const GOLD: Color32 = Color32::from_rgb(0xE8, 0xB4, 0x1E);
const GREEN: Color32 = Color32::from_rgb(0x38, 0x8A, 0x34);
const RED: Color32 = Color32::from_rgb(0xD1, 0x34, 0x38);
const GREY: Color32 = Color32::from_rgb(0x84, 0x84, 0x84);
const PURPLE: Color32 = Color32::from_rgb(0x88, 0x4E, 0xA8);
const WHITE: Color32 = Color32::WHITE;

/// Reserves a 16x16 spot in the layout and draws `icon` there.
pub fn show(ui: &mut egui::Ui, icon: Icon) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
    paint(ui.painter(), rect, icon, ui.visuals().dark_mode);
    resp
}

/// Draws `icon` into a 16x16 `rect`.
pub fn paint(p: &egui::Painter, rect: Rect, icon: Icon, dark: bool) {
    let o = rect.min;
    // Coordinates below are in a 16x16 grid.
    let at = |x: f32, y: f32| pos2(o.x + x, o.y + y);
    let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), vec2(w, h));
    let line = |a: Pos2, b: Pos2, c: Color32, w: f32| p.line_segment([a, b], Stroke::new(w, c));
    let ink = if dark { Color32::from_gray(0xD0) } else { Color32::from_gray(0x42) };
    let paper = if dark { Color32::from_gray(0x3A) } else { WHITE };
    match icon {
        Icon::Folder | Icon::FolderSystem => {
            p.rect_filled(r(1.0, 3.0, 6.0, 3.0), 1.0, FOLDER_DARK);
            p.rect_filled(r(1.0, 4.5, 14.0, 9.5), 1.0, FOLDER);
            p.rect_stroke(r(1.0, 4.5, 14.0, 9.5), 1.0, Stroke::new(1.0, FOLDER_DARK), StrokeKind::Inside);
            if icon == Icon::FolderSystem {
                p.circle_filled(at(11.5, 10.5), 3.0, GREY);
                p.circle_filled(at(11.5, 10.5), 1.2, FOLDER);
            }
        }
        Icon::Database | Icon::Snapshot => {
            cylinder(p, r(3.0, 1.5, 10.0, 13.0), DB_BODY, DB_EDGE);
            if icon == Icon::Snapshot {
                p.rect_filled(r(9.0, 9.0, 6.0, 6.0), 0.0, BLUE);
            }
        }
        Icon::Server => {
            p.rect_filled(r(3.0, 1.0, 9.0, 14.0), 1.0, Color32::from_rgb(0x6B, 0x7B, 0x8C));
            p.rect_filled(r(4.5, 3.0, 6.0, 1.5), 0.0, Color32::from_rgb(0xC9, 0xD3, 0xDE));
            p.rect_filled(r(4.5, 6.0, 6.0, 1.5), 0.0, Color32::from_rgb(0xC9, 0xD3, 0xDE));
            // Connected: the green "running" triangle.
            let tri = vec![at(9.5, 9.0), at(15.5, 12.0), at(9.5, 15.0)];
            p.add(Shape::convex_polygon(tri, GREEN, Stroke::new(0.5, WHITE)));
        }
        Icon::Table | Icon::View | Icon::Synonym => {
            let body = r(1.5, 2.5, 13.0, 11.0);
            p.rect_filled(body, 0.0, paper);
            p.rect_filled(r(1.5, 2.5, 13.0, 3.0), 0.0, BLUE);
            for y in [8.5, 11.0] {
                line(at(1.5, y), at(14.5, y), GREY, 1.0);
            }
            line(at(6.0, 5.5), at(6.0, 13.5), GREY, 1.0);
            p.rect_stroke(body, 0.0, Stroke::new(1.0, BLUE), StrokeKind::Inside);
            if icon == Icon::View {
                // Glasses over the corner: a view looks at tables.
                p.circle_filled(at(9.5, 12.0), 2.6, paper);
                p.circle_stroke(at(9.5, 12.0), 2.2, Stroke::new(1.2, ink));
                p.circle_filled(at(14.0, 12.0), 2.6, paper);
                p.circle_stroke(at(14.0, 12.0), 2.2, Stroke::new(1.2, ink));
            }
            if icon == Icon::Synonym {
                arrow(p, at(7.0, 13.0), at(14.5, 9.0), GREEN);
            }
        }
        Icon::Procedure => {
            scroll(p, r(2.0, 1.5, 12.0, 13.0), paper, ink);
            p.circle_filled(at(11.5, 11.5), 3.5, GOLD);
            p.circle_filled(at(11.5, 11.5), 1.3, paper);
        }
        Icon::Function => {
            scroll(p, r(2.0, 1.5, 12.0, 13.0), paper, ink);
            p.text(at(8.0, 9.0), egui::Align2::CENTER_CENTER, "fx", egui::FontId::proportional(9.0), PURPLE);
        }
        Icon::Column => {
            p.rect_filled(r(2.0, 2.0, 12.0, 12.0), 0.0, paper);
            p.rect_stroke(r(2.0, 2.0, 12.0, 12.0), 0.0, Stroke::new(1.0, GREY), StrokeKind::Inside);
            p.rect_filled(r(6.0, 2.0, 4.0, 12.0), 0.0, BLUE);
        }
        Icon::PrimaryKey | Icon::Key => key(p, o, GOLD),
        Icon::ForeignKey => key(p, o, GREY),
        Icon::Index => {
            for (i, w) in [11.0, 8.0, 5.0].iter().enumerate() {
                let y = 3.0 + i as f32 * 4.0;
                p.rect_filled(r(2.0, y, *w, 2.5), 0.0, BLUE);
            }
            arrow(p, at(14.0, 2.0), at(14.0, 14.0), ink);
        }
        Icon::Trigger => {
            let bolt = vec![at(9.5, 1.0), at(3.5, 9.0), at(7.5, 9.0), at(6.0, 15.0), at(12.5, 6.5), at(8.5, 6.5), at(10.5, 1.0)];
            p.add(Shape::closed_line(bolt.clone(), Stroke::new(1.0, Color32::from_rgb(0xA0, 0x6A, 0x00))));
            p.add(Shape::Path(egui::epaint::PathShape { points: bolt, closed: true, fill: GOLD, stroke: Stroke::NONE.into() }));
        }
        Icon::Constraint => {
            p.rect_filled(r(2.0, 3.0, 12.0, 10.0), 1.0, paper);
            p.rect_stroke(r(2.0, 3.0, 12.0, 10.0), 1.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            line(at(4.5, 8.0), at(7.0, 10.5), GREEN, 2.0);
            line(at(7.0, 10.5), at(11.5, 5.0), GREEN, 2.0);
        }
        Icon::Statistic => {
            for (i, h) in [5.0, 9.0, 12.0].iter().enumerate() {
                let x = 2.0 + i as f32 * 4.5;
                p.rect_filled(r(x, 14.0 - h, 3.5, *h), 0.0, BLUE);
            }
        }
        Icon::Login | Icon::LoginDisabled | Icon::User => {
            let c = if icon == Icon::User { Color32::from_rgb(0x3A, 0x7F, 0xC1) } else { Color32::from_rgb(0x5A, 0x8F, 0x3C) };
            person(p, o, c);
            if icon == Icon::LoginDisabled {
                p.circle_filled(at(12.5, 12.5), 3.3, RED);
                line(at(10.8, 12.5), at(14.2, 12.5), WHITE, 1.5);
            }
        }
        Icon::Role | Icon::AppRole => {
            person(p, o + vec2(3.0, -1.0), GREY);
            let c = if icon == Icon::AppRole { PURPLE } else { Color32::from_rgb(0x3A, 0x7F, 0xC1) };
            person(p, o + vec2(-2.0, 1.0), c);
        }
        Icon::Schema => {
            p.rect_filled(r(1.5, 3.0, 13.0, 10.0), 1.0, paper);
            p.rect_stroke(r(1.5, 3.0, 13.0, 10.0), 1.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            for (x, y) in [(3.5, 5.0), (8.5, 5.0), (6.0, 9.0)] {
                p.rect_filled(r(x, y, 4.0, 2.5), 0.0, BLUE);
            }
        }
        Icon::Credential | Icon::Certificate => {
            p.rect_filled(r(1.5, 3.0, 13.0, 9.0), 1.0, paper);
            p.rect_stroke(r(1.5, 3.0, 13.0, 9.0), 1.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            line(at(3.5, 6.0), at(9.0, 6.0), GREY, 1.0);
            line(at(3.5, 8.5), at(8.0, 8.5), GREY, 1.0);
            p.circle_filled(at(11.5, 11.0), 3.0, if icon == Icon::Certificate { RED } else { GOLD });
        }
        Icon::Job | Icon::JobDisabled | Icon::Agent => {
            p.circle_filled(at(8.0, 8.0), 6.5, paper);
            p.circle_stroke(at(8.0, 8.0), 6.0, Stroke::new(1.3, ink));
            line(at(8.0, 8.0), at(8.0, 4.0), ink, 1.3);
            line(at(8.0, 8.0), at(11.0, 9.5), ink, 1.3);
            if icon == Icon::JobDisabled {
                p.circle_filled(at(12.5, 12.5), 3.3, RED);
                line(at(10.8, 12.5), at(14.2, 12.5), WHITE, 1.5);
            }
            if icon == Icon::Agent {
                let tri = vec![at(10.0, 10.0), at(15.5, 12.75), at(10.0, 15.5)];
                p.add(Shape::convex_polygon(tri, GREEN, Stroke::new(0.5, WHITE)));
            }
        }
        Icon::Type => {
            p.text(at(8.0, 8.0), egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(13.0), BLUE);
        }
        Icon::Sequence => {
            p.text(at(8.0, 8.0), egui::Align2::CENTER_CENTER, "123", egui::FontId::proportional(7.5), BLUE);
            p.rect_stroke(r(1.0, 4.0, 14.0, 8.0), 1.0, Stroke::new(1.0, ink), StrokeKind::Inside);
        }
        Icon::Assembly => {
            for (x, y) in [(2.0, 2.0), (8.0, 2.0), (5.0, 8.0)] {
                p.rect_filled(r(x, y, 6.0, 6.0), 0.0, PURPLE);
                p.rect_stroke(r(x, y, 6.0, 6.0), 0.0, Stroke::new(1.0, WHITE), StrokeKind::Inside);
            }
        }
        Icon::LinkedServer => {
            cylinder(p, r(1.0, 4.0, 7.0, 10.0), DB_BODY, DB_EDGE);
            cylinder(p, r(8.0, 2.0, 7.0, 10.0), DB_BODY, DB_EDGE);
            line(at(5.0, 14.5), at(12.0, 14.5), GREEN, 1.5);
        }
        Icon::Endpoint => {
            p.circle_stroke(at(8.0, 8.0), 6.0, Stroke::new(1.5, BLUE));
            p.circle_filled(at(8.0, 8.0), 2.5, BLUE);
        }
        Icon::Log | Icon::Page => {
            let rect = r(3.0, 1.5, 10.0, 13.0);
            p.rect_filled(rect, 0.0, paper);
            p.rect_stroke(rect, 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            for y in [5.0, 7.5, 10.0] {
                line(at(5.0, y), at(11.0, y), GREY, 1.0);
            }
        }
        Icon::Operator => person(p, o, GREY),
        Icon::Alert => {
            let tri = vec![at(8.0, 1.5), at(15.0, 14.5), at(1.0, 14.5)];
            p.add(Shape::convex_polygon(tri, GOLD, Stroke::new(1.0, Color32::from_rgb(0xA0, 0x6A, 0x00))));
            p.text(at(8.0, 10.0), egui::Align2::CENTER_CENTER, "!", egui::FontId::proportional(10.0), Color32::BLACK);
        }
        Icon::Generic => {
            p.rect_filled(r(3.0, 3.0, 10.0, 10.0), 1.0, GREY);
        }
        Icon::NewQuery | Icon::Script => {
            let page = r(2.5, 1.5, 10.0, 13.0);
            p.rect_filled(page, 0.0, paper);
            p.rect_stroke(page, 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            for y in [5.0, 7.5, 10.0] {
                line(at(4.5, y), at(10.5, y), BLUE, 1.0);
            }
            if icon == Icon::NewQuery {
                star(p, at(12.5, 3.5), GOLD);
            }
        }
        Icon::Open => {
            p.rect_filled(r(1.0, 4.0, 6.0, 3.0), 1.0, FOLDER_DARK);
            let front = vec![at(1.0, 6.0), at(12.0, 6.0), at(15.0, 8.0), at(12.0, 14.0), at(1.0, 14.0)];
            p.add(Shape::convex_polygon(front, FOLDER, Stroke::new(1.0, FOLDER_DARK)));
        }
        Icon::Save | Icon::SaveAll => {
            let o2 = if icon == Icon::SaveAll { 2.0 } else { 0.0 };
            if icon == Icon::SaveAll {
                p.rect_filled(r(4.0, 0.5, 11.0, 11.0), 1.0, Color32::from_rgb(0x5C, 0x7F, 0xB8));
            }
            p.rect_filled(r(1.5, 2.0 + o2, 12.0 - o2, 12.0 - o2), 1.0, Color32::from_rgb(0x3E, 0x6A, 0xB0));
            p.rect_filled(r(4.0, 2.0 + o2, 7.0 - o2, 4.0), 0.0, WHITE);
            p.rect_filled(r(4.0, 9.5, 7.0 - o2, 4.0), 0.0, Color32::from_gray(0xD8));
        }
        Icon::Execute => {
            let tri = vec![at(4.0, 2.0), at(14.0, 8.0), at(4.0, 14.0)];
            p.add(Shape::convex_polygon(tri, GREEN, Stroke::NONE));
        }
        Icon::Stop => {
            p.rect_filled(r(3.0, 3.0, 10.0, 10.0), 0.0, RED);
        }
        Icon::Parse => {
            line(at(2.5, 8.5), at(6.0, 12.5), BLUE, 2.4);
            line(at(6.0, 12.5), at(13.5, 3.5), BLUE, 2.4);
        }
        Icon::EstimatedPlan | Icon::ActualPlan => {
            let c = if icon == Icon::ActualPlan { GREEN } else { BLUE };
            p.rect_filled(r(1.0, 2.0, 5.0, 4.0), 0.0, c);
            p.rect_filled(r(10.0, 2.0, 5.0, 4.0), 0.0, c);
            p.rect_filled(r(10.0, 10.0, 5.0, 4.0), 0.0, c);
            line(at(6.0, 4.0), at(10.0, 4.0), ink, 1.0);
            line(at(8.0, 4.0), at(8.0, 12.0), ink, 1.0);
            line(at(8.0, 12.0), at(10.0, 12.0), ink, 1.0);
        }
        Icon::QueryOptions => {
            p.circle_stroke(at(8.0, 8.0), 4.0, Stroke::new(2.5, GREY));
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s2, c2) = a.sin_cos();
                line(at(8.0 + c2 * 5.0, 8.0 + s2 * 5.0), at(8.0 + c2 * 7.0, 8.0 + s2 * 7.0), GREY, 2.0);
            }
        }
        Icon::ResultsText => {
            let page = r(2.5, 1.5, 11.0, 13.0);
            p.rect_filled(page, 0.0, paper);
            p.rect_stroke(page, 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            for (y, w) in [(4.5, 7.0), (7.0, 5.0), (9.5, 7.0), (12.0, 4.0)] {
                line(at(4.5, y), at(4.5 + w, y), ink, 1.0);
            }
        }
        Icon::ResultsGrid => {
            let g = r(1.5, 2.5, 13.0, 11.0);
            p.rect_filled(g, 0.0, paper);
            for x in [5.5, 9.5] {
                line(at(x, 2.5), at(x, 13.5), ink, 1.0);
            }
            for y in [6.0, 10.0] {
                line(at(1.5, y), at(14.5, y), ink, 1.0);
            }
            p.rect_stroke(g, 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
        }
        Icon::ResultsFile => {
            p.rect_filled(r(2.5, 6.0, 11.0, 8.0), 1.0, Color32::from_rgb(0x3E, 0x6A, 0xB0));
            p.rect_filled(r(5.0, 6.0, 6.0, 3.0), 0.0, WHITE);
            arrow(p, at(8.0, 0.5), at(8.0, 6.0), GREEN);
        }
        Icon::CommentOut | Icon::Uncomment => {
            for (y, w) in [(4.0, 10.0), (8.0, 8.0), (12.0, 10.0)] {
                line(at(5.0, y), at(5.0 + w, y), ink, 1.2);
            }
            let c = if icon == Icon::CommentOut { GREEN } else { RED };
            line(at(0.5, 13.0), at(3.0, 2.0), c, 1.4);
            if icon == Icon::Uncomment {
                line(at(0.5, 2.0), at(4.0, 13.0), c, 1.4);
            }
        }
        Icon::Indent | Icon::Outdent => {
            for (y, x) in [(2.5, 1.0), (6.5, 7.0), (10.0, 7.0), (13.5, 1.0)] {
                line(at(x, y), at(15.0, y), ink, 1.2);
            }
            if icon == Icon::Indent {
                arrow(p, at(1.0, 8.2), at(5.0, 8.2), BLUE);
            } else {
                arrow(p, at(5.0, 8.2), at(1.0, 8.2), BLUE);
            }
        }
        Icon::TemplateValues => {
            p.text(at(8.0, 8.0), egui::Align2::CENTER_CENTER, "<,>", egui::FontId::monospace(9.0), BLUE);
        }
        Icon::Connect | Icon::Disconnect => {
            p.rect_filled(r(6.0, 5.0, 7.0, 6.0), 1.0, GREY);
            line(at(13.0, 8.0), at(15.5, 8.0), GREY, 2.0);
            line(at(6.0, 6.5), at(3.5, 6.5), GREY, 1.4);
            line(at(6.0, 9.5), at(3.5, 9.5), GREY, 1.4);
            if icon == Icon::Disconnect {
                line(at(1.5, 14.5), at(14.5, 1.5), RED, 1.6);
            } else {
                p.circle_filled(at(3.5, 3.0), 2.0, GREEN);
            }
        }
        Icon::Refresh => {
            p.add(Shape::Path(egui::epaint::PathShape::line(
                (0..=20).map(|i| {
                    let a = 0.6 + i as f32 * 0.25;
                    at(8.0 + a.cos() * 5.5, 8.0 + a.sin() * 5.5)
                }).collect(),
                Stroke::new(1.6, GREEN),
            )));
            let tri = vec![at(12.5, 1.5), at(15.0, 6.5), at(10.0, 6.0)];
            p.add(Shape::convex_polygon(tri, GREEN, Stroke::NONE));
        }
        Icon::Filter => {
            let f = vec![at(1.5, 2.0), at(14.5, 2.0), at(9.5, 8.0), at(6.5, 8.0)];
            p.add(Shape::convex_polygon(f, ink, Stroke::NONE));
            p.rect_filled(r(6.5, 8.0, 3.0, 6.0), 0.0, ink);
        }
        Icon::CollapseAll => {
            p.rect_stroke(r(2.5, 2.5, 11.0, 11.0), 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            line(at(5.0, 8.0), at(11.0, 8.0), ink, 1.4);
        }
        Icon::Properties => {
            p.rect_filled(r(2.0, 2.0, 12.0, 12.0), 0.0, paper);
            p.rect_stroke(r(2.0, 2.0, 12.0, 12.0), 0.0, Stroke::new(1.0, ink), StrokeKind::Inside);
            for y in [5.0, 8.0, 11.0] {
                p.rect_filled(r(4.0, y - 0.75, 2.0, 1.5), 0.0, BLUE);
                line(at(7.0, y), at(12.0, y), ink, 1.0);
            }
        }
        Icon::Undo | Icon::Redo => {
            let (a, b) = if icon == Icon::Undo { (at(12.0, 12.0), at(3.0, 6.0)) } else { (at(4.0, 12.0), at(13.0, 6.0)) };
            p.add(Shape::Path(egui::epaint::PathShape::line(vec![a, pos2(a.x, b.y), b], Stroke::new(1.6, BLUE))));
            let tip = if icon == Icon::Undo { vec![at(1.0, 6.0), at(5.0, 3.0), at(5.0, 9.0)] } else { vec![at(15.0, 6.0), at(11.0, 3.0), at(11.0, 9.0)] };
            p.add(Shape::convex_polygon(tip, BLUE, Stroke::NONE));
        }
        Icon::Help => {
            p.circle_filled(at(8.0, 8.0), 6.5, BLUE);
            p.text(at(8.0, 8.0), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(11.0), WHITE);
        }
    }
}

fn star(p: &egui::Painter, c: Pos2, color: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|i| {
            let r = if i % 2 == 0 { 3.5 } else { 1.5 };
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            pos2(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect();
    p.add(Shape::Path(egui::epaint::PathShape { points: pts, closed: true, fill: color, stroke: Stroke::new(0.5, Color32::from_rgb(0xA0, 0x6A, 0x00)).into() }));
}

/// A flat 22x22 toolbar button showing `icon`, greyed when disabled.
pub fn tool_button(ui: &mut egui::Ui, icon: Icon, tip: &str, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 22.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    if enabled && resp.hovered() {
        let v = &ui.visuals().widgets.hovered;
        ui.painter().rect(rect, 0.0, v.weak_bg_fill, v.bg_stroke, StrokeKind::Inside);
    }
    let inner = Rect::from_center_size(rect.center(), vec2(16.0, 16.0));
    paint(ui.painter(), inner, icon, ui.visuals().dark_mode);
    if !enabled {
        let fade = ui.visuals().panel_fill.gamma_multiply(0.65);
        ui.painter().rect_filled(rect, 0.0, fade);
    }
    let resp = resp.on_hover_text(tip);
    enabled && resp.clicked()
}

/// A toolbar button with an icon and a caption, like "New Query" and "Execute".
pub fn text_button(ui: &mut egui::Ui, icon: Icon, text: &str, tip: &str, enabled: bool) -> bool {
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::TextStyle::Button.resolve(ui.style()), ui.visuals().text_color());
    let size = vec2(26.0 + galley.size().x, 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    if enabled && resp.hovered() {
        let v = &ui.visuals().widgets.hovered;
        ui.painter().rect(rect, 0.0, v.weak_bg_fill, v.bg_stroke, StrokeKind::Inside);
    }
    let icon_rect = Rect::from_min_size(rect.min + vec2(3.0, 3.0), vec2(16.0, 16.0));
    paint(ui.painter(), icon_rect, icon, ui.visuals().dark_mode);
    ui.painter().galley(pos2(rect.min.x + 22.0, rect.center().y - galley.size().y / 2.0), galley, ui.visuals().text_color());
    if !enabled {
        let fade = ui.visuals().panel_fill.gamma_multiply(0.65);
        ui.painter().rect_filled(rect, 0.0, fade);
    }
    let resp = resp.on_hover_text(tip);
    enabled && resp.clicked()
}

fn cylinder(p: &egui::Painter, rect: Rect, body: Color32, edge: Color32) {
    let ry = rect.width() * 0.22;
    let top = rect.top() + ry;
    let bottom = rect.bottom() - ry;
    let stroke = Stroke::new(1.0, edge);
    p.rect_filled(Rect::from_min_max(pos2(rect.left(), top), pos2(rect.right(), bottom)), 0.0, body);
    p.add(egui::epaint::EllipseShape::filled(pos2(rect.center().x, bottom), vec2(rect.width() / 2.0, ry), body));
    p.add(egui::epaint::EllipseShape::stroke(pos2(rect.center().x, bottom), vec2(rect.width() / 2.0, ry), stroke));
    p.rect_filled(Rect::from_min_max(pos2(rect.left() + 0.5, top), pos2(rect.right() - 0.5, bottom)), 0.0, body);
    p.line_segment([pos2(rect.left(), top), pos2(rect.left(), bottom)], stroke);
    p.line_segment([pos2(rect.right(), top), pos2(rect.right(), bottom)], stroke);
    p.add(egui::epaint::EllipseShape::filled(pos2(rect.center().x, top), vec2(rect.width() / 2.0, ry), Color32::from_rgb(0xE6, 0xEC, 0xF2)));
    p.add(egui::epaint::EllipseShape::stroke(pos2(rect.center().x, top), vec2(rect.width() / 2.0, ry), stroke));
}

fn scroll(p: &egui::Painter, rect: Rect, paper: Color32, ink: Color32) {
    p.rect_filled(rect, 1.0, paper);
    p.rect_stroke(rect, 1.0, Stroke::new(1.0, ink), StrokeKind::Inside);
    for i in 0..3 {
        let y = rect.top() + 3.0 + i as f32 * 2.5;
        p.line_segment([pos2(rect.left() + 2.0, y), pos2(rect.left() + 6.0, y)], Stroke::new(1.0, Color32::from_gray(0x90)));
    }
}

fn key(p: &egui::Painter, o: Pos2, c: Color32) {
    let edge = Stroke::new(1.0, Color32::from_rgb(0x8A, 0x6A, 0x10));
    p.circle_filled(o + vec2(5.0, 6.0), 4.0, c);
    p.circle_stroke(o + vec2(5.0, 6.0), 4.0, edge);
    p.circle_filled(o + vec2(5.0, 6.0), 1.3, Color32::WHITE);
    p.line_segment([o + vec2(8.0, 8.5), o + vec2(14.0, 14.0)], Stroke::new(2.2, c));
    p.line_segment([o + vec2(11.5, 11.8), o + vec2(13.0, 10.3)], Stroke::new(1.8, c));
}

fn person(p: &egui::Painter, o: Pos2, c: Color32) {
    p.circle_filled(o + vec2(8.0, 5.0), 3.2, c);
    let body = Rect::from_min_max(o + vec2(3.0, 9.0), o + vec2(13.0, 15.0));
    p.rect_filled(body, egui::CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, c);
}

fn arrow(p: &egui::Painter, from: Pos2, to: Pos2, c: Color32) {
    p.arrow(from, to - from, Stroke::new(1.4, c));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_paints() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            for icon in [Icon::Server, Icon::Folder, Icon::Database, Icon::Table, Icon::View, Icon::Procedure, Icon::Trigger, Icon::Login, Icon::Help] {
                show(ui, icon);
            }
        });
        out.textures_delta.clear();
    }
}
