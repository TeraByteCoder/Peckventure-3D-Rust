//! Batched OpenGL 3.3 Core 2D-Pixel-Overlay-Renderer.
//! Zeichnet alle HUD-Panels, Icons, Texte, Minikarte & Menüs in wenigen Draw-Calls direkt über 3D!

use crate::engine::{Color, Font};
use glow::HasContext;

#[repr(C)]
#[derive(Clone, Copy)]
struct UiVert {
    pos: [f32; 2],
    uv: [f32; 2],
    col: [u8; 4],
}

const UI_VS: &str = r#"#version 330 core
layout(location = 0) in vec2 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec4 aCol;
uniform vec2 uSize;
out vec2 vUv;
out vec4 vCol;
void main() {
    vec2 ndc = (aPos / uSize) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, -ndc.y, 0.0, 1.0);
    vUv = aUv;
    vCol = aCol;
}
"#;

const UI_FS: &str = r#"#version 330 core
uniform sampler2D uTex;
uniform int uUseTex;
in vec2 vUv;
in vec4 vCol;
out vec4 fragColor;
void main() {
    if (uUseTex != 0) {
        vec4 t = texture(uTex, vUv);
        fragColor = t * vCol;
    } else {
        fragColor = vCol;
    }
    if (fragColor.a < 0.004) discard;
}
"#;

struct DrawBatch {
    tex: Option<glow::Texture>,
    start: usize,
    count: usize,
    clip: Option<(i32, i32, i32, i32)>,
}

pub struct GlUi {
    prog: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    u_size: glow::UniformLocation,
    u_use_tex: glow::UniformLocation,
    pub font_tex: glow::Texture,
    pub font: Font,
    verts: Vec<UiVert>,
    batches: Vec<DrawBatch>,
    pub vw: f32,
    pub vh: f32,
    pub global_alpha: f32,
    pub clip: Option<(i32, i32, i32, i32)>,
}

impl GlUi {
    pub fn new(gl: &glow::Context, font: Font) -> Self {
        unsafe {
            let prog = compile_prog(gl, UI_VS, UI_FS);
            let u_size = gl.get_uniform_location(prog, "uSize").unwrap();
            let u_use_tex = gl.get_uniform_location(prog, "uUseTex").unwrap();
            let vao = gl.create_vertex_array().unwrap();
            let vbo = gl.create_buffer().unwrap();
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            let stride = std::mem::size_of::<UiVert>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 8);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::UNSIGNED_BYTE, true, stride, 16);
            gl.bind_vertex_array(None);

            let font_tex = upload_rgba_tex(gl, font.atlas_w as i32, font.atlas_h as i32, &font.atlas_rgba);
            Self {
                prog, vao, vbo, u_size, u_use_tex, font_tex, font,
                verts: Vec::with_capacity(16384),
                batches: Vec::with_capacity(64),
                vw: 480.0, vh: 270.0,
                global_alpha: 1.0,
                clip: None,
            }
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
    fn push_quad(&mut self, tex: Option<glow::Texture>, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32, col: Color) {
        if w <= 0.0 || h <= 0.0 || self.global_alpha <= 0.004 { return; }
        let c = col.to_u8_rgba(self.global_alpha);
        if c[3] == 0 { return; }
        let start = self.verts.len();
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
        self.batches.push(DrawBatch { tex, start, count: 6, clip: self.clip });
    }

    #[inline]
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color) {
        self.push_quad(None, x, y, w, h, 0.0, 0.0, 1.0, 1.0, col);
    }

    #[inline]
    pub fn image(&mut self, tex: glow::Texture, x: f32, y: f32, w: f32, h: f32) {
        self.push_quad(Some(tex), x, y, w, h, 0.0, 0.0, 1.0, 1.0, Color::WHITE);
    }

    #[inline]
    pub fn image_uv(&mut self, tex: glow::Texture, x: f32, y: f32, w: f32, h: f32, u0: f32, v0: f32, u1: f32, v1: f32, tint: Color) {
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
        let tex = self.font_tex;
        for ch in p.chars() {
            if ch == ' ' { x += 4.0 * sc; continue; }
            let g = self.font.glyph(ch);
            let gw = g.w as f32;
            let u0 = g.x as f32 / aw;
            let u1 = (g.x as f32 + gw) / aw;
            self.push_quad(Some(tex), x, y, gw * sc, 7.0 * sc, u0, 0.0, u1, 7.0 / ah, col);
            x += (gw + 1.0) * sc;
        }
    }

    pub fn flush(&mut self, gl: &glow::Context, win_w: i32, win_h: i32) {
        if self.verts.is_empty() { return; }
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.prog));
            gl.uniform_2_f32(Some(&self.u_size), self.vw, self.vh);
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let bytes = std::slice::from_raw_parts(
                self.verts.as_ptr() as *const u8,
                self.verts.len() * std::mem::size_of::<UiVert>(),
            );
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
            gl.active_texture(glow::TEXTURE0);
            let sx = win_w as f32 / self.vw;
            let sy = win_h as f32 / self.vh;
            for b in &self.batches {
                if let Some((cx, cy, cw, ch)) = b.clip {
                    gl.enable(glow::SCISSOR_TEST);
                    let lx = (cx as f32 * sx).round() as i32;
                    let lw = (cw as f32 * sx).round() as i32;
                    let lh = (ch as f32 * sy).round() as i32;
                    let ly = win_h - ((cy + ch) as f32 * sy).round() as i32;
                    gl.scissor(lx, ly, lw.max(0), lh.max(0));
                } else {
                    gl.disable(glow::SCISSOR_TEST);
                }
                if let Some(t) = b.tex {
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.uniform_1_i32(Some(&self.u_use_tex), 1);
                } else {
                    gl.uniform_1_i32(Some(&self.u_use_tex), 0);
                }
                gl.draw_arrays(glow::TRIANGLES, b.start as i32, b.count as i32);
            }
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_vertex_array(None);
        }
    }
}

pub unsafe fn upload_rgba_tex(gl: &glow::Context, w: i32, h: i32, rgba: &[u8]) -> glow::Texture {
    let tex = gl.create_texture().unwrap();
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, Some(rgba));
    tex
}

pub unsafe fn compile_prog(gl: &glow::Context, vs_src: &str, fs_src: &str) -> glow::Program {
    let prog = gl.create_program().unwrap();
    let vs = gl.create_shader(glow::VERTEX_SHADER).unwrap();
    gl.shader_source(vs, vs_src);
    gl.compile_shader(vs);
    if !gl.get_shader_compile_status(vs) {
        panic!("Vertex-Shader Fehler:\n{}", gl.get_shader_info_log(vs));
    }
    let fs = gl.create_shader(glow::FRAGMENT_SHADER).unwrap();
    gl.shader_source(fs, fs_src);
    gl.compile_shader(fs);
    if !gl.get_shader_compile_status(fs) {
        panic!("Fragment-Shader Fehler:\n{}", gl.get_shader_info_log(fs));
    }
    gl.attach_shader(prog, vs);
    gl.attach_shader(prog, fs);
    gl.link_program(prog);
    if !gl.get_program_link_status(prog) {
        panic!("Shader-Link Fehler:\n{}", gl.get_program_info_log(prog));
    }
    gl.delete_shader(vs);
    gl.delete_shader(fs);
    prog
}
