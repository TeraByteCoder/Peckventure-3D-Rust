//! Vollbild- & Overlay-Menüs (Ladescreen, Hauptmenü, Pause, Optionen inkl. Grafik-Presets, Steuerung, Erfolge, Tod, Sieg).

use crate::audio_game::Sfx;
use crate::data::achievements::ACHIEVEMENTS;
use crate::data::ui_col;
use crate::engine::vk_ui::VkUi;
use crate::engine::{Color, Input};
use crate::game::{GameState, Overlay};
use crate::ui::{draw_button, draw_panel, draw_slider, draw_toggle};

pub enum MenuAction {
    None,
    StartNew,
    Continue,
    Save,
    Quit,
    Respawn,
    BackToMenu,
    ApplyGraphics,
}

pub fn draw_loading(ui: &mut VkUi, label: &str, progress: f32) {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::hex("#16100c"));
    ui.text("PECKVENTURE 3D", vw * 0.5, vh * 0.34, ui_col::GOLD, 3, 1, Some(ui_col::SHADOW));
    ui.text(label, vw * 0.5, vh * 0.52, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
    let bw = 180.0;
    let bx = (vw - bw) * 0.5;
    let by = vh * 0.6;
    ui.rect(bx, by, bw, 8.0, ui_col::WOOD0);
    ui.rect(bx + 1.0, by + 1.0, (bw - 2.0) * progress.clamp(0.0, 1.0), 6.0, ui_col::GOLD);
}

pub fn draw_main_menu(ui: &mut VkUi, input: &Input, has_save: bool, gs: &mut GameState) -> MenuAction {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(13, 8, 5, 0.30));
    ui.text("PECKVENTURE 3D", vw * 0.5, 28.0, ui_col::GOLD, 3, 1, Some(ui_col::SHADOW));
    ui.text("Rust / Vulkan 1.2 · v2.1.1", vw * 0.5, 56.0, ui_col::DIM, 1, 1, Some(ui_col::SHADOW));

    let bw = 136.0;
    let bx = (vw - bw) * 0.5;
    let mut y = 84.0;
    if has_save {
        if draw_button(ui, input, bx, y, bw, 18.0, "Fortsetzen", true) {
            gs.sfx(Sfx::Ui);
            return MenuAction::Continue;
        }
        y += 22.0;
    }
    if draw_button(ui, input, bx, y, bw, 18.0, "Neue Welt", !has_save) {
        gs.sfx(Sfx::Ui);
        return MenuAction::StartNew;
    }
    y += 22.0;
    if draw_button(ui, input, bx, y, bw, 16.0, "Optionen", false) {
        gs.opts_back = Overlay::None;
        gs.overlay = Overlay::Opts;
        gs.sfx(Sfx::Ui);
    }
    y += 20.0;
    if draw_button(ui, input, bx, y, bw, 16.0, "Steuerung", false) {
        gs.opts_back = Overlay::None;
        gs.overlay = Overlay::Ctrl;
        gs.sfx(Sfx::Ui);
    }
    y += 20.0;
    if draw_button(ui, input, bx, y, bw, 16.0, "Beenden", false) {
        return MenuAction::Quit;
    }
    MenuAction::None
}

pub fn draw_pause(ui: &mut VkUi, input: &Input, gs: &mut GameState) -> MenuAction {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.55));
    let pw = 156.0;
    let ph = 154.0;
    let px = ((vw - pw) * 0.5).round();
    let py = ((vh - ph) * 0.5).round();
    draw_panel(ui, px, py, pw, ph);
    ui.text("PAUSE", px + pw * 0.5, py + 8.0, ui_col::GOLD, 2, 1, Some(ui_col::SHADOW));
    let bx = px + 14.0;
    let bw = pw - 28.0;
    let mut y = py + 28.0;
    if draw_button(ui, input, bx, y, bw, 16.0, "Weiterspielen", true) {
        gs.overlay = Overlay::None;
        gs.sfx(Sfx::Ui);
    }
    y += 19.0;
    if draw_button(ui, input, bx, y, bw, 15.0, "Speichern", false) {
        gs.sfx(Sfx::Ui);
        return MenuAction::Save;
    }
    y += 18.0;
    if draw_button(ui, input, bx, y, bw, 15.0, "Optionen", false) {
        gs.opts_back = Overlay::Pause;
        gs.overlay = Overlay::Opts;
        gs.sfx(Sfx::Ui);
    }
    y += 18.0;
    if draw_button(ui, input, bx, y, bw, 15.0, "Erfolge", false) {
        gs.opts_back = Overlay::Pause;
        gs.overlay = Overlay::Ach;
        gs.sfx(Sfx::Ui);
    }
    y += 18.0;
    if draw_button(ui, input, bx, y, bw, 15.0, "Steuerung", false) {
        gs.opts_back = Overlay::Pause;
        gs.overlay = Overlay::Ctrl;
        gs.sfx(Sfx::Ui);
    }
    y += 18.0;
    if draw_button(ui, input, bx, y, bw, 15.0, "Hauptmenü", false) {
        gs.sfx(Sfx::Ui);
        return MenuAction::BackToMenu;
    }
    MenuAction::None
}

