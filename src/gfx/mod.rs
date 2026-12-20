//! OpenGL 3.3 Core 3D-Renderer:
//! - Terrain (`sampler2DArray` + Greedy-Meshes + Frustum-Culling)
//! - 1024×1024 Sonnenschatten-Tiefenkarte
//! - Himmel (Sonne, Mond, Sterne) + Instanced-Wolken
//! - Instanced-Box-Batching (Figuren, Partikel, Regen, Auswahlrahmen)
//! - Billboard-Sprite-Batching (Item-Drops)
//! - HDR-FBO (`RGBA16F`) + Half-Res Bloom (2-Pass Gaussian) + ACES Filmic + Grading!

pub mod menu_scene;
pub mod models;
pub mod shaders;

use crate::data::icons::IconAtlas;
use crate::data::textures::{TextureAtlas, TSZ};
use crate::engine::gl_ui::{compile_prog, upload_rgba_tex};
use crate::gfx::models::{BoxInstance, SunInfo};
use crate::world::mesher::{ChunkVert, MeshData, SectionMesh};
use crate::world::{sec_coords, CS, NCX, NCZ, WX, WY, WZ};
use glam::{Mat4, Vec3, Vec4};
use glow::HasContext;
use std::collections::HashMap;

const SHADOW_SZ: i32 = 1024;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SpriteInstance {
    pub pos_scale: [f32; 4],
    pub uv: [f32; 4],
    pub col: [f32; 4],
}

pub struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ibo: glow::Buffer,
    idx_count: i32,
    idx_type: u32,
}

impl GpuMesh {
    unsafe fn upload(gl: &glow::Context, data: &MeshData) -> Self {
        let vao = gl.create_vertex_array().unwrap();
        let vbo = gl.create_buffer().unwrap();
        let ibo = gl.create_buffer().unwrap();
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let vbytes = std::slice::from_raw_parts(
            data.verts.as_ptr() as *const u8,
            data.verts.len() * std::mem::size_of::<ChunkVert>(),
        );
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vbytes, glow::STATIC_DRAW);

        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
        let idx_type = if data.verts.len() <= 65535 {
            let idx16: Vec<u16> = data.indices.iter().map(|&i| i as u16).collect();
            let ibytes = std::slice::from_raw_parts(idx16.as_ptr() as *const u8, idx16.len() * 2);
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, ibytes, glow::STATIC_DRAW);
            glow::UNSIGNED_SHORT
        } else {
            let ibytes = std::slice::from_raw_parts(
                data.indices.as_ptr() as *const u8,
                data.indices.len() * std::mem::size_of::<u32>(),
            );
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, ibytes, glow::STATIC_DRAW);
            glow::UNSIGNED_INT
        };

        let stride = std::mem::size_of::<ChunkVert>() as i32; // 16 bytes
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 4, glow::SHORT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 2, glow::UNSIGNED_BYTE, false, stride, 8);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::UNSIGNED_BYTE, false, stride, 10);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_f32(3, 4, glow::UNSIGNED_BYTE, false, stride, 12);
        gl.bind_vertex_array(None);

        Self { vao, vbo, ibo, idx_count: data.indices.len() as i32, idx_type }
    }

    unsafe fn dispose(self, gl: &glow::Context) {
        gl.delete_vertex_array(self.vao);
        gl.delete_buffer(self.vbo);
        gl.delete_buffer(self.ibo);
    }
}

pub struct GpuSection {
    pub cx: usize,
    pub cy: usize,
    pub cz: usize,
    pub op: Option<GpuMesh>,
    pub cut: Option<GpuMesh>,
    pub wat: Option<GpuMesh>,
}

impl GpuSection {
    unsafe fn dispose(self, gl: &glow::Context) {
        if let Some(m) = self.op { m.dispose(gl); }
        if let Some(m) = self.cut { m.dispose(gl); }
        if let Some(m) = self.wat { m.dispose(gl); }
    }
}

#[derive(Clone, Copy)]
struct Frustum([Vec4; 6]);

impl Frustum {
    fn from_vp(m: Mat4) -> Self {
        let r0 = m.row(0);
        let r1 = m.row(1);
        let r2 = m.row(2);
        let r3 = m.row(3);
        let mut planes = [
            r3 + r0, // left
            r3 - r0, // right
            r3 + r1, // bottom
            r3 - r1, // top
            r3 + r2, // near
            r3 - r2, // far
        ];
        for p in &mut planes {
            let l = Vec3::new(p.x, p.y, p.z).length().max(1e-6);
            *p /= l;
        }
        Self(planes)
    }

    #[inline]
    fn intersects_aabb(&self, mn: Vec3, mx: Vec3) -> bool {
        for p in &self.0 {
            let vx = if p.x >= 0.0 { mx.x } else { mn.x };
            let vy = if p.y >= 0.0 { mx.y } else { mn.y };
            let vz = if p.z >= 0.0 { mx.z } else { mn.z };
            if p.x * vx + p.y * vy + p.z * vz + p.w < 0.0 {
                return false;
            }
        }
        true
    }
}

