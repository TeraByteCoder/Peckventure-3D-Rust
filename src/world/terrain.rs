//! Deterministische Terrain-Funktionen für die durchgehende, düstere Urwald-Taiga:
//! realistische sanfte Hügel, gewundene Waldbäche und kleine, stille Waldseen.
//! Alle Abfragen sind unabhängig von geladenen Chunks und liefern überall dieselbe Welt.

use crate::data::blocks::BlockId;
use crate::engine::{f2, hash2};
use crate::world::{SEA, WY};

#[inline]
pub fn noise_seed(seed: u32) -> i32 {
    (seed % 10000) as i32
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn eval_stream_carve(s: i32, fx: f32, fz: f32, h: f32) -> (f32, bool) {
    // Gewundene Waldbäche in niedrigen bis mittleren Lagen
    let warp = (f2(fx / 135.0, fz / 135.0, s + 31, 2) - 0.5) * 0.42;
    let sn = (f2(fx / 150.0, fz / 150.0, s + 29, 3) + warp - 0.5).abs();
    let in_elev = 1.0 - smoothstep(42.0, 56.0, h);
    let carve = (1.0 - smoothstep(0.012, 0.036, sn)) * in_elev;
    (carve, carve > 0.35)
}

#[inline]
fn eval_lake_carve(s: i32, fx: f32, fz: f32, h: f32) -> (f32, bool) {
    // Kleine, gelegentliche, düstere Waldseen in Senken
    let ln = f2(fx / 92.0 + 19.0, fz / 92.0 - 13.0, s + 41, 2);
    let in_elev = 1.0 - smoothstep(40.0, 50.0, h);
    let carve = (1.0 - smoothstep(0.18, 0.26, ln)) * in_elev;
    (carve, carve > 0.35)
}

/// Berechnet Unterzone (0..5) und Geländehöhe in einem Durchgang.
#[inline]
pub fn biome_and_height(seed: u32, x: i32, z: i32) -> (usize, i32) {
    let s = noise_seed(seed);
    let fx = x as f32;
    let fz = z as f32;

    // Realistische, geschwungene Hügel (keine scharfen Block-Biome oder Plateaus)
    let broad = (f2(fx / 165.0, fz / 165.0, s, 4) - 0.5) * 34.0;
    let mid = (f2(fx / 68.0, fz / 68.0, s + 3, 3) - 0.5) * 14.0;
    let fine = (f2(fx / 24.0, fz / 24.0, s + 11, 2) - 0.5) * 3.5;
    let mut h = 42.0 + broad + mid + fine;

    // Bäche & kleine Waldseen organisch in die Täler schneiden
    let (stream_c, is_stream) = eval_stream_carve(s, fx, fz, h);
    if stream_c > 0.001 {
        let bed = SEA as f32 - 2.0 + (f2(fx / 18.0, fz / 18.0, s + 37, 2) - 0.5) * 1.4;
        h = h + (bed - h) * stream_c;
    }
    let (lake_c, is_lake) = eval_lake_carve(s, fx, fz, h);
    if lake_c > 0.001 {
        let bed = SEA as f32 - 4.0;
        h = h + (bed - h) * lake_c;
    }

    let hi = (h.round() as i32).clamp(6, WY as i32 - 58);

    // Einheits-Taiga mit subtilen Unterzonen für HUD-Namen & Dichte
    let b = if is_stream {
        5 // Bergbach
    } else if is_lake || hi <= SEA + 1 {
        3 // Ufergrund
    } else if f2(fx / 64.0, fz / 64.0, s + 13, 2) > 0.68 {
        4 // Farnlichtung
    } else if hi >= 52 {
        2 // Hochwald
    } else if f2(fx / 95.0, fz / 95.0, s + 7, 2) > 0.52 {
        1 // Nebelhang
    } else {
        0 // Urwald
    };

    (b, hi)
}

#[inline]
pub fn biome_at(seed: u32, x: i32, z: i32) -> usize {
    biome_and_height(seed, x, z).0
}

#[inline]
pub fn height_hi(seed: u32, x: i32, z: i32) -> i32 {
    biome_and_height(seed, x, z).1
}

#[inline]
pub fn is_beach(_seed: u32, _x: i32, _z: i32, _b: usize, _hi: i32) -> bool {
    // Keine hellen Sandstrände im düsteren Taiga-Urwald
    false
}

/// Block-ID des obersten Gelände-Blocks bei `y = hi`.
#[inline]
pub fn ground_block_at(seed: u32, x: i32, z: i32, _b: usize, hi: i32) -> u8 {
    if hi < SEA {
        let hv = hash2(x, z, 5);
        return if hv < 0.45 {
            BlockId::Mud as u8
        } else if hv < 0.80 {
            BlockId::Gravel as u8
        } else {
            BlockId::Clay as u8
        };
    }
    if hi <= SEA + 1 {
        return if hash2(x, z, 17) < 0.55 {
            BlockId::Mud as u8
        } else {
            BlockId::Gravel as u8
        };
    }
    let s = noise_seed(seed);
    let rocky = f2(x as f32 / 26.0, z as f32 / 26.0, s + 53, 2);
    if hi >= 60 && rocky > 0.55 {
        return if rocky > 0.72 { BlockId::Stone as u8 } else { BlockId::Gravel as u8 };
    }
    if rocky > 0.78 && hash2(x, z, 23) < 0.5 {
        return BlockId::Mud as u8;
    }
    if hash2(x, z, 19) < 0.22 {
        BlockId::Grass as u8
    } else {
        BlockId::Swampgrass as u8
    }
}

/// Sichtbarer oberster Terrainblock (Wasser bei Bächen/Seen, sonst Moos-/Waldboden).
#[inline]
pub fn top_block_id(seed: u32, x: i32, z: i32) -> u8 {
    let (b, hi) = biome_and_height(seed, x, z);
    if hi < SEA {
        BlockId::Water as u8
    } else {
        ground_block_at(seed, x, z, b, hi)
    }
}

pub fn compute_spawn(seed: u32) -> [i32; 3] {
    let mut rad = 0i32;
    while rad < 600 {
        let steps = (rad.max(4) as f32 * 2.0) as i32;
        for a in 0..steps {
            let ang = a as f32 / steps as f32 * std::f32::consts::TAU;
            let x = (ang.cos() * rad as f32).round() as i32;
            let z = (ang.sin() * rad as f32).round() as i32;
            let (b, hi) = biome_and_height(seed, x, z);
            if hi <= SEA + 2 { continue; }
            let id = ground_block_at(seed, x, z, b, hi);
            if tree_ok_top(id) {
                return [x, hi + 1, z];
            }
        }
        rad += 2;
    }
    let hi = height_hi(seed, 0, 0);
    [0, hi + 1, 0]
}

/// Prüft, ob ein Baumkandidat auf dieser Säule stehen darf.
#[inline]
pub fn tree_ok_top(top: u8) -> bool {
    top == BlockId::Grass as u8 || top == BlockId::Swampgrass as u8
}
