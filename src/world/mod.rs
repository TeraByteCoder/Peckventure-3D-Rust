//! 3D-Voxel-Welt: unendliche, deterministisch generierte Chunk-Welt mit Nachbarschaftsabfragen, DDA-Raycast & Edit-Persistenz.

pub mod gen;
pub mod light;
pub mod lod;
pub mod mesher;
pub mod terrain;

use crate::data::blocks::{BlockId, BLOCKS};
use std::collections::{HashMap, HashSet};

pub const WY: usize = 128;
pub const SEA: i32 = 30;
pub const CS: usize = 16;
pub const NCY: usize = WY / CS; // 8
pub const CHUNK_VOXELS: usize = CS * CS * WY;
pub const MAP_TEX: usize = 256;
pub const MAP_SPAN: f32 = 512.0;

/// Sektionsschlüssel: `(cx, cy, cz)` in Chunk-Koordinaten (unbegrenzt, auch negativ).
pub type SecKey = (i32, i32, i32);
pub type ChunkKey = (i32, i32);

/// Deterministischer FNV-1a-Hash: wandelt einen Text-Seed in einen `u32`-Welt-Seed um.
pub fn seed_from_str(s: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for &b in s.as_bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16_777_619);
    }
    h.max(1)
}

#[inline]
pub const fn sec_key(cx: i32, cy: i32, cz: i32) -> SecKey {
    (cx, cy, cz)
}

#[inline]
pub const fn sec_coords(key: SecKey) -> (i32, i32, i32) {
    key
}

#[inline]
pub const fn chunk_of(x: i32, z: i32) -> ChunkKey {
    (x.div_euclid(CS as i32), z.div_euclid(CS as i32))
}

#[inline]
pub const fn chunk_local(x: i32, z: i32) -> (usize, usize) {
    (x.rem_euclid(CS as i32) as usize, z.rem_euclid(CS as i32) as usize)
}

#[inline]
pub const fn col_idx(lx: usize, lz: usize) -> usize {
    lz * CS + lx
}

#[inline]
pub const fn voxel_idx(lx: usize, y: usize, lz: usize) -> usize {
    (lz * CS + lx) * WY + y
}

#[derive(Clone, Copy, Debug)]
pub enum TreeKind { Oak, Birch, Pine, Dead, Autumn }

#[derive(Clone, Copy, Debug)]
pub struct BiomeDef {
    pub name: &'static str,
    pub grass: BlockId,
    pub trees: f32,
    pub tree: TreeKind,
}

pub const BIOMES: [BiomeDef; 6] = [
    BiomeDef { name: "Urwald", grass: BlockId::Swampgrass, trees: 0.024, tree: TreeKind::Pine },
    BiomeDef { name: "Nebelhang", grass: BlockId::Swampgrass, trees: 0.020, tree: TreeKind::Pine },
    BiomeDef { name: "Hochwald", grass: BlockId::Swampgrass, trees: 0.022, tree: TreeKind::Pine },
    BiomeDef { name: "Ufergrund", grass: BlockId::Swampgrass, trees: 0.011, tree: TreeKind::Dead },
    BiomeDef { name: "Farnlichtung", grass: BlockId::Swampgrass, trees: 0.008, tree: TreeKind::Pine },
    BiomeDef { name: "Bergbach", grass: BlockId::Swampgrass, trees: 0.006, tree: TreeKind::Pine },
];

