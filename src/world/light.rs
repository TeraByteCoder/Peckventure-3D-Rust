//! Schnelles Himmels- & Blocklicht (paralleler Spaltenpass + flache BFS-Queue ohne Modulo).

use crate::data::blocks::BLOCKS;
use crate::world::{World, NCY, WX, WY, WZ, sec_key, NCX};

impl World {
    pub fn compute_all_light(&mut self) {
        let n_threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 12);
        let rows_per = (WZ + n_threads - 1) / n_threads;

        // 1. Paralleler vertikaler Himmelslicht-Pass + gleichzeitiges Sammeln aller Blocklicht-Quellen
        //    (spart einen kompletten Single-Thread-Scan über 14,1 Mio. Voxel!)
        let b_ref = &self.b;
        let mut emit_lists: Vec<Vec<u32>> = vec![Vec::new(); n_threads];
        std::thread::scope(|sc| {
            let l_chunks = self.l.chunks_mut(rows_per * WX * WY);
            let h_chunks = self.height.chunks_mut(rows_per * WX);
            for (ti, ((lc, hc), emits)) in l_chunks.zip(h_chunks).zip(emit_lists.iter_mut()).enumerate() {
                let z0 = ti * rows_per;
                sc.spawn(move || {
                    let nz = hc.len() / WX;
                    for lz in 0..nz {
                        let gz = z0 + lz;
                        for x in 0..WX {
                            let local_base = (lz * WX + x) * WY;
                            let global_base = (gz * WX + x) * WY;
                            let mut s: i32 = 15;
                            let mut hs = false;
                            let mut h_val = 0u8;
                            for y in (0..WY).rev() {
                                let id = b_ref[global_base + y] as usize;
                                let def = &BLOCKS[id];
                                if def.emit != 0 {
                                    emits.push((global_base + y) as u32);
                                }
                                if def.opaq {
                                    if !hs {
                                        h_val = y as u8;
                                    }
                                    lc[local_base + y] = def.emit;
                                    // Darunter kein direktes Himmelslicht, aber Blocklicht-Quellen einsammeln
                                    for yy in 0..y {
                                        let cid = b_ref[global_base + yy] as usize;
                                        let ce = BLOCKS[cid].emit;
                                        if ce != 0 {
                                            emits.push((global_base + yy) as u32);
                                            lc[local_base + yy] = ce;
                                        } else {
                                            lc[local_base + yy] = 0;
                                        }
                                    }
                                    break;
                                }
                                s -= def.ldim as i32;
                                if s < 0 { s = 0; }
                                lc[local_base + y] = ((s as u8) << 4) | def.emit;
                                if s < 15 && !hs {
                                    h_val = y as u8;
                                    hs = true;
                                }
                            }
                            hc[lz * WX + x] = h_val;
                        }
                    }
                });
            }
        });

        // 2. Himmelslicht seitlich ausbreiten (parallele Seed-Sammlung über alle Zeilen)
        let mut sky_seed_lists: Vec<Vec<u32>> = vec![Vec::new(); n_threads];
        let h_ref = &self.height;
        let l_ref = &self.l;
        std::thread::scope(|sc| {
            for (ti, seeds) in sky_seed_lists.iter_mut().enumerate() {
                let z0 = ti * rows_per;
                let z1 = (z0 + rows_per).min(WZ);
                sc.spawn(move || {
                    for z in z0..z1 {
                        for x in 0..WX {
                            let k = z * WX + x;
                            let h = h_ref[k] as usize;
                            let mut mh = h;
                            if x > 0 { mh = mh.max(h_ref[k - 1] as usize); }
                            if x + 1 < WX { mh = mh.max(h_ref[k + 1] as usize); }
                            if z > 0 { mh = mh.max(h_ref[k - WX] as usize); }
                            if z + 1 < WZ { mh = mh.max(h_ref[k + WX] as usize); }
                            let base = k * WY;
                            let y_hi = mh.min(WY - 1);
                            for y in h..=y_hi {
                                if (l_ref[base + y] >> 4) > 1 {
                                    seeds.push((base + y) as u32);
                                }
                            }
                        }
                    }
                });
            }
        });
        let total_sky: usize = sky_seed_lists.iter().map(|v| v.len()).sum();
        let mut q: Vec<u32> = Vec::with_capacity(total_sky.max(1 << 16));
        for v in sky_seed_lists {
            q.extend_from_slice(&v);
        }
        Self::flood_raw(&self.b, &mut self.l, &mut q, true, None);