pub struct GlRenderer {
    // Texturen
    pub atlas_tex: glow::Texture,
    pub icon_tex: glow::Texture,
    pub map_tex: glow::Texture,
    // Terrain-Programme
    terrain_prog: glow::Program,
    t_vp: glow::UniformLocation,
    t_origin: glow::UniformLocation,
    t_time: glow::UniformLocation,
    t_is_water: glow::UniformLocation,
    t_cam: glow::UniformLocation,
    t_sky_col: glow::UniformLocation,
    t_amb: glow::UniformLocation,
    t_torch: glow::UniformLocation,
    t_fog_col: glow::UniformLocation,
    t_fog_far: glow::UniformLocation,
    t_under: glow::UniformLocation,
    t_flash: glow::UniformLocation,
    t_shadow_on: glow::UniformLocation,
    t_shadow_m: glow::UniformLocation,
    t_sun_dir_w: glow::UniformLocation,
    // Depth-Programm
    depth_prog: glow::Program,
    d_vp: glow::UniformLocation,
    d_origin: glow::UniformLocation,
    // Sky
    sky_prog: glow::Program,
    s_vp: glow::UniformLocation,
    s_zen: glow::UniformLocation,
    s_hor: glow::UniformLocation,
    s_sun_dir: glow::UniformLocation,
    s_sun_col: glow::UniformLocation,
    s_night: glow::UniformLocation,
    s_time: glow::UniformLocation,
    sky_vao: glow::VertexArray,
    sky_count: i32,
    // Instanced Boxes
    box_prog: glow::Program,
    b_vp: glow::UniformLocation,
    b_cam: glow::UniformLocation,
    b_sun: glow::UniformLocation,
    b_sky: glow::UniformLocation,
    b_amb: glow::UniformLocation,
    b_fog: glow::UniformLocation,
    b_fog_far: glow::UniformLocation,
    b_under: glow::UniformLocation,
    box_vao: glow::VertexArray,
    box_inst_vbo: glow::Buffer,
    // Sprites
    sprite_prog: glow::Program,
    sp_vp: glow::UniformLocation,
    sp_right: glow::UniformLocation,
    sp_up: glow::UniformLocation,
    sprite_vao: glow::VertexArray,
    sprite_inst_vbo: glow::Buffer,
    // Post-processing FBOs
    empty_vao: glow::VertexArray,
    bright_prog: glow::Program,
    br_thresh: glow::UniformLocation,
    blur_prog: glow::Program,
    bl_dir: glow::UniformLocation,
    comp_prog: glow::Program,
    cp_bloom_str: glow::UniformLocation,
    cp_vig: glow::UniformLocation,
    cp_warm: glow::UniformLocation,
    cp_hurt: glow::UniformLocation,
    shadow_fbo: glow::Framebuffer,
    shadow_tex: glow::Texture,
    hdr_fbo: glow::Framebuffer,
    hdr_tex: glow::Texture,
    hdr_rbo: glow::Renderbuffer,
    bloom_fbo: [glow::Framebuffer; 2],
    bloom_tex: [glow::Texture; 2],
    pub fbo_w: i32,
    pub fbo_h: i32,
    // Chunks
    pub sections: HashMap<usize, GpuSection>,
    pub spiral: Vec<(i32, i32, i32)>,
    pub cloud_cells: Vec<[f32; 2]>,
    // Zustand
    pub time: f32,
    pub rd: f32,
    pub bloom_enabled: bool,
    pub shadows_enabled: bool,
    pub dyn_scale: f32,
    ft_ema: f32,
    ft_n: u32,
    shadow_frame: u32,
    last_shadow_pos: Option<Vec3>,
    shadow_m: Mat4,
    shadow_strength: f32,
    zen: Vec3,
    hor: Vec3,
    sky_col: Vec3,
    amb_col: Vec3,
    sun_dir: Vec3,
    sun_col: Vec3,
    night: f32,
    warm: f32,
    pub sun_info: SunInfo,
    pub last_draw_calls: usize,
    pub last_drawn_sections: usize,
    // Wiederverwendbare Instanz-Puffer
    pub box_opaque: Vec<BoxInstance>,
    pub box_trans: Vec<BoxInstance>,
    pub sprites: Vec<SpriteInstance>,
}

impl GlRenderer {
    pub fn new(gl: &glow::Context, atlas: &TextureAtlas, icons: &IconAtlas, win_w: i32, win_h: i32) -> Self {
        unsafe {
            // 1. 2D-Array-Textur (sRGB für lineares Licht, GL_REPEAT für Greedy-Quads!)
            let atlas_tex = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(atlas_tex));
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MIN_FILTER, glow::NEAREST_MIPMAP_LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_S, glow::REPEAT as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_T, glow::REPEAT as i32);
            let count = atlas.textures.len() as i32;
            gl.tex_image_3d(
                glow::TEXTURE_2D_ARRAY,
                0,
                glow::SRGB8_ALPHA8 as i32,
                TSZ as i32,
                TSZ as i32,
                count,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                Some(&atlas.gl_data),
            );
            gl.generate_mipmap(glow::TEXTURE_2D_ARRAY);

            let icon_tex = upload_rgba_tex(gl, icons.w as i32, icons.h as i32, &icons.rgba);
            let map_rgba = vec![26u8; WX * WZ * 4];
            let map_tex = upload_rgba_tex(gl, WX as i32, WZ as i32, &map_rgba);

            // 2. Shader kompilieren
            let terrain_prog = compile_prog(gl, shaders::TERRAIN_VS, shaders::TERRAIN_FS);
            gl.use_program(Some(terrain_prog));
            gl.uniform_1_i32(gl.get_uniform_location(terrain_prog, "uTex").as_ref(), 0);
            gl.uniform_1_i32(gl.get_uniform_location(terrain_prog, "uShadowMap").as_ref(), 1);

            let depth_prog = compile_prog(gl, shaders::DEPTH_VS, shaders::DEPTH_FS);
            gl.use_program(Some(depth_prog));
            gl.uniform_1_i32(gl.get_uniform_location(depth_prog, "uTex").as_ref(), 0);

            let sky_prog = compile_prog(gl, shaders::SKY_VS, shaders::SKY_FS);
            let box_prog = compile_prog(gl, shaders::BOX_VS, shaders::BOX_FS);
            let sprite_prog = compile_prog(gl, shaders::SPRITE_VS, shaders::SPRITE_FS);
            gl.use_program(Some(sprite_prog));
            gl.uniform_1_i32(gl.get_uniform_location(sprite_prog, "uTex").as_ref(), 0);

            let bright_prog = compile_prog(gl, shaders::FS_QUAD_VS, shaders::BLOOM_BRIGHT_FS);
            let blur_prog = compile_prog(gl, shaders::FS_QUAD_VS, shaders::BLOOM_BLUR_FS);
            let comp_prog = compile_prog(gl, shaders::FS_QUAD_VS, shaders::COMPOSITE_FS);
            gl.use_program(Some(comp_prog));
            gl.uniform_1_i32(gl.get_uniform_location(comp_prog, "uScene").as_ref(), 0);
            gl.uniform_1_i32(gl.get_uniform_location(comp_prog, "uBloom").as_ref(), 1);

            // 3. Geometrien (Sky-Box, Unit-Box mit Normalen, Sprite-Quad, Empty-VAO)
            let (sky_vao, sky_count) = make_sky_cube(gl);
            let (box_vao, box_inst_vbo) = make_instanced_box(gl);
            let (sprite_vao, sprite_inst_vbo) = make_instanced_sprite(gl);
            let empty_vao = gl.create_vertex_array().unwrap();

            // 4. Schattenkarte FBO
            let shadow_tex = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(shadow_tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::DEPTH_COMPONENT24 as i32,
                SHADOW_SZ,
                SHADOW_SZ,
                0,
                glow::DEPTH_COMPONENT,
                glow::UNSIGNED_INT,
                None,
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            let shadow_fbo = gl.create_framebuffer().unwrap();
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(shadow_fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(shadow_tex), 0);
            gl.draw_buffer(glow::NONE);
            gl.read_buffer(glow::NONE);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);

