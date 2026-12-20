//! Nativer Vulkan 1.2 3D- & 2D-UI-Renderer (`ash 0.38`):
//! - Terrain (`sampler2DArray` + GPU-Mipmaps + Greedy-Meshes + Frustum-Culling + Bayer-Near-Fade)
//! - 1024×1024 Sonnenschatten-Tiefenkarte
//! - Himmel (Sonne, Mond, Sterne) + Instanced-Wolken
//! - Instanced-Box-Batching (Figuren, Partikel, Regen, Auswahlrahmen)
//! - Billboard-Sprite-Batching (Item-Drops)
//! - HDR (`RGBA16F`) + Half-Res Bloom (2-Pass Gaussian) + ACES Filmic + Grading
//! - Gebatchtes 2D-Pixel-UI im selben Present-Pass + 2 Frames in Flight + Deferred Disposal!

pub mod menu_scene;
pub mod models;
pub mod vk_arena;
pub mod vk_ctx;

use crate::data::icons::IconAtlas;
use crate::data::textures::{TextureAtlas, GL_TSZ};
use crate::engine::vk_ui::{UiTex, UiVert, VkUi};
use crate::engine::Font;
use crate::gfx::models::{BoxInstance, SunInfo};
use crate::gfx::vk_arena::{ArenaAlloc, ArenaKind, GpuArena, PendingCopy};
use crate::gfx::vk_ctx::{GpuBuffer, GpuImage, Swapchain, VkContext};
use crate::world::lod::{LodMesh, LodVert, LOD_FOG_FAR};
use crate::world::mesher::{ChunkVert, MeshData, SectionMesh};
use crate::world::{sec_key, CS, MAP_TEX, NCY, WY};
use ash::vk;
use glam::{Mat4, Vec3, Vec4};
use std::collections::HashMap;
use std::sync::Arc;
use winit::window::Window;

const SHADOW_SZ: u32 = 2048;
const SHADOW_FAR_SZ: u32 = 1024;
const MAX_FRAMES: usize = 2;
const VERT_ARENA_SIZE: u64 = 384 * 1024 * 1024;  // 384 MB (~25M ChunkVerts)
const IDX16_ARENA_SIZE: u64 = 128 * 1024 * 1024; // 128 MB (~67M u16 indices)
const IDX32_ARENA_SIZE: u64 = 32 * 1024 * 1024;  // 32 MB Fallback
const STAGING_SIZE: u64 = 24 * 1024 * 1024;      // 24 MB pro Frame-in-Flight

