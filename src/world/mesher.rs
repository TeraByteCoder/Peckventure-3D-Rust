//! **Greedy Chunk-Mesher** mit weichem Licht, Eck-AO & kompaktem 16-Byte-Vertex-Format.
//!
//! - Opake Würfel (`RT_CUBE`) und Wasser (`RT_WATER`) werden pro Chunk-Scheibe **greedy gemergt**
//!   (nur identische `(tex_layer, flags, ao[4], sky[4], blk[4])` Signaturen!).
//! - Dadurch sinkt die Anzahl der Dreiecke auf typischem Gelände/Höhlen massiv (~40–75 % weniger).
//! - Laub (`RT_LEAF`) bleibt nach außen flächengecullt gegen opake Blöcke & gleiche ID.
//! - Kreuzpflanzen (`RT_CROSS`), Fackeln (`RT_TORCH`) und Plattformen (`RT_PLAT`) nutzen exakte UVs (`flags |= 8`).

use crate::data::blocks::{BlockId, BLOCKS, RT_CROSS, RT_CUBE, RT_LEAF, RT_PLAT, RT_TORCH, RT_WATER};
use crate::world::{World, CS, WX, WY};

const AO_LUT: [u8; 4] = [107, 158, 204, 255]; // [0.42, 0.62, 0.80, 1.0] * 255
const SHADE_LUT: [u8; 6] = [209, 209, 255, 140, 179, 179]; // +X -X +Y -Y +Z -Z
const DIRS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

/// Kompaktes 16-Byte-Vertex-Layout (Chunk-lokal in 1/64 Block).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ChunkVert {
    /// Chunk-lokale Position * 64 (0..=1024). `[3]` ist 0 (Alignment / D3D-Kompatibilität).
    pub pos: [i16; 4],
    /// UV: Bei `flags & 8 == 0` in ganzen Kacheln (`0..=16`, GL_REPEAT), sonst `0..=255` -> `0..=1`.
    pub uv: [u8; 2],
    /// `[shade_u8, flags]` (`1`=Wind, `2`=Glow, `4`=Leaf, `8`=FracUV)
    pub a_s: [u8; 2],
    /// `[tex_layer, sky_u8, blk_u8, ao_u8]`
    pub a_l: [u8; 4],
}

#[derive(Default, Clone)]
pub struct MeshData {
    pub verts: Vec<ChunkVert>,
    pub indices: Vec<u32>,
}

impl MeshData {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    #[inline]
    pub fn push_quad(&mut self, v: [ChunkVert; 4], flip: bool) {
        let n = self.verts.len() as u32;
        self.verts.extend_from_slice(&v);
        if flip {
            self.indices.extend_from_slice(&[n + 1, n + 2, n + 3, n + 1, n + 3, n]);
        } else {
            self.indices.extend_from_slice(&[n, n + 1, n + 2, n, n + 2, n + 3]);
        }
    }
}

pub struct SectionMesh {
    pub cx: usize,
    pub cy: usize,
    pub cz: usize,
    pub op: Option<MeshData>,
    pub cut: Option<MeshData>,
    pub wat: Option<MeshData>,
    pub raw_quads: usize,
    pub greedy_quads: usize,
}

/// Vorab berechnete Textur-Layer je Block: `[oben, seite, unten]`.
pub struct TexLookup {
    pub layers: [[u8; 3]; BLOCKS.len()],
}

impl TexLookup {
    pub fn from_atlas(atlas: &crate::data::textures::TextureAtlas) -> Self {
        let mut layers = [[0u8; 3]; BLOCKS.len()];
        for (i, def) in BLOCKS.iter().enumerate() {
            layers[i] = [atlas.layer(def.tex[0]), atlas.layer(def.tex[1]), atlas.layer(def.tex[2])];
        }
        Self { layers }
    }
}

