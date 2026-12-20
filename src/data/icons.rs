//! Item-Icons (Pixel-Icons + isometrische 3D-Block-Icons), Herzen & Cursor in einem einzigen GPU-Atlas!

use crate::data::items::{ItemId, UpgradeKind, ARMORS, BEAKS, ITEMS, WINGS};
use crate::data::textures::TextureAtlas;
use crate::engine::Color;
use std::collections::HashMap;

const CELL: usize = 16;
const COLS: usize = 16;

fn base_pal(ch: char) -> Option<Color> {
    Some(match ch {
        'K' => Color::hex("#1c1a22"), 'k' => Color::hex("#3a3644"), 'W' => Color::hex("#f4f1e8"),
        'R' => Color::hex("#d33a2c"), 'r' => Color::hex("#8e2a20"), 'O' => Color::hex("#e8902c"),
        'o' => Color::hex("#b5601a"), 'Y' => Color::hex("#f2d16b"), 'y' => Color::hex("#c9a23a"),
        'G' => Color::hex("#5fa83a"), 'g' => Color::hex("#3a6e2a"), 'B' => Color::hex("#7a4a2a"),
        'b' => Color::hex("#4e2e1a"), 'T' => Color::hex("#a0703f"), 't' => Color::hex("#6b4428"),
        'S' => Color::hex("#8a8d96"), 's' => Color::hex("#5a5c66"), 'C' => Color::hex("#7fe0ff"),
        'c' => Color::hex("#3a8cc0"), 'P' => Color::hex("#9a6bd0"), 'p' => Color::hex("#5c3a8a"),
        'I' => Color::hex("#d9cbbd"), 'i' => Color::hex("#8d7a6e"), 'N' => Color::hex("#e6d6b4"),
        'M' => Color::hex("#ff9ad0"), 'D' => Color::hex("#2a2030"), 'L' => Color::hex("#b9e86b"),
        'e' => Color::hex("#0b0a10"), 'n' => Color::hex("#c4b08a"), 'w' => Color::hex("#cfe8ff"),
        'x' => Color::hex("#4a3a52"), 'X' => Color::hex("#6b5878"), 'E' => Color::hex("#ff5a4a"),
        'Z' => Color::hex("#9ad0ff"), _ => return None,
    })
}

const ICON_MAPS: &[(&str, &[&str])] = &[
    ("harz", &["...O....", "...OO...", "..OYO...", "..OYOO..", ".OYYOOo.", ".OYOOoo.", "..OOoo..", "........"]),
    ("bernstein", &["........", "..OOOO..", ".OYYOOo.", ".OYOOoo.", ".OOOOoo.", "..oooo..", "...oo...", "........"]),
    ("eisen", &["........", "...II...", "..IWIi..", ".IIIiii.", ".IiIiii.", "..iiii..", "........", "........"]),
    ("kristall", &["....C...", "...CW...", "..CCWC..", ".cCCWCC.", ".cCCCCc.", "..cCCc..", "...cc...", "........"]),
    ("chitin", &["........", "..bBBb..", ".bBTTBb.", ".BTBBTB.", ".BBTTBB.", "..BBBB..", "...bb...", "........"]),
    ("stachel", &[".......K", "......KK", ".....KY.", "....KY..", "...YK...", "..YK....", ".YK.....", "........"]),
    ("flughaut", &["........", "p......p", "pP....Pp", "pPP..PPp", "pPPPPPPp", ".pPPPPp.", "..p..p..", "........"]),
    ("schuppe", &["........", "..gGG...", ".gGLGG..", ".GLGGGg.", ".GGGGgg.", "..gGgg..", "...gg...", "........"]),
    ("marderzahn", &["........", "..WWWW..", "..WWWN..", "..WWNN..", "...WN...", "...WN...", "....N...", "........"]),
    ("seide", &["........", "..WWWW..", ".WSWWSW.", ".WWWWWW.", ".WSWWSW.", "..WWWW..", "........", "........"]),
    ("eulenfeder", &["......B.", ".....BN.", "....BNB.", "...BNB..", "..BNB...", ".BNB....", ".b......", "b......."]),
    ("wurmherz", &["........", ".RR.RR..", "RMRRRRR.", "RRRRRRR.", ".RRRRr..", "..RRr...", "...r....", "........"]),
    ("herzwurzel", &[".RR.RR..", "RMRRRRR.", "RRRRRRR.", ".RRRRr..", "..RRr...", "...B....", "..B.B...", ".B...B.."]),
    ("kaeferkrone", &["........", "Y..Y..Y.", "YY.Y.YY.", "YYYYYYY.", "YRYPYRY.", "yyyyyyy.", "........", "........"]),
    ("krone", &["...C....", "Y..Y..Y.", "YY.Y.YY.", "YYYYYYY.", "YCYWYCY.", "yyyyyyy.", "........", "........"]),
    ("larve", &["........", "...NNN..", "..NWNWN.", ".NWNN.Nb", ".NWN....", ".NWNN...", "..NNNNN.", "........"]),
    ("beere", &["....G...", "...Gg...", ".RR.RR..", "RMRrRMR.", "RRRrRRR.", ".rR.Rr..", "..RRR...", "...r...."]),
    ("larvenbrei", &["........", "........", ".NNNNNN.", "TNWNNWNT", "TTTTTTTT", ".tTTTTt.", "..tttt..", "........"]),
    ("borkenkoeder", &["........", "..NNN...", ".tBtBt..", "tBNBtBt.", "tBtBNBt.", ".tBtBt..", "..ttt...", "........"]),
    ("mondfeder", &["......W.", ".....WZ.", "....WZW.", "...WZW..", "..WZW...", ".WZW....", ".S......", "S......."]),
    ("wurmkoeder", &["...SS...", "..S..S..", ".....S..", "..R..S..", ".RMR.S..", ".R.RSS..", "..RR....", "........"]),
    ("sturmfeder", &["......C.", ".....CW.", "....CWY.", "...CWYc.", "..CYWc..", ".CWc....", ".c......", "c......."]),
    ("fackel", &["...Y....", "..YOY...", "..OYO...", "...O....", "...T....", "...T....", "...t....", "...t...."]),
    ("nistplatz", &["........", "........", "...WW...", "..WNNW..", "BTBTBTB.", "TBTBTBT.", ".bBbBb..", "........"]),
    ("leuchtpilz", &["........", "..CCCC..", ".CWCCWC.", ".cCCCCc.", "...WW...", "...WN...", "..WWNN..", "........"]),
    ("pilz", &["..RRRR..", ".RWRRWR.", "RRRRRRRR", "...NN...", "...NN...", "...NN...", "..NNNN..", "........"]),
];

