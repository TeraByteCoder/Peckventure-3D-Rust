//! Prozedurale 16x16 RGBA8-Texturen für das OpenGL `sampler2DArray` (1:1 zu `3d/src/textures.js`).

use crate::engine::Rng;
use std::collections::HashMap;

pub const TSZ: usize = 16;

#[derive(Clone)]
pub struct Tex {
    pub d: [f32; TSZ * TSZ * 4],
}

impl Default for Tex {
    fn default() -> Self {
        Self { d: [0.0; TSZ * TSZ * 4] }
    }
}

impl Tex {
    #[inline]
    fn set(&mut self, x: i32, y: i32, c: [f32; 3], a: f32) {
        let xx = (x & 15) as usize;
        let yy = (y & 15) as usize;
        let k = (yy * TSZ + xx) * 4;
        self.d[k] = c[0]; self.d[k + 1] = c[1]; self.d[k + 2] = c[2]; self.d[k + 3] = a;
    }
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [f32; 4] {
        let k = ((y & 15) * TSZ + (x & 15)) * 4;
        [self.d[k], self.d[k + 1], self.d[k + 2], self.d[k + 3]]
    }
    fn fill(&mut self, c: [f32; 3], a: f32) {
        for y in 0..16 { for x in 0..16 { self.set(x, y, c, a); } }
    }
    fn noise(&mut self, r: &mut Rng, base: [f32; 3], amt: f32, dark: usize) {
        for y in 0..16 {
            for x in 0..16 {
                let f = 1.0 + (r.next_f32() - 0.5) * amt * 2.0;
                self.set(x, y, mul(base, f), 1.0);
            }
        }
        for _ in 0..dark {
            let x = r.irange(0, 15);
            let y = r.irange(0, 15);
            self.set(x, y, mul(base, r.range(0.62, 0.8)), 1.0);
        }
    }
    fn speck(&mut self, r: &mut Rng, col: [f32; 3], n: usize, size: usize) {
        for _ in 0..n {
            let x = r.irange(0, 15);
            let y = r.irange(0, 15);
            for s in 0..size {
                self.set(x + (s % 2) as i32, y + (s >> 1) as i32, mul(col, r.range(0.85, 1.15)), 1.0);
            }
        }
    }
    fn blob(&mut self, r: &mut Rng, col: [f32; 3], n: usize, rmin: f32, rmax: f32) {
        for _ in 0..n {
            let cx = r.range(0.0, 16.0);
            let cy = r.range(0.0, 16.0);
            let rad = r.range(rmin, rmax);
            for y in (cy - rad).floor() as i32..=(cy + rad).ceil() as i32 {
                for x in (cx - rad).floor() as i32..=(cx + rad).ceil() as i32 {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    if dx * dx + dy * dy <= rad * rad {
                        self.set(x, y, mul(col, r.range(0.88, 1.12)), 1.0);
                    }
                }
            }
        }
    }
}

#[inline]
fn rgb(hex: &str) -> [f32; 3] {
    let b = hex.as_bytes();
    let o = if b[0] == b'#' { 1 } else { 0 };
    let n = |c: u8| match c { b'0'..=b'9' => (c - b'0') as f32, b'a'..=b'f' => (c - b'a' + 10) as f32, b'A'..=b'F' => (c - b'A' + 10) as f32, _ => 0.0 };
    [n(b[o]) * 16.0 + n(b[o + 1]), n(b[o + 2]) * 16.0 + n(b[o + 3]), n(b[o + 4]) * 16.0 + n(b[o + 5])]
}
#[inline]
fn mul(a: [f32; 3], f: f32) -> [f32; 3] { [a[0] * f, a[1] * f, a[2] * f] }
#[inline]
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }

pub struct TextureAtlas {
    pub names: Vec<&'static str>,
    pub index: HashMap<&'static str, u8>,
    pub textures: Vec<Tex>,
    /// RGBA8 Zeilen-gespiegelt für OpenGL `sampler2DArray`
    pub gl_data: Vec<u8>,
}