pub struct Chunk {
    /// Blöcke in `(lz * CS + lx) * WY + y`
    pub b: Box<[u8]>,
    /// Licht: obere 4 Bit = Himmelslicht, untere 4 Bit = Blocklicht
    pub l: Box<[u8]>,
    pub biome: Box<[u8]>,
    pub surf: Box<[u8]>,
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            b: vec![0u8; CHUNK_VOXELS].into_boxed_slice(),
            l: vec![0u8; CHUNK_VOXELS].into_boxed_slice(),
            biome: vec![0u8; CS * CS].into_boxed_slice(),
            surf: vec![0u8; CS * CS].into_boxed_slice(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub id: u8,
    pub face: [i32; 3],
    pub t: f32,
}

pub struct World {
    pub chunks: HashMap<ChunkKey, Chunk>,
    /// Alle vom Spieler platzierten/entfernten Blöcke, gruppiert nach Chunk (überleben Entladen).
    pub edits: HashMap<ChunkKey, HashMap<SecKey, u8>>,
    /// Schaden je Block (nicht persistiert)
    pub dmg: HashMap<SecKey, f32>,
    pub seed: u32,
    pub spawn: [i32; 3],
    pub dirty: HashSet<SecKey>,
    pub version: u64,
}

impl World {
    pub fn empty() -> Self {
        Self {
            chunks: HashMap::new(),
            edits: HashMap::new(),
            dmg: HashMap::new(),
            seed: 0,
            spawn: [0, 48, 0],
            dirty: HashSet::new(),
            version: 0,
        }
    }

    pub fn new_with_seed(seed: u32) -> Self {
        let spawn = terrain::compute_spawn(seed);
        Self::with_spawn(seed, spawn)
    }

    pub fn with_spawn(seed: u32, spawn: [i32; 3]) -> Self {
        Self {
            chunks: HashMap::new(),
            edits: HashMap::new(),
            dmg: HashMap::new(),
            seed,
            spawn,
            dirty: HashSet::new(),
            version: 0,
        }
    }

    pub fn generate(seed: u32) -> Self {
        Self::new_with_seed(seed)
    }

    #[inline]
    pub fn has_chunk(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }

    #[inline]
    pub fn chunk_at(&self, x: i32, z: i32) -> Option<&Chunk> {
        self.chunks.get(&chunk_of(x, z))
    }

    /// Fügt einen bereits (auf einem Worker-Thread) generierten Chunk inkl. Edits & Lichtausbreitung ein.
    pub fn insert_generated_chunk(&mut self, cx: i32, cz: i32, mut chunk: Chunk, has_init_light: bool) -> bool {
        if self.chunks.contains_key(&(cx, cz)) {
            return false;
        }
        let had_edits = self.apply_edits_to_chunk(cx, cz, &mut chunk);
        if !has_init_light || had_edits {
            light::init_chunk_light_direct(&mut chunk);
        }
        self.chunks.insert((cx, cz), chunk);
        light::propagate_chunk_insert(self, cx, cz);
        true
    }

    fn apply_edits_to_chunk(&self, cx: i32, cz: i32, chunk: &mut Chunk) -> bool {
        let Some(em) = self.edits.get(&(cx, cz)) else { return false; };
        let mut touched_cols = [false; CS * CS];
        for (&(x, y, z), &id) in em {
            let (lx, lz) = chunk_local(x, z);
            if y >= 0 && (y as usize) < WY {
                chunk.b[voxel_idx(lx, y as usize, lz)] = id;
                touched_cols[col_idx(lx, lz)] = true;
            }
        }
        for (ci, &t) in touched_cols.iter().enumerate() {
            if !t { continue; }
            let mut top = 0usize;
            for y in (0..WY).rev() {
                let id = chunk.b[ci * WY + y] as usize;
                if id < BLOCKS.len() && BLOCKS[id].solid {
                    top = y;
                    break;
                }
            }
            chunk.surf[ci] = top as u8;
        }
        true
    }

    /// Erzeugt einen fehlenden Chunk (inkl. Edits, Direktlicht & Lichtausbreitung).
    pub fn ensure_chunk(&mut self, cx: i32, cz: i32) -> bool {
        if self.chunks.contains_key(&(cx, cz)) {
            return false;
        }
        let chunk = gen::generate_chunk(self.seed, self.spawn, cx, cz);
        self.insert_generated_chunk(cx, cz, chunk, false)
    }

