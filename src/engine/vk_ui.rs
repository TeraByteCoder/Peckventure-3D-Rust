//! Batched 2D-Pixel-Overlay-Renderer für Vulkan.
//! Sammelt alle HUD-Panels, Icons, Texte, Minikarte & Menüs und gibt sie
//! als kompakte Vertex-/Batch-Liste an `VkRenderer::render` ab!

use crate::engine::{Color, Font};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiVert {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub col: [u8; 4],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UiTex {
    Font,
    Icon,
    Map,
}

#[derive(Clone, Copy)]
pub struct UiBatch {
    pub tex: Option<UiTex>,
    pub start: u32,
    pub count: u32,
    pub clip: Option<(i32, i32, i32, i32)>,
}

pub struct VkUi {
    pub font: Font,
    pub verts: Vec<UiVert>,
    pub batches: Vec<UiBatch>,
    pub vw: f32,
    pub vh: f32,
    pub global_alpha: f32,
    pub clip: Option<(i32, i32, i32, i32)>,
}

impl VkUi {
    pub fn new(font: Font) -> Self {
        Self {
            font,
            verts: Vec::with_capacity(16384),
            batches: Vec::with_capacity(64),
            vw: 480.0,
            vh: 270.0,
            global_alpha: 1.0,
            clip: None,
        }
    }

    pub fn begin(&mut self, vw: f32, vh: f32) {
        self.vw = vw.max(1.0);
        self.vh = vh.max(1.0);
        self.verts.clear();
        self.batches.clear();
        self.global_alpha = 1.0;
        self.clip = None;
    }

    #[inline]
    fn push_quad(
        &mut self,
        tex: Option<UiTex>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        col: Color,
    ) {
        if w <= 0.0 || h <= 0.0 || self.global_alpha <= 0.004 {
            return;
        }
        let c = col.to_u8_rgba(self.global_alpha);
        if c[3] == 0 {
            return;
        }
        let start = self.verts.len() as u32;
        self.verts.push(UiVert { pos: [x, y], uv: [u0, v0], col: c });
        self.verts.push(UiVert { pos: [x + w, y], uv: [u1, v0], col: c });
        self.verts.push(UiVert { pos: [x + w, y + h], uv: [u1, v1], col: c });
        self.verts.push(UiVert { pos: [x, y], uv: [u0, v0], col: c });
        self.verts.push(UiVert { pos: [x + w, y + h], uv: [u1, v1], col: c });
        self.verts.push(UiVert { pos: [x, y + h], uv: [u0, v1], col: c });
        if let Some(last) = self.batches.last_mut() {
            if last.tex == tex && last.clip == self.clip {
                last.count += 6;
                return;
            }
        }
        self.batches.push(UiBatch { tex, start, count: 6, clip: self.clip });
    }

    #[inline]
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        self.push_quad(None, x, y, w, h, 0.0, 0.0, 1.0, 1.0, col);
    }

    #[inline]
    pub fn image_uv(
        &mut self,
        tex: UiTex,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        tint: Color,
    ) {
        self.push_quad(Some(tex), x, y, w, h, u0, v0, u1, v1, tint);
    }

    pub fn text(&mut self, s: &str, x: f32, y: f32, col: Color, sc: i32, align: i32, shadow: Option<Color>) {
        let sc = sc.max(1);
        let p = Font::prep(s);
        let mut dx = x;
        if align == 1 {
            dx -= self.font.text_w(&p, sc) as f32 * 0.5;
        } else if align == 2 {
            dx -= self.font.text_w(&p, sc) as f32;
        }
        dx = dx.round();
        let dy = y.round();
        if let Some(sh) = shadow {
            self.draw_text_raw(&p, dx + sc as f32, dy + sc as f32, sh, sc as f32);
        }
        self.draw_text_raw(&p, dx, dy, col, sc as f32);
    }

    fn draw_text_raw(&mut self, p: &str, mut x: f32, y: f32, col: Color, sc: f32) {
        let aw = self.font.atlas_w as f32;
        let ah = self.font.atlas_h as f32;
        for ch in p.chars() {
            if ch == ' ' {
                x += 4.0 * sc;
                continue;
            }
            let g = self.font.glyph(ch);
            let gw = g.w as f32;
            let u0 = g.x as f32 / aw;
            let u1 = (g.x as f32 + gw) / aw;
            self.push_quad(Some(UiTex::Font), x, y, gw * sc, 7.0 * sc, u0, 0.0, u1, 7.0 / ah, col);
            x += (gw + 1.0) * sc;
        }
    }
}
