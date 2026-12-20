//! 3D-Voxel-Welt: Speicher, Nachbarschaftsabfragen, DDA-Raycast & RLE-Speicherformat.

pub mod gen;
pub mod light;
pub mod lod;
pub mod mesher;

use crate::data::blocks::{BlockId, BLOCKS};
use crate::engine::f2;
use base64::Engine as _;
use std::collections::{HashMap, HashSet};

pub const WX: usize = 384;
pub const WZ: usize = 384;
pub const WY: usize = 96;
pub const SEA: i32 = 30;
pub const CS: usize = 16;
pub const NCX: usize = WX / CS; // 24
pub const NCZ: usize = WZ / CS; // 24
pub const NCY: usize = WY / CS; // 6
pub const NSEC: usize = NCX * NCZ * NCY; // 3456
pub const TOTAL_VOXELS: usize = WX * WZ * WY; // 14,155,776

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
pub const fn sec_key(cx: usize, cy: usize, cz: usize) -> usize {
    (cz * NCX + cx) * NCY + cy
}

#[inline]
pub const fn sec_coords(key: usize) -> (usize, usize, usize) {
    let cy = key % NCY;
    let xz = key / NCY;
    let cx = xz % NCX;
    let cz = xz / NCX;
    (cx, cy, cz)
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
    BiomeDef { name: "Eichenwald", grass: BlockId::Grass, trees: 0.034, tree: TreeKind::Oak },
    BiomeDef { name: "Birkenhain", grass: BlockId::Grass, trees: 0.030, tree: TreeKind::Birch },
    BiomeDef { name: "Kiefernhöhen", grass: BlockId::Snow, trees: 0.028, tree: TreeKind::Pine },
    BiomeDef { name: "Moorsenke", grass: BlockId::Swampgrass, trees: 0.012, tree: TreeKind::Dead },
    BiomeDef { name: "Herbstwald", grass: BlockId::Grass, trees: 0.030, tree: TreeKind::Autumn },
    BiomeDef { name: "Lichtung", grass: BlockId::Grass, trees: 0.004, tree: TreeKind::Oak },
];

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
    /// Blöcke in Y-zusammenhängendem Layout: `(z * WX + x) * WY + y`
    pub b: Vec<u8>,
    /// Licht: obere 4 Bit = Himmelslicht, untere 4 Bit = Blocklicht
    pub l: Vec<u8>,
    /// Höchster lichtblockender Block je Säule
    pub height: Vec<u8>,
    pub biome: Vec<u8>,
    pub surf: Vec<u8>,
    pub dmg: HashMap<usize, f32>,
    pub seed: u32,
    pub spawn: [i32; 3],
    pub dirty: HashSet<usize>,
    pub rooms: Vec<[i32; 5]>,
    pub version: u64,
    /// Wiederverwendbare BFS-Warteschlange für lokales `relight`
    relight_q: Vec<u32>,
}

impl World {
    pub fn empty() -> Self {
        Self {
            b: vec![0; TOTAL_VOXELS],
            l: vec![0; TOTAL_VOXELS],
            height: vec![0; WX * WZ],
            biome: vec![0; WX * WZ],
            surf: vec![0; WX * WZ],
            dmg: HashMap::new(),
            seed: 0,
            spawn: [WX as i32 / 2, 40, WZ as i32 / 2],
            dirty: HashSet::new(),
            rooms: Vec::new(),
            version: 0,
            relight_q: Vec::with_capacity(1 << 16),
        }
    }

    #[inline]
    pub const fn idx(x: usize, y: usize, z: usize) -> usize {
        (z * WX + x) * WY + y
    }