const ICON_BEAK: &[&str] = &["........", "........", ".KK.....", ".KXXX...", ".KXXXXX.", ".KXXX...", ".KK.....", "........"];
const ICON_FEATHER: &[&str] = &["......X.", ".....XW.", "....XWX.", "...XWX..", "..XWX...", ".XWX....", ".k......", "k......."];
const ICON_WING: &[&str] = &["........", "X.......", "XX......", "XWX.....", "XXWX....", ".XXWXX..", "..XXXXXX", "........"];
const HEART_ROWS: &[&str] = &[".KK.KK.", "KRRKRRK", "KRWRRRK", "KRRRRRK", ".KRRRK.", "..KRK..", "...K..."];
const CURSOR_ROWS: &[&str] = &["K.....", "KK....", "KWK...", "KWWK..", "KWWWK.", "KWWKKK", "KKWK..", "..KK.."];

#[derive(Clone, Copy)]
pub struct IconUv {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

pub struct IconAtlas {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub map: HashMap<String, IconUv>,
    pub drop_sprites: Vec<[u8; CELL * CELL * 4]>,
}

impl IconAtlas {
    pub fn build(tex_atlas: &TextureAtlas) -> Self {
        let total = 64usize; // reichlich Platz für 40 Items + Upgrades + Herzen + Cursor
        let rows = (total + COLS - 1) / COLS;
        let w = COLS * CELL;
        let h = rows * CELL;
        let mut rgba = vec![0u8; w * h * 4];
        let mut map = HashMap::new();
        let mut next = 0usize;

        let put_cell = |rgba: &mut [u8], slot: usize, cell: &[u8; CELL * CELL * 4]| {
            let cx = (slot % COLS) * CELL;
            let cy = (slot / COLS) * CELL;
            for y in 0..CELL {
                let s = y * CELL * 4;
                let d = ((cy + y) * w + cx) * 4;
                rgba[d..d + CELL * 4].copy_from_slice(&cell[s..s + CELL * 4]);
            }
            let u0 = cx as f32 / w as f32;
            let v0 = cy as f32 / h as f32;
            let u1 = (cx + CELL) as f32 / w as f32;
            let v1 = (cy + CELL) as f32 / h as f32;
            IconUv { u0, v0, u1, v1 }
        };

        let mut drop_sprites = vec![[0u8; CELL * CELL * 4]; ItemId::COUNT];

        // Alle Items
        for (idx, def) in ITEMS.iter().enumerate() {
            let mut cell = [0u8; CELL * CELL * 4];
            if let Some((_, rows)) = ICON_MAPS.iter().find(|(k, _)| *k == def.key) {
                raster_8x8_2x(&mut cell, rows, base_pal);
            } else if let Some(bid) = def.tile {
                let bdef = bid.def();
                raster_iso_block(&mut cell, tex_atlas, bdef.tex[0], bdef.tex[1]);
            }
            drop_sprites[idx] = cell;
            let uv = put_cell(&mut rgba, next, &cell);
            map.insert(def.key.to_string(), uv);
            next += 1;
        }

        // Upgrades
        for (t, b) in BEAKS.iter().enumerate() {
            let mut cell = [0u8; CELL * CELL * 4];
            let xc = b.col;
            let wc = xc.mix(Color::WHITE, 0.5);
            raster_8x8_2x(&mut cell, ICON_BEAK, |c| if c == 'X' { Some(xc) } else if c == 'W' { Some(wc) } else { base_pal(c) });
            map.insert(format!("upg_beak_{t}"), put_cell(&mut rgba, next, &cell));
            next += 1;
        }
        for (t, a) in ARMORS.iter().enumerate() {
            let mut cell = [0u8; CELL * CELL * 4];
            let xc = a.col;
            let wc = xc.mix(Color::WHITE, 0.5);
            raster_8x8_2x(&mut cell, ICON_FEATHER, |c| if c == 'X' { Some(xc) } else if c == 'W' { Some(wc) } else { base_pal(c) });
            map.insert(format!("upg_armor_{t}"), put_cell(&mut rgba, next, &cell));
            next += 1;
        }
        for (t, wg) in WINGS.iter().enumerate() {
            let mut cell = [0u8; CELL * CELL * 4];
            let xc = wg.col;
            let wc = xc.mix(Color::WHITE, 0.5);
            raster_8x8_2x(&mut cell, ICON_WING, |c| if c == 'X' { Some(xc) } else if c == 'W' { Some(wc) } else { base_pal(c) });
            map.insert(format!("upg_wings_{t}"), put_cell(&mut rgba, next, &cell));
            next += 1;
        }

        // Herzen (7x7 oben links in 16x16 Zelle)
        let mut h_full = [0u8; CELL * CELL * 4];
        raster_raw(&mut h_full, HEART_ROWS, |c| match c { 'K' => Some(Color::hex("#1a0808")), 'R' => Some(Color::hex("#e0303a")), 'W' => Some(Color::hex("#ffb0b8")), _ => None });
        let slot_hf = next; next += 1;
        let cx = (slot_hf % COLS) * CELL; let cy = (slot_hf / COLS) * CELL;
        for y in 0..CELL { let s = y * CELL * 4; let d = ((cy + y) * w + cx) * 4; rgba[d..d + CELL * 4].copy_from_slice(&h_full[s..s + CELL * 4]); }
        map.insert("heart_full".to_string(), IconUv { u0: cx as f32 / w as f32, v0: cy as f32 / h as f32, u1: (cx + 7) as f32 / w as f32, v1: (cy + 7) as f32 / h as f32 });

        let mut h_emp = [0u8; CELL * CELL * 4];
        raster_raw(&mut h_emp, HEART_ROWS, |c| match c { 'K' => Some(Color::hex("#1a0808")), 'R' => Some(Color::hex("#3a1418")), 'W' => Some(Color::hex("#4a1c20")), _ => None });
        let slot_he = next; next += 1;
        let cx = (slot_he % COLS) * CELL; let cy = (slot_he / COLS) * CELL;
        for y in 0..CELL { let s = y * CELL * 4; let d = ((cy + y) * w + cx) * 4; rgba[d..d + CELL * 4].copy_from_slice(&h_emp[s..s + CELL * 4]); }
        map.insert("heart_empty".to_string(), IconUv { u0: cx as f32 / w as f32, v0: cy as f32 / h as f32, u1: (cx + 7) as f32 / w as f32, v1: (cy + 7) as f32 / h as f32 });

        let mut cur = [0u8; CELL * CELL * 4];
        raster_raw(&mut cur, CURSOR_ROWS, |c| match c { 'K' => Some(Color::hex("#1a0c06")), 'W' => Some(Color::hex("#f3e3c3")), _ => None });
        let slot_c = next;
        let cx = (slot_c % COLS) * CELL; let cy = (slot_c / COLS) * CELL;
        for y in 0..CELL { let s = y * CELL * 4; let d = ((cy + y) * w + cx) * 4; rgba[d..d + CELL * 4].copy_from_slice(&cur[s..s + CELL * 4]); }
        map.insert("cursor".to_string(), IconUv { u0: cx as f32 / w as f32, v0: cy as f32 / h as f32, u1: (cx + 6) as f32 / w as f32, v1: (cy + 8) as f32 / h as f32 });

        Self { w: w as u32, h: h as u32, rgba, map, drop_sprites }
    }

