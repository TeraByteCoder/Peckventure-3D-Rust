//! Alle 37 3D-Blöcke (1:1 zu `3d/src/blocks.js` + `js/data.js`).

use crate::data::items::ItemId;
use crate::engine::Color;

pub const BLOCK_COUNT: usize = 37;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum BlockId {
    Air = 0, Dirt = 1, Grass = 2, Stone = 3, Trunk = 4, Leaves = 5, Plank = 6, Rotwood = 7,
    Amber = 8, Iron = 9, Crystal = 10, Torch = 11, Snow = 12, Mud = 13, Deeprock = 14, Platform = 15,
    Heartroot = 16, Bush = 17, Tallgrass = 18, Lootnest = 19, Glowshroom = 20, Bedrock = 21, Birch = 22,
    Pineleaf = 23, Birchleaf = 24, Autumnleaf = 25, Sleepnest = 26, Swampgrass = 27,
    Water = 28, Sand = 29, Pine = 30, Flower = 31, Gravel = 32, Clay = 33, Fern = 34, Mushroom = 35, Ice = 36,
}

impl BlockId {
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        if (v as usize) < BLOCK_COUNT {
            // Sicher durch repr(u8) lückenlos 0..=36
            unsafe { std::mem::transmute::<u8, BlockId>(v) }
        } else {
            BlockId::Air
        }
    }
    #[inline]
    pub const fn def(self) -> &'static BlockDef { &BLOCKS[self as usize] }
}

/// Render-Art: 0 Luft, 1 Würfel, 2 Laub, 3 Kreuzpflanze, 4 Fackel, 5 Wasser, 6 Plattform
pub const RT_AIR: u8 = 0;
pub const RT_CUBE: u8 = 1;
pub const RT_LEAF: u8 = 2;
pub const RT_CROSS: u8 = 3;
pub const RT_TORCH: u8 = 4;
pub const RT_WATER: u8 = 5;
pub const RT_PLAT: u8 = 6;

#[derive(Clone, Copy, Debug)]
pub enum BlockDrop { None, Item(ItemId), LootNest }

#[derive(Clone, Copy, Debug)]
pub struct BlockDef {
    pub name: &'static str,
    pub rt: u8,
    pub solid: bool,
    pub opaq: bool,
    pub climb: bool,
    pub wood: bool,
    pub ldim: u8,
    pub emit: u8,
    pub glow: bool,
    pub hard: f32,
    pub tier: u8,
    pub drop: BlockDrop,
    pub map_col: Option<Color>,
    /// [oben, seite, unten]
    pub tex: [&'static str; 3],
}

const fn b(
    name: &'static str, rt: u8, tex: [&'static str; 3], hard: f32, tier: u8,
    drop: BlockDrop, map_col: Option<Color>, ldim: u8, emit: u8, glow: bool, climb: bool, wood: bool,
) -> BlockDef {
    BlockDef {
        name, rt, solid: rt == RT_CUBE || rt == RT_PLAT, opaq: rt == RT_CUBE,
        climb, wood, ldim, emit, glow, hard, tier, drop, map_col, tex,
    }
}

