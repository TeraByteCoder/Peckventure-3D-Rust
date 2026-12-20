//! Alle 9 3D-Gegner, Trennungskraft, Projektile, Trommelschockwelle & Kleiber Kuno.

use crate::audio_game::Sfx;
use crate::data::items::BEAKS;
use crate::data::trades::KUNO_LINES;
use crate::data::enemies::EnemyAi;
use crate::data::EnemyKind;
use crate::engine::{Color, Input, Key};
use crate::game::physics::{free_at, move_entity, PhysBody};
use crate::game::{DeathCause, GameState, KunoNpc, Overlay, Projectile};
use crate::gfx::models::{build_enemy, build_kuno, BoxInstance, Model, SunInfo};
use crate::world::{World, SEA};
use glam::{EulerRot, Mat4, Vec3};

pub struct Enemy {
    pub kind: EnemyKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub hw: f32,
    pub h: f32,
    pub step_up: bool,
    pub on_ground: bool,
    pub hit_x: bool,
    pub hit_y: bool,
    pub hit_z: bool,
    pub yaw: f32,
    pub visual_yaw: f32,
    pub hp: i32,
    pub max_hp: i32,
    pub dmg: i32,
    pub spd: f32,
    pub t: u32,
    pub flash: i32,
    pub minion: bool,
    pub leap_cd: i32,
    pub model: Model,
}

pub fn new_kuno(world: &World) -> KunoNpc {
    let sx = world.spawn[0] - 4;
    let sz = world.spawn[2] + 3;
    let sy = world.top_solid(sx, sz) + 1;
    KunoNpc {
        x: sx as f32 + 0.5,
        y: sy as f32 + 0.05,
        z: sz as f32 + 0.5,
        yaw: 0.0,
        line_idx: 0,
        say_t: 0,
        say_text: KUNO_LINES[0],
        near: false,
        model: build_kuno(),
    }
}

pub fn update_kuno(gs: &mut GameState, _world: &World, input: &Input, ui_block: bool) {
    let dx = gs.player.x - gs.kuno.x;
    let dz = gs.player.z - gs.kuno.z;
    let dist = (dx * dx + dz * dz + (gs.player.y - gs.kuno.y).powi(2)).sqrt();
    gs.kuno.near = dist < 4.2 && !gs.player.dead;
    if gs.kuno.near {
        gs.kuno.yaw = dx.atan2(dz);
    }
    if gs.kuno.say_t > 0 {
        gs.kuno.say_t -= 1;
    }
    if gs.kuno.near && !ui_block && input.just_pressed(Key::E) {
        gs.overlay = Overlay::Shop;
        gs.kuno.say_text = KUNO_LINES[gs.kuno.line_idx % KUNO_LINES.len()];
        gs.kuno.line_idx = gs.kuno.line_idx.wrapping_add(1);
        gs.kuno.say_t = 220;
        gs.sfx(Sfx::Ui);
    } else if gs.kuno.near && gs.kuno.say_t == 0 && gs.frame % 360 == 0 {
        gs.kuno.say_text = KUNO_LINES[gs.kuno.line_idx % KUNO_LINES.len()];
        gs.kuno.line_idx = gs.kuno.line_idx.wrapping_add(1);
        gs.kuno.say_t = 180;
    }
}

pub fn spawn_enemy(gs: &mut GameState, kind: EnemyKind, x: f32, y: f32, z: f32, minion: bool) {
    let def = kind.def();
    gs.enemies.push(Enemy {
        kind, x, y, z,
        vx: 0.0, vy: 0.0, vz: 0.0,
        hw: def.hw, h: def.h,
        step_up: !def.fly,
        on_ground: false,
        hit_x: false, hit_y: false, hit_z: false,
        yaw: 0.0, visual_yaw: 0.0,
        hp: def.hp, max_hp: def.hp, dmg: def.dmg, spd: def.spd,
        t: gs.rng.usize(200) as u32,
        flash: 0,
        minion,
        leap_cd: 60,
        model: build_enemy(kind),
    });
}

