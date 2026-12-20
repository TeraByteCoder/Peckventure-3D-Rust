//! Deterministische, unendliche Chunk-Generierung (Basis-Terrain, Höhlen, Erze, Pflanzen, Bäume, Höhlenräume).

use crate::data::blocks::{BlockId, BLOCKS, RT_LEAF};
use crate::engine::{f2, hash2, lerp, n3, Rng};
use crate::world::terrain;
use crate::world::{BIOMES, Chunk, SEA, TreeKind, CS, WY, chunk_local, col_idx, voxel_idx};

pub fn generate_chunk(seed: u32, spawn: [i32; 3], cx: i32, cz: i32) -> Chunk {
    let mut c = Chunk::new();
    let s = terrain::noise_seed(seed);
    let wx0 = cx * CS as i32;
    let wz0 = cz * CS as i32;

    // 1. Basis-Terrain, Biome, Oberflächen & Wasser
    for lz in 0..CS {
        let wz = wz0 + lz as i32;
        for lx in 0..CS {
            let wx = wx0 + lx as i32;
            let (b, hi) = terrain::biome_and_height(seed, wx, wz);
            let ci = col_idx(lx, lz);
            c.biome[ci] = b as u8;
            c.surf[ci] = hi as u8;
            let base = ci * WY;
            let dirt_d = 3 + (hash2(wx, wz, s) * 3.0) as i32;
            let bank = hi <= SEA + 1;
            for y in 0..=hi as usize {
                let yi = y as i32;
                let id = if y == 0 {
                    BlockId::Bedrock as u8
                } else if yi < 3 && hash2(wx, wz, yi) < 0.5 {
                    BlockId::Bedrock as u8
                } else if y < 16 {
                    BlockId::Deeprock as u8
                } else if yi < hi - dirt_d {
                    BlockId::Stone as u8
                } else if yi < hi {
                    if bank { BlockId::Mud as u8 } else { BlockId::Dirt as u8 }
                } else {
                    terrain::ground_block_at(seed, wx, wz, b, hi)
                };
                c.b[base + y] = id;
            }
            if hi < SEA {
                for y in (hi + 1)..=SEA as i32 {
                    c.b[base + y as usize] = BlockId::Water as u8;
                }
            }
        }
    }

    // 2. Grobes 3D-Höhlen-Grid (G = 4) & Ausgraben
    const G: usize = 4;
    const GX: usize = CS / G + 1; // 5
    const GY: usize = WY / G + 1; // 25
    const GZ: usize = CS / G + 1; // 5
    let mut g1 = vec![0.0f32; GX * GY * GZ];
    let mut g2 = vec![0.0f32; GX * GY * GZ];
    for zi in 0..GZ {
        let wz = (wz0 + (zi * G) as i32) as f32;
        for yi in 0..GY {
            let wy = (yi * G) as f32;
            let off = yi * GX + zi * GX * GY;
            for xi in 0..GX {
                let wx = (wx0 + (xi * G) as i32) as f32;
                g1[off + xi] = n3(wx / 28.0, wy / 18.0, wz / 28.0, s + 21) * 0.65
                    + n3(wx / 11.0, wy / 9.0, wz / 11.0, s + 22) * 0.35;
                g2[off + xi] = n3(wx / 40.0, wy / 26.0, wz / 40.0, s + 23);
            }
        }
    }
    let tri = |gr: &[f32], x: usize, y: usize, z: usize| -> f32 {
        let xi = x / G;
        let yi = y / G;
        let zi = z / G;
        let u = (x % G) as f32 * 0.25;
        let v = (y % G) as f32 * 0.25;
        let w = (z % G) as f32 * 0.25;
        let a0 = (zi * GY + yi) * GX + xi;
        let a1 = ((zi + 1) * GY + yi) * GX + xi;
        let c00 = lerp(gr[a0], gr[a0 + 1], u);
        let c10 = lerp(gr[a0 + GX], gr[a0 + GX + 1], u);
        let c01 = lerp(gr[a1], gr[a1 + 1], u);
        let c11 = lerp(gr[a1 + GX], gr[a1 + GX + 1], u);
        lerp(lerp(c00, c10, v), lerp(c01, c11, v), w)
    };
    for lz in 0..CS {
        for lx in 0..CS {
            let ci = col_idx(lx, lz);
            let hi = c.surf[ci] as usize;
            let base = ci * WY;
            let y_end = hi.saturating_sub(3);
            for y in 3..y_end {
                let v = tri(&g1, lx, y, lz);
                let band = (v - 0.5).abs();
                let big = tri(&g2, lx, y, lz);
                let depth_f = if y < 24 { 0.055 } else { 0.04 };
                if band < depth_f || (big > 0.72 && y < 40) {
                    c.b[base + y] = 0;
                }
            }
        }
    }

    // 3. Erze & Höhlendeko (deterministisch je Chunk)
    let mut r = Rng::new(
        seed ^ (cx as u32).wrapping_mul(0x9E37_79B1)
            ^ (cz as u32).wrapping_mul(0x85EB_CA77)
            ^ 0xA5A5_5A5A,
    );
    let n_amber = 1 + r.chance(0.56) as usize;
    let n_iron = 1 + r.chance(0.91) as usize;
    let n_crystal = r.chance(0.66) as usize;
    let n_gravel = r.chance(0.87) as usize;
    let n_clay = r.chance(0.38) as usize;
    let mut vein = |id: BlockId, count: usize, ymin: i32, ymax: i32, size: usize, in_ids: &[u8]| {
        let id_u8 = id as u8;
        for _ in 0..count {
            let mut x = r.usize(CS) as i32;
            let mut y = ymin + r.usize((ymax - ymin).max(1) as usize) as i32;
            let mut z = r.usize(CS) as i32;
            for _ in 0..size {
                if x >= 0 && x < CS as i32 && z >= 0 && z < CS as i32 && y >= 0 && y < WY as i32 {
                    let i = voxel_idx(x as usize, y as usize, z as usize);
                    let cur = c.b[i];
                    if in_ids.contains(&cur) {
                        c.b[i] = id_u8;
                    }
                }
                x += r.irange(-1, 1);
                y += r.irange(-1, 1);
                z += r.irange(-1, 1);
            }
        }
    };
    vein(BlockId::Amber, n_amber, 18, 58, 6, &[BlockId::Stone as u8, BlockId::Dirt as u8]);
    vein(BlockId::Iron, n_iron, 8, 44, 7, &[BlockId::Stone as u8, BlockId::Deeprock as u8]);
    vein(BlockId::Crystal, n_crystal, 3, 20, 5, &[BlockId::Deeprock as u8]);
    vein(BlockId::Gravel, n_gravel, 10, 50, 10, &[BlockId::Stone as u8]);
    vein(BlockId::Clay, n_clay, 24, 44, 8, &[BlockId::Dirt as u8, BlockId::Stone as u8]);

    for _ in 0..45 {
        let x = r.usize(CS) as i32;
        let z = r.usize(CS) as i32;
        let y = 4 + r.usize(50) as i32;
        let ci = col_idx(x as usize, z as usize);
        let i0 = ci * WY + y as usize;
        if c.b[i0] != 0 || !BLOCKS[c.b[i0 - 1] as usize].solid || y > (c.surf[ci] as i32).saturating_sub(4) {
            continue;
        }
        let rv = r.next_f32();
        if rv < 0.55 {
            c.b[i0] = BlockId::Glowshroom as u8;
        } else if rv < 0.62 {
            c.b[i0] = BlockId::Heartroot as u8;
        } else if rv < 0.85 {
            c.b[i0] = BlockId::Mushroom as u8;
        }
    }

    // 4. Alte Spechthöhlen (chunk-lokal, deterministisch)
    if r.chance(0.06) {
        let w = 5 + r.usize(4) as i32;
        let d = 5 + r.usize(4) as i32;
        let x0 = 1 + r.usize(CS - w as usize - 2) as i32;
        let z0 = 1 + r.usize(CS - d as usize - 2) as i32;
        let y = 12 + r.usize(20) as i32;
        let cci = col_idx((x0 + w / 2) as usize, (z0 + d / 2) as usize);
        if y + 4 < WY as i32 && y <= (c.surf[cci] as i32) - 8 {
            let hh = 4i32;
            for dy in 0..hh {
                for dz in 0..d {
                    for dx in 0..w {
                        let wall = dx == 0 || dz == 0 || dx == w - 1 || dz == d - 1 || dy == 0 || dy == hh - 1;
                        let lx = (x0 + dx) as usize;
                        let lz = (z0 + dz) as usize;
                        c.b[voxel_idx(lx, (y + dy) as usize, lz)] = if wall { BlockId::Plank as u8 } else { 0 };
                    }
                }
            }
            let put_at = |c: &mut Chunk, dx: i32, dy: i32, dz: i32, id: BlockId| {
                let lx = (x0 + dx) as usize;
                let lz = (z0 + dz) as usize;
                let yy = (y + dy) as usize;
                if lx < CS && lz < CS && yy < WY {
                    c.b[voxel_idx(lx, yy, lz)] = id as u8;
                }
            };
            put_at(&mut c, 1, 1, 1, BlockId::Torch);
            put_at(&mut c, w - 2, 1, d - 2, BlockId::Torch);
            put_at(&mut c, w >> 1, 1, d >> 1, BlockId::Lootnest);
            put_at(&mut c, w >> 1, 1, 0, BlockId::Air);
            put_at(&mut c, w >> 1, 2, 0, BlockId::Air);
        }
    }

    // 5. Bäume & Oberflächenpflanzen (mit Randüberhang für chunk-übergreifende Kronen)
    //    Vorfilter per Hash verwirft ~95 % aller Rand-Spalten ohne teures f2-Noise!
    const MARGIN: i32 = 9;
    const MAX_TREE_DENS: f32 = 0.024 * 1.5; // 0.036 (Urwald-Taiga * max. Patch-Faktor)
    let spawn_tx = spawn[0] + 3;
    let spawn_tz = spawn[2] + 2;
    for oz in (wz0 - MARGIN)..(wz0 + CS as i32 + MARGIN) {
        let in_z = oz >= wz0 && oz < wz0 + CS as i32;
        for ox in (wx0 - MARGIN)..(wx0 + CS as i32 + MARGIN) {
            let inside = in_z && ox >= wx0 && ox < wx0 + CS as i32;
            let forced = ox == spawn_tx && oz == spawn_tz;
            let rv = hash2(ox, oz, s + 77);
            if !inside && !forced && rv >= MAX_TREE_DENS {
                continue;
            }
            let (b, hi) = if inside {
                let (lx, lz) = chunk_local(ox, oz);
                let ci = col_idx(lx, lz);
                (c.biome[ci] as usize, c.surf[ci] as i32)
            } else {
                terrain::biome_and_height(seed, ox, oz)
            };
            if hi + 1 >= WY as i32 {
                continue;
            }
            let top = terrain::ground_block_at(seed, ox, oz, b, hi);
            if !terrain::tree_ok_top(top) {
                continue;
            }
            let kind = if forced {
                Some(TreeKind::Pine)
            } else if rv < BIOMES[b].trees * 1.5 {
                let dens = BIOMES[b].trees * (0.6 + f2(ox as f32 / 30.0, oz as f32 / 30.0, s + 99, 2) * 0.9);
                if rv < dens { Some(BIOMES[b].tree) } else { None }
            } else {
                None
            };
            if let Some(kind) = kind {
                let tree_seed = seed
                    ^ (ox as u32).wrapping_mul(0x9E37_79B1)
                    ^ (oz as u32).wrapping_mul(0x85EB_CA77)
                    ^ 0x5BD1_E995;
                let mut tr = Rng::new(tree_seed);
                place_tree(&mut c, wx0, wz0, ox, hi + 1, oz, kind, &mut tr);
                continue;
            }
            if !inside {
                continue;
            }
            let py = hi + 1;
            let (lx, lz) = chunk_local(ox, oz);
            let pi = voxel_idx(lx, py as usize, lz);
            if c.b[pi] != 0 {
                continue;
            }
            let r2 = hash2(ox, oz, s + 78);
            let pid = if top == BlockId::Grass as u8 || top == BlockId::Swampgrass as u8 {
                if r2 < 0.14 {
                    Some(BlockId::Fern)
                } else if r2 < 0.22 {
                    Some(BlockId::Tallgrass)
                } else if r2 < 0.238 {
                    Some(BlockId::Mushroom)
                } else if r2 < 0.246 {
                    Some(BlockId::Bush)
                } else if b == 4 && r2 < 0.34 {
                    Some(BlockId::Fern)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(id) = pid {
                c.b[pi] = id as u8;
            }
        }
    }

    c
}

#[inline]
fn put_block(c: &mut Chunk, x0: i32, z0: i32, px: i32, py: i32, pz: i32, id: BlockId, over: bool) {
    if py < 0 || py >= WY as i32 { return; }
    let lx = px - x0;
    let lz = pz - z0;
    if lx < 0 || lx >= CS as i32 || lz < 0 || lz >= CS as i32 { return; }
    let i = voxel_idx(lx as usize, py as usize, lz as usize);
    let cur = c.b[i];
    if over || cur == 0 || cur == BlockId::Tallgrass as u8 || BLOCKS[cur as usize].rt == RT_LEAF {
        c.b[i] = id as u8;
    }
}

fn blob(c: &mut Chunk, x0: i32, z0: i32, r: &mut Rng, cx: i32, cy: i32, cz: i32, rx: i32, ry: i32, leaf: BlockId) {
    for dy in -ry..=ry {
        for dz in -rx..=rx {
            for dx in -rx..=rx {
                let d = (dx * dx) as f32 / ((rx * rx) as f32 + 0.5)
                    + (dy * dy) as f32 / ((ry * ry) as f32 + 0.5)
                    + (dz * dz) as f32 / ((rx * rx) as f32 + 0.5);
                if d < 1.0 && r.next_f32() > 0.06 + d * 0.15 {
                    put_block(c, x0, z0, cx + dx, cy + dy, cz + dz, leaf, false);
                }
            }
        }
    }
}

fn place_tree(c: &mut Chunk, x0: i32, z0: i32, x: i32, y: i32, z: i32, kind: TreeKind, r: &mut Rng) {
    match kind {
        TreeKind::Oak | TreeKind::Autumn => {
            let big = r.chance(0.30);
            let h = if big { 12 + r.usize(6) as i32 } else { 6 + r.usize(4) as i32 };
            let leaf = if matches!(kind, TreeKind::Autumn) {
                if r.chance(0.3) { BlockId::Leaves } else { BlockId::Autumnleaf }
            } else {
                BlockId::Leaves
            };
            for i in 0..h {
                let id = if r.chance(0.12) { BlockId::Rotwood } else { BlockId::Trunk };
                put_block(c, x0, z0, x, y + i, z, id, true);
                if big {
                    put_block(c, x0, z0, x + 1, y + i, z, id, true);
                    put_block(c, x0, z0, x, y + i, z + 1, id, true);
                    let id2 = if r.chance(0.12) { BlockId::Rotwood } else { BlockId::Trunk };
                    put_block(c, x0, z0, x + 1, y + i, z + 1, id2, true);
                }
            }
            if big {
                for a in 0..4 {
                    let dx = [1, -1, 0, 0][a];
                    let dz = [0, 0, 1, -1][a];
                    let by = y + h - 3 - r.usize(3) as i32;
                    for k in 1..4i32 {
                        put_block(
                            c, x0, z0,
                            x + dx * (k + if dx > 0 { 1 } else { 0 }),
                            by + (k >> 1),
                            z + dz * (k + if dz > 0 { 1 } else { 0 }),
                            BlockId::Trunk,
                            true,
                        );
                    }
                    blob(c, x0, z0, r, x + dx * 5, by + 2, z + dz * 5, 3, 2, leaf);
                }
                blob(c, x0, z0, r, x, y + h + 1, z, 5, 3, leaf);
            } else {
                blob(c, x0, z0, r, x, y + h, z, 3, 3, leaf);
            }
            if r.chance(0.35) {
                put_block(c, x0, z0, x + if r.chance(0.5) { 1 } else { -1 }, y + h - 1, z, BlockId::Lootnest, false);
            }
        }
        TreeKind::Birch => {
            let h = 6 + r.usize(3) as i32;
            for i in 0..h {
                put_block(c, x0, z0, x, y + i, z, BlockId::Birch, true);
            }
            blob(c, x0, z0, r, x, y + h - 1, z, 2, 3, BlockId::Birchleaf);
            if r.chance(0.25) {
                put_block(c, x0, z0, x, y + h + 2, z, BlockId::Lootnest, false);
            }
        }
        TreeKind::Pine => {
            // Monumentale 30–50 m Urwald-Tannen mit massivem 2×2-Stamm, Wurzelanläufen,
            // echten land-/bekletterbaren Ast-Armen in Spiral-Etagen und luftigen Nadelzweig-Büscheln.
            let h = 30 + r.usize(21) as i32; // 30..=50 Blöcke hoch!
            let crown_start = (h as f32 * 0.34).round() as i32;
            // Wurzelanläufe am Boden
            for (rx, rz) in [(-1, 0), (-1, 1), (2, 0), (2, 1), (0, -1), (1, -1), (0, 2), (1, 2)] {
                if r.chance(0.55) {
                    let rh = 1 + r.usize(3) as i32;
                    for ry in -1..rh {
                        put_block(c, x0, z0, x + rx, y + ry, z + rz, BlockId::Pine, true);
                    }
                }
            }
            for i in -1..h {
                put_block(c, x0, z0, x, y + i, z, BlockId::Pine, true);
                put_block(c, x0, z0, x + 1, y + i, z, BlockId::Pine, true);
                put_block(c, x0, z0, x, y + i, z + 1, BlockId::Pine, true);
                put_block(c, x0, z0, x + 1, y + i, z + 1, BlockId::Pine, true);
            }

            // Spiralförmige Etagen mit echten abstehenden Holzästen + luftigen Nadelfächern
            let crown_end = h - 1;
            let mut tier_y = crown_start;
            let mut tier_idx = 0i32;
            let mut nest_pos: Option<(i32, i32, i32)> = None;
            while tier_y <= crown_end {
                let t = (tier_y - crown_start) as f32 / (crown_end - crown_start).max(1) as f32;
                let n_arms = if t < 0.45 {
                    5 + (r.chance(0.45) as i32)
                } else if t < 0.78 {
                    4
                } else {
                    3
                };
                let base_ang = tier_idx as f32 * 2.39996 + r.range(-0.35, 0.35);
                let max_len = ((1.0 - t) * 5.6 + 1.5).round() as i32;
                for a in 0..n_arms {
                    let ang = base_ang + (a as f32 / n_arms as f32) * std::f32::consts::TAU + r.range(-0.22, 0.22);
                    let dx = ang.cos();
                    let dz = ang.sin();
                    let len = (max_len + r.irange(-1, 0)).max(2);
                    let px_perp = -dz;
                    let pz_perp = dx;
                    let mut last_wood = (x, y + tier_y, z);
                    for s in 1..=len {
                        let dist = s as f32 + 0.9;
                        let bx = (x as f32 + 0.5 + dx * dist).round() as i32;
                        let bz = (z as f32 + 0.5 + dz * dist).round() as i32;
                        // Untere Äste hängen leicht durch, obere streben leicht nach oben
                        let droop = if t < 0.65 { -(s / 3) } else { s / 4 };
                        let by = y + tier_y + droop;
                        // Echten Holzast bis vor die Spitze ziehen (bekletterbar/landbar!)
                        if s < len || (t < 0.55 && len >= 4) {
                            put_block(c, x0, z0, bx, by, bz, BlockId::Pine, true);
                            last_wood = (bx, by, bz);
                            if nest_pos.is_none() && tier_idx == 1 && a == 0 && s == 2 {
                                nest_pos = Some((bx, by + 1, bz));
                            }
                        }
                        // Luftige Nadelzweig-Karten entlang der äußeren Ast-Region
                        if s >= 2 || len <= 2 {
                            put_block(c, x0, z0, bx, by + 1, bz, BlockId::Pineleaf, false);
                            if s == len {
                                put_block(c, x0, z0, bx, by, bz, BlockId::Pineleaf, false);
                            }
                            if s >= 2 && s < len && t < 0.80 && r.chance(0.75) {
                                let ox = (bx as f32 + px_perp * 1.15).round() as i32;
                                let oz = (bz as f32 + pz_perp * 1.15).round() as i32;
                                put_block(c, x0, z0, ox, by, oz, BlockId::Pineleaf, false);
                            }
                            if s >= 2 && s < len && t < 0.72 && r.chance(0.75) {
                                let ox = (bx as f32 - px_perp * 1.15).round() as i32;
                                let oz = (bz as f32 - pz_perp * 1.15).round() as i32;
                                put_block(c, x0, z0, ox, by, oz, BlockId::Pineleaf, false);
                            }
                            if s == len && t < 0.85 && r.chance(0.65) {
                                let tx = (bx as f32 + dx * 0.9).round() as i32;
                                let tz = (bz as f32 + dz * 0.9).round() as i32;
                                put_block(c, x0, z0, tx, by, tz, BlockId::Pineleaf, false);
                            }
                        }
                    }
                    // Kleiner hängender Zweig unter dem Astende für typische Fichten-Silhouette
                    if t < 0.72 && r.chance(0.55) {
                        put_block(c, x0, z0, last_wood.0, last_wood.1 - 1, last_wood.2, BlockId::Pineleaf, false);
                    }
                }
                // Lichte Zwischenräume zwischen den Etagen (unten 3–4 Blöcke, oben 2–3 Blöcke)
                tier_y += if t < 0.55 { 3 + (r.chance(0.45) as i32) } else { 2 + (r.chance(0.55) as i32) };
                tier_idx += 1;
            }

            // Schlanke, markante Taiga-Wipfelspitze
            for dy in 0..=4 {
                put_block(c, x0, z0, x, y + h + dy, z, BlockId::Pineleaf, false);
                if dy <= 2 {
                    put_block(c, x0, z0, x + 1, y + h + dy, z, BlockId::Pineleaf, false);
                    put_block(c, x0, z0, x, y + h + dy, z + 1, BlockId::Pineleaf, false);
                }
                if dy <= 1 {
                    put_block(c, x0, z0, x + 1, y + h + dy, z + 1, BlockId::Pineleaf, false);
                }
            }
            if r.chance(0.32) {
                if let Some((nx, ny, nz)) = nest_pos {
                    put_block(c, x0, z0, nx, ny, nz, BlockId::Lootnest, true);
                } else {
                    let side = if r.chance(0.5) { 2 } else { -1 };
                    put_block(c, x0, z0, x + side, y + crown_start + 1, z, BlockId::Lootnest, false);
                }
            }
        }
        TreeKind::Dead => {
            let h = 18 + r.usize(16) as i32;
            for i in -1..h {
                let id = if r.chance(0.6) { BlockId::Rotwood } else { BlockId::Pine };
                put_block(c, x0, z0, x, y + i, z, id, true);
                if h > 24 {
                    put_block(c, x0, z0, x + 1, y + i, z, id, true);
                }
            }
            for a in 0..3 {
                let dx = if r.chance(0.5) { 1 } else { -1 };
                let by = y + h - 3 - a * 3;
                put_block(c, x0, z0, x + dx, by, z, BlockId::Rotwood, true);
                put_block(c, x0, z0, x + dx * 2, by + 1, z, BlockId::Rotwood, true);
                put_block(c, x0, z0, x + dx * 3, by + 1, z, BlockId::Rotwood, true);
            }
            if r.chance(0.35) {
                put_block(c, x0, z0, x, y + h, z, BlockId::Lootnest, false);
            }
        }
    }
}