const SPV_TERRAIN_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/terrain.vert.spv"));
const SPV_TERRAIN_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/terrain.frag.spv"));
const SPV_WATER_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/water.frag.spv"));
const SPV_LOD_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lod.vert.spv"));
const SPV_LOD_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lod.frag.spv"));
const SPV_DEPTH_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/depth.vert.spv"));
const SPV_DEPTH_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/depth.frag.spv"));
const SPV_SKY_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sky.vert.spv"));
const SPV_SKY_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sky.frag.spv"));
const SPV_BOX_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/box.vert.spv"));
const SPV_BOX_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/box.frag.spv"));
const SPV_SPRITE_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sprite.vert.spv"));
const SPV_SPRITE_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sprite.frag.spv"));
const SPV_FS_QUAD_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fs_quad.vert.spv"));
const SPV_VOLUMETRIC_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/volumetric.frag.spv"));
const SPV_BLOOM_BRIGHT_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bloom_bright.frag.spv"));
const SPV_BLOOM_BLUR_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bloom_blur.frag.spv"));
const SPV_COMPOSITE_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/composite.frag.spv"));
const SPV_UI_VS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ui.vert.spv"));
const SPV_UI_FS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ui.frag.spv"));

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SpriteInstance {
    pub pos_scale: [f32; 4],
    pub uv: [f32; 4],
    pub col: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct SceneParams {
    pub cam_pos: Vec3,
    pub view: Mat4,
    pub proj: Mat4,
    pub underwater: bool,
    pub lightning_flash: f32,
    pub hurt_flash: f32,
    pub render_3d: bool,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            cam_pos: Vec3::ZERO,
            view: Mat4::IDENTITY,
            proj: Mat4::IDENTITY,
            underwater: false,
            lightning_flash: 0.0,
            hurt_flash: 0.0,
            render_3d: false,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrameUbo {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    shadow_m: [[f32; 4]; 4],
    shadow_m_far: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    sky_col: [f32; 4],
    amb: [f32; 4],
    torch: [f32; 4],
    fog_col: [f32; 4],
    sun_dir: [f32; 4],
    params0: [f32; 4], // time, fogFar, under, flash
    params1: [f32; 4], // shadowOn, nearFade, volValid, frameIdx
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TerrainPC {
    origin: [f32; 3],
    is_water: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DepthPC {
    light_vp: [[f32; 4]; 4],
    origin: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SkyPC {
    vp_no_trans: [[f32; 4]; 4],
    zenith: [f32; 4],  // w = night
    horizon: [f32; 4], // w = time
    sun_dir: [f32; 4],
    sun_col: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SpritePC {
    vp: [[f32; 4]; 4],
    right: [f32; 4],
    up: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct UiPC {
    size: [f32; 2],
    use_tex: i32,
    _pad: i32,
}

pub struct GpuMesh {
    vert: ArenaAlloc,
    idx: ArenaAlloc,
    idx_kind: ArenaKind,
    first_vert: i32,
    first_idx: u32,
    idx_count: u32,
}

impl GpuMesh {
    fn retire_into(self, retire_allocs: &mut Vec<(u64, ArenaKind, ArenaAlloc)>, epoch: u64) {
        retire_allocs.push((epoch, ArenaKind::Vert, self.vert));
        retire_allocs.push((epoch, self.idx_kind, self.idx));
    }
}

pub struct GpuSection {
    pub cx: i32,
    pub cy: i32,
    pub cz: i32,
    pub op: Option<GpuMesh>,
    pub cut: Option<GpuMesh>,
    pub wat: Option<GpuMesh>,
}

impl GpuSection {
    fn retire_into(self, retire_allocs: &mut Vec<(u64, ArenaKind, ArenaAlloc)>, epoch: u64) {
        if let Some(m) = self.op { m.retire_into(retire_allocs, epoch); }
        if let Some(m) = self.cut { m.retire_into(retire_allocs, epoch); }
        if let Some(m) = self.wat { m.retire_into(retire_allocs, epoch); }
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
            r2,      // near (Vulkan Z >= 0)
            r3 - r2, // far  (Vulkan Z <= W)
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

struct FrameSync {
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    image_avail: vk::Semaphore,
    ubo: GpuBuffer,
    ubo_ptr: *mut u8,
    box_buf: GpuBuffer,
    box_ptr: *mut u8,
    sprite_buf: GpuBuffer,
    sprite_ptr: *mut u8,
    ui_buf: GpuBuffer,
    ui_ptr: *mut u8,
    staging: GpuBuffer,
    staging_ptr: *mut u8,
    staging_cursor: u64,
}

struct PipelinePack {
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

impl PipelinePack {
    unsafe fn destroy(&self, dev: &ash::Device) {
        dev.destroy_pipeline(self.pipeline, None);
        dev.destroy_pipeline_layout(self.layout, None);
    }
}

struct OffscreenSet {
    hdr_col: GpuImage,
    hdr_depth: GpuImage,
    hdr_fb: vk::Framebuffer,
    hdr_water_fb: vk::Framebuffer,
    water_bg_col: GpuImage,
    water_bg_depth: GpuImage,
    vol_img: [GpuImage; 2],
    vol_fb: [vk::Framebuffer; 2],
    vol_prev_depth: GpuImage,
    bloom_img: [GpuImage; 2],
    bloom_fb: [vk::Framebuffer; 2],
    w: u32,
    h: u32,
}

impl OffscreenSet {
    unsafe fn destroy(&self, dev: &ash::Device) {
        dev.destroy_framebuffer(self.hdr_fb, None);
        dev.destroy_framebuffer(self.hdr_water_fb, None);
        self.hdr_col.destroy(dev);
        self.hdr_depth.destroy(dev);
        self.water_bg_col.destroy(dev);
        self.water_bg_depth.destroy(dev);
        self.vol_prev_depth.destroy(dev);
        for i in 0..2 {
            dev.destroy_framebuffer(self.vol_fb[i], None);
            self.vol_img[i].destroy(dev);
            dev.destroy_framebuffer(self.bloom_fb[i], None);
            self.bloom_img[i].destroy(dev);
        }
    }
}

pub struct VkRenderer {
    ctx: Arc<VkContext>,
    swapchain: Swapchain,
    present_fbs: Vec<vk::Framebuffer>,
    render_finished: Vec<vk::Semaphore>,
    pub swapchain_dirty: bool,
    // Render Passes
    shadow_rp: vk::RenderPass,
    hdr_rp: vk::RenderPass,
    hdr_water_rp: vk::RenderPass,
    vol_rp: vk::RenderPass,
    bloom_rp: vk::RenderPass,
    present_rp: vk::RenderPass,
    // Feste Geometrie & Texturen
    atlas_tex: GpuImage,
    normal_tex: GpuImage,
    atlas_sampler: vk::Sampler,
    icon_tex: GpuImage,
    map_tex: GpuImage,
    font_tex: GpuImage,
    nearest_sampler: vk::Sampler,
    linear_sampler: vk::Sampler,
    shadow_img: GpuImage,
    shadow_fb: vk::Framebuffer,
    shadow_img_far: GpuImage,
    shadow_fb_far: vk::Framebuffer,
    sky_vbo: GpuBuffer,
    box_vbo: GpuBuffer,
    sprite_vbo: GpuBuffer,
    offscreen: OffscreenSet,
    // Descriptors
    desc_pool: vk::DescriptorPool,
    terrain_dsl: vk::DescriptorSetLayout,
    water_dsl: vk::DescriptorSetLayout,
    vol_dsl: vk::DescriptorSetLayout,
    depth_dsl: vk::DescriptorSetLayout,
    box_dsl: vk::DescriptorSetLayout,
    single_tex_dsl: vk::DescriptorSetLayout,
    comp_dsl: vk::DescriptorSetLayout,
    terrain_sets: [vk::DescriptorSet; MAX_FRAMES],
    water_sets: [vk::DescriptorSet; MAX_FRAMES],
    vol_sets: [vk::DescriptorSet; MAX_FRAMES],
    box_sets: [vk::DescriptorSet; MAX_FRAMES],
    depth_set: vk::DescriptorSet,
    sprite_set: vk::DescriptorSet,
    bright_set: vk::DescriptorSet,
    blur_sets: [vk::DescriptorSet; 2],
    comp_sets: [vk::DescriptorSet; MAX_FRAMES],
    ui_sets: [vk::DescriptorSet; 3], // Font, Icon, Map
    // Pipelines
    depth_pipe: PipelinePack,
    sky_pipe: PipelinePack,
    terrain_op_pipe: PipelinePack,
    terrain_cut_pipe: PipelinePack,
    terrain_wat_pipe: PipelinePack,
    lod_pipe: PipelinePack,
    box_op_pipe: PipelinePack,
    box_tr_pipe: PipelinePack,
    sprite_pipe: PipelinePack,
    vol_pipe: PipelinePack,
    bright_pipe: PipelinePack,
    blur_pipe: PipelinePack,
    comp_pipe: PipelinePack,
    ui_pipe: PipelinePack,
    // Sync & Frames
    frames: [FrameSync; MAX_FRAMES],
    frame_idx: usize,
    frame_waited: bool,
    epoch: u64,
    retire: Vec<(u64, GpuBuffer)>,
    // GPU Mega-Arenas für Chunk-Geometrie (Zero-Stall Uploads!)
    vert_arena: GpuArena,
    idx16_arena: GpuArena,
    idx32_arena: GpuArena,
    retire_allocs: Vec<(u64, ArenaKind, ArenaAlloc)>,
    pending_copies: Vec<PendingCopy>,
    // Voxy-ähnliches Fern-LOD-Mesh (~3000 Blöcke Sichtweite, 1 Draw Call!)
    lod_vbo: Option<GpuBuffer>,
    lod_ibo: Option<GpuBuffer>,
    lod_idx_count: u32,
    lod_opaque_idx_count: u32,
    pub lod_cells: usize,
    pub lod_enabled: bool,
    // Chunks
    pub sections: HashMap<(i32, i32, i32), GpuSection>,
    pub render_hole: Option<[i32; 4]>,
    pub spiral: Vec<(i32, i32, i32)>,
    pub cloud_cells: Vec<[f32; 2]>,
    // Zustand
    pub time: f32,
    pub rd: f32,
    pub bloom_enabled: bool,
    pub shadows_enabled: bool,
    pub near_fade: bool,
    pub dyn_scale: f32,
    ft_ema: f32,
    ft_n: u32,
    shadow_frame: u32,
    shadow_frame_far: u32,
    last_shadow_pos: Option<Vec3>,
    last_shadow_pos_far: Option<Vec3>,
    shadow_m: Mat4,
    shadow_m_far: Mat4,
    prev_vp: Mat4,
    prev_cam_pos: Vec3,
    vol_valid: bool,
    vol_frame: u32,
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
    target_fbo_w: u32,
    target_fbo_h: u32,
}

impl VkRenderer {
    pub fn new(window: &Window, atlas: &TextureAtlas, icons: &IconAtlas, font: &Font, win_w: i32, win_h: i32) -> Self {
        let ctx = Arc::new(VkContext::new(window));
        let dev = &ctx.device;
        let w = win_w.max(1) as u32;
        let h = win_h.max(1) as u32;
        let swapchain = ctx.create_swapchain(w, h, vk::SwapchainKHR::null());

        let shadow_rp = create_depth_render_pass(dev, ctx.depth_format);
        let hdr_rp = create_hdr_render_pass(dev, ctx.depth_format);
        let hdr_water_rp = create_hdr_water_render_pass(dev, ctx.depth_format);
        let vol_rp = create_color_render_pass(dev, vk::Format::R16G16B16A16_SFLOAT, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::AttachmentLoadOp::DONT_CARE);
        let bloom_rp = create_color_render_pass(dev, vk::Format::R16G16B16A16_SFLOAT, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::AttachmentLoadOp::DONT_CARE);
        let present_rp = create_color_render_pass(dev, swapchain.format, vk::ImageLayout::PRESENT_SRC_KHR, vk::AttachmentLoadOp::DONT_CARE);

        let present_fbs = create_present_framebuffers(dev, present_rp, &swapchain);
        let render_finished = create_semaphores(dev, swapchain.images.len());

        // Texturen & Sampler
        let atlas_tex = ctx.upload_image_2d_array_mipmapped(
            GL_TSZ as u32,
            GL_TSZ as u32,
            atlas.textures.len() as u32,
            vk::Format::R8G8B8A8_SRGB,
            &atlas.gl_data,
        );
        let normal_tex = ctx.upload_image_2d_array_mipmapped(
            GL_TSZ as u32,
            GL_TSZ as u32,
            atlas.textures.len() as u32,
            vk::Format::R8G8B8A8_UNORM,
            &atlas.normal_data,
        );
        let max_mip = (GL_TSZ as f32).log2().floor();
        let atlas_sampler = ctx.create_sampler(
            vk::Filter::NEAREST,
            vk::Filter::LINEAR,
            vk::SamplerMipmapMode::LINEAR,
            vk::SamplerAddressMode::REPEAT,
            max_mip,
        );
        let icon_tex = ctx.upload_image_2d(icons.w as u32, icons.h as u32, vk::Format::R8G8B8A8_UNORM, &icons.rgba);
        let map_init = vec![26u8; MAP_TEX * MAP_TEX * 4];
        let map_tex = ctx.upload_image_2d(MAP_TEX as u32, MAP_TEX as u32, vk::Format::R8G8B8A8_UNORM, &map_init);
        let font_tex = ctx.upload_image_2d(font.atlas_w as u32, font.atlas_h as u32, vk::Format::R8G8B8A8_UNORM, &font.atlas_rgba);
        let nearest_sampler = ctx.create_sampler(
            vk::Filter::NEAREST,
            vk::Filter::NEAREST,
            vk::SamplerMipmapMode::NEAREST,
            vk::SamplerAddressMode::CLAMP_TO_EDGE,
            0.0,
        );
        let linear_sampler = ctx.create_sampler(
            vk::Filter::LINEAR,
            vk::Filter::LINEAR,
            vk::SamplerMipmapMode::NEAREST,
            vk::SamplerAddressMode::CLAMP_TO_EDGE,
            0.0,
        );

        let shadow_img = ctx.create_image(
            SHADOW_SZ,
            SHADOW_SZ,
            1,
            1,
            ctx.depth_format,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::DEPTH,
            vk::ImageViewType::TYPE_2D,
        );
        let shadow_img_far = ctx.create_image(
            SHADOW_FAR_SZ,
            SHADOW_FAR_SZ,
            1,
            1,
            ctx.depth_format,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::DEPTH,
            vk::ImageViewType::TYPE_2D,
        );
        ctx.immediate_submit(|dev, cmd| unsafe {
            vk_ctx::barrier_image(
                dev, cmd, shadow_img.img,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
                vk::ImageAspectFlags::DEPTH,
                0, 1, 0, 1,
            );
            vk_ctx::barrier_image(
                dev, cmd, shadow_img_far.img,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL,
                vk::ImageAspectFlags::DEPTH,
                0, 1, 0, 1,
            );
        });
        let shadow_fb = unsafe {
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(shadow_rp)
                .attachments(std::slice::from_ref(&shadow_img.view))
                .width(SHADOW_SZ)
                .height(SHADOW_SZ)
                .layers(1);
            dev.create_framebuffer(&info, None).unwrap()
        };
        let shadow_fb_far = unsafe {
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(shadow_rp)
                .attachments(std::slice::from_ref(&shadow_img_far.view))
                .width(SHADOW_FAR_SZ)
                .height(SHADOW_FAR_SZ)
                .layers(1);
            dev.create_framebuffer(&info, None).unwrap()
        };

        let offscreen = create_offscreen(&ctx, hdr_rp, hdr_water_rp, vol_rp, bloom_rp, w, h);

        // Statische Geometrien
        let sky_verts: Vec<f32> = CUBE_VERTS.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
        let sky_vbo = ctx.upload_device_buffer(as_bytes(&sky_verts), vk::BufferUsageFlags::VERTEX_BUFFER);
        let box_vbo = ctx.upload_device_buffer(as_bytes(CUBE_VERTS), vk::BufferUsageFlags::VERTEX_BUFFER);
        let sprite_corners: &[[f32; 2]] = &[
            [-0.5, -0.5], [0.5, -0.5], [0.5, 0.5],
            [-0.5, -0.5], [0.5, 0.5], [-0.5, 0.5],
        ];
        let sprite_vbo = ctx.upload_device_buffer(as_bytes(sprite_corners), vk::BufferUsageFlags::VERTEX_BUFFER);

        // Descriptor Set Layouts
        let terrain_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (2, vk::DescriptorType::UNIFORM_BUFFER, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            (3, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (4, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
        ]);
        let water_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (2, vk::DescriptorType::UNIFORM_BUFFER, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            (3, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (4, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (5, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
        ]);
        let vol_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (2, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (3, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (4, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (5, vk::DescriptorType::UNIFORM_BUFFER, vk::ShaderStageFlags::FRAGMENT),
        ]);
        let depth_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
        ]);
        let box_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::UNIFORM_BUFFER, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
        ]);
        let single_tex_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
        ]);
        let comp_dsl = create_dsl(dev, &[
            (0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (1, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (2, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (3, vk::DescriptorType::COMBINED_IMAGE_SAMPLER, vk::ShaderStageFlags::FRAGMENT),
            (4, vk::DescriptorType::UNIFORM_BUFFER, vk::ShaderStageFlags::FRAGMENT),
        ]);

        // Descriptor Pool
        let pool_sizes = [
            vk::DescriptorPoolSize { ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER, descriptor_count: 64 },
            vk::DescriptorPoolSize { ty: vk::DescriptorType::UNIFORM_BUFFER, descriptor_count: 16 },
        ];
        let desc_pool = unsafe {
            let info = vk::DescriptorPoolCreateInfo::default()
                .max_sets(32)
                .pool_sizes(&pool_sizes);
            dev.create_descriptor_pool(&info, None).unwrap()
        };

        let terrain_sets = [alloc_set(dev, desc_pool, terrain_dsl), alloc_set(dev, desc_pool, terrain_dsl)];
        let water_sets = [alloc_set(dev, desc_pool, water_dsl), alloc_set(dev, desc_pool, water_dsl)];
        let vol_sets = [alloc_set(dev, desc_pool, vol_dsl), alloc_set(dev, desc_pool, vol_dsl)];
        let box_sets = [alloc_set(dev, desc_pool, box_dsl), alloc_set(dev, desc_pool, box_dsl)];
        let depth_set = alloc_set(dev, desc_pool, depth_dsl);
        let sprite_set = alloc_set(dev, desc_pool, single_tex_dsl);
        let bright_set = alloc_set(dev, desc_pool, single_tex_dsl);
        let blur_sets = [alloc_set(dev, desc_pool, single_tex_dsl), alloc_set(dev, desc_pool, single_tex_dsl)];
        let comp_sets = [alloc_set(dev, desc_pool, comp_dsl), alloc_set(dev, desc_pool, comp_dsl)];
        let ui_sets = [
            alloc_set(dev, desc_pool, single_tex_dsl),
            alloc_set(dev, desc_pool, single_tex_dsl),
            alloc_set(dev, desc_pool, single_tex_dsl),
        ];

        // Frames in Flight
        let frames = [
            create_frame_sync(&ctx),
            create_frame_sync(&ctx),
        ];

        // Statische Descriptors befüllen
        for i in 0..MAX_FRAMES {
            write_img_desc(dev, terrain_sets[i], 0, atlas_tex.view, atlas_sampler);
            write_img_desc_layout(dev, terrain_sets[i], 1, shadow_img.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
            write_ubo_desc(dev, terrain_sets[i], 2, frames[i].ubo.buf, std::mem::size_of::<FrameUbo>() as u64);
            write_img_desc(dev, terrain_sets[i], 3, normal_tex.view, atlas_sampler);
            write_img_desc_layout(dev, terrain_sets[i], 4, shadow_img_far.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);

            write_img_desc(dev, water_sets[i], 0, atlas_tex.view, atlas_sampler);
            write_img_desc_layout(dev, water_sets[i], 1, shadow_img.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
            write_ubo_desc(dev, water_sets[i], 2, frames[i].ubo.buf, std::mem::size_of::<FrameUbo>() as u64);
            write_img_desc_layout(dev, water_sets[i], 5, shadow_img_far.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);

            write_img_desc_layout(dev, vol_sets[i], 1, shadow_img.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
            write_img_desc_layout(dev, vol_sets[i], 2, shadow_img_far.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
            write_ubo_desc(dev, vol_sets[i], 5, frames[i].ubo.buf, std::mem::size_of::<FrameUbo>() as u64);

            write_ubo_desc(dev, box_sets[i], 0, frames[i].ubo.buf, std::mem::size_of::<FrameUbo>() as u64);
            write_ubo_desc(dev, comp_sets[i], 4, frames[i].ubo.buf, std::mem::size_of::<FrameUbo>() as u64);
        }
        write_img_desc(dev, depth_set, 0, atlas_tex.view, atlas_sampler);
        write_img_desc(dev, sprite_set, 0, icon_tex.view, nearest_sampler);
        write_img_desc(dev, ui_sets[0], 0, font_tex.view, nearest_sampler);
        write_img_desc(dev, ui_sets[1], 0, icon_tex.view, nearest_sampler);
        write_img_desc(dev, ui_sets[2], 0, map_tex.view, nearest_sampler);
        update_offscreen_descs(dev, &offscreen, linear_sampler, nearest_sampler, water_sets, vol_sets, bright_set, blur_sets, comp_sets);

        // Pipelines erstellen
        let chunk_bindings = [vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<ChunkVert>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        }];
        let chunk_attrs = [
            vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R16G16B16A16_SINT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 1, binding: 0, format: vk::Format::R8G8_UINT, offset: 8 },
            vk::VertexInputAttributeDescription { location: 2, binding: 0, format: vk::Format::R8G8_UINT, offset: 10 },
            vk::VertexInputAttributeDescription { location: 3, binding: 0, format: vk::Format::R8G8B8A8_UINT, offset: 12 },
        ];

        let depth_pipe = build_pipeline(
            &ctx, shadow_rp, SPV_DEPTH_VS, SPV_DEPTH_FS,
            &[depth_dsl],
            Some((vk::ShaderStageFlags::VERTEX, std::mem::size_of::<DepthPC>() as u32)),
            &chunk_bindings, &chunk_attrs,
            vk::CullModeFlags::NONE, true, true, vk::CompareOp::LESS, false, true, false,
        );
        let terrain_op_pipe = build_pipeline(
            &ctx, hdr_rp, SPV_TERRAIN_VS, SPV_TERRAIN_FS,
            &[terrain_dsl],
            Some((vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, std::mem::size_of::<TerrainPC>() as u32)),
            &chunk_bindings, &chunk_attrs,
            vk::CullModeFlags::BACK, true, true, vk::CompareOp::LESS_OR_EQUAL, false, false, false,
        );
        let terrain_cut_pipe = build_pipeline(
            &ctx, hdr_rp, SPV_TERRAIN_VS, SPV_TERRAIN_FS,
            &[terrain_dsl],
            Some((vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, std::mem::size_of::<TerrainPC>() as u32)),
            &chunk_bindings, &chunk_attrs,
            vk::CullModeFlags::NONE, true, true, vk::CompareOp::LESS_OR_EQUAL, false, false, false,
        );
        let terrain_wat_pipe = build_pipeline(
            &ctx, hdr_water_rp, SPV_TERRAIN_VS, SPV_WATER_FS,
            &[water_dsl],
            Some((vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, std::mem::size_of::<TerrainPC>() as u32)),
            &chunk_bindings, &chunk_attrs,
            vk::CullModeFlags::NONE, true, false, vk::CompareOp::LESS_OR_EQUAL, false, false, false,
        );

        let lod_bindings = [vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<LodVert>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        }];
        let lod_attrs = [
            vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R32G32B32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 1, binding: 0, format: vk::Format::R8G8B8A8_UNORM, offset: 12 },
            vk::VertexInputAttributeDescription { location: 2, binding: 0, format: vk::Format::R8_UINT, offset: 16 },
            vk::VertexInputAttributeDescription { location: 3, binding: 0, format: vk::Format::R8_UINT, offset: 17 },
        ];
        let lod_pipe = build_pipeline(
            &ctx, hdr_rp, SPV_LOD_VS, SPV_LOD_FS,
            &[terrain_dsl], None,
            &lod_bindings, &lod_attrs,
            vk::CullModeFlags::NONE, true, true, vk::CompareOp::LESS_OR_EQUAL, true, false, false,
        );

        let sky_bindings = [vk::VertexInputBindingDescription { binding: 0, stride: 12, input_rate: vk::VertexInputRate::VERTEX }];
        let sky_attrs = [vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R32G32B32_SFLOAT, offset: 0 }];
        let sky_pipe = build_pipeline(
            &ctx, hdr_rp, SPV_SKY_VS, SPV_SKY_FS,
            &[box_dsl],
            Some((vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, std::mem::size_of::<SkyPC>() as u32)),
            &sky_bindings, &sky_attrs,
            vk::CullModeFlags::NONE, true, false, vk::CompareOp::LESS_OR_EQUAL, false, false, false,
        );

        let box_bindings = [
            vk::VertexInputBindingDescription { binding: 0, stride: 24, input_rate: vk::VertexInputRate::VERTEX },
            vk::VertexInputBindingDescription { binding: 1, stride: std::mem::size_of::<BoxInstance>() as u32, input_rate: vk::VertexInputRate::INSTANCE },
        ];
        let box_attrs = [
            vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R32G32B32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 1, binding: 0, format: vk::Format::R32G32B32_SFLOAT, offset: 12 },
            vk::VertexInputAttributeDescription { location: 2, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 3, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 16 },
            vk::VertexInputAttributeDescription { location: 4, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 32 },
            vk::VertexInputAttributeDescription { location: 5, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 48 },
            vk::VertexInputAttributeDescription { location: 6, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 64 },
            vk::VertexInputAttributeDescription { location: 7, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 80 },
        ];
        let box_op_pipe = build_pipeline(
            &ctx, hdr_rp, SPV_BOX_VS, SPV_BOX_FS,
            &[box_dsl], None,
            &box_bindings, &box_attrs,
            vk::CullModeFlags::BACK, true, true, vk::CompareOp::LESS_OR_EQUAL, false, false, false,
        );
        let box_tr_pipe = build_pipeline(
            &ctx, hdr_water_rp, SPV_BOX_VS, SPV_BOX_FS,
            &[box_dsl], None,
            &box_bindings, &box_attrs,
            vk::CullModeFlags::BACK, true, false, vk::CompareOp::LESS_OR_EQUAL, true, false, false,
        );

        let sp_bindings = [
            vk::VertexInputBindingDescription { binding: 0, stride: 8, input_rate: vk::VertexInputRate::VERTEX },
            vk::VertexInputBindingDescription { binding: 1, stride: std::mem::size_of::<SpriteInstance>() as u32, input_rate: vk::VertexInputRate::INSTANCE },
        ];
        let sp_attrs = [
            vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R32G32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 1, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 2, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 16 },
            vk::VertexInputAttributeDescription { location: 3, binding: 1, format: vk::Format::R32G32B32A32_SFLOAT, offset: 32 },
        ];
        let sprite_pipe = build_pipeline(
            &ctx, hdr_rp, SPV_SPRITE_VS, SPV_SPRITE_FS,
            &[single_tex_dsl],
            Some((vk::ShaderStageFlags::VERTEX, std::mem::size_of::<SpritePC>() as u32)),
            &sp_bindings, &sp_attrs,
            vk::CullModeFlags::NONE, true, false, vk::CompareOp::LESS_OR_EQUAL, true, false, false,
        );

        let vol_pipe = build_pipeline(
            &ctx, vol_rp, SPV_FS_QUAD_VS, SPV_VOLUMETRIC_FS,
            &[vol_dsl], None,
            &[], &[],
            vk::CullModeFlags::NONE, false, false, vk::CompareOp::ALWAYS, false, false, false,
        );
        let bright_pipe = build_pipeline(
            &ctx, bloom_rp, SPV_FS_QUAD_VS, SPV_BLOOM_BRIGHT_FS,
            &[single_tex_dsl],
            Some((vk::ShaderStageFlags::FRAGMENT, 4)),
            &[], &[],
            vk::CullModeFlags::NONE, false, false, vk::CompareOp::ALWAYS, false, false, false,
        );
        let blur_pipe = build_pipeline(
            &ctx, bloom_rp, SPV_FS_QUAD_VS, SPV_BLOOM_BLUR_FS,
            &[single_tex_dsl],
            Some((vk::ShaderStageFlags::FRAGMENT, 8)),
            &[], &[],
            vk::CullModeFlags::NONE, false, false, vk::CompareOp::ALWAYS, false, false, false,
        );
        let comp_pipe = build_pipeline(
            &ctx, present_rp, SPV_FS_QUAD_VS, SPV_COMPOSITE_FS,
            &[comp_dsl],
            Some((vk::ShaderStageFlags::FRAGMENT, 48)),
            &[], &[],
            vk::CullModeFlags::NONE, false, false, vk::CompareOp::ALWAYS, false, false, false,
        );

        let ui_bindings = [vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<UiVert>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        }];
        let ui_attrs = [
            vk::VertexInputAttributeDescription { location: 0, binding: 0, format: vk::Format::R32G32_SFLOAT, offset: 0 },
            vk::VertexInputAttributeDescription { location: 1, binding: 0, format: vk::Format::R32G32_SFLOAT, offset: 8 },
            vk::VertexInputAttributeDescription { location: 2, binding: 0, format: vk::Format::R8G8B8A8_UNORM, offset: 16 },
        ];
        let ui_pipe = build_pipeline(
            &ctx, present_rp, SPV_UI_VS, SPV_UI_FS,
            &[single_tex_dsl],
            Some((vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, std::mem::size_of::<UiPC>() as u32)),
            &ui_bindings, &ui_attrs,
            vk::CullModeFlags::NONE, false, false, vk::CompareOp::ALWAYS, true, false, true,
        );

        // Prozedurale Wolken-Zellen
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

        let vert_arena = GpuArena::new(&ctx, VERT_ARENA_SIZE, vk::BufferUsageFlags::VERTEX_BUFFER);
        let idx16_arena = GpuArena::new(&ctx, IDX16_ARENA_SIZE, vk::BufferUsageFlags::INDEX_BUFFER);
        let idx32_arena = GpuArena::new(&ctx, IDX32_ARENA_SIZE, vk::BufferUsageFlags::INDEX_BUFFER);

        let mut r = Self {
            ctx,
            swapchain,
            present_fbs,
            render_finished,
            swapchain_dirty: false,
            shadow_rp,
            hdr_rp,
            hdr_water_rp,
            vol_rp,
            bloom_rp,
            present_rp,
            atlas_tex,
            normal_tex,
            atlas_sampler,
            icon_tex,
            map_tex,
            font_tex,
            nearest_sampler,
            linear_sampler,
            shadow_img,
            shadow_fb,
            shadow_img_far,
            shadow_fb_far,
            sky_vbo,
            box_vbo,
            sprite_vbo,
            offscreen,
            desc_pool,
            terrain_dsl,
            water_dsl,
            vol_dsl,
            depth_dsl,
            box_dsl,
            single_tex_dsl,
            comp_dsl,
            terrain_sets,
            water_sets,
            vol_sets,
            box_sets,
            depth_set,
            sprite_set,
            bright_set,
            blur_sets,
            comp_sets,
            ui_sets,
            depth_pipe,
            sky_pipe,
            terrain_op_pipe,
            terrain_cut_pipe,
            terrain_wat_pipe,
            lod_pipe,
            box_op_pipe,
            box_tr_pipe,
            sprite_pipe,
            vol_pipe,
            bright_pipe,
            blur_pipe,
            comp_pipe,
            ui_pipe,
            frames,
            frame_idx: 0,
            frame_waited: false,
            epoch: 0,
            retire: Vec::new(),
            vert_arena,
            idx16_arena,
            idx32_arena,
            retire_allocs: Vec::new(),
            pending_copies: Vec::with_capacity(1024),
            lod_vbo: None,
            lod_ibo: None,
            lod_idx_count: 0,
            lod_opaque_idx_count: 0,
            lod_cells: 0,
            lod_enabled: true,
            sections: HashMap::with_capacity(1024),
            render_hole: None,
            spiral: Vec::new(),
            cloud_cells,
            time: 0.0,
            rd: 96.0,
            bloom_enabled: true,
            shadows_enabled: true,
            near_fade: false,
            dyn_scale: 1.0,
            ft_ema: 16.0,
            ft_n: 0,
            shadow_frame: 0,
            shadow_frame_far: 0,
            last_shadow_pos: None,
            last_shadow_pos_far: None,
            shadow_m: Mat4::IDENTITY,
            shadow_m_far: Mat4::IDENTITY,
            prev_vp: Mat4::IDENTITY,
            prev_cam_pos: Vec3::ZERO,
            vol_valid: false,
            vol_frame: 0,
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
            target_fbo_w: w,
            target_fbo_h: h,
        };
        r.rebuild_spiral(96.0);
        r
    }

    pub fn recreate_swapchain(&mut self, win_w: i32, win_h: i32) {
        if win_w <= 0 || win_h <= 0 {
            return;
        }
        unsafe {
            let _ = self.ctx.device.device_wait_idle();
            for &fb in &self.present_fbs {
                self.ctx.device.destroy_framebuffer(fb, None);
            }
            for &s in &self.render_finished {
                self.ctx.device.destroy_semaphore(s, None);
            }
            let old = self.swapchain.handle;
            for &v in &self.swapchain.views {
                self.ctx.device.destroy_image_view(v, None);
            }
            self.swapchain = self.ctx.create_swapchain(win_w as u32, win_h as u32, old);
            self.ctx.swapchain_loader.destroy_swapchain(old, None);
            self.present_fbs = create_present_framebuffers(&self.ctx.device, self.present_rp, &self.swapchain);
            self.render_finished = create_semaphores(&self.ctx.device, self.swapchain.images.len());
            self.swapchain_dirty = false;
        }
    }

    pub fn resize_fbo(&mut self, target_w: i32, target_h: i32) {
        self.target_fbo_w = target_w.max(1) as u32;
        self.target_fbo_h = target_h.max(1) as u32;
    }

    fn apply_fbo_resize_if_needed(&mut self) {
        if self.target_fbo_w == self.offscreen.w && self.target_fbo_h == self.offscreen.h {
            return;
        }
        unsafe {
            let _ = self.ctx.device.device_wait_idle();
            self.offscreen.destroy(&self.ctx.device);
            self.offscreen = create_offscreen(&self.ctx, self.hdr_rp, self.hdr_water_rp, self.vol_rp, self.bloom_rp, self.target_fbo_w, self.target_fbo_h);
            self.vol_valid = false;
            update_offscreen_descs(
                &self.ctx.device,
                &self.offscreen,
                self.linear_sampler,
                self.nearest_sampler,
                self.water_sets,
                self.vol_sets,
                self.bright_set,
                self.blur_sets,
                self.comp_sets,
            );
        }
    }

    pub fn rebuild_spiral(&mut self, rd: f32) {
        self.rd = rd;
        let rc = (rd / CS as f32).ceil() as i32 + 1;
        self.spiral.clear();
        for dz in -rc..=rc {
            for dx in -rc..=rc {
                let d2 = dx * dx + dz * dz;
                self.spiral.push((dx, dz, d2));
            }
        }
        self.spiral.sort_by_key(|a| a.2);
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
            ns = (self.dyn_scale - 0.05).max(0.75);
        } else if self.ft_ema < 14.5 && self.dyn_scale < 1.0 {
            ns = (self.dyn_scale + 0.05).min(1.0);
        }
        if (ns - self.dyn_scale).abs() > 0.001 {
            self.dyn_scale = ns;
            self.ft_n = 0;
        } else {
            self.ft_n = 30;
        }
    }

    pub fn upload_lod(&mut self, mesh: &LodMesh) {
        if let Some(old) = self.lod_vbo.take() {
            self.retire.push((self.epoch, old));
        }
        if let Some(old) = self.lod_ibo.take() {
            self.retire.push((self.epoch, old));
        }
        if mesh.indices.is_empty() || mesh.verts.is_empty() {
            self.lod_idx_count = 0;
            self.lod_opaque_idx_count = 0;
            self.lod_cells = 0;
            return;
        }
        let vbo = self.ctx.upload_device_buffer(as_bytes(&mesh.verts), vk::BufferUsageFlags::VERTEX_BUFFER);
        let ibo = self.ctx.upload_device_buffer(as_bytes(&mesh.indices), vk::BufferUsageFlags::INDEX_BUFFER);
        self.lod_vbo = Some(vbo);
        self.lod_ibo = Some(ibo);
        self.lod_idx_count = mesh.indices.len() as u32;
        self.lod_opaque_idx_count = mesh.opaque_idx_count.min(self.lod_idx_count);
        self.lod_cells = mesh.cell_count;
    }

    pub fn upload_map(&self, rgba: &[u8]) {
        unsafe {
            let _ = self.ctx.device.device_wait_idle();
        }
        self.ctx.write_image_2d(&self.map_tex, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, rgba);
    }

    fn ensure_frame_ready(&mut self) {
        if self.frame_waited {
            return;
        }
        let fi = self.frame_idx;
        let fence = self.frames[fi].fence;
        unsafe {
            self.ctx.device.wait_for_fences(&[fence], true, u64::MAX).unwrap();
        }
        let safe_epoch = self.epoch.saturating_sub(MAX_FRAMES as u64 - 1);
        let ctx_ref = &self.ctx;
        self.retire.retain(|(e, buf)| {
            if *e < safe_epoch {
                unsafe { buf.destroy(&ctx_ref.device); }
                false
            } else {
                true
            }
        });
        let va = &mut self.vert_arena;
        let i16a = &mut self.idx16_arena;
        let i32a = &mut self.idx32_arena;
        self.retire_allocs.retain(|(e, kind, alloc)| {
            if *e < safe_epoch {
                match kind {
                    ArenaKind::Vert => va.free(*alloc),
                    ArenaKind::Idx16 => i16a.free(*alloc),
                    ArenaKind::Idx32 => i32a.free(*alloc),
                }
                false
            } else {
                true
            }
        });
        self.frame_waited = true;
    }

    pub fn clear_sections(&mut self) {
        for (_, s) in self.sections.drain() {
            s.retire_into(&mut self.retire_allocs, self.epoch);
        }
        self.pending_copies.clear();
        self.frames[self.frame_idx].staging_cursor = 0;
    }

    fn stage_mesh(&mut self, data: &MeshData) -> Option<GpuMesh> {
        let v_bytes = data.verts.len() as u64 * std::mem::size_of::<ChunkVert>() as u64;
        let use_u16 = data.verts.len() <= 65535;
        let idx_kind = if use_u16 { ArenaKind::Idx16 } else { ArenaKind::Idx32 };
        let i_bytes = data.indices.len() as u64 * if use_u16 { 2 } else { 4 };
        let v_stg_off = (self.frames[self.frame_idx].staging_cursor + 15) & !15;
        let i_stg_off = (v_stg_off + v_bytes + 15) & !15;
        let end_stg = i_stg_off + i_bytes;
        if end_stg > STAGING_SIZE {
            return None;
        }
        let vert = self.vert_arena.alloc(v_bytes, std::mem::size_of::<ChunkVert>() as u64)?;
        let idx = match idx_kind {
            ArenaKind::Idx16 => self.idx16_arena.alloc(i_bytes, 4),
            ArenaKind::Idx32 => self.idx32_arena.alloc(i_bytes, 4),
            ArenaKind::Vert => None,
        };
        let Some(idx) = idx else {
            self.vert_arena.free(vert);
            return None;
        };

        let ptr = self.frames[self.frame_idx].staging_ptr;
        unsafe {
            std::ptr::copy_nonoverlapping(
                data.verts.as_ptr() as *const u8,
                ptr.add(v_stg_off as usize),
                v_bytes as usize,
            );
            if use_u16 {
                let dst = ptr.add(i_stg_off as usize) as *mut u16;
                for (k, &v) in data.indices.iter().enumerate() {
                    *dst.add(k) = v as u16;
                }
            } else {
                std::ptr::copy_nonoverlapping(
                    data.indices.as_ptr() as *const u8,
                    ptr.add(i_stg_off as usize),
                    i_bytes as usize,
                );
            }
        }
        self.frames[self.frame_idx].staging_cursor = end_stg;
        self.pending_copies.push(PendingCopy { kind: ArenaKind::Vert, src_offset: v_stg_off, dst_offset: vert.offset, size: v_bytes });
        self.pending_copies.push(PendingCopy { kind: idx_kind, src_offset: i_stg_off, dst_offset: idx.offset, size: i_bytes });

        Some(GpuMesh {
            vert,
            idx,
            idx_kind,
            first_vert: (vert.offset / std::mem::size_of::<ChunkVert>() as u64) as i32,
            first_idx: (idx.offset / if use_u16 { 2 } else { 4 }) as u32,
            idx_count: data.indices.len() as u32,
        })
    }

    pub fn upload_section(&mut self, key: (i32, i32, i32), mesh: &SectionMesh) -> bool {
        self.ensure_frame_ready();
        // Vorab prüfen, ob alle Teil-Meshes im Staging-Ring dieses Frames Platz finden
        let est = [&mesh.op, &mesh.cut, &mesh.wat]
            .into_iter()
            .flatten()
            .fold(0u64, |acc, d| {
                let vb = d.verts.len() as u64 * std::mem::size_of::<ChunkVert>() as u64;
                let ib = d.indices.len() as u64 * if d.verts.len() <= 65535 { 2 } else { 4 };
                acc + vb + ib + 32
            });
        if self.frames[self.frame_idx].staging_cursor + est > STAGING_SIZE {
            return false;
        }
        let op = match &mesh.op {
            Some(d) => match self.stage_mesh(d) { Some(m) => Some(m), None => return false },
            None => None,
        };
        let cut = match &mesh.cut {
            Some(d) => match self.stage_mesh(d) {
                Some(m) => Some(m),
                None => {
                    if let Some(m) = op { m.retire_into(&mut self.retire_allocs, self.epoch); }
                    return false;
                }
            },
            None => None,
        };
        let wat = match &mesh.wat {
            Some(d) => match self.stage_mesh(d) {
                Some(m) => Some(m),
                None => {
                    if let Some(m) = op { m.retire_into(&mut self.retire_allocs, self.epoch); }
                    if let Some(m) = cut { m.retire_into(&mut self.retire_allocs, self.epoch); }
                    return false;
                }
            },
            None => None,
        };
        if let Some(old) = self.sections.remove(&key) {
            old.retire_into(&mut self.retire_allocs, self.epoch);
        }
        self.sections.insert(key, GpuSection { cx: mesh.cx, cy: mesh.cy, cz: mesh.cz, op, cut, wat });
        true
    }

    pub fn gc_far_sections(&mut self, px: f32, pz: f32) {
        let pcx = (px / CS as f32).floor() as i32;
        let pcz = (pz / CS as f32).floor() as i32;
        let rc = (self.rd / CS as f32).ceil() as i32 + 3;
        let remove: Vec<(i32, i32, i32)> = self
            .sections
            .iter()
            .filter(|(_, s)| (s.cx - pcx).abs() > rc || (s.cz - pcz).abs() > rc)
            .map(|(k, _)| *k)
            .collect();
        for k in remove {
            if let Some(s) = self.sections.remove(&k) {
                s.retire_into(&mut self.retire_allocs, self.epoch);
            }
        }
    }

    pub fn hole_for(&self, px: f32, pz: f32) -> [i32; 4] {
        let pcx = (px / CS as f32).floor() as i32;
        let pcz = (pz / CS as f32).floor() as i32;
        let rc = (self.rd / CS as f32).ceil() as i32 + 1;
        [
            (pcx - rc) * CS as i32,
            (pcz - rc) * CS as i32,
            (pcx + rc + 1) * CS as i32,
            (pcz + rc + 1) * CS as i32,
        ]
    }

    pub fn hole_progress(&self, hole: [i32; 4]) -> f32 {
        let cs = CS as i32;
        let cx0 = hole[0].div_euclid(cs);
        let cz0 = hole[1].div_euclid(cs);
        let cx1 = hole[2].div_euclid(cs);
        let cz1 = hole[3].div_euclid(cs);
        let mut loaded = 0usize;
        let mut total = 0usize;
        for cz in cz0..cz1 {
            for cx in cx0..cx1 {
                for cy in 0..NCY as i32 {
                    total += 1;
                    if self.sections.contains_key(&sec_key(cx, cy, cz)) {
                        loaded += 1;
                    }
                }
            }
        }
        if total == 0 { 1.0 } else { loaded as f32 / total as f32 }
    }

    pub fn hole_ready(&self, hole: [i32; 4]) -> bool {
        let cs = CS as i32;
        let cx0 = hole[0].div_euclid(cs);
        let cz0 = hole[1].div_euclid(cs);
        let cx1 = hole[2].div_euclid(cs);
        let cz1 = hole[3].div_euclid(cs);
        for cz in cz0..cz1 {
            for cx in cx0..cx1 {
                for cy in 0..NCY as i32 {
                    if !self.sections.contains_key(&sec_key(cx, cy, cz)) {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub fn pending_near(&self, px: f32, pz: f32) -> f32 {
        let hole = self.hole_for(px, pz);
        if self.render_hole != Some(hole) {
            return 0.0;
        }
        self.hole_progress(hole)
    }

    pub fn set_time(&mut self, t: f32, weather_dark: f32) -> (f32, Vec3) {
        let ang = (t - 0.25) * std::f32::consts::TAU;
        let sd = Vec3::new(ang.cos(), ang.sin(), 0.35).normalize();
        let day = (sd.y * 3.0 + 0.25).clamp(0.0, 1.0);
        let dusk = if sd.y > -0.3 { (1.0 - sd.y.abs() * 4.0).clamp(0.0, 1.0) } else { 0.0 };
        let wd = 1.0 - weather_dark * 0.55;
        // Etwas düsterere, feuchte nordische Taiga-Lichtstimmung
        let mut zen = Vec3::new(0.015, 0.025, 0.065).lerp(Vec3::new(0.14, 0.30, 0.58), day);
        let mut hor = Vec3::new(0.04, 0.055, 0.11)
            .lerp(Vec3::new(0.52, 0.64, 0.74), day)
            .lerp(Vec3::new(0.95, 0.56, 0.32), dusk * 0.68);
        let grey = Vec3::new(0.34, 0.39, 0.44) * (0.2 + day * 0.8);
        zen = zen.lerp(grey, weather_dark * 0.8);
        hor = hor.lerp(grey, weather_dark * 0.8);
        let sk = Vec3::new(0.08, 0.10, 0.20)
            .lerp(Vec3::new(0.90, 0.90, 0.88), day)
            .lerp(Vec3::new(1.08, 0.72, 0.50), dusk * 0.52)
            * wd;
        self.zen = zen;
        self.hor = hor;
        self.sky_col = sk;
        self.amb_col = Vec3::new(0.04, 0.05, 0.075) * (1.0 + day * 1.15);
        self.sun_dir = sd;
        self.sun_col = Vec3::new(1.0, 0.86 - dusk * 0.28, 0.62 - dusk * 0.34) * (1.0 - weather_dark * 0.8);
        self.night = 1.0 - day;
        self.warm = dusk;
        self.shadow_strength = (sd.y * 4.0).clamp(0.0, 1.0) * (1.0 - weather_dark * 0.9);
        (day, sd)
    }

    pub fn push_clouds(&mut self, _cam_x: f32, _cam_z: f32) {
        // Alte Würfelwolken ersetzt durch echtes volumetrisches 3D-Raymarching in `shaders/sky.frag`.
    }

    pub fn push_outline(&mut self, x: i32, y: i32, z: i32, rgb: [f32; 3], alpha: f32) {
        let t = 0.025f32;
        let ox = x as f32;
        let oy = y as f32;
        let oz = z as f32;
        let edges: [(Vec3, Vec3); 12] = [
            (Vec3::new(ox + 0.5, oy, oz), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox + 0.5, oy + 1.0, oz), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox + 0.5, oy, oz + 1.0), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox + 0.5, oy + 1.0, oz + 1.0), Vec3::new(1.0 + t, t, t)),
            (Vec3::new(ox, oy + 0.5, oz), Vec3::new(t, 1.0 + t, t)),
            (Vec3::new(ox + 1.0, oy + 0.5, oz), Vec3::new(t, 1.0 + t, t)),
            (Vec3::new(ox, oy + 0.5, oz + 1.0), Vec3::new(t, 1.0 + t, t)),
            (Vec3::new(ox + 1.0, oy + 0.5, oz + 1.0), Vec3::new(t, 1.0 + t, t)),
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

    pub fn render_frame(&mut self, dt: f32, win_w: i32, win_h: i32, scene: &SceneParams, ui: &VkUi) {
        if win_w <= 0 || win_h <= 0 {
            self.box_opaque.clear();
            self.box_trans.clear();
            self.sprites.clear();
            return;
        }
        if self.swapchain_dirty || self.swapchain.extent.width == 0 || self.swapchain.extent.height == 0 {
            self.recreate_swapchain(win_w, win_h);
        }
        self.apply_fbo_resize_if_needed();

        self.ensure_frame_ready();
        let dev = &self.ctx.device;
        let fi = self.frame_idx;
        let fence = self.frames[fi].fence;
        let image_avail = self.frames[fi].image_avail;

        let img_res = unsafe {
            self.ctx
                .swapchain_loader
                .acquire_next_image(self.swapchain.handle, u64::MAX, image_avail, vk::Fence::null())
        };
        let img_idx = match img_res {
            Ok((i, suboptimal)) => {
                if suboptimal {
                    self.swapchain_dirty = true;
                }
                i as usize
            }
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                self.recreate_swapchain(win_w, win_h);
                self.box_opaque.clear();
                self.box_trans.clear();
                self.sprites.clear();
                return;
            }
            Err(e) => panic!("acquire_next_image fehlgeschlagen: {e:?}"),
        };

        unsafe {
            dev.reset_fences(&[fence]).unwrap();
        }

        self.time += dt;
        self.last_draw_calls = 0;
        self.last_drawn_sections = 0;

        // Dynamische Buffer ggf. vergrößern & befüllen
        let total_boxes = self.box_opaque.len() + self.box_trans.len();
        let box_bytes = (total_boxes * std::mem::size_of::<BoxInstance>()) as vk::DeviceSize;
        if box_bytes > self.frames[fi].box_buf.size {
            let new_sz = (box_bytes * 2).max(256 * 1024);
            let old = std::mem::replace(
                &mut self.frames[fi].box_buf,
                self.ctx.create_buffer(new_sz, vk::BufferUsageFlags::VERTEX_BUFFER, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT),
            );
            unsafe { dev.unmap_memory(old.mem); }
            self.retire.push((self.epoch, old));
            self.frames[fi].box_ptr = unsafe { dev.map_memory(self.frames[fi].box_buf.mem, 0, new_sz, vk::MemoryMapFlags::empty()).unwrap() as *mut u8 };
        }
        unsafe {
            let op_bytes = self.box_opaque.len() * std::mem::size_of::<BoxInstance>();
            if op_bytes > 0 {
                std::ptr::copy_nonoverlapping(self.box_opaque.as_ptr() as *const u8, self.frames[fi].box_ptr, op_bytes);
            }
            let tr_bytes = self.box_trans.len() * std::mem::size_of::<BoxInstance>();
            if tr_bytes > 0 {
                std::ptr::copy_nonoverlapping(self.box_trans.as_ptr() as *const u8, self.frames[fi].box_ptr.add(op_bytes), tr_bytes);
            }
        }

        let sp_bytes = self.sprites.len() * std::mem::size_of::<SpriteInstance>();
        if sp_bytes as vk::DeviceSize > self.frames[fi].sprite_buf.size {
            let new_sz = (sp_bytes as vk::DeviceSize * 2).max(64 * 1024);
            let old = std::mem::replace(
                &mut self.frames[fi].sprite_buf,
                self.ctx.create_buffer(new_sz, vk::BufferUsageFlags::VERTEX_BUFFER, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT),
            );
            unsafe { dev.unmap_memory(old.mem); }
            self.retire.push((self.epoch, old));
            self.frames[fi].sprite_ptr = unsafe { dev.map_memory(self.frames[fi].sprite_buf.mem, 0, new_sz, vk::MemoryMapFlags::empty()).unwrap() as *mut u8 };
        }
        if sp_bytes > 0 {
            unsafe {
                std::ptr::copy_nonoverlapping(self.sprites.as_ptr() as *const u8, self.frames[fi].sprite_ptr, sp_bytes);
            }
        }

        let ui_bytes = ui.verts.len() * std::mem::size_of::<UiVert>();
        if ui_bytes as vk::DeviceSize > self.frames[fi].ui_buf.size {
            let new_sz = (ui_bytes as vk::DeviceSize * 2).max(512 * 1024);
            let old = std::mem::replace(
                &mut self.frames[fi].ui_buf,
                self.ctx.create_buffer(new_sz, vk::BufferUsageFlags::VERTEX_BUFFER, vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT),
            );
            unsafe { dev.unmap_memory(old.mem); }
            self.retire.push((self.epoch, old));
            self.frames[fi].ui_ptr = unsafe { dev.map_memory(self.frames[fi].ui_buf.mem, 0, new_sz, vk::MemoryMapFlags::empty()).unwrap() as *mut u8 };
        }
        if ui_bytes > 0 {
            unsafe {
                std::ptr::copy_nonoverlapping(ui.verts.as_ptr() as *const u8, self.frames[fi].ui_ptr, ui_bytes);
            }
        }

        let fog_col = self.hor.lerp(self.zen, 0.18);
        let fog_far = if self.lod_enabled && self.lod_idx_count > 0 {
            LOD_FOG_FAR
        } else {
            self.rd * 0.92
        };
        let fl = 0.95 + (self.time * 9.1).sin() * 0.02 + (self.time * 23.7).sin() * 0.015 + (self.time * 4.3).sin() * 0.015;
        let torch = Vec3::new(1.3 * fl, 0.82 * fl, 0.45 * fl);

        // OpenGL-Projektionsmatrix (Z in [-1, 1]) in Vulkan-Clipspace (Z in [0, 1]) umrechnen
        let z_remap = Mat4::from_cols_array(&[
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 0.5, 0.0,
            0.0, 0.0, 0.5, 1.0,
        ]);
        let proj_vk = z_remap * scene.proj;
        let vp = proj_vk * scene.view;
        let vp_no_trans = proj_vk * Mat4::from_mat3(glam::Mat3::from_mat4(scene.view));
        let frustum = Frustum::from_vp(vp);

        let shadow_on = if scene.render_3d && self.shadows_enabled && self.sun_dir.y > 0.06 { self.shadow_strength } else { 0.0 };
        self.sun_info = SunInfo { x: self.sun_dir.x, y: self.sun_dir.y, z: self.sun_dir.z, on: shadow_on };
        let mut do_sh = false;
        let mut do_sh_far = false;
        let mut l_vp = Mat4::IDENTITY;
        let mut l_vp_far = Mat4::IDENTITY;
        if shadow_on > 0.01 {
            let moved = self.last_shadow_pos.map_or(true, |p| p.distance_squared(scene.cam_pos) > 9.0);
            do_sh = (self.shadow_frame % 4 == 0) || moved;
            self.shadow_frame = self.shadow_frame.wrapping_add(1);
            if do_sh {
                let sy = self.sun_dir.y.max(0.2);
                let lift = ((WY as f32 + 2.0 - scene.cam_pos.y) / sy + 4.0).min(160.0);
                let far = lift + 36.0 / sy;
                let l_proj = Mat4::orthographic_rh(-44.0, 44.0, -44.0, 44.0, 0.5, far);
                let mut l_pos = scene.cam_pos + self.sun_dir * lift;
                let l_view0 = Mat4::look_at_rh(l_pos, scene.cam_pos, Vec3::Y);
                let ts = 88.0 / SHADOW_SZ as f32;
                let p_l = l_view0.project_point3(scene.cam_pos);
                let dx = p_l.x - (p_l.x / ts).round() * ts;
                let dy = p_l.y - (p_l.y / ts).round() * ts;
                let inv_q = l_view0.inverse();
                let right = inv_q.x_axis.truncate();
                let up = inv_q.y_axis.truncate();
                l_pos += right * dx + up * dy;
                let l_view = Mat4::look_at_rh(l_pos, scene.cam_pos + right * dx + up * dy, Vec3::Y);
                l_vp = l_proj * l_view;
                let bias = Mat4::from_cols_array(&[
                    0.5, 0.0, 0.0, 0.0,
                    0.0, 0.5, 0.0, 0.0,
                    0.0, 0.0, 1.0, 0.0,
                    0.5, 0.5, 0.0, 1.0,
                ]);
                self.shadow_m = bias * l_vp;
                self.last_shadow_pos = Some(scene.cam_pos);
            }

            let moved_far = self.last_shadow_pos_far.map_or(true, |p| p.distance_squared(scene.cam_pos) > 576.0);
            do_sh_far = (self.shadow_frame_far % 16 == 0) || moved_far;
            self.shadow_frame_far = self.shadow_frame_far.wrapping_add(1);
            if do_sh_far {
                let sy = self.sun_dir.y.max(0.2);
                let lift = ((WY as f32 + 12.0 - scene.cam_pos.y) / sy + 18.0).min(280.0);
                let far = lift + 180.0 / sy;
                let l_proj = Mat4::orthographic_rh(-136.0, 136.0, -136.0, 136.0, 0.5, far);
                let mut l_pos = scene.cam_pos + self.sun_dir * lift;
                let l_view0 = Mat4::look_at_rh(l_pos, scene.cam_pos, Vec3::Y);
                let ts = 272.0 / SHADOW_FAR_SZ as f32;
                let p_l = l_view0.project_point3(scene.cam_pos);
                let dx = p_l.x - (p_l.x / ts).round() * ts;
                let dy = p_l.y - (p_l.y / ts).round() * ts;
                let inv_q = l_view0.inverse();
                let right = inv_q.x_axis.truncate();
                let up = inv_q.y_axis.truncate();
                l_pos += right * dx + up * dy;
                let l_view = Mat4::look_at_rh(l_pos, scene.cam_pos + right * dx + up * dy, Vec3::Y);
                l_vp_far = l_proj * l_view;
                let bias = Mat4::from_cols_array(&[
                    0.5, 0.0, 0.0, 0.0,
                    0.0, 0.5, 0.0, 0.0,
                    0.0, 0.0, 1.0, 0.0,
                    0.5, 0.5, 0.0, 1.0,
                ]);
                self.shadow_m_far = bias * l_vp_far;
                self.last_shadow_pos_far = Some(scene.cam_pos);
            }
        }

        let vol_valid_now = scene.render_3d
            && self.vol_valid
            && !scene.underwater
            && self.prev_cam_pos.distance_squared(scene.cam_pos) < 144.0;
        let vol_frame_f = (self.vol_frame % 64) as f32;

        // Frame UBO befüllen
        let ubo = FrameUbo {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            prev_view_proj: self.prev_vp.to_cols_array_2d(),
            shadow_m: self.shadow_m.to_cols_array_2d(),
            shadow_m_far: self.shadow_m_far.to_cols_array_2d(),
            cam_pos: [scene.cam_pos.x, scene.cam_pos.y, scene.cam_pos.z, 1.0],
            sky_col: [self.sky_col.x, self.sky_col.y, self.sky_col.z, 1.0],
            amb: [self.amb_col.x, self.amb_col.y, self.amb_col.z, 1.0],
            torch: [torch.x, torch.y, torch.z, 1.0],
            fog_col: [fog_col.x, fog_col.y, fog_col.z, 1.0],
            sun_dir: [self.sun_dir.x, self.sun_dir.y, self.sun_dir.z, 0.0],
            params0: [self.time, fog_far, if scene.underwater { 1.0 } else { 0.0 }, scene.lightning_flash],
            params1: [
                shadow_on,
                if self.near_fade { 1.0 } else { 0.0 },
                if vol_valid_now { 1.0 } else { 0.0 },
                vol_frame_f,
            ],
        };
        unsafe {
            std::ptr::copy_nonoverlapping(&ubo, self.frames[fi].ubo_ptr as *mut FrameUbo, 1);
        }

        let cmd = self.frames[fi].cmd;
        let box_buf = self.frames[fi].box_buf.buf;
        let sprite_buf = self.frames[fi].sprite_buf.buf;
        let ui_buf = self.frames[fi].ui_buf.buf;
        let fw = self.offscreen.w;
        let fh = self.offscreen.h;
        let bw = (fw / 2).max(1);
        let bh = (fh / 2).max(1);
        let sc_w = self.swapchain.extent.width;
        let sc_h = self.swapchain.extent.height;

        unsafe {
            dev.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty()).unwrap();
            let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            dev.begin_command_buffer(cmd, &begin).unwrap();

            // 0. Alle neuen Chunk-Meshes gebündelt aus dem Staging-Ring in die Mega-Arenas kopieren (Zero-Stall!)
            if !self.pending_copies.is_empty() {
                let stg = self.frames[fi].staging.buf;
                let mut v_copies = Vec::new();
                let mut i16_copies = Vec::new();
                let mut i32_copies = Vec::new();
                for c in self.pending_copies.drain(..) {
                    let r = vk::BufferCopy { src_offset: c.src_offset, dst_offset: c.dst_offset, size: c.size };
                    match c.kind {
                        ArenaKind::Vert => v_copies.push(r),
                        ArenaKind::Idx16 => i16_copies.push(r),
                        ArenaKind::Idx32 => i32_copies.push(r),
                    }
                }
                if !v_copies.is_empty() {
                    dev.cmd_copy_buffer(cmd, stg, self.vert_arena.buf.buf, &v_copies);
                }
                if !i16_copies.is_empty() {
                    dev.cmd_copy_buffer(cmd, stg, self.idx16_arena.buf.buf, &i16_copies);
                }
                if !i32_copies.is_empty() {
                    dev.cmd_copy_buffer(cmd, stg, self.idx32_arena.buf.buf, &i32_copies);
                }
                let barriers = [
                    vk::BufferMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::VERTEX_ATTRIBUTE_READ)
                        .buffer(self.vert_arena.buf.buf)
                        .size(vk::WHOLE_SIZE),
                    vk::BufferMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::INDEX_READ)
                        .buffer(self.idx16_arena.buf.buf)
                        .size(vk::WHOLE_SIZE),
                    vk::BufferMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::INDEX_READ)
                        .buffer(self.idx32_arena.buf.buf)
                        .size(vk::WHOLE_SIZE),
                ];
                dev.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::VERTEX_INPUT,
                    vk::DependencyFlags::empty(),
                    &[],
                    &barriers,
                    &[],
                );
                self.frames[fi].staging_cursor = 0;
            }

            // 1. Schattenkarten-Pass
            if do_sh {
                let clear_d = vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } };
                let rp_b = vk::RenderPassBeginInfo::default()
                    .render_pass(self.shadow_rp)
                    .framebuffer(self.shadow_fb)
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: SHADOW_SZ, height: SHADOW_SZ } })
                    .clear_values(std::slice::from_ref(&clear_d));
                dev.cmd_begin_render_pass(cmd, &rp_b, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, 0.0, SHADOW_SZ as f32, SHADOW_SZ as f32, SHADOW_SZ, SHADOW_SZ);
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.depth_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.depth_pipe.layout, 0, &[self.depth_set], &[]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.vert_arena.buf.buf], &[0]);
                let mut cur_u32: Option<bool> = None;

                let sh_frustum = Frustum::from_vp(l_vp);
                for s in self.sections.values() {
                    if s.op.is_none() && s.cut.is_none() { continue; }
                    if let Some(h) = self.render_hole {
                        let bx = s.cx * CS as i32;
                        let bz = s.cz * CS as i32;
                        if bx < h[0] || bz < h[1] || bx + CS as i32 > h[2] || bz + CS as i32 > h[3] { continue; }
                    }
                    let ox = (s.cx * CS as i32) as f32;
                    let oy = (s.cy * CS as i32) as f32;
                    let oz = (s.cz * CS as i32) as f32;
                    if !sh_frustum.intersects_aabb(Vec3::new(ox, oy, oz), Vec3::new(ox + CS as f32, oy + CS as f32, oz + CS as f32)) {
                        continue;
                    }
                    let pc = DepthPC { light_vp: l_vp.to_cols_array_2d(), origin: [ox, oy, oz, 0.0] };
                    dev.cmd_push_constants(cmd, self.depth_pipe.layout, vk::ShaderStageFlags::VERTEX, 0, as_bytes(std::slice::from_ref(&pc)));
                    if let Some(m) = &s.op {
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                    if let Some(m) = &s.cut {
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                }
                dev.cmd_end_render_pass(cmd);
            }

            // 1b. Schatten-Kaskade 1 (Fernbereich ±136 m für Tal- & Rückenschatten + God Rays!)
            if do_sh_far {
                let clear_d = vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } };
                let rp_b = vk::RenderPassBeginInfo::default()
                    .render_pass(self.shadow_rp)
                    .framebuffer(self.shadow_fb_far)
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: SHADOW_FAR_SZ, height: SHADOW_FAR_SZ } })
                    .clear_values(std::slice::from_ref(&clear_d));
                dev.cmd_begin_render_pass(cmd, &rp_b, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, 0.0, SHADOW_FAR_SZ as f32, SHADOW_FAR_SZ as f32, SHADOW_FAR_SZ, SHADOW_FAR_SZ);
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.depth_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.depth_pipe.layout, 0, &[self.depth_set], &[]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.vert_arena.buf.buf], &[0]);
                let mut cur_u32: Option<bool> = None;

                let sh_frustum = Frustum::from_vp(l_vp_far);
                for s in self.sections.values() {
                    if s.op.is_none() && s.cut.is_none() { continue; }
                    if let Some(h) = self.render_hole {
                        let bx = s.cx * CS as i32;
                        let bz = s.cz * CS as i32;
                        if bx < h[0] || bz < h[1] || bx + CS as i32 > h[2] || bz + CS as i32 > h[3] { continue; }
                    }
                    let ox = (s.cx * CS as i32) as f32;
                    let oy = (s.cy * CS as i32) as f32;
                    let oz = (s.cz * CS as i32) as f32;
                    if !sh_frustum.intersects_aabb(Vec3::new(ox, oy, oz), Vec3::new(ox + CS as f32, oy + CS as f32, oz + CS as f32)) {
                        continue;
                    }
                    let pc = DepthPC { light_vp: l_vp_far.to_cols_array_2d(), origin: [ox, oy, oz, 0.0] };
                    dev.cmd_push_constants(cmd, self.depth_pipe.layout, vk::ShaderStageFlags::VERTEX, 0, as_bytes(std::slice::from_ref(&pc)));
                    if let Some(m) = &s.op {
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                    if let Some(m) = &s.cut {
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                }
                dev.cmd_end_render_pass(cmd);
            }

            // 2. HDR Hauptszene (negativer Viewport für OpenGL-Y-Orientierung & CCW Winding!)
            let hdr_clears = [
                vk::ClearValue { color: vk::ClearColorValue { float32: [fog_col.x, fog_col.y, fog_col.z, 1.0] } },
                vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } },
            ];
            let rp_b = vk::RenderPassBeginInfo::default()
                .render_pass(self.hdr_rp)
                .framebuffer(self.offscreen.hdr_fb)
                .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: fw, height: fh } })
                .clear_values(&hdr_clears);
            dev.cmd_begin_render_pass(cmd, &rp_b, vk::SubpassContents::INLINE);
            set_vp_sc(dev, cmd, 0.0, fh as f32, fw as f32, -(fh as f32), fw, fh);

            if scene.render_3d {
                // 2a. Himmel
                let sky_pc = SkyPC {
                    vp_no_trans: vp_no_trans.to_cols_array_2d(),
                    zenith: [self.zen.x, self.zen.y, self.zen.z, self.night],
                    horizon: [self.hor.x, self.hor.y, self.hor.z, self.time],
                    sun_dir: [self.sun_dir.x, self.sun_dir.y, self.sun_dir.z, 0.0],
                    sun_col: [self.sun_col.x, self.sun_col.y, self.sun_col.z, 0.0],
                };
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.sky_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.sky_pipe.layout, 0, &[self.box_sets[fi]], &[]);
                dev.cmd_push_constants(
                    cmd,
                    self.sky_pipe.layout,
                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                    0,
                    as_bytes(std::slice::from_ref(&sky_pc)),
                );
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.sky_vbo.buf], &[0]);
                dev.cmd_draw(cmd, 36, 1, 0, 0);
                self.last_draw_calls += 1;

                // Sichtbare Chunks vorfiltern
                let mut visible: Vec<&GpuSection> = Vec::with_capacity(self.sections.len());
                for s in self.sections.values() {
                    if let Some(h) = self.render_hole {
                        let bx = s.cx * CS as i32;
                        let bz = s.cz * CS as i32;
                        if bx < h[0] || bz < h[1] || bx + CS as i32 > h[2] || bz + CS as i32 > h[3] { continue; }
                    }
                    let ox = (s.cx * CS as i32) as f32;
                    let oy = (s.cy * CS as i32) as f32;
                    let oz = (s.cz * CS as i32) as f32;
                    if frustum.intersects_aabb(Vec3::new(ox, oy, oz), Vec3::new(ox + CS as f32, oy + CS as f32, oz + CS as f32)) {
                        visible.push(s);
                    }
                }
                self.last_drawn_sections = visible.len();

                // 2b. Ferne LOD-Ringe: texturiertes Gelände + Baumimpostoren, danach Wasser.
                if self.lod_enabled && self.lod_idx_count > 0 {
                    if let (Some(lvbo), Some(libo)) = (&self.lod_vbo, &self.lod_ibo) {
                        dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.lod_pipe.pipeline);
                        dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.lod_pipe.layout, 0, &[self.terrain_sets[fi]], &[]);
                        dev.cmd_bind_vertex_buffers(cmd, 0, &[lvbo.buf], &[0]);
                        dev.cmd_bind_index_buffer(cmd, libo.buf, 0, vk::IndexType::UINT32);
                        if self.lod_opaque_idx_count > 0 {
                            dev.cmd_draw_indexed(cmd, self.lod_opaque_idx_count, 1, 0, 0, 0);
                            self.last_draw_calls += 1;
                        }
                        let water_idx = self.lod_idx_count - self.lod_opaque_idx_count;
                        if water_idx > 0 {
                            dev.cmd_draw_indexed(cmd, water_idx, 1, self.lod_opaque_idx_count, 0, 0);
                            self.last_draw_calls += 1;
                        }
                    }
                }

                // 2c. Terrain Opak (ein einziger Vertex/Index-Arena-Bind!)
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.terrain_op_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.terrain_op_pipe.layout, 0, &[self.terrain_sets[fi]], &[]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.vert_arena.buf.buf], &[0]);
                let mut cur_u32: Option<bool> = None;
                for s in &visible {
                    if let Some(m) = &s.op {
                        let pc = TerrainPC { origin: [(s.cx * CS as i32) as f32, (s.cy * CS as i32) as f32, (s.cz * CS as i32) as f32], is_water: 0 };
                        dev.cmd_push_constants(cmd, self.terrain_op_pipe.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(std::slice::from_ref(&pc)));
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                }

                // 2c. Terrain Cutout (Laub/Pflanzen, Double-Sided)
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.terrain_cut_pipe.pipeline);
                for s in &visible {
                    if let Some(m) = &s.cut {
                        let pc = TerrainPC { origin: [(s.cx * CS as i32) as f32, (s.cy * CS as i32) as f32, (s.cz * CS as i32) as f32], is_water: 0 };
                        dev.cmd_push_constants(cmd, self.terrain_cut_pipe.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(std::slice::from_ref(&pc)));
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                }

                // 2d. Opake Box-Instanzen
                if !self.box_opaque.is_empty() {
                    dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.box_op_pipe.pipeline);
                    dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.box_op_pipe.layout, 0, &[self.box_sets[fi]], &[]);
                    dev.cmd_bind_vertex_buffers(cmd, 0, &[self.box_vbo.buf, box_buf], &[0, 0]);
                    dev.cmd_draw(cmd, 36, self.box_opaque.len() as u32, 0, 0);
                    self.last_draw_calls += 1;
                }

                // 2e. Billboard Item-Drops
                if !self.sprites.is_empty() {
                    let inv_v = scene.view.inverse();
                    let right = inv_v.x_axis.truncate().normalize();
                    let up = inv_v.y_axis.truncate().normalize();
                    let sp_pc = SpritePC {
                        vp: vp.to_cols_array_2d(),
                        right: [right.x, right.y, right.z, 0.0],
                        up: [up.x, up.y, up.z, 0.0],
                    };
                    dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.sprite_pipe.pipeline);
                    dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.sprite_pipe.layout, 0, &[self.sprite_set], &[]);
                    dev.cmd_push_constants(cmd, self.sprite_pipe.layout, vk::ShaderStageFlags::VERTEX, 0, as_bytes(std::slice::from_ref(&sp_pc)));
                    dev.cmd_bind_vertex_buffers(cmd, 0, &[self.sprite_vbo.buf, sprite_buf], &[0, 0]);
                    dev.cmd_draw(cmd, 6, self.sprites.len() as u32, 0, 0);
                    self.last_draw_calls += 1;
                }

                // Ende Pass 2a (Opak) -> Hintergrund & Tiefe für echtes Brechungs-/Absorptions-Wasser kopieren!
                dev.cmd_end_render_pass(cmd);

                let extent3d = vk::Extent3D { width: fw, height: fh, depth: 1 };
                let col_region = vk::ImageCopy {
                    src_subresource: vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 },
                    src_offset: vk::Offset3D::default(),
                    dst_subresource: vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 },
                    dst_offset: vk::Offset3D::default(),
                    extent: extent3d,
                };
                let dep_region = vk::ImageCopy {
                    src_subresource: vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::DEPTH, mip_level: 0, base_array_layer: 0, layer_count: 1 },
                    src_offset: vk::Offset3D::default(),
                    dst_subresource: vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::DEPTH, mip_level: 0, base_array_layer: 0, layer_count: 1 },
                    dst_offset: vk::Offset3D::default(),
                    extent: extent3d,
                };
                vk_ctx::barrier_image(dev, cmd, self.offscreen.hdr_col.img, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.hdr_depth.img, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.water_bg_col.img, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.water_bg_depth.img, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
                dev.cmd_copy_image(cmd, self.offscreen.hdr_col.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, self.offscreen.water_bg_col.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[col_region]);
                dev.cmd_copy_image(cmd, self.offscreen.hdr_depth.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, self.offscreen.water_bg_depth.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[dep_region]);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.hdr_col.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.hdr_depth.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.water_bg_col.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.water_bg_depth.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);

                // Pass 2b: Realistisches Wasser + transparente Box-Instanzen
                let wp_b = vk::RenderPassBeginInfo::default()
                    .render_pass(self.hdr_water_rp)
                    .framebuffer(self.offscreen.hdr_water_fb)
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: fw, height: fh } });
                dev.cmd_begin_render_pass(cmd, &wp_b, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, fh as f32, fw as f32, -(fh as f32), fw, fh);

                // 2f. Wasser (Tiefenabsorption, Brechung, fBm-Normalen, Spiegelung, Uferschaum!)
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.terrain_wat_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.terrain_wat_pipe.layout, 0, &[self.water_sets[fi]], &[]);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[self.vert_arena.buf.buf], &[0]);
                let mut cur_u32_w: Option<bool> = None;
                for s in &visible {
                    if let Some(m) = &s.wat {
                        let pc = TerrainPC { origin: [(s.cx * CS as i32) as f32, (s.cy * CS as i32) as f32, (s.cz * CS as i32) as f32], is_water: 1 };
                        dev.cmd_push_constants(cmd, self.terrain_wat_pipe.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(std::slice::from_ref(&pc)));
                        bind_idx_if_needed(dev, cmd, m.idx_kind, &mut cur_u32_w, self.idx16_arena.buf.buf, self.idx32_arena.buf.buf);
                        dev.cmd_draw_indexed(cmd, m.idx_count, 1, m.first_idx, m.first_vert, 0);
                        self.last_draw_calls += 1;
                    }
                }

                // 2g. Transparente Box-Instanzen
                if !self.box_trans.is_empty() {
                    let tr_off = (self.box_opaque.len() * std::mem::size_of::<BoxInstance>()) as vk::DeviceSize;
                    dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.box_tr_pipe.pipeline);
                    dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.box_tr_pipe.layout, 0, &[self.box_sets[fi]], &[]);
                    dev.cmd_bind_vertex_buffers(cmd, 0, &[self.box_vbo.buf, box_buf], &[0, tr_off]);
                    dev.cmd_draw(cmd, 36, self.box_trans.len() as u32, 0, 0);
                    self.last_draw_calls += 1;
                }
            }
            dev.cmd_end_render_pass(cmd);

            // 2h. Half-Res 3D-Volumennebel-Pass mit Temporal Accumulation (TAA!)
            if scene.render_3d {
                let vrp = vk::RenderPassBeginInfo::default()
                    .render_pass(self.vol_rp)
                    .framebuffer(self.offscreen.vol_fb[fi])
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: bw, height: bh } });
                dev.cmd_begin_render_pass(cmd, &vrp, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, 0.0, bw as f32, bh as f32, bw, bh);
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.vol_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.vol_pipe.layout, 0, &[self.vol_sets[fi]], &[]);
                dev.cmd_draw(cmd, 3, 1, 0, 0);
                dev.cmd_end_render_pass(cmd);
                self.last_draw_calls += 1;

                // Aktuelle Tiefe für TAA-Reprojection im nächsten Frame sichern
                let dep_region = vk::ImageCopy {
                    src_subresource: vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::DEPTH, mip_level: 0, base_array_layer: 0, layer_count: 1 },
                    src_offset: vk::Offset3D::default(),
                    dst_subresource: vk::ImageSubresourceLayers { aspect_mask: vk::ImageAspectFlags::DEPTH, mip_level: 0, base_array_layer: 0, layer_count: 1 },
                    dst_offset: vk::Offset3D::default(),
                    extent: vk::Extent3D { width: fw, height: fh, depth: 1 },
                };
                vk_ctx::barrier_image(dev, cmd, self.offscreen.hdr_depth.img, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.vol_prev_depth.img, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
                dev.cmd_copy_image(cmd, self.offscreen.hdr_depth.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, self.offscreen.vol_prev_depth.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[dep_region]);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.hdr_depth.img, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
                vk_ctx::barrier_image(dev, cmd, self.offscreen.vol_prev_depth.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
            }

            // 3. Bloom (Half-Res Bright + 2× Separable Gaussian Blur)
            if scene.render_3d && self.bloom_enabled {
                let rp0 = vk::RenderPassBeginInfo::default()
                    .render_pass(self.bloom_rp)
                    .framebuffer(self.offscreen.bloom_fb[0])
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: bw, height: bh } });
                dev.cmd_begin_render_pass(cmd, &rp0, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, 0.0, bw as f32, bh as f32, bw, bh);
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.bright_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.bright_pipe.layout, 0, &[self.bright_set], &[]);
                let thresh = 0.92f32;
                dev.cmd_push_constants(cmd, self.bright_pipe.layout, vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(std::slice::from_ref(&thresh)));
                dev.cmd_draw(cmd, 3, 1, 0, 0);
                dev.cmd_end_render_pass(cmd);

                let rp1 = vk::RenderPassBeginInfo::default()
                    .render_pass(self.bloom_rp)
                    .framebuffer(self.offscreen.bloom_fb[1])
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: bw, height: bh } });
                dev.cmd_begin_render_pass(cmd, &rp1, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, 0.0, bw as f32, bh as f32, bw, bh);
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.blur_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.blur_pipe.layout, 0, &[self.blur_sets[0]], &[]);
                let dir_h = [1.0f32 / bw as f32, 0.0f32];
                dev.cmd_push_constants(cmd, self.blur_pipe.layout, vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(&dir_h));
                dev.cmd_draw(cmd, 3, 1, 0, 0);
                dev.cmd_end_render_pass(cmd);

                let rp2 = vk::RenderPassBeginInfo::default()
                    .render_pass(self.bloom_rp)
                    .framebuffer(self.offscreen.bloom_fb[0])
                    .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: bw, height: bh } });
                dev.cmd_begin_render_pass(cmd, &rp2, vk::SubpassContents::INLINE);
                set_vp_sc(dev, cmd, 0.0, 0.0, bw as f32, bh as f32, bw, bh);
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.blur_pipe.pipeline);
                dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.blur_pipe.layout, 0, &[self.blur_sets[1]], &[]);
                let dir_v = [0.0f32, 1.0f32 / bh as f32];
                dev.cmd_push_constants(cmd, self.blur_pipe.layout, vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(&dir_v));
                dev.cmd_draw(cmd, 3, 1, 0, 0);
                dev.cmd_end_render_pass(cmd);
                self.last_draw_calls += 3;
            }

            // 4. Present-Pass: Finale Komposition (ACES Filmic + sRGB) -> 2D-Pixel-UI
            let pr_b = vk::RenderPassBeginInfo::default()
                .render_pass(self.present_rp)
                .framebuffer(self.present_fbs[img_idx])
                .render_area(vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: sc_w, height: sc_h } });
            dev.cmd_begin_render_pass(cmd, &pr_b, vk::SubpassContents::INLINE);
            set_vp_sc(dev, cmd, 0.0, 0.0, sc_w as f32, sc_h as f32, sc_w, sc_h);

            // Sonne auf Bildschirmkoordinaten projizieren für tiefen-maskierte God Rays
            let sun_p = vp_no_trans * (self.sun_dir * 100.0).extend(1.0);
            let sun_sx = if sun_p.w > 0.001 { (sun_p.x / sun_p.w) * 0.5 + 0.5 } else { 0.5 };
            let sun_sy = if sun_p.w > 0.001 { 0.5 - (sun_p.y / sun_p.w) * 0.5 } else { 0.5 };
            let cam_fwd = -scene.view.inverse().z_axis.truncate().normalize();
            let sun_dot = cam_fwd.dot(self.sun_dir).clamp(0.0, 1.0);
            let sun_elev = ((self.sun_dir.y + 0.04) * 3.8).clamp(0.0, 1.0);
            let sun_on_screen = if sun_p.w > 0.001 {
                let ex = (1.0 - (sun_sx - 0.5).abs() * 0.72).clamp(0.0, 1.0);
                let ey = (1.0 - (sun_sy - 0.5).abs() * 0.72).clamp(0.0, 1.0);
                ex * ey
            } else {
                0.0
            };
            let sun_vis_fac = (self.sun_col.x * 0.9).clamp(0.0, 1.0);
            let ray_strength = if scene.render_3d && !scene.underwater && self.sun_dir.y > -0.04 {
                sun_dot.powf(1.5) * sun_elev * sun_on_screen * sun_vis_fac * 0.95
            } else {
                0.0
            };
            let comp_pc: [[f32; 4]; 3] = [
                [
                    if scene.render_3d && self.bloom_enabled { 0.52f32 } else { 0.0 },
                    0.34f32,
                    self.warm,
                    scene.hurt_flash,
                ],
                [sun_sx, sun_sy, ray_strength, self.time],
                [self.sun_col.x, self.sun_col.y, self.sun_col.z, if scene.underwater { 1.0 } else { 0.0 }],
            ];
            dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.comp_pipe.pipeline);
            dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.comp_pipe.layout, 0, &[self.comp_sets[fi]], &[]);
            dev.cmd_push_constants(cmd, self.comp_pipe.layout, vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(&comp_pc));
            dev.cmd_draw(cmd, 3, 1, 0, 0);
            self.last_draw_calls += 1;

            if !ui.verts.is_empty() {
                dev.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_pipe.pipeline);
                dev.cmd_bind_vertex_buffers(cmd, 0, &[ui_buf], &[0]);
                let sx = sc_w as f32 / ui.vw;
                let sy = sc_h as f32 / ui.vh;
                for b in &ui.batches {
                    let scissor = if let Some((cx, cy, cw, ch)) = b.clip {
                        let lx = (cx as f32 * sx).round().max(0.0) as i32;
                        let ly = (cy as f32 * sy).round().max(0.0) as i32;
                        let lw = (cw as f32 * sx).round().max(0.0) as u32;
                        let lh = (ch as f32 * sy).round().max(0.0) as u32;
                        vk::Rect2D {
                            offset: vk::Offset2D { x: lx, y: ly },
                            extent: vk::Extent2D {
                                width: lw.min(sc_w.saturating_sub(lx as u32)),
                                height: lh.min(sc_h.saturating_sub(ly as u32)),
                            },
                        }
                    } else {
                        vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: sc_w, height: sc_h } }
                    };
                    dev.cmd_set_scissor(cmd, 0, &[scissor]);
                    let (ds, use_tex) = match b.tex {
                        None => (self.ui_sets[0], 0),
                        Some(UiTex::Font) => (self.ui_sets[0], 1),
                        Some(UiTex::Icon) => (self.ui_sets[1], 1),
                        Some(UiTex::Map) => (self.ui_sets[2], 1),
                    };
                    dev.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.ui_pipe.layout, 0, &[ds], &[]);
                    let pc = UiPC { size: [ui.vw, ui.vh], use_tex, _pad: 0 };
                    dev.cmd_push_constants(cmd, self.ui_pipe.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, as_bytes(std::slice::from_ref(&pc)));
                    dev.cmd_draw(cmd, b.count, 1, b.start, 0);
                }
            }
            dev.cmd_end_render_pass(cmd);
            dev.end_command_buffer(cmd).unwrap();

            let wait_sems = [image_avail];
            let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let sig_sems = [self.render_finished[img_idx]];
            let sub = vk::SubmitInfo::default()
                .wait_semaphores(&wait_sems)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(std::slice::from_ref(&cmd))
                .signal_semaphores(&sig_sems);
            dev.queue_submit(self.ctx.queue, &[sub], fence).unwrap();

            let img_u32 = img_idx as u32;
            let pres = vk::PresentInfoKHR::default()
                .wait_semaphores(&sig_sems)
                .swapchains(std::slice::from_ref(&self.swapchain.handle))
                .image_indices(std::slice::from_ref(&img_u32));
            match self.ctx.swapchain_loader.queue_present(self.ctx.queue, &pres) {
                Ok(suboptimal) => {
                    if suboptimal {
                        self.swapchain_dirty = true;
                    }
                }
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.swapchain_dirty = true;
                }
                Err(e) => panic!("queue_present fehlgeschlagen: {e:?}"),
            }
        }

        self.box_opaque.clear();
        self.box_trans.clear();
        self.sprites.clear();
        self.prev_vp = vp;
        self.prev_cam_pos = scene.cam_pos;
        self.vol_valid = scene.render_3d && !scene.underwater;
        self.vol_frame = self.vol_frame.wrapping_add(1);
        self.frame_idx = (self.frame_idx + 1) % MAX_FRAMES;
        self.frame_waited = false;
        self.epoch = self.epoch.wrapping_add(1);
    }
}

