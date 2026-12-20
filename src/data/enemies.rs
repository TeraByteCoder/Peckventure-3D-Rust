//! 3D-Gegnerdefinitionen (1:1 zu `3d/src/enemies.js`).

use crate::data::items::ItemId;
use crate::engine::Color;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum EnemyKind {
    Beetle = 0, Minibeetle = 1, Wasp = 2, Bat = 3, Snake = 4, Marten = 5, Spider = 6, Goldbeetle = 7, Hawklet = 8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnemyAi { Walk, Fly, Bat, Leap, Flee }

#[derive(Clone, Copy, Debug)]
pub struct DropDef { pub item: ItemId, pub min: u32, pub max: u32, pub chance: f32 }
const fn dr(item: ItemId, min: u32, max: u32, chance: f32) -> DropDef { DropDef { item, min, max, chance } }

#[derive(Clone, Copy, Debug)]
pub struct EnemyDef {
    pub kind: EnemyKind,
    pub key: &'static str,
    pub name: &'static str,
    pub hp: i32,
    pub dmg: i32,
    pub hw: f32,
    pub h: f32,
    pub spd: f32,
    pub ai: EnemyAi,
    pub fly: bool,
    pub blood: Color,
    pub drops: &'static [DropDef],
}

impl EnemyKind {
    #[inline]
    pub const fn def(self) -> &'static EnemyDef { &ENEMY_DEFS[self as usize] }
}

pub const ENEMY_DEFS: [EnemyDef; 9] = [
    EnemyDef { kind: EnemyKind::Beetle, key: "beetle", name: "Borkenkäfer", hp: 22, dmg: 8, hw: 0.24, h: 0.36, spd: 1.3, ai: EnemyAi::Walk, fly: false, blood: Color::hex("#8b5a30"), drops: &[dr(ItemId::Chitin, 1, 2, 0.85), dr(ItemId::Larve, 1, 1, 0.15)] },
    EnemyDef { kind: EnemyKind::Minibeetle, key: "minibeetle", name: "Käferbrut", hp: 14, dmg: 7, hw: 0.18, h: 0.26, spd: 2.2, ai: EnemyAi::Walk, fly: false, blood: Color::hex("#b58a50"), drops: &[dr(ItemId::Chitin, 1, 1, 0.3)] },
    EnemyDef { kind: EnemyKind::Wasp, key: "wasp", name: "Wespe", hp: 16, dmg: 10, hw: 0.16, h: 0.3, spd: 3.0, ai: EnemyAi::Fly, fly: true, blood: Color::hex("#f2c230"), drops: &[dr(ItemId::Stachel, 1, 1, 0.75)] },
    EnemyDef { kind: EnemyKind::Bat, key: "bat", name: "Fledermaus", hp: 20, dmg: 11, hw: 0.2, h: 0.3, spd: 3.4, ai: EnemyAi::Bat, fly: true, blood: Color::hex("#6b5878"), drops: &[dr(ItemId::Flughaut, 1, 2, 0.75)] },
    EnemyDef { kind: EnemyKind::Snake, key: "snake", name: "Natter", hp: 36, dmg: 13, hw: 0.2, h: 0.16, spd: 1.4, ai: EnemyAi::Walk, fly: false, blood: Color::hex("#5a9a3a"), drops: &[dr(ItemId::Schuppe, 1, 2, 0.8)] },
    EnemyDef { kind: EnemyKind::Marten, key: "marten", name: "Marder", hp: 60, dmg: 18, hw: 0.28, h: 0.42, spd: 3.8, ai: EnemyAi::Leap, fly: false, blood: Color::hex("#6b4a2e"), drops: &[dr(ItemId::Marderzahn, 1, 1, 0.65)] },
    EnemyDef { kind: EnemyKind::Spider, key: "spider", name: "Höhlenspinne", hp: 52, dmg: 17, hw: 0.3, h: 0.4, spd: 2.6, ai: EnemyAi::Leap, fly: false, blood: Color::hex("#4a2a62"), drops: &[dr(ItemId::Seide, 1, 2, 0.8)] },
    EnemyDef { kind: EnemyKind::Goldbeetle, key: "goldbeetle", name: "Goldkäfer", hp: 30, dmg: 0, hw: 0.24, h: 0.36, spd: 3.2, ai: EnemyAi::Flee, fly: false, blood: Color::hex("#ffd76a"), drops: &[dr(ItemId::Bernstein, 4, 7, 1.0), dr(ItemId::Harz, 3, 5, 1.0), dr(ItemId::Herzwurzel, 1, 1, 0.35), dr(ItemId::Kristall, 1, 3, 0.4)] },
    EnemyDef { kind: EnemyKind::Hawklet, key: "hawklet", name: "Sperber", hp: 45, dmg: 20, hw: 0.26, h: 0.4, spd: 5.2, ai: EnemyAi::Fly, fly: true, blood: Color::hex("#7d8794"), drops: &[dr(ItemId::Flughaut, 1, 1, 0.3)] },
];
