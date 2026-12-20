//! Voxy-ähnliche, grob generierte Fern-LOD-Ringe (bis ~3.168 Blöcke Sichtweite!).
//!
//! - Speichert KEINE Voll-Voxel außerhalb der spielbaren 384×384-Insel.
//! - Nutzt 4 konzentrische Mip-Ringe (`step = 8, 16, 32, 64`), parallel erzeugt.
//! - Gesamtbedarf: ~8–11 MB VRAM für eine 6.336 × 6.336 Blöcke große Landschaft!

use crate::engine::{f2, hash2};
use crate::world::{SEA, WX, WZ};

pub const LOD_FOG_FAR: f32 = 3072.0;
const WATER_TOP_Y: f32 = SEA as f32 + 0.875; // 30.875: exakt bündig mit mesher.rs!
const SKIRT_BOTTOM_Y: f32 = (SEA - 12) as f32;

/// Kompaktes 16-Byte-LOD-Vertex-Format.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LodVert {
    pub pos: [f32; 3],
    /// `[r, g, b, shade]` in sRGB 0..=255 (im Shader → linear).
    pub col: [u8; 4],
}

pub struct LodMesh {
    pub verts: Vec<LodVert>,
    pub indices: Vec<u32>,
    pub cell_count: usize,
}

#[derive(Clone, Copy)]
struct LodCell {
    top_y: f32,
    top_col: [u8; 3],
    side_col: [u8; 3],
    is_water: bool,
}

struct RingSpec {
    step: i32,
    /// Innerer Ausschnitt `[x0, z0, x1, z1]` (wird vom feineren Ring / der Spielwelt abgedeckt)
    in_box: [i32; 4],
    /// Äußere Grenzen `[x0, z0, x1, z1]`
    out_box: [i32; 4],
}