    /// Lädt alle Chunks im Rechteck [x0..x1] × [z0..z1] parallel über alle CPU-Kerne.
    pub fn ensure_chunks_rect(&mut self, cx0: i32, cz0: i32, cx1: i32, cz1: i32) {
        let mut missing = Vec::new();
        for cz in cz0..=cz1 {
            for cx in cx0..=cx1 {
                if !self.chunks.contains_key(&(cx, cz)) {
                    missing.push((cx, cz));
                }
            }
        }
        if missing.is_empty() {
            return;
        }
        if missing.len() <= 2 {
            for (cx, cz) in missing {
                self.ensure_chunk(cx, cz);
            }
            return;
        }
        let seed = self.seed;
        let spawn = self.spawn;
        let n_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(2, 12)
            .min(missing.len());
        let chunk_sz = (missing.len() + n_threads - 1) / n_threads;
        let built: Vec<(i32, i32, Chunk)> = std::thread::scope(|sc| {
            let handles: Vec<_> = missing
                .chunks(chunk_sz)
                .map(|slice| {
                    sc.spawn(move || {
                        let mut out = Vec::with_capacity(slice.len());
                        for &(cx, cz) in slice {
                            let mut ch = gen::generate_chunk(seed, spawn, cx, cz);
                            light::init_chunk_light_direct(&mut ch);
                            out.push((cx, cz, ch));
                        }
                        out
                    })
                })
                .collect();
            let mut all = Vec::with_capacity(missing.len());
            for h in handles {
                all.extend(h.join().unwrap());
            }
            all
        });
        for (cx, cz, ch) in built {
            self.insert_generated_chunk(cx, cz, ch, true);
        }
    }

    /// Entlädt Chunks außerhalb eines Chunk-Radius um `(px,pz)`; Edits bleiben erhalten.
    pub fn unload_far(&mut self, px: f32, pz: f32, max_chunk_dist: i32) {
        let (pcx, pcz) = chunk_of(px.floor() as i32, pz.floor() as i32);
        self.chunks.retain(|&(cx, cz), _| (cx - pcx).abs() <= max_chunk_dist && (cz - pcz).abs() <= max_chunk_dist);
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 { return BlockId::Bedrock as u8; }
        if y >= WY as i32 { return BlockId::Air as u8; }
        let Some(ch) = self.chunks.get(&chunk_of(x, z)) else {
            return BlockId::Air as u8;
        };
        let (lx, lz) = chunk_local(x, z);
        ch.b[voxel_idx(lx, y as usize, lz)]
    }

    #[inline]
    pub fn get_id(&self, x: i32, y: i32, z: i32) -> BlockId {
        BlockId::from_u8(self.get(x, y, z))
    }

    #[inline]
    pub fn light(&self, x: i32, y: i32, z: i32) -> u8 {
        if y >= WY as i32 { return 0xF0; }
        if y < 0 { return 0; }
        let Some(ch) = self.chunks.get(&chunk_of(x, z)) else {
            return 0;
        };
        let (lx, lz) = chunk_local(x, z);
        ch.l[voxel_idx(lx, y as usize, lz)]
    }

    #[inline]
    pub fn solid_at(&self, x: i32, y: i32, z: i32) -> bool {
        let id = self.get(x, y, z) as usize;
        id < BLOCKS.len() && BLOCKS[id].solid
    }

    #[inline]
    pub fn opaq_at(&self, x: i32, y: i32, z: i32) -> bool {
        let id = self.get(x, y, z) as usize;
        id < BLOCKS.len() && BLOCKS[id].opaq
    }

    #[inline]
    pub fn surface_y(&self, x: i32, z: i32) -> i32 {
        match self.chunks.get(&chunk_of(x, z)) {
            Some(ch) => {
                let (lx, lz) = chunk_local(x, z);
                ch.surf[col_idx(lx, lz)] as i32
            }
            None => terrain::height_hi(self.seed, x, z),
        }
    }