    pub fn item(&self, id: ItemId) -> IconUv {
        self.map.get(id.as_str()).copied().unwrap()
    }

    pub fn upg(&self, kind: UpgradeKind, tier: usize) -> IconUv {
        let k = match kind {
            UpgradeKind::Beak => format!("upg_beak_{tier}"),
            UpgradeKind::Armor => format!("upg_armor_{tier}"),
            UpgradeKind::Wings => format!("upg_wings_{tier}"),
        };
        self.map.get(&k).copied().unwrap()
    }
}

fn raster_raw<F: Fn(char) -> Option<Color>>(cell: &mut [u8; CELL * CELL * 4], rows: &[&str], pal: F) {
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if x >= CELL || y >= CELL { continue; }
            if let Some(c) = pal(ch) {
                let k = (y * CELL + x) * 4;
                cell[k] = c.r(); cell[k + 1] = c.g(); cell[k + 2] = c.b(); cell[k + 3] = 255;
            }
        }
    }
}

fn raster_8x8_2x<F: Fn(char) -> Option<Color>>(cell: &mut [u8; CELL * CELL * 4], rows: &[&str], pal: F) {
    for (y, row) in rows.iter().enumerate().take(8) {
        for (x, ch) in row.chars().enumerate().take(8) {
            if let Some(c) = pal(ch) {
                for dy in 0..2 {
                    for dx in 0..2 {
                        let k = ((y * 2 + dy) * CELL + (x * 2 + dx)) * 4;
                        cell[k] = c.r(); cell[k + 1] = c.g(); cell[k + 2] = c.b(); cell[k + 3] = 255;
                    }
                }
            }
        }
    }
}

