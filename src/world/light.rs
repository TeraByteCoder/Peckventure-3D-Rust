//! Himmels- & Blocklicht mit inkrementeller Ausbreitung über geladene Chunks.

use crate::data::blocks::BLOCKS;
use crate::world::{World, NCY, WY, chunk_local, chunk_of, sec_key, voxel_idx, CS};

const INF_BOUNDS: [i32; 6] = [i32::MIN / 2, 0, i32::MIN / 2, i32::MAX / 2, WY as i32 - 1, i32::MAX / 2];

#[inline]
fn mark_light_dirty(world: &mut World, x: i32, y: i32, z: i32) {
    let cs = CS as i32;
    let cx = x.div_euclid(cs);
    let cz = z.div_euclid(cs);
    let cy = y / cs;
    let lx = x.rem_euclid(cs);
    let ly = y.rem_euclid(cs);
    let lz = z.rem_euclid(cs);
    let dx0 = if lx == 0 { -1 } else { 0 };
    let dx1 = if lx == cs - 1 { 1 } else { 0 };
    let dy0 = if ly == 0 { -1 } else { 0 };
    let dy1 = if ly == cs - 1 { 1 } else { 0 };
    let dz0 = if lz == 0 { -1 } else { 0 };
    let dz1 = if lz == cs - 1 { 1 } else { 0 };
    for dz in dz0..=dz1 {
        let nz = cz + dz;
        for dx in dx0..=dx1 {
            let nx = cx + dx;
            if !world.chunks.contains_key(&(nx, nz)) { continue; }
            for dy in dy0..=dy1 {
                let ny = cy + dy;
                if ny >= 0 && ny < NCY as i32 {
                    world.dirty.insert(sec_key(nx, ny, nz));
                }
            }
        }
    }
}

fn direct_sky_column(ch: &mut crate::world::Chunk, ci: usize) {
    let base = ci * WY;
    let mut s: i32 = 15;
    let mut blocked = false;
    for y in (0..WY).rev() {
        let id = ch.b[base + y] as usize;
        let def = &BLOCKS[id];
        let old = ch.l[base + y];
        let sky = if def.opaq {
            blocked = true;
            0u8
        } else if blocked {
            0u8
        } else {
            s -= def.ldim as i32;
            if s < 0 { s = 0; }
            s as u8
        };
        ch.l[base + y] = (sky << 4) | (old & 0x0F);
    }
}

/// Direktlicht (Himmel + Eigenemission) direkt auf einem `Chunk` (thread-safe für Worker!).
pub fn init_chunk_light_direct(ch: &mut crate::world::Chunk) {
    for ci in 0..CS * CS {
        direct_sky_column(ch, ci);
        let base = ci * WY;
        for y in 0..WY {
            let emit = BLOCKS[ch.b[base + y] as usize].emit;
            if emit != 0 {
                ch.l[base + y] = (ch.l[base + y] & 0xF0) | emit;
            }
        }
    }
}

/// Direktlicht (Himmel + Eigenemission) für einen neu eingefügten Chunk setzen.
pub fn init_chunk_light(world: &mut World, cx: i32, cz: i32) {
    let Some(ch) = world.chunks.get_mut(&(cx, cz)) else { return; };
    init_chunk_light_direct(ch);
}

fn flood(world: &mut World, q: &mut Vec<(i32, i32, i32)>, sky: bool, bounds: [i32; 6]) {
    if q.is_empty() {
        return;
    }
    let shift: u8 = if sky { 4 } else { 0 };
    let mask: u8 = if sky { 0xF0 } else { 0x0F };
    let inv_mask: u8 = !mask;
    let mut head = 0usize;
    while head < q.len() {
        let (x, y, z) = q[head];
        head += 1;
        let ck = chunk_of(x, z);
        let v = {
            let Some(ch) = world.chunks.get(&ck) else { continue; };
            let (lx, lz) = chunk_local(x, z);
            (ch.l[voxel_idx(lx, y as usize, lz)] & mask) >> shift
        };
        if v <= 1 { continue; }
        let dirs: [(i32, i32, i32); 6] = [
            (x + 1, y, z),
            (x - 1, y, z),
            (x, y + 1, z),
            (x, y - 1, z),
            (x, y, z + 1),
            (x, y, z - 1),
        ];
        for (d, (nx, ny, nz)) in dirs.into_iter().enumerate() {
            if nx < bounds[0] || nx > bounds[3] || ny < bounds[1] || ny > bounds[4] || nz < bounds[2] || nz > bounds[5] {
                continue;
            }
            if ny < 0 || ny >= WY as i32 { continue; }
            let nck = chunk_of(nx, nz);
            let changed = {
                let Some(nch) = world.chunks.get_mut(&nck) else { continue; };
                let (nlx, nlz) = chunk_local(nx, nz);
                let ni = voxel_idx(nlx, ny as usize, nlz);
                let def = &BLOCKS[nch.b[ni] as usize];
                if def.opaq { continue; }
                let nv = if sky && d == 3 && v == 15 && def.ldim == 0 {
                    15u8
                } else {
                    v.saturating_sub(1 + def.ldim)
                };
                let old = nch.l[ni];
                let oldn = (old & mask) >> shift;
                if nv > oldn {
                    nch.l[ni] = (old & inv_mask) | (nv << shift);
                    true
                } else {
                    false
                }
            };
            if changed {
                mark_light_dirty(world, nx, ny, nz);
                q.push((nx, ny, nz));
            }
        }
    }
}

