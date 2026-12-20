//! Buntspecht-Steuerung, Klettern, Schwimmen, Baumfällen BFS, Zunge, Trommeln, Kamera & Tod/Respawn.

use crate::audio_game::Sfx;
use crate::data::blocks::{BlockDrop, BlockId, BLOCKS, RT_CROSS, RT_LEAF};
use crate::data::items::{ItemId, ARMORS, BEAKS, WINGS};
use crate::engine::{lerp, Color, Input, Key};
use crate::game::physics::{box_hits, free_at, in_water, move_entity, PhysBody};
use crate::game::{AimTarget, ClingState, DeathCause, GameState, Player, TongueState, INV_SIZE};
use crate::gfx::models::{build_woodpecker, BoxInstance, SunInfo};
use crate::world::World;
use glam::{EulerRot, Mat4, Vec3};
use std::collections::{HashSet, VecDeque};

pub const REACH: f32 = 3.4;

pub fn new_player(world: &World) -> Player {
    let s = world.spawn;
    let model = build_woodpecker("#1c1a22", &BEAKS[0].col.to_hex());
    let mut p = Player {
        x: s[0] as f32 + 0.5,
        y: s[1] as f32 + 0.05,
        z: s[2] as f32 + 0.5,
        vx: 0.0, vy: 0.0, vz: 0.0,
        hw: 0.2, h: 0.5,
        step_up: true,
        on_ground: false,
        hit_x: false, hit_y: false, hit_z: false,
        yaw: 0.0, visual_yaw: 0.0,
        hp: 100, maxhp: 100, sta: 100.0,
        inv: [None; INV_SIZE],
        sel: 0,
        beak: 0, armor: 0, wings: 0,
        cling: None,
        peck_t: 0, peck_cd: 0,
        tongue: None, tongue_cd: 0,
        drum_t: 0, drum_cd: 0,
        iframes: 0,
        dead: false, dead_t: 0,
        spawn: s,
        gliding: false, glide_streak: 0,
        flap_t: 0, hop_t: 0, fail_t: 0,
        swim: false,
        last_cause: DeathCause::Fall,
        death_msg: String::new(),
        target: None,
        flying: false,
        fly_tap: 0,
        model,
    };
    p.inv[0] = Some(crate::game::Slot { id: ItemId::Larve, n: 4 });
    p.inv[1] = Some(crate::game::Slot { id: ItemId::Fackel, n: 12 });
    p
}

pub fn refresh_player_model_colors(p: &mut Player) {
    let armor_col = if p.armor > 0 {
        Color::mix(Color::hex("#1c1a22"), ARMORS[p.armor].col, 0.5).to_hex()
    } else {
        "#1c1a22".to_string()
    };
    let beak_col = BEAKS[p.beak].col.to_hex();
    p.model.set_all_armor_color(&armor_col);
    p.model.set_box_color("beak", &beak_col);
    p.model.set_box_color("beakTip", &beak_col);
}

