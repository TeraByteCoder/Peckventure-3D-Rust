//! Dynamische, spielerzentrierte Fern-LOD-Ringe um das geladene Chunk-Quadrat.
//! Nutzt exakt dieselben deterministischen Terrain-Funktionen wie `world/terrain.rs`.
//! Die Ringe sind fein aufgelöste, texturierte Höhenfelder mit Baum-Impostoren und
//! Waldkronen-Flächen, damit sie am Chunk-Rand nahtlos wie echte Welt wirken.

use crate::data::blocks::BlockId;
use crate::engine::{f2, hash2, Rng};
use crate::world::mesher::TexLookup;
use crate::world::terrain;
use crate::world::{BIOMES, SEA, TreeKind};

pub const LOD_FOG_FAR: f32 = 3072.0;
const WATER_TOP_Y: f32 = SEA as f32 + 0.875;
const STEPS: [i32; 6] = [2, 4, 8, 16, 32, 64];
const BANDS: [i32; 6] = [64, 128, 256, 512, 1024, 1280];
const TREE_MAX_STEP: i32 = 8;
const CANOPY_MIN_STEP: i32 = 16;

/// Kompaktes 20-Byte-LOD-Vertex-Format.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LodVert {
    pub pos: [f32; 3],
    /// R = Seiten-Textur-Layer, A = Shade (nur Bäume/Kronen relevant).
    pub col: [u8; 4],
    /// Textur-Array-Layer (Oberseite).
    pub layer: u8,
    /// `1` = Wasser (Transparenz/Fresnel), `2` = Baum, `4` = Kronenfläche.
    pub flags: u8,
    pub _pad: [u8; 2],
}

pub struct LodMesh {
    pub verts: Vec<LodVert>,
    /// Erst opake Indizes, danach Wasser-Indizes (für getrennte Draw-Passes).
    pub indices: Vec<u32>,
    pub opaque_idx_count: u32,
    pub cell_count: usize,
}

#[derive(Clone, Copy)]
struct RingSpec {
    step: i32,
    in_box: [i32; 4],
    out_box: [i32; 4],
}

struct RingMesh {
    verts: Vec<LodVert>,
    opaque: Vec<u32>,
    water: Vec<u32>,
    cells: usize,
}

#[inline]
fn align_up(v: i32, a: i32) -> i32 {
    let r = v.rem_euclid(a);
    if r == 0 { v } else { v + (a - r) }
}

#[inline]
fn align_down(v: i32, a: i32) -> i32 {
    let r = v.rem_euclid(a);
    if r == 0 { v } else { v - r }
}

fn make_rings(hole_box: [i32; 4]) -> Vec<RingSpec> {
    let mut rings = Vec::with_capacity(STEPS.len());
    let mut inner = hole_box;
    for k in 0..STEPS.len() {
        let s = STEPS[k];
        let grow = BANDS[k];
        let align = if k + 1 < STEPS.len() { STEPS[k + 1] } else { s };
        let outer = [
            align_down(inner[0] - grow, align),
            align_down(inner[1] - grow, align),
            align_up(inner[2] + grow, align),
            align_up(inner[3] + grow, align),
        ];
        rings.push(RingSpec { step: s, in_box: inner, out_box: outer });
        inner = outer;
    }
    rings
}

#[inline]
fn leaf_block(kind: TreeKind) -> Option<BlockId> {
    match kind {
        TreeKind::Oak => Some(BlockId::Leaves),
        TreeKind::Birch => Some(BlockId::Birchleaf),
        TreeKind::Pine => Some(BlockId::Pineleaf),
        TreeKind::Autumn => Some(BlockId::Autumnleaf),
        TreeKind::Dead => None,
    }
}

#[inline]
fn forest_cover(seed: u32, x: i32, z: i32, b: usize, hi: i32, ground: u8) -> f32 {
    if hi < SEA || !terrain::tree_ok_top(ground) {
        return 0.0;
    }
    if matches!(BIOMES[b].tree, TreeKind::Dead) {
        return 0.0;
    }
    let s = terrain::noise_seed(seed);
    let patch = f2(x as f32 / 30.0, z as f32 / 30.0, s + 99, 2);
    let dens = BIOMES[b].trees * (0.6 + patch * 0.9);
    (dens * 38.0).clamp(0.0, 1.0)
}