fn mark_dirty_area(world: &mut World, x0: i32, x1: i32, z0: i32, z1: i32, all_y: bool, y0: i32, y1: i32) {
    let (cx0, cz0) = chunk_of(x0, z0);
    let (cx1, cz1) = chunk_of(x1, z1);
    let cy0 = if all_y { 0 } else { (y0.max(0) / CS as i32).min(NCY as i32 - 1) };
    let cy1 = if all_y { NCY as i32 - 1 } else { (y1.max(0) / CS as i32).min(NCY as i32 - 1) };
    for cz in cz0..=cz1 {
        for cx in cx0..=cx1 {
            if !world.chunks.contains_key(&(cx, cz)) { continue; }
            for cy in cy0..=cy1 {
                world.dirty.insert(sec_key(cx, cy, cz));
            }
        }
    }
}

/// Nach dem Einfügen eines Chunks: Licht in neue & benachbarte geladene Chunks ausbreiten.
pub fn propagate_chunk_insert(world: &mut World, cx: i32, cz: i32) {
    for cy in 0..NCY as i32 {
        world.dirty.insert(sec_key(cx, cy, cz));
    }
    let wx0 = cx * CS as i32;
    let wz0 = cz * CS as i32;
    let mut q_sky: Vec<(i32, i32, i32)> = Vec::with_capacity(512);
    let mut q_blk: Vec<(i32, i32, i32)> = Vec::with_capacity(128);

    // Schneller direkter Slice-Scan über den neuen Chunk (vermeidet ~250k HashMap-Lookups!)
    {
        let Some(ch) = world.chunks.get(&(cx, cz)) else { return; };
        for lz in 0..CS {
            let gz = wz0 + lz as i32;
            for lx in 0..CS {
                let gx = wx0 + lx as i32;
                let ci = lz * CS + lx;
                let base = ci * WY;
                let has_px = lx + 1 < CS;
                let has_mx = lx > 0;
                let has_pz = lz + 1 < CS;
                let has_mz = lz > 0;
                for y in 0..WY {
                    let lv = ch.l[base + y];
                    let sv = lv >> 4;
                    let bv = lv & 0x0F;
                    if sv > 1 {
                        let check = |ni: usize| -> bool {
                            let def = &BLOCKS[ch.b[ni] as usize];
                            if def.opaq { return false; }
                            let nv = sv.saturating_sub(1 + def.ldim);
                            (ch.l[ni] >> 4) < nv
                        };
                        if (has_px && check(base + WY + y))
                            || (has_mx && check(base - WY + y))
                            || (has_pz && check(base + CS * WY + y))
                            || (has_mz && check(base - CS * WY + y))
                        {
                            q_sky.push((gx, y as i32, gz));
                        }
                    }
                    if bv > 1 {
                        let check = |ni: usize| -> bool {
                            let def = &BLOCKS[ch.b[ni] as usize];
                            if def.opaq { return false; }
                            let nv = bv.saturating_sub(1 + def.ldim);
                            (ch.l[ni] & 0x0F) < nv
                        };
                        if (has_px && check(base + WY + y))
                            || (has_mx && check(base - WY + y))
                            || (has_pz && check(base + CS * WY + y))
                            || (has_mz && check(base - CS * WY + y))
                            || (y + 1 < WY && check(base + y + 1))
                            || (y > 0 && check(base + y - 1))
                        {
                            q_blk.push((gx, y as i32, gz));
                        }
                    }
                }
            }
        }
    }

    // Rand-Seeds beider Seiten an den 4 Chunk-Kanten (nur wenn wirklich heller als Nachbar!)
    let mut push_edge = |ncx: i32, ncz: i32, fixed_x: Option<usize>, fixed_z: Option<usize>| {
        let Some(nch) = world.chunks.get(&(ncx, ncz)) else { return; };
        let Some(self_ch) = world.chunks.get(&(cx, cz)) else { return; };
        for t in 0..CS {
            let (nlx, nlz, slx, slz) = match (fixed_x, fixed_z) {
                (Some(fx), None) => (fx, t, if fx == 0 { CS - 1 } else { 0 }, t),
                (None, Some(fz)) => (t, fz, t, if fz == 0 { CS - 1 } else { 0 }),
                _ => continue,
            };
            let nbase = (nlz * CS + nlx) * WY;
            let sbase = (slz * CS + slx) * WY;
            let ngx = ncx * CS as i32 + nlx as i32;
            let ngz = ncz * CS as i32 + nlz as i32;
            let sgx = wx0 + slx as i32;
            let sgz = wz0 + slz as i32;
            for y in 0..WY {
                let nlv = nch.l[nbase + y];
                let slv = self_ch.l[sbase + y];
                let nsv = nlv >> 4;
                let ssv = slv >> 4;
                let nbv = nlv & 0x0F;
                let sbv = slv & 0x0F;
                if nsv == ssv && nbv == sbv { continue; }
                let sdef = &BLOCKS[self_ch.b[sbase + y] as usize];
                if !sdef.opaq {
                    if nsv > 1 && nsv.saturating_sub(1 + sdef.ldim) > ssv {
                        q_sky.push((ngx, y as i32, ngz));
                    }
                    if nbv > 1 && nbv.saturating_sub(1 + sdef.ldim) > sbv {
                        q_blk.push((ngx, y as i32, ngz));
                    }
                }
                let ndef = &BLOCKS[nch.b[nbase + y] as usize];
                if !ndef.opaq {
                    if ssv > 1 && ssv.saturating_sub(1 + ndef.ldim) > nsv {
                        q_sky.push((sgx, y as i32, sgz));
                    }
                    if sbv > 1 && sbv.saturating_sub(1 + ndef.ldim) > nbv {
                        q_blk.push((sgx, y as i32, sgz));
                    }
                }
            }
        }
    };
    push_edge(cx - 1, cz, Some(CS - 1), None);
    push_edge(cx + 1, cz, Some(0), None);
    push_edge(cx, cz - 1, None, Some(CS - 1));
    push_edge(cx, cz + 1, None, Some(0));

    // Nur echte verbessernde Seeds an `flood` übergeben
    flood(world, &mut q_sky, true, INF_BOUNDS);
    flood(world, &mut q_blk, false, INF_BOUNDS);
}

