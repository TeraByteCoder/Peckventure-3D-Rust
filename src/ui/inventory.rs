//! Rucksack (4×10), Ausrüstung, Werkbank (18 Rezepte), Kuno-Tausch & Zoombare 384×384 Weltkarte.

use crate::audio_game::Sfx;
use crate::data::icons::IconAtlas;
use crate::data::items::{ARMORS, BEAKS, RECIPES, WINGS};
use crate::data::trades::TRADES;
use crate::data::ui_col;
use crate::engine::gl_ui::GlUi;
use crate::engine::{Color, Input};
use crate::game::{GameState, Overlay};
use crate::gfx::GlRenderer;
use crate::ui::{draw_button, draw_icon, draw_panel, draw_slot_bg};
use crate::world::{WX, WZ};

pub fn draw_inventory(ui: &mut GlUi, input: &Input, renderer: &GlRenderer, icons: &IconAtlas, gs: &mut GameState) {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.55));
    let pw = 368.0;
    let ph = 186.0;
    let px = ((vw - pw) * 0.5).round();
    let py = ((vh - ph) * 0.5).round();
    draw_panel(ui, px, py, pw, ph);
    ui.text("Rucksack & Werkbank", px + 8.0, py + 6.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));
    if draw_button(ui, input, px + pw - 22.0, py + 4.0, 18.0, 12.0, "X", false) {
        gs.overlay = Overlay::None;
        gs.inv_drag = None;
        return;
    }

    // 4×10 Inventar-Grid
    let ss = 20.0;
    let gx = px + 8.0;
    let gy = py + 22.0;
    let mut hovered: Option<usize> = None;
    for i in 0..40usize {
        let col = i % 10;
        let row = i / 10;
        let sx = gx + col as f32 * ss;
        let sy = gy + row as f32 * ss;
        let hov = input.in_rect(sx, sy, ss, ss);
        if hov { hovered = Some(i); }
        draw_slot_bg(ui, sx, sy, ss, gs.inv_drag == Some(i) || (row == 0 && gs.player.sel == col), hov);
        if let Some(slot) = gs.player.inv[i] {
            draw_icon(ui, renderer.icon_tex, icons, slot.id.as_str(), sx + 2.0, sy + 2.0, ss - 4.0);
            if slot.n > 1 {
                ui.text(&slot.n.to_string(), sx + ss - 2.0, sy + ss - 8.0, Color::WHITE, 1, 2, Some(ui_col::SHADOW));
            }
        }
        if hov && input.mouse_lp {
            if let Some(from) = gs.inv_drag.take() {
                gs.player.inv.swap(from, i);
                gs.sfx(Sfx::Ui);
            } else if gs.player.inv[i].is_some() {
                gs.inv_drag = Some(i);
                gs.sfx(Sfx::Ui);
            }
        }
    }
    gs.inv_hover = hovered;

    // Ausrüstung & Beschreibung
    let ey = gy + 4.0 * ss + 8.0;
    draw_panel(ui, gx, ey, 200.0, 68.0);
    ui.text(&format!("Schnabel: {}", BEAKS[gs.player.beak].name), gx + 6.0, ey + 7.0, BEAKS[gs.player.beak].col, 1, 0, Some(ui_col::SHADOW));
    ui.text(&format!("Gefieder: {}", ARMORS[gs.player.armor].name), gx + 6.0, ey + 17.0, ARMORS[gs.player.armor].col, 1, 0, Some(ui_col::SHADOW));
    ui.text(&format!("Flügel:   {}", WINGS[gs.player.wings].name), gx + 6.0, ey + 27.0, ui_col::INK, 1, 0, Some(ui_col::SHADOW));
    if let Some(hi) = hovered {
        if let Some(slot) = gs.player.inv[hi] {
            let def = slot.id.def();
            ui.text(def.name, gx + 6.0, ey + 42.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));
            if !def.desc.is_empty() {
                ui.text(def.desc, gx + 6.0, ey + 52.0, ui_col::DIM, 1, 0, None);
            }
        }
    }

    // Werkbank (rechte Spalte)
    let cx = px + 216.0;
    let cy = py + 22.0;
    let cw = pw - 224.0;
    let ch = ph - 30.0;
    draw_panel(ui, cx, cy, cw, ch);
    ui.text("Werkbank", cx + 6.0, cy + 5.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));

    let max_vis = 8usize;
    let max_scroll = RECIPES.len().saturating_sub(max_vis) as i32;
    if input.wheel != 0 {
        gs.craft_scroll = (gs.craft_scroll + if input.wheel > 0 { 1 } else { -1 }).clamp(0, max_scroll);
    }
    let start = gs.craft_scroll.max(0) as usize;
    for row in 0..max_vis {
        let idx = start + row;
        if idx >= RECIPES.len() { break; }
        let rec = &RECIPES[idx];
        let can = gs.can_craft(idx);
        let ry = cy + 16.0 + row as f32 * 17.0;
        let hov = input.in_rect(cx + 3.0, ry, cw - 6.0, 16.0);
        ui.rect(cx + 3.0, ry, cw - 6.0, 15.0, if hov && can { ui_col::WOOD3 } else if can { ui_col::WOOD2 } else { ui_col::SLOT });
        let col = if can { ui_col::INK } else { ui_col::DIM };
        ui.text(rec.name(), cx + 7.0, ry + 2.0, col, 1, 0, Some(ui_col::SHADOW));
        let mut cost_s = String::new();
        for (k, &(id, need)) in rec.cost.iter().enumerate() {
            if k > 0 { cost_s.push(' '); }
            cost_s.push_str(&format!("{}/{} {}", gs.count_item(id), need, &id.def().name.chars().take(4).collect::<String>()));
        }
        ui.text(&cost_s, cx + 7.0, ry + 8.0, ui_col::DIM, 1, 0, None);
        if hov && input.mouse_lp && can {
            gs.craft(idx);
        }
    }
}