pub fn draw_options(ui: &mut VkUi, input: &Input, gs: &mut GameState) -> MenuAction {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.65));
    let pw = 290.0;
    let ph = 210.0;
    let px = ((vw - pw) * 0.5).round();
    let py = ((vh - ph) * 0.5).round();
    draw_panel(ui, px, py, pw, ph);
    ui.text("Optionen & Grafik", px + 10.0, py + 7.0, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));

    let mut changed_gfx = false;
    // Grafik-Presets
    if draw_button(ui, input, px + 120.0, py + 4.0, 48.0, 12.0, "Niedrig", false) {
        gs.settings.apply_preset(0); changed_gfx = true; gs.sfx(Sfx::Ui);
    }
    if draw_button(ui, input, px + 172.0, py + 4.0, 48.0, 12.0, "Mittel", false) {
        gs.settings.apply_preset(1); changed_gfx = true; gs.sfx(Sfx::Ui);
    }
    if draw_button(ui, input, px + 224.0, py + 4.0, 48.0, 12.0, "Hoch", false) {
        gs.settings.apply_preset(2); changed_gfx = true; gs.sfx(Sfx::Ui);
    }

    let lx = px + 12.0;
    let rx = px + 154.0;
    let cw = 122.0;
    let (v, _) = draw_slider(ui, input, lx, py + 24.0, cw, "Musik", gs.settings.music, 0.0, 1.0, &format!("{:.0}%", gs.settings.music * 100.0));
    gs.settings.music = v;
    let (v, _) = draw_slider(ui, input, lx, py + 46.0, cw, "Effekte", gs.settings.sfx, 0.0, 1.0, &format!("{:.0}%", gs.settings.sfx * 100.0));
    gs.settings.sfx = v;
    let (v, _) = draw_slider(ui, input, lx, py + 68.0, cw, "Maus-Empfindl.", gs.settings.sens, 0.25, 2.5, &format!("{:.2}×", gs.settings.sens));
    gs.settings.sens = v;
    let (v, c) = draw_slider(ui, input, lx, py + 90.0, cw, "Blickfeld (FOV)", gs.settings.fov, 55.0, 100.0, &format!("{:.0}°", gs.settings.fov));
    gs.settings.fov = v; if c { changed_gfx = true; }
    let (v, c) = draw_slider(ui, input, lx, py + 112.0, cw, "Sichtweite", gs.settings.rd, 64.0, 192.0, &format!("{:.0} m", gs.settings.rd));
    gs.settings.rd = (v / 16.0).round() * 16.0; if c { changed_gfx = true; }
    let (v, c) = draw_slider(ui, input, lx, py + 134.0, cw, "Auflösung", gs.settings.res, 0.6, 1.0, &format!("{:.0}%", gs.settings.res * 100.0));
    gs.settings.res = v; if c { changed_gfx = true; }

    if draw_toggle(ui, input, rx, py + 28.0, cw, "Bloom", gs.settings.bloom) {
        gs.settings.bloom = !gs.settings.bloom; changed_gfx = true; gs.sfx(Sfx::Ui);
    }
    if draw_toggle(ui, input, rx, py + 44.0, cw, "Sonnenschatten", gs.settings.shadows) {
        gs.settings.shadows = !gs.settings.shadows; changed_gfx = true; gs.sfx(Sfx::Ui);
    }
    if draw_toggle(ui, input, rx, py + 60.0, cw, "Auto-Auflösung", gs.settings.auto_res) {
        gs.settings.auto_res = !gs.settings.auto_res; gs.sfx(Sfx::Ui);
    }
    if draw_toggle(ui, input, rx, py + 76.0, cw, "FPS (F3)", gs.settings.show_fps) {
        gs.settings.show_fps = !gs.settings.show_fps; gs.sfx(Sfx::Ui);
    }
    if draw_toggle(ui, input, rx, py + 92.0, cw, "Bildwackeln", gs.settings.shake) {
        gs.settings.shake = !gs.settings.shake; gs.sfx(Sfx::Ui);
    }
    if draw_toggle(ui, input, rx, py + 108.0, cw, "Y-Achse invert.", gs.settings.inv_y) {
        gs.settings.inv_y = !gs.settings.inv_y; gs.sfx(Sfx::Ui);
    }

    if draw_button(ui, input, px + pw * 0.5 - 44.0, py + ph - 22.0, 88.0, 15.0, "Zurück", true) {
        gs.overlay = gs.opts_back;
        gs.sfx(Sfx::Ui);
    }
    if changed_gfx { MenuAction::ApplyGraphics } else { MenuAction::None }
}

