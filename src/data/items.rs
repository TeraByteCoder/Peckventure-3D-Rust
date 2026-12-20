//! Alle 40 Items (inkl. 3D-Items), Ausrüstung und 18 Rezepte (1:1 zu `js/data.js` + `3d/src/blocks.js`).

use crate::data::blocks::BlockId;
use crate::data::bosses::BossKind;
use crate::engine::Color;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum ItemId {
    Erde = 0, Stein, Holz, Bretter, Plattform, Morschholz, Laub, Schnee, Schlamm, Tiefgestein,
    Fackel, Nistplatz, Leuchtpilz, Harz, Bernstein, Eisen, Kristall, Chitin, Stachel, Flughaut,
    Schuppe, Marderzahn, Seide, Eulenfeder, Wurmherz, Kaeferkrone, Krone, Larve, Beere,
    Larvenbrei, Herzwurzel, Borkenkoeder, Mondfeder, Wurmkoeder, Sturmfeder,
    Sand, Lehm, Blume, Pilz, Kies,
}

impl ItemId {
    pub const COUNT: usize = 40;
    #[inline]
    pub const fn def(self) -> &'static ItemDef { &ITEMS[self as usize] }
    #[inline]
    pub const fn as_str(self) -> &'static str { self.def().key }
}

#[derive(Clone, Copy, Debug)]
pub enum ItemUse { None, Heal(i32), MaxHp, Summon(BossKind) }

#[derive(Clone, Copy, Debug)]
pub struct ItemDef {
    pub id: ItemId,
    pub key: &'static str,
    pub name: &'static str,
    pub tile: Option<BlockId>,
    pub use_fx: ItemUse,
    pub desc: &'static str,
}

const fn it(id: ItemId, key: &'static str, name: &'static str, tile: Option<BlockId>, use_fx: ItemUse, desc: &'static str) -> ItemDef {
    ItemDef { id, key, name, tile, use_fx, desc }
}