pub fn spawn_proj(gs: &mut GameState, kind: &'static str, x: f32, y: f32, z: f32, vx: f32, vy: f32, vz: f32, dmg: i32, col: Color) {
    let l = col.to_linear_vec3();
    gs.projs.push(Projectile { kind, x, y, z, vx, vy, vz, dmg, col: [l.x, l.y, l.z], life: 240 });
}

pub fn hit_enemy(gs: &mut GameState, idx: usize, dmg: i32, from_tongue: bool) {
    let Some(e) = gs.enemies.get_mut(idx) else { return; };
    e.hp -= dmg;
    e.flash = 8;
    let dx = e.x - gs.player.x;
    let dz = e.z - gs.player.z;
    let l = (dx * dx + dz * dz).sqrt().max(0.01);
    e.vx = dx / l * 4.5;
    e.vz = dz / l * 4.5;
    e.vy = 3.2;
    let ex = e.x;
    let ey = e.y + e.h * 0.6;
    let ez = e.z;
    let blood = e.kind.def().blood;
    let dead = e.hp <= 0;
    let kind = e.kind;
    gs.float_text(ex, ey + 0.4, ez, format!("{}", dmg), if from_tongue { Color::hex("#ff9ad0") } else { Color::WHITE });
    gs.burst(ex, ey, ez, blood, 6, 2.5, 8.0, 0.94, 0.06, false, 28);
    gs.sfx(Sfx::Hit);
    if dead {
        kill_enemy(gs, idx, false);
        let _ = kind;
    }
}

pub fn kill_enemy(gs: &mut GameState, idx: usize, from_drum: bool) {
    if idx >= gs.enemies.len() { return; }
    let e = gs.enemies.swap_remove(idx);
    let def = e.kind.def();
    gs.kills += 1;
    if from_drum { gs.stats.drum_kills += 1; }
    if e.kind == EnemyKind::Goldbeetle {
        gs.stats.gold += 1;
        gs.toast("Goldkäfer erwischt!", Color::hex("#ffd76a"));
    }
    gs.burst(e.x, e.y + e.h * 0.5, e.z, def.blood, 14, 3.6, 8.0, 0.94, 0.07, false, 38);
    gs.sfx(Sfx::Kill);
    for dr in def.drops {
        if gs.rng.chance(dr.chance) {
            let n = gs.rng.irange(dr.min as i32, dr.max as i32) as u32;
            gs.spawn_drop(dr.item, n, e.x, e.y + 0.3, e.z);
        }
    }
}

pub fn drum_shock(gs: &mut GameState, _world: &World) {
    let r = 5.5f32;
    let dmg = 14 + BEAKS[gs.player.beak].dmg;
    gs.stats.drums += 1;
    gs.burst(gs.player.x, gs.player.y + 0.35, gs.player.z, Color::hex("#ffe08a"), 22, 6.0, 2.0, 0.92, 0.08, true, 30);
    gs.sfx(Sfx::Boom);
    let mut to_kill = Vec::new();
    for (i, e) in gs.enemies.iter_mut().enumerate() {
        let dx = e.x - gs.player.x;
        let dy = e.y - gs.player.y;
        let dz = e.z - gs.player.z;
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d <= r {
            e.hp -= dmg;
            e.flash = 10;
            let l = d.max(0.01);
            e.vx = dx / l * 8.0;
            e.vz = dz / l * 8.0;
            e.vy = 5.0;
            if e.hp <= 0 {
                to_kill.push(i);
            }
        }
    }
    to_kill.sort_unstable_by(|a, b| b.cmp(a));
    for i in to_kill {
        kill_enemy(gs, i, true);
    }
    if gs.boss.as_ref().map_or(false, |b| b.alive) {
        let [bx, by, bz] = gs.boss.as_ref().unwrap().center();
        if Vec3::new(bx - gs.player.x, by - gs.player.y, bz - gs.player.z).length() <= r + 1.5 {
            crate::game::bosses::hurt_boss(gs, dmg);
        }
    }
}

