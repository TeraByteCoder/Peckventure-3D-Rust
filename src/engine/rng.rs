//! Deterministische Zufallsgeneratoren und 2D/3D-Noise (1:1 zu `core.js` & `world.js`).

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[derive(Clone, Debug)]
pub struct Rng {
    state: u32,
}

impl Rng {
    #[inline]
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        self.state = self.state.wrapping_add(0x6D2B_79F5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64 / 4_294_967_296.0) as f32
    }

    #[inline]
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + self.next_f32() * (b - a)
    }

    #[inline]
    pub fn irange(&mut self, a: i32, b: i32) -> i32 {
        if b <= a {
            return a;
        }
        a + (self.next_f32() * ((b - a + 1) as f32)).floor() as i32
    }

    #[inline]
    pub fn usize(&mut self, max_exclusive: usize) -> usize {
        if max_exclusive == 0 {
            return 0;
        }
        ((self.next_f32() * max_exclusive as f32) as usize).min(max_exclusive - 1)
    }

    #[inline]
    pub fn chance(&mut self, p: f32) -> bool {
        self.next_f32() < p
    }

    #[inline]
    pub fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        &slice[self.usize(slice.len())]
    }
}

#[inline]
pub fn hash2(x: i32, y: i32, s: i32) -> f32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(s.wrapping_mul(982_451_653)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as f64 / 4_294_967_296.0) as f32
}

#[inline]
pub fn h3(x: i32, y: i32, z: i32, s: i32) -> f32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(z.wrapping_mul(1_440_662_683))
        .wrapping_add(s.wrapping_mul(982_451_653)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as f64 / 4_294_967_296.0) as f32
}

#[inline]
pub fn n2(x: f32, y: f32, s: i32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - xi as f32;
    let yf = y - yi as f32;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let a = hash2(xi, yi, s);
    let b = hash2(xi + 1, yi, s);
    let c = hash2(xi, yi + 1, s);
    let d = hash2(xi + 1, yi + 1, s);
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

#[inline]
pub fn f2(x: f32, y: f32, s: i32, oct: u32) -> f32 {
    let mut t = 0.0f32;
    let mut a = 1.0f32;
    let mut f = 1.0f32;
    let mut n = 0.0f32;
    for i in 0..oct {
        t += n2(x * f, y * f, s.wrapping_add((i as i32) * 31)) * a;
        n += a;
        a *= 0.5;
        f *= 2.0;
    }
    t / n
}

#[inline]
pub fn n3(x: f32, y: f32, z: f32, s: i32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - xi as f32;
    let yf = y - yi as f32;
    let zf = z - zi as f32;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let w = zf * zf * (3.0 - 2.0 * zf);
    let c00 = lerp(h3(xi, yi, zi, s), h3(xi + 1, yi, zi, s), u);
    let c10 = lerp(h3(xi, yi + 1, zi, s), h3(xi + 1, yi + 1, zi, s), u);
    let c01 = lerp(h3(xi, yi, zi + 1, s), h3(xi + 1, yi, zi + 1, s), u);
    let c11 = lerp(h3(xi, yi + 1, zi + 1, s), h3(xi + 1, yi + 1, zi + 1, s), u);
    lerp(lerp(c00, c10, v), lerp(c01, c11, v), w)
}
