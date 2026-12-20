//! Zentraler Spielzustand, Inventar, Crafting, Handel, Partikel & Einstellungen.

pub mod bosses;
pub mod enemies;
pub mod physics;
pub mod player;
pub mod weather;

use crate::audio_game::Sfx;
use crate::data::achievements::ACHIEVEMENTS;
use crate::data::items::{ItemId, RecipeOutput, UpgradeKind, ARMORS, BEAKS, ITEMS, RECIPES, WINGS};
use crate::data::quests::QUESTS;
use crate::data::trades::{KUNO_LINES, TRADES};
use crate::engine::{Color, Rng};
use crate::gfx::models::{BoxInstance, Model};
use crate::world::World;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const INV_SIZE: usize = 40;
pub const MAX_PARTICLES: usize = 1600;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Loading,
    Menu,
    Play,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Inv,
    Shop,
    Map,
    Pause,
    Opts,
    Ctrl,
    Ach,
    Win,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Slot {
    pub id: ItemId,
    pub n: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stats {
    pub broke: u32,
    pub wood: u32,
    pub felled: u32,
    pub placed: u32,
    pub climbed: u32,
    pub climbed_once: u32,
    pub flaps: u32,
    pub tongue: u32,
    pub licked: u32,
    pub drums: u32,
    pub drum_kills: u32,
    pub nest: u32,
    pub nests: u32,
    pub traded: u32,
    pub deep: u32,
    pub deep10: u32,
    pub days: u32,
    pub slept: u32,
    pub gold: u32,
    pub deaths: u32,
    pub boss_kills: u32,
    pub glide_max: u32,
    #[serde(default)]
    pub crafted: Vec<String>,
}

impl Stats {
    pub fn has_crafted(&self, key: &str) -> bool {
        self.crafted.iter().any(|k| k == key)
    }
    pub fn mark_crafted(&mut self, key: &str) {
        if !self.has_crafted(key) {
            self.crafted.push(key.to_string());
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameSettings {
    pub music: f32,
    pub sfx: f32,
    pub sens: f32,
    pub fov: f32,
    pub rd: f32,
    pub res: f32,
    pub bloom: bool,
    pub shadows: bool,
    pub auto_res: bool,
    pub show_fps: bool,
    pub shake: bool,
    pub inv_y: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            music: 0.45,
            sfx: 0.70,
            sens: 1.0,
            fov: 72.0,
            rd: 96.0,
            res: 1.0,
            bloom: true,
            shadows: true,
            auto_res: true,
            show_fps: false,
            shake: true,
            inv_y: false,
        }
    }
}

impl GameSettings {
    pub fn apply_preset(&mut self, preset: u8) {
        match preset {
            0 => { self.rd = 64.0; self.res = 0.75; self.bloom = false; self.shadows = false; }
            1 => { self.rd = 96.0; self.res = 1.0; self.bloom = true; self.shadows = false; }
            _ => { self.rd = 160.0; self.res = 1.0; self.bloom = true; self.shadows = true; }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CamState {
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub cur_dist: f32,
    pub fp: bool,
    pub cx: f32,
    pub cy: f32,
    pub cz: f32,
}

impl Default for CamState {
    fn default() -> Self {
        Self { yaw: 0.0, pitch: -0.25, dist: 3.4, cur_dist: 3.4, fp: false, cx: 0.0, cy: 0.0, cz: 0.0 }
    }
}

#[derive(Clone, Debug)]
pub struct ClingState {
    pub nx: f32,
    pub nz: f32,
    pub bx: i32,
    pub bz: i32,
}

#[derive(Clone, Debug)]
pub struct TongueState {
    pub hx: f32,
    pub hy: f32,
    pub hz: f32,
    pub dx: f32,
    pub dy: f32,
    pub dz: f32,
    pub len: f32,
    pub out: bool,
    pub grab_drop_id: Option<u32>,
}

#[derive(Clone, Debug)]
pub enum DeathCause {
    Fall,
    Enemy(&'static str),
    Boss(&'static str),
    Proj,
}

#[derive(Clone, Debug)]
pub enum AimTarget {
    Block { x: i32, y: i32, z: i32, id: u8, face: [i32; 3], t: f32 },
    Enemy { idx: usize, name: &'static str, hp: i32, max_hp: i32, t: f32 },
    Boss { name: &'static str, hp: i32, max_hp: i32, t: f32 },
}

pub struct Player {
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
    pub maxhp: i32,
    pub sta: f32,
    pub inv: [Option<Slot>; INV_SIZE],
    pub sel: usize,
    pub beak: usize,
    pub armor: usize,
    pub wings: usize,
    pub cling: Option<ClingState>,
    pub peck_t: i32,
    pub peck_cd: i32,
    pub tongue: Option<TongueState>,
    pub tongue_cd: i32,
    pub drum_t: i32,
    pub drum_cd: i32,
    pub iframes: i32,
    pub dead: bool,
    pub dead_t: i32,
    pub spawn: [i32; 3],
    pub gliding: bool,
    pub glide_streak: u32,
    pub flap_t: i32,
    pub hop_t: i32,
    pub fail_t: i32,
    pub swim: bool,
    pub last_cause: DeathCause,
    pub death_msg: String,
    pub target: Option<AimTarget>,
    pub flying: bool,
    pub fly_tap: i32,
    pub model: Model,
}

pub struct Drop {
    pub uid: u32,
    pub id: ItemId,
    pub n: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub life: i32,
    pub delay: i32,
    pub held: bool,
    pub magnet: bool,
    pub bob: f32,
}

pub struct Projectile {
    pub kind: &'static str,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub dmg: i32,
    pub col: [f32; 3],
    pub life: i32,
}

pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub grav: f32,
    pub drag: f32,
    pub size: f32,
    pub col: [f32; 3],
    pub glow: bool,
    pub life: i32,
    pub max_life: i32,
}

pub struct FloatText {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vy: f32,
    pub text: String,
    pub col: Color,
    pub life: i32,
    pub max_life: i32,
}

pub struct Toast {
    pub text: String,
    pub col: Color,
    pub life: i32,
}

pub struct TitleCard {
    pub title: String,
    pub sub: String,
    pub col: Color,
    pub life: i32,
    pub max_life: i32,
}

pub struct KunoNpc {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub line_idx: usize,
    pub say_t: i32,
    pub say_text: &'static str,
    pub near: bool,
    pub model: Model,
}

pub struct WeatherState {
    pub rain: bool,
    pub storm: bool,
    pub dark: f32,
    pub timer: i32,
    pub flash: f32,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self { rain: false, storm: false, dark: 0.0, timer: 4200, flash: 0.0 }
    }
}

pub enum DelayedAction {
    BossDefeatBurst { x: f32, y: f32, z: f32 },
    ShowVictory,
}

pub struct DelayedEvent {
    pub ticks_left: i32,
    pub action: DelayedAction,
}

pub struct GameState {
    pub screen: Screen,
    pub overlay: Overlay,
    pub opts_back: Overlay,
    pub frame: u64,
    pub time: f32,
    pub day: u32,
    pub last_day_flag: bool,
    pub sleep_t: i32,
    pub flash: f32,
    pub shake: f32,
    pub play_secs: f32,
    pub won: bool,
    pub win_shown: bool,
    pub kills: u32,
    pub quest: usize,
    pub bosses: [bool; 4],
    pub ach_done: HashSet<&'static str>,
    pub stats: Stats,
    pub settings: GameSettings,
    pub cam: CamState,
    pub player: Player,
    pub enemies: Vec<enemies::Enemy>,
    pub boss: Option<bosses::Boss>,
    pub kuno: KunoNpc,
    pub drops: Vec<Drop>,
    pub projs: Vec<Projectile>,
    pub particles: Vec<Particle>,
    pub floats: Vec<FloatText>,
    pub toasts: Vec<Toast>,
    pub title: Option<TitleCard>,
    pub weather: WeatherState,
    pub delayed: Vec<DelayedEvent>,
    pub sfx: Vec<Sfx>,
    pub rng: Rng,
    pub next_drop_id: u32,
    pub map_dirty: bool,
    pub inv_hover: Option<usize>,
    pub inv_drag: Option<usize>,
    pub craft_scroll: i32,
    pub map_zoom: f32,
    pub map_ox: f32,
    pub map_oz: f32,
    pub save_toast_t: i32,
    pub world_need_sync: bool,
    pub debug_mode: bool,
}

impl GameState {
    pub fn new(world: &World, settings: GameSettings) -> Self {
        let player = player::new_player(world);
        let kuno = enemies::new_kuno(world);
        let mut s = Self {
            screen: Screen::Menu,
            overlay: Overlay::None,
            opts_back: Overlay::None,
            frame: 0,
            time: 0.34,
            day: 1,
            last_day_flag: true,
            sleep_t: 0,
            flash: 0.0,
            shake: 0.0,
            play_secs: 0.0,
            won: false,
            win_shown: false,
            kills: 0,
            quest: 0,
            bosses: [false; 4],
            ach_done: HashSet::new(),
            stats: Stats::default(),
            settings,
            cam: CamState::default(),
            player,
            enemies: Vec::with_capacity(48),
            boss: None,
            kuno,
            drops: Vec::with_capacity(128),
            projs: Vec::with_capacity(64),
            particles: Vec::with_capacity(MAX_PARTICLES),
            floats: Vec::with_capacity(32),
            toasts: Vec::with_capacity(8),
            title: None,
            weather: WeatherState::default(),
            delayed: Vec::new(),
            sfx: Vec::with_capacity(16),
            rng: Rng::new(world.seed ^ 0x1234_5678),
            next_drop_id: 1,
            map_dirty: true,
            inv_hover: None,
            inv_drag: None,
            craft_scroll: 0,
            map_zoom: 1.0,
            map_ox: 0.0,
            map_oz: 0.0,
            save_toast_t: 0,
            world_need_sync: false,
            debug_mode: false,
        };
        s.cam.cx = s.player.x;
        s.cam.cy = s.player.y + 0.5;
        s.cam.cz = s.player.z;
        s
    }

    pub fn is_night(&self) -> bool {
        self.time < 0.22 || self.time > 0.79
    }

    #[inline]
    pub fn sfx(&mut self, s: Sfx) {
        self.sfx.push(s);
    }

    #[inline]
    pub fn shake(&mut self, v: f32) {
        if self.settings.shake {
            self.shake = self.shake.max(v);
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, col: Color) {
        let t = text.into();
        if self.toasts.len() >= 5 {
            self.toasts.remove(0);
        }
        self.toasts.push(Toast { text: t, col, life: 220 });
    }

    pub fn title_card(&mut self, title: impl Into<String>, sub: impl Into<String>, col: Color) {
        self.title = Some(TitleCard {
            title: title.into(),
            sub: sub.into(),
            col,
            life: 210,
            max_life: 210,
        });
    }

    pub fn float_text(&mut self, x: f32, y: f32, z: f32, text: impl Into<String>, col: Color) {
        if self.floats.len() >= 40 {
            self.floats.remove(0);
        }
        self.floats.push(FloatText { x, y, z, vy: 1.3, text: text.into(), col, life: 70, max_life: 70 });
    }

    pub fn burst(&mut self, x: f32, y: f32, z: f32, col: Color, count: usize, spd: f32, grav: f32, drag: f32, size: f32, glow: bool, life: i32) {
        let lin = col.to_linear_vec3();
        let c = [lin.x, lin.y, lin.z];
        for _ in 0..count {
            if self.particles.len() >= MAX_PARTICLES {
                self.particles.swap_remove(0);
            }
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let e = self.rng.range(-0.4, 1.0);
            let s = self.rng.range(0.35, 1.0) * spd;
            self.particles.push(Particle {
                x, y, z,
                vx: a.cos() * s,
                vy: e * s + 1.0,
                vz: a.sin() * s,
                grav, drag, size,
                col: c, glow,
                life: life + self.rng.irange(-8, 12),
                max_life: life.max(10),
            });
        }
    }

    pub fn spawn_drop(&mut self, id: ItemId, n: u32, x: f32, y: f32, z: f32) -> u32 {
        let uid = self.next_drop_id;
        self.next_drop_id = self.next_drop_id.wrapping_add(1);
        let a = self.rng.range(0.0, std::f32::consts::TAU);
        let sp = self.rng.range(1.2, 2.6);
        self.drops.push(Drop {
            uid, id, n, x, y, z,
            vx: a.cos() * sp,
            vy: self.rng.range(2.8, 4.4),
            vz: a.sin() * sp,
            life: 60 * 90,
            delay: 14,
            held: false,
            magnet: false,
            bob: self.rng.range(0.0, 6.28),
        });
        uid
    }

    pub fn loot_nest(&mut self, x: i32, y: i32, z: i32) {
        self.stats.nests += 1;
        let fx = x as f32 + 0.5;
        let fy = y as f32 + 0.5;
        let fz = z as f32 + 0.5;
        let n_larve = self.rng.irange(2, 4) as u32;
        self.spawn_drop(ItemId::Larve, n_larve, fx, fy, fz);
        if self.rng.chance(0.55) {
            let n_be = self.rng.irange(1, 2) as u32;
            self.spawn_drop(ItemId::Beere, n_be, fx, fy, fz);
        }
        if self.rng.chance(0.35) {
            let n_am = self.rng.irange(1, 3) as u32;
            self.spawn_drop(ItemId::Bernstein, n_am, fx, fy, fz);
        }
        if self.rng.chance(0.18) {
            self.spawn_drop(ItemId::Herzwurzel, 1, fx, fy, fz);
        }
        self.sfx(Sfx::Pickup);
        self.float_text(fx, fy + 0.5, fz, "Nest geplündert!", Color::hex("#ffe08a"));
    }

    pub fn add_item(&mut self, id: ItemId, mut n: u32) -> u32 {
        for s in &mut self.player.inv {
            if let Some(slot) = s {
                if slot.id == id && slot.n < 999 {
                    let take = (999 - slot.n).min(n);
                    slot.n += take;
                    n -= take;
                    if n == 0 { return 0; }
                }
            }
        }
        for s in &mut self.player.inv {
            if s.is_none() && n > 0 {
                let take = n.min(999);
                *s = Some(Slot { id, n: take });
                n -= take;
                if n == 0 { return 0; }
            }
        }
        n
    }

    pub fn count_item(&self, id: ItemId) -> u32 {
        self.player.inv.iter().filter_map(|s| *s).filter(|s| s.id == id).map(|s| s.n).sum()
    }

    pub fn remove_item(&mut self, id: ItemId, mut n: u32) -> bool {
        if self.count_item(id) < n { return false; }
        for s in &mut self.player.inv {
            if let Some(slot) = s {
                if slot.id == id {
                    let take = slot.n.min(n);
                    slot.n -= take;
                    n -= take;
                    if slot.n == 0 { *s = None; }
                    if n == 0 { break; }
                }
            }
        }
        true
    }

    pub fn can_craft(&self, idx: usize) -> bool {
        let Some(rec) = RECIPES.get(idx) else { return false; };
        match rec.out {
            RecipeOutput::Upgrade(UpgradeKind::Beak, t) if self.player.beak >= t => return false,
            RecipeOutput::Upgrade(UpgradeKind::Armor, t) if self.player.armor >= t => return false,
            RecipeOutput::Upgrade(UpgradeKind::Wings, t) if self.player.wings >= t => return false,
            _ => {}
        }
        rec.cost.iter().all(|&(id, need)| self.count_item(id) >= need)
    }

    pub fn craft(&mut self, idx: usize) -> bool {
        if !self.can_craft(idx) {
            self.sfx(Sfx::Fail);
            return false;
        }
        let rec = &RECIPES[idx];
        for &(id, need) in rec.cost {
            self.remove_item(id, need);
        }
        match rec.out {
            RecipeOutput::Item(id, n) => {
                self.add_item(id, n);
                self.stats.mark_crafted(id.as_str());
                self.toast(format!("Hergestellt: {}× {}", n, id.def().name), Color::hex("#ffe08a"));
            }
            RecipeOutput::Upgrade(UpgradeKind::Beak, t) => {
                self.player.beak = t;
                player::refresh_player_model_colors(&mut self.player);
                self.title_card(BEAKS[t].name, "Neuer Schnabel geschmiedet!", BEAKS[t].col);
                self.sfx(Sfx::Lvl);
            }
            RecipeOutput::Upgrade(UpgradeKind::Armor, t) => {
                self.player.armor = t;
                player::refresh_player_model_colors(&mut self.player);
                self.title_card(ARMORS[t].name, "Neues Gefieder angelegt!", ARMORS[t].col);
                self.sfx(Sfx::Lvl);
            }
            RecipeOutput::Upgrade(UpgradeKind::Wings, t) => {
                self.player.wings = t;
                self.player.sta = WINGS[t].sta;
                self.title_card(WINGS[t].name, "Stärkere Schwingen!", WINGS[t].col);
                self.sfx(Sfx::Lvl);
            }
        }
        self.sfx(Sfx::Craft);
        true
    }

    pub fn trade(&mut self, idx: usize) -> bool {
        let Some(tr) = TRADES.get(idx) else { return false; };
        for &(gid, gn) in tr.give {
            if self.count_item(gid) < gn {
                self.sfx(Sfx::Fail);
                self.toast(format!("Du brauchst {}× {}.", gn, gid.def().name), Color::hex("#ffb070"));
                return false;
            }
        }
        for &(gid, gn) in tr.give {
            self.remove_item(gid, gn);
        }
        self.add_item(tr.out, tr.count);
        self.stats.traded += 1;
        self.sfx(Sfx::Craft);
        self.toast(format!("Tausch: {}× {} erhalten!", tr.count, tr.out.def().name), Color::hex("#9ee07a"));
        true
    }

    pub fn use_selected_item(&mut self, world: &World) {
        let sel = self.player.sel;
        let Some(slot) = self.player.inv[sel] else { return; };
        let def = ITEMS[slot.id as usize];
        match def.use_fx {
            crate::data::items::ItemUse::Heal(amt) => {
                if self.player.hp >= self.player.maxhp {
                    self.toast("Du bist schon voll bei Kräften.", Color::hex("#c9b8a0"));
                    return;
                }
                self.player.hp = (self.player.hp + amt).min(self.player.maxhp);
                self.consume_slot(sel);
                self.sfx(Sfx::Eat);
                self.float_text(self.player.x, self.player.y + 0.9, self.player.z, format!("+{}", amt), Color::hex("#9ee07a"));
            }
            crate::data::items::ItemUse::MaxHp => {
                self.player.maxhp += 20;
                self.player.hp = (self.player.hp + 20).min(self.player.maxhp);
                self.consume_slot(sel);
                self.sfx(Sfx::Heal);
                self.toast("Maximales Leben +20!", Color::hex("#ff8a9a"));
            }
            crate::data::items::ItemUse::Summon(kind) => {
                if bosses::try_summon(self, world, kind) {
                    self.consume_slot(sel);
                }
            }
            crate::data::items::ItemUse::None => {}
        }
    }

    fn consume_slot(&mut self, idx: usize) {
        if let Some(s) = self.player.inv[idx].as_mut() {
            if s.n <= 1 {
                self.player.inv[idx] = None;
            } else {
                s.n -= 1;
            }
        }
    }

    pub fn try_sleep(&mut self, bx: i32, by: i32, bz: i32) {
        self.player.spawn = [bx, by + 1, bz];
        if !self.is_night() {
            self.toast("Schlafhöhle gesetzt! Du kannst nachts schlafen.", Color::hex("#ffe08a"));
            return;
        }
        self.sleep_t = 90;
        self.stats.slept += 1;
        self.player.hp = self.player.maxhp;
        self.sfx(Sfx::Heal);
        self.title_card("Gute Nacht...", "Du wachst am Morgen erholt auf.", Color::hex("#cfe8ff"));
    }

    pub fn check_quests_and_achievements(&mut self) {
        while self.quest < QUESTS.len() && (QUESTS[self.quest].done)(self) {
            let q = &QUESTS[self.quest];
            for &(id, n) in q.reward {
                self.add_item(id, n);
            }
            self.toast(format!("Aufgabe erledigt: {}", q.title), Color::hex("#ffe08a"));
            self.sfx(Sfx::Lvl);
            self.quest += 1;
        }
        for a in &ACHIEVEMENTS {
            if !self.ach_done.contains(a.id) && (a.done)(self) {
                self.ach_done.insert(a.id);
                self.toast(format!("Erfolg: {}", a.name), Color::hex("#ffd76a"));
                self.sfx(Sfx::Lvl);
            }
        }
    }

    pub fn update_hud_timers(&mut self) {
        for t in &mut self.toasts { t.life -= 1; }
        self.toasts.retain(|t| t.life > 0);
        for f in &mut self.floats {
            f.y += f.vy * (1.0 / 60.0);
            f.vy *= 0.94;
            f.life -= 1;
        }
        self.floats.retain(|f| f.life > 0);
        if let Some(tc) = self.title.as_mut() {
            tc.life -= 1;
            if tc.life <= 0 { self.title = None; }
        }
        if self.flash > 0.0 {
            self.flash = (self.flash - 0.02).max(0.0);
        }
        if self.save_toast_t > 0 {
            self.save_toast_t -= 1;
        }
        // Delayed Events
        let mut ready = Vec::new();
        for ev in &mut self.delayed {
            ev.ticks_left -= 1;
            if ev.ticks_left <= 0 {
                ready.push(match ev.action {
                    DelayedAction::BossDefeatBurst { x, y, z } => DelayedAction::BossDefeatBurst { x, y, z },
                    DelayedAction::ShowVictory => DelayedAction::ShowVictory,
                });
            }
        }
        self.delayed.retain(|ev| ev.ticks_left > 0);
        for a in ready {
            match a {
                DelayedAction::BossDefeatBurst { x, y, z } => {
                    let cols = [Color::hex("#ffe08a"), Color::hex("#ff9a6a"), Color::hex("#f4f1e8")];
                    let c = *self.rng.pick(&cols);
                    let rx = self.rng.range(-1.0, 1.0);
                    let ry = self.rng.range(-1.0, 1.0);
                    let rz = self.rng.range(-1.0, 1.0);
                    self.burst(x + rx, y + ry, z + rz, c, 22, 5.0, 8.0, 0.96, 0.09, true, 55);
                    self.sfx(Sfx::Kill);
                }
                DelayedAction::ShowVictory => {
                    self.win_shown = true;
                    self.overlay = Overlay::Win;
                    self.sfx(Sfx::Win);
                }
            }
        }
    }

    pub fn update_particles_and_drops(&mut self, world: &World, dt: f32) {
        // Partikel
        for p in &mut self.particles {
            p.vy -= p.grav * dt;
            p.vx *= p.drag;
            p.vy *= p.drag;
            p.vz *= p.drag;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.z += p.vz * dt;
            p.life -= 1;
            if world.solid_at(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) {
                p.vy *= -0.25;
                p.vx *= 0.5;
                p.vz *= 0.5;
            }
        }
        self.particles.retain(|p| p.life > 0);

        // Drops
        let px = self.player.x;
        let py = self.player.y + 0.25;
        let pz = self.player.z;
        let mut pickups: Vec<(ItemId, u32, f32, f32, f32)> = Vec::new();
        for d in &mut self.drops {
            d.bob += dt * 3.0;
            d.life -= 1;
            if d.delay > 0 { d.delay -= 1; }
            if d.held { continue; }
            let dx = px - d.x;
            let dy = py - d.y;
            let dz = pz - d.z;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if d.delay <= 0 && !self.player.dead && (d.magnet || dist < 2.2) {
                let sp = if d.magnet { 10.0 } else { 6.0 };
                let l = dist.max(0.01);
                d.vx = dx / l * sp;
                d.vy = dy / l * sp;
                d.vz = dz / l * sp;
                d.x += d.vx * dt;
                d.y += d.vy * dt;
                d.z += d.vz * dt;
                if dist < 0.65 {
                    pickups.push((d.id, d.n, d.x, d.y, d.z));
                    d.life = 0;
                    continue;
                }
            } else {
                d.vy -= 14.0 * dt;
                let nx = d.x + d.vx * dt;
                let ny = d.y + d.vy * dt;
                let nz = d.z + d.vz * dt;
                if world.solid_at(d.x.floor() as i32, ny.floor() as i32, d.z.floor() as i32) {
                    d.vy = 0.0;
                    d.vx *= 0.72;
                    d.vz *= 0.72;
                    d.y = ny.floor() + 1.12;
                } else {
                    d.y = ny;
                }
                if !world.solid_at(nx.floor() as i32, d.y.floor() as i32, d.z.floor() as i32) { d.x = nx; } else { d.vx *= -0.3; }
                if !world.solid_at(d.x.floor() as i32, d.y.floor() as i32, nz.floor() as i32) { d.z = nz; } else { d.vz *= -0.3; }
            }
        }
        self.drops.retain(|d| d.life > 0);
        for (id, n, x, y, z) in pickups {
            let rem = self.add_item(id, n);
            if rem == 0 {
                self.sfx(Sfx::Pickup);
                self.float_text(x, y + 0.35, z, format!("+{} {}", n, id.def().name), Color::hex("#ffe9a0"));
            }
        }
    }

    pub fn emit_particles_boxes(&self, opaque: &mut Vec<BoxInstance>, trans: &mut Vec<BoxInstance>) {
        for p in &self.particles {
            let fade = (p.life as f32 / p.max_life as f32).clamp(0.0, 1.0);
            let s = p.size * (0.5 + fade * 0.5);
            let m = Mat4::from_translation(Vec3::new(p.x, p.y, p.z)) * Mat4::from_scale(Vec3::splat(s));
            let em = if p.glow { [p.col[0] * 2.0, p.col[1] * 2.0, p.col[2] * 2.0] } else { [0.0; 3] };
            let inst = BoxInstance::solid(m, p.col, em, fade, if p.glow { 1.0 } else { 0.0 });
            if p.glow {
                opaque.push(inst);
            } else {
                trans.push(inst);
            }
        }
    }

    pub fn tick_main(&mut self, world: &mut World, input: &crate::engine::Input, dt: f32) {
        self.frame = self.frame.wrapping_add(1);
        self.play_secs += dt;

        // Schlaf-Übergang
        if self.sleep_t > 0 {
            self.sleep_t -= 1;
            if self.sleep_t == 45 {
                self.time = 0.27;
                self.day += 1;
                self.stats.days += 1;
                self.weather.rain = false;
                self.weather.storm = false;
            }
            self.update_hud_timers();
            return;
        }

        // Tageszeit (1 Tag ≈ 10 Minuten Echtzeit)
        let prev_night = self.is_night();
        self.time = (self.time + dt / 600.0) % 1.0;
        let now_night = self.is_night();
        if prev_night && !now_night {
            self.day += 1;
            self.stats.days += 1;
            self.toast(format!("Tag {}", self.day), Color::hex("#ffe08a"));
        }
        self.last_day_flag = !now_night;

        let ui_block = self.overlay != Overlay::None;
        player::player_update(self, world, input, dt, ui_block);
        enemies::update_kuno(self, world, input, ui_block);
        enemies::update_enemies(self, world, dt);
        enemies::update_projs(self, world, dt);
        bosses::update_boss(self, world, dt);
        weather::update_weather(self, world, dt);
        self.update_particles_and_drops(world, dt);
        self.update_hud_timers();
        self.check_quests_and_achievements();

        // Tiefen-Statistik
        if self.player.y < 20.0 { self.stats.deep = 1; }
        if self.player.y < 10.0 { self.stats.deep10 = 1; }
        let _ = HashMap::<u32, u32>::new;
        let _ = KUNO_LINES;
    }
}