#[inline]
pub fn cam_dir(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(-yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
}

pub fn compute_camera(gs: &GameState, aspect: f32) -> (Vec3, Mat4, Mat4) {
    let c = &gs.cam;
    let d = cam_dir(c.yaw, c.pitch);
    let pos = if c.fp {
        Vec3::new(c.cx + gs.player.yaw.sin() * 0.15, c.cy - 0.05, c.cz + gs.player.yaw.cos() * 0.15)
    } else {
        Vec3::new(c.cx - d.x * c.cur_dist, c.cy - d.y * c.cur_dist + 0.12, c.cz - d.z * c.cur_dist)
    };
    let mut cam_pos = pos;
    if gs.shake > 0.01 && gs.settings.shake {
        let s = gs.frame as f32;
        cam_pos.x += (s * 1.9).sin() * gs.shake * 0.12;
        cam_pos.y += (s * 2.7).cos() * gs.shake * 0.12;
    }
    let view = Mat4::look_at_rh(cam_pos, cam_pos + d, Vec3::Y);
    let proj = Mat4::perspective_rh_gl(gs.settings.fov.to_radians(), aspect.max(0.2), 0.08, 4800.0);
    (cam_pos, view, proj)
}

pub fn update_camera(gs: &mut GameState, world: &World) {
    let tx = gs.player.x;
    let ty = gs.player.y + if gs.player.cling.is_some() { 0.55 } else { 0.5 };
    let tz = gs.player.z;
    gs.cam.cx = if gs.cam.cx != 0.0 { lerp(gs.cam.cx, tx, 0.35) } else { tx };
    gs.cam.cy = if gs.cam.cy != 0.0 { lerp(gs.cam.cy, ty, 0.20) } else { ty };
    gs.cam.cz = if gs.cam.cz != 0.0 { lerp(gs.cam.cz, tz, 0.35) } else { tz };

    let d = cam_dir(gs.cam.yaw, gs.cam.pitch);
    if gs.cam.fp {
        gs.cam.cur_dist = 0.0;
    } else {
        let want = gs.cam.dist;
        let hit = world.raycast(gs.cam.cx, gs.cam.cy, gs.cam.cz, -d.x, -d.y, -d.z, want + 0.3, |id, _, _, _| {
            let def = &BLOCKS[id as usize];
            def.opaq || def.rt == RT_LEAF
        });
        let dist = hit.map_or(want, |h| (h.t - 0.25).max(0.6));
        gs.cam.cur_dist = if gs.cam.cur_dist > 0.0 {
            dist.min(lerp(gs.cam.cur_dist, dist, 0.15))
        } else {
            dist
        };
    }
    if gs.shake > 0.0 {
        gs.shake *= 0.86;
        if gs.shake < 0.01 { gs.shake = 0.0; }
    }
}

pub fn aim(gs: &GameState, world: &World) -> Option<AimTarget> {
    let c = &gs.cam;
    let d = cam_dir(c.yaw, c.pitch);
    let cam_pos = if c.fp {
        Vec3::new(c.cx + gs.player.yaw.sin() * 0.15, c.cy - 0.05, c.cz + gs.player.yaw.cos() * 0.15)
    } else {
        Vec3::new(c.cx - d.x * c.cur_dist, c.cy - d.y * c.cur_dist + 0.12, c.cz - d.z * c.cur_dist)
    };
    let head = Vec3::new(gs.player.x, gs.player.y + 0.42, gs.player.z);
    let max_d = (if c.fp { 0.0 } else { c.cur_dist }) + REACH + 0.5;

    let mut best: Option<AimTarget> = None;
    let mut best_t = max_d;

    if let Some(hit) = world.raycast(cam_pos.x, cam_pos.y, cam_pos.z, d.x, d.y, d.z, max_d, |id, _, _, _| {
        id != 0 && id != BlockId::Water as u8
    }) {
        let bcenter = Vec3::new(hit.x as f32 + 0.5, hit.y as f32 + 0.5, hit.z as f32 + 0.5);
        if bcenter.distance(head) <= REACH + 0.75 {
            best_t = hit.t;
            best = Some(AimTarget::Block { x: hit.x, y: hit.y, z: hit.z, id: hit.id, face: hit.face, t: hit.t });
        }
    }

    // Gegner
    for (idx, e) in gs.enemies.iter().enumerate() {
        let ec = Vec3::new(e.x, e.y + e.h * 0.5, e.z);
        let rad = e.hw.max(e.h * 0.5) + 0.15;
        let rel = ec - cam_pos;
        let t = rel.dot(d);
        if t < 0.0 || t > best_t { continue; }
        let p_ray = cam_pos + d * t - ec;
        if p_ray.length_squared() > rad * rad { continue; }
        if ec.distance(head) > REACH + rad + 0.3 { continue; }
        best_t = t;
        best = Some(AimTarget::Enemy { idx, name: e.kind.def().name, hp: e.hp, max_hp: e.max_hp, t });
    }

    // Boss
    if let Some(boss) = gs.boss.as_ref() {
        if boss.alive {
            for [bx, by, bz, rad] in boss.hitboxes() {
                let bc = Vec3::new(bx, by, bz);
                let rel = bc - cam_pos;
                let t = rel.dot(d);
                if t < 0.0 || t > best_t { continue; }
                let p_ray = cam_pos + d * t - bc;
                if p_ray.length_squared() > rad * rad { continue; }
                if bc.distance(head) > REACH + rad + 0.3 { continue; }
                best_t = t;
                best = Some(AimTarget::Boss { name: boss.kind.def().name, hp: boss.hp, max_hp: boss.max_hp, t });
            }
        }
    }

    best
}

pub fn player_update(gs: &mut GameState, world: &mut World, input: &Input, dt: f32, ui_block: bool) {
    if gs.player.dead {
        gs.player.dead_t += 1;
        return;
    }

    let w_def = WINGS[gs.player.wings];
    let bk_def = BEAKS[gs.player.beak];

    if !ui_block && input.just_pressed(Key::V) {
        gs.cam.fp = !gs.cam.fp;
    }
    if !ui_block && input.wheel != 0 && input.shift() {
        gs.cam.dist = (gs.cam.dist + input.wheel as f32 * 0.4).clamp(1.6, 7.0);
    }

    let mut ix = 0.0f32;
    let mut iz = 0.0f32;
    if !ui_block {
        if input.down(Key::W) { iz -= 1.0; }
        if input.down(Key::S) { iz += 1.0; }
        if input.down(Key::A) { ix -= 1.0; }
        if input.down(Key::D) { ix += 1.0; }
    }
    let fx = -gs.cam.yaw.sin();
    let fz = -gs.cam.yaw.cos();
    let rx = gs.cam.yaw.cos();
    let rz = -gs.cam.yaw.sin();
    let mut mx = fx * -iz + rx * ix;
    let mut mz = fz * -iz + rz * ix;
    let ml = (mx * mx + mz * mz).sqrt();
    if ml > 0.0 {
        mx /= ml;
        mz /= ml;
    }
    gs.player.swim = !gs.player.flying && in_water(world, gs.player.x, gs.player.y, gs.player.z, gs.player.h);
    let jump_p = !ui_block && input.just_pressed(Key::Space);
    let jump_h = !ui_block && input.down(Key::Space);
    let want_w = !ui_block && input.down(Key::W);

    // Debugmodus: Doppeltipp auf Leertaste schaltet den Flugmodus um (Minecraft-Stil)
    if gs.player.fly_tap > 0 { gs.player.fly_tap -= 1; }
    if !gs.debug_mode { gs.player.flying = false; }
    if gs.debug_mode && jump_p {
        if gs.player.fly_tap > 0 {
            gs.player.flying = !gs.player.flying;
            gs.player.vy = 0.0;
            gs.player.cling = None;
            gs.player.gliding = false;
            gs.player.fly_tap = 0;
            gs.sfx(Sfx::Flap);
        } else {
            gs.player.fly_tap = 18;
        }
    }

    // Festkrallen am Stamm versuchen
    if !gs.player.flying {
        if gs.player.cling.is_none() && !gs.player.on_ground && gs.player.drum_t <= 0 {
            try_cling(gs, world, mx, mz, want_w, false);
        } else if gs.player.cling.is_none() && gs.player.on_ground && ml > 0.0 && want_w {
            try_cling(gs, world, mx, mz, true, true);
        }
    }

    if let Some(mut c) = gs.player.cling.take() {
        let tx = -c.nz;
        let tz = c.nx;
        let mut up = 0.0f32;
        let mut side = 0.0f32;
        if !ui_block {
            if input.down(Key::W) { up += 1.0; }
            if input.down(Key::S) { up -= 1.0; }
            if input.down(Key::D) { side += 1.0; }
            if input.down(Key::A) { side -= 1.0; }
        }
        gs.player.vx = tx * side * 1.6;
        gs.player.vz = tz * side * 1.6;
        gs.player.vy = if gs.player.drum_t > 0 {
            0.0
        } else if up > 0.0 {
            2.4
        } else if up < 0.0 {
            -1.8
        } else {
            0.0
        };
        let p = &mut gs.player;
        let mut body = PhysBody {
            x: &mut p.x, y: &mut p.y, z: &mut p.z,
            vx: &mut p.vx, vy: &mut p.vy, vz: &mut p.vz,
            hw: p.hw, h: p.h, step_up: p.step_up,
            on_ground: &mut p.on_ground,
            hit_x: &mut p.hit_x, hit_y: &mut p.hit_y, hit_z: &mut p.hit_z,
        };
        move_entity(world, &mut body, dt);
        gs.player.sta = (gs.player.sta + 0.5).min(w_def.sta);

        let bx = (gs.player.x - c.nx * 0.5).floor() as i32;
        let bz = (gs.player.z - c.nz * 0.5).floor() as i32;
        let yy = (gs.player.y + 0.25).floor() as i32;
        let still = BLOCKS[world.get(bx, yy, bz) as usize].climb
            || BLOCKS[world.get(bx, yy - 1, bz) as usize].climb
            || BLOCKS[world.get(bx, (gs.player.y + 0.45).floor() as i32, bz) as usize].climb;

        let mut keep = true;
        if !still {
            if up > 0.0 {
                gs.player.vy = 5.5;
                gs.player.vx = -c.nx * 1.5;
                gs.player.vz = -c.nz * 1.5;
                gs.sfx(Sfx::Jump);
                keep = false;
            } else if side != 0.0 {
                let nnx = tx * side;
                let nnz = tz * side;
                if BLOCKS[world.get(c.bx, yy, c.bz) as usize].climb {
                    c.nx = nnx;
                    c.nz = nnz;
                    gs.player.x = c.bx as f32 + 0.5 + c.nx * (0.5 + gs.player.hw + 0.02);
                    gs.player.z = c.bz as f32 + 0.5 + c.nz * (0.5 + gs.player.hw + 0.02);
                } else {
                    keep = false;
                }
            } else {
                keep = false;
            }
        } else {
            c.bx = bx;
            c.bz = bz;
        }

        if keep {
            if gs.player.on_ground && up < 0.0 {
                keep = false;
            } else {
                gs.player.yaw = (-c.nx).atan2(-c.nz);
                if jump_p {
                    keep = false;
                    gs.player.vy = 5.2;
                    gs.player.vx = c.nx * 3.5;
                    gs.player.vz = c.nz * 3.5;
                    gs.player.yaw = c.nx.atan2(c.nz);
                    gs.sfx(Sfx::Flap);
                }
            }
        }
        if keep {
            if gs.player.drum_cd <= 0 && !ui_block && input.just_pressed(Key::F) {
                gs.player.drum_t = 44;
                gs.player.drum_cd = 300;
                gs.shake(0.25);
                crate::game::enemies::drum_shock(gs, world);
            }
            gs.player.cling = Some(c);
        }
    } else if gs.player.flying {
        // Debug-Flugmodus: schweben, Space = hoch, Shift = runter, keine Schwerkraft
        let spd = 7.0;
        gs.player.vx = lerp(gs.player.vx, mx * spd, 0.2);
        gs.player.vz = lerp(gs.player.vz, mz * spd, 0.2);
        let mut lift = 0.0f32;
        if !ui_block {
            if input.down(Key::Space) { lift += 4.8; }
            if input.shift() { lift -= 4.8; }
        }
        gs.player.vy = lerp(gs.player.vy, lift, 0.35);
        gs.player.gliding = false;
        gs.player.glide_streak = 0;
        if ml > 0.1 { gs.player.yaw = mx.atan2(mz); }
        gs.player.sta = (gs.player.sta + 0.6).min(w_def.sta);
        let p = &mut gs.player;
        let mut body = PhysBody {
            x: &mut p.x, y: &mut p.y, z: &mut p.z,
            vx: &mut p.vx, vy: &mut p.vy, vz: &mut p.vz,
            hw: p.hw, h: p.h, step_up: p.step_up,
            on_ground: &mut p.on_ground,
            hit_x: &mut p.hit_x, hit_y: &mut p.hit_y, hit_z: &mut p.hit_z,
        };
        move_entity(world, &mut body, dt);
    } else {
        // Laufen, Springen, Flattern, Gleiten, Schwimmen
        let spd = if gs.player.on_ground { 3.4 } else if gs.player.gliding { 4.6 } else { 3.0 };
        let acc = if gs.player.on_ground { 0.25 } else { 0.08 };
        gs.player.vx = lerp(gs.player.vx, mx * spd, acc);
        gs.player.vz = lerp(gs.player.vz, mz * spd, acc);

        if gs.player.swim {
            let dive = !ui_block && (input.shift() || input.down(Key::C));
            let under = world.get(gs.player.x.floor() as i32, (gs.player.y + 0.32).floor() as i32, gs.player.z.floor() as i32) == BlockId::Water as u8;
            if dive {
                gs.player.vy -= 10.0 * dt;
            } else {
                gs.player.vy += if under { 16.0 } else { -8.0 } * dt;
            }
            gs.player.vy = (gs.player.vy * 0.9).clamp(-2.6, 3.0);
            if jump_p && !under {
                gs.player.vy = 6.2;
                gs.sfx(Sfx::Flap);
                gs.burst(gs.player.x, gs.player.y + 0.2, gs.player.z, Color::hex("#cfe8ff"), 8, 1.6, 6.0, 0.96, 0.05, false, 30);
            }
            gs.player.vx *= 0.95;
            gs.player.vz *= 0.95;
        } else {
            gs.player.vy -= 21.0 * dt;
        }

        if jump_p && !gs.player.swim {
            if gs.player.on_ground {
                gs.player.vy = 6.6;
                gs.sfx(Sfx::Jump);
                gs.player.hop_t = 0;
            } else if gs.player.sta >= w_def.flap {
                gs.player.vy = gs.player.vy.max(5.8);
                gs.player.sta -= w_def.flap;
                gs.player.flap_t = 14;
                gs.sfx(Sfx::Flap);
                gs.stats.flaps += 1;
                gs.burst(gs.player.x, gs.player.y + 0.3, gs.player.z, Color::WHITE, 3, 1.2, 2.0, 0.95, 0.04, false, 24);
            } else if gs.player.fail_t == 0 {
                gs.toast("Zu erschöpft zum Flattern.", Color::hex("#ffb070"));
                gs.player.fail_t = 60;
            }
        }

        gs.player.gliding = !gs.player.on_ground && !gs.player.swim && jump_h && gs.player.vy < 0.0 && gs.player.flap_t <= 0;
        if gs.player.gliding {
            gs.player.vy = gs.player.vy.max(-1.5 * w_def.glide);
            gs.player.sta = (gs.player.sta - 0.03).max(0.0);
            gs.player.glide_streak += 1;
            gs.stats.glide_max = gs.stats.glide_max.max(gs.player.glide_streak);
        } else {
            gs.player.glide_streak = 0;
        }
        gs.player.vy = gs.player.vy.max(-24.0);
        let vy_before = gs.player.vy;
        let p = &mut gs.player;
        let mut body = PhysBody {
            x: &mut p.x, y: &mut p.y, z: &mut p.z,
            vx: &mut p.vx, vy: &mut p.vy, vz: &mut p.vz,
            hw: p.hw, h: p.h, step_up: p.step_up,
            on_ground: &mut p.on_ground,
            hit_x: &mut p.hit_x, hit_y: &mut p.hit_y, hit_z: &mut p.hit_z,
        };
        move_entity(world, &mut body, dt);
        if gs.player.on_ground && vy_before < -15.0 {
            let dmg = ((-vy_before - 15.0) * 4.0).round() as i32;
            hurt_player(gs, dmg, None, DeathCause::Fall);
        }
        if gs.player.on_ground || gs.player.swim {
            gs.player.sta = (gs.player.sta + 0.6).min(w_def.sta);
        }
        if ml > 0.1 {
            gs.player.yaw = mx.atan2(mz);
        }
        if ml > 0.1 && gs.player.on_ground {
            gs.player.hop_t += 1;
            if gs.player.hop_t % 9 == 4 {
                let g = BlockId::from_u8(world.get(gs.player.x.floor() as i32, (gs.player.y - 0.05).floor() as i32, gs.player.z.floor() as i32));
                let hard = matches!(g, BlockId::Stone | BlockId::Deeprock | BlockId::Plank);
                gs.sfx(Sfx::Step(hard));
            }
        }
    }

    if gs.player.flap_t > 0 { gs.player.flap_t -= 1; }
    if gs.player.fail_t > 0 { gs.player.fail_t -= 1; }
    if gs.player.iframes > 0 { gs.player.iframes -= 1; }
    if gs.player.peck_cd > 0 { gs.player.peck_cd -= 1; }
    if gs.player.peck_t > 0 { gs.player.peck_t -= 1; }
    if gs.player.tongue_cd > 0 { gs.player.tongue_cd -= 1; }
    if gs.player.drum_cd > 0 { gs.player.drum_cd -= 1; }
    if gs.player.drum_t > 0 {
        gs.player.drum_t -= 1;
        if gs.player.drum_t % 4 == 0 {
            gs.sfx(Sfx::PeckWood);
            gs.player.peck_t = 3;
        }
    }

    // Hotbar 1..9, 0
    if !ui_block || gs.overlay == crate::game::Overlay::Inv {
        for i in 0..10usize {
            if input.just_pressed(Key::digit((i + 1) % 10)) {
                gs.player.sel = i;
            }
        }
        if input.wheel != 0 && !input.shift() && gs.overlay != crate::game::Overlay::Inv {
            let d = if input.wheel > 0 { 1 } else { 9 };
            gs.player.sel = (gs.player.sel + d) % 10;
        }
    }

    // Zielen, Picken, Setzen
    gs.player.target = if ui_block { None } else { aim(gs, world) };
    let tg = gs.player.target.clone();
    if !ui_block && input.mouse_l && gs.player.peck_cd <= 0 && gs.player.drum_t <= 0 {
        gs.player.peck_cd = bk_def.rate;
        gs.player.peck_t = 6;
        match tg {
            Some(AimTarget::Enemy { idx, .. }) => {
                crate::game::enemies::hit_enemy(gs, idx, bk_def.dmg, false);
                gs.sfx(Sfx::Peck);
            }
            Some(AimTarget::Boss { .. }) => {
                crate::game::bosses::hurt_boss(gs, bk_def.dmg);
                gs.sfx(Sfx::Peck);
            }
            Some(AimTarget::Block { x, y, z, id, face, .. }) => {
                peck_block(gs, world, x, y, z, id, face);
            }
            None => gs.sfx(Sfx::Peck),
        }
    }

    if !ui_block && input.mouse_rp {
        let sel = gs.player.sel;
        let slot = gs.player.inv[sel];
        match gs.player.target.clone() {
            Some(AimTarget::Block { x, y, z, id, .. }) if id == BlockId::Sleepnest as u8 => {
                gs.try_sleep(x, y, z);
            }
            Some(AimTarget::Block { x, y, z, id, .. }) if id == BlockId::Lootnest as u8 => {
                break_block(gs, world, x, y, z, false);
            }
            Some(AimTarget::Block { x, y, z, face, .. }) if slot.and_then(|s| s.id.def().tile).is_some() => {
                let tile = slot.unwrap().id.def().tile.unwrap();
                let px = x + face[0];
                let py = y + face[1];
                let pz = z + face[2];
                if try_place(gs, world, px, py, pz, tile) {
                    if let Some(s) = gs.player.inv[sel].as_mut() {
                        if s.n <= 1 { gs.player.inv[sel] = None; } else { s.n -= 1; }
                    }
                }
            }
            _ => {
                if slot.is_some() {
                    gs.use_selected_item(world);
                }
            }
        }
    }

    // Zunge (Q / Mittelklick)
    if !ui_block && (input.just_pressed(Key::Q) || input.mouse_mp) && gs.player.tongue.is_none() && gs.player.tongue_cd <= 0 {
        let d = cam_dir(gs.cam.yaw, gs.cam.pitch);
        gs.player.tongue = Some(TongueState {
            hx: gs.player.x, hy: gs.player.y + 0.45, hz: gs.player.z,
            dx: d.x, dy: d.y, dz: d.z,
            len: 0.0, out: true, grab_drop_id: None,
        });
        gs.player.tongue_cd = 30;
        gs.sfx(Sfx::Tongue);
    }
    tongue_update(gs, world);
    update_camera(gs, world);
}

fn try_cling(gs: &mut GameState, world: &World, mx: f32, mz: f32, want_w: bool, from_ground: bool) {
    let yy = (gs.player.y + 0.25).floor() as i32;
    let px = gs.player.x;
    let pz = gs.player.z;
    let hw = gs.player.hw;
    let dirs = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)];
    let mut best: Option<(i32, i32, i32, i32)> = None;
    let mut bd = 1e9f32;
    for (dx, dz) in dirs {
        let bx = px.floor() as i32 + dx;
        let bz = pz.floor() as i32 + dz;
        if !BLOCKS[world.get(bx, yy, bz) as usize].climb && !BLOCKS[world.get(bx, yy + 1, bz) as usize].climb {
            continue;
        }
        let face = if dx != 0 {
            if dx > 0 { bx as f32 - px } else { px - (bx as f32 + 1.0) }
        } else if dz > 0 {
            bz as f32 - pz
        } else {
            pz - (bz as f32 + 1.0)
        };
        if face > hw + 0.12 { continue; }
        let toward = mx * dx as f32 + mz * dz as f32;
        let f = gs.player.yaw.sin() * dx as f32 + gs.player.yaw.cos() * dz as f32;
        if !(toward > 0.3 || (want_w && f > 0.4) || (!from_ground && toward > 0.1)) { continue; }
        if face < bd {
            bd = face;
            best = Some((dx, dz, bx, bz));
        }
    }
    let Some((dx, dz, bx, bz)) = best else { return; };
    gs.player.cling = Some(ClingState { nx: -dx as f32, nz: -dz as f32, bx, bz });
    if dx != 0 {
        gs.player.x = if dx > 0 { bx as f32 - hw - 0.02 } else { bx as f32 + 1.0 + hw + 0.02 };
        gs.player.z = lerp(gs.player.z, bz as f32 + 0.5, 0.5);
    } else {
        gs.player.z = if dz > 0 { bz as f32 - hw - 0.02 } else { bz as f32 + 1.0 + hw + 0.02 };
        gs.player.x = lerp(gs.player.x, bx as f32 + 0.5, 0.5);
    }
    gs.player.vx = 0.0;
    gs.player.vz = 0.0;
    gs.player.vy = 0.0;
    gs.player.gliding = false;
    gs.stats.climbed += 1;
    gs.stats.climbed_once = 1;
}