impl Drop for VkRenderer {
    fn drop(&mut self) {
        unsafe {
            let dev = &self.ctx.device;
            let _ = dev.device_wait_idle();
            self.sections.clear();
            self.retire_allocs.clear();
            self.vert_arena.reset();
            self.idx16_arena.reset();
            self.idx32_arena.reset();
            self.vert_arena.destroy(dev);
            self.idx16_arena.destroy(dev);
            self.idx32_arena.destroy(dev);
            for (_, b) in self.retire.drain(..) {
                b.destroy(dev);
            }
            if let Some(b) = self.lod_vbo.take() { b.destroy(dev); }
            if let Some(b) = self.lod_ibo.take() { b.destroy(dev); }
            for f in &self.frames {
                dev.unmap_memory(f.ubo.mem);
                dev.unmap_memory(f.box_buf.mem);
                dev.unmap_memory(f.sprite_buf.mem);
                dev.unmap_memory(f.ui_buf.mem);
                dev.unmap_memory(f.staging.mem);
                f.ubo.destroy(dev);
                f.box_buf.destroy(dev);
                f.sprite_buf.destroy(dev);
                f.ui_buf.destroy(dev);
                f.staging.destroy(dev);
                dev.destroy_semaphore(f.image_avail, None);
                dev.destroy_fence(f.fence, None);
            }
            for &s in &self.render_finished {
                dev.destroy_semaphore(s, None);
            }
            for &fb in &self.present_fbs {
                dev.destroy_framebuffer(fb, None);
            }
            self.swapchain.destroy(&self.ctx);
            self.offscreen.destroy(dev);
            dev.destroy_framebuffer(self.shadow_fb, None);
            self.shadow_img.destroy(dev);
            dev.destroy_framebuffer(self.shadow_fb_far, None);
            self.shadow_img_far.destroy(dev);
            self.atlas_tex.destroy(dev);
            self.normal_tex.destroy(dev);
            self.icon_tex.destroy(dev);
            self.map_tex.destroy(dev);
            self.font_tex.destroy(dev);
            dev.destroy_sampler(self.atlas_sampler, None);
            dev.destroy_sampler(self.nearest_sampler, None);
            dev.destroy_sampler(self.linear_sampler, None);
            self.sky_vbo.destroy(dev);
            self.box_vbo.destroy(dev);
            self.sprite_vbo.destroy(dev);
            self.depth_pipe.destroy(dev);
            self.sky_pipe.destroy(dev);
            self.terrain_op_pipe.destroy(dev);
            self.terrain_cut_pipe.destroy(dev);
            self.terrain_wat_pipe.destroy(dev);
            self.lod_pipe.destroy(dev);
            self.box_op_pipe.destroy(dev);
            self.box_tr_pipe.destroy(dev);
            self.sprite_pipe.destroy(dev);
            self.vol_pipe.destroy(dev);
            self.bright_pipe.destroy(dev);
            self.blur_pipe.destroy(dev);
            self.comp_pipe.destroy(dev);
            self.ui_pipe.destroy(dev);
            dev.destroy_descriptor_pool(self.desc_pool, None);
            dev.destroy_descriptor_set_layout(self.terrain_dsl, None);
            dev.destroy_descriptor_set_layout(self.water_dsl, None);
            dev.destroy_descriptor_set_layout(self.vol_dsl, None);
            dev.destroy_descriptor_set_layout(self.depth_dsl, None);
            dev.destroy_descriptor_set_layout(self.box_dsl, None);
            dev.destroy_descriptor_set_layout(self.single_tex_dsl, None);
            dev.destroy_descriptor_set_layout(self.comp_dsl, None);
            dev.destroy_render_pass(self.shadow_rp, None);
            dev.destroy_render_pass(self.hdr_rp, None);
            dev.destroy_render_pass(self.hdr_water_rp, None);
            dev.destroy_render_pass(self.vol_rp, None);
            dev.destroy_render_pass(self.bloom_rp, None);
            dev.destroy_render_pass(self.present_rp, None);
        }
    }
}

