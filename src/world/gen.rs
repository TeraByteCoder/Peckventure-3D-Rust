//! Multi-Threaded World-Generator (1:1 zu `3d/src/world.js`, parallelisiert mit `std::thread::scope`).

use crate::data::blocks::{BlockId, BLOCKS, RT_LEAF};
use crate::engine::{f2, hash2, lerp, n3, Rng};
use crate::world::{TreeKind, World, BIOMES, SEA, TOTAL_VOXELS, WX, WY, WZ};

impl World {
    pub fn generate(seed: u32) -> Self {
        let mut w = Self::empty();
        w.generate_in_place(seed);
        w
    }

    pub fn generate_in_place(&mut self, seed: u32) {
        self.seed = seed;
        self.b.fill(0);
        self.l.fill(0);
        self.dmg.clear();
        self.dirty.clear();
        self.rooms.clear();

        let s = (seed % 10000) as i32;
        let n_threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 12);

        // 1. Parallel: Höhenkarte + Biome + Säulen füllen
        let mut hmap = vec![0.0f32; WX * WZ];
        let rows_per = (WZ + n_threads - 1) / n_threads;
        std::thread::scope(|sc| {
            let b_chunks = self.b.chunks_mut(rows_per * WX * WY);
            let h_chunks = hmap.chunks_mut(rows_per * WX);
            let bio_chunks = self.biome.chunks_mut(rows_per * WX);
            let surf_chunks = self.surf.chunks_mut(rows_per * WX);
            for (ti, (((bc, hc), bioc), surfc)) in b_chunks.zip(h_chunks).zip(bio_chunks).zip(surf_chunks).enumerate() {
                sc.spawn(move || {
                    let z0 = ti * rows_per;
                    let nz = hc.len() / WX;
                    for lz in 0..nz {
                        let z = z0 + lz;
                        let fz = z as f32;
                        for x in 0..WX {
                            let fx = x as f32;
                            let bn = f2(fx / 140.0, fz / 140.0, s + 7, 2);
                            let bt = f2(fx / 90.0 + 50.0, fz / 90.0, s + 9, 2);
                            let b = if bn > 0.62 { 2usize }
                                else if bn < 0.36 { 3 }
                                else if bt > 0.6 { 1 }
                                else if bt < 0.38 { 4 }
                                else if f2(fx / 60.0, fz / 60.0, s + 13, 2) > 0.66 { 5 }
                                else { 0 };
                            let ex = x.min(WX - 1 - x).min(z.min(WZ - 1 - z));
                            let edge = if ex < 24 { (24 - ex) as f32 / 24.0 } else { 0.0 };
                            let mut h = 38.0 + (f2(fx / 70.0, fz / 70.0, s, 4) - 0.5) * 26.0 + (f2(fx / 22.0, fz / 22.0, s + 3, 3) - 0.5) * 7.0;
                            if b == 2 {
                                h += 8.0 + (f2(fx / 40.0, fz / 40.0, s + 5, 3) - 0.45).max(0.0) * 50.0;
                            }
                            if b == 3 {
                                h = 31.0 + (h - 38.0) * 0.25;
                            }
                            h -= edge * edge * 22.0;

                            let lk = lz * WX + x;
                            hc[lk] = h;
                            bioc[lk] = b as u8;
                            let hi = (h.round() as i32).clamp(4, WY as i32 - 12) as usize;
                            surfc[lk] = hi as u8;

                            let base = lk * WY;
                            let dirt_d = 3 + (hash2(x as i32, z as i32, s) * 3.0) as usize;
                            let beach = hi as i32 <= SEA + 1 && b != 3;
                            for y in 0..=hi {
                                let mut id = if y == 0 {
                                    BlockId::Bedrock as u8
                                } else if y < 3 && hash2(x as i32, z as i32, y as i32) < 0.5 {
                                    BlockId::Bedrock as u8
                                } else if y < 16 {
                                    BlockId::Deeprock as u8
                                } else if y < hi.saturating_sub(dirt_d) {
                                    BlockId::Stone as u8
                                } else if y < hi {
                                    if beach { BlockId::Sand as u8 } else if b == 3 { BlockId::Mud as u8 } else { BlockId::Dirt as u8 }
                                } else if beach {
                                    BlockId::Sand as u8
                                } else if hi > 66 && b == 2 {
                                    BlockId::Snow as u8
                                } else {
                                    BIOMES[b].grass as u8
                                };
                                if b == 2 && y == hi && hi < 50 {
                                    id = BlockId::Grass as u8;
                                }
                                bc[base + y] = id;
                            }
                            if (hi as i32) < SEA {
                                for y in (hi + 1)..=(SEA as usize) {
                                    bc[base + y] = if b == 2 && y == SEA as usize { BlockId::Ice as u8 } else { BlockId::Water as u8 };
                                }
                                if b != 3 {
                                    bc[base + hi] = if hash2(x as i32, z as i32, 5) < 0.5 {
                                        BlockId::Sand as u8
                                    } else if hash2(x as i32, z as i32, 6) < 0.5 {
                                        BlockId::Gravel as u8
                                    } else {
                                        BlockId::Clay as u8
                                    };
                                }
                            }
                        }
                    }
                });
            }
        });

