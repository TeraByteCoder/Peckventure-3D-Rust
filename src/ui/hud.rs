//! Spiel-HUD: Herzen, Ausdauer, Q/F, Quest-Box, Fadenkreuz + Zielname, Hotbar, Minimap, Bossleiste, Toasts, Titelkarte & 3D-Float-Texte.

use crate::data::blocks::BLOCKS;
use crate::data::icons::IconAtlas;
use crate::data::items::WINGS;
use crate::data::quests::QUESTS;
use crate::data::ui_col;
use crate::engine::vk_ui::{UiTex, VkUi};
use crate::engine::Color;
use crate::game::{AimTarget, GameState, Overlay};
use crate::gfx::VkRenderer;
use crate::ui::{draw_icon, draw_panel, draw_slot_bg};
use crate::world::{World, BIOMES, MAP_SPAN};
use glam::{Mat4, Vec4};

pub struct HudPerf {
    pub fps: f32,
    pub frame_ms: f32,
    pub draw_calls: usize,
    pub drawn_sections: usize,
    pub total_sections: usize,
    pub pending_meshes: usize,
}

pub fn draw_hud(
    ui: &mut VkUi,
    renderer: &VkRenderer,
    icons: &IconAtlas,
    gs: &GameState,
    world: &World,
    vp: Mat4,
    perf: &HudPerf,
) {
    let vw = ui.vw;
    let vh = ui.vh;

    // 1. 3D-Float-Texte auf den Bildschirm projizieren
    for f in &gs.floats {
        let p = vp * Vec4::new(f.x, f.y, f.z, 1.0);
        if p.w > 0.1 {
            let nx = p.x / p.w;
            let ny = p.y / p.w;
            if nx.abs() <= 1.05 && ny.abs() <= 1.05 {
                let sx = (nx * 0.5 + 0.5) * vw;
                let sy = (0.5 - ny * 0.5) * vh;
                ui.global_alpha = (f.life as f32 / 24.0).clamp(0.0, 1.0);
                ui.text(&f.text, sx, sy, f.col, 1, 1, Some(ui_col::SHADOW));
            }
        }
    }
    ui.global_alpha = 1.0;

    // 2. Kuno-Sprechblase
    if gs.kuno.near && gs.overlay == Overlay::None {
        let p = vp * Vec4::new(gs.kuno.x, gs.kuno.y + 0.85, gs.kuno.z, 1.0);
        if p.w > 0.1 {
            let sx = ((p.x / p.w) * 0.5 + 0.5) * vw;
            let sy = (0.5 - (p.y / p.w) * 0.5) * vh - 12.0;
            let txt = if gs.kuno.say_t > 0 { gs.kuno.say_text } else { "[E] Tauschen mit Kuno" };
            let tw = ui.font.text_w(txt, 1) as f32 + 10.0;
            let bx = (sx - tw * 0.5).clamp(4.0, vw - tw - 4.0);
            let by = sy.clamp(16.0, vh - 40.0);
            draw_panel(ui, bx, by, tw, 13.0);
            ui.text(txt, bx + tw * 0.5, by + 3.0, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
        }
    }

    // 3. Herzen + Ausdauer + Q/F (oben links)
    if gs.debug_mode {
        let label = if gs.player.flying { "DEBUG · FLUG AN" } else { "DEBUG · UNVERWUNDBAR" };
        ui.text(label, 6.0, 6.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));
    } else {
        let hearts = ((gs.player.maxhp + 19) / 20).max(1).min(12);
        for i in 0..hearts {
            let hx = 6.0 + i as f32 * 9.0;
            let hy = 6.0;
            let full = gs.player.hp >= (i + 1) * 20;
            let half = !full && gs.player.hp > i * 20;
            let uv_key = if full { "heart_full" } else if half { "heart_half" } else { "heart_empty" };
            draw_icon(ui, icons, uv_key, hx, hy, 8.0);
        }
        let sta_max = WINGS[gs.player.wings].sta;
        let sta_t = (gs.player.sta / sta_max.max(1.0)).clamp(0.0, 1.0);
        ui.rect(6.0, 16.0, 74.0, 5.0, ui_col::WOOD0);
        ui.rect(7.0, 17.0, 72.0 * sta_t, 3.0, Color::hex("#7fe0ff"));
    }

    let q_rdy = gs.player.tongue_cd <= 0;
    let f_rdy = gs.player.drum_cd <= 0;
    ui.text("Q", 8.0, 24.0, if q_rdy { ui_col::GOLD } else { ui_col::DIM }, 1, 0, Some(ui_col::SHADOW));
    ui.text("F", 22.0, 24.0, if f_rdy { ui_col::GOLD } else { ui_col::DIM }, 1, 0, Some(ui_col::SHADOW));
    if gs.player.cling.is_some() {
        ui.text("Festgekrallt!", 36.0, 24.0, ui_col::GREEN, 1, 0, Some(ui_col::SHADOW));
    }

    // 4. Quest-Box
    if gs.quest < QUESTS.len() {
        let q = &QUESTS[gs.quest];
        let qw = (ui.font.text_w(q.title, 1).max(ui.font.text_w(q.hint, 1)) as f32 + 12.0).max(110.0);
        draw_panel(ui, 6.0, 35.0, qw, 23.0);
        ui.text(q.title, 11.0, 39.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));
        ui.text(q.hint, 11.0, 48.0, ui_col::DIM, 1, 0, Some(ui_col::SHADOW));
    }

    // 5. Fadenkreuz & Zielname
    if gs.overlay == Overlay::None && !gs.player.dead {
        let cx = (vw * 0.5).round();
        let cy = (vh * 0.5).round();
        ui.rect(cx - 4.0, cy, 3.0, 1.0, Color::WHITE);
        ui.rect(cx + 2.0, cy, 3.0, 1.0, Color::WHITE);
        ui.rect(cx, cy - 4.0, 1.0, 3.0, Color::WHITE);
        ui.rect(cx, cy + 2.0, 1.0, 3.0, Color::WHITE);

        if let Some(tg) = &gs.player.target {
            match tg {
                AimTarget::Block { id, x, y, z, .. } => {
                    let def = &BLOCKS[*id as usize];
                    if !def.name.is_empty() {
                        ui.text(def.name, cx, cy + 9.0, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
                        if let Some(&d) = world.dmg.get(&(*x, *y, *z)) {
                            let t = (d / def.hard.max(0.1)).clamp(0.0, 1.0);
                            ui.rect(cx - 18.0, cy + 18.0, 36.0, 4.0, ui_col::WOOD0);
                            ui.rect(cx - 17.0, cy + 19.0, 34.0 * t, 2.0, ui_col::GOLD);
                        }
                    }
                }
                AimTarget::Enemy { name, hp, max_hp, .. } | AimTarget::Boss { name, hp, max_hp, .. } => {
                    ui.text(name, cx, cy + 9.0, ui_col::RED, 1, 1, Some(ui_col::SHADOW));
                    let t = (*hp as f32 / (*max_hp).max(1) as f32).clamp(0.0, 1.0);
                    ui.rect(cx - 22.0, cy + 18.0, 44.0, 4.0, ui_col::WOOD0);
                    ui.rect(cx - 21.0, cy + 19.0, 42.0 * t, 2.0, Color::hex("#d33a2c"));
                }
            }
        }
    }

    // 6. Hotbar (10 Slots)
    let ss = 20.0;
    let hw = ss * 10.0 + 4.0;
    let hx = ((vw - hw) * 0.5).round();
    let hy = vh - ss - 8.0;
    draw_panel(ui, hx, hy, hw, ss + 4.0);
    for i in 0..10 {
        let sx = hx + 2.0 + i as f32 * ss;
        let sy = hy + 2.0;
        draw_slot_bg(ui, sx, sy, ss, gs.player.sel == i, false);
        if let Some(slot) = gs.player.inv[i] {
            draw_icon(ui, icons, slot.id.as_str(), sx + 2.0, sy + 2.0, ss - 4.0);
            if slot.n > 1 {
                ui.text(&slot.n.to_string(), sx + ss - 2.0, sy + ss - 8.0, Color::WHITE, 1, 2, Some(ui_col::SHADOW));
            }
        }
        let num = ((i + 1) % 10).to_string();
        ui.text(&num, sx + 2.0, sy + 2.0, ui_col::DIM, 1, 0, None);
    }
    if let Some(slot) = gs.player.inv[gs.player.sel] {
        ui.text(slot.id.def().name, vw * 0.5, hy - 10.0, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
    }

    // 7. Minimap (84×84 oben rechts) + Uhr + Biom + Höhe
    let ms = 64.0;
    let mx = vw - ms - 8.0;
    let my = 6.0;
    draw_panel(ui, mx - 2.0, my - 2.0, ms + 4.0, ms + 4.0);
    let r_blocks = 56.0;
    let u0 = 0.5 - r_blocks / MAP_SPAN;
    let v0 = 0.5 - r_blocks / MAP_SPAN;
    let u1 = 0.5 + r_blocks / MAP_SPAN;
    let v1 = 0.5 + r_blocks / MAP_SPAN;
    ui.image_uv(UiTex::Map, mx, my, ms, ms, u0, v0, u1, v1, Color::WHITE);
    // Kuno Punkt (blau)
    let kx = mx + (0.5 + (gs.kuno.x - gs.player.x) / MAP_SPAN - u0) / (u1 - u0).max(1e-4) * ms;
    let kz = my + (0.5 + (gs.kuno.z - gs.player.z) / MAP_SPAN - v0) / (v1 - v0).max(1e-4) * ms;
    if kx >= mx && kx <= mx + ms && kz >= my && kz <= my + ms {
        ui.rect(kx - 1.5, kz - 1.5, 3.0, 3.0, Color::hex("#5ac8ff"));
    }
    // Spieler Punkt (gelb)
    ui.rect(mx + ms * 0.5 - 1.5, my + ms * 0.5 - 1.5, 3.0, 3.0, ui_col::GOLD);

    let hr = ((gs.time * 24.0) as i32) % 24;
    let mn = (((gs.time * 24.0).fract()) * 60.0) as i32;
    let bio = BIOMES[world.biome_at(gs.player.x.floor() as i32, gs.player.z.floor() as i32)].name;
    ui.text(&format!("Tag {} · {:02}:{:02}", gs.day, hr, mn), mx + ms, my + ms + 5.0, ui_col::INK, 1, 2, Some(ui_col::SHADOW));
    ui.text(&format!("{} · Y {}", bio, gs.player.y.floor() as i32), mx + ms, my + ms + 14.0, ui_col::DIM, 1, 2, Some(ui_col::SHADOW));

    // 8. Boss-Leiste
    if let Some(boss) = &gs.boss {
        let bw = 180.0;
        let bx = (vw - bw) * 0.5;
        let by = 10.0;
        draw_panel(ui, bx, by, bw, 18.0);
        let t = (boss.hp as f32 / boss.max_hp.max(1) as f32).clamp(0.0, 1.0);
        ui.rect(bx + 3.0, by + 11.0, (bw - 6.0) * t, 4.0, Color::hex("#d33a2c"));
        ui.text(boss.kind.def().name, bx + bw * 0.5, by + 3.0, ui_col::GOLD, 1, 1, Some(ui_col::SHADOW));
    }

    // 9. Toasts (rechts unter Minimap)
    for (i, t) in gs.toasts.iter().rev().take(4).enumerate() {
        let ty = my + ms + 28.0 + i as f32 * 11.0;
        ui.global_alpha = (t.life as f32 / 35.0).clamp(0.0, 1.0);
        ui.text(&t.text, vw - 8.0, ty, t.col, 1, 2, Some(ui_col::SHADOW));
    }
    ui.global_alpha = 1.0;

    // 10. Titelkarte
    if let Some(tc) = &gs.title {
        let fade = ((tc.life as f32 / 35.0).min((tc.max_life - tc.life) as f32 / 25.0)).clamp(0.0, 1.0);
        ui.global_alpha = fade;
        ui.text(&tc.title, vw * 0.5, vh * 0.24, tc.col, 2, 1, Some(ui_col::SHADOW));
        ui.text(&tc.sub, vw * 0.5, vh * 0.24 + 18.0, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
        ui.global_alpha = 1.0;
    }

    // 11. FPS & Renderer-Telemetrie (F3)
    if gs.settings.show_fps {
        let tx = 6.0;
        let ty = vh - 36.0;
        ui.rect(tx - 2.0, ty - 2.0, 152.0, 32.0, Color::rgba_f(0, 0, 0, 0.55));
        ui.text(&format!("{:.0} FPS ({:.1} ms) · Res {:.0}%", perf.fps, perf.frame_ms, renderer.dyn_scale * gs.settings.res * 100.0), tx, ty, ui_col::GREEN, 1, 0, None);
        ui.text(&format!("Chunks {}/{} · {} DC", perf.drawn_sections, perf.total_sections, perf.draw_calls), tx, ty + 9.0, ui_col::INK, 1, 0, None);
        ui.text(&format!("Queue {} · Pos {:.0}/{:.0}/{:.0}", perf.pending_meshes, gs.player.x, gs.player.y, gs.player.z), tx, ty + 18.0, ui_col::DIM, 1, 0, None);
    }

    if gs.save_toast_t > 0 {
        ui.text("Gespeichert", 6.0, vh - 12.0, ui_col::GREEN, 1, 0, Some(ui_col::SHADOW));
    }
}