/// Kompakter Greedy-Merge-Schlüssel für ein einzelnes Gesicht.
#[derive(Clone, Copy, PartialEq, Eq)]
struct FaceKey {
    layer: u8,
    flags: u8,
    flip: u8,
    pad: u8,
    /// 4× `[sky_u8, blk_u8, ao_u8]`
    ao: [u8; 4],
    sky: [u8; 4],
    blk: [u8; 4],
}

#[inline]
fn corner_light_ao(
    world: &World,
    x: i32,
    y: i32,
    z: i32,
    nx: i32,
    ny: i32,
    nz: i32,
    u_vec: [i32; 3],
    v_vec: [i32; 3],
    du: i32,
    dv: i32,
    is_leaf_or_water: bool,
    is_water: bool,
) -> (u8, u8, u8, u8) {
    let s1x = nx + u_vec[0] * du;
    let s1y = ny + u_vec[1] * du;
    let s1z = nz + u_vec[2] * du;
    let s2x = nx + v_vec[0] * dv;
    let s2y = ny + v_vec[1] * dv;
    let s2z = nz + v_vec[2] * dv;
    let ccx = s1x + v_vec[0] * dv;
    let ccy = s1y + v_vec[1] * dv;
    let ccz = s1z + v_vec[2] * dv;

    let o1 = if world.opaq_at(s1x, s1y, s1z) { 1u8 } else { 0 };
    let o2 = if world.opaq_at(s2x, s2y, s2z) { 1u8 } else { 0 };
    let oc = if o1 != 0 && o2 != 0 { 1u8 } else if world.opaq_at(ccx, ccy, ccz) { 1u8 } else { 0 };
    let ao_idx = if o1 != 0 && o2 != 0 { 0usize } else { (3 - o1 - o2 - oc) as usize };

    let l0 = world.light(nx, ny, nz);
    let mut sk = (l0 >> 4) as f32;
    let mut bl = (l0 & 0x0F) as f32;
    let mut cnt = 1.0f32;
    if o1 == 0 {
        let l1 = world.light(s1x, s1y, s1z);
        sk += (l1 >> 4) as f32;
        bl += (l1 & 0x0F) as f32;
        cnt += 1.0;
    }
    if o2 == 0 {
        let l2 = world.light(s2x, s2y, s2z);
        sk += (l2 >> 4) as f32;
        bl += (l2 & 0x0F) as f32;
        cnt += 1.0;
    }
    if oc == 0 {
        let l3 = world.light(ccx, ccy, ccz);
        sk += (l3 >> 4) as f32;
        bl += (l3 & 0x0F) as f32;
        cnt += 1.0;
    }
    let mut sk_avg = sk / cnt;
    let bl_avg = bl / cnt;
    if is_leaf_or_water {
        let lo = world.light(x, y, z);
        sk_avg = sk_avg.max((lo >> 4) as f32);
    }
    let sky_u8 = (sk_avg / 15.0 * 255.0).round().clamp(0.0, 255.0) as u8;
    let blk_u8 = (bl_avg / 15.0 * 255.0).round().clamp(0.0, 255.0) as u8;
    let ao_u8 = if is_water { 255 } else { AO_LUT[ao_idx] };
    (ao_idx as u8, sky_u8, blk_u8, ao_u8)
}

#[inline]
fn hash_xyz(x: i32, y: i32, z: i32) -> f32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(z.wrapping_mul(1_440_662_683)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as f64 / 4_294_967_296.0) as f32
}