        // 2. Grobes 3D-Höhlen-Grid (G = 4) & paralleles Ausgraben
        const G: usize = 4;
        const GX: usize = WX / G + 1;
        const GY: usize = WY / G + 1;
        const GZ: usize = WZ / G + 1;
        let mut grid = vec![0.0f32; GX * GY * GZ];
        let mut grid2 = vec![0.0f32; GX * GY * GZ];
        std::thread::scope(|sc| {
            let g1c = grid.chunks_mut(GX * GY);
            let g2c = grid2.chunks_mut(GX * GY);
            for (z, (s1, s2)) in g1c.zip(g2c).enumerate() {
                sc.spawn(move || {
                    let wz = (z * G) as f32;
                    for y in 0..GY {
                        let wy = (y * G) as f32;
                        let off = y * GX;
                        for x in 0..GX {
                            let wx = (x * G) as f32;
                            s1[off + x] = n3(wx / 28.0, wy / 18.0, wz / 28.0, s + 21) * 0.65
                                + n3(wx / 11.0, wy / 9.0, wz / 11.0, s + 22) * 0.35;
                            s2[off + x] = n3(wx / 40.0, wy / 26.0, wz / 40.0, s + 23);
                        }
                    }
                });
            }
        });

        let g1_ref = &grid;
        let g2_ref = &grid2;
        let surf_ref = &self.surf;
        std::thread::scope(|sc| {
            let b_chunks = self.b.chunks_mut(rows_per * WX * WY);
            for (ti, bc) in b_chunks.enumerate() {
                sc.spawn(move || {
                    let z0 = ti * rows_per;
                    let nz = bc.len() / (WX * WY);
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
                    for lz in 0..nz {
                        let z = z0 + lz;
                        for x in 0..WX {
                            let h = surf_ref[z * WX + x] as usize;
                            let base = (lz * WX + x) * WY;
                            let y_end = h.saturating_sub(3);
                            for y in 3..y_end {
                                let v = tri(g1_ref, x, y, z);
                                let band = (v - 0.5).abs();
                                let big = tri(g2_ref, x, y, z);
                                let depth_f = if y < 24 { 0.055 } else { 0.04 };
                                if band < depth_f || (big > 0.72 && y < 40) {
                                    bc[base + y] = 0;
                                }
                            }
                        }
                    }
                });
            }
        });