            // 5. HDR + Bloom FBOs
            let fbo_w = win_w.max(1);
            let fbo_h = win_h.max(1);
            let (hdr_fbo, hdr_tex, hdr_rbo) = make_hdr_fbo(gl, fbo_w, fbo_h);
            let (bf0, bt0) = make_color_fbo(gl, (fbo_w / 2).max(1), (fbo_h / 2).max(1));
            let (bf1, bt1) = make_color_fbo(gl, (fbo_w / 2).max(1), (fbo_h / 2).max(1));

            // 6. Prozedurale Wolken-Zellen
            let mut cloud_cells = Vec::new();
            let n = 64i32;
            for z in 0..n {
                for x in 0..n {
                    let fx = x as f32;
                    let fz = z as f32;
                    let v = (fx * 0.37).sin() * (fz * 0.29).cos()
                        + ((fx + fz) * 0.13).sin() * 0.8
                        + (fx * 0.11 - fz * 0.21).cos() * 0.6;
                    if v > 0.9 {
                        cloud_cells.push([(x - n / 2) as f32 * 12.0, (z - n / 2) as f32 * 12.0]);
                    }
                }
            }

            let mut r = Self {
                atlas_tex,
                icon_tex,
                map_tex,
                terrain_prog,
                t_vp: gl.get_uniform_location(terrain_prog, "uViewProj").unwrap(),
                t_origin: gl.get_uniform_location(terrain_prog, "uChunkOrigin").unwrap(),
                t_time: gl.get_uniform_location(terrain_prog, "uTime").unwrap(),
                t_is_water: gl.get_uniform_location(terrain_prog, "uIsWater").unwrap(),
                t_cam: gl.get_uniform_location(terrain_prog, "uCamPos").unwrap(),
                t_sky_col: gl.get_uniform_location(terrain_prog, "uSkyCol").unwrap(),
                t_amb: gl.get_uniform_location(terrain_prog, "uAmb").unwrap(),
                t_torch: gl.get_uniform_location(terrain_prog, "uTorch").unwrap(),
                t_fog_col: gl.get_uniform_location(terrain_prog, "uFogCol").unwrap(),
                t_fog_far: gl.get_uniform_location(terrain_prog, "uFogFar").unwrap(),
                t_under: gl.get_uniform_location(terrain_prog, "uUnder").unwrap(),
                t_flash: gl.get_uniform_location(terrain_prog, "uFlash").unwrap(),
                t_shadow_on: gl.get_uniform_location(terrain_prog, "uShadowOn").unwrap(),
                t_shadow_m: gl.get_uniform_location(terrain_prog, "uShadowM").unwrap(),
                t_sun_dir_w: gl.get_uniform_location(terrain_prog, "uSunDirW").unwrap(),
                depth_prog,
                d_vp: gl.get_uniform_location(depth_prog, "uLightVP").unwrap(),
                d_origin: gl.get_uniform_location(depth_prog, "uChunkOrigin").unwrap(),
                sky_prog,
                s_vp: gl.get_uniform_location(sky_prog, "uViewProjNoTrans").unwrap(),
                s_zen: gl.get_uniform_location(sky_prog, "uZenith").unwrap(),
                s_hor: gl.get_uniform_location(sky_prog, "uHorizon").unwrap(),
                s_sun_dir: gl.get_uniform_location(sky_prog, "uSunDir").unwrap(),
                s_sun_col: gl.get_uniform_location(sky_prog, "uSunCol").unwrap(),
                s_night: gl.get_uniform_location(sky_prog, "uNight").unwrap(),
                s_time: gl.get_uniform_location(sky_prog, "uTime").unwrap(),
                sky_vao,
                sky_count,
                box_prog,
                b_vp: gl.get_uniform_location(box_prog, "uViewProj").unwrap(),
                b_cam: gl.get_uniform_location(box_prog, "uCamPos").unwrap(),
                b_sun: gl.get_uniform_location(box_prog, "uSunDir").unwrap(),
                b_sky: gl.get_uniform_location(box_prog, "uSkyCol").unwrap(),
                b_amb: gl.get_uniform_location(box_prog, "uAmb").unwrap(),
                b_fog: gl.get_uniform_location(box_prog, "uFogCol").unwrap(),
                b_fog_far: gl.get_uniform_location(box_prog, "uFogFar").unwrap(),
                b_under: gl.get_uniform_location(box_prog, "uUnder").unwrap(),
                box_vao,
                box_inst_vbo,
                sprite_prog,
                sp_vp: gl.get_uniform_location(sprite_prog, "uViewProj").unwrap(),
                sp_right: gl.get_uniform_location(sprite_prog, "uCamRight").unwrap(),
                sp_up: gl.get_uniform_location(sprite_prog, "uCamUp").unwrap(),
                sprite_vao,
                sprite_inst_vbo,
                empty_vao,
                bright_prog,
                br_thresh: gl.get_uniform_location(bright_prog, "uThresh").unwrap(),
                blur_prog,
                bl_dir: gl.get_uniform_location(blur_prog, "uDir").unwrap(),
                comp_prog,
                cp_bloom_str: gl.get_uniform_location(comp_prog, "uBloomStr").unwrap(),
                cp_vig: gl.get_uniform_location(comp_prog, "uVig").unwrap(),
                cp_warm: gl.get_uniform_location(comp_prog, "uWarm").unwrap(),
                cp_hurt: gl.get_uniform_location(comp_prog, "uHurt").unwrap(),
                shadow_fbo,
                shadow_tex,
                hdr_fbo,
                hdr_tex,
                hdr_rbo,
                bloom_fbo: [bf0, bf1],
                bloom_tex: [bt0, bt1],
                fbo_w,
                fbo_h,
                sections: HashMap::with_capacity(1024),
                spiral: Vec::new(),
                cloud_cells,
                time: 0.0,
                rd: 96.0,
                bloom_enabled: true,
                shadows_enabled: false,
                dyn_scale: 1.0,
                ft_ema: 16.0,
                ft_n: 0,
                shadow_frame: 0,
                last_shadow_pos: None,
                shadow_m: Mat4::IDENTITY,
                shadow_strength: 0.0,
                zen: Vec3::new(0.22, 0.48, 0.92),
                hor: Vec3::new(0.72, 0.84, 0.96),
                sky_col: Vec3::ONE,
                amb_col: Vec3::new(0.1, 0.1, 0.12),
                sun_dir: Vec3::Y,
                sun_col: Vec3::ONE,
                night: 0.0,
                warm: 0.0,
                sun_info: SunInfo::default(),
                last_draw_calls: 0,
                last_drawn_sections: 0,
                box_opaque: Vec::with_capacity(2048),
                box_trans: Vec::with_capacity(512),
                sprites: Vec::with_capacity(128),
            };
            r.rebuild_spiral(96.0);
            r
        }
    }

    pub fn rebuild_spiral(&mut self, rd: f32) {
        self.rd = rd;
        let rc = (rd / CS as f32).ceil() as i32 + 1;
        self.spiral.clear();
        for dz in -rc..=rc {
            for dx in -rc..=rc {
                let d2 = dx * dx + dz * dz;
                if d2 <= rc * rc {
                    self.spiral.push((dx, dz, d2));
                }
            }
        }
        self.spiral.sort_by_key(|a| a.2);
    }

    pub fn resize_fbo(&mut self, gl: &glow::Context, target_w: i32, target_h: i32) {
        let w = target_w.max(1);
        let h = target_h.max(1);
        if w == self.fbo_w && h == self.fbo_h {
            return;
        }
        unsafe {
            gl.delete_framebuffer(self.hdr_fbo);
            gl.delete_texture(self.hdr_tex);
            gl.delete_renderbuffer(self.hdr_rbo);
            for i in 0..2 {
                gl.delete_framebuffer(self.bloom_fbo[i]);
                gl.delete_texture(self.bloom_tex[i]);
            }
            let (hf, ht, hr) = make_hdr_fbo(gl, w, h);
            let (bf0, bt0) = make_color_fbo(gl, (w / 2).max(1), (h / 2).max(1));
            let (bf1, bt1) = make_color_fbo(gl, (w / 2).max(1), (h / 2).max(1));
            self.hdr_fbo = hf;
            self.hdr_tex = ht;
            self.hdr_rbo = hr;
            self.bloom_fbo = [bf0, bf1];
            self.bloom_tex = [bt0, bt1];
            self.fbo_w = w;
            self.fbo_h = h;
        }
    }

    pub fn auto_scale(&mut self, dt_ms: f32, enabled: bool) {
        if !enabled {
            self.dyn_scale = 1.0;
            return;
        }
        if dt_ms > 80.0 {
            return;
        }
        self.ft_ema += (dt_ms - self.ft_ema) * 0.05;
        self.ft_n += 1;
        if self.ft_n < 45 {
            return;
        }
        let mut ns = self.dyn_scale;
        if self.ft_ema > 21.0 {
            ns = (self.dyn_scale - 0.1).max(0.5);
        } else if self.ft_ema < 13.5 && self.dyn_scale < 1.0 {
            ns = (self.dyn_scale + 0.05).min(1.0);
        }
        if (ns - self.dyn_scale).abs() > 0.001 {
            self.dyn_scale = ns;
            self.ft_n = 0;
        } else {
            self.ft_n = 30;
        }
    }

    pub fn upload_map(&self, gl: &glow::Context, rgba: &[u8]) {
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.map_tex));
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                WX as i32,
                WZ as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(rgba),
            );
        }
    }

    pub fn clear_sections(&mut self, gl: &glow::Context) {
        unsafe {
            for (_, s) in self.sections.drain() {
                s.dispose(gl);
            }
        }
    }

    pub fn upload_section(&mut self, gl: &glow::Context, key: usize, mesh: SectionMesh) {
        unsafe {
            if let Some(old) = self.sections.remove(&key) {
                old.dispose(gl);
            }
            let op = mesh.op.as_ref().map(|d| GpuMesh::upload(gl, d));
            let cut = mesh.cut.as_ref().map(|d| GpuMesh::upload(gl, d));
            let wat = mesh.wat.as_ref().map(|d| GpuMesh::upload(gl, d));
            self.sections.insert(key, GpuSection { cx: mesh.cx, cy: mesh.cy, cz: mesh.cz, op, cut, wat });
        }
    }

    pub fn gc_far_sections(&mut self, gl: &glow::Context, px: f32, pz: f32) {
        let pcx = (px / CS as f32).floor() as i32;
        let pcz = (pz / CS as f32).floor() as i32;
        let rc = (self.rd / CS as f32).ceil() as i32 + 2;
        let remove: Vec<usize> = self
            .sections
            .iter()
            .filter(|(_, s)| (s.cx as i32 - pcx).abs() > rc || (s.cz as i32 - pcz).abs() > rc)
            .map(|(k, _)| *k)
            .collect();
        unsafe {
            for k in remove {
                if let Some(s) = self.sections.remove(&k) {
                    s.dispose(gl);
                }
            }
        }
    }

    pub fn pending_near(&self, px: f32, pz: f32) -> f32 {
        let pcx = (px / CS as f32).floor() as i32;
        let pcz = (pz / CS as f32).floor() as i32;
        let mut loaded = 0usize;
        let mut total = 0usize;
        for &(dx, dz, d2) in &self.spiral {
            if d2 > 9 { break; }
            let cx = pcx + dx;
            let cz = pcz + dz;
            if cx < 0 || cz < 0 || cx >= NCX as i32 || cz >= NCZ as i32 { continue; }
            total += 1;
            let k = crate::world::sec_key(cx as usize, 2, cz as usize);
            if self.sections.contains_key(&k) {
                loaded += 1;
            }
        }
        if total == 0 { 1.0 } else { loaded as f32 / total as f32 }
    }

    pub fn set_time(&mut self, t: f32, weather_dark: f32) -> (f32, Vec3) {
        let ang = (t - 0.25) * std::f32::consts::TAU;
        let sd = Vec3::new(ang.cos(), ang.sin(), 0.35).normalize();
        let day = (sd.y * 3.0 + 0.25).clamp(0.0, 1.0);
        let dusk = if sd.y > -0.3 { (1.0 - sd.y.abs() * 4.0).clamp(0.0, 1.0) } else { 0.0 };
        let wd = 1.0 - weather_dark * 0.55;
        let mut zen = Vec3::new(0.02, 0.03, 0.09).lerp(Vec3::new(0.22, 0.48, 0.92), day);
        let mut hor = Vec3::new(0.05, 0.06, 0.14)
            .lerp(Vec3::new(0.72, 0.84, 0.96), day)
            .lerp(Vec3::new(1.0, 0.55, 0.3), dusk * 0.7);
        let grey = Vec3::new(0.45, 0.48, 0.52) * (0.2 + day * 0.8);
        zen = zen.lerp(grey, weather_dark * 0.8);
        hor = hor.lerp(grey, weather_dark * 0.8);
        let sk = Vec3::new(0.1, 0.12, 0.24)
            .lerp(Vec3::new(1.06, 1.0, 0.92), day)
            .lerp(Vec3::new(1.1, 0.7, 0.5), dusk * 0.5)
            * wd;
        self.zen = zen;
        self.hor = hor;
        self.sky_col = sk;
        self.amb_col = Vec3::new(0.055, 0.06, 0.085) * (1.0 + day * 1.5);
        self.sun_dir = sd;
        self.sun_col = Vec3::new(1.0, 0.85 - dusk * 0.3, 0.6 - dusk * 0.35) * (1.0 - weather_dark * 0.8);
        self.night = 1.0 - day;
        self.warm = dusk;
        self.shadow_strength = (sd.y * 4.0).clamp(0.0, 1.0) * (1.0 - weather_dark * 0.9);
        (day, sd)
    }

    pub fn push_clouds(&mut self) {
        let off = (self.time * 1.2) % 192.0 - 96.0;
        let cc = self.hor.lerp(self.sky_col, 0.5) * 0.92;
        let c = [cc.x, cc.y, cc.z];
        for &[cx, cz] in &self.cloud_cells {
            let m = Mat4::from_translation(Vec3::new(WX as f32 * 0.5 + off + cx, 132.0, WZ as f32 * 0.5 + cz))
                * Mat4::from_scale(Vec3::new(12.0, 2.5, 12.0));
            self.box_opaque.push(BoxInstance::solid(m, c, [0.0; 3], 1.0, 1.0));
        }
    }

    pub fn render(
        &mut self,
        gl: &glow::Context,
        dt: f32,
        win_w: i32,
        win_h: i32,
        cam_pos: Vec3,
        view: Mat4,
        proj: Mat4,
        underwater: bool,
        lightning_flash: f32,
        hurt_flash: f32,
    ) {
        self.time += dt;
        self.last_draw_calls = 0;
        self.last_drawn_sections = 0;

        let vp = proj * view;
        let vp_no_trans = proj * Mat4::from_mat3(glam::Mat3::from_mat4(view));
        let frustum = Frustum::from_vp(vp);
        let fog_col = self.hor.lerp(self.zen, 0.18);
        let fog_far = self.rd * 0.92;
        let fl = 0.95 + (self.time * 9.1).sin() * 0.02 + (self.time * 23.7).sin() * 0.015 + (self.time * 4.3).sin() * 0.015;
        let torch = Vec3::new(1.3 * fl, 0.82 * fl, 0.45 * fl);

        // Schattenkarte rendern (alle 4 Bilder oder bei >3 Block Bewegung)
        let shadow_on = if self.shadows_enabled && self.sun_dir.y > 0.06 { self.shadow_strength } else { 0.0 };
        self.sun_info = SunInfo { x: self.sun_dir.x, y: self.sun_dir.y, z: self.sun_dir.z, on: shadow_on };
        unsafe {
            if shadow_on > 0.01 {
                let moved = self.last_shadow_pos.map_or(true, |p| p.distance_squared(cam_pos) > 9.0);
                let do_sh = (self.shadow_frame % 4 == 0) || moved;
                self.shadow_frame = self.shadow_frame.wrapping_add(1);
                if do_sh {
                    let sy = self.sun_dir.y.max(0.2);
                    let lift = ((WY as f32 + 2.0 - cam_pos.y) / sy + 4.0).min(160.0);
                    let far = lift + 36.0 / sy;
                    let l_proj = Mat4::orthographic_rh_gl(-44.0, 44.0, -44.0, 44.0, 0.5, far);
                    let mut l_pos = cam_pos + self.sun_dir * lift;
                    let l_view0 = Mat4::look_at_rh(l_pos, cam_pos, Vec3::Y);
                    let ts = 88.0 / SHADOW_SZ as f32;
                    let p_l = l_view0.project_point3(cam_pos);
                    let dx = p_l.x - (p_l.x / ts).round() * ts;
                    let dy = p_l.y - (p_l.y / ts).round() * ts;
                    let inv_q = l_view0.inverse();
                    let right = inv_q.x_axis.truncate();
                    let up = inv_q.y_axis.truncate();
                    l_pos += right * dx + up * dy;
                    let l_view = Mat4::look_at_rh(l_pos, cam_pos + right * dx + up * dy, Vec3::Y);
                    let l_vp = l_proj * l_view;
                    let bias = Mat4::from_cols_array(&[
                        0.5, 0.0, 0.0, 0.0,
                        0.0, 0.5, 0.0, 0.0,
                        0.0, 0.0, 0.5, 0.0,
                        0.5, 0.5, 0.5, 1.0,
                    ]);
                    self.shadow_m = bias * l_vp;
                    self.last_shadow_pos = Some(cam_pos);

                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow_fbo));
                    gl.viewport(0, 0, SHADOW_SZ, SHADOW_SZ);
                    gl.clear(glow::DEPTH_BUFFER_BIT);
                    gl.enable(glow::DEPTH_TEST);
                    gl.depth_mask(true);
                    gl.disable(glow::CULL_FACE);
                    gl.disable(glow::BLEND);
                    gl.use_program(Some(self.depth_prog));
                    gl.uniform_matrix_4_f32_slice(Some(&self.d_vp), false, l_vp.as_ref());
                    gl.active_texture(glow::TEXTURE0);
                    gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.atlas_tex));

                    let sh_frustum = Frustum::from_vp(l_vp);
                    for s in self.sections.values() {
                        let ox = (s.cx * CS) as f32;
                        let oy = (s.cy * CS) as f32;
                        let oz = (s.cz * CS) as f32;
                        if !sh_frustum.intersects_aabb(Vec3::new(ox, oy, oz), Vec3::new(ox + CS as f32, oy + CS as f32, oz + CS as f32)) {
                            continue;
                        }
                        if s.op.is_none() && s.cut.is_none() { continue; }
                        gl.uniform_3_f32(Some(&self.d_origin), ox, oy, oz);
                        if let Some(m) = &s.op {
                            gl.bind_vertex_array(Some(m.vao));
                            gl.draw_elements(glow::TRIANGLES, m.idx_count, m.idx_type, 0);
                            self.last_draw_calls += 1;
                        }
                        if let Some(m) = &s.cut {
                            gl.bind_vertex_array(Some(m.vao));
                            gl.draw_elements(glow::TRIANGLES, m.idx_count, m.idx_type, 0);
                            self.last_draw_calls += 1;
                        }
                    }
                }
            }

            // Hauptszene in HDR-FBO
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.hdr_fbo));
            gl.viewport(0, 0, self.fbo_w, self.fbo_h);
            gl.clear_color(fog_col.x, fog_col.y, fog_col.z, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            // 1. Himmel
            gl.disable(glow::DEPTH_TEST);
            gl.depth_mask(false);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.use_program(Some(self.sky_prog));
            gl.uniform_matrix_4_f32_slice(Some(&self.s_vp), false, vp_no_trans.as_ref());
            gl.uniform_3_f32(Some(&self.s_zen), self.zen.x, self.zen.y, self.zen.z);
            gl.uniform_3_f32(Some(&self.s_hor), self.hor.x, self.hor.y, self.hor.z);
            gl.uniform_3_f32(Some(&self.s_sun_dir), self.sun_dir.x, self.sun_dir.y, self.sun_dir.z);
            gl.uniform_3_f32(Some(&self.s_sun_col), self.sun_col.x, self.sun_col.y, self.sun_col.z);
            gl.uniform_1_f32(Some(&self.s_night), self.night);
            gl.uniform_1_f32(Some(&self.s_time), self.time);
            gl.bind_vertex_array(Some(self.sky_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, self.sky_count);
            self.last_draw_calls += 1;

            // 2. Terrain (Opak -> Cutout -> Wasser)
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.depth_mask(true);
            gl.use_program(Some(self.terrain_prog));
            gl.uniform_matrix_4_f32_slice(Some(&self.t_vp), false, vp.as_ref());
            gl.uniform_1_f32(Some(&self.t_time), self.time);
            gl.uniform_3_f32(Some(&self.t_cam), cam_pos.x, cam_pos.y, cam_pos.z);
            gl.uniform_3_f32(Some(&self.t_sky_col), self.sky_col.x, self.sky_col.y, self.sky_col.z);
            gl.uniform_3_f32(Some(&self.t_amb), self.amb_col.x, self.amb_col.y, self.amb_col.z);
            gl.uniform_3_f32(Some(&self.t_torch), torch.x, torch.y, torch.z);
            gl.uniform_3_f32(Some(&self.t_fog_col), fog_col.x, fog_col.y, fog_col.z);
            gl.uniform_1_f32(Some(&self.t_fog_far), fog_far);
            gl.uniform_1_f32(Some(&self.t_under), if underwater { 1.0 } else { 0.0 });
            gl.uniform_1_f32(Some(&self.t_flash), lightning_flash);
            gl.uniform_1_f32(Some(&self.t_shadow_on), shadow_on);
            gl.uniform_matrix_4_f32_slice(Some(&self.t_shadow_m), false, self.shadow_m.as_ref());
            gl.uniform_3_f32(Some(&self.t_sun_dir_w), self.sun_dir.x, self.sun_dir.y, self.sun_dir.z);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.atlas_tex));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.shadow_tex));

            // Sichtbare Chunks vorfiltern
            let mut visible: Vec<&GpuSection> = Vec::with_capacity(self.sections.len());
            for s in self.sections.values() {
                let ox = (s.cx * CS) as f32;
                let oy = (s.cy * CS) as f32;
                let oz = (s.cz * CS) as f32;
                if frustum.intersects_aabb(Vec3::new(ox, oy, oz), Vec3::new(ox + CS as f32, oy + CS as f32, oz + CS as f32)) {
                    visible.push(s);
                }
            }
            self.last_drawn_sections = visible.len();

            // 2a. Opake Chunks (mit Backface-Culling)
            gl.uniform_1_i32(Some(&self.t_is_water), 0);
            gl.enable(glow::CULL_FACE);
            gl.cull_face(glow::BACK);
            for s in &visible {
                if let Some(m) = &s.op {
                    gl.uniform_3_f32(Some(&self.t_origin), (s.cx * CS) as f32, (s.cy * CS) as f32, (s.cz * CS) as f32);
                    gl.bind_vertex_array(Some(m.vao));
                    gl.draw_elements(glow::TRIANGLES, m.idx_count, m.idx_type, 0);
                    self.last_draw_calls += 1;
                }
            }
            // 2b. Laub & Pflanzen (Double-Sided)
            gl.disable(glow::CULL_FACE);
            for s in &visible {
                if let Some(m) = &s.cut {
                    gl.uniform_3_f32(Some(&self.t_origin), (s.cx * CS) as f32, (s.cy * CS) as f32, (s.cz * CS) as f32);
                    gl.bind_vertex_array(Some(m.vao));
                    gl.draw_elements(glow::TRIANGLES, m.idx_count, m.idx_type, 0);
                    self.last_draw_calls += 1;
                }
            }

            // 3. Instanced Boxes (opak: Figuren, Bosse, Wolken, Partikel)
            if !self.box_opaque.is_empty() {
                gl.use_program(Some(self.box_prog));
                gl.uniform_matrix_4_f32_slice(Some(&self.b_vp), false, vp.as_ref());
                gl.uniform_3_f32(Some(&self.b_cam), cam_pos.x, cam_pos.y, cam_pos.z);
                gl.uniform_3_f32(Some(&self.b_sun), self.sun_dir.x, self.sun_dir.y, self.sun_dir.z);
                gl.uniform_3_f32(Some(&self.b_sky), self.sky_col.x, self.sky_col.y, self.sky_col.z);
                gl.uniform_3_f32(Some(&self.b_amb), self.amb_col.x, self.amb_col.y, self.amb_col.z);
                gl.uniform_3_f32(Some(&self.b_fog), fog_col.x, fog_col.y, fog_col.z);
                gl.uniform_1_f32(Some(&self.b_fog_far), fog_far);
                gl.uniform_1_f32(Some(&self.b_under), if underwater { 1.0 } else { 0.0 });
                gl.enable(glow::CULL_FACE);
                self.last_draw_calls += draw_boxes_raw(gl, self.box_vao, self.box_inst_vbo, &self.box_opaque);
            }

            // 4. Billboard Item-Drops
            if !self.sprites.is_empty() {
                let inv_v = view.inverse();
                let right = inv_v.x_axis.truncate().normalize();
                let up = inv_v.y_axis.truncate().normalize();
                gl.disable(glow::CULL_FACE);
                gl.enable(glow::BLEND);
                gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                gl.use_program(Some(self.sprite_prog));
                gl.uniform_matrix_4_f32_slice(Some(&self.sp_vp), false, vp.as_ref());
                gl.uniform_3_f32(Some(&self.sp_right), right.x, right.y, right.z);
                gl.uniform_3_f32(Some(&self.sp_up), up.x, up.y, up.z);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.icon_tex));
                gl.bind_vertex_array(Some(self.sprite_vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sprite_inst_vbo));
                let bytes = std::slice::from_raw_parts(
                    self.sprites.as_ptr() as *const u8,
                    self.sprites.len() * std::mem::size_of::<SpriteInstance>(),
                );
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
                gl.draw_arrays_instanced(glow::TRIANGLES, 0, 6, self.sprites.len() as i32);
                self.last_draw_calls += 1;
            }

            // 5. Wasser (transparent, depthWrite off)
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.depth_mask(false);
            gl.disable(glow::CULL_FACE);
            gl.use_program(Some(self.terrain_prog));
            gl.uniform_1_i32(Some(&self.t_is_water), 1);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.atlas_tex));
            for s in &visible {
                if let Some(m) = &s.wat {
                    gl.uniform_3_f32(Some(&self.t_origin), (s.cx * CS) as f32, (s.cy * CS) as f32, (s.cz * CS) as f32);
                    gl.bind_vertex_array(Some(m.vao));
                    gl.draw_elements(glow::TRIANGLES, m.idx_count, m.idx_type, 0);
                    self.last_draw_calls += 1;
                }
            }

            // 6. Transparente Boxes (Regen, Wespenflügel, Auswahlrahmen, Abbau-Crack, Fading Specht)
            if !self.box_trans.is_empty() {
                gl.use_program(Some(self.box_prog));
                gl.uniform_matrix_4_f32_slice(Some(&self.b_vp), false, vp.as_ref());
                gl.uniform_3_f32(Some(&self.b_cam), cam_pos.x, cam_pos.y, cam_pos.z);
                gl.uniform_3_f32(Some(&self.b_sun), self.sun_dir.x, self.sun_dir.y, self.sun_dir.z);
                gl.uniform_3_f32(Some(&self.b_sky), self.sky_col.x, self.sky_col.y, self.sky_col.z);
                gl.uniform_3_f32(Some(&self.b_amb), self.amb_col.x, self.amb_col.y, self.amb_col.z);
                gl.uniform_3_f32(Some(&self.b_fog), fog_col.x, fog_col.y, fog_col.z);
                gl.uniform_1_f32(Some(&self.b_fog_far), fog_far);
                gl.uniform_1_f32(Some(&self.b_under), if underwater { 1.0 } else { 0.0 });
                self.last_draw_calls += draw_boxes_raw(gl, self.box_vao, self.box_inst_vbo, &self.box_trans);
            }
            gl.depth_mask(true);
            gl.disable(glow::BLEND);

            // 7. Bloom (Half-Res Bright + 2× Separable Gaussian Blur)
            let bw = (self.fbo_w / 2).max(1);
            let bh = (self.fbo_h / 2).max(1);
            if self.bloom_enabled {
                gl.disable(glow::DEPTH_TEST);
                gl.bind_vertex_array(Some(self.empty_vao));
                gl.viewport(0, 0, bw, bh);

                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.bloom_fbo[0]));
                gl.use_program(Some(self.bright_prog));
                gl.uniform_1_f32(Some(&self.br_thresh), 1.02);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.hdr_tex));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);

                gl.use_program(Some(self.blur_prog));
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.bloom_fbo[1]));
                gl.uniform_2_f32(Some(&self.bl_dir), 1.0 / bw as f32, 0.0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.bloom_tex[0]));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);

                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.bloom_fbo[0]));
                gl.uniform_2_f32(Some(&self.bl_dir), 0.0, 1.0 / bh as f32);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.bloom_tex[1]));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                self.last_draw_calls += 3;
            }

            // 8. Finale Komposition + ACES Filmic -> Bildschirm
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, win_w.max(1), win_h.max(1));
            gl.disable(glow::DEPTH_TEST);
            gl.use_program(Some(self.comp_prog));
            gl.uniform_1_f32(Some(&self.cp_bloom_str), if self.bloom_enabled { 0.42 } else { 0.0 });
            gl.uniform_1_f32(Some(&self.cp_vig), 0.32);
            gl.uniform_1_f32(Some(&self.cp_warm), self.warm);
            gl.uniform_1_f32(Some(&self.cp_hurt), hurt_flash);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.hdr_tex));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.bloom_tex[0]));
            gl.bind_vertex_array(Some(self.empty_vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_vertex_array(None);
            self.last_draw_calls += 1;
        }
        self.box_opaque.clear();
        self.box_trans.clear();
        self.sprites.clear();
        let _ = sec_coords(0);
    }
}