    #[inline]
    pub const fn inside(x: i32, y: i32, z: i32) -> bool {
        x >= 0 && x < WX as i32 && z >= 0 && z < WZ as i32 && y >= 0 && y < WY as i32
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 { return BlockId::Bedrock as u8; }
        if x < 0 || x >= WX as i32 || z < 0 || z >= WZ as i32 {
            return if y < SEA - 4 { BlockId::Stone as u8 } else { BlockId::Air as u8 };
        }
        if y >= WY as i32 { return BlockId::Air as u8; }
        self.b[(z as usize * WX + x as usize) * WY + y as usize]
    }

    #[inline]
    pub fn get_id(&self, x: i32, y: i32, z: i32) -> BlockId {
        BlockId::from_u8(self.get(x, y, z))
    }

    #[inline]
    pub fn light(&self, x: i32, y: i32, z: i32) -> u8 {
        if y >= WY as i32 { return 0xF0; }
        if x < 0 || x >= WX as i32 || z < 0 || z >= WZ as i32 || y < 0 { return 0; }
        self.l[(z as usize * WX + x as usize) * WY + y as usize]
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
        let cx = x.clamp(0, WX as i32 - 1) as usize;
        let cz = z.clamp(0, WZ as i32 - 1) as usize;
        self.surf[cz * WX + cx] as i32
    }

    pub fn top_solid(&self, x: i32, z: i32) -> i32 {
        if x < 0 || z < 0 || x >= WX as i32 || z >= WZ as i32 { return SEA; }
        let base = (z as usize * WX + x as usize) * WY;
        for y in (1..WY).rev() {
            let id = self.b[base + y] as usize;
            if id < BLOCKS.len() && BLOCKS[id].solid {
                return y as i32;
            }
        }
        0
    }

    #[inline]
    pub fn biome_at(&self, x: i32, z: i32) -> usize {
        let cx = x.clamp(0, WX as i32 - 1) as usize;
        let cz = z.clamp(0, WZ as i32 - 1) as usize;
        (self.biome[cz * WX + cx] as usize).min(BIOMES.len() - 1)
    }