        // 3. Blocklicht-Quellen aus Step 1 direkt ausbreiten
        q.clear();
        for v in emit_lists {
            q.extend_from_slice(&v);
        }
        Self::flood_raw(&self.b, &mut self.l, &mut q, false, None);
    }

    /// Schnelles lokales `relight` nach Abbauen/Setzen eines Blocks.
    pub fn relight(&mut self, x: i32, y: i32, z: i32) {
        const R0: i32 = 15;
        let x0 = (x - R0).max(0);
        let x1 = (x + R0).min(WX as i32 - 1);
        let z0 = (z - R0).max(0);
        let z1 = (z + R0).min(WZ as i32 - 1);
        let y0 = (y - R0).max(0);
        let y1 = WY as i32 - 1;

        for zz in z0..=z1 {
            for xx in x0..=x1 {
                let k2 = zz as usize * WX + xx as usize;
                let base = k2 * WY;
                let mut s: i32 = 15;
                let mut hset = false;
                for yy in (y0 as usize..WY).rev() {
                    let id = self.b[base + yy] as usize;
                    let def = &BLOCKS[id];
                    if def.opaq {
                        if !hset {
                            self.height[k2] = yy as u8;
                            hset = true;
                        }
                        s = 0;
                        self.l[base + yy] = 0;
                        continue;
                    }
                    if s > 0 {
                        s -= def.ldim as i32;
                        if s < 0 { s = 0; }
                    }
                    self.l[base + yy] = ((s as u8) << 4) | def.emit;
                }
            }
        }

        let ylo = (y0 - 1).max(0) as usize;
        let bx0 = (x0 - 1).max(0);
        let bx1 = (x1 + 1).min(WX as i32 - 1);
        let bz0 = (z0 - 1).max(0);
        let bz1 = (z1 + 1).min(WZ as i32 - 1);
        let bounds = [x0, y0, z0, x1, y1, z1];

        let mut q = std::mem::take(&mut self.relight_q);
        for sky in [true, false] {
            q.clear();
            for zz in bz0..=bz1 {
                for xx in bx0..=bx1 {
                    let base = (zz as usize * WX + xx as usize) * WY;
                    for yy in ylo..WY {
                        let lv = self.l[base + yy];
                        let v = if sky { lv >> 4 } else { lv & 0x0F };
                        if v > 1 {
                            q.push((base + yy) as u32);
                        }
                    }
                }
            }
            Self::flood_raw(&self.b, &mut self.l, &mut q, sky, Some(bounds));
        }
        self.relight_q = q;

        // Betroffene Chunks als dirty markieren
        let cx0 = (x0 as usize) >> 4;
        let cx1 = (x1 as usize) >> 4;
        let cz0 = (z0 as usize) >> 4;
        let cz1 = (z1 as usize) >> 4;
        let cy0 = ((y0 - 1).max(0) as usize) >> 4;
        for cz in cz0..=cz1 {
            for cx in cx0..=cx1 {
                for cy in cy0..NCY {
                    self.dirty.insert(sec_key(cx, cy, cz));
                }
            }
        }
        let _ = NCX;
    }

    /// Cachefreundlicher BFS-Flood-Fill ohne Ringpuffer-Modulo.
    fn flood_raw(b: &[u8], l: &mut [u8], q: &mut Vec<u32>, sky: bool, bounds: Option<[i32; 6]>) {
        let shift: u8 = if sky { 4 } else { 0 };
        let mask: u8 = if sky { 0xF0 } else { 0x0F };
        let inv_mask: u8 = !mask;
        const SX: usize = WY;
        const SZ: usize = WX * WY;

        let mut head = 0usize;
        while head < q.len() {
            let i = q[head] as usize;
            head += 1;
            let v = (l[i] & mask) >> shift;
            if v <= 1 { continue; }
            let y = i % WY;
            let xz = i / WY;
            let x = xz % WX;
            let z = xz / WX;

            // Inline 6 Nachbarn ohne dynamisches Array
            // -X
            if x > 0 {
                let ni = i - SX;
                if bounds.map_or(true, |bx| (x as i32 - 1) >= bx[0]) {
                    let def = &BLOCKS[b[ni] as usize];
                    if !def.opaq {
                        let nv = v.saturating_sub(1 + def.ldim);
                        if nv > ((l[ni] & mask) >> shift) {
                            l[ni] = (l[ni] & inv_mask) | (nv << shift);
                            q.push(ni as u32);
                        }
                    }
                }
            }
            // +X
            if x + 1 < WX {
                let ni = i + SX;
                if bounds.map_or(true, |bx| (x as i32 + 1) <= bx[3]) {
                    let def = &BLOCKS[b[ni] as usize];
                    if !def.opaq {
                        let nv = v.saturating_sub(1 + def.ldim);
                        if nv > ((l[ni] & mask) >> shift) {
                            l[ni] = (l[ni] & inv_mask) | (nv << shift);
                            q.push(ni as u32);
                        }
                    }
                }
            }
            // -Z
            if z > 0 {
                let ni = i - SZ;
                if bounds.map_or(true, |bx| (z as i32 - 1) >= bx[2]) {
                    let def = &BLOCKS[b[ni] as usize];
                    if !def.opaq {
                        let nv = v.saturating_sub(1 + def.ldim);
                        if nv > ((l[ni] & mask) >> shift) {
                            l[ni] = (l[ni] & inv_mask) | (nv << shift);
                            q.push(ni as u32);
                        }
                    }
                }
            }
            // +Z
            if z + 1 < WZ {
                let ni = i + SZ;
                if bounds.map_or(true, |bx| (z as i32 + 1) <= bx[5]) {
                    let def = &BLOCKS[b[ni] as usize];
                    if !def.opaq {
                        let nv = v.saturating_sub(1 + def.ldim);
                        if nv > ((l[ni] & mask) >> shift) {
                            l[ni] = (l[ni] & inv_mask) | (nv << shift);
                            q.push(ni as u32);
                        }
                    }
                }
            }
            // -Y (Sonnenlicht fällt ungeschwächt nach unten!)
            if y > 0 {
                let ni = i - 1;
                if bounds.map_or(true, |bx| (y as i32 - 1) >= bx[1]) {
                    let def = &BLOCKS[b[ni] as usize];
                    if !def.opaq {
                        let nv = if sky && v == 15 && def.ldim == 0 {
                            15
                        } else {
                            v.saturating_sub(1 + def.ldim)
                        };
                        if nv > ((l[ni] & mask) >> shift) {
                            l[ni] = (l[ni] & inv_mask) | (nv << shift);
                            q.push(ni as u32);
                        }
                    }
                }
            }
            // +Y
            if y + 1 < WY {
                let ni = i + 1;
                if bounds.map_or(true, |bx| (y as i32 + 1) <= bx[4]) {
                    let def = &BLOCKS[b[ni] as usize];
                    if !def.opaq {
                        let nv = v.saturating_sub(1 + def.ldim);
                        if nv > ((l[ni] & mask) >> shift) {
                            l[ni] = (l[ni] & inv_mask) | (nv << shift);
                            q.push(ni as u32);
                        }
                    }
                }
            }
        }
    }
}