pub fn peck_block(gs: &mut GameState, world: &mut World, x: i32, y: i32, z: i32, id: u8, face: [i32; 3]) {
    if id == BlockId::Water as u8 || id == 0 { return; }
    let bk = BEAKS[gs.player.beak];
    let def = &BLOCKS[id as usize];
    let fx = x as f32 + 0.5 + face[0] as f32 * 0.52;
    let fy = y as f32 + 0.5 + face[1] as f32 * 0.52;
    let fz = z as f32 + 0.5 + face[2] as f32 * 0.52;
    if def.tier > bk.tier {
        gs.sfx(Sfx::Clank);
        if gs.player.fail_t == 0 {
            gs.toast("Zu hart! Du brauchst einen besseren Schnabel.", Color::hex("#ff9c7a"));
            gs.player.fail_t = 90;
        }
        gs.burst(fx, fy, fz, Color::hex("#ffe9a0"), 4, 2.0, 5.0, 0.95, 0.03, true, 22);
        return;
    }
    let key = (x, y, z);
    let dmg = world.dmg.get(&key).copied().unwrap_or(0.0) + bk.pow;
    let is_wood = def.wood || def.climb;
    gs.sfx(if is_wood { Sfx::PeckWood } else if def.hard >= 5.0 { Sfx::Clank } else { Sfx::Dig });
    let col = def.map_col.unwrap_or(Color::hex("#8a7a6a"));
    gs.burst(fx, fy, fz, col, 4, 2.2, 8.0, 0.95, 0.06, false, 24);
    if dmg >= def.hard {
        world.dmg.remove(&key);
        break_block(gs, world, x, y, z, false);
    } else {
        world.dmg.insert(key, dmg);
    }
}