    #[inline]
    pub fn mark_dirty_block(&mut self, x: i32, y: i32, z: i32) {
        for dz in -1i32..=1 {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x + dx;
                    let ny = y + dy;
                    let nz = z + dz;
                    if !Self::inside(nx, ny, nz) { continue; }
                    let cx = (nx as usize) >> 4;
                    let cy = (ny as usize) >> 4;
                    let cz = (nz as usize) >> 4;
                    self.dirty.insert(sec_key(cx, cy, cz));
                }
            }
        }
    }

    pub fn mark_all_dirty(&mut self) {
        for k in 0..NSEC {
            self.dirty.insert(k);
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, id: BlockId) {
        self.set_raw(x, y, z, id as u8);
    }

    pub fn set_raw(&mut self, x: i32, y: i32, z: i32, id: u8) -> bool {
        if !Self::inside(x, y, z) { return false; }
        let i = Self::idx(x as usize, y as usize, z as usize);
        if self.b[i] == id { return false; }
        self.b[i] = id;
        self.dmg.remove(&i);
        // Oberflächenkarte aktualisieren
        let k2 = z as usize * WX + x as usize;
        let cur_s = self.surf[k2] as i32;
        let is_solid = (id as usize) < BLOCKS.len() && BLOCKS[id as usize].solid;
        if is_solid && y > cur_s {
            self.surf[k2] = y as u8;
        } else if !is_solid && y == cur_s {
            self.surf[k2] = self.top_solid(x, z) as u8;
        }
        self.relight(x, y, z);
        self.mark_dirty_block(x, y, z);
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

    /// Kompakte RLE + Base64 Serialisierung (3 Bytes je Run, 1:1 kompatibel zu JS!).
    pub fn serialize(&self) -> String {
        let b = &self.b;
        let mut out = Vec::with_capacity(b.len() / 8);
        let mut i = 0;
        while i < b.len() {
            let v = b[i];
            let mut n = 1usize;
            while i + n < b.len() && b[i + n] == v && n < 65535 {
                n += 1;
            }
            out.push(v);
            out.push((n & 255) as u8);
            out.push((n >> 8) as u8);
            i += n;
        }
        base64::engine::general_purpose::STANDARD.encode(&out)
    }

    pub fn deserialize(&mut self, b64: &str, seed: u32, spawn: [i32; 3], rooms: Vec<[i32; 5]>) -> Result<(), String> {
        let raw = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
        self.b.fill(0);
        let mut p = 0usize;
        let mut k = 0usize;
        while k + 2 < raw.len() {
            let v = raw[k];
            let n = raw[k + 1] as usize | ((raw[k + 2] as usize) << 8);
            let end = (p + n).min(TOTAL_VOXELS);
            self.b[p..end].fill(v);
            p = end;
            k += 3;
        }
        self.seed = seed;
        self.spawn = spawn;
        self.rooms = rooms;
        let s = (seed % 10000) as i32;
        for z in 0..WZ {
            for x in 0..WX {
                let fx = x as f32;
                let fz = z as f32;
                let bn = f2(fx / 140.0, fz / 140.0, s + 7, 2);
                let bt = f2(fx / 90.0 + 50.0, fz / 90.0, s + 9, 2);
                let bb = if bn > 0.62 { 2 } else if bn < 0.36 { 3 } else if bt > 0.6 { 1 } else if bt < 0.38 { 4 } else if f2(fx / 60.0, fz / 60.0, s + 13, 2) > 0.66 { 5 } else { 0 };
                self.biome[z * WX + x] = bb;
                let mut h = WY - 1;
                let base = (z * WX + x) * WY;
                while h > 0 && !BLOCKS[self.b[base + h] as usize].solid { h -= 1; }
                self.surf[z * WX + x] = h as u8;
            }
        }
        self.dmg.clear();
        self.dirty.clear();
        self.compute_all_light();
        self.mark_all_dirty();
        self.version = self.version.wrapping_add(1);
        Ok(())
    }

    /// Erzeugt eine kompakte Top-Down RGBA8-Minimap-Textur (WX × WZ = 384×384).
    pub fn build_map_rgba(&self) -> Vec<u8> {
        let mut rgba = vec![0u8; WX * WZ * 4];
        for z in 0..WZ {
            for x in 0..WX {
                let k = z * WX + x;
                let base = k * WY;
                let mut h = (self.surf[k] as usize).min(WY - 1);
                let mut col = [26u8, 36, 48, 255];
                // Prüfe auch Laub / Wasser oberhalb der festen Oberfläche
                for y in (h..WY).rev() {
                    let id = self.b[base + y] as usize;
                    if id != 0 {
                        if let Some(mc) = BLOCKS[id].map_col {
                            col = mc.to_u8_rgba(1.0);
                            h = y;
                            break;
                        }
                    }
                }
                if col[0] == 26 && col[1] == 36 && col[2] == 48 {
                    let id = self.b[base + h] as usize;
                    if let Some(mc) = BLOCKS[id].map_col {
                        col = mc.to_u8_rgba(1.0);
                    }
                }
                // Leichte Höhenschattierung für bessere Lesbarkeit
                let hl = if x > 0 { self.surf[k - 1] as i32 } else { h as i32 };
                let hu = if z > 0 { self.surf[k - WX] as i32 } else { h as i32 };
                let slope = ((h as i32 - hl) + (h as i32 - hu)).clamp(-4, 4) as f32 * 0.055;
                let shade = (0.95 + slope).clamp(0.7, 1.2);
                let o = k * 4;
                rgba[o] = (col[0] as f32 * shade).clamp(0.0, 255.0) as u8;
                rgba[o + 1] = (col[1] as f32 * shade).clamp(0.0, 255.0) as u8;
                rgba[o + 2] = (col[2] as f32 * shade).clamp(0.0, 255.0) as u8;
                rgba[o + 3] = 255;
            }
        }
        rgba
    }
}