pub const ITEMS: [ItemDef; 40] = [
    it(ItemId::Erde, "erde", "Erde", Some(BlockId::Dirt), ItemUse::None, ""),
    it(ItemId::Stein, "stein", "Stein", Some(BlockId::Stone), ItemUse::None, ""),
    it(ItemId::Holz, "holz", "Holz", Some(BlockId::Trunk), ItemUse::None, "Kann als kletterbarer Stamm gesetzt werden."),
    it(ItemId::Bretter, "bretter", "Bretter", Some(BlockId::Plank), ItemUse::None, ""),
    it(ItemId::Plattform, "plattform", "Plattform", Some(BlockId::Platform), ItemUse::None, "Schmale Holzplattform."),
    it(ItemId::Morschholz, "morschholz", "Morschholz", Some(BlockId::Rotwood), ItemUse::None, "Weich und voller Larven."),
    it(ItemId::Laub, "laub", "Laub", Some(BlockId::Leaves), ItemUse::None, ""),
    it(ItemId::Schnee, "schnee", "Schnee", Some(BlockId::Snow), ItemUse::None, ""),
    it(ItemId::Schlamm, "schlamm", "Schlamm", Some(BlockId::Mud), ItemUse::None, ""),
    it(ItemId::Tiefgestein, "tiefgestein", "Tiefgestein", Some(BlockId::Deeprock), ItemUse::None, ""),
    it(ItemId::Fackel, "fackel", "Fackel", Some(BlockId::Torch), ItemUse::None, "Licht für dunkle Höhlen."),
    it(ItemId::Nistplatz, "nistplatz", "Schlafhöhle", Some(BlockId::Sleepnest), ItemUse::None, "Setzen: Hier wachst du wieder auf. Nachts Rechtsklick zum Schlafen."),
    it(ItemId::Leuchtpilz, "leuchtpilz", "Leuchtpilz", Some(BlockId::Glowshroom), ItemUse::None, "Leuchtet sanft blau."),
    it(ItemId::Harz, "harz", "Harz", None, ItemUse::None, "Klebriger Baumsaft. Mit der Zunge leckbar."),
    it(ItemId::Bernstein, "bernstein", "Bernstein", None, ItemUse::None, "Versteinertes Harz. Glänzt warm."),
    it(ItemId::Eisen, "eisen", "Eisen", None, ItemUse::None, "Schweres Erz aus der Tiefe."),
    it(ItemId::Kristall, "kristall", "Kristall", None, ItemUse::None, "Kühl schimmernder Kristall."),
    it(ItemId::Chitin, "chitin", "Chitin", None, ItemUse::None, "Panzerplatte eines Käfers."),
    it(ItemId::Stachel, "stachel", "Wespenstachel", None, ItemUse::None, "Spitz. Vorsicht!"),
    it(ItemId::Flughaut, "flughaut", "Flughaut", None, ItemUse::None, "Dünne Haut einer Fledermaus."),
    it(ItemId::Schuppe, "schuppe", "Schlangenschuppe", None, ItemUse::None, "Glatt und zäh."),
    it(ItemId::Marderzahn, "marderzahn", "Marderzahn", None, ItemUse::None, "Von einem nächtlichen Jäger."),
    it(ItemId::Seide, "seide", "Spinnenseide", None, ItemUse::None, "Reißfest wie nichts sonst."),
    it(ItemId::Eulenfeder, "eulenfeder", "Eulenfeder", None, ItemUse::None, "Lautlos. Von Nachtschwinge."),
    it(ItemId::Wurmherz, "wurmherz", "Wurmherz", None, ItemUse::None, "Pocht noch immer."),
    it(ItemId::Kaeferkrone, "kaeferkrone", "Käferkrone", None, ItemUse::None, "Trophäe der Borkenkäfer-Königin."),
    it(ItemId::Krone, "krone", "Krone der Lüfte", None, ItemUse::None, "Der Himmel gehört wieder den Spechten."),
    it(ItemId::Larve, "larve", "Larve", None, ItemUse::Heal(15), "Saftig! Heilt 15 Leben."),
    it(ItemId::Beere, "beere", "Beere", None, ItemUse::Heal(8), "Süß. Heilt 8 Leben."),
    it(ItemId::Larvenbrei, "larvenbrei", "Larvenbrei", None, ItemUse::Heal(60), "Ein Festmahl. Heilt 60 Leben."),
    it(ItemId::Herzwurzel, "herzwurzel", "Herzwurzel", None, ItemUse::MaxHp, "Benutzen: +20 maximales Leben."),
    it(ItemId::Borkenkoeder, "borkenkoeder", "Borkenköder", None, ItemUse::Summon(BossKind::Queen), "Lockt die Borkenkäfer-Königin. Nur an der Oberfläche."),
    it(ItemId::Mondfeder, "mondfeder", "Mondfeder", None, ItemUse::Summon(BossKind::Owl), "Ruft Nachtschwinge, den Uhu. Nur nachts."),
    it(ItemId::Wurmkoeder, "wurmkoeder", "Wurmköder", None, ItemUse::Summon(BossKind::Worm), "Weckt den Erdwurm-Koloss. Nur tief unter der Erde."),
    it(ItemId::Sturmfeder, "sturmfeder", "Sturmfeder", None, ItemUse::Summon(BossKind::Hawk), "Fordert den Habichtkönig heraus. Nur am Taghimmel."),
    it(ItemId::Sand, "sand", "Sand", Some(BlockId::Sand), ItemUse::None, ""),
    it(ItemId::Lehm, "lehm", "Lehm", Some(BlockId::Clay), ItemUse::None, "Kleiber verkleben damit ihre Höhlen."),
    it(ItemId::Blume, "blume", "Blume", Some(BlockId::Flower), ItemUse::None, "Hübsch. Lässt sich pflanzen."),
    it(ItemId::Pilz, "pilz", "Waldpilz", None, ItemUse::Heal(6), "Essbar. Heilt 6 Leben."),
    it(ItemId::Kies, "kies", "Kies", Some(BlockId::Gravel), ItemUse::None, ""),
];