impl TextureAtlas {
    #[inline]
    pub fn layer(&self, name: &str) -> u8 {
        self.index.get(name).copied().unwrap_or(0)
    }

    pub fn build() -> Self {
        let mut r = Rng::new(90210);
        let dirt = rgb("#7a4f30"); let dirt_d = rgb("#5a3820");
        let grass = rgb("#5fa83a"); let grass_l = rgb("#86c64e"); let grass_d = rgb("#3f7f2a");
        let stone = rgb("#7d808a"); let stone_d = rgb("#5c5f69"); let stone_l = rgb("#9a9da6");
        let bark = rgb("#6b4428"); let bark_d = rgb("#4a2e1a"); let bark_l = rgb("#8a5a33");
        let ring = rgb("#c09060"); let ring_d = rgb("#8a6038");
        let leaf = rgb("#3f8a2e"); let leaf_l = rgb("#5fae3e"); let leaf_d = rgb("#2a6020");
        let plank = rgb("#b07a45"); let plank_d = rgb("#80522c");
        let rot = rgb("#6e5a46"); let rot_d = rgb("#4e3e30");
        let amber = rgb("#f0982c"); let amber_l = rgb("#ffd070");
        let iron = rgb("#c8a088"); let crystal = rgb("#7fe0ff"); let crystal_l = rgb("#e0fbff");
        let snow = rgb("#eef4fa"); let snow_d = rgb("#c8d8e8");
        let mud = rgb("#4e3b2c"); let deep = rgb("#3c3a4c"); let deep_d = rgb("#2a2836");
        let sand = rgb("#dccb8e"); let sand_d = rgb("#c0ac70");
        let birch = rgb("#e2dccd"); let birch_d = rgb("#2a2622");
        let pine = rgb("#5a3c26"); let pineleaf = rgb("#2b5e48"); let birchleaf = rgb("#8cc04a");
        let autumn = rgb("#d8742a"); let autumn_r = rgb("#c0442a"); let autumn_y = rgb("#e8b040");
        let swamp = rgb("#4f7a3a"); let bed = rgb("#1e1c26");
        let gravel = rgb("#7d7a78"); let clay = rgb("#a88a76"); let ice = rgb("#a8d8f0");

        let mut names = Vec::new();
        let mut index = HashMap::new();
        let mut textures: Vec<Tex> = Vec::new();
        let mut push = |name: &'static str, t: Tex| {
            let i = textures.len() as u8;
            names.push(name);
            index.insert(name, i);
            textures.push(t);
        };

        push("none", Tex::default());

        let mut t_dirt = Tex::default();
        t_dirt.noise(&mut r, dirt, 0.08, 18); t_dirt.speck(&mut r, dirt_d, 10, 2); t_dirt.speck(&mut r, rgb("#9a6a44"), 6, 1);
        push("dirt", t_dirt.clone());

        let mut t = Tex::default();
        t.noise(&mut r, grass, 0.07, 0); t.speck(&mut r, grass_l, 26, 1); t.speck(&mut r, grass_d, 18, 1);
        push("grass_top", t);

        let mut t = Tex::default();
        t.noise(&mut r, dirt, 0.08, 14); t.speck(&mut r, dirt_d, 8, 2);
        for x in 0..16 { let h = 3 + r.usize(3) as i32; for y in 0..h { t.set(x, y, mul(if y == h - 1 { grass_d } else { grass }, r.range(0.9, 1.1)), 1.0); } }
        push("grass_side", t);

        let mut t_stone = Tex::default();
        t_stone.noise(&mut r, stone, 0.05, 0); t_stone.blob(&mut r, stone_l, 3, 1.0, 2.2); t_stone.blob(&mut r, stone_d, 4, 0.8, 1.8);
        for _ in 0..3 { let (mut x, mut y) = (r.irange(0, 15), r.irange(0, 15)); for _ in 0..5 { t_stone.set(x, y, stone_d, 1.0); x += r.irange(-1, 1); y += 1; } }
        push("stone", t_stone.clone());

