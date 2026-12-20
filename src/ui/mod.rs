//! OpenGL-batched Pixel-UI (Holzrahmen, Buttons, Slider, HUD, Inventar, Handel, Karte, Menüs).

pub mod hud;
pub mod inventory;
pub mod screens;

use crate::data::icons::IconAtlas;
use crate::data::ui_col;
use crate::engine::gl_ui::GlUi;
use crate::engine::{Color, Input};

pub fn draw_panel(ui: &mut GlUi, x: f32, y: f32, w: f32, h: f32) {
    ui.rect(x, y, w, h, ui_col::WOOD0);
    ui.rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, ui_col::WOOD3);
    ui.rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, ui_col::WOOD1);
    ui.rect(x + 2.0, y + 2.0, w - 4.0, 1.0, ui_col::WOOD4);
}

pub fn draw_slot_bg(ui: &mut GlUi, x: f32, y: f32, s: f32, active: bool, hover: bool) {
    ui.rect(x, y, s, s, if active { ui_col::GOLD } else { ui_col::WOOD0 });
    ui.rect(x + 1.0, y + 1.0, s - 2.0, s - 2.0, if hover { ui_col::WOOD3 } else { ui_col::WOOD2 });
    ui.rect(x + 2.0, y + 2.0, s - 4.0, s - 4.0, ui_col::SLOT);
}

pub fn draw_icon(ui: &mut GlUi, tex: glow::Texture, icons: &IconAtlas, key: &str, x: f32, y: f32, size: f32) {
    if let Some(uv) = icons.map.get(key) {
        ui.image_uv(tex, x, y, size, size, uv.u0, uv.v0, uv.u1, uv.v1, Color::WHITE);
    }
}

pub fn draw_button(ui: &mut GlUi, input: &Input, x: f32, y: f32, w: f32, h: f32, label: &str, accent: bool) -> bool {
    let hov = input.in_rect(x, y, w, h);
    let bg = if hov {
        ui_col::WOOD3
    } else if accent {
        Color::hex("#7a4a24")
    } else {
        ui_col::WOOD2
    };
    ui.rect(x, y, w, h, ui_col::WOOD0);
    ui.rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, if hov || accent { ui_col::GOLD } else { ui_col::WOOD4 });
    ui.rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0, bg);
    let col = if hov { Color::WHITE } else { ui_col::INK };
    ui.text(label, x + w * 0.5, y + (h - 7.0) * 0.5, col, 1, 1, Some(ui_col::SHADOW));
    hov && input.mouse_lp
}

pub fn draw_slider(ui: &mut GlUi, input: &Input, x: f32, y: f32, w: f32, label: &str, val: f32, min_v: f32, max_v: f32, fmt: &str) -> (f32, bool) {
    ui.text(label, x, y, ui_col::INK, 1, 0, Some(ui_col::SHADOW));
    ui.text(fmt, x + w, y, ui_col::GOLD, 1, 2, Some(ui_col::SHADOW));
    let by = y + 10.0;
    let bh = 6.0;
    ui.rect(x, by, w, bh, ui_col::WOOD0);
    ui.rect(x + 1.0, by + 1.0, w - 2.0, bh - 2.0, ui_col::SLOT);
    let t = ((val - min_v) / (max_v - min_v).max(1e-5)).clamp(0.0, 1.0);
    ui.rect(x + 1.0, by + 1.0, (w - 2.0) * t, bh - 2.0, ui_col::GOLD);
    let kx = x + (w - 4.0) * t;
    ui.rect(kx, by - 1.0, 4.0, bh + 2.0, ui_col::INK);

    let hov = input.mouse_x >= x - 2.0 && input.mouse_x <= x + w + 2.0 && input.mouse_y >= by - 3.0 && input.mouse_y <= by + bh + 3.0;
    if hov && input.mouse_l {
        let nt = ((input.mouse_x - x) / w).clamp(0.0, 1.0);
        let nv = min_v + nt * (max_v - min_v);
        return (nv, (nv - val).abs() > 1e-4);
    }
    (val, false)
}

pub fn draw_toggle(ui: &mut GlUi, input: &Input, x: f32, y: f32, w: f32, label: &str, on: bool) -> bool {
    let txt = if on { "AN" } else { "AUS" };
    ui.text(label, x, y + 2.0, ui_col::INK, 1, 0, Some(ui_col::SHADOW));
    let bw = 32.0;
    let bx = x + w - bw;
    let hov = input.in_rect(bx, y, bw, 11.0);
    ui.rect(bx, y, bw, 11.0, ui_col::WOOD0);
    ui.rect(bx + 1.0, y + 1.0, bw - 2.0, 9.0, if on { Color::hex("#3f7a2e") } else { ui_col::WOOD2 });
    ui.text(txt, bx + bw * 0.5, y + 2.0, if hov { Color::WHITE } else { ui_col::INK }, 1, 1, Some(ui_col::SHADOW));
    hov && input.mouse_lp
}

pub fn wrap_lines(s: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > max_chars {
            lines.push(cur);
            cur = word.to_string();
        } else {
            if !cur.is_empty() { cur.push(' '); }
            cur.push_str(word);
        }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}