pub fn draw_controls(ui: &mut VkUi, input: &Input, gs: &mut GameState) {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.65));
    let pw = 260.0;
    let ph = 196.0;
    let px = ((vw - pw) * 0.5).round();
    let py = ((vh - ph) * 0.5).round();
    draw_panel(ui, px, py, pw, ph);
    ui.text("Steuerung", px + pw * 0.5, py + 7.0, ui_col::GOLD, 1, 1, Some(ui_col::SHADOW));
    let lines = [
        ("W A S D", "Laufen / am Stamm klettern"),
        ("Leertaste", "Springen / Flattern / Gleiten"),
        ("Shift / C", "Tauchen im Wasser"),
        ("Linksklick", "Picken / Angreifen"),
        ("Rechtsklick", "Setzen / Essen / Schlafen"),
        ("Q / Mittelklick", "Zunge (Larve, Harz, Drops)"),
        ("F (am Stamm)", "Trommeln (Schockwelle)"),
        ("V", "1st- / 3rd-Person wechseln"),
        ("Tab / E / M", "Rucksack / Kuno / Karte"),
        ("F3 / Esc", "FPS-Anzeige / Pause"),
        ("F4 / 2× Space", "Debugmodus: unverwundbar + Flug"),
    ];
    for (i, (k, d)) in lines.iter().enumerate() {
        let y = py + 24.0 + i as f32 * 13.0;
        ui.text(k, px + 12.0, y, ui_col::GOLD, 1, 0, Some(ui_col::SHADOW));
        ui.text(d, px + 96.0, y, ui_col::INK, 1, 0, None);
    }
    if draw_button(ui, input, px + pw * 0.5 - 40.0, py + ph - 22.0, 80.0, 15.0, "Zurück", true) {
        gs.overlay = gs.opts_back;
        gs.sfx(Sfx::Ui);
    }
}

pub fn draw_achievements(ui: &mut VkUi, input: &Input, gs: &mut GameState) {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(0, 0, 0, 0.65));
    let pw = 340.0;
    let ph = 200.0;
    let px = ((vw - pw) * 0.5).round();
    let py = ((vh - ph) * 0.5).round();
    draw_panel(ui, px, py, pw, ph);
    ui.text(&format!("Erfolge ({}/{})", gs.ach_done.len(), ACHIEVEMENTS.len()), px + pw * 0.5, py + 7.0, ui_col::GOLD, 1, 1, Some(ui_col::SHADOW));
    for (i, a) in ACHIEVEMENTS.iter().enumerate() {
        let col = i / 9;
        let row = i % 9;
        let x = px + 10.0 + col as f32 * 164.0;
        let y = py + 22.0 + row as f32 * 17.0;
        let ok = gs.ach_done.contains(a.id);
        ui.text(if ok { "★" } else { "·" }, x, y, if ok { ui_col::GOLD } else { ui_col::DIM }, 1, 0, None);
        ui.text(a.name, x + 8.0, y, if ok { ui_col::GREEN } else { ui_col::INK }, 1, 0, Some(ui_col::SHADOW));
        ui.text(a.desc, x + 8.0, y + 7.0, ui_col::DIM, 1, 0, None);
    }
    if draw_button(ui, input, px + pw * 0.5 - 40.0, py + ph - 20.0, 80.0, 14.0, "Zurück", true) {
        gs.overlay = gs.opts_back;
        gs.sfx(Sfx::Ui);
    }
}

pub fn draw_death(ui: &mut VkUi, input: &Input, gs: &GameState) -> MenuAction {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(46, 5, 5, 0.65));
    ui.text("OHNE FEDERN...", vw * 0.5, vh * 0.32, ui_col::RED, 2, 1, Some(ui_col::SHADOW));
    ui.text(&gs.player.death_msg, vw * 0.5, vh * 0.45, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
    if draw_button(ui, input, vw * 0.5 - 56.0, vh * 0.58, 112.0, 18.0, "Wiederaufwachen", true) {
        return MenuAction::Respawn;
    }
    MenuAction::None
}

pub fn draw_win(ui: &mut VkUi, input: &Input, gs: &mut GameState) -> MenuAction {
    let vw = ui.vw;
    let vh = ui.vh;
    ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(13, 10, 3, 0.65));
    ui.text("DER HIMMEL IST FREI!", vw * 0.5, vh * 0.25, ui_col::GOLD, 2, 1, Some(ui_col::SHADOW));
    ui.text("Du hast den Habichtkönig besiegt.", vw * 0.5, vh * 0.38, ui_col::INK, 1, 1, Some(ui_col::SHADOW));
    ui.text(&format!("Tage: {} · Gegner: {} · Erfolge: {}/{}", gs.day, gs.kills, gs.ach_done.len(), ACHIEVEMENTS.len()), vw * 0.5, vh * 0.48, ui_col::GREEN, 1, 1, Some(ui_col::SHADOW));
    if draw_button(ui, input, vw * 0.5 - 56.0, vh * 0.60, 112.0, 16.0, "Weiterspielen", true) {
        gs.overlay = Overlay::None;
    }
    if draw_button(ui, input, vw * 0.5 - 56.0, vh * 0.70, 112.0, 16.0, "Hauptmenü", false) {
        return MenuAction::BackToMenu;
    }
    MenuAction::None
}