#[inline]
unsafe fn bind_idx_if_needed(
    dev: &ash::Device,
    cmd: vk::CommandBuffer,
    kind: ArenaKind,
    cur_u32: &mut Option<bool>,
    idx16_buf: vk::Buffer,
    idx32_buf: vk::Buffer,
) {
    let want_u32 = matches!(kind, ArenaKind::Idx32);
    if *cur_u32 != Some(want_u32) {
        if want_u32 {
            dev.cmd_bind_index_buffer(cmd, idx32_buf, 0, vk::IndexType::UINT32);
        } else {
            dev.cmd_bind_index_buffer(cmd, idx16_buf, 0, vk::IndexType::UINT16);
        }
        *cur_u32 = Some(want_u32);
    }
}

#[inline]
fn as_bytes<T>(s: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(s.as_ptr() as *const u8, std::mem::size_of_val(s)) }
}

unsafe fn set_vp_sc(dev: &ash::Device, cmd: vk::CommandBuffer, x: f32, y: f32, w: f32, h: f32, sc_w: u32, sc_h: u32) {
    let vp = vk::Viewport { x, y, width: w, height: h, min_depth: 0.0, max_depth: 1.0 };
    let sc = vk::Rect2D { offset: vk::Offset2D { x: 0, y: 0 }, extent: vk::Extent2D { width: sc_w, height: sc_h } };
    dev.cmd_set_viewport(cmd, 0, &[vp]);
    dev.cmd_set_scissor(cmd, 0, &[sc]);
}