pub const BLOCKS: [BlockDef; BLOCK_COUNT] = [
    b("", RT_AIR, ["none", "none", "none"], 0.0, 0, BlockDrop::None, None, 0, 0, false, false, false),
    b("Erde", RT_CUBE, ["dirt", "dirt", "dirt"], 2.0, 0, BlockDrop::Item(ItemId::Erde), Some(Color::hex("#7a4a2a")), 0, 0, false, false, false),
    b("Gras", RT_CUBE, ["grass_top", "grass_side", "dirt"], 2.0, 0, BlockDrop::Item(ItemId::Erde), Some(Color::hex("#5fa83a")), 0, 0, false, false, false),
    b("Stein", RT_CUBE, ["stone", "stone", "stone"], 5.0, 0, BlockDrop::Item(ItemId::Stein), Some(Color::hex("#6d6f78")), 0, 0, false, false, false),
    b("Stamm", RT_CUBE, ["oak_top", "oak_side", "oak_top"], 3.5, 0, BlockDrop::Item(ItemId::Holz), Some(Color::hex("#6b4428")), 0, 0, false, true, true),
    b("Laub", RT_LEAF, ["leaves", "leaves", "leaves"], 0.6, 0, BlockDrop::Item(ItemId::Laub), Some(Color::hex("#3f8a2e")), 1, 0, false, false, false),
    b("Bretter", RT_CUBE, ["plank", "plank", "plank"], 3.0, 0, BlockDrop::Item(ItemId::Bretter), Some(Color::hex("#a0703f")), 0, 0, false, false, false),
    b("Morschholz", RT_CUBE, ["rot_top", "rot_side", "rot_top"], 1.6, 0, BlockDrop::Item(ItemId::Morschholz), Some(Color::hex("#6e5a46")), 0, 0, false, true, true),
    b("Bernstein", RT_CUBE, ["amber", "amber", "amber"], 6.0, 0, BlockDrop::Item(ItemId::Bernstein), Some(Color::hex("#e8902c")), 0, 7, true, false, false),
    b("Eisenerz", RT_CUBE, ["iron", "iron", "iron"], 8.0, 1, BlockDrop::Item(ItemId::Eisen), Some(Color::hex("#b89a86")), 0, 0, false, false, false),
    b("Kristall", RT_CUBE, ["crystal", "crystal", "crystal"], 11.0, 2, BlockDrop::Item(ItemId::Kristall), Some(Color::hex("#7fe0ff")), 0, 10, true, false, false),
    b("Fackel", RT_TORCH, ["torch", "torch", "torch"], 0.2, 0, BlockDrop::Item(ItemId::Fackel), Some(Color::hex("#ffcc55")), 0, 15, true, false, false),
    b("Schnee", RT_CUBE, ["snow", "snow_side", "dirt"], 1.5, 0, BlockDrop::Item(ItemId::Schnee), Some(Color::hex("#e8f0f8")), 0, 0, false, false, false),
    b("Schlamm", RT_CUBE, ["mud", "mud", "mud"], 2.0, 0, BlockDrop::Item(ItemId::Schlamm), Some(Color::hex("#4e3b2c")), 0, 0, false, false, false),
    b("Tiefgestein", RT_CUBE, ["deeprock", "deeprock", "deeprock"], 10.0, 2, BlockDrop::Item(ItemId::Tiefgestein), Some(Color::hex("#3c3a4c")), 0, 0, false, false, false),
    b("Plattform", RT_PLAT, ["platform", "platform", "platform"], 1.5, 0, BlockDrop::Item(ItemId::Plattform), Some(Color::hex("#a0703f")), 0, 0, false, false, false),
    b("Herzwurzel", RT_CROSS, ["heartroot", "heartroot", "heartroot"], 3.0, 0, BlockDrop::Item(ItemId::Herzwurzel), Some(Color::hex("#ff4a5a")), 0, 8, true, false, false),
    b("Beerenstrauch", RT_CROSS, ["bush", "bush", "bush"], 0.8, 0, BlockDrop::Item(ItemId::Beere), Some(Color::hex("#3f8a2e")), 0, 0, false, false, false),
    b("Gras", RT_CROSS, ["tallgrass", "tallgrass", "tallgrass"], 0.1, 0, BlockDrop::None, None, 0, 0, false, false, false),
    b("Vogelnest", RT_CROSS, ["lootnest", "lootnest", "lootnest"], 1.2, 0, BlockDrop::LootNest, Some(Color::hex("#c9a26a")), 0, 0, false, false, false),
    b("Leuchtpilz", RT_CROSS, ["glowshroom", "glowshroom", "glowshroom"], 0.4, 0, BlockDrop::Item(ItemId::Leuchtpilz), Some(Color::hex("#5ac8ff")), 0, 11, true, false, false),
    b("Urgestein", RT_CUBE, ["bedrock", "bedrock", "bedrock"], 9999.0, 99, BlockDrop::None, Some(Color::hex("#16141c")), 0, 0, false, false, false),
    b("Birke", RT_CUBE, ["birch_top", "birch_side", "birch_top"], 3.0, 0, BlockDrop::Item(ItemId::Holz), Some(Color::hex("#d8d2c4")), 0, 0, false, true, true),
    b("Nadeln", RT_LEAF, ["pineleaf", "pineleaf", "pineleaf"], 0.6, 0, BlockDrop::Item(ItemId::Laub), Some(Color::hex("#2b5e48")), 1, 0, false, false, false),
    b("Birkenlaub", RT_LEAF, ["birchleaf", "birchleaf", "birchleaf"], 0.6, 0, BlockDrop::Item(ItemId::Laub), Some(Color::hex("#8cc04a")), 1, 0, false, false, false),
    b("Herbstlaub", RT_LEAF, ["autumnleaf", "autumnleaf", "autumnleaf"], 0.6, 0, BlockDrop::Item(ItemId::Laub), Some(Color::hex("#d8742a")), 1, 0, false, false, false),
    b("Schlafhöhle", RT_CUBE, ["nest_top", "nest_side", "plank"], 1.5, 0, BlockDrop::Item(ItemId::Nistplatz), Some(Color::hex("#c9a26a")), 0, 0, false, false, false),
    b("Moosgras", RT_CUBE, ["swamp_top", "swamp_side", "mud"], 2.0, 0, BlockDrop::Item(ItemId::Schlamm), Some(Color::hex("#4f7a3a")), 0, 0, false, false, false),
    b("Wasser", RT_WATER, ["water", "water", "water"], 9999.0, 0, BlockDrop::None, Some(Color::hex("#3a78c0")), 2, 0, false, false, false),
    b("Sand", RT_CUBE, ["sand", "sand", "sand"], 1.5, 0, BlockDrop::Item(ItemId::Sand), Some(Color::hex("#d8c88a")), 0, 0, false, false, false),
    b("Kiefer", RT_CUBE, ["pine_top", "pine_side", "pine_top"], 3.2, 0, BlockDrop::Item(ItemId::Holz), Some(Color::hex("#5a3c26")), 0, 0, false, true, true),
    b("Blume", RT_CROSS, ["flower", "flower", "flower"], 0.1, 0, BlockDrop::Item(ItemId::Blume), None, 0, 0, false, false, false),
    b("Kies", RT_CUBE, ["gravel", "gravel", "gravel"], 2.2, 0, BlockDrop::Item(ItemId::Stein), Some(Color::hex("#7d7a78")), 0, 0, false, false, false),
    b("Lehm", RT_CUBE, ["clay", "clay", "clay"], 2.0, 0, BlockDrop::Item(ItemId::Lehm), Some(Color::hex("#a88a76")), 0, 0, false, false, false),
    b("Farn", RT_CROSS, ["fern", "fern", "fern"], 0.1, 0, BlockDrop::None, None, 0, 0, false, false, false),
    b("Pilz", RT_CROSS, ["mushroom", "mushroom", "mushroom"], 0.2, 0, BlockDrop::Item(ItemId::Pilz), None, 0, 0, false, false, false),
    b("Eis", RT_CUBE, ["ice", "ice", "ice"], 2.5, 0, BlockDrop::Item(ItemId::Schnee), Some(Color::hex("#a8d8f0")), 0, 0, false, false, false),
];
