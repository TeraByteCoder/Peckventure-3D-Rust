//! Kompakte 32-Bit-Farbe (RGBA8) mit Konvertierungen für GLSL und UI.

use crate::engine::rng::lerp;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(transparent)]
pub struct Color(pub u32);

impl Color {
    pub const TRANSPARENT: Color = Color(0);
    pub const WHITE: Color = Color(0xFFFF_FFFF);
    pub const BLACK: Color = Color(0xFF00_0000);

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    #[inline]
    pub const fn rgba_f(r: u8, g: u8, b: u8, a: f32) -> Self {
        let aa = (a * 255.0) as i32;
        Self::rgba(r, g, b, if aa < 0 { 0 } else if aa > 255 { 255 } else { aa as u8 })
    }

    #[inline]
    pub const fn hex(s: &str) -> Self {
        let bytes = s.as_bytes();
        let off = if !bytes.is_empty() && bytes[0] == b'#' { 1 } else { 0 };
        Self::rgb(hex_pair(bytes, off), hex_pair(bytes, off + 2), hex_pair(bytes, off + 4))
    }

    #[inline]
    pub const fn r(self) -> u8 { ((self.0 >> 16) & 0xFF) as u8 }
    #[inline]
    pub const fn g(self) -> u8 { ((self.0 >> 8) & 0xFF) as u8 }
    #[inline]
    pub const fn b(self) -> u8 { (self.0 & 0xFF) as u8 }
    #[inline]
    pub const fn a(self) -> u8 { ((self.0 >> 24) & 0xFF) as u8 }

    #[inline]
    pub const fn with_alpha_f(self, a: f32) -> Self {
        let aa = (a * 255.0) as i32;
        let ab = if aa < 0 { 0 } else if aa > 255 { 255 } else { aa as u8 };
        Self((self.0 & 0x00FF_FFFF) | ((ab as u32) << 24))
    }

    #[inline]
    pub fn to_rgb_f32(self) -> [f32; 3] {
        [self.r() as f32 / 255.0, self.g() as f32 / 255.0, self.b() as f32 / 255.0]
    }

    #[inline]
    pub fn to_linear_vec3(self) -> glam::Vec3 {
        let s2l = |v: u8| {
            let x = v as f32 / 255.0;
            if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        glam::Vec3::new(s2l(self.r()), s2l(self.g()), s2l(self.b()))
    }

    #[inline]
    pub fn mix(self, o: Color, t: f32) -> Color {
        Color::rgb(
            lerp(self.r() as f32, o.r() as f32, t).clamp(0.0, 255.0) as u8,
            lerp(self.g() as f32, o.g() as f32, t).clamp(0.0, 255.0) as u8,
            lerp(self.b() as f32, o.b() as f32, t).clamp(0.0, 255.0) as u8,
        )
    }

    #[inline]
    pub fn to_u8_rgba(self, alpha_mul: f32) -> [u8; 4] {
        let a = (self.a() as f32 * alpha_mul.clamp(0.0, 1.0)) as u8;
        [self.r(), self.g(), self.b(), a]
    }

    #[inline]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r(), self.g(), self.b())
    }
}

#[inline]
const fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

#[inline]
const fn hex_pair(bytes: &[u8], off: usize) -> u8 {
    if off + 1 >= bytes.len() { 0 } else { (hex_nibble(bytes[off]) << 4) | hex_nibble(bytes[off + 1]) }
}