fn raster_iso_block(cell: &mut [u8; CELL * CELL * 4], atlas: &TextureAtlas, top_name: &str, side_name: &str) {
    let put = |cell: &mut [u8; CELL * CELL * 4], x: i32, y: i32, col: [f32; 4], f: f32| {
        if !(0..16).contains(&x) || !(0..16).contains(&y) || col[3] < 0.5 { return; }
        let k = (y as usize * CELL + x as usize) * 4;
        cell[k] = (col[0] * f).clamp(0.0, 255.0) as u8;
        cell[k + 1] = (col[1] * f).clamp(0.0, 255.0) as u8;
        cell[k + 2] = (col[2] * f).clamp(0.0, 255.0) as u8;
        cell[k + 3] = 255;
    };
    let top = &atlas.textures[atlas.layer(top_name) as usize];
    let side = &atlas.textures[atlas.layer(side_name) as usize];
    if top_name == side_name
        && matches!(top_name, "tallgrass" | "flower" | "bush" | "glowshroom" | "heartroot" | "lootnest" | "torch" | "fern" | "mushroom" | "platform")
    {
        for y in 0..16 { for x in 0..16 { put(cell, x as i32, y as i32, top.get(x, y), 1.0); } }
    } else {
        for v in 0..16 {
            for u in 0..16 {
                let p = top.get(u, v);
                let x = (8.0 + (u as f32 - v as f32) * 0.5).round() as i32;
                let y = (1.0 + (u as f32 + v as f32) * 0.25).round() as i32;
                put(cell, x, y, p, 1.05);
                put(cell, x - 1, y, p, 1.05);
            }
        }
        for v in 0..16 {
            for u in 0..16 {
                let p = side.get(u, v);
                let xl = (u as f32 * 0.5).round() as i32;
                let yl = (5.0 + u as f32 * 0.25 + v as f32 * 0.5).round() as i32;
                put(cell, xl, yl, p, 0.78);
                let xr = (8.0 + u as f32 * 0.5).round() as i32;
                let yr = (9.0 - u as f32 * 0.25 + v as f32 * 0.5).round() as i32;
                put(cell, xr, yr, p, 0.6);
            }
        }
    }
}