pub fn update_enemies(gs: &mut GameState, world: &World, dt: f32) {
    // Spawning
    if gs.enemies.len() < 22 && gs.frame % 90 == 0 && !gs.player.dead {
        try_spawn_random(gs, world);
    }

    let px = gs.player.x;
    let py = gs.player.y;
    let pz = gs.player.z;
    let mut hurts: Vec<(i32, f32, f32, &'static str)> = Vec::new();

    // Trennungskraft (damit Gegner sich nicht überlagern)
    let len = gs.enemies.len();
    for i in 0..len {
        for j in (i + 1)..len {
            let dx = gs.enemies[i].x - gs.enemies[j].x;
            let dz = gs.enemies[i].z - gs.enemies[j].z;
            let d2 = dx * dx + dz * dz;
            if d2 > 0.0001 && d2 < 0.75 {
                let d = d2.sqrt();
                let f = (0.86 - d) * 0.6 * dt * 10.0;
                let nx = dx / d * f;
                let nz = dz / d * f;
                gs.enemies[i].vx += nx;
                gs.enemies[i].vz += nz;
                gs.enemies[j].vx -= nx;
                gs.enemies[j].vz -= nz;
            }
        }
    }

    for i in (0..gs.enemies.len()).rev() {
        let dist = Vec3::new(gs.enemies[i].x - px, gs.enemies[i].y - py, gs.enemies[i].z - pz).length();
        if dist > 68.0 && !gs.enemies[i].minion {
            gs.enemies.swap_remove(i);
            continue;
        }
        let e = &mut gs.enemies[i];
        e.t = e.t.wrapping_add(1);
        if e.flash > 0 { e.flash -= 1; }
        if e.leap_cd > 0 { e.leap_cd -= 1; }

        let dx = px - e.x;
        let dy = py + 0.25 - (e.y + e.h * 0.5);
        let dz = pz - e.z;
        let dl = (dx * dx + dz * dz).sqrt().max(0.01);
        let def = e.kind.def();

        match def.ai {
            EnemyAi::Walk => {
                if dist < 16.0 && !gs.player.dead {
                    e.vx += (dx / dl * e.spd - e.vx) * 0.1;
                    e.vz += (dz / dl * e.spd - e.vz) * 0.1;
                    e.yaw = dx.atan2(dz);
                } else {
                    e.vx *= 0.92;
                    e.vz *= 0.92;
                }
                e.vy -= 21.0 * dt;
                if e.on_ground && (e.hit_x || e.hit_z) {
                    e.vy = 6.2;
                }
            }
            EnemyAi::Flee => {
                if dist < 14.0 && !gs.player.dead {
                    e.vx += (-dx / dl * e.spd - e.vx) * 0.15;
                    e.vz += (-dz / dl * e.spd - e.vz) * 0.15;
                    e.yaw = (-dx).atan2(-dz);
                } else {
                    let a = e.t as f32 * 0.02;
                    e.vx += (a.cos() * 1.1 - e.vx) * 0.08;
                    e.vz += (a.sin() * 1.1 - e.vz) * 0.08;
                }
                e.vy -= 21.0 * dt;
                if e.on_ground && (e.hit_x || e.hit_z) {
                    e.vy = 6.0;
                }
            }
            EnemyAi::Leap => {
                if dist < 18.0 && !gs.player.dead {
                    e.vx += (dx / dl * e.spd - e.vx) * 0.12;
                    e.vz += (dz / dl * e.spd - e.vz) * 0.12;
                    e.yaw = dx.atan2(dz);
                    if e.on_ground && dist < 5.5 && e.leap_cd <= 0 {
                        e.vy = 6.5;
                        e.vx = dx / dl * (e.spd * 1.7);
                        e.vz = dz / dl * (e.spd * 1.7);
                        e.leap_cd = 70;
                    }
                }
                e.vy -= 21.0 * dt;
                if e.on_ground && (e.hit_x || e.hit_z) {
                    e.vy = 6.5;
                }
            }
            EnemyAi::Fly | EnemyAi::Bat => {
                if dist < 24.0 && !gs.player.dead {
                    let hover = if def.ai == EnemyAi::Bat { (e.t as f32 * 0.08).sin() * 1.2 } else { 0.4 };
                    let target_vx = dx / dl * e.spd;
                    let target_vz = dz / dl * e.spd;
                    let target_vy = (dy + hover).clamp(-2.5, 2.5) * 1.4;
                    e.vx += (target_vx - e.vx) * 0.06;
                    e.vy += (target_vy - e.vy) * 0.08;
                    e.vz += (target_vz - e.vz) * 0.06;
                    e.yaw = e.vx.atan2(e.vz);
                } else {
                    e.vx *= 0.94;
                    e.vz *= 0.94;
                    e.vy = (e.t as f32 * 0.05).sin() * 0.6;
                }
            }
        }

        let mut body = PhysBody {
            x: &mut e.x, y: &mut e.y, z: &mut e.z,
            vx: &mut e.vx, vy: &mut e.vy, vz: &mut e.vz,
            hw: e.hw, h: e.h, step_up: e.step_up,
            on_ground: &mut e.on_ground,
            hit_x: &mut e.hit_x, hit_y: &mut e.hit_y, hit_z: &mut e.hit_z,
        };
        move_entity(world, &mut body, dt);

        if e.dmg > 0 && dist < e.hw + 0.48 && (py - e.y).abs() < e.h + 0.45 {
            hurts.push((e.dmg, e.x, e.z, def.name));
        }
    }

    for (dmg, sx, sz, name) in hurts {
        crate::game::player::hurt_player(gs, dmg, Some((sx, sz)), DeathCause::Enemy(name));
    }
}

fn try_spawn_random(gs: &mut GameState, world: &World) {
    let a = gs.rng.range(0.0, std::f32::consts::TAU);
    let rad = gs.rng.range(16.0, 34.0);
    let sx = (gs.player.x + a.cos() * rad).clamp(4.0, crate::world::WX as f32 - 5.0);
    let sz = (gs.player.z + a.sin() * rad).clamp(4.0, crate::world::WZ as f32 - 5.0);
    let surf = world.surface_y(sx.floor() as i32, sz.floor() as i32);
    let under = gs.player.y < surf as f32 - 6.0;
    let night = gs.is_night();

    let (kind, sy) = if under {
        let k = if gs.rng.chance(0.45) {
            EnemyKind::Spider
        } else if gs.rng.chance(0.75) {
            EnemyKind::Bat
        } else {
            EnemyKind::Goldbeetle
        };
        (k, gs.player.y + gs.rng.range(-2.0, 3.0))
    } else if night {
        let k = if gs.rng.chance(0.35) {
            EnemyKind::Marten
        } else if gs.rng.chance(0.7) {
            EnemyKind::Bat
        } else {
            EnemyKind::Beetle
        };
        (k, surf as f32 + if k.def().fly { 3.5 } else { 1.1 })
    } else {
        let r = gs.rng.next_f32();
        let k = if r < 0.35 {
            EnemyKind::Beetle
        } else if r < 0.58 {
            EnemyKind::Wasp
        } else if r < 0.78 {
            EnemyKind::Snake
        } else if r < 0.94 {
            EnemyKind::Hawklet
        } else {
            EnemyKind::Goldbeetle
        };
        (k, surf as f32 + if k.def().fly { 4.0 } else { 1.1 })
    };

    if sy <= SEA as f32 + 0.5 && !under { return; }
    let def = kind.def();
    if free_at(world, def.hw, def.h, sx, sy, sz) {
        spawn_enemy(gs, kind, sx, sy, sz, false);
    }
}

pub fn update_projs(gs: &mut GameState, world: &World, dt: f32) {
    let px = gs.player.x;
    let py = gs.player.y + 0.25;
    let pz = gs.player.z;
    let mut hit_dmg: Option<(i32, f32, f32)> = None;
    for p in &mut gs.projs {
        p.x += p.vx * dt;
        p.y += p.vy * dt;
        p.z += p.vz * dt;
        p.life -= 1;
        if world.solid_at(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) {
            p.life = 0;
            continue;
        }
        if Vec3::new(p.x - px, p.y - py, p.z - pz).length() < 0.65 {
            hit_dmg = Some((p.dmg, p.x, p.z));
            p.life = 0;
        }
    }
    gs.projs.retain(|p| p.life > 0);
    if let Some((dmg, sx, sz)) = hit_dmg {
        crate::game::player::hurt_player(gs, dmg, Some((sx, sz)), DeathCause::Proj);
    }
}

pub fn emit_enemies_and_npc(
    gs: &mut GameState,
    world: &World,
    sun: &SunInfo,
    opaque: &mut Vec<BoxInstance>,
    trans: &mut Vec<BoxInstance>,
) {
    // Kuno NPC
    gs.kuno.model.shade(world, sun, gs.kuno.x, gs.kuno.y + 0.25, gs.kuno.z, 0.0);
    gs.kuno.model.set_rot("head", (gs.frame as f32 * 0.04).sin() * 0.08, 0.0, 0.0);
    let km = Mat4::from_translation(Vec3::new(gs.kuno.x, gs.kuno.y, gs.kuno.z)) * Mat4::from_euler(EulerRot::YXZ, gs.kuno.yaw, 0.0, 0.0);
    gs.kuno.model.emit_instances(km, opaque, trans);

    // Gegner
    for e in &mut gs.enemies {
        let mut dy = e.yaw - e.visual_yaw;
        while dy > std::f32::consts::PI { dy -= std::f32::consts::TAU; }
        while dy < -std::f32::consts::PI { dy += std::f32::consts::TAU; }
        e.visual_yaw += dy * 0.18;
        let t = e.t as f32;
        match e.kind {
            EnemyKind::Wasp | EnemyKind::Bat | EnemyKind::Hawklet => {
                let fa = (t * if e.kind == EnemyKind::Wasp { 0.9 } else { 0.35 }).sin() * 0.7;
                e.model.set_rot("wingL", 0.0, 0.0, fa);
                e.model.set_rot("wingR", 0.0, 0.0, -fa);
            }
            EnemyKind::Snake => {
                const SEGS: [&str; 6] = ["seg0", "seg1", "seg2", "seg3", "seg4", "seg5"];
                for (i, n) in SEGS.iter().enumerate() {
                    e.model.set_pos(n, (t * 0.22 + i as f32 * 0.9).sin() * 0.06, 0.07, 0.3 - i as f32 * 0.16);
                }
            }
            _ => {}
        }
        e.model.shade(world, sun, e.x, e.y + 0.25, e.z, if e.flash > 0 { 0.85 } else { 0.0 });
        let em = Mat4::from_translation(Vec3::new(e.x, e.y, e.z)) * Mat4::from_euler(EulerRot::YXZ, e.visual_yaw, 0.0, 0.0);
        e.model.emit_instances(em, opaque, trans);
    }

    // Projektile
    for p in &gs.projs {
        let s = if p.kind == "wind" { Vec3::new(0.42, 0.12, 0.65) } else { Vec3::new(0.14, 0.06, 0.48) };
        let yaw = p.vx.atan2(p.vz);
        let m = Mat4::from_translation(Vec3::new(p.x, p.y, p.z))
            * Mat4::from_euler(EulerRot::YXZ, yaw, 0.0, 0.0)
            * Mat4::from_scale(s);
        opaque.push(BoxInstance::solid(m, p.col, [p.col[0] * 1.4, p.col[1] * 1.4, p.col[2] * 1.4], 1.0, 1.0));
    }
}