#[derive(Clone, Copy, Debug)]
pub struct BeakDef { pub name: &'static str, pub pow: f32, pub dmg: i32, pub rate: i32, pub tier: u8, pub col: Color }
#[derive(Clone, Copy, Debug)]
pub struct ArmorDef { pub name: &'static str, pub def: i32, pub col: Color }
#[derive(Clone, Copy, Debug)]
pub struct WingDef { pub name: &'static str, pub sta: f32, pub flap: f32, pub glide: f32, pub col: Color }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum UpgradeKind { Beak, Armor, Wings }

pub const BEAKS: [BeakDef; 5] = [
    BeakDef { name: "Holzschnabel", pow: 1.0, dmg: 10, rate: 16, tier: 0, col: Color::hex("#9b8f7a") },
    BeakDef { name: "Bernsteinschnabel", pow: 1.7, dmg: 17, rate: 13, tier: 1, col: Color::hex("#e8902c") },
    BeakDef { name: "Eisenschnabel", pow: 2.6, dmg: 26, rate: 11, tier: 2, col: Color::hex("#c9b8a8") },
    BeakDef { name: "Kristallschnabel", pow: 3.8, dmg: 38, rate: 9, tier: 3, col: Color::hex("#7fe0ff") },
    BeakDef { name: "Sternschnabel", pow: 5.5, dmg: 56, rate: 7, tier: 4, col: Color::hex("#ffe27a") },
];
pub const ARMORS: [ArmorDef; 4] = [
    ArmorDef { name: "Federkleid", def: 0, col: Color::hex("#f4f1e8") },
    ArmorDef { name: "Chitingefieder", def: 4, col: Color::hex("#8b5a30") },
    ArmorDef { name: "Eisengefieder", def: 9, col: Color::hex("#c9b8a8") },
    ArmorDef { name: "Kristallgefieder", def: 15, col: Color::hex("#7fe0ff") },
];
pub const WINGS: [WingDef; 3] = [
    WingDef { name: "Spechtflügel", sta: 100.0, flap: 22.0, glide: 1.0, col: Color::hex("#1c1a22") },
    WingDef { name: "Flughautschwingen", sta: 140.0, flap: 17.0, glide: 0.8, col: Color::hex("#6b5878") },
    WingDef { name: "Uhuschwingen", sta: 200.0, flap: 12.0, glide: 0.55, col: Color::hex("#b48a5a") },
];

#[derive(Clone, Copy, Debug)]
pub enum RecipeOutput { Item(ItemId, u32), Upgrade(UpgradeKind, usize) }
#[derive(Clone, Copy, Debug)]
pub struct RecipeDef { pub out: RecipeOutput, pub cost: &'static [(ItemId, u32)] }
impl RecipeDef {
    pub fn name(&self) -> &'static str {
        match self.out {
            RecipeOutput::Item(id, _) => id.def().name,
            RecipeOutput::Upgrade(UpgradeKind::Beak, t) => BEAKS[t].name,
            RecipeOutput::Upgrade(UpgradeKind::Armor, t) => ARMORS[t].name,
            RecipeOutput::Upgrade(UpgradeKind::Wings, t) => WINGS[t].name,
        }
    }
    pub fn count(&self) -> u32 { match self.out { RecipeOutput::Item(_, n) => n, _ => 1 } }
    pub fn is_upgrade(&self) -> bool { matches!(self.out, RecipeOutput::Upgrade(_, _)) }
}

pub const RECIPES: [RecipeDef; 18] = [
    RecipeDef { out: RecipeOutput::Item(ItemId::Bretter, 4), cost: &[(ItemId::Holz, 1)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Plattform, 4), cost: &[(ItemId::Bretter, 2)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Fackel, 4), cost: &[(ItemId::Holz, 1), (ItemId::Harz, 1)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Nistplatz, 1), cost: &[(ItemId::Holz, 10), (ItemId::Laub, 10)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Larvenbrei, 1), cost: &[(ItemId::Larve, 3), (ItemId::Beere, 3)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Beak, 1), cost: &[(ItemId::Bernstein, 8), (ItemId::Harz, 4)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Beak, 2), cost: &[(ItemId::Eisen, 12), (ItemId::Marderzahn, 3), (ItemId::Bernstein, 4)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Beak, 3), cost: &[(ItemId::Kristall, 10), (ItemId::Eisen, 6), (ItemId::Eulenfeder, 4)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Beak, 4), cost: &[(ItemId::Wurmherz, 1), (ItemId::Kristall, 15)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Armor, 1), cost: &[(ItemId::Chitin, 14)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Armor, 2), cost: &[(ItemId::Eisen, 14), (ItemId::Schuppe, 6)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Armor, 3), cost: &[(ItemId::Kristall, 14), (ItemId::Seide, 8), (ItemId::Eulenfeder, 4)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Wings, 1), cost: &[(ItemId::Flughaut, 8), (ItemId::Stachel, 6)] },
    RecipeDef { out: RecipeOutput::Upgrade(UpgradeKind::Wings, 2), cost: &[(ItemId::Eulenfeder, 8), (ItemId::Flughaut, 10)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Borkenkoeder, 1), cost: &[(ItemId::Morschholz, 10), (ItemId::Larve, 5), (ItemId::Harz, 3)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Mondfeder, 1), cost: &[(ItemId::Flughaut, 6), (ItemId::Bernstein, 6), (ItemId::Chitin, 5)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Wurmkoeder, 1), cost: &[(ItemId::Eisen, 12), (ItemId::Seide, 6), (ItemId::Larve, 8)] },
    RecipeDef { out: RecipeOutput::Item(ItemId::Sturmfeder, 1), cost: &[(ItemId::Eulenfeder, 5), (ItemId::Wurmherz, 1), (ItemId::Kristall, 10)] },
];