const RINGS: [RingSpec; 4] = [
    RingSpec { step: 8,  in_box: [0, 0, WX as i32, WZ as i32], out_box: [-288, -288, 672, 672] },
    RingSpec { step: 16, in_box: [-288, -288, 672, 672],       out_box: [-800, -800, 1184, 1184] },
    RingSpec { step: 32, in_box: [-800, -800, 1184, 1184],     out_box: [-1824, -1824, 2208, 2208] },
    RingSpec { step: 64, in_box: [-1824, -1824, 2208, 2208],   out_box: [-2976, -2976, 3360, 3360] },
];

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn sample_cell(x: i32, z: i32, step: i32, seed: u32) -> LodCell {
    let s = (seed % 10000) as i32;
    let fx = x as f32 + step as f32 * 0.5;
    let fz = z as f32 + step as f32 * 0.5;

    // Abstand zum Rand der spielbaren 384×384-Insel
    let dx_out = if fx < 0.0 { -fx } else if fx > WX as f32 { fx - WX as f32 } else { 0.0 };
    let dz_out = if fz < 0.0 { -fz } else if fz > WZ as f32 { fz - WZ as f32 } else { 0.0 };
    let d_out = (dx_out * dx_out + dz_out * dz_out).sqrt();

    // Gleiche Biome & Noise-Grundlage wie `world/gen.rs`
    let bn = f2(fx / 140.0, fz / 140.0, s + 7, 2);
    let bt = f2(fx / 90.0 + 50.0, fz / 90.0, s + 9, 2);
    let b = if bn > 0.62 { 2usize }
        else if bn < 0.36 { 3 }
        else if bt > 0.6 { 1 }
        else if bt < 0.38 { 4 }
        else if f2(fx / 60.0, fz / 60.0, s + 13, 2) > 0.66 { 5 }
        else { 0 };

    let mut h = 38.0
        + (f2(fx / 70.0, fz / 70.0, s, 4) - 0.5) * 26.0
        + (f2(fx / 22.0, fz / 22.0, s + 3, 2) - 0.5) * 7.0;
    if b == 2 {
        h += 8.0 + (f2(fx / 40.0, fz / 40.0, s + 5, 2) - 0.45).max(0.0) * 52.0;
    } else if b == 3 {
        h = 31.0 + (h - 38.0) * 0.25;
    }

    // Großräumige ferne Bergketten & Meeresarme für eine dramatische 3000m-Kulisse
    let macro_n = f2(fx / 520.0, fz / 520.0, s + 31, 3);
    let ridge = (f2(fx / 260.0 + 17.0, fz / 260.0 - 11.0, s + 43, 2) - 0.46).max(0.0) * 160.0;
    let continent = (macro_n - 0.48) * 95.0;
    let dist_blend = smoothstep(32.0, 210.0, d_out);
    let land_h = h + continent + ridge * smoothstep(0.45, 0.72, macro_n);
    // Natürlicher Wasserkanal rund um die spielbare Insel (nahtloser Übergang zum Inselrand!)
    let mut final_h = (SEA as f32 - 8.0) * (1.0 - dist_blend) + land_h * dist_blend;

    let rv = hash2(x.div_euclid(step), z.div_euclid(step), s + 77);
    let hi = final_h.round();

    if hi < SEA as f32 {
        let icy = b == 2 && d_out > 90.0 && rv > 0.35;
        return LodCell {
            top_y: WATER_TOP_Y,
            top_col: if icy { [168, 216, 240] } else { [54, 114, 186] },
            side_col: [44, 92, 152],
            is_water: !icy,
        };
    }

    // Dichte-gedämpfte Baumkronen-Struktur auf bewaldeten Hügeln
    let is_beach = hi <= (SEA + 1) as f32 && b != 3;
    let forest_patch = f2(fx / 36.0, fz / 36.0, s + 99, 2);
    let has_canopy = !is_beach && hi < 78.0 && b != 5 && forest_patch > 0.44 && rv > 0.25;
    if has_canopy && b != 3 {
        final_h += 2.0 + (rv * 4.0);
    }

    let top_y = (final_h.round()).max(WATER_TOP_Y + 0.125);
    let top_col = if is_beach {
        [216, 200, 138] // Sand
    } else if top_y > 92.0 || (b == 2 && top_y > 54.0) {
        [232, 240, 248] // Schnee
    } else if top_y > 76.0 {
        // Hochgebirgsfels mit leichtem Schneeanflug
        if rv > 0.55 { [176, 184, 194] } else { [112, 116, 126] }
    } else if has_canopy {
        match b {
            0 => if rv > 0.65 { [63, 138, 46] } else { [78, 152, 52] },     // Eiche
            1 => if rv > 0.5 { [140, 192, 74] } else { [108, 168, 60] },    // Birke
            2 => [43, 94, 72],                                               // Kiefer
            4 => if rv > 0.42 { [216, 116, 42] } else { [186, 102, 40] },   // Herbst
            _ => [79, 122, 58],                                              // Moor
        }
    } else {
        match b {
            2 if top_y > 48.0 => [196, 208, 220],
            3 => if rv > 0.5 { [79, 122, 58] } else { [78, 59, 44] },
            4 => [118, 150, 56],
            _ => [95, 168, 58],
        }
    };
    let side_col = if is_beach {
        [176, 160, 110]
    } else if top_y > 76.0 {
        [102, 106, 116] // Felswand
    } else {
        [112, 82, 58]   // Erde/Hangkante
    };

    LodCell { top_y, top_col, side_col, is_water: false }
}