unsafe fn draw_boxes_raw(gl: &glow::Context, vao: glow::VertexArray, vbo: glow::Buffer, data: &[BoxInstance]) -> usize {
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    let bytes = std::slice::from_raw_parts(
        data.as_ptr() as *const u8,
        data.len() * std::mem::size_of::<BoxInstance>(),
    );
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STREAM_DRAW);
    gl.draw_arrays_instanced(glow::TRIANGLES, 0, 36, data.len() as i32);
    1
}

impl GlRenderer {
    /// Hilfsfunktion: zeichnet einen 12-Kanten-Auswahlrahmen um einen Block.
    pub fn push_outline(&mut self, x: i32, y: i32, z: i32, rgb: [f32; 3], alpha: f32) {
        let t = 0.025f32;
        let ox = x as f32;
        let oy = y as f32;
        let oz = z as f32;
        let edges: [(Vec3, Vec3); 12] = [
            // 4 X-Kanten
            (Vec3::new(ox + 0.5, oy, oz), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox + 0.5, oy + 1.0, oz), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox + 0.5, oy, oz + 1.0), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox + 0.5, oy + 1.0, oz + 1.0), Vec3::new(1.0 + t, t, t)),
            // 4 Y-Kanten
            (Vec3::new(ox, oy + 0.5, oz), Vec3::new(t, 1.0 + t, t)),
            (Vec3::new(ox + 1.0, oy + 0.5, oz), Vec3::new(t, 1.0 + t, t)),
            (Vec3::new(ox, oy + 0.5, oz + 1.0), Vec3::new(t, 1.0 + t, t)),
            (Vec3::new(ox + 1.0, oy + 0.5, oz + 1.0), Vec3::new(t, 1.0 + t, t)),
            // 4 Z-Kanten
            (Vec3::new(ox, oy, oz + 0.5), Vec3::new(t, t, 1.0 + t)),
            (Vec3::new(ox + 1.0, oy, oz + 0.5), Vec3::new(t, t, 1.0 + t)),
            (Vec3::new(ox, oy + 1.0, oz + 0.5), Vec3::new(t, t, 1.0 + t)),
            (Vec3::new(ox + 1.0, oy + 1.0, oz + 0.5), Vec3::new(t, t, 1.0 + t)),
        ];
        for (pos, scale) in edges {
            let m = Mat4::from_translation(pos) * Mat4::from_scale(scale);
            self.box_trans.push(BoxInstance::solid(m, rgb, [0.0; 3], alpha, 1.0));
        }
    }
}

