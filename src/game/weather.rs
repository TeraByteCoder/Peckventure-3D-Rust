//! Dynamisches Wetter: Regen, Gewitter, Blitzlicht & Regentropfen (Instanced Boxes!).

use crate::audio_game::Sfx;
use crate::engine::Color;
use crate::game::GameState;
use crate::gfx::models::BoxInstance;
use crate::world::World;
use glam::{Mat4, Vec3};

pub fn update_weather(gs: &mut GameState, world: &World, dt: f32) {
    let w = &mut gs.weather;
    w.timer -= 1;
    if w.timer <= 0 {
        if w.rain {
            w.rain = false;
            w.storm = false;
            w.timer = gs.rng.irange(7200, 14400);
        } else {
            w.rain = true;
            w.storm = gs.rng.chance(0.32);
            w.timer = gs.rng.irange(2400, 5400);
            let msg = if w.storm { "Ein Gewitter zieht auf!" } else { "Es beginnt zu regnen." };
            gs.toast(msg, Color::hex("#9ad0ff"));
        }
    }
    let target_dark = if gs.weather.storm { 1.0 } else if gs.weather.rain { 0.55 } else { 0.0 };
    gs.weather.dark += (target_dark - gs.weather.dark) * dt * 0.4;

    if gs.weather.flash > 0.0 {
        gs.weather.flash = (gs.weather.flash - dt * 2.5).max(0.0);
    }
    if gs.weather.storm && gs.rng.chance(0.0022) {
        gs.weather.flash = 0.85;
        gs.shake(0.25);
        gs.sfx(Sfx::Boom);
    }

    // Glühwürmchen nachts oder Blätter bei Tag
    if gs.frame % 12 == 0 {
        let px = gs.player.x;
        let pz = gs.player.z;
        let sx = px + gs.rng.range(-14.0, 14.0);
        let sz = pz + gs.rng.range(-14.0, 14.0);
        let sy = world.surface_y(sx.floor() as i32, sz.floor() as i32) as f32 + gs.rng.range(0.8, 3.5);
        if (gs.player.y - sy).abs() < 12.0 {
            if gs.is_night() {
                gs.burst(sx, sy, sz, Color::hex("#ffe97a"), 1, 0.25, 0.0, 0.99, 0.06, true, 140);
            } else if gs.rng.chance(0.35) {
                gs.burst(sx, sy + 4.0, sz, Color::hex("#5fa83a"), 1, 0.4, 0.5, 0.96, 0.08, false, 160);
            }
        }
    }
}

pub fn emit_rain(gs: &GameState, world: &World, cam_pos: Vec3, time: f32, trans: &mut Vec<BoxInstance>) {
    if !gs.weather.rain { return; }
    let count = if gs.weather.storm { 220 } else { 110 };
    let col = [0.55, 0.72, 0.92];
    for i in 0..count {
        let fi = i as f32;
        let rx = ((fi * 17.31 + time * 1.4).sin() * 14.0) + cam_pos.x;
        let rz = ((fi * 29.17 - time * 0.9).cos() * 14.0) + cam_pos.z;
        let surf = world.surface_y(rx.floor() as i32, rz.floor() as i32) as f32;
        let ry = ((surf + 2.0) + ((fi * 7.13 - time * 26.0).rem_euclid(18.0))).max(surf + 0.5);
        let m = Mat4::from_translation(Vec3::new(rx, ry, rz)) * Mat4::from_scale(Vec3::new(0.025, 0.65, 0.025));
        trans.push(BoxInstance::solid(m, col, [0.0; 3], 0.42, 1.0));
    }
}
