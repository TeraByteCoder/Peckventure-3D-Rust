//! Alle 4 3D-Bosse (Borkenkäfer-Königin, Nachtschwinge, Erdwurm-Koloss, Habichtkönig).

use crate::audio_game::Sfx;
use crate::data::blocks::{BlockId, BLOCKS};
use crate::data::{BossKind, EnemyKind};
use crate::engine::Color;
use crate::game::physics::{free_at, move_entity, PhysBody};
use crate::game::{DeathCause, DelayedAction, DelayedEvent, GameState};
use crate::gfx::models::{build_boss, BoxInstance, Model, SunInfo};
use crate::world::{World, WX, WY, WZ};
use glam::{EulerRot, Mat4, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BossState { Walk, Charge, Circle, Dive, Burrow, Lunge, Flee }

pub struct Boss {
    pub kind: BossKind,
    pub alive: bool,
    state: BossState,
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
    pub t: u32,
    pub st: u32,
    pub flash: i32,
    pub phase2: bool,
    cdx: f32,
    cdz: f32,
    pub segs: Vec<[f32; 3]>,
    dir: Vec3,
    pub model: Model,
}

impl Boss {
    pub fn center(&self) -> [f32; 3] {
        if self.kind == BossKind::Worm {
            self.segs[0]
        } else if self.kind == BossKind::Queen {
            [self.x, self.y + 0.9, self.z]
        } else {
            [self.x, self.y + 1.0, self.z]
        }
    }

    pub fn hitboxes(&self) -> Vec<[f32; 4]> {
        if self.kind == BossKind::Worm {
            self.segs.iter().take(8).enumerate().map(|(i, s)| [s[0], s[1], s[2], if i == 0 { 1.0 } else { 0.85 }]).collect()
        } else {
            let c = self.center();
            match self.kind {
                BossKind::Queen => vec![[c[0], c[1], c[2], 1.4]],
                BossKind::Owl => vec![[c[0], c[1] + 0.4, c[2], 1.3]],
                _ => vec![[c[0], c[1], c[2], 1.5]],
            }
        }
    }
}

pub fn try_summon(gs: &mut GameState, world: &World, kind: BossKind) -> bool {
    if gs.boss.is_some() {
        gs.toast("Ein Boss ist bereits erwacht!", Color::hex("#ffb070"));
        return false;
    }
    let depth = world.surface_y(gs.player.x.floor() as i32, gs.player.z.floor() as i32) as f32 - gs.player.y;
    let night = gs.is_night();
    match kind {
        BossKind::Queen if depth > 12.0 => {
            gs.toast("Die Königin kommt nur an die Oberfläche.", Color::hex("#ffb070"));
            return false;
        }
        BossKind::Owl if !night => {
            gs.toast("Nachtschwinge erscheint nur bei Nacht.", Color::hex("#ffb070"));
            return false;
        }
        BossKind::Worm if gs.player.y > 26.0 => {
            gs.toast("Der Koloss lauert tief unter der Erde (unter Höhe 26)!", Color::hex("#ffb070"));
            return false;
        }
        BossKind::Hawk if night || depth > 6.0 => {
            gs.toast("Der Habichtkönig erscheint nur am Taghimmel.", Color::hex("#ffb070"));
            return false;
        }
        _ => {}
    }

    let def = kind.def();
    let a = gs.rng.range(0.0, std::f32::consts::TAU);
    let mut b = Boss {
        kind,
        alive: true,
        state: BossState::Walk,
        x: gs.player.x,
        y: gs.player.y,
        z: gs.player.z,
        vx: 0.0, vy: 0.0, vz: 0.0,
        hw: 1.0, h: 1.6,
        step_up: true,
        on_ground: false,
        hit_x: false, hit_y: false, hit_z: false,
        yaw: 0.0, visual_yaw: 0.0,
        hp: def.hp, max_hp: def.hp, dmg: def.dmg,
        t: 0, st: 0, flash: 0, phase2: false,
        cdx: 0.0, cdz: 0.0,
        segs: Vec::new(),
        dir: Vec3::Y,
        model: build_boss(kind),
    };

    match kind {
        BossKind::Queen => {
            b.x = gs.player.x + a.cos() * 14.0;
            b.z = gs.player.z + a.sin() * 14.0;
            b.y = world.surface_y(b.x.floor() as i32, b.z.floor() as i32) as f32 + 1.0;
            for _ in 0..30 {
                if free_at(world, b.hw, b.h, b.x, b.y, b.z) { break; }
                b.y += 1.0;
            }
            b.state = BossState::Walk;
        }
        BossKind::Owl => {
            b.x = gs.player.x + a.cos() * 20.0;
            b.z = gs.player.z + a.sin() * 20.0;
            b.y = gs.player.y + 14.0;
            b.state = BossState::Circle;
        }
        BossKind::Worm => {
            b.x = gs.player.x + a.cos() * 10.0;
            b.y = gs.player.y - 6.0;
            b.z = gs.player.z + a.sin() * 10.0;
            b.segs = (0..14).map(|i| [b.x, b.y - i as f32, b.z]).collect();
            b.state = BossState::Burrow;
        }
        BossKind::Hawk => {
            b.x = gs.player.x + a.cos() * 30.0;
            b.z = gs.player.z + a.sin() * 30.0;
            b.y = gs.player.y + 22.0;
            b.state = BossState::Circle;
        }
    }

    gs.boss = Some(b);
    gs.title_card(def.name, def.sub, Color::hex("#ff8a5a"));
    gs.sfx(match kind { BossKind::Owl => Sfx::Hoot, BossKind::Hawk => Sfx::Screech, _ => Sfx::Roar });
    gs.shake(0.6);
    true
}

pub fn hurt_boss(gs: &mut GameState, dmg: i32) {
    let Some(b) = gs.boss.as_mut() else { return; };
    if !b.alive || b.state == BossState::Flee { return; }
    let mult = if b.kind == BossKind::Worm && b.state == BossState::Burrow { 0.5 } else { 1.0 };
    let fd = (dmg as f32 * mult).round() as i32;
    b.hp -= fd;
    b.flash = 6;
    let c = b.center();
    let hit_col = b.kind.def().hit_col;
    let kind = b.kind;
    let entered_p2 = !b.phase2 && b.hp < b.max_hp / 2;
    if entered_p2 { b.phase2 = true; }
    let dead = b.hp <= 0;

    gs.float_text(c[0], c[1] + 1.5, c[2], format!("{}", fd), Color::WHITE);
    gs.burst(c[0], c[1], c[2], hit_col, 6, 3.0, 8.0, 0.94, 0.08, false, 28);
    gs.sfx(Sfx::Hit);
    if entered_p2 {
        gs.sfx(Sfx::Roar);
        gs.shake(0.5);
        gs.toast(format!("{} wird wütend!", kind.def().name), Color::hex("#ff8a5a"));
    }
    if dead {
        defeat_boss(gs);
    }
}

fn defeat_boss(gs: &mut GameState) {
    let Some(b) = gs.boss.take() else { return; };
    let c = b.center();
    let def = b.kind.def();
    gs.bosses[b.kind as usize] = true;
    gs.stats.boss_kills += 1;
    gs.shake(1.0);
    gs.sfx(Sfx::Lvl);
    for i in 0..5 {
        gs.delayed.push(DelayedEvent {
            ticks_left: i * 10,
            action: DelayedAction::BossDefeatBurst { x: c[0], y: c[1], z: c[2] },
        });
    }
    for &(item, n) in def.loot {
        gs.spawn_drop(item, n, c[0], c[1] + 0.5, c[2]);
    }
    gs.enemies.retain(|e| !e.minion);
    gs.title_card(def.name, "BESIEGT!", Color::hex("#ffe08a"));
    if b.kind == BossKind::Hawk {
        gs.won = true;
        gs.delayed.push(DelayedEvent {
            ticks_left: 144,
            action: DelayedAction::ShowVictory,
        });
    }
}

pub fn update_boss(gs: &mut GameState, world: &mut World, dt: f32) {
    if gs.boss.is_none() { return; }
    let px = gs.player.x;
    let py = gs.player.y;
    let pz = gs.player.z;
    let p_dead = gs.player.dead;
    let is_night = gs.is_night();

    let mut flee_msg: Option<&'static str> = None;
    let mut hurt_p: Option<(i32, f32, f32, &'static str)> = None;
    let mut spawn_minions = false;
    let mut spawn_proj_list: Vec<(&'static str, f32, f32, f32, f32, f32, f32, i32, Color)> = Vec::new();
    let mut play_sfx: Vec<Sfx> = Vec::new();
    let mut do_shake = 0.0f32;
    let mut worm_ate = false;
    let mut remove = false;
    let minion_count = gs.enemies.iter().filter(|e| e.minion).count();

    {
        let b = gs.boss.as_mut().unwrap();
        b.t = b.t.wrapping_add(1);
        b.st = b.st.wrapping_add(1);
        if b.flash > 0 { b.flash -= 1; }
        let c = b.center();
        let dx = px - c[0];
        let dz = pz - c[2];
        let dl = (dx * dx + dz * dz).sqrt().max(0.01);
        let dist = (dx * dx + (py - c[1]).powi(2) + dz * dz).sqrt();

        if b.state != BossState::Flee && (p_dead || dist > 80.0) {
            b.state = BossState::Flee;
            b.st = 0;
            flee_msg = Some("Der Boss zieht sich zurück...");
        }
        if b.kind == BossKind::Owl && b.state != BossState::Flee && !is_night {
            b.state = BossState::Flee;
            b.st = 0;
            flee_msg = Some("Nachtschwinge flieht vor dem Morgenlicht.");
        }

        let sp = if b.phase2 { 1.35 } else { 1.0 };
        if b.state == BossState::Flee {
            b.y += 0.15;
            if b.kind == BossKind::Worm {
                for s in &mut b.segs { s[1] -= 0.2; }
            }
            if b.st > 120 { remove = true; }
        } else {
            match b.kind {
                BossKind::Queen => {
                    if b.state == BossState::Walk {
                        b.vx = dx / dl * 2.0 * sp;
                        b.vz = dz / dl * 2.0 * sp;
                        b.yaw = dx.atan2(dz);
                        if b.st > 160 && dist < 16.0 {
                            b.state = BossState::Charge;
                            b.st = 0;
                            b.cdx = dx / dl;
                            b.cdz = dz / dl;
                            play_sfx.push(Sfx::Roar);
                        }
                        if b.t % (360.0 / sp) as u32 == 0 && minion_count < 6 {
                            spawn_minions = true;
                        }
                    } else if b.state == BossState::Charge {
                        if b.st < 30 {
                            b.vx = 0.0; b.vz = 0.0;
                        } else {
                            b.vx = b.cdx * 9.0 * sp;
                            b.vz = b.cdz * 9.0 * sp;
                            b.yaw = b.cdx.atan2(b.cdz);
                            if b.st % 6 == 0 { play_sfx.push(Sfx::Dig); }
                        }
                        if b.st > 75 || ((b.hit_x || b.hit_z) && b.st > 32) {
                            let hit_wall = b.hit_x || b.hit_z;
                            b.state = BossState::Walk;
                            b.st = 0;
                            if hit_wall { do_shake = 0.5; play_sfx.push(Sfx::Boom); }
                        }
                    }
                    b.vy -= 21.0 * dt;
                    if b.on_ground && (b.hit_x || b.hit_z) && b.state == BossState::Walk { b.vy = 7.0; }
                    let mut body = PhysBody {
                        x: &mut b.x, y: &mut b.y, z: &mut b.z,
                        vx: &mut b.vx, vy: &mut b.vy, vz: &mut b.vz,
                        hw: b.hw, h: b.h, step_up: b.step_up,
                        on_ground: &mut b.on_ground,
                        hit_x: &mut b.hit_x, hit_y: &mut b.hit_y, hit_z: &mut b.hit_z,
                    };
                    move_entity(world, &mut body, dt);
                    if dist < 2.2 && (py - b.y).abs() < 1.8 {
                        let mult = if b.state == BossState::Charge { 1.4 } else { 1.0 };
                        hurt_p = Some(((b.dmg as f32 * mult) as i32, b.x, b.z, b.kind.def().name));
                    }
                }
                BossKind::Owl | BossKind::Hawk => {
                    let hawk = b.kind == BossKind::Hawk;
                    if b.state == BossState::Circle {
                        let a = b.t as f32 * if hawk { 0.016 } else { 0.012 } * sp;
                        let r = if hawk { 14.0 } else { 10.0 };
                        let tx = px + a.cos() * r;
                        let tz = pz + a.sin() * r;
                        let ty = py + if hawk { 9.0 } else { 6.0 } + (b.t as f32 * 0.03).sin() * 1.5;
                        b.vx += ((tx - b.x) * 0.8 - b.vx) * 0.05;
                        b.vy += ((ty - b.y) * 0.8 - b.vy) * 0.05;
                        b.vz += ((tz - b.z) * 0.8 - b.vz) * 0.05;
                        b.yaw = b.vx.atan2(b.vz);
                        let rate = ((if hawk { 70.0 } else { 95.0 }) / sp).round() as u32;
                        if b.st % rate == rate - 1 {
                            let n = if hawk { if b.phase2 { 5 } else { 3 } } else if b.phase2 { 4 } else { 3 };
                            for i in 0..n {
                                let ox = (i as f32 - (n as f32 - 1.0) * 0.5) * 0.25;
                                let dir = Vec3::new(px - b.x + ox * 4.0, py + 0.3 - (b.y + 1.0), pz - b.z).normalize_or_zero();
                                let v = if hawk { 11.0 } else { 9.0 };
                                spawn_proj_list.push((
                                    if hawk { "wind" } else { "feather" },
                                    b.x, b.y + 1.0, b.z,
                                    dir.x * v, dir.y * v, dir.z * v,
                                    if hawk { 16 } else { 14 },
                                    if hawk { Color::hex("#d8e8ff") } else { Color::hex("#c9b08a") },
                                ));
                            }
                            play_sfx.push(if hawk { Sfx::Shot } else { Sfx::Hoot });
                        }
                        if b.st > ((if hawk { 320.0 } else { 400.0 }) / sp) as u32 {
                            b.state = BossState::Dive;
                            b.st = 0;
                            play_sfx.push(Sfx::Screech);
                        }
                    } else if b.state == BossState::Dive {
                        if b.st < 25 {
                            b.vx *= 0.9; b.vy = 1.5; b.vz *= 0.9;
                        } else if b.st == 25 {
                            let dir = Vec3::new(px - b.x, py + 0.3 - b.y - 1.0, pz - b.z).normalize_or_zero();
                            let v = if hawk { 20.0 } else { 15.0 } * sp;
                            b.vx = dir.x * v; b.vy = dir.y * v; b.vz = dir.z * v;
                        }
                        b.yaw = b.vx.atan2(b.vz);
                        if b.st > 70 || b.y < world.top_solid(b.x.floor() as i32, b.z.floor() as i32) as f32 + 1.2 {
                            b.state = BossState::Circle;
                            b.st = 0;
                            b.vy = 6.0;
                        }
                    }
                    b.x += b.vx * dt;
                    b.y += b.vy * dt;
                    b.z += b.vz * dt;
                    let g = world.top_solid(b.x.floor() as i32, b.z.floor() as i32) as f32 + 1.0;
                    if b.y < g { b.y = g; b.vy = b.vy.abs() * 0.3; }
                    if dist < 2.3 {
                        hurt_p = Some((b.dmg, b.x, b.z, b.kind.def().name));
                    }
                }
                BossKind::Worm => {
                    let head = b.segs[0];
                    let to_p = Vec3::new(px - head[0], py + 0.3 - head[1], pz - head[2]).normalize_or_zero();
                    let want = if b.state == BossState::Burrow {
                        if b.st > (200.0 / sp) as u32 {
                            b.state = BossState::Lunge;
                            b.st = 0;
                            play_sfx.push(Sfx::Roar);
                            do_shake = 0.6;
                        }
                        Vec3::new((b.t as f32 * 0.03).cos(), (py - 5.0 - head[1]) * 0.2, (b.t as f32 * 0.03).sin()).normalize_or_zero()
                    } else {
                        if b.st > 90 {
                            b.state = BossState::Burrow;
                            b.st = 0;
                        }
                        to_p
                    };
                    let turn = if b.state == BossState::Lunge { 0.08 } else { 0.05 };
                    b.dir = b.dir.lerp(want, turn).normalize_or_zero();
                    let v = if b.state == BossState::Lunge { 0.22 } else { 0.12 } * sp;
                    b.segs[0][0] = (b.segs[0][0] + b.dir.x * v).clamp(2.0, WX as f32 - 3.0);
                    b.segs[0][1] = (b.segs[0][1] + b.dir.y * v).clamp(2.0, WY as f32 - 4.0);
                    b.segs[0][2] = (b.segs[0][2] + b.dir.z * v).clamp(2.0, WZ as f32 - 3.0);
                    if b.t % 3 == 0 {
                        let hx = b.segs[0][0].floor() as i32;
                        let hy = b.segs[0][1].floor() as i32;
                        let hz = b.segs[0][2].floor() as i32;
                        let mut ate = 0;
                        for oy in -1i32..=1 {
                            for oz in -1i32..=1 {
                                for ox in -1i32..=1 {
                                    let nx = hx + ox;
                                    let ny = hy + oy;
                                    let nz = hz + oz;
                                    if !World::inside(nx, ny, nz) { continue; }
                                    let id = world.get(nx, ny, nz);
                                    if id != 0 && id != BlockId::Bedrock as u8 && (BLOCKS[id as usize].solid || id == BlockId::Water as u8) {
                                        world.b[World::idx(nx as usize, ny as usize, nz as usize)] = 0;
                                        world.mark_dirty_block(nx, ny, nz);
                                        ate += 1;
                                    }
                                }
                            }
                        }
                        if ate > 0 {
                            world.relight(hx, hy, hz);
                            world.version = world.version.wrapping_add(1);
                            worm_ate = true;
                            if b.t % 9 == 0 { play_sfx.push(Sfx::Dig); }
                        }
                    }
                    for i in 1..b.segs.len() {
                        let a = b.segs[i - 1];
                        let cur = b.segs[i];
                        let dvec = Vec3::new(a[0] - cur[0], a[1] - cur[1], a[2] - cur[2]);
                        let d = dvec.length();
                        if d > 1.0 {
                            let p = Vec3::from_array(a) - (dvec / d);
                            b.segs[i] = p.to_array();
                        }
                    }
                    b.x = b.segs[0][0];
                    b.y = b.segs[0][1];
                    b.z = b.segs[0][2];
                    for s in b.segs.iter().take(6) {
                        if Vec3::new(px - s[0], py + 0.25 - s[1], pz - s[2]).length() < 1.2 {
                            hurt_p = Some((b.dmg, s[0], s[2], b.kind.def().name));
                            break;
                        }
                    }
                }
            }
        }
    }

    if let Some(m) = flee_msg { gs.toast(m, Color::hex("#c9b8a0")); }
    for s in play_sfx { gs.sfx(s); }
    if do_shake > 0.0 { gs.shake(do_shake); }
    if worm_ate {
        let [wx, wy, wz] = gs.boss.as_ref().unwrap().center();
        gs.burst(wx, wy, wz, Color::hex("#7a4f30"), 3, 3.0, 8.0, 0.94, 0.09, false, 30);
    }
    if spawn_minions {
        let (bx, by, bz, p2) = {
            let b = gs.boss.as_ref().unwrap();
            (b.x, b.y, b.z, b.phase2)
        };
        for _ in 0..(if p2 { 3 } else { 2 }) {
            let ox = gs.rng.range(-1.0, 1.0);
            let oz = gs.rng.range(-1.0, 1.0);
            crate::game::enemies::spawn_enemy(gs, EnemyKind::Minibeetle, bx + ox, by + 0.5, bz + oz, true);
        }
        gs.float_text(bx, by + 2.5, bz, "Brut!", Color::hex("#ffb070"));
    }
    for (kind, x, y, z, vx, vy, vz, dmg, col) in spawn_proj_list {
        crate::game::enemies::spawn_proj(gs, kind, x, y, z, vx, vy, vz, dmg, col);
    }
    if let Some((dmg, sx, sz, name)) = hurt_p {
        crate::game::player::hurt_player(gs, dmg, Some((sx, sz)), DeathCause::Boss(name));
    }
    if remove {
        gs.boss = None;
    }
}

pub fn emit_boss(
    gs: &mut GameState,
    world: &World,
    sun: &SunInfo,
    opaque: &mut Vec<BoxInstance>,
    trans: &mut Vec<BoxInstance>,
) {
    let Some(b) = gs.boss.as_mut() else { return; };
    let c = b.center();
    let flash = if b.flash > 0 { 0.7 } else if b.phase2 { 0.08 + (b.t as f32 * 0.2).sin() * 0.05 } else { 0.0 };
    b.model.shade(world, sun, c[0], c[1] + 1.0, c[2], flash);
    if b.kind == BossKind::Worm {
        const SEGS: [&str; 14] = [
            "seg0", "seg1", "seg2", "seg3", "seg4", "seg5", "seg6",
            "seg7", "seg8", "seg9", "seg10", "seg11", "seg12", "seg13",
        ];
        for (i, n) in SEGS.iter().enumerate() {
            let s = b.segs[i];
            b.model.set_pos(n, s[0] - b.segs[0][0], s[1] - b.segs[0][1], s[2] - b.segs[0][2]);
        }
        let m = Mat4::from_translation(Vec3::from_array(b.segs[0]));
        b.model.emit_instances(m, opaque, trans);
    } else {
        let mut dy = b.yaw - b.visual_yaw;
        while dy > std::f32::consts::PI { dy -= std::f32::consts::TAU; }
        while dy < -std::f32::consts::PI { dy += std::f32::consts::TAU; }
        b.visual_yaw += dy * 0.12;
        if b.kind == BossKind::Owl || b.kind == BossKind::Hawk {
            let fa = if b.state == BossState::Dive && b.st > 25 { 0.2 } else { (b.t as f32 * if b.kind == BossKind::Hawk { 0.18 } else { 0.14 }).sin() * 0.7 };
            b.model.set_rot("wingL", 0.0, 0.0, fa);
            b.model.set_rot("wingR", 0.0, 0.0, -fa);
            b.model.set_rot("body", if b.state == BossState::Dive && b.st > 25 { 0.6 } else { 0.0 }, 0.0, 0.0);
        } else if b.kind == BossKind::Queen {
            let walk = (b.vx * b.vx + b.vz * b.vz).sqrt() > 0.3;
            const LEGS: [&str; 6] = ["leg0L", "leg0R", "leg1L", "leg1R", "leg2L", "leg2R"];
            for (idx, n) in LEGS.iter().enumerate() {
                let rx = if walk { (b.t as f32 * 0.4 + (idx / 2) as f32 * 2.0).sin() * 0.4 } else { 0.0 };
                let rz = if idx % 2 == 0 { 0.5 } else { -0.5 };
                b.model.set_rot(n, rx, 0.0, rz);
            }
        }
        let m = Mat4::from_translation(Vec3::new(b.x, b.y, b.z)) * Mat4::from_euler(EulerRot::YXZ, b.visual_yaw, 0.0, 0.0);
        b.model.emit_instances(m, opaque, trans);
    }
}