#[inline]
fn vtx(pos: [f32; 3], layer: u8, side: u8, flags: u8, shade: u8) -> LodVert {
    LodVert { pos, col: [side, 255, 255, shade], layer, flags, _pad: [0; 2] }
}

fn add_box(
    verts: &mut Vec<LodVert>,
    idx: &mut Vec<u32>,
    x0: f32,
    y0: f32,
    z0: f32,
    x1: f32,
    y1: f32,
    z1: f32,
    layer: u8,
    flags: u8,
    shade: u8,
) {
    if x1 <= x0 || y1 <= y0 || z1 <= z0 {
        return;
    }
    let b = verts.len() as u32;
    for pos in [
        [x0, y0, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y0, z0],
        [x0, y1, z0],
        [x0, y1, z1],
        [x1, y1, z1],
        [x1, y1, z0],
    ] {
        verts.push(vtx(pos, layer, layer, flags, shade));
    }
    const QUAD_INDICES: [u32; 30] = [
        4, 5, 6, 4, 6, 7, // oben
        2, 3, 7, 2, 7, 6, // +X
        0, 1, 5, 0, 5, 4, // -X
        1, 2, 6, 1, 6, 5, // +Z
        3, 0, 4, 3, 4, 7, // -Z
    ];
    idx.extend(QUAD_INDICES.iter().map(|&i| b + i));
}

fn add_tree(
    verts: &mut Vec<LodVert>,
    idx: &mut Vec<u32>,
    tx: f32,
    base_y: f32,
    tz: f32,
    kind: TreeKind,
    r: &mut Rng,
    tex: &TexLookup,
) {
    let (trunk_id, leaf_id, h, big, canopy) = match kind {
        TreeKind::Oak | TreeKind::Autumn => {
            let big = r.chance(0.18);
            let h = if big { 9 + r.usize(4) as i32 } else { 5 + r.usize(3) as i32 };
            let leaf = if matches!(kind, TreeKind::Autumn) && r.chance(0.3) {
                BlockId::Leaves
            } else {
                leaf_block(kind).unwrap()
            };
            (BlockId::Trunk, Some(leaf), h, big, if big { 4.2 } else { 2.8 })
        }
        TreeKind::Birch => (BlockId::Birch, Some(BlockId::Birchleaf), 6 + r.usize(3) as i32, false, 2.1),
        TreeKind::Pine => (BlockId::Pine, Some(BlockId::Pineleaf), 30 + r.usize(21) as i32, true, 5.2),
        TreeKind::Dead => (BlockId::Rotwood, None, 18 + r.usize(16) as i32, false, 0.0),
    };
    let hf = h as f32;
    let trunk_layer = tex.layers[trunk_id as usize][1];
    let tw = if big { 0.85 } else { 0.47 };

    // Voxel-artiger Stamm als 4-seitiger Kasten statt dünner gekreuzter Quads.
    add_box(
        verts, idx,
        tx - tw, base_y - 0.05, tz - tw,
        tx + tw, base_y + hf, tz + tw,
        trunk_layer, 2, 245,
    );

    let Some(leaf_id) = leaf_id else {
        for a in 0..2 {
            let dir = if r.chance(0.5) { 1.0 } else { -1.0 };
            let by = base_y + hf - 2.0 - a as f32 * 2.0;
            add_box(
                verts, idx,
                tx + dir * 0.45, by - 0.2, tz - 0.3,
                tx + dir * 1.65, by + 0.55, tz + 0.3,
                trunk_layer, 2, 245,
            );
            add_box(
                verts, idx,
                tx + dir * 1.55, by + 0.35, tz - 0.3,
                tx + dir * 2.55, by + 1.1, tz + 0.3,
                trunk_layer, 2, 250,
            );
        }
        return;
    };
    let layer = tex.layers[leaf_id as usize][1];

    match kind {
        TreeKind::Pine => {
            add_box(
                verts, idx,
                tx - canopy, base_y + hf * 0.34, tz - canopy,
                tx + canopy, base_y + hf * 0.62, tz + canopy,
                layer, 2, 240,
            );
            let r2 = canopy * 0.74;
            add_box(
                verts, idx,
                tx - r2, base_y + hf * 0.56, tz - r2,
                tx + r2, base_y + hf * 0.84, tz + r2,
                layer, 2, 248,
            );
            let r3 = canopy * 0.44;
            add_box(
                verts, idx,
                tx - r3, base_y + hf * 0.78, tz - r3,
                tx + r3, base_y + hf * 1.06, tz + r3,
                layer, 2, 255,
            );
        }
        TreeKind::Birch => {
            let cy = base_y + hf - 1.0;
            add_box(
                verts, idx,
                tx - canopy, cy - 2.4, tz - canopy,
                tx + canopy, cy + 1.8, tz + canopy,
                layer, 2, 245,
            );
            let r = canopy * 0.62;
            add_box(
                verts, idx,
                tx - r, cy + 1.5, tz - r,
                tx + r, cy + 3.2, tz + r,
                layer, 2, 255,
            );
        }
        TreeKind::Dead => {}
        _ => {
            let cy = base_y + hf;
            let (lo, hi, top_lo, top_hi, top_r) = if big {
                (2.6, 2.2, 1.8, 4.0, 2.4)
            } else {
                (2.2, 1.8, 1.6, 3.2, 1.7)
            };
            add_box(
                verts, idx,
                tx - canopy, cy - lo, tz - canopy,
                tx + canopy, cy + hi, tz + canopy,
                layer, 2, 245,
            );
            add_box(
                verts, idx,
                tx - top_r, cy + top_lo, tz - top_r,
                tx + top_r, cy + top_hi, tz + top_r,
                layer, 2, 255,
            );
        }
    }
}