/// Baut eine einzelne 16×16×16 Chunk-Sektion mit **Greedy Meshing** für opake Würfel & Wasser.
pub fn build_section(world: &World, tex: &TexLookup, cx: usize, cy: usize, cz: usize) -> SectionMesh {
    let x0 = (cx * CS) as i32;
    let y0 = (cy * CS) as i32;
    let z0 = (cz * CS) as i32;

    // Schnellprüfung: völlig leerer Chunk + welche Render-Passes überhaupt gebraucht werden
    let mut has_cube = false;
    let mut has_water = false;
    let mut has_cut = false;
    for dz in 0..CS {
        for dx in 0..CS {
            let base = ((cz * CS + dz) * WX + (cx * CS + dx)) * WY + cy * CS;
            let col = &world.b[base..base + CS];
            // 16-Byte-Schnelltest: leere Spalte sofort überspringen
            let lo = u64::from_ne_bytes(col[0..8].try_into().unwrap());
            let hi = u64::from_ne_bytes(col[8..16].try_into().unwrap());
            if (lo | hi) == 0 {
                continue;
            }
            for &id in col {
                if id == 0 { continue; }
                let rt = BLOCKS[id as usize].rt;
                if rt == RT_CUBE { has_cube = true; }
                else if rt == RT_WATER { has_water = true; }
                else { has_cut = true; }
            }
        }
    }
    if !has_cube && !has_water && !has_cut {
        return SectionMesh { cx, cy, cz, op: None, cut: None, wat: None, raw_quads: 0, greedy_quads: 0 };
    }

    let mut op = MeshData::default();
    let mut cut = MeshData::default();
    let mut wat = MeshData::default();
    let mut raw_quads = 0usize;
    let mut greedy_quads = 0usize;

    // -------------------------------------------------------------
    // 1. Greedy Meshing für opake Würfel (RT_CUBE) & Wasser (RT_WATER)
    // -------------------------------------------------------------
    for is_water_pass in [false, true] {
        if (is_water_pass && !has_water) || (!is_water_pass && !has_cube) {
            continue;
        }
        let target = if is_water_pass { &mut wat } else { &mut op };
        for d in 0..6usize {
            let dir = DIRS[d];
            let a = d >> 1; // 0=X, 1=Y, 2=Z
            let s: i32 = if d & 1 != 0 { -1 } else { 1 };
            let ua = (a + 1) % 3;
            let va = (a + 2) % 3;
            let mut u_vec = [0i32; 3];
            let mut v_vec = [0i32; 3];
            u_vec[ua] = 1;
            v_vec[va] = 1;

            let corners: [[i32; 2]; 4] = if s > 0 {
                [[0, 0], [1, 0], [1, 1], [0, 1]]
            } else {
                [[0, 0], [0, 1], [1, 1], [1, 0]]
            };

            let shade_u8 = SHADE_LUT[d];
            let mut mask: [Option<FaceKey>; CS * CS] = [None; CS * CS];

            for slice in 0..CS as i32 {
                // Scheibe füllen
                let mut any_in_slice = false;
                for v in 0..CS as i32 {
                    for u in 0..CS as i32 {
                        let mut p = [x0, y0, z0];
                        p[a] += slice;
                        p[ua] += u;
                        p[va] += v;
                        let id = world.b[(p[2] as usize * WX + p[0] as usize) * WY + p[1] as usize];
                        let m_idx = (v as usize) * CS + u as usize;
                        if id == 0 {
                            mask[m_idx] = None;
                            continue;
                        }
                        let def = &BLOCKS[id as usize];
                        if is_water_pass {
                            if def.rt != RT_WATER { mask[m_idx] = None; continue; }
                        } else if def.rt != RT_CUBE {
                            mask[m_idx] = None;
                            continue;
                        }
                        let nx = p[0] + dir[0];
                        let ny = p[1] + dir[1];
                        let nz = p[2] + dir[2];
                        let nid = world.get(nx, ny, nz);
                        if is_water_pass {
                            if nid == BlockId::Water as u8 || BLOCKS[nid as usize].opaq {
                                mask[m_idx] = None;
                                continue;
                            }
                        } else if BLOCKS[nid as usize].opaq {
                            mask[m_idx] = None;
                            continue;
                        }

                        raw_quads += 1;
                        any_in_slice = true;
                        let tex_slot = if a == 1 { if s > 0 { 0 } else { 2 } } else { 1 };
                        let layer = tex.layers[id as usize][tex_slot];
                        let flags = if def.glow { 2u8 } else { 0u8 };

                        let mut ao = [0u8; 4];
                        let mut sky = [0u8; 4];
                        let mut blk = [0u8; 4];
                        let mut ao_sum02 = 0u16;
                        let mut ao_sum13 = 0u16;
                        for k in 0..4 {
                            let cu = corners[k][0];
                            let cv = corners[k][1];
                            let du = if cu != 0 { 1 } else { -1 };
                            let dv = if cv != 0 { 1 } else { -1 };
                            let (aoi, skyi, blki, aou8) = corner_light_ao(
                                world, p[0], p[1], p[2], nx, ny, nz, u_vec, v_vec, du, dv, is_water_pass, is_water_pass,
                            );
                            ao[k] = aou8;
                            sky[k] = skyi;
                            blk[k] = blki;
                            if k == 0 || k == 2 { ao_sum02 += aoi as u16; } else { ao_sum13 += aoi as u16; }
                        }
                        let flip = if ao_sum02 < ao_sum13 { 1u8 } else { 0u8 };
                        mask[m_idx] = Some(FaceKey { layer, flags, flip, pad: 0, ao, sky, blk });
                    }
                }
                if !any_in_slice { continue; }

                // 2D Greedy-Merge über (u, v)
                // Wasser mit leicht abgesenkter Oberseite und einheitlicher AO/Licht lässt sich perfekt mergen!
                // Hinweis: Wenn Licht/AO über Ecken variiert, darf nur bei konstanter Licht-Signatur gemergt werden,
                // damit der Vertex-Gradient nicht verzerrt wird!
                let can_merge = |k: &FaceKey| -> bool {
                    k.ao[0] == k.ao[1] && k.ao[1] == k.ao[2] && k.ao[2] == k.ao[3]
                        && k.sky[0] == k.sky[1] && k.sky[1] == k.sky[2] && k.sky[2] == k.sky[3]
                        && k.blk[0] == k.blk[1] && k.blk[1] == k.blk[2] && k.blk[2] == k.blk[3]
                };

                for v in 0..CS {
                    let mut u = 0usize;
                    while u < CS {
                        let Some(key) = mask[v * CS + u] else {
                            u += 1;
                            continue;
                        };
                        let mut w = 1usize;
                        let mut h = 1usize;
                        if can_merge(&key) {
                            while u + w < CS && mask[v * CS + u + w] == Some(key) {
                                w += 1;
                            }
                            'outer: while v + h < CS {
                                for du in 0..w {
                                    if mask[(v + h) * CS + u + du] != Some(key) {
                                        break 'outer;
                                    }
                                }
                                h += 1;
                            }
                        }
                        // Maske leeren
                        for dv in 0..h {
                            for du in 0..w {
                                mask[(v + dv) * CS + u + du] = None;
                            }
                        }

                        // Quad erzeugen (Chunk-lokal * 64)
                        let mut verts = [ChunkVert { pos: [0; 4], uv: [0; 2], a_s: [0; 2], a_l: [0; 4] }; 4];
                        let plane = slice + if s > 0 { 1 } else { 0 };
                        for k in 0..4 {
                            let cu = corners[k][0] * w as i32;
                            let cv = corners[k][1] * h as i32;
                            let mut c = [0i32; 3];
                            c[a] = plane;
                            c[ua] = u as i32 + cu;
                            c[va] = v as i32 + cv;
                            let mut py = c[1] * 64;
                            if is_water_pass && d == 2 {
                                py -= 8; // 0.125 Block tiefer als Luftkante
                            }
                            // Kachel-UV (0..=16) aufrecht auf Seitenflächen
                            let (tu, tv) = if a == 1 {
                                (c[0] as u8, c[2] as u8)
                            } else if a == 0 {
                                let ox = if s > 0 { (CS as i32 - c[2]) as u8 } else { c[2] as u8 };
                                (ox, c[1] as u8)
                            } else {
                                let ox = if s > 0 { c[0] as u8 } else { (CS as i32 - c[0]) as u8 };
                                (ox, c[1] as u8)
                            };
                            verts[k] = ChunkVert {
                                pos: [(c[0] * 64) as i16, py as i16, (c[2] * 64) as i16, 0],
                                uv: [tu, tv],
                                a_s: [shade_u8, key.flags],
                                a_l: [key.layer, key.sky[k], key.blk[k], key.ao[k]],
                            };
                        }
                        target.push_quad(verts, key.flip != 0);
                        greedy_quads += 1;
                        u += w;
                    }
                }
            }
        }
    }

    // -------------------------------------------------------------
    // 2. Laub (RT_LEAF), Kreuzpflanzen (RT_CROSS), Fackeln (RT_TORCH), Plattformen (RT_PLAT)
    // -------------------------------------------------------------
    if has_cut {
    for lz in 0..CS as i32 {
        let z = z0 + lz;
        for lx in 0..CS as i32 {
            let x = x0 + lx;
            let col_base = (z as usize * WX + x as usize) * WY;
            for ly in 0..CS as i32 {
                let y = y0 + ly;
                let id = world.b[col_base + y as usize];
                if id == 0 { continue; }
                let def = &BLOCKS[id as usize];
                let rt = def.rt;
                if rt == RT_CUBE || rt == RT_WATER { continue; }

                if rt == RT_CROSS || rt == RT_TORCH {
                    let li = world.light(x, y, z);
                    let sk = ((li >> 4) as f32 / 15.0 * 255.0).round() as u8;
                    let bl = ((li & 0x0F) as f32 / 15.0 * 255.0).round() as u8;
                    let layer = tex.layers[id as usize][0];
                    let h = hash_xyz(x, y, z);
                    let jx = if rt == RT_TORCH { 0.0 } else { (h - 0.5) * 0.3 };
                    let jz = if rt == RT_TORCH { 0.0 } else { (hash_xyz(z, x, y) - 0.5) * 0.3 };
                    let w_h = if rt == RT_TORCH { 0.32 } else { 0.48 };
                    let ht = if id == BlockId::Tallgrass as u8 || id == BlockId::Fern as u8 {
                        0.85 + h * 0.3
                    } else if rt == RT_TORCH {
                        0.8
                    } else {
                        1.0
                    };
                    let wind = matches!(
                        BlockId::from_u8(id),
                        BlockId::Tallgrass | BlockId::Fern | BlockId::Flower | BlockId::Bush
                    );
                    let flags = 8u8 | if wind { 1 } else { 0 } | if def.glow { 2 } else { 0 };
                    let mx = lx as f32 + 0.5 + jx;
                    let mz = lz as f32 + 0.5 + jz;
                    let py0 = (ly * 64) as i16;
                    let py1 = ((ly as f32 + ht) * 64.0).round() as i16;
                    for d in 0..2 {
                        let ax = w_h;
                        let az = if d != 0 { -w_h } else { w_h };
                        let p0x = ((mx - ax) * 64.0).round() as i16;
                        let p1x = ((mx + ax) * 64.0).round() as i16;
                        let p0z = ((mz - az) * 64.0).round() as i16;
                        let p1z = ((mz + az) * 64.0).round() as i16;
                        let verts = [
                            ChunkVert { pos: [p0x, py0, p0z, 0], uv: [0, 0], a_s: [235, flags], a_l: [layer, sk, bl, 204] },
                            ChunkVert { pos: [p1x, py0, p1z, 0], uv: [255, 0], a_s: [235, flags], a_l: [layer, sk, bl, 204] },
                            ChunkVert { pos: [p1x, py1, p1z, 0], uv: [255, 255], a_s: [235, flags], a_l: [layer, sk, bl, 255] },
                            ChunkVert { pos: [p0x, py1, p0z, 0], uv: [0, 255], a_s: [235, flags], a_l: [layer, sk, bl, 255] },
                        ];
                        cut.push_quad(verts, false);
                        raw_quads += 1;
                        greedy_quads += 1;
                    }
                    continue;
                }

                let is_leaf = rt == RT_LEAF;
                let is_plat = rt == RT_PLAT;
                let target = if is_leaf { &mut cut } else { &mut op };
                let flags = 8u8 | if is_leaf { 4 } else { 0 } | if def.glow { 2 } else { 0 };
                for d in 0..6usize {
                    let dir = DIRS[d];
                    let nx = x + dir[0];
                    let ny = y + dir[1];
                    let nz = z + dir[2];
                    let nid = world.get(nx, ny, nz);
                    if is_leaf {
                        if BLOCKS[nid as usize].opaq || nid == id { continue; }
                    } else if is_plat {
                        if BLOCKS[nid as usize].opaq && d != 3 { continue; }
                    }
                    let a = d >> 1;
                    let s: i32 = if d & 1 != 0 { -1 } else { 1 };
                    let ua = (a + 1) % 3;
                    let va = (a + 2) % 3;
                    let mut u_vec = [0i32; 3];
                    let mut v_vec = [0i32; 3];
                    u_vec[ua] = 1;
                    v_vec[va] = 1;
                    let tex_slot = if a == 1 { if s > 0 { 0 } else { 2 } } else { 1 };
                    let layer = tex.layers[id as usize][tex_slot];
                    let corners: [[i32; 2]; 4] = if s > 0 {
                        [[0, 0], [1, 0], [1, 1], [0, 1]]
                    } else {
                        [[0, 0], [0, 1], [1, 1], [1, 0]]
                    };
                    let mut verts = [ChunkVert { pos: [0; 4], uv: [0; 2], a_s: [0; 2], a_l: [0; 4] }; 4];
                    let mut ao_sum02 = 0u16;
                    let mut ao_sum13 = 0u16;
                    for k in 0..4 {
                        let cu = corners[k][0];
                        let cv = corners[k][1];
                        let mut c = [lx, ly, lz];
                        c[a] += if s > 0 { 1 } else { 0 };
                        c[ua] += cu;
                        c[va] += cv;
                        let mut py = (c[1] * 64) as i16;
                        if is_plat {
                            if a == 1 {
                                py = if s > 0 { ((ly + 1) * 64) as i16 } else { ((ly as f32 + 0.78) * 64.0).round() as i16 };
                            } else {
                                py = if c[1] == ly { ((ly as f32 + 0.78) * 64.0).round() as i16 } else { ((ly + 1) * 64) as i16 };
                            }
                        }
                        let ox = (c[0] - lx) as f32;
                        let oy = (c[1] - ly) as f32;
                        let oz = (c[2] - lz) as f32;
                        let (tu, mut tv) = if a == 1 {
                            (ox, oz)
                        } else if a == 0 {
                            (if s > 0 { 1.0 - oz } else { oz }, oy)
                        } else {
                            (if s > 0 { ox } else { 1.0 - ox }, oy)
                        };
                        if is_plat && a != 1 {
                            tv = tv * 0.22 + 0.78;
                        }
                        let du = if cu != 0 { 1 } else { -1 };
                        let dv = if cv != 0 { 1 } else { -1 };
                        let (aoi, skyi, blki, aou8) = corner_light_ao(
                            world, x, y, z, nx, ny, nz, u_vec, v_vec, du, dv, is_leaf, false,
                        );
                        if k == 0 || k == 2 { ao_sum02 += aoi as u16; } else { ao_sum13 += aoi as u16; }
                        verts[k] = ChunkVert {
                            pos: [(c[0] * 64) as i16, py, (c[2] * 64) as i16, 0],
                            uv: [(tu * 255.0).round() as u8, (tv * 255.0).round() as u8],
                            a_s: [SHADE_LUT[d], flags],
                            a_l: [layer, skyi, blki, aou8],
                        };
                    }
                    target.push_quad(verts, ao_sum02 < ao_sum13);
                    raw_quads += 1;
                    greedy_quads += 1;
                }
            }
        }
    }
    }

    SectionMesh {
        cx,
        cy,
        cz,
        op: if op.is_empty() { None } else { Some(op) },
        cut: if cut.is_empty() { None } else { Some(cut) },
        wat: if wat.is_empty() { None } else { Some(wat) },
        raw_quads,
        greedy_quads,
    }
}