    pub fn top_solid(&self, x: i32, z: i32) -> i32 {
        let Some(ch) = self.chunks.get(&chunk_of(x, z)) else {
            return terrain::height_hi(self.seed, x, z);
        };
        let (lx, lz) = chunk_local(x, z);
        let ci = col_idx(lx, lz);
        for y in (1..WY).rev() {
            let id = ch.b[ci * WY + y] as usize;
            if id < BLOCKS.len() && BLOCKS[id].solid {
                return y as i32;
            }
        }
        0
    }

    #[inline]
    pub fn biome_at(&self, x: i32, z: i32) -> usize {
        match self.chunks.get(&chunk_of(x, z)) {
            Some(ch) => {
                let (lx, lz) = chunk_local(x, z);
                (ch.biome[col_idx(lx, lz)] as usize).min(BIOMES.len() - 1)
            }
            None => terrain::biome_at(self.seed, x, z),
        }
    }

    /// Nur die vertikale Weltgrenze (unendliche Chunk-Welt).
    #[inline]
    pub fn inside(_x: i32, y: i32, _z: i32) -> bool {
        y >= 0 && y < WY as i32
    }

    #[inline]
    pub fn relight(&mut self, x: i32, y: i32, z: i32) {
        light::relight(self, x, y, z);
    }