/// Lokales Relight nach Blockänderung (Radius 15; Himmel vertikal vollständig).
pub fn relight(world: &mut World, x: i32, y: i32, z: i32) {
    if y < 0 || y >= WY as i32 { return; }
    const R: i32 = 15;
    let x0 = x - R;
    let x1 = x + R;
    let z0 = z - R;
    let z1 = z + R;
    let yb0 = (y - R).max(0);
    let yb1 = WY as i32 - 1;

    // 1. Direktes Himmelslicht in betroffenen Spalten neu berechnen; Blocklicht im Y-Band zurücksetzen
    for zz in z0..=z1 {
        for xx in x0..=x1 {
            let ck = chunk_of(xx, zz);
            let Some(ch) = world.chunks.get_mut(&ck) else { continue; };
            let (lx, lz) = chunk_local(xx, zz);
            let ci = lz * CS + lx;
            direct_sky_column(ch, ci);
            let base = ci * WY;
            for yy in yb0 as usize..=yb1 as usize {
                let emit = BLOCKS[ch.b[base + yy] as usize].emit;
                ch.l[base + yy] = (ch.l[base + yy] & 0xF0) | emit;
            }
        }
    }

    // 2. Himmelslicht-Flood (voller Y-Bereich innerhalb x/z-Box)
    let sky_bounds = [x0, 0, z0, x1, WY as i32 - 1, z1];
    let mut q: Vec<(i32, i32, i32)> = Vec::new();
    for zz in (z0 - 1)..=(z1 + 1) {
        for xx in (x0 - 1)..=(x1 + 1) {
            if !world.chunks.contains_key(&chunk_of(xx, zz)) { continue; }
            for yy in 0..WY as i32 {
                if world.light(xx, yy, zz) >> 4 > 1 {
                    q.push((xx, yy, zz));
                }
            }
        }
    }
    flood(world, &mut q, true, sky_bounds);

    // 3. Blocklicht-Flood (Y-Band)
    let blk_bounds = [x0, yb0, z0, x1, yb1, z1];
    q.clear();
    for zz in (z0 - 1)..=(z1 + 1) {
        for xx in (x0 - 1)..=(x1 + 1) {
            if !world.chunks.contains_key(&chunk_of(xx, zz)) { continue; }
            for yy in yb0..=yb1 {
                if world.light(xx, yy, zz) & 0x0F > 1 {
                    q.push((xx, yy, zz));
                }
            }
        }
    }
    flood(world, &mut q, false, blk_bounds);

    // 4. Betroffene Sektionen dirty markieren
    mark_dirty_area(world, x0, x1, z0, z1, true, 0, WY as i32 - 1);
    mark_dirty_area(world, x0, x1, z0, z1, false, yb0, yb1);
}
