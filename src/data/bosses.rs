//! 3D-Boss-Definitionen und Beute (1:1 zu `3d/src/bosses.js`).

use crate::data::items::ItemId;
use crate::engine::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum BossKind { Queen = 0, Owl = 1, Worm = 2, Hawk = 3 }

impl BossKind {
    pub const ALL: [BossKind; 4] = [Self::Queen, Self::Owl, Self::Worm, Self::Hawk];
    #[inline]
    pub const fn def(self) -> &'static BossDef { &BOSS_DEFS[self as usize] }
}

#[derive(Clone, Copy, Debug)]
pub struct BossDef {
    pub kind: BossKind,
    pub name: &'static str,
    pub sub: &'static str,
    pub hp: i32,
    pub dmg: i32,
    pub hit_col: Color,
    pub loot: &'static [(ItemId, u32)],
}

pub const BOSS_DEFS: [BossDef; 4] = [
    BossDef { kind: BossKind::Queen, name: "Borkenkäfer-Königin", sub: "Herrscherin der morschen Stämme", hp: 900, dmg: 18, hit_col: Color::hex("#6b4a2a"), loot: &[(ItemId::Kaeferkrone, 1), (ItemId::Chitin, 16), (ItemId::Bernstein, 8), (ItemId::Larve, 6)] },
    BossDef { kind: BossKind::Owl, name: "Nachtschwinge", sub: "Der Uhu, der nie schläft", hp: 1400, dmg: 22, hit_col: Color::hex("#8a6a48"), loot: &[(ItemId::Eulenfeder, 14), (ItemId::Flughaut, 6), (ItemId::Herzwurzel, 1)] },
    BossDef { kind: BossKind::Worm, name: "Erdwurm-Koloss", sub: "Er frisst sich durch Stein", hp: 2000, dmg: 26, hit_col: Color::hex("#c87a6a"), loot: &[(ItemId::Wurmherz, 2), (ItemId::Kristall, 16), (ItemId::Eisen, 10)] },
    BossDef { kind: BossKind::Hawk, name: "Der Habichtkönig", sub: "Herr über den Himmel", hp: 2800, dmg: 28, hit_col: Color::hex("#8a6a48"), loot: &[(ItemId::Krone, 1), (ItemId::Kristall, 10), (ItemId::Herzwurzel, 2)] },
];