unsafe fn make_hdr_fbo(gl: &glow::Context, w: i32, h: i32) -> (glow::Framebuffer, glow::Texture, glow::Renderbuffer) {
    let tex = gl.create_texture().unwrap();
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16F as i32, w, h, 0, glow::RGBA, glow::HALF_FLOAT, None);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);

    let rbo = gl.create_renderbuffer().unwrap();
    gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rbo));
    gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w, h);

    let fbo = gl.create_framebuffer().unwrap();
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
    gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(rbo));
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    (fbo, tex, rbo)
}

unsafe fn make_color_fbo(gl: &glow::Context, w: i32, h: i32) -> (glow::Framebuffer, glow::Texture) {
    let tex = gl.create_texture().unwrap();
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA16F as i32, w, h, 0, glow::RGBA, glow::HALF_FLOAT, None);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
    let fbo = gl.create_framebuffer().unwrap();
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    (fbo, tex)
}

const CUBE_VERTS: &[[f32; 6]] = &[
    // +Z
    [-0.5, -0.5,  0.5,  0.0,  0.0,  1.0], [ 0.5, -0.5,  0.5,  0.0,  0.0,  1.0], [ 0.5,  0.5,  0.5,  0.0,  0.0,  1.0],
    [-0.5, -0.5,  0.5,  0.0,  0.0,  1.0], [ 0.5,  0.5,  0.5,  0.0,  0.0,  1.0], [-0.5,  0.5,  0.5,  0.0,  0.0,  1.0],
    // -Z
    [ 0.5, -0.5, -0.5,  0.0,  0.0, -1.0], [-0.5, -0.5, -0.5,  0.0,  0.0, -1.0], [-0.5,  0.5, -0.5,  0.0,  0.0, -1.0],
    [ 0.5, -0.5, -0.5,  0.0,  0.0, -1.0], [-0.5,  0.5, -0.5,  0.0,  0.0, -1.0], [ 0.5,  0.5, -0.5,  0.0,  0.0, -1.0],
    // +X
    [ 0.5, -0.5,  0.5,  1.0,  0.0,  0.0], [ 0.5, -0.5, -0.5,  1.0,  0.0,  0.0], [ 0.5,  0.5, -0.5,  1.0,  0.0,  0.0],
    [ 0.5, -0.5,  0.5,  1.0,  0.0,  0.0], [ 0.5,  0.5, -0.5,  1.0,  0.0,  0.0], [ 0.5,  0.5,  0.5,  1.0,  0.0,  0.0],
    // -X
    [-0.5, -0.5, -0.5, -1.0,  0.0,  0.0], [-0.5, -0.5,  0.5, -1.0,  0.0,  0.0], [-0.5,  0.5,  0.5, -1.0,  0.0,  0.0],
    [-0.5, -0.5, -0.5, -1.0,  0.0,  0.0], [-0.5,  0.5,  0.5, -1.0,  0.0,  0.0], [-0.5,  0.5, -0.5, -1.0,  0.0,  0.0],
    // +Y
    [-0.5,  0.5,  0.5,  0.0,  1.0,  0.0], [ 0.5,  0.5,  0.5,  0.0,  1.0,  0.0], [ 0.5,  0.5, -0.5,  0.0,  1.0,  0.0],
    [-0.5,  0.5,  0.5,  0.0,  1.0,  0.0], [ 0.5,  0.5, -0.5,  0.0,  1.0,  0.0], [-0.5,  0.5, -0.5,  0.0,  1.0,  0.0],
    // -Y
    [-0.5, -0.5, -0.5,  0.0, -1.0,  0.0], [ 0.5, -0.5, -0.5,  0.0, -1.0,  0.0], [ 0.5, -0.5,  0.5,  0.0, -1.0,  0.0],
    [-0.5, -0.5, -0.5,  0.0, -1.0,  0.0], [ 0.5, -0.5,  0.5,  0.0, -1.0,  0.0], [-0.5, -0.5,  0.5,  0.0, -1.0,  0.0],
];