        let mut t = Tex::default();
        for x in 0..16 { let base = if x % 4 == 0 { bark_d } else if x % 4 == 2 { bark_l } else { bark }; for y in 0..16 { t.set(x, y, mul(base, r.range(0.88, 1.1)), 1.0); } }
        for _ in 0..8 { let (x, y) = (r.irange(0, 15), r.irange(0, 14)); t.set(x, y, bark_d, 1.0); t.set(x, y + 1, bark_d, 1.0); }
        push("oak_side", t);

        let mut t = Tex::default();
        t.fill(ring, 1.0);
        for y in 0..16 { for x in 0..16 { let d = (x as f32 - 7.5).hypot(y as f32 - 7.5); if d > 7.0 { t.set(x, y, mul(bark, r.range(0.9, 1.1)), 1.0); } else { t.set(x, y, mul(if d.floor() as i32 % 3 == 0 { ring_d } else { ring }, r.range(0.94, 1.06)), 1.0); } } }
        push("oak_top", t);

        let make_leaf = |r: &mut Rng, base: [f32; 3], light: [f32; 3], dark: [f32; 3], extra: Option<[f32; 3]>| -> Tex {
            let mut t = Tex::default();
            for y in 0..16 { for x in 0..16 { let v = r.next_f32(); if v < 0.13 { continue; } let mut c = if v < 0.35 { dark } else if v > 0.85 { light } else { base }; if let Some(ex) = extra { if r.chance(0.08) { c = ex; } } t.set(x, y, mul(c, r.range(0.9, 1.1)), 1.0); } }
            t
        };
        push("leaves", make_leaf(&mut r, leaf, leaf_l, leaf_d, None));
        let mut t = Tex::default();
        for y in 0..16 { for x in 0..16 { if (x + y * 3) % 5 == 0 && r.chance(0.7) { continue; } t.set(x, y, mul(if r.chance(0.3) { mul(pineleaf, 0.7) } else { pineleaf }, r.range(0.85, 1.15)), 1.0); } }
        push("pineleaf", t);
        push("birchleaf", make_leaf(&mut r, birchleaf, rgb("#b0dc6a"), rgb("#6a9a34"), None));
        push("autumnleaf", make_leaf(&mut r, autumn, autumn_y, autumn_r, Some(rgb("#f0d060"))));

        let mut t_plank = Tex::default();
        for y in 0..16 { for x in 0..16 { t_plank.set(x, y, mul(plank, r.range(0.92, 1.06) * if y % 4 == 3 { 0.7 } else { 1.0 }), 1.0); } }
        for rr in 0..4 { let sx = if rr % 2 != 0 { 5 } else { 11 }; for y in (rr * 4)..(rr * 4 + 3) { t_plank.set(sx, y, plank_d, 1.0); } }
        t_plank.speck(&mut r, plank_d, 6, 1);
        push("plank", t_plank.clone());

        let mut t = Tex::default();
        for y in 0..16 { for x in 0..16 { if y < 4 || (y > 6 && (x == 2 || x == 13)) { t.set(x, y, mul(if y < 4 { plank } else { plank_d }, r.range(0.9, 1.08)), 1.0); } } }
        push("platform", t);

        let mut t = Tex::default();
        for x in 0..16 { for y in 0..16 { t.set(x, y, mul(if x % 3 == 0 { rot_d } else { rot }, r.range(0.85, 1.1)), 1.0); } }
        t.blob(&mut r, rgb("#8a7a5a"), 4, 0.8, 1.6);
        for _ in 0..6 { let (x, y) = (r.irange(0, 15), r.irange(0, 15)); t.set(x, y, rgb("#2a1e16"), 1.0); }
        push("rot_side", t);

        let mut t = Tex::default();
        t.noise(&mut r, rot, 0.12, 20); t.blob(&mut r, rot_d, 3, 1.0, 2.5);
        push("rot_top", t);

        let mut t = t_stone.clone(); t.blob(&mut r, amber, 4, 1.0, 2.0); t.speck(&mut r, amber_l, 8, 1); push("amber", t);
        let mut t = t_stone.clone(); t.blob(&mut r, iron, 5, 0.8, 1.5); t.speck(&mut r, rgb("#e8c8b0"), 5, 1); push("iron", t);