    #[inline]
    pub fn mark_dirty_block(&mut self, x: i32, y: i32, z: i32) {
        if y < 0 || y >= WY as i32 { return; }
        for dz in -1i32..=1 {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    let nz = z + dz;
                    if ny < 0 || ny >= WY as i32 { continue; }
                    let (cx, cz) = chunk_of(nx, nz);
                    if !self.chunks.contains_key(&(cx, cz)) { continue; }
                    self.dirty.insert(sec_key(cx, ny / CS as i32, cz));
                }
            }
        }
    }

    pub fn mark_all_dirty(&mut self) {
        let keys: Vec<ChunkKey> = self.chunks.keys().copied().collect();
        for (cx, cz) in keys {
            for cy in 0..NCY as i32 {
                self.dirty.insert(sec_key(cx, cy, cz));
            }
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, id: BlockId) {
        self.set_raw(x, y, z, id as u8);
    }

    fn record_edit(&mut self, x: i32, y: i32, z: i32, id: u8) {
        let ck = chunk_of(x, z);
        let em = self.edits.entry(ck).or_default();
        if id == 0 {
            em.remove(&(x, y, z));
        } else {
            em.insert((x, y, z), id);
        }
        if em.is_empty() {
            self.edits.remove(&ck);
        }
    }

    fn update_surf_column_after_edit(&mut self, x: i32, z: i32) {
        let ck = chunk_of(x, z);
        let (lx, lz) = chunk_local(x, z);
        let ci = col_idx(lx, lz);
        let Some(ch) = self.chunks.get_mut(&ck) else { return; };
        let mut top = 0usize;
        for y in (0..WY).rev() {
            let id = ch.b[ci * WY + y] as usize;
            if id < BLOCKS.len() && BLOCKS[id].solid {
                top = y;
                break;
            }
        }
        ch.surf[ci] = top as u8;
    }

    /// Setzt einen Block inkl. Edit-Aufzeichnung, lokalem Relight & Dirty-Markierung.
    pub fn set_raw(&mut self, x: i32, y: i32, z: i32, id: u8) -> bool {
        if y < 0 || y >= WY as i32 { return false; }
        let ck = chunk_of(x, z);
        let (lx, lz) = chunk_local(x, z);
        let vi = voxel_idx(lx, y as usize, lz);
        let old = {
            let Some(ch) = self.chunks.get(&ck) else { return false; };
            ch.b[vi]
        };
        if old == id { return false; }
        {
            let ch = self.chunks.get_mut(&ck).unwrap();
            ch.b[vi] = id;
        }
        self.record_edit(x, y, z, id);
        self.dmg.remove(&(x, y, z));
        // Oberflächenkarte aktualisieren
        let ci = col_idx(lx, lz);
        let cur_s = self.chunks.get(&ck).map(|c| c.surf[ci] as i32).unwrap_or(0);
        let is_solid = (id as usize) < BLOCKS.len() && BLOCKS[id as usize].solid;
        if is_solid && y >= cur_s {
            if let Some(ch) = self.chunks.get_mut(&ck) {
                ch.surf[ci] = y as u8;
            }
        } else if !is_solid && y == cur_s {
            self.update_surf_column_after_edit(x, z);
        }
        light::relight(self, x, y, z);
        self.mark_dirty_block(x, y, z);
        self.version = self.version.wrapping_add(1);
        true
    }

    /// Wie `set_raw`, aber ohne Relight/Dirty (für Massenänderungen wie Baumfällen/Bossfraß).
    pub fn set_raw_quiet(&mut self, x: i32, y: i32, z: i32, id: u8) -> bool {
        if y < 0 || y >= WY as i32 { return false; }
        let ck = chunk_of(x, z);
        let (lx, lz) = chunk_local(x, z);
        let vi = voxel_idx(lx, y as usize, lz);
        let old = {
            let Some(ch) = self.chunks.get(&ck) else { return false; };
            ch.b[vi]
        };
        if old == id { return false; }
        self.chunks.get_mut(&ck).unwrap().b[vi] = id;
        self.record_edit(x, y, z, id);
        self.dmg.remove(&(x, y, z));
        let ci = col_idx(lx, lz);
        let cur_s = self.chunks.get(&ck).unwrap().surf[ci] as i32;
        let is_solid = (id as usize) < BLOCKS.len() && BLOCKS[id as usize].solid;
        if is_solid && y >= cur_s {
            self.chunks.get_mut(&ck).unwrap().surf[ci] = y as u8;
        } else if !is_solid && y == cur_s {
            self.update_surf_column_after_edit(x, z);
        }
        self.version = self.version.wrapping_add(1);
        true
    }

    /// DDA-Voxel-Strahl (1:1 zu `world.js`).
    pub fn raycast<F>(&self, ox: f32, oy: f32, oz: f32, dx: f32, dy: f32, dz: f32, max_d: f32, mut pred: F) -> Option<RayHit>
    where
        F: FnMut(u8, i32, i32, i32) -> bool,
    {
        let mut x = ox.floor() as i32;
        let mut y = oy.floor() as i32;
        let mut z = oz.floor() as i32;
        let sx = if dx > 0.0 { 1 } else if dx < 0.0 { -1 } else { 0 };
        let sy = if dy > 0.0 { 1 } else if dy < 0.0 { -1 } else { 0 };
        let sz = if dz > 0.0 { 1 } else if dz < 0.0 { -1 } else { 0 };
        let tdx = if dx != 0.0 { (1.0 / dx).abs() } else { 1e9 };
        let tdy = if dy != 0.0 { (1.0 / dy).abs() } else { 1e9 };
        let tdz = if dz != 0.0 { (1.0 / dz).abs() } else { 1e9 };
        let mut tmx = if dx != 0.0 { (if sx > 0 { x as f32 + 1.0 - ox } else { ox - x as f32 }) * tdx } else { 1e9 };
        let mut tmy = if dy != 0.0 { (if sy > 0 { y as f32 + 1.0 - oy } else { oy - y as f32 }) * tdy } else { 1e9 };
        let mut tmz = if dz != 0.0 { (if sz > 0 { z as f32 + 1.0 - oz } else { oz - z as f32 }) * tdz } else { 1e9 };
        let mut face = [0i32; 3];
        let mut t = 0.0f32;
        for _ in 0..256 {
            if t > max_d { break; }
            let id = self.get(x, y, z);
            if pred(id, x, y, z) {
                return Some(RayHit { x, y, z, id, face, t });
            }
            if tmx < tmy && tmx < tmz {
                x += sx; t = tmx; tmx += tdx; face = [-sx, 0, 0];
            } else if tmy < tmz {
                y += sy; t = tmy; tmy += tdy; face = [0, -sy, 0];
            } else {
                z += sz; t = tmz; tmz += tdz; face = [0, 0, -sz];
            }
        }
        None
    }

    pub fn edits_flat(&self) -> Vec<(i32, i32, i32, u8)> {
        let mut out = Vec::new();
        for em in self.edits.values() {
            for (&(x, y, z), &id) in em {
                out.push((x, y, z, id));
            }
        }
        out.sort_unstable();
        out
    }

    pub fn load_state(&mut self, seed: u32, spawn: [i32; 3], edits: Vec<(i32, i32, i32, u8)>) -> Result<(), String> {
        *self = World::with_spawn(seed, spawn);
        for (x, y, z, id) in edits {
            if y < 0 || y >= WY as i32 { continue; }
            self.edits.entry(chunk_of(x, z)).or_default().insert((x, y, z), id);
        }
        self.version = self.version.wrapping_add(1);
        Ok(())
    }

    /// Erzeugt eine kompakte Top-Down RGBA8-Kartentextur (`MAP_TEX × MAP_TEX`) um `(center_x, center_z)`.
    pub fn build_map_rgba(&self, center_x: f32, center_z: f32) -> Vec<u8> {
        let n = MAP_TEX;
        let mut rgba = vec![0u8; n * n * 4];
        let mut heights = vec![0i32; n * n];
        let step = MAP_SPAN / n as f32;
        let ox = center_x - MAP_SPAN * 0.5;
        let oz = center_z - MAP_SPAN * 0.5;
        let mut top_ids = vec![0u8; n * n];
        for pz in 0..n {
            let wz = (oz + (pz as f32 + 0.5) * step).floor() as i32;
            for px in 0..n {
                let wx = (ox + (px as f32 + 0.5) * step).floor() as i32;
                let (id, h) = self.map_top(wx, wz);
                let k = pz * n + px;
                top_ids[k] = id;
                heights[k] = h;
            }
        }
        for pz in 0..n {
            for px in 0..n {
                let k = pz * n + px;
                let id = top_ids[k] as usize;
                let mut col = BLOCKS.get(id).and_then(|b| b.map_col)
                    .map(|c| c.to_u8_rgba(1.0))
                    .unwrap_or([26, 36, 48, 255]);
                let h = heights[k];
                let hl = if px > 0 { heights[k - 1] } else { h };
                let hu = if pz > 0 { heights[k - n] } else { h };
                let slope = ((h - hl) + (h - hu)).clamp(-4, 4) as f32 * 0.055;
                let shade = (0.95 + slope).clamp(0.7, 1.2);
                let o = k * 4;
                rgba[o] = (col[0] as f32 * shade).clamp(0.0, 255.0) as u8;
                rgba[o + 1] = (col[1] as f32 * shade).clamp(0.0, 255.0) as u8;
                rgba[o + 2] = (col[2] as f32 * shade).clamp(0.0, 255.0) as u8;
                rgba[o + 3] = 255;
                col[3] = 255;
            }
        }
        rgba
    }

    fn map_top(&self, x: i32, z: i32) -> (u8, i32) {
        let ck = chunk_of(x, z);
        if let Some(ch) = self.chunks.get(&ck) {
            let (lx, lz) = chunk_local(x, z);
            let ci = col_idx(lx, lz);
            let base = ci * WY;
            for y in (0..WY).rev() {
                let id = ch.b[base + y];
                if id == 0 { continue; }
                if BLOCKS[id as usize].map_col.is_some() {
                    return (id, y as i32);
                }
            }
            let h = ch.surf[ci] as i32;
            let id = ch.b[base + h.max(0) as usize];
            return (id, h);
        }
        let id = terrain::top_block_id(self.seed, x, z);
        let h = terrain::height_hi(self.seed, x, z);
        (id, h)
    }
}