pub fn break_block(gs: &mut GameState, world: &mut World, x: i32, y: i32, z: i32, silent: bool) {
    let id = world.get(x, y, z);
    if id == 0 || id == BlockId::Water as u8 { return; }
    let def = &BLOCKS[id as usize];
    world.set(x, y, z, BlockId::Air);
    gs.map_dirty = true;
    gs.stats.broke += 1;
    if def.wood || def.climb { gs.stats.wood += 1; }
    if !silent {
        gs.sfx(if def.rt == RT_LEAF { Sfx::Leaves } else { Sfx::Break });
        let col = def.map_col.unwrap_or(Color::hex("#8a7a6a"));
        gs.burst(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5, col, 14, 3.5, 9.0, 0.94, 0.08, false, 36);
    }
    match def.drop {
        BlockDrop::LootNest => gs.loot_nest(x, y, z),
        BlockDrop::Item(item) => { gs.spawn_drop(item, 1, x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5); }
        BlockDrop::None => {
            if id == BlockId::Tallgrass as u8 && gs.rng.chance(0.08) {
                gs.spawn_drop(ItemId::Beere, 1, x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
            }
        }
    }
    let above = world.get(x, y + 1, z);
    if BLOCKS[above as usize].rt == RT_CROSS || above == BlockId::Torch as u8 {
        break_block(gs, world, x, y + 1, z, true);
    }
    if def.climb && world.solid_at(x, y - 1, z) && !BLOCKS[world.get(x, y - 1, z) as usize].climb {
        fell_tree(gs, world, x, y + 1, z);
    }
}

fn fell_tree(gs: &mut GameState, world: &mut World, x: i32, y: i32, z: i32) {
    let mut seen_w: HashSet<(i32, i32, i32)> = HashSet::new();
    let mut wood_cells: Vec<(i32, i32, i32)> = Vec::new();
    let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
    q.push_back((x, y, z));
    let n6 = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

    while let Some((cx, cy, cz)) = q.pop_front() {
        if wood_cells.len() >= 400 { break; }
        if !seen_w.insert((cx, cy, cz)) { continue; }
        if (cx - x).abs() > 7 || (cz - z).abs() > 7 || cy < y - 1 { continue; }
        if !World::inside(cx, cy, cz) { continue; }
        let id = world.get(cx, cy, cz);
        if id == BlockId::Lootnest as u8 {
            world.set_raw_quiet(cx, cy, cz, 0);
            gs.loot_nest(cx, cy, cz);
            continue;
        }
        if !BLOCKS[id as usize].climb { continue; }
        wood_cells.push((cx, cy, cz));
        for (dx, dy, dz) in n6 {
            q.push_back((cx + dx, cy + dy, cz + dz));
        }
        for dx in -1i32..=1 {
            for dz in -1i32..=1 {
                if dx != 0 || dz != 0 {
                    q.push_back((cx + dx, cy + 1, cz + dz));
                }
            }
        }
    }
    if wood_cells.is_empty() { return; }

    let mut seen_all = seen_w.clone();
    let mut lq: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
    for &(cx, cy, cz) in &wood_cells {
        world.set_raw_quiet(cx, cy, cz, 0);
        lq.push_back((cx, cy, cz, 0));
    }
    let wood = wood_cells.len() as u32;
    let mut leaves = 0u32;
    while let Some((cx, cy, cz, d)) = lq.pop_front() {
        if leaves >= 700 { break; }
        for (dx, dy, dz) in n6 {
            let nx = cx + dx;
            let ny = cy + dy;
            let nz = cz + dz;
            if !World::inside(nx, ny, nz) || !seen_all.insert((nx, ny, nz)) { continue; }
            let id = world.get(nx, ny, nz);
            if id == BlockId::Lootnest as u8 {
                world.set_raw_quiet(nx, ny, nz, 0);
                gs.loot_nest(nx, ny, nz);
                continue;
            }
            if BLOCKS[id as usize].rt != RT_LEAF || d >= 4 { continue; }
            world.set_raw_quiet(nx, ny, nz, 0);
            leaves += 1;
            if gs.rng.chance(0.06) {
                let c = BLOCKS[id as usize].map_col.unwrap_or(Color::hex("#3f8a2e"));
                gs.burst(nx as f32 + 0.5, ny as f32 + 0.5, nz as f32 + 0.5, c, 2, 1.5, 1.2, 0.95, 0.08, false, 80);
            }
            lq.push_back((nx, ny, nz, d + 1));
        }
    }

    world.relight(x, y + 6, z);
    for dy in (-1i32..26).step_by(8) {
        for dz in (-8i32..=8).step_by(8) {
            for dx in (-8i32..=8).step_by(8) {
                if World::inside(x + dx, y + dy, z + dz) {
                    world.mark_dirty_block(x + dx, y + dy, z + dz);
                }
            }
        }
    }
    world.version = world.version.wrapping_add(1);
    gs.map_dirty = true;
    gs.spawn_drop(ItemId::Holz, wood, x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
    if leaves > 4 {
        gs.spawn_drop(ItemId::Laub, (leaves / 12).max(1).min(24), x as f32 + 0.5, y as f32 + 1.5, z as f32 + 0.5);
    }
    if gs.rng.chance(0.3) {
        let h = gs.rng.irange(1, 2) as u32;
        gs.spawn_drop(ItemId::Harz, h, x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);
    }
    gs.sfx(Sfx::Break);
    gs.shake(0.3);
    gs.float_text(x as f32 + 0.5, y as f32 + 1.5, z as f32 + 0.5, format!("Baum gefällt! +{} Holz", wood), Color::hex("#ffe08a"));
    gs.stats.felled += 1;
}

pub fn try_place(gs: &mut GameState, world: &mut World, x: i32, y: i32, z: i32, tile: BlockId) -> bool {
    if !World::inside(x, y, z) { return false; }
    let cur = world.get(x, y, z);
    if cur != 0 && cur != BlockId::Water as u8 && cur != BlockId::Tallgrass as u8 { return false; }
    let def = tile.def();
    if def.solid {
        let p = &gs.player;
        if p.x + p.hw > x as f32 && p.x - p.hw < x as f32 + 1.0 && p.y + p.h > y as f32 && p.y < y as f32 + 1.0 && p.z + p.hw > z as f32 && p.z - p.hw < z as f32 + 1.0 {
            return false;
        }
    }
    if (def.rt == RT_CROSS || tile == BlockId::Torch) && !world.solid_at(x, y - 1, z) {
        return false;
    }
    let dist = Vec3::new(x as f32 + 0.5 - gs.player.x, y as f32 + 0.5 - gs.player.y, z as f32 + 0.5 - gs.player.z).length();
    if dist > REACH + 1.2 { return false; }
    world.set(x, y, z, tile);
    gs.map_dirty = true;
    gs.sfx(Sfx::Place);
    gs.stats.placed += 1;
    if tile == BlockId::Sleepnest {
        gs.player.spawn = [x, y + 1, z];
        gs.stats.nest = 1;
        gs.toast("Schlafhöhle gebaut: Hier wachst du künftig auf.", Color::hex("#ffe08a"));
    }
    let _ = box_hits;
    true
}

fn tongue_update(gs: &mut GameState, world: &World) {
    let Some(mut tg) = gs.player.tongue.take() else { return; };
    let hx = gs.player.x + gs.player.yaw.sin() * 0.3;
    let hy = gs.player.y + 0.45;
    let hz = gs.player.z + gs.player.yaw.cos() * 0.3;
    tg.hx = hx;
    tg.hy = hy;
    tg.hz = hz;

    if tg.out {
        tg.len += 0.75;
        let ex = hx + tg.dx * tg.len;
        let ey = hy + tg.dy * tg.len;
        let ez = hz + tg.dz * tg.len;
        // Drops greifen
        for d in &mut gs.drops {
            if !d.held && Vec3::new(d.x - ex, d.y - ey, d.z - ez).length() < 0.7 {
                d.held = true;
                tg.grab_drop_id = Some(d.uid);
                tg.out = false;
                break;
            }
        }
        // Gegner treffen
        if tg.grab_drop_id.is_none() {
            let mut hit_idx = None;
            for (i, e) in gs.enemies.iter().enumerate() {
                if Vec3::new(e.x - ex, e.y + e.h * 0.5 - ey, e.z - ez).length() < (e.hw + 0.2).max(0.5) {
                    hit_idx = Some(i);
                    break;
                }
            }
            if let Some(i) = hit_idx {
                let dmg = 6 + gs.player.beak as i32 * 3;
                crate::game::enemies::hit_enemy(gs, i, dmg, true);
                gs.stats.tongue += 1;
                tg.out = false;
            }
        }
        // Blöcke lecken
        let id = world.get(ex.floor() as i32, ey.floor() as i32, ez.floor() as i32);
        if tg.out && (BLOCKS[id as usize].solid || BLOCKS[id as usize].climb) {
            tg.out = false;
            let got = if id == BlockId::Rotwood as u8 && gs.rng.chance(0.45) {
                Some(ItemId::Larve)
            } else if matches!(BlockId::from_u8(id), BlockId::Trunk | BlockId::Birch | BlockId::Pine) && gs.rng.chance(0.22) {
                Some(ItemId::Harz)
            } else {
                None
            };
            if let Some(item) = got {
                gs.stats.tongue += 1;
                if item == ItemId::Larve { gs.stats.licked = 1; }
                let uid = gs.spawn_drop(item, 1, ex - tg.dx * 0.3, ey - tg.dy * 0.3, ez - tg.dz * 0.3);
                if let Some(d) = gs.drops.iter_mut().find(|d| d.uid == uid) {
                    d.held = true;
                }
                tg.grab_drop_id = Some(uid);
                gs.float_text(ex, ey + 0.3, ez, if item == ItemId::Larve { "Larve!" } else { "Harz!" }, Color::hex("#ffe08a"));
            }
        }
        if tg.len >= 6.0 { tg.out = false; }
        gs.player.tongue = Some(tg);
    } else {
        tg.len -= 0.9;
        let ex = hx + tg.dx * tg.len;
        let ey = hy + tg.dy * tg.len;
        let ez = hz + tg.dz * tg.len;
        if let Some(uid) = tg.grab_drop_id {
            if let Some(d) = gs.drops.iter_mut().find(|d| d.uid == uid) {
                d.x = ex;
                d.y = ey;
                d.z = ez;
            }
        }
        if tg.len <= 0.0 {
            if let Some(uid) = tg.grab_drop_id {
                if let Some(d) = gs.drops.iter_mut().find(|d| d.uid == uid) {
                    d.held = false;
                    d.x = gs.player.x;
                    d.y = gs.player.y + 0.3;
                    d.z = gs.player.z;
                    d.magnet = true;
                }
            }
        } else {
            gs.player.tongue = Some(tg);
        }
    }
}

pub fn hurt_player(gs: &mut GameState, dmg: i32, src_xz: Option<(f32, f32)>, cause: DeathCause) {
    if gs.debug_mode || gs.player.dead || gs.player.iframes > 0 || gs.sleep_t > 0 { return; }
    let def = ARMORS[gs.player.armor].def as f32;
    let final_dmg = ((dmg as f32) * (1.0 - def / (def + 25.0))).round().max(1.0) as i32;
    gs.player.hp -= final_dmg;
    gs.player.iframes = 45;
    gs.player.last_cause = cause;
    gs.float_text(gs.player.x, gs.player.y + 0.9, gs.player.z, format!("-{}", final_dmg), Color::hex("#ff6a5a"));
    gs.sfx(Sfx::Hurt);
    gs.shake(0.35);
    gs.flash = 0.35;
    if let Some((sx, sz)) = src_xz {
        let dx = gs.player.x - sx;
        let dz = gs.player.z - sz;
        let l = (dx * dx + dz * dz).sqrt().max(0.01);
        gs.player.vx = dx / l * 5.0;
        gs.player.vz = dz / l * 5.0;
        gs.player.vy = 3.5;
        gs.player.cling = None;
    }
    gs.burst(gs.player.x, gs.player.y + 0.3, gs.player.z, Color::hex("#d33a2c"), 8, 2.5, 9.0, 0.94, 0.06, false, 30);
    if gs.player.hp <= 0 {
        kill_player(gs);
    }
}

pub fn kill_player(gs: &mut GameState) {
    let msg = match &gs.player.last_cause {
        DeathCause::Fall => "Zu tief gestürzt. Flügel auf (Leertaste) bremst!".to_string(),
        DeathCause::Enemy(n) => format!("{} hat dich erwischt.", n),
        DeathCause::Boss(n) => format!("Besiegt von {}. Versuch es nochmal!", n),
        DeathCause::Proj => "Ein Geschoss hat dich erwischt.".to_string(),
    };
    gs.player.death_msg = msg;
    gs.player.hp = 0;
    gs.player.dead = true;
    gs.player.dead_t = 0;
    gs.player.cling = None;
    gs.player.tongue = None;
    gs.sfx(Sfx::Fail);
    gs.stats.deaths += 1;
    gs.burst(gs.player.x, gs.player.y + 0.3, gs.player.z, Color::hex("#1c1a22"), 20, 3.0, 8.0, 0.95, 0.07, false, 45);
    gs.burst(gs.player.x, gs.player.y + 0.3, gs.player.z, Color::hex("#f4f1e8"), 10, 3.0, 8.0, 0.95, 0.07, false, 45);
}

pub fn respawn(gs: &mut GameState, world: &World) {
    let mut s = gs.player.spawn;
    let valid_nest = world.get(s[0], s[1] - 1, s[2]) == BlockId::Sleepnest as u8
        && free_at(world, gs.player.hw, gs.player.h, s[0] as f32 + 0.5, s[1] as f32, s[2] as f32 + 0.5);
    if !valid_nest {
        s = [world.spawn[0], world.top_solid(world.spawn[0], world.spawn[2]) + 1, world.spawn[2]];
    }
    gs.player.x = s[0] as f32 + 0.5;
    gs.player.y = s[1] as f32 + 0.05;
    gs.player.z = s[2] as f32 + 0.5;
    gs.player.vx = 0.0;
    gs.player.vy = 0.0;
    gs.player.vz = 0.0;
    gs.player.hp = gs.player.maxhp;
    gs.player.sta = WINGS[gs.player.wings].sta;
    gs.player.dead = false;
    gs.player.iframes = 120;
    gs.title_card("Neuer Versuch", "Du wachst auf, etwas zerzaust.", Color::hex("#f3e3c3"));
}

pub fn emit_player_visual(
    gs: &mut GameState,
    world: &World,
    sun: &SunInfo,
    opaque: &mut Vec<BoxInstance>,
    trans: &mut Vec<BoxInstance>,
) {
    let p = &mut gs.player;
    if p.dead { return; }
    let visible = !(gs.cam.fp && p.cling.is_none()) && !(p.iframes > 0 && p.iframes < 44 && (p.iframes >> 2) % 2 == 0);
    if visible {
        let fade = if gs.cam.fp { 1.0 } else { ((gs.cam.cur_dist - 0.55) / 0.9).clamp(0.12, 1.0) };
        p.model.opacity = fade;
        let mut dy = p.yaw - p.visual_yaw;
        while dy > std::f32::consts::PI { dy -= std::f32::consts::TAU; }
        while dy < -std::f32::consts::PI { dy += std::f32::consts::TAU; }
        p.visual_yaw += dy * if p.cling.is_some() { 0.5 } else { 0.22 };

        let t = gs.frame as f32;
        let peck = if p.peck_t > 0 { ((p.peck_t as f32 / 6.0) * std::f32::consts::PI).sin() } else { 0.0 };

        // Pose zurücksetzen
        p.model.set_rot("body", 0.0, 0.0, 0.0);
        p.model.set_pos("body", 0.0, 0.18, 0.0);
        p.model.set_rot("head", 0.0, 0.0, 0.0);
        p.model.set_pos("head", 0.0, 0.26, 0.2);
        p.model.set_rot("tail", 0.25, 0.0, 0.0);
        p.model.set_rot("wingL", 0.0, 0.0, 0.0);
        p.model.set_rot("wingR", 0.0, 0.0, 0.0);
        p.model.set_rot("legL", 0.0, 0.0, 0.0);
        p.model.set_rot("legR", 0.0, 0.0, 0.0);

        if p.cling.is_some() {
            p.model.set_rot("body", -1.25, 0.0, 0.0);
            let climb = if p.vy.abs() > 0.1 { (t * 0.5).sin() } else { 0.0 };
            p.model.set_pos("body", 0.0, 0.24 + climb * 0.02, -0.02);
            p.model.set_rot("head", 1.15 - peck * 0.5, 0.0, 0.0);
            p.model.set_pos("head", 0.0, 0.26, 0.2 + peck * 0.06);
            p.model.set_rot("tail", 0.35, 0.0, 0.0);
            p.model.set_rot("legL", -1.3, 0.0, 0.0);
            p.model.set_rot("legR", -1.3, 0.0, 0.0);
            p.model.set_rot("wingL", 0.0, 0.0, 0.05);
            p.model.set_rot("wingR", 0.0, 0.0, -0.05);
        } else if p.flying || (!p.on_ground && !p.swim) {
            if p.gliding || p.flying {
                p.model.set_rot("wingL", 0.0, 0.15, -1.35);
                p.model.set_rot("wingR", 0.0, -0.15, 1.35);
                p.model.set_rot("body", 0.15, 0.0, 0.0);
            } else {
                let flap = if p.flap_t > 0 { ((14 - p.flap_t) as f32 / 14.0 * std::f32::consts::PI * 3.0).sin() } else { 0.0 };
                let a = 0.6 + flap * 0.9;
                p.model.set_rot("wingL", 0.0, 0.0, -a);
                p.model.set_rot("wingR", 0.0, 0.0, a);
                p.model.set_rot("body", -0.15 + (p.vy * 0.03).clamp(-0.3, 0.3), 0.0, 0.0);
            }
            p.model.set_rot("legL", 0.9, 0.0, 0.0);
            p.model.set_rot("legR", 0.9, 0.0, 0.0);
        } else {
            let hop = if p.hop_t > 0 && (p.vx * p.vx + p.vz * p.vz).sqrt() > 0.5 {
                (p.hop_t as f32 * 0.35).sin().abs()
            } else { 0.0 };
            p.model.set_pos("body", 0.0, 0.18 + hop * 0.08, 0.0);
            p.model.set_rot("head", -peck * 0.7 + (t * 0.05).sin() * 0.03, 0.0, 0.0);
            p.model.set_pos("head", 0.0, 0.26, 0.2 + peck * 0.08);
            if p.swim {
                let sw = (t * 0.3).sin() * 0.3;
                p.model.set_rot("wingL", 0.0, 0.0, -0.3 + sw);
                p.model.set_rot("wingR", 0.0, 0.0, 0.3 - sw);
            }
        }
        p.model.shade(world, sun, p.x, p.y + 0.3, p.z, 0.0);
        let root_m = Mat4::from_translation(Vec3::new(p.x, p.y, p.z)) * Mat4::from_euler(EulerRot::YXZ, p.visual_yaw, 0.0, 0.0);
        p.model.emit_instances(root_m, opaque, trans);
    }

    // Zunge zeichnen
    if let Some(tg) = &gs.player.tongue {
        if tg.len > 0.05 {
            let start = Vec3::new(tg.hx, tg.hy, tg.hz);
            let dir = Vec3::new(tg.dx, tg.dy, tg.dz).normalize();
            let mid = start + dir * (tg.len * 0.5);
            let rot = Mat4::look_to_rh(mid, dir, Vec3::Y).inverse();
            let m = Mat4::from_translation(mid)
                * Mat4::from_mat3(glam::Mat3::from_mat4(rot))
                * Mat4::from_scale(Vec3::new(0.035, 0.035, tg.len));
            let c = Color::hex("#ff8fa8").to_linear_vec3();
            opaque.push(BoxInstance::solid(m, [c.x, c.y, c.z], [0.0; 3], 1.0, 1.0));
        }
    }
}