        let mut t = Tex::default();
        t.noise(&mut r, deep, 0.06, 0);
        for _ in 0..5 { let (x, y, h) = (r.irange(1, 13), r.irange(1, 12), r.irange(3, 5)); for k in 0..h { t.set(x, y + k, crystal, 1.0); t.set(x + 1, y + k, mul(crystal, 0.8), 1.0); } t.set(x, y, crystal_l, 1.0); }
        push("crystal", t);

        let mut t = Tex::default(); t.noise(&mut r, snow, 0.03, 0); t.speck(&mut r, snow_d, 12, 1); t.speck(&mut r, [255.0, 255.0, 255.0], 6, 1); push("snow", t);
        let mut t = t_dirt.clone(); for x in 0..16 { let h = 4 + r.usize(3) as i32; for y in 0..h { t.set(x, y, mul(snow, r.range(0.93, 1.03)), 1.0); } } push("snow_side", t);
        let mut t_mud = Tex::default(); t_mud.noise(&mut r, mud, 0.08, 10); t_mud.blob(&mut r, mul(mud, 0.75), 4, 1.0, 2.0); push("mud", t_mud.clone());
        let mut t = Tex::default(); t.noise(&mut r, deep, 0.07, 0); t.blob(&mut r, deep_d, 5, 1.0, 2.0); t.speck(&mut r, rgb("#5a5870"), 8, 1); push("deeprock", t);
        let mut t = Tex::default(); t.noise(&mut r, bed, 0.25, 0); t.blob(&mut r, rgb("#0c0a12"), 5, 1.0, 2.5); push("bedrock", t);
        let mut t = Tex::default(); t.noise(&mut r, sand, 0.05, 0); t.speck(&mut r, sand_d, 22, 1); t.speck(&mut r, rgb("#f0e4b0"), 8, 1); push("sand", t);
        let mut t = Tex::default(); t.noise(&mut r, gravel, 0.05, 0); t.blob(&mut r, rgb("#9a9692"), 6, 0.8, 1.6); t.blob(&mut r, rgb("#5a5654"), 6, 0.6, 1.2); push("gravel", t);
        let mut t = Tex::default(); for y in 0..16 { for x in 0..16 { t.set(x, y, mul(clay, r.range(0.94, 1.05) * if y % 5 == 0 { 0.9 } else { 1.0 }), 1.0); } } push("clay", t);
        let mut t = Tex::default(); t.noise(&mut r, ice, 0.04, 0); for _ in 0..3 { let (mut x, mut y) = (r.irange(0, 15), 0); for _ in 0..10 { t.set(x, y, [235.0, 250.0, 255.0], 1.0); x += r.irange(0, 1); y += 1; } } push("ice", t);

        let mut t = Tex::default(); t.noise(&mut r, birch, 0.04, 0);
        for _ in 0..7 { let (y, x, w) = (r.irange(0, 15), r.irange(0, 12), r.irange(2, 5)); for k in 0..w { t.set(x + k, y, birch_d, 1.0); } }
        push("birch_side", t);
        let mut t = Tex::default();
        for y in 0..16 { for x in 0..16 { let d = (x as f32 - 7.5).hypot(y as f32 - 7.5); t.set(x, y, if d > 7.0 { birch } else { mul(if d.floor() as i32 % 3 == 0 { rgb("#c8b088") } else { rgb("#e0cca0") }, r.range(0.95, 1.05)) }, 1.0); } }
        push("birch_top", t);

        let mut t = Tex::default();
        for x in 0..16 { for y in 0..16 { t.set(x, y, mul(pine, r.range(0.82, 1.12) * if (x + (y >> 2)) % 5 == 0 { 0.7 } else { 1.0 }), 1.0); } }
        push("pine_side", t);
        let mut t = Tex::default();
        for y in 0..16 { for x in 0..16 { let d = (x as f32 - 7.5).hypot(y as f32 - 7.5); t.set(x, y, if d > 7.0 { pine } else { mul(if d.floor() as i32 % 2 != 0 { rgb("#b08a5a") } else { rgb("#c8a070") }, r.range(0.95, 1.05)) }, 1.0); } }
        push("pine_top", t);