#[inline]
fn push_quad(verts: &mut Vec<LodVert>, indices: &mut Vec<u32>, p: [[f32; 3]; 4], col: [u8; 3], shade: u8) {
    let base = verts.len() as u32;
    let c = [col[0], col[1], col[2], shade];
    for pos in p {
        verts.push(LodVert { pos, col: c });
    }
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Erzeugt alle 4 Voxy-ähnlichen LOD-Ringe parallel (typisch ~8–15 ms auf 12 Threads).
pub fn build_lod_mesh(seed: u32) -> LodMesh {
    let ring_meshes: Vec<(Vec<LodVert>, Vec<u32>, usize)> = std::thread::scope(|sc| {
        let handles: Vec<_> = RINGS
            .iter()
            .map(|r| {
                sc.spawn(move || {
                    let s = r.step;
                    let nx = ((r.out_box[2] - r.out_box[0]) / s) as usize;
                    let nz = ((r.out_box[3] - r.out_box[1]) / s) as usize;
                    let mut grid = Vec::with_capacity(nx * nz);
                    let mut active = Vec::with_capacity(nx * nz);

                    for gz in 0..nz {
                        let z = r.out_box[1] + gz as i32 * s;
                        for gx in 0..nx {
                            let x = r.out_box[0] + gx as i32 * s;
                            let inside_inner = x >= r.in_box[0]
                                && x < r.in_box[2]
                                && z >= r.in_box[1]
                                && z < r.in_box[3];
                            active.push(!inside_inner);
                            if inside_inner {
                                grid.push(LodCell { top_y: SKIRT_BOTTOM_Y, top_col: [0; 3], side_col: [0; 3], is_water: false });
                            } else {
                                grid.push(sample_cell(x, z, s, seed));
                            }
                        }
                    }

                    let mut verts = Vec::with_capacity(nx * nz * 8);
                    let mut indices = Vec::with_capacity(nx * nz * 12);
                    let mut cell_count = 0usize;
                    let sf = s as f32;

                    for gz in 0..nz {
                        let z0 = (r.out_box[1] + gz as i32 * s) as f32;
                        let z1 = z0 + sf;
                        for gx in 0..nx {
                            let idx = gz * nx + gx;
                            if !active[idx] {
                                continue;
                            }
                            cell_count += 1;
                            let c = grid[idx];
                            let x0 = (r.out_box[0] + gx as i32 * s) as f32;
                            let x1 = x0 + sf;
                            let y1 = c.top_y;

                            // Obere Fläche (+Y, CCW)
                            push_quad(
                                &mut verts,
                                &mut indices,
                                [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                                c.top_col,
                                255,
                            );

                            if c.is_water {
                                continue;
                            }

                            let neighbor_y = |ngx: isize, ngz: isize| -> f32 {
                                if ngx < 0 || ngz < 0 || ngx >= nx as isize || ngz >= nz as isize {
                                    return SKIRT_BOTTOM_Y;
                                }
                                let ni = ngz as usize * nx + ngx as usize;
                                if !active[ni] {
                                    // Nahtlose Schürze zum feineren inneren Ring / zur Spielinsel
                                    return SKIRT_BOTTOM_Y;
                                }
                                grid[ni].top_y
                            };

                            let ny_px = neighbor_y(gx as isize + 1, gz as isize);
                            let ny_mx = neighbor_y(gx as isize - 1, gz as isize);
                            let ny_pz = neighbor_y(gx as isize, gz as isize + 1);
                            let ny_mz = neighbor_y(gx as isize, gz as isize - 1);

                            let pick_side = |y0: f32| -> [u8; 3] {
                                if y1 - y0 >= 6.0 { [102, 106, 116] } else { c.side_col }
                            };

                            if y1 > ny_px {
                                push_quad(
                                    &mut verts, &mut indices,
                                    [[x1, ny_px, z1], [x1, ny_px, z0], [x1, y1, z0], [x1, y1, z1]],
                                    pick_side(ny_px), 209,
                                );
                            }
                            if y1 > ny_mx {
                                push_quad(
                                    &mut verts, &mut indices,
                                    [[x0, ny_mx, z0], [x0, ny_mx, z1], [x0, y1, z1], [x0, y1, z0]],
                                    pick_side(ny_mx), 209,
                                );
                            }
                            if y1 > ny_pz {
                                push_quad(
                                    &mut verts, &mut indices,
                                    [[x0, ny_pz, z1], [x1, ny_pz, z1], [x1, y1, z1], [x0, y1, z1]],
                                    pick_side(ny_pz), 179,
                                );
                            }
                            if y1 > ny_mz {
                                push_quad(
                                    &mut verts, &mut indices,
                                    [[x1, ny_mz, z0], [x0, ny_mz, z0], [x0, y1, z0], [x1, y1, z0]],
                                    pick_side(ny_mz), 179,
                                );
                            }
                        }
                    }

                    (verts, indices, cell_count)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let total_v: usize = ring_meshes.iter().map(|m| m.0.len()).sum();
    let total_i: usize = ring_meshes.iter().map(|m| m.1.len()).sum();
    let total_c: usize = ring_meshes.iter().map(|m| m.2).sum();
    let mut verts = Vec::with_capacity(total_v);
    let mut indices = Vec::with_capacity(total_i);
    for (rv, ri, _) in ring_meshes {
        let off = verts.len() as u32;
        verts.extend_from_slice(&rv);
        indices.extend(ri.into_iter().map(|i| i + off));
    }

    LodMesh { verts, indices, cell_count: total_c }
}