fn create_frame_sync(ctx: &VkContext) -> FrameSync {
    let dev = &ctx.device;
    let host_props = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
    let cmd = unsafe {
        let info = vk::CommandBufferAllocateInfo::default()
            .command_pool(ctx.cmd_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        dev.allocate_command_buffers(&info).unwrap()[0]
    };
    let fence = unsafe {
        let info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        dev.create_fence(&info, None).unwrap()
    };
    let image_avail = unsafe { dev.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).unwrap() };
    let ubo = ctx.create_buffer(std::mem::size_of::<FrameUbo>() as u64, vk::BufferUsageFlags::UNIFORM_BUFFER, host_props);
    let box_buf = ctx.create_buffer(256 * 1024, vk::BufferUsageFlags::VERTEX_BUFFER, host_props);
    let sprite_buf = ctx.create_buffer(64 * 1024, vk::BufferUsageFlags::VERTEX_BUFFER, host_props);
    let ui_buf = ctx.create_buffer(512 * 1024, vk::BufferUsageFlags::VERTEX_BUFFER, host_props);
    let staging = ctx.create_buffer(STAGING_SIZE, vk::BufferUsageFlags::TRANSFER_SRC, host_props);
    unsafe {
        let ubo_ptr = dev.map_memory(ubo.mem, 0, ubo.size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
        let box_ptr = dev.map_memory(box_buf.mem, 0, box_buf.size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
        let sprite_ptr = dev.map_memory(sprite_buf.mem, 0, sprite_buf.size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
        let ui_ptr = dev.map_memory(ui_buf.mem, 0, ui_buf.size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
        let staging_ptr = dev.map_memory(staging.mem, 0, staging.size, vk::MemoryMapFlags::empty()).unwrap() as *mut u8;
        FrameSync { cmd, fence, image_avail, ubo, ubo_ptr, box_buf, box_ptr, sprite_buf, sprite_ptr, ui_buf, ui_ptr, staging, staging_ptr, staging_cursor: 0 }
    }
}

fn create_semaphores(dev: &ash::Device, count: usize) -> Vec<vk::Semaphore> {
    (0..count)
        .map(|_| unsafe { dev.create_semaphore(&vk::SemaphoreCreateInfo::default(), None).unwrap() })
        .collect()
}

fn create_present_framebuffers(dev: &ash::Device, rp: vk::RenderPass, sc: &Swapchain) -> Vec<vk::Framebuffer> {
    sc.views
        .iter()
        .map(|&v| unsafe {
            let info = vk::FramebufferCreateInfo::default()
                .render_pass(rp)
                .attachments(std::slice::from_ref(&v))
                .width(sc.extent.width)
                .height(sc.extent.height)
                .layers(1);
            dev.create_framebuffer(&info, None).unwrap()
        })
        .collect()
}

fn create_offscreen(
    ctx: &VkContext,
    hdr_rp: vk::RenderPass,
    hdr_water_rp: vk::RenderPass,
    vol_rp: vk::RenderPass,
    bloom_rp: vk::RenderPass,
    w: u32,
    h: u32,
) -> OffscreenSet {
    let w = w.max(1);
    let h = h.max(1);
    let bw = (w / 2).max(1);
    let bh = (h / 2).max(1);
    let hdr_col = ctx.create_image(
        w, h, 1, 1, vk::Format::R16G16B16A16_SFLOAT,
        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC,
        vk::ImageAspectFlags::COLOR, vk::ImageViewType::TYPE_2D,
    );
    let hdr_depth = ctx.create_image(
        w, h, 1, 1, ctx.depth_format,
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC,
        vk::ImageAspectFlags::DEPTH, vk::ImageViewType::TYPE_2D,
    );
    let water_bg_col = ctx.create_image(
        w, h, 1, 1, vk::Format::R16G16B16A16_SFLOAT,
        vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
        vk::ImageAspectFlags::COLOR, vk::ImageViewType::TYPE_2D,
    );
    let water_bg_depth = ctx.create_image(
        w, h, 1, 1, ctx.depth_format,
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
        vk::ImageAspectFlags::DEPTH, vk::ImageViewType::TYPE_2D,
    );
    let vol_prev_depth = ctx.create_image(
        w, h, 1, 1, ctx.depth_format,
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
        vk::ImageAspectFlags::DEPTH, vk::ImageViewType::TYPE_2D,
    );
    let hdr_fb = unsafe {
        let atts = [hdr_col.view, hdr_depth.view];
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(hdr_rp)
            .attachments(&atts)
            .width(w).height(h).layers(1);
        ctx.device.create_framebuffer(&info, None).unwrap()
    };
    let hdr_water_fb = unsafe {
        let atts = [hdr_col.view, hdr_depth.view];
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(hdr_water_rp)
            .attachments(&atts)
            .width(w).height(h).layers(1);
        ctx.device.create_framebuffer(&info, None).unwrap()
    };
    let vol_img = [
        ctx.create_image(
            bw, bh, 1, 1, vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR, vk::ImageViewType::TYPE_2D,
        ),
        ctx.create_image(
            bw, bh, 1, 1, vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR, vk::ImageViewType::TYPE_2D,
        ),
    ];
    let vol_fb = [0, 1].map(|i| unsafe {
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(vol_rp)
            .attachments(std::slice::from_ref(&vol_img[i].view))
            .width(bw).height(bh).layers(1);
        ctx.device.create_framebuffer(&info, None).unwrap()
    });
    let bloom_img = [
        ctx.create_image(
            bw, bh, 1, 1, vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR, vk::ImageViewType::TYPE_2D,
        ),
        ctx.create_image(
            bw, bh, 1, 1, vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR, vk::ImageViewType::TYPE_2D,
        ),
    ];
    let bloom_fb = [0, 1].map(|i| unsafe {
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(bloom_rp)
            .attachments(std::slice::from_ref(&bloom_img[i].view))
            .width(bw).height(bh).layers(1);
        ctx.device.create_framebuffer(&info, None).unwrap()
    });
    // Initiale Layouts setzen, damit auch im ersten Frame kein UNDEFINED gesampelt wird
    ctx.immediate_submit(|dev, cmd| unsafe {
        vk_ctx::barrier_image(dev, cmd, hdr_col.img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
        vk_ctx::barrier_image(dev, cmd, water_bg_col.img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
        vk_ctx::barrier_image(dev, cmd, hdr_depth.img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
        vk_ctx::barrier_image(dev, cmd, water_bg_depth.img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
        vk_ctx::barrier_image(dev, cmd, vol_prev_depth.img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::DEPTH, 0, 1, 0, 1);
        for i in 0..2 {
            vk_ctx::barrier_image(dev, cmd, vol_img[i].img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
            vk_ctx::barrier_image(dev, cmd, bloom_img[i].img, vk::ImageLayout::UNDEFINED, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::ImageAspectFlags::COLOR, 0, 1, 0, 1);
        }
    });
    OffscreenSet { hdr_col, hdr_depth, hdr_fb, hdr_water_fb, water_bg_col, water_bg_depth, vol_img, vol_fb, vol_prev_depth, bloom_img, bloom_fb, w, h }
}

fn update_offscreen_descs(
    dev: &ash::Device,
    off: &OffscreenSet,
    linear_sampler: vk::Sampler,
    nearest_sampler: vk::Sampler,
    water_sets: [vk::DescriptorSet; MAX_FRAMES],
    vol_sets: [vk::DescriptorSet; MAX_FRAMES],
    bright_set: vk::DescriptorSet,
    blur_sets: [vk::DescriptorSet; 2],
    comp_sets: [vk::DescriptorSet; MAX_FRAMES],
) {
    write_img_desc(dev, bright_set, 0, off.hdr_col.view, linear_sampler);
    write_img_desc(dev, blur_sets[0], 0, off.bloom_img[0].view, linear_sampler);
    write_img_desc(dev, blur_sets[1], 0, off.bloom_img[1].view, linear_sampler);
    for i in 0..MAX_FRAMES {
        write_img_desc(dev, water_sets[i], 3, off.water_bg_col.view, linear_sampler);
        write_img_desc_layout(dev, water_sets[i], 4, off.water_bg_depth.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);

        write_img_desc_layout(dev, vol_sets[i], 0, off.hdr_depth.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
        write_img_desc(dev, vol_sets[i], 3, off.vol_img[1 - i].view, linear_sampler);
        write_img_desc_layout(dev, vol_sets[i], 4, off.vol_prev_depth.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);

        write_img_desc(dev, comp_sets[i], 0, off.hdr_col.view, linear_sampler);
        write_img_desc(dev, comp_sets[i], 1, off.bloom_img[0].view, linear_sampler);
        write_img_desc_layout(dev, comp_sets[i], 2, off.hdr_depth.view, nearest_sampler, vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
        write_img_desc(dev, comp_sets[i], 3, off.vol_img[i].view, linear_sampler);
    }
}

fn create_hdr_water_render_pass(dev: &ash::Device, depth_fmt: vk::Format) -> vk::RenderPass {
    let atts = [
        vk::AttachmentDescription::default()
            .format(vk::Format::R16G16B16A16_SFLOAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(depth_fmt)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL),
    ];
    let cref = vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL };
    let dref = vk::AttachmentReference { attachment: 1, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let sub = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(std::slice::from_ref(&cref))
        .depth_stencil_attachment(&dref);
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::TRANSFER | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::TRANSFER_READ | vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE | vk::AccessFlags::SHADER_READ),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&atts)
        .subpasses(std::slice::from_ref(&sub))
        .dependencies(&deps);
    unsafe { dev.create_render_pass(&info, None).unwrap() }
}

fn create_depth_render_pass(dev: &ash::Device, depth_fmt: vk::Format) -> vk::RenderPass {
    let att = vk::AttachmentDescription::default()
        .format(depth_fmt)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
    let dref = vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let sub = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&dref);
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(std::slice::from_ref(&att))
        .subpasses(std::slice::from_ref(&sub))
        .dependencies(&deps);
    unsafe { dev.create_render_pass(&info, None).unwrap() }
}

fn create_hdr_render_pass(dev: &ash::Device, depth_fmt: vk::Format) -> vk::RenderPass {
    let atts = [
        vk::AttachmentDescription::default()
            .format(vk::Format::R16G16B16A16_SFLOAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(depth_fmt)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL),
    ];
    let cref = vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL };
    let dref = vk::AttachmentReference { attachment: 1, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    let sub = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(std::slice::from_ref(&cref))
        .depth_stencil_attachment(&dref);
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .src_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&atts)
        .subpasses(std::slice::from_ref(&sub))
        .dependencies(&deps);
    unsafe { dev.create_render_pass(&info, None).unwrap() }
}

fn create_color_render_pass(
    dev: &ash::Device,
    fmt: vk::Format,
    final_layout: vk::ImageLayout,
    load_op: vk::AttachmentLoadOp,
) -> vk::RenderPass {
    let att = vk::AttachmentDescription::default()
        .format(fmt)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(load_op)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(final_layout);
    let cref = vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL };
    let sub = vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(std::slice::from_ref(&cref));
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(std::slice::from_ref(&att))
        .subpasses(std::slice::from_ref(&sub))
        .dependencies(&deps);
    unsafe { dev.create_render_pass(&info, None).unwrap() }
}

fn create_dsl(dev: &ash::Device, bindings: &[(u32, vk::DescriptorType, vk::ShaderStageFlags)]) -> vk::DescriptorSetLayout {
    let b: Vec<vk::DescriptorSetLayoutBinding> = bindings
        .iter()
        .map(|&(binding, ty, stage_flags)| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(ty)
                .descriptor_count(1)
                .stage_flags(stage_flags)
        })
        .collect();
    let info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&b);
    unsafe { dev.create_descriptor_set_layout(&info, None).unwrap() }
}

fn alloc_set(dev: &ash::Device, pool: vk::DescriptorPool, dsl: vk::DescriptorSetLayout) -> vk::DescriptorSet {
    let info = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(pool)
        .set_layouts(std::slice::from_ref(&dsl));
    unsafe { dev.allocate_descriptor_sets(&info).unwrap()[0] }
}

fn write_img_desc(dev: &ash::Device, set: vk::DescriptorSet, binding: u32, view: vk::ImageView, sampler: vk::Sampler) {
    write_img_desc_layout(dev, set, binding, view, sampler, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL);
}

fn write_img_desc_layout(
    dev: &ash::Device,
    set: vk::DescriptorSet,
    binding: u32,
    view: vk::ImageView,
    sampler: vk::Sampler,
    image_layout: vk::ImageLayout,
) {
    let img_info = vk::DescriptorImageInfo {
        sampler,
        image_view: view,
        image_layout,
    };
    let w = vk::WriteDescriptorSet::default()
        .dst_set(set)
        .dst_binding(binding)
        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
        .image_info(std::slice::from_ref(&img_info));
    unsafe { dev.update_descriptor_sets(&[w], &[]) };
}

fn write_ubo_desc(dev: &ash::Device, set: vk::DescriptorSet, binding: u32, buf: vk::Buffer, range: u64) {
    let buf_info = vk::DescriptorBufferInfo { buffer: buf, offset: 0, range };
    let w = vk::WriteDescriptorSet::default()
        .dst_set(set)
        .dst_binding(binding)
        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
        .buffer_info(std::slice::from_ref(&buf_info));
    unsafe { dev.update_descriptor_sets(&[w], &[]) };
}

#[allow(clippy::too_many_arguments)]
fn build_pipeline(
    ctx: &VkContext,
    rp: vk::RenderPass,
    vs_spv: &[u8],
    fs_spv: &[u8],
    dsls: &[vk::DescriptorSetLayout],
    push: Option<(vk::ShaderStageFlags, u32)>,
    bindings: &[vk::VertexInputBindingDescription],
    attrs: &[vk::VertexInputAttributeDescription],
    cull: vk::CullModeFlags,
    depth_test: bool,
    depth_write: bool,
    depth_cmp: vk::CompareOp,
    blend: bool,
    depth_only: bool,
    _ui_pass: bool,
) -> PipelinePack {
    let dev = &ctx.device;
    let vs = ctx.create_shader_module(vs_spv);
    let fs = ctx.create_shader_module(fs_spv);
    let entry = std::ffi::CStr::from_bytes_with_nul(b"main\0").unwrap();
    let stages = [
        vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vs).name(entry),
        vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(fs).name(entry),
    ];
    let vi = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(bindings)
        .vertex_attribute_descriptions(attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(cull)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let ms = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let ds = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(depth_test)
        .depth_write_enable(depth_write)
        .depth_compare_op(depth_cmp);
    let att = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(blend)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA);
    let cb = vk::PipelineColorBlendStateCreateInfo::default()
        .attachments(if depth_only { &[] } else { std::slice::from_ref(&att) });
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dy = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let pc_ranges: Vec<vk::PushConstantRange> = push
        .into_iter()
        .map(|(stage_flags, size)| vk::PushConstantRange { stage_flags, offset: 0, size })
        .collect();
    let layout_info = vk::PipelineLayoutCreateInfo::default()
        .set_layouts(dsls)
        .push_constant_ranges(&pc_ranges);
    let layout = unsafe { dev.create_pipeline_layout(&layout_info, None).unwrap() };

    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vi)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&ds)
        .color_blend_state(&cb)
        .dynamic_state(&dy)
        .layout(layout)
        .render_pass(rp)
        .subpass(0);
    let pipeline = unsafe { dev.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None).unwrap()[0] };
    unsafe {
        dev.destroy_shader_module(vs, None);
        dev.destroy_shader_module(fs, None);
    }
    PipelinePack { layout, pipeline }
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