        let mut t = Tex::default(); t.noise(&mut r, swamp, 0.09, 0); t.blob(&mut r, rgb("#3a5e2a"), 4, 1.0, 2.0); t.speck(&mut r, rgb("#7a9a4a"), 10, 1); push("swamp_top", t);
        let mut t = t_mud; for x in 0..16 { let h = 2 + r.usize(4) as i32; for y in 0..h { t.set(x, y, mul(swamp, r.range(0.85, 1.1)), 1.0); } } push("swamp_side", t);

        let mut t = Tex::default();
        for y in 0..16 { for x in 0..16 { let w = ((x as f32 + y as f32 * 0.5) * 0.8).sin() * 0.5 + 0.5; t.set(x, y, mix(rgb("#1f5a8c"), rgb("#3f86b8"), w * 0.45 + r.next_f32() * 0.1), 0.72); } }
        push("water", t);

        let mut t = Tex::default(); t.noise(&mut r, rgb("#b08a50"), 0.12, 0);
        for y in 0..16 { for x in 0..16 { let d = (x as f32 - 7.5).hypot(y as f32 - 7.5); if d < 4.5 { t.set(x, y, mul(rgb("#3a2414"), r.range(0.8, 1.1)), 1.0); } else if d < 6.0 { t.set(x, y, rgb("#d8b878"), 1.0); } } }
        push("nest_top", t);
        let mut t = t_plank; for y in 4..12 { for x in 4..12 { if (x as f32 - 7.5).hypot(y as f32 - 7.5) < 4.0 { t.set(x, y, rgb("#24160c"), 1.0); } } } push("nest_side", t);

        // Pflanzen & Fackel
        let mut t = Tex::default();
        for _ in 0..9 { let mut x = r.irange(1, 14); let h = r.irange(6, 14); for y in ((16 - h)..=15).rev() { t.set(x, y, mul(if y < 15 - h + 3 { grass_l } else { grass }, r.range(0.85, 1.1)), 1.0); if r.chance(0.25) { x += if r.chance(0.5) { -1 } else { 1 }; } } }
        push("tallgrass", t);

        let mut t = Tex::default();
        for s in 0..3 { let bx = 4 + s * 4; for y in (4..=15).rev() { t.set(bx, y, leaf_d, 1.0); let w = (15 - y) / 3; if y % 2 == 0 { for k in 1..=(3 - (w - 2).abs()) { t.set(bx - k, y - 1, leaf, 1.0); t.set(bx + k, y - 1, leaf_l, 1.0); } } } }
        push("fern", t);

        let mut t = Tex::default();
        let fcols = [rgb("#ff6a8a"), rgb("#ffe060"), rgb("#9a7aff"), [255.0, 255.0, 255.0], rgb("#ff8a3a")];
        for _ in 0..3 { let (x, top) = (r.irange(3, 12), r.irange(4, 9)); let c = *r.pick(&fcols); for y in ((top + 1)..=15).rev() { t.set(x, y, grass_d, 1.0); } t.set(x - 1, top, c, 1.0); t.set(x + 1, top, c, 1.0); t.set(x, top - 1, c, 1.0); t.set(x, top + 1, c, 1.0); t.set(x, top, rgb("#ffd040"), 1.0); t.set(x + 1, top + 5, grass, 1.0); }
        push("flower", t);

        let mut t = Tex::default();
        for y in 4..16 { for x in 1..15 { if ((x as f32 - 7.5) / 7.0).hypot((y as f32 - 10.0) / 6.0) < 1.0 && r.next_f32() > 0.1 { t.set(x, y, mul(if r.chance(0.3) { leaf_d } else { leaf }, r.range(0.9, 1.1)), 1.0); } } }
        for _ in 0..7 { let (x, y) = (r.irange(3, 12), r.irange(6, 13)); t.set(x, y, rgb("#d8304a"), 1.0); t.set(x + 1, y, rgb("#a0203a"), 1.0); }
        push("bush", t);