        // 3. Erze & Höhlendeko (schnell deterministisch)
        let mut r = Rng::new(seed);
        let mut vein = |id: BlockId, count: usize, ymin: i32, ymax: i32, size: usize, in_ids: &[u8]| {
            let id_u8 = id as u8;
            for _ in 0..count {
                let mut x = r.usize(WX) as i32;
                let mut y = ymin + r.usize((ymax - ymin).max(1) as usize) as i32;
                let mut z = r.usize(WZ) as i32;
                for _ in 0..size {
                    if Self::inside(x, y, z) {
                        let i = Self::idx(x as usize, y as usize, z as usize);
                        let cur = self.b[i];
                        if in_ids.contains(&cur) {
                            self.b[i] = id_u8;
                        }
                    }
                    x += r.irange(-1, 1);
                    y += r.irange(-1, 1);
                    z += r.irange(-1, 1);
                }
            }
        };
        vein(BlockId::Amber, 900, 18, 58, 6, &[BlockId::Stone as u8, BlockId::Dirt as u8]);
        vein(BlockId::Iron, 1100, 8, 44, 7, &[BlockId::Stone as u8, BlockId::Deeprock as u8]);
        vein(BlockId::Crystal, 380, 3, 20, 5, &[BlockId::Deeprock as u8]);
        vein(BlockId::Gravel, 500, 10, 50, 10, &[BlockId::Stone as u8]);
        vein(BlockId::Clay, 220, 24, 44, 8, &[BlockId::Dirt as u8, BlockId::Stone as u8]);

        for _ in 0..26000 {
            let x = r.usize(WX);
            let z = r.usize(WZ);
            let y = 4 + r.usize(50);
            let i0 = Self::idx(x, y, z);
            if i0 == 0 || i0 >= TOTAL_VOXELS { continue; }
            if self.b[i0] != 0 || !BLOCKS[self.b[i0 - 1] as usize].solid || y > (self.surf[z * WX + x] as usize).saturating_sub(4) {
                continue;
            }
            let rv = r.next_f32();
            self.b[i0] = if rv < 0.55 {
                BlockId::Glowshroom as u8
            } else if rv < 0.62 {
                BlockId::Heartroot as u8
            } else if rv < 0.85 {
                BlockId::Mushroom as u8
            } else {
                0
            };
        }

        // 4. Bäume & Oberflächenpflanzen
        for z in 3..(WZ - 3) {
            for x in 3..(WX - 3) {
                let k = z * WX + x;
                let h = self.surf[k] as usize;
                let b = self.biome[k] as usize;
                let top = self.b[k * WY + h];
                if top != BlockId::Grass as u8 && top != BlockId::Snow as u8 && top != BlockId::Swampgrass as u8 {
                    continue;
                }
                if h + 1 >= WY || self.b[k * WY + h + 1] != 0 {
                    continue;
                }
                let rv = hash2(x as i32, z as i32, s + 77);
                let dens = BIOMES[b].trees * (0.6 + f2(x as f32 / 30.0, z as f32 / 30.0, s + 99, 2) * 0.9);
                if rv < dens {
                    self.tree(x as i32, h as i32 + 1, z as i32, BIOMES[b].tree, &mut r);
                    continue;
                }
                let r2 = hash2(x as i32, z as i32, s + 78);
                if top == BlockId::Grass as u8 || top == BlockId::Swampgrass as u8 {
                    if r2 < 0.09 {
                        self.b[k * WY + h + 1] = BlockId::Tallgrass as u8;
                    } else if r2 < 0.12 {
                        self.b[k * WY + h + 1] = if b == 5 { BlockId::Flower as u8 } else { BlockId::Fern as u8 };
                    } else if r2 < 0.135 {
                        self.b[k * WY + h + 1] = BlockId::Flower as u8;
                    } else if r2 < 0.142 {
                        self.b[k * WY + h + 1] = BlockId::Bush as u8;
                    } else if r2 < 0.146 {
                        self.b[k * WY + h + 1] = BlockId::Mushroom as u8;
                    } else if b == 5 && r2 < 0.32 {
                        self.b[k * WY + h + 1] = BlockId::Flower as u8;
                    }
                } else if top == BlockId::Snow as u8 && r2 < 0.04 {
                    self.b[k * WY + h + 1] = BlockId::Fern as u8;
                }
            }
        }

