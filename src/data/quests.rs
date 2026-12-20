//! 14 3D-Aufgaben (1:1 zu `QUESTS` in `3d/src/ui3.js`).

use crate::data::items::ItemId;
use crate::game::GameState;

pub struct QuestDef {
    pub title: &'static str,
    pub hint: &'static str,
    pub done: fn(&GameState) -> bool,
    pub reward: &'static [(ItemId, u32)],
}

pub const QUESTS: [QuestDef; 14] = [
    QuestDef { title: "Picke 5 Holz von einem Baum", hint: "Linksklick (halten) auf einen Stamm", done: |g| g.count_item(ItemId::Holz) >= 5 || g.stats.wood >= 5, reward: &[(ItemId::Harz, 2)] },
    QuestDef { title: "Kralle dich an einem Stamm fest", hint: "Am Stamm W drücken, dann hochklettern", done: |g| g.stats.climbed_once > 0, reward: &[(ItemId::Larve, 3)] },
    QuestDef { title: "Schlecke eine Larve aus Morschholz", hint: "Q zielt mit der Zunge auf graues Morschholz", done: |g| g.stats.licked > 0, reward: &[(ItemId::Beere, 4)] },
    QuestDef { title: "Stelle Bretter her", hint: "Tab öffnet Rucksack und Werkbank", done: |g| g.stats.has_crafted("bretter"), reward: &[(ItemId::Bretter, 8)] },
    QuestDef { title: "Stelle Fackeln her", hint: "Holz + Harz an der Werkbank", done: |g| g.stats.has_crafted("fackel"), reward: &[(ItemId::Fackel, 6)] },
    QuestDef { title: "Baue eine Schlafhöhle", hint: "10 Holz + 10 Laub, dann setzen (Rechtsklick)", done: |g| g.stats.nest > 0, reward: &[(ItemId::Larvenbrei, 1)] },
    QuestDef { title: "Besuche Kuno den Kleiber", hint: "Er wohnt nahe deinem Startpunkt (blau auf der Karte)", done: |g| g.stats.traded > 0, reward: &[(ItemId::Bernstein, 2)] },
    QuestDef { title: "Trommle am Stamm", hint: "Festkrallen, dann F: Schockwelle", done: |g| g.stats.drums > 0, reward: &[(ItemId::Chitin, 4)] },
    QuestDef { title: "Schmiede den Bernsteinschnabel", hint: "Bernstein liegt glühend im Gestein", done: |g| g.player.beak >= 1, reward: &[(ItemId::Herzwurzel, 1)] },
    QuestDef { title: "Steige tief hinab (unter Höhe 20)", hint: "Folge Höhlen nach unten, nimm Fackeln mit", done: |g| g.stats.deep > 0, reward: &[(ItemId::Fackel, 10)] },
    QuestDef { title: "Besiege die Borkenkäfer-Königin", hint: "Borkenköder an der Oberfläche benutzen", done: |g| g.bosses[0], reward: &[(ItemId::Herzwurzel, 1)] },
    QuestDef { title: "Besiege Nachtschwinge", hint: "Mondfeder bei Nacht benutzen", done: |g| g.bosses[1], reward: &[(ItemId::Larvenbrei, 3)] },
    QuestDef { title: "Besiege den Erdwurm-Koloss", hint: "Wurmköder tief unter der Erde", done: |g| g.bosses[2], reward: &[(ItemId::Kristall, 6)] },
    QuestDef { title: "Besiege den Habichtkönig", hint: "Sturmfeder am Taghimmel", done: |g| g.bosses[3], reward: &[] },
];