        let mut t = Tex::default();
        for s in 0..3 { let x = 3 + s * 4 + r.irange(-1, 1); let h = r.irange(4, 9); for y in ((16 - h)..=15).rev() { t.set(x, y, rgb("#cfe8ff"), 1.0); } let cy = 15 - h; for k in -2..=2 { t.set(x + k, cy, rgb("#5ac8ff"), 1.0); } for k in -1..=1 { t.set(x + k, cy - 1, rgb("#9ae4ff"), 1.0); } }
        push("glowshroom", t);

        let mut t = Tex::default();
        for y in (11..=15).rev() { t.set(8, y, rgb("#efe4d0"), 1.0); t.set(7, y, rgb("#e0d4c0"), 1.0); }
        for k in -4..=3 { t.set(8 + k, 10, rgb("#c0302a"), 1.0); if k.abs() < 4 { t.set(8 + k, 9, rgb("#d8403a"), 1.0); } if k.abs() < 3 { t.set(8 + k, 8, rgb("#e0504a"), 1.0); } }
        t.set(6, 9, [255.0, 255.0, 255.0], 1.0); t.set(9, 8, [255.0, 255.0, 255.0], 1.0);
        push("mushroom", t);

        let mut t = Tex::default();
        for y in 2..16 { let x = 8 + ((y as f32 * 0.7).sin() * 2.0).round() as i32; t.set(x, y, rgb("#8a2a3a"), 1.0); }
        for &(cx, cy) in &[(6, 6), (10, 9), (7, 12)] { t.set(cx, cy, rgb("#ff4a5a"), 1.0); t.set(cx + 1, cy, rgb("#ff4a5a"), 1.0); t.set(cx, cy + 1, rgb("#d02a3a"), 1.0); t.set(cx + 1, cy + 1, rgb("#ff8a9a"), 1.0); }
        push("heartroot", t);

        let mut t = Tex::default();
        for y in 9..16 { for x in 1..15 { let e = (x as f32 - 7.5).abs() / 7.0; if y as f32 > 9.0 + e * 3.0 && r.next_f32() > 0.1 { t.set(x, y, mul(rgb("#b08a50"), r.range(0.7, 1.2)), 1.0); } } }
        t.set(6, 9, rgb("#e8f0ff"), 1.0); t.set(7, 9, rgb("#e8f0ff"), 1.0); t.set(9, 9, rgb("#cfe4ff"), 1.0); t.set(6, 8, [255.0; 3], 1.0); t.set(9, 8, [255.0; 3], 1.0);
        push("lootnest", t);

        let mut t = Tex::default();
        for y in 6..16 { t.set(7, y, rgb("#8a5a33"), 1.0); t.set(8, y, rgb("#6b4428"), 1.0); }
        t.set(7, 5, rgb("#ffe9b0"), 1.0); t.set(8, 5, rgb("#ffd070"), 1.0); t.set(7, 4, rgb("#ffb040"), 1.0); t.set(8, 4, rgb("#ff8a2a"), 1.0); t.set(7, 3, rgb("#ff8a2a"), 1.0);
        push("torch", t);

        // In GL-Array packen (Zeilen gespiegelt für OpenGL UV)
        let n = textures.len();
        let mut gl_data = vec![0u8; TSZ * TSZ * 4 * n];
        for (i, tx) in textures.iter().enumerate() {
            let off = i * TSZ * TSZ * 4;
            for y in 0..TSZ {
                for x in 0..TSZ {
                    let src = ((TSZ - 1 - y) * TSZ + x) * 4;
                    let dst = off + (y * TSZ + x) * 4;
                    gl_data[dst] = tx.d[src].clamp(0.0, 255.0) as u8;
                    gl_data[dst + 1] = tx.d[src + 1].clamp(0.0, 255.0) as u8;
                    gl_data[dst + 2] = tx.d[src + 2].clamp(0.0, 255.0) as u8;
                    gl_data[dst + 3] = (tx.d[src + 3] * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }

        Self { names, index, textures, gl_data }
    }
}
