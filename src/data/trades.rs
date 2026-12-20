//! Kunos Angebote, Sprüche und 3D-Tipps (1:1 zu `3d/src/enemies.js` & `3d/src/main.js`).

use crate::data::items::ItemId;

#[derive(Clone, Copy, Debug)]
pub struct TradeDef {
    pub give: &'static [(ItemId, u32)],
    pub out: ItemId,
    pub count: u32,
    pub daily: bool,
}

pub const TRADES: [TradeDef; 9] = [
    TradeDef { give: &[(ItemId::Chitin, 5)], out: ItemId::Bernstein, count: 1, daily: false },
    TradeDef { give: &[(ItemId::Stachel, 3)], out: ItemId::Bernstein, count: 1, daily: false },
    TradeDef { give: &[(ItemId::Harz, 6)], out: ItemId::Bernstein, count: 1, daily: false },
    TradeDef { give: &[(ItemId::Eisen, 2)], out: ItemId::Bernstein, count: 1, daily: false },
    TradeDef { give: &[(ItemId::Bernstein, 1)], out: ItemId::Fackel, count: 8, daily: false },
    TradeDef { give: &[(ItemId::Bernstein, 2)], out: ItemId::Plattform, count: 12, daily: false },
    TradeDef { give: &[(ItemId::Bernstein, 3)], out: ItemId::Larvenbrei, count: 2, daily: false },
    TradeDef { give: &[(ItemId::Bernstein, 3)], out: ItemId::Nistplatz, count: 1, daily: false },
    TradeDef { give: &[(ItemId::Bernstein, 10)], out: ItemId::Herzwurzel, count: 1, daily: true },
];

pub const KUNO_LINES: &[&str] = &[
    "Bernstein gegen Fackeln - fairer geht es nicht!",
    "Ich laufe kopfüber den Stamm hinab. Du nicht, was?",
    "Nachts schlafe ich in meiner Höhle. Solltest du auch.",
    "Die Käferkönigin mag Borkenköder. Ganz sicher.",
    "Chitin, Stacheln, Harz - ich nehme alles!",
    "Tief unten soll ein Wurm so groß wie ein Baum hausen.",
    "Ein Kleiber verklebt sein Nest mit Lehm. Klug, oder?",
    "Herzwurzeln sind selten. Eine pro Tag, mehr gibt es nicht.",
    "Hast du die alten Spechthöhlen unter der Erde gesehen?",
    "Wenn du am Stamm trommelst, zittern alle Käfer!",
];

pub const TIPS: &[&str] = &[
    "Halte W an einem Stamm, um dich festzukrallen und zu klettern.",
    "Leertaste in der Luft: flattern. Halten: gleiten.",
    "Q schleudert deine Zunge: Larven aus Morschholz, Harz aus Stämmen.",
    "Pickst du einen Baum an der Wurzel, fällt der ganze Baum.",
    "Am Stamm lässt F eine Schockwelle durch den Wald rollen.",
    "Bernstein glüht im Gestein - er ist die Währung bei Kuno.",
    "Nachts kannst du in deiner Schlafhöhle bis zum Morgen schlafen.",
    "V wechselt in die Ich-Perspektive. Shift + Mausrad zoomt die Kamera.",
    "Goldkäfer fliehen - aber sie tragen Schätze.",
    "Tief unten leuchten Kristalle. Dafür brauchst du einen Eisenschnabel.",
];