pub fn draw_shop(ui: &mut GlUi, input: &Input, renderer: &GlRenderer, icons: &IconAtlas, gs: &mut GameState) {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.55));
    let pw = 250.0;
    let ph = 180.0;
    let px = ((vw - pw) * 0.5).round();
    let py = ((vh - ph) * 0.5).round();
    draw_panel(ui, px, py, pw, ph);
    ui.text("Kuno der Kleiber – Tausch", px + 8.0, py + 6.0, Color::hex("#5ac8ff"), 1, 0, Some(ui_col::SHADOW));
    if draw_button(ui, input, px + pw - 22.0, py + 4.0, 18.0, 12.0, "X", false) {
        gs.overlay = Overlay::None;
        return;
    }
    for (i, tr) in TRADES.iter().enumerate() {
        let ry = py + 24.0 + i as f32 * 20.0;
        if ry + 18.0 > py + ph - 4.0 { break; }
        let can = tr.give.iter().all(|&(id, n)| gs.count_item(id) >= n);
        let (gid, gn) = tr.give[0];
        let hov = input.in_rect(px + 6.0, ry, pw - 12.0, 18.0);
        ui.rect(px + 6.0, ry, pw - 12.0, 17.0, if hov && can { ui_col::WOOD3 } else { ui_col::WOOD2 });
        draw_icon(ui, renderer.icon_tex, icons, gid.as_str(), px + 10.0, ry + 1.0, 15.0);
        ui.text(&format!("{}× {}", gn, gid.def().name), px + 28.0, ry + 5.0, if can { ui_col::INK } else { ui_col::DIM }, 1, 0, Some(ui_col::SHADOW));
        ui.text("->", px + pw * 0.52, ry + 5.0, ui_col::GOLD, 1, 1, None);
        draw_icon(ui, renderer.icon_tex, icons, tr.out.as_str(), px + pw * 0.58, ry + 1.0, 15.0);
        ui.text(&format!("{}× {}", tr.count, tr.out.def().name), px + pw * 0.58 + 18.0, ry + 5.0, ui_col::GREEN, 1, 0, Some(ui_col::SHADOW));
        if hov && input.mouse_lp && can {
            gs.trade(i);
        }
    }
}

pub fn draw_map(ui: &mut GlUi, input: &Input, renderer: &GlRenderer, gs: &mut GameState) {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.65));
    let sz = (vh - 28.0).min(vw - 28.0).min(240.0);
    let mx = ((vw - sz) * 0.5).round();
    let my = ((vh - sz) * 0.5).round();
    draw_panel(ui, mx - 4.0, my - 14.0, sz + 8.0, sz + 18.0);
    ui.text("Weltkarte (Mausrad zoomen)", mx, my - 11.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));
    if input.wheel != 0 {
        gs.map_zoom = (gs.map_zoom + if input.wheel > 0 { 0.25 } else { -0.25 }).clamp(1.0, 5.0);
    }
    let span = 1.0 / gs.map_zoom;
    let cx = (gs.player.x / WX as f32).clamp(span * 0.5, 1.0 - span * 0.5);
    let cz = (gs.player.z / WZ as f32).clamp(span * 0.5, 1.0 - span * 0.5);
    let u0 = cx - span * 0.5;
    let v0 = cz - span * 0.5;
    ui.image_uv(renderer.map_tex, mx, my, sz, sz, u0, v0, u0 + span, v0 + span, Color::WHITE);
    let px = mx + ((gs.player.x / WX as f32 - u0) / span) * sz;
    let pz = my + ((gs.player.z / WZ as f32 - v0) / span) * sz;
    ui.rect(px - 2.0, pz - 2.0, 4.0, 4.0, ui_col::GOLD);
    let kx = mx + ((gs.kuno.x / WX as f32 - u0) / span) * sz;
    let kz = my + ((gs.kuno.z / WZ as f32 - v0) / span) * sz;
    if kx >= mx && kx <= mx + sz && kz >= my && kz <= my + sz {
        ui.rect(kx - 2.0, kz - 2.0, 4.0, 4.0, Color::hex("#5ac8ff"));
    }
    if draw_button(ui, input, mx + sz - 18.0, my - 12.0, 18.0, 10.0, "X", false) {
        gs.overlay = Overlay::None;
    }
}