unsafe fn make_sky_cube(gl: &glow::Context) -> (glow::VertexArray, i32) {
    let verts: Vec<f32> = CUBE_VERTS.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
    let vao = gl.create_vertex_array().unwrap();
    let vbo = gl.create_buffer().unwrap();
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    let bytes = std::slice::from_raw_parts(verts.as_ptr() as *const u8, verts.len() * 4);
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
    gl.bind_vertex_array(None);
    (vao, 36)
}

unsafe fn make_instanced_box(gl: &glow::Context) -> (glow::VertexArray, glow::Buffer) {
    let vao = gl.create_vertex_array().unwrap();
    let vbo = gl.create_buffer().unwrap();
    let inst_vbo = gl.create_buffer().unwrap();
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    let bytes = std::slice::from_raw_parts(CUBE_VERTS.as_ptr() as *const u8, CUBE_VERTS.len() * 24);
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 24, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, 24, 12);

    gl.bind_buffer(glow::ARRAY_BUFFER, Some(inst_vbo));
    let stride = std::mem::size_of::<BoxInstance>() as i32;
    for col in 0..4 {
        let loc = 2 + col as u32;
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_f32(loc, 4, glow::FLOAT, false, stride, col * 16);
        gl.vertex_attrib_divisor(loc, 1);
    }
    gl.enable_vertex_attrib_array(6);
    gl.vertex_attrib_pointer_f32(6, 4, glow::FLOAT, false, stride, 64);
    gl.vertex_attrib_divisor(6, 1);
    gl.enable_vertex_attrib_array(7);
    gl.vertex_attrib_pointer_f32(7, 4, glow::FLOAT, false, stride, 80);
    gl.vertex_attrib_divisor(7, 1);
    gl.bind_vertex_array(None);
    (vao, inst_vbo)
}

unsafe fn make_instanced_sprite(gl: &glow::Context) -> (glow::VertexArray, glow::Buffer) {
    let corners: &[[f32; 2]] = &[
        [-0.5, -0.5], [0.5, -0.5], [0.5, 0.5],
        [-0.5, -0.5], [0.5, 0.5], [-0.5, 0.5],
    ];
    let vao = gl.create_vertex_array().unwrap();
    let vbo = gl.create_buffer().unwrap();
    let inst_vbo = gl.create_buffer().unwrap();
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    let bytes = std::slice::from_raw_parts(corners.as_ptr() as *const u8, corners.len() * 8);
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);

    gl.bind_buffer(glow::ARRAY_BUFFER, Some(inst_vbo));
    let stride = std::mem::size_of::<SpriteInstance>() as i32;
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_f32(1, 4, glow::FLOAT, false, stride, 0);
    gl.vertex_attrib_divisor(1, 1);
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 16);
    gl.vertex_attrib_divisor(2, 1);
    gl.enable_vertex_attrib_array(3);
    gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, stride, 32);
    gl.vertex_attrib_divisor(3, 1);
    gl.bind_vertex_array(None);
    (vao, inst_vbo)
}