        // 5. Alte Spechthöhlen unter der Erde
        for _ in 0..22 {
            let x = 20 + r.usize(WX - 40) as i32;
            let z = 20 + r.usize(WZ - 40) as i32;
            let y = 12 + r.usize(20) as i32;
            if y > self.surf[z as usize * WX + x as usize] as i32 - 8 {
                continue;
            }
            let w = 5 + r.usize(4) as i32;
            let d = 5 + r.usize(4) as i32;
            let hh = 4i32;
            for dz in 0..d {
                for dx in 0..w {
                    for dy in 0..hh {
                        let wall = dx == 0 || dz == 0 || dx == w - 1 || dz == d - 1 || dy == 0 || dy == hh - 1;
                        let i = Self::idx((x + dx) as usize, (y + dy) as usize, (z + dz) as usize);
                        self.b[i] = if wall { BlockId::Plank as u8 } else { 0 };
                    }
                }
            }
            self.b[Self::idx((x + 1) as usize, (y + 1) as usize, (z + 1) as usize)] = BlockId::Torch as u8;
            self.b[Self::idx((x + w - 2) as usize, (y + 1) as usize, (z + d - 2) as usize)] = BlockId::Torch as u8;
            self.b[Self::idx((x + (w >> 1)) as usize, (y + 1) as usize, (z + (d >> 1)) as usize)] = BlockId::Lootnest as u8;
            self.b[Self::idx((x + (w >> 1)) as usize, (y + 1) as usize, z as usize)] = 0;
            self.b[Self::idx((x + (w >> 1)) as usize, (y + 2) as usize, z as usize)] = 0;
            self.rooms.push([x, y, z, w, d]);
        }

        // 6. Spawn + garantierter Startbaum direkt neben dem Spieler
        let cx = (WX >> 1) as i32;
        let cz = (WZ >> 1) as i32;
        let mut best: Option<[i32; 3]> = None;
        let mut rad = 0i32;
        while rad < 60 && best.is_none() {
            for a in 0..16 {
                let ang = a as f32 / 16.0 * std::f32::consts::TAU;
                let x = (cx as f32 + ang.cos() * rad as f32).round() as i32;
                let z = (cz as f32 + ang.sin() * rad as f32).round() as i32;
                if !Self::inside(x, 1, z) { continue; }
                let h = self.surf[z as usize * WX + x as usize] as i32;
                if h > SEA + 1 && self.get(x, h, z) == BlockId::Grass as u8 && self.biome[z as usize * WX + x as usize] != 2 {
                    best = Some([x, h + 1, z]);
                    break;
                }
            }
            rad += 2;
        }
        self.spawn = best.unwrap_or([cx, self.surf[cz as usize * WX + cx as usize] as i32 + 1, cz]);
        let tx = self.spawn[0] + 3;
        let tz = self.spawn[2] + 2;
        let ty = self.top_solid(tx, tz) + 1;
        self.tree(tx, ty, tz, TreeKind::Oak, &mut r);

