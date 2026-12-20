//! 18 3D-Erfolge (1:1 zu `ACH3` in `3d/src/ui3.js`).

use crate::game::GameState;

pub struct AchievementDef {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub done: fn(&GameState) -> bool,
}

pub const ACHIEVEMENTS: [AchievementDef; 18] = [
    AchievementDef { id: "pick", name: "Erster Pick", desc: "Picke deinen ersten Block ab.", done: |g| g.stats.broke >= 1 },
    AchievementDef { id: "wood", name: "Holzwurm", desc: "Picke 150 Holzblöcke.", done: |g| g.stats.wood >= 150 },
    AchievementDef { id: "fell", name: "Holzfäller", desc: "Fälle 10 Bäume an der Wurzel.", done: |g| g.stats.felled >= 10 },
    AchievementDef { id: "night", name: "Nachtschwärmer", desc: "Überstehe deine erste Nacht.", done: |g| g.stats.days >= 1 },
    AchievementDef { id: "deep", name: "Tiefbohrer", desc: "Steige unter Höhe 10 hinab.", done: |g| g.stats.deep10 > 0 },
    AchievementDef { id: "nest", name: "Nesträuber", desc: "Plündere 10 Vogelnester.", done: |g| g.stats.nests >= 10 },
    AchievementDef { id: "drum", name: "Trommelwirbel", desc: "Besiege 10 Gegner mit der Schockwelle.", done: |g| g.stats.drum_kills >= 10 },
    AchievementDef { id: "tongue", name: "Lange Zunge", desc: "Triff 25 Mal mit der Zunge.", done: |g| g.stats.tongue >= 25 },
    AchievementDef { id: "glide", name: "Segelflieger", desc: "Gleite 30 Sekunden am Stück.", done: |g| g.stats.glide_max >= 1800 },
    AchievementDef { id: "hunt", name: "Waldwächter", desc: "Besiege 100 Gegner.", done: |g| g.kills >= 100 },
    AchievementDef { id: "gold", name: "Goldrausch", desc: "Fange einen Goldkäfer.", done: |g| g.stats.gold >= 1 },
    AchievementDef { id: "trade", name: "Handelsvogel", desc: "Tausche 10 Mal bei Kuno.", done: |g| g.stats.traded >= 10 },
    AchievementDef { id: "sleep", name: "Siebenschläfer", desc: "Verschlafe 3 Nächte.", done: |g| g.stats.slept >= 3 },
    AchievementDef { id: "queen", name: "Königsmörder", desc: "Besiege die Borkenkäfer-Königin.", done: |g| g.bosses[0] },
    AchievementDef { id: "owl", name: "Lichtbringer", desc: "Besiege Nachtschwinge.", done: |g| g.bosses[1] },
    AchievementDef { id: "worm", name: "Wurmfänger", desc: "Besiege den Erdwurm-Koloss.", done: |g| g.bosses[2] },
    AchievementDef { id: "hawk", name: "Herr der Lüfte", desc: "Besiege den Habichtkönig.", done: |g| g.bosses[3] },
    AchievementDef { id: "star", name: "Sternschnabel", desc: "Stelle den Sternschnabel her.", done: |g| g.player.beak >= 4 },
];
