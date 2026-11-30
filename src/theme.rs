//! SQLCraft's colour themes: Dark, Light and Slate, in our own colours.

use eframe::egui::{self, Color32, CornerRadius, Stroke};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeKind {
    #[default]
    Dark,
    Light,
    Blue,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 3] = [ThemeKind::Dark, ThemeKind::Light, ThemeKind::Blue];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => "Dark",
            ThemeKind::Light => "Light",
            // Stored as "Blue" so existing settings keep their choice.
            ThemeKind::Blue => "Slate",
        }
    }
}

/// Colours that egui's Visuals do not cover: the editor, the status bars and the grid.
#[derive(Clone, Copy)]
pub struct Palette {
    pub editor_bg: Color32,
    pub text: Color32,
    pub gutter: Color32,
    pub keyword: Color32,
    pub string: Color32,
    pub comment: Color32,
    pub function: Color32,
    pub system_object: Color32,
    pub system_proc: Color32,
    pub operator: Color32,
    pub number: Color32,
    pub accent: Color32,
    /// The "Ready" bar along the bottom of the window.
    pub status_bar: Color32,
    pub status_text: Color32,
    /// Default background of a query window's status bar.
    pub query_status: Color32,
    pub null_bg: Color32,
    pub grid_header: Color32,
    pub border: Color32,
}

fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// Our own palettes, built around SQLCraft's plum. Every text colour has at
// least 4.5:1 contrast with the background it is drawn on.
pub fn palette(kind: ThemeKind) -> Palette {
    match kind {
        ThemeKind::Dark => Palette {
            editor_bg: hex(0x17151C),
            text: hex(0xE6E2EA),
            gutter: hex(0x8E85A0),
            keyword: hex(0x86AEF2),
            string: hex(0xE9B872),
            comment: hex(0x86B27F),
            function: hex(0xD79CE2),
            system_object: hex(0x6DCCC0),
            system_proc: hex(0xE0C07A),
            operator: hex(0xABA5B3),
            number: hex(0xC6DBA0),
            accent: hex(0xB084D6),
            status_bar: hex(0x5C2A6E),
            status_text: Color32::WHITE,
            query_status: hex(0x241F2B),
            null_bg: hex(0x3D3424),
            grid_header: hex(0x241F2B),
            border: hex(0x3A3442),
        },
        ThemeKind::Light => Palette {
            editor_bg: Color32::WHITE,
            text: hex(0x1D1A21),
            gutter: hex(0x6E6678),
            keyword: hex(0x1F4FBF),
            string: hex(0xA3361C),
            comment: hex(0x3C7A34),
            function: hex(0x8E3A9E),
            system_object: hex(0x0F7A6E),
            system_proc: hex(0x8A5A00),
            operator: hex(0x6B6573),
            number: hex(0x1D1A21),
            accent: hex(0x7B2D8E),
            status_bar: hex(0x7B2D8E),
            status_text: Color32::WHITE,
            query_status: hex(0xF6EFF8),
            null_bg: hex(0xFFF6D6),
            grid_header: hex(0xF1EEF3),
            border: hex(0xD6D0DC),
        },
        ThemeKind::Blue => Palette {
            editor_bg: Color32::WHITE,
            text: hex(0x17202E),
            gutter: hex(0x6E6678),
            keyword: hex(0x1F4FBF),
            string: hex(0xA3361C),
            comment: hex(0x3C7A34),
            function: hex(0x8E3A9E),
            system_object: hex(0x0F7A6E),
            system_proc: hex(0x8A5A00),
            operator: hex(0x6B6573),
            number: hex(0x17202E),
            accent: hex(0x2F5D9E),
            status_bar: hex(0x2F4A6E),
            status_text: Color32::WHITE,
            query_status: hex(0xE8EEF7),
            null_bg: hex(0xFFF6D6),
            grid_header: hex(0xE3E8F0),
            border: hex(0xB8C3D4),
        },
    }
}

/// Applies the theme to egui's widgets.
pub fn apply(ctx: &egui::Context, kind: ThemeKind) {
    let p = palette(kind);
    let mut v = match kind {
        ThemeKind::Dark => egui::Visuals::dark(),
        _ => egui::Visuals::light(),
    };
    let (panel, window, widget, hover, extreme, text) = match kind {
        ThemeKind::Dark => (hex(0x1C1A21), hex(0x221F28), hex(0x2C2833), hex(0x3A3443), hex(0x17151C), hex(0xECE8EF)),
        ThemeKind::Light => (hex(0xF4F2F6), hex(0xFAF9FB), Color32::WHITE, hex(0xEADFF0), Color32::WHITE, hex(0x1D1A21)),
        ThemeKind::Blue => (hex(0xE3E7EE), hex(0xEEF1F6), hex(0xF7F9FC), hex(0xD3DDEC), Color32::WHITE, hex(0x17202E)),
    };
    v.panel_fill = panel;
    v.window_fill = window;
    v.extreme_bg_color = extreme;
    v.faint_bg_color = if kind == ThemeKind::Dark { hex(0x221F28) } else { hex(0xF6F4F8) };
    v.code_bg_color = p.editor_bg;
    v.override_text_color = Some(text);
    v.selection.bg_fill = match kind {
        ThemeKind::Dark => hex(0x4A3560),
        ThemeKind::Light => hex(0xD9C3E6),
        ThemeKind::Blue => hex(0xC5D5EE),
    };
    v.selection.stroke = Stroke::new(1.0, if kind == ThemeKind::Dark { Color32::WHITE } else { Color32::BLACK });
    v.hyperlink_color = p.accent;
    v.window_stroke = Stroke::new(1.0, p.border);
    let square = CornerRadius::same(2);
    v.window_corner_radius = CornerRadius::same(3);
    v.menu_corner_radius = square;
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = square;
    }
    v.widgets.noninteractive.bg_fill = panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.bg_fill = widget;
    v.widgets.inactive.weak_bg_fill = widget;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.hovered.bg_fill = hover;
    v.widgets.hovered.weak_bg_fill = hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent;
    v.widgets.open.bg_fill = hover;
    v.widgets.open.weak_bg_fill = hover;
    ctx.set_visuals_of(if kind == ThemeKind::Dark { egui::Theme::Dark } else { egui::Theme::Light }, v);
    ctx.set_theme(if kind == ThemeKind::Dark { egui::Theme::Dark } else { egui::Theme::Light });
}

/// Black or white, whichever reads better on `bg` (for custom status bar colours).
pub fn contrast(bg: Color32) -> Color32 {
    let l = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if l > 150.0 { Color32::BLACK } else { Color32::WHITE }
}
