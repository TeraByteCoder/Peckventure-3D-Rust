pub mod achievements;
pub mod blocks;
pub mod bosses;
pub mod enemies;
pub mod icons;
pub mod items;
pub mod quests;
pub mod textures;
pub mod trades;

pub use bosses::BossKind;
pub use enemies::EnemyKind;

pub mod ui_col {
    use crate::engine::Color;
    pub const WOOD0: Color = Color::hex("#1e120c");
    pub const WOOD1: Color = Color::hex("#3a2618");
    pub const WOOD2: Color = Color::hex("#5a3820");
    pub const WOOD3: Color = Color::hex("#8a5a33");
    pub const WOOD4: Color = Color::hex("#b07a45");
    pub const INK: Color = Color::hex("#f3e3c3");
    pub const DIM: Color = Color::hex("#a8937a");
    pub const GOLD: Color = Color::hex("#ffd76a");
    pub const RED: Color = Color::hex("#ff6a5a");
    pub const GREEN: Color = Color::hex("#9ee07a");
    pub const SLOT: Color = Color::hex("#24170f");
    pub const SHADOW: Color = Color::hex("#1a0f0a");
}