/// Erzeugt alle dynamischen LOD-Ringe um `hole_box` (Chunk-aligntes Loch der echten Welt).
pub fn build_lod_mesh(seed: u32, hole_box: [i32; 4], tex: &TexLookup) -> LodMesh {
    let rings = make_rings(hole_box);
    let ring_meshes: Vec<RingMesh> = std::thread::scope(|sc| {
        let handles: Vec<_> = rings
            .iter()
            .map(|r| {
                let r = *r;
                sc.spawn(move || build_ring(r, seed, tex))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let total_v: usize = ring_meshes.iter().map(|m| m.verts.len()).sum();
    let total_op: usize = ring_meshes.iter().map(|m| m.opaque.len()).sum();
    let total_wa: usize = ring_meshes.iter().map(|m| m.water.len()).sum();
    let total_c: usize = ring_meshes.iter().map(|m| m.cells).sum();
    let mut verts = Vec::with_capacity(total_v);
    let mut indices = Vec::with_capacity(total_op + total_wa);
    let mut offsets = Vec::with_capacity(ring_meshes.len());
    for m in &ring_meshes {
        offsets.push(verts.len() as u32);
        verts.extend_from_slice(&m.verts);
    }
    for (m, off) in ring_meshes.iter().zip(offsets.iter()) {
        indices.extend(m.opaque.iter().map(|&i| i + off));
    }
    let opaque_idx_count = indices.len() as u32;
    for (m, off) in ring_meshes.iter().zip(offsets.iter()) {
        indices.extend(m.water.iter().map(|&i| i + off));
    }
    LodMesh { verts, indices, opaque_idx_count, cell_count: total_c }
}

fn build_ring(r: RingSpec, seed: u32, tex: &TexLookup) -> RingMesh {
    let s = r.step;
    let sf = s as f32;
    let s_noise = terrain::noise_seed(seed);
    let nx = ((r.out_box[2] - r.out_box[0]) / s).max(0) as usize;
    let nz = ((r.out_box[3] - r.out_box[1]) / s).max(0) as usize;
    let nvx = nx + 1;
    let nvz = nz + 1;

    let mut active = vec![false; nx * nz];
    let mut used = vec![false; nvx * nvz];
    for gz in 0..nz {
        let z = r.out_box[1] + gz as i32 * s;
        for gx in 0..nx {
            let x = r.out_box[0] + gx as i32 * s;
            let inside = x >= r.in_box[0] && x < r.in_box[2] && z >= r.in_box[1] && z < r.in_box[3];
            let ci = gz * nx + gx;
            active[ci] = !inside;
            if !inside {
                used[gz * nvx + gx] = true;
                used[gz * nvx + gx + 1] = true;
                used[(gz + 1) * nvx + gx] = true;
                used[(gz + 1) * nvx + gx + 1] = true;
            }
        }
    }

    let mut ys = vec![0f32; nvx * nvz];
    let mut lay = vec![0u8; nvx * nvz];
    let mut side_lay = vec![0u8; nvx * nvz];
    let mut biome_v = vec![0u8; nvx * nvz];
    let mut hi_v = vec![0i32; nvx * nvz];
    let use_canopy = s >= CANOPY_MIN_STEP;
    let mut cover = vec![0f32; nvx * nvz];
    let mut canopy_y = vec![0f32; nvx * nvz];
    let mut canopy_lay = vec![0u8; nvx * nvz];

    for vz in 0..nvz {
        let wz = r.out_box[1] + vz as i32 * s;
        for vx in 0..nvx {
            let k = vz * nvx + vx;
            if !used[k] { continue; }
            let wx = r.out_box[0] + vx as i32 * s;
            let b = terrain::biome_at(seed, wx, wz);
            let hi = terrain::height_hi(seed, wx, wz);
            let gid = terrain::ground_block_at(seed, wx, wz, b, hi);
            ys[k] = hi as f32 + 1.0;
            biome_v[k] = b as u8;
            hi_v[k] = hi;
            lay[k] = tex.layers[gid as usize][0];
            side_lay[k] = tex.layers[gid as usize][1];
            if use_canopy {
                let cv = forest_cover(seed, wx, wz, b, hi, gid);
                cover[k] = cv;
                let bump = f2(wx as f32 / 11.0, wz as f32 / 11.0, s_noise + 55, 2);
                canopy_y[k] = ys[k] + cv.powf(1.05) * (24.0 + bump * 20.0);
                canopy_lay[k] = leaf_block(BIOMES[b].tree)
                    .map(|id| tex.layers[id as usize][1])
                    .unwrap_or(lay[k]);
            }
        }
    }

    let mut verts: Vec<LodVert> = Vec::new();
    let mut opaque: Vec<u32> = Vec::new();
    let mut water: Vec<u32> = Vec::new();
    let mut vid = vec![u32::MAX; nvx * nvz];
    for vz in 0..nvz {
        let wz = r.out_box[1] + vz as i32 * s;
        for vx in 0..nvx {
            let k = vz * nvx + vx;
            if !used[k] { continue; }
            let wx = r.out_box[0] + vx as i32 * s;
            vid[k] = verts.len() as u32;
            verts.push(vtx([wx as f32, ys[k], wz as f32], lay[k], side_lay[k], 0, 255));
        }
    }
    let mut cvid = vec![u32::MAX; nvx * nvz];
    let mut cell_count = 0usize;

    for gz in 0..nz {
        let z = r.out_box[1] + gz as i32 * s;
        for gx in 0..nx {
            let ci = gz * nx + gx;
            if !active[ci] { continue; }
            let x = r.out_box[0] + gx as i32 * s;
            cell_count += 1;

            let ka = gz * nvx + gx;
            let kb = (gz + 1) * nvx + gx;
            let kc = (gz + 1) * nvx + gx + 1;
            let kd = gz * nvx + gx + 1;
            let (va, vb, vc, vd) = (vid[ka], vid[kb], vid[kc], vid[kd]);
            opaque.extend_from_slice(&[va, vb, vc, va, vc, vd]);

            let avg_y = (ys[ka] + ys[kb] + ys[kc] + ys[kd]) * 0.25;

            // Wasser-/Eisoberfläche über untergetauchtem Terrain.
            if avg_y < SEA as f32 + 1.0 {
                let b = biome_v[ka] as usize;
                let cx = x + s / 2;
                let cz = z + s / 2;
                let is_ice = b == 2 && hash2(cx.div_euclid(s.max(1)), cz.div_euclid(s.max(1)), s_noise + 77) > 0.35;
                let layer = tex.layers[if is_ice { BlockId::Ice } else { BlockId::Water } as usize][0];
                let flags = if is_ice { 0 } else { 1 };
                let wb = verts.len() as u32;
                let x0 = x as f32;
                let x1 = (x + s) as f32;
                let z0 = z as f32;
                let z1 = (z + s) as f32;
                verts.push(vtx([x0, WATER_TOP_Y, z0], layer, layer, flags, 255));
                verts.push(vtx([x0, WATER_TOP_Y, z1], layer, layer, flags, 255));
                verts.push(vtx([x1, WATER_TOP_Y, z1], layer, layer, flags, 255));
                verts.push(vtx([x1, WATER_TOP_Y, z0], layer, layer, flags, 255));
                water.extend_from_slice(&[wb, wb + 1, wb + 2, wb, wb + 2, wb + 3]);
                continue;
            }

            // Ferne Waldkronen-Fläche (weich über `cover` angehoben).
            if use_canopy {
                let c_avg = (cover[ka] + cover[kb] + cover[kc] + cover[kd]) * 0.25;
                if c_avg > 0.35 {
                    let corners = [ka, kb, kc, kd];
                    let mut cv = [0u32; 4];
                    for (i, &k) in corners.iter().enumerate() {
                        if cvid[k] == u32::MAX {
                            let wx = r.out_box[0] + (k % nvx) as i32 * s;
                            let wz = r.out_box[1] + (k / nvx) as i32 * s;
                            cvid[k] = verts.len() as u32;
                            verts.push(vtx(
                                [wx as f32, canopy_y[k], wz as f32],
                                canopy_lay[k], canopy_lay[k], 4, 255,
                            ));
                        }
                        cv[i] = cvid[k];
                    }
                    opaque.extend_from_slice(&[cv[0], cv[1], cv[2], cv[0], cv[2], cv[3]]);
                }
            }

            // Individuelle Baum-Impostoren in den nahen Ringen.
            if s <= TREE_MAX_STEP && avg_y > SEA as f32 + 0.75 {
                let cx = x + s / 2;
                let cz = z + s / 2;
                let b = terrain::biome_at(seed, cx, cz);
                let hi_est = (avg_y.round() as i32 - 1).clamp(0, crate::world::WY as i32 - 1);
                let top = terrain::ground_block_at(seed, cx, cz, b, hi_est);
                if terrain::tree_ok_top(top) {
                    let patch = f2(cx as f32 / 30.0, cz as f32 / 30.0, s_noise + 99, 2);
                    let dens = (BIOMES[b].trees * (0.6 + patch * 0.9)).max(0.0);
                    let expected = dens * (s * s) as f32;
                    let hash_cell = seed
                        ^ (x as u32).wrapping_mul(0x9E37_79B1)
                        ^ (z as u32).wrapping_mul(0x85EB_CA77)
                        ^ 0x51ED_270B;
                    let mut r = Rng::new(hash_cell);
                    let base_n = expected.floor() as usize;
                    let count = (base_n + if r.chance(expected - base_n as f32) { 1 } else { 0 }).min(12);
                    let kind = BIOMES[b].tree;
                    let ia = ys[ka];
                    let ib = ys[kb];
                    let ic = ys[kc];
                    let id = ys[kd];
                    for _ in 0..count {
                        let fx = r.range(0.08, 0.92);
                        let fz = r.range(0.08, 0.92);
                        let base_y = (ia * (1.0 - fx) + id * fx) * (1.0 - fz) + (ib * (1.0 - fx) + ic * fx) * fz;
                        if base_y < SEA as f32 + 1.0 { continue; }
                        let tx = x as f32 + fx * sf;
                        let tz = z as f32 + fz * sf;
                        add_tree(&mut verts, &mut opaque, tx, base_y, tz, kind, &mut r, tex);
                    }
                }
            }
        }
    }

    RingMesh { verts, opaque, water, cells: cell_count }
}