        // 7. Paralleles Licht + alle Chunks als dirty markieren
        self.compute_all_light();
        self.mark_all_dirty();
        self.version = self.version.wrapping_add(1);
    }

    pub fn tree(&mut self, x: i32, y: i32, z: i32, kind: TreeKind, r: &mut Rng) {
        let put = |b: &mut [u8], px: i32, py: i32, pz: i32, id: BlockId, over: bool| {
            if !Self::inside(px, py, pz) { return; }
            let i = Self::idx(px as usize, py as usize, pz as usize);
            let cur = b[i];
            if over || cur == 0 || cur == BlockId::Tallgrass as u8 || BLOCKS[cur as usize].rt == RT_LEAF {
                b[i] = id as u8;
            }
        };
        let blob = |b: &mut [u8], r: &mut Rng, cx: i32, cy: i32, cz: i32, rx: i32, ry: i32, leaf: BlockId| {
            for dy in -ry..=ry {
                for dz in -rx..=rx {
                    for dx in -rx..=rx {
                        let d = (dx * dx) as f32 / ((rx * rx) as f32 + 0.5)
                            + (dy * dy) as f32 / ((ry * ry) as f32 + 0.5)
                            + (dz * dz) as f32 / ((rx * rx) as f32 + 0.5);
                        if d < 1.0 && r.next_f32() > 0.06 + d * 0.15 {
                            put(b, cx + dx, cy + dy, cz + dz, leaf, false);
                        }
                    }
                }
            }
        };
        let b = &mut self.b;
        match kind {
            TreeKind::Oak | TreeKind::Autumn => {
                let big = r.chance(0.18);
                let h = if big { 9 + r.usize(4) as i32 } else { 5 + r.usize(3) as i32 };
                let leaf = if matches!(kind, TreeKind::Autumn) {
                    if r.chance(0.3) { BlockId::Leaves } else { BlockId::Autumnleaf }
                } else {
                    BlockId::Leaves
                };
                for i in 0..h {
                    let id = if r.chance(0.12) { BlockId::Rotwood } else { BlockId::Trunk };
                    put(b, x, y + i, z, id, true);
                    if big {
                        put(b, x + 1, y + i, z, id, true);
                        put(b, x, y + i, z + 1, id, true);
                        let id2 = if r.chance(0.12) { BlockId::Rotwood } else { BlockId::Trunk };
                        put(b, x + 1, y + i, z + 1, id2, true);
                    }
                }
                if big {
                    for a in 0..4 {
                        let dx = [1, -1, 0, 0][a];
                        let dz = [0, 0, 1, -1][a];
                        let by = y + h - 3 - r.usize(3) as i32;
                        for k in 1..4i32 {
                            put(
                                b,
                                x + dx * (k + if dx > 0 { 1 } else { 0 }),
                                by + (k >> 1),
                                z + dz * (k + if dz > 0 { 1 } else { 0 }),
                                BlockId::Trunk,
                                true,
                            );
                        }
                        blob(b, r, x + dx * 5, by + 2, z + dz * 5, 3, 2, leaf);
                    }
                    blob(b, r, x, y + h + 1, z, 5, 3, leaf);
                } else {
                    blob(b, r, x, y + h, z, 3, 3, leaf);
                }
                if r.chance(0.35) {
                    put(b, x + if r.chance(0.5) { 1 } else { -1 }, y + h - 1, z, BlockId::Lootnest, false);
                }
            }
            TreeKind::Birch => {
                let h = 6 + r.usize(3) as i32;
                for i in 0..h {
                    put(b, x, y + i, z, BlockId::Birch, true);
                }
                blob(b, r, x, y + h - 1, z, 2, 3, BlockId::Birchleaf);
                if r.chance(0.25) {
                    put(b, x, y + h + 2, z, BlockId::Lootnest, false);
                }
            }
            TreeKind::Pine => {
                let h = 8 + r.usize(6) as i32;
                for i in 0..h {
                    put(b, x, y + i, z, BlockId::Pine, true);
                }
                for i in 2..(h + 2) {
                    let rad = (((h + 2 - i) as f32 / 3.2) + if i % 2 != 0 { 0.6 } else { 0.0 }).round().max(0.0) as i32;
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            if dx.abs() + dz.abs() <= rad + if rad > 1 { 1 } else { 0 } {
                                put(b, x + dx, y + i, z + dz, BlockId::Pineleaf, false);
                            }
                        }
                    }
                }
                put(b, x, y + h + 1, z, BlockId::Pineleaf, false);
            }
            TreeKind::Dead => {
                let h = 6 + r.usize(6) as i32;
                for i in 0..h {
                    let id = if r.chance(0.55) { BlockId::Rotwood } else { BlockId::Trunk };
                    put(b, x, y + i, z, id, true);
                }
                for a in 0..2 {
                    let dx = if r.chance(0.5) { 1 } else { -1 };
                    let by = y + h - 2 - a * 2;
                    put(b, x + dx, by, z, BlockId::Rotwood, true);
                    put(b, x + dx * 2, by + 1, z, BlockId::Rotwood, true);
                }
                if r.chance(0.4) {
                    put(b, x, y + h, z, BlockId::Lootnest, false);
                }
            }
        }
    }
}
