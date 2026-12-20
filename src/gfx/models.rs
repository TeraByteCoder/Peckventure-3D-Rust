//! Hierarchische 3D-Blockmodelle (Specht, Kuno, 9 Gegner, 4 Bosse) — 1:1 zu `3d/src/models.js`.

use crate::data::blocks::BLOCKS;
use crate::data::{BossKind, EnemyKind};
use crate::engine::Color;
use crate::world::World;
use glam::{EulerRot, Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct BoxInstance {
    pub mat: [[f32; 4]; 4],
    pub col: [f32; 4], // rgb linear, a
    pub em: [f32; 4],  // rgb emissive, a = unlit (0..1)
}

impl BoxInstance {
    #[inline]
    pub fn solid(m: Mat4, rgb: [f32; 3], em: [f32; 3], alpha: f32, unlit: f32) -> Self {
        Self {
            mat: m.to_cols_array_2d(),
            col: [rgb[0], rgb[1], rgb[2], alpha],
            em: [em[0], em[1], em[2], unlit],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SunInfo {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub on: f32,
}

impl Default for SunInfo {
    fn default() -> Self {
        Self { x: 0.0, y: 1.0, z: 0.0, on: 0.0 }
    }
}

#[derive(Clone, Debug)]
pub struct ModelNode {
    pub name: &'static str,
    pub pos: Vec3,
    pub rot: Vec3,
    pub scale: Vec3,
    pub visible: bool,
    pub box_geom: Option<BoxGeom>,
    pub children: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct BoxGeom {
    pub size: Vec3,
    pub base_col: [f32; 3],
    pub alpha: f32,
    pub glow: bool,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub nodes: Vec<ModelNode>,
    pub sun_smooth: f32,
    pub sun_target: f32,
    pub sun_tick: u32,
    pub shade_f: f32,
    pub block_light: f32,
    pub flash: f32,
    pub flash_rgb: [f32; 3],
    pub opacity: f32,
}

impl Model {
    pub fn new() -> Self {
        let root = ModelNode {
            name: "root",
            pos: Vec3::ZERO,
            rot: Vec3::ZERO,
            scale: Vec3::ONE,
            visible: true,
            box_geom: None,
            children: Vec::new(),
        };
        Self {
            nodes: vec![root],
            sun_smooth: 1.0,
            sun_target: 1.0,
            sun_tick: 0,
            shade_f: 1.0,
            block_light: 0.0,
            flash: 0.0,
            flash_rgb: [1.0, 0.3, 0.3],
            opacity: 1.0,
        }
    }

    pub fn pivot(&mut self, parent: usize, x: f32, y: f32, z: f32, name: &'static str) -> usize {
        let id = self.nodes.len();
        self.nodes.push(ModelNode {
            name,
            pos: Vec3::new(x, y, z),
            rot: Vec3::ZERO,
            scale: Vec3::ONE,
            visible: true,
            box_geom: None,
            children: Vec::new(),
        });
        self.nodes[parent].children.push(id);
        id
    }

    pub fn add_box(
        &mut self,
        parent: usize,
        w: f32,
        h: f32,
        d: f32,
        hex: &str,
        x: f32,
        y: f32,
        z: f32,
        name: &'static str,
        glow: bool,
    ) -> usize {
        self.add_box_a(parent, w, h, d, hex, x, y, z, name, glow, 1.0)
    }

    pub fn add_box_a(
        &mut self,
        parent: usize,
        w: f32,
        h: f32,
        d: f32,
        hex: &str,
        x: f32,
        y: f32,
        z: f32,
        name: &'static str,
        glow: bool,
        alpha: f32,
    ) -> usize {
        let col = Color::hex(hex).to_linear_vec3();
        let id = self.nodes.len();
        self.nodes.push(ModelNode {
            name,
            pos: Vec3::new(x, y, z),
            rot: Vec3::ZERO,
            scale: Vec3::ONE,
            visible: true,
            box_geom: Some(BoxGeom {
                size: Vec3::new(w, h, d),
                base_col: [col.x, col.y, col.z],
                alpha,
                glow,
            }),
            children: Vec::new(),
        });
        self.nodes[parent].children.push(id);
        id
    }

    #[inline]
    pub fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    #[inline]
    pub fn set_rot(&mut self, name: &str, rx: f32, ry: f32, rz: f32) {
        if let Some(i) = self.find(name) {
            self.nodes[i].rot = Vec3::new(rx, ry, rz);
        }
    }

    #[inline]
    pub fn set_pos(&mut self, name: &str, x: f32, y: f32, z: f32) {
        if let Some(i) = self.find(name) {
            self.nodes[i].pos = Vec3::new(x, y, z);
        }
    }

    #[inline]
    pub fn set_visible(&mut self, name: &str, v: bool) {
        if let Some(i) = self.find(name) {
            self.nodes[i].visible = v;
        }
    }

    #[inline]
    pub fn set_box_color(&mut self, name: &str, hex: &str) {
        if let Some(i) = self.find(name) {
            if let Some(g) = self.nodes[i].box_geom.as_mut() {
                let c = Color::hex(hex).to_linear_vec3();
                g.base_col = [c.x, c.y, c.z];
            }
        }
    }

    pub fn set_all_armor_color(&mut self, hex: &str) {
        let c = Color::hex(hex).to_linear_vec3();
        for n in &mut self.nodes {
            if n.name == "armor" {
                if let Some(g) = n.box_geom.as_mut() {
                    g.base_col = [c.x, c.y, c.z];
                }
            }
        }
    }

    pub fn shade(&mut self, world: &World, sun: &SunInfo, x: f32, y: f32, z: f32, flash: f32) {
        let li = world.light(x.floor() as i32, y.floor() as i32, z.floor() as i32);
        let mut sky = ((li >> 4) as f32 / 15.0).powf(1.5);
        let blk = ((li & 15) as f32 / 15.0).powf(1.4);
        if sun.on > 0.01 && sky > 0.3 {
            self.sun_tick = self.sun_tick.wrapping_add(1);
            if self.sun_tick % 6 == 1 {
                let h = world.raycast(x, y + 0.05, z, sun.x, sun.y, sun.z, 40.0, |id, _, _, _| {
                    id != 0 && id != 28 && (BLOCKS[id as usize].solid || BLOCKS[id as usize].rt == 2)
                });
                self.sun_target = if h.is_some() { 0.0 } else { 1.0 };
            }
            self.sun_smooth += (self.sun_target - self.sun_smooth) * 0.15;
            sky *= 1.0 - sun.on * 0.35 * (1.0 - self.sun_smooth);
        }
        self.shade_f = (sky.powf(0.75) * 1.05).max(0.16);
        self.block_light = blk * 0.75;
        self.flash = flash;
    }

    pub fn emit_instances(&self, root_mat: Mat4, opaque: &mut Vec<BoxInstance>, trans: &mut Vec<BoxInstance>) {
        self.emit_node(0, root_mat, opaque, trans);
    }

    fn emit_node(&self, id: usize, parent_mat: Mat4, opaque: &mut Vec<BoxInstance>, trans: &mut Vec<BoxInstance>) {
        let n = &self.nodes[id];
        if !n.visible {
            return;
        }
        let local = Mat4::from_translation(n.pos)
            * Mat4::from_euler(EulerRot::YXZ, n.rot.y, n.rot.x, n.rot.z)
            * Mat4::from_scale(n.scale);
        let world = parent_mat * local;
        if let Some(g) = n.box_geom {
            let m = world * Mat4::from_scale(g.size);
            let alpha = g.alpha * self.opacity;
            if alpha > 0.01 {
                let inst = if g.glow {
                    BoxInstance::solid(m, g.base_col, [g.base_col[0] * 1.6, g.base_col[1] * 1.6, g.base_col[2] * 1.6], alpha, 1.0)
                } else {
                    let col = [g.base_col[0] * self.shade_f, g.base_col[1] * self.shade_f, g.base_col[2] * self.shade_f];
                    let em = [
                        g.base_col[0] * self.block_light * 1.3 + self.flash * self.flash_rgb[0],
                        g.base_col[1] * self.block_light + self.flash * self.flash_rgb[1],
                        g.base_col[2] * self.block_light * 0.7 + self.flash * self.flash_rgb[2],
                    ];
                    BoxInstance::solid(m, col, em, alpha, 0.0)
                };
                if alpha < 0.99 {
                    trans.push(inst);
                } else {
                    opaque.push(inst);
                }
            }
        }
        for &ch in &n.children {
            self.emit_node(ch, world, opaque, trans);
        }
    }
}

pub fn build_woodpecker(armor_hex: &str, beak_hex: &str) -> Model {
    let mut m = Model::new();
    let k = armor_hex;
    let w = "#f4f1e8";
    let rd = "#d33a2c";
    let body = m.pivot(0, 0.0, 0.18, 0.0, "body");
    m.add_box(body, 0.26, 0.26, 0.44, k, 0.0, 0.1, 0.0, "armor", false);
    m.add_box(body, 0.22, 0.16, 0.34, "#e9dcc0", 0.0, 0.02, 0.04, "", false);
    m.add_box(body, 0.1, 0.08, 0.1, rd, 0.0, -0.01, -0.2, "", false);
    m.add_box(body, 0.27, 0.07, 0.16, w, 0.0, 0.2, 0.05, "", false);

    let head = m.pivot(body, 0.0, 0.26, 0.2, "head");
    m.add_box(head, 0.22, 0.2, 0.22, k, 0.0, 0.04, 0.02, "armor", false);
    m.add_box(head, 0.23, 0.1, 0.14, w, 0.0, 0.0, 0.05, "", false);
    m.add_box(head, 0.24, 0.035, 0.18, k, 0.0, -0.04, 0.03, "armor", false);
    m.add_box(head, 0.14, 0.08, 0.08, rd, 0.0, 0.1, -0.08, "", false);
    m.add_box(head, 0.235, 0.05, 0.05, "#0b0a10", 0.0, 0.06, 0.07, "", false);
    m.add_box(head, 0.24, 0.02, 0.02, "#d8d8d8", 0.0, 0.075, 0.085, "", false);
    m.add_box(head, 0.06, 0.06, 0.2, beak_hex, 0.0, 0.03, 0.22, "beak", false);
    m.add_box(head, 0.04, 0.04, 0.06, beak_hex, 0.0, 0.02, 0.34, "beakTip", false);

    for s in [-1.0f32, 1.0] {
        let name = if s < 0.0 { "wingL" } else { "wingR" };
        let pv = m.pivot(body, 0.13 * s, 0.18, 0.08, name);
        m.add_box(pv, 0.04, 0.16, 0.38, k, 0.02 * s, -0.04, -0.12, "armor", false);
        m.add_box(pv, 0.045, 0.03, 0.3, w, 0.02 * s, -0.02, -0.12, "", false);
        m.add_box(pv, 0.045, 0.03, 0.26, w, 0.02 * s, -0.08, -0.15, "", false);
    }
    let tail = m.pivot(body, 0.0, 0.08, -0.2, "tail");
    m.add_box(tail, 0.16, 0.04, 0.26, k, 0.0, 0.0, -0.12, "armor", false);

    for s in [-1.0f32, 1.0] {
        let name = if s < 0.0 { "legL" } else { "legR" };
        let lg = m.pivot(0, 0.07 * s, 0.16, 0.02, name);
        m.add_box(lg, 0.035, 0.16, 0.035, "#6b6b70", 0.0, -0.08, 0.0, "", false);
        m.add_box(lg, 0.05, 0.02, 0.09, "#6b6b70", 0.0, -0.16, 0.03, "", false);
    }
    m
}

pub fn build_kuno() -> Model {
    let mut m = Model::new();
    let blue = "#5d7ea8";
    let body = m.pivot(0, 0.0, 0.16, 0.0, "body");
    m.add_box(body, 0.26, 0.22, 0.38, blue, 0.0, 0.08, 0.0, "", false);
    m.add_box(body, 0.22, 0.14, 0.3, "#d98a3a", 0.0, 0.0, 0.03, "", false);
    let head = m.pivot(body, 0.0, 0.2, 0.17, "head");
    m.add_box(head, 0.22, 0.18, 0.2, blue, 0.0, 0.03, 0.02, "", false);
    m.add_box(head, 0.23, 0.08, 0.14, "#f2efe6", 0.0, -0.03, 0.05, "", false);
    m.add_box(head, 0.235, 0.035, 0.2, "#141018", 0.0, 0.04, 0.04, "", false);
    m.add_box(head, 0.05, 0.05, 0.2, "#3a3a3a", 0.0, 0.02, 0.2, "", false);
    m.add_box(body, 0.06, 0.12, 0.12, "#8a5a33", 0.15, 0.04, 0.0, "", false);
    for s in [-1.0f32, 1.0] {
        let name = if s < 0.0 { "legL" } else { "legR" };
        let lg = m.pivot(0, 0.07 * s, 0.13, 0.02, name);
        m.add_box(lg, 0.035, 0.13, 0.035, "#6b5a4a", 0.0, -0.065, 0.0, "", false);
    }
    m
}

pub fn build_enemy(kind: EnemyKind) -> Model {
    let mut m = Model::new();
    match kind {
        EnemyKind::Beetle | EnemyKind::Minibeetle | EnemyKind::Goldbeetle => {
            let sc = if kind == EnemyKind::Minibeetle { 0.7 } else { 1.0 };
            let (shell, dark, glow) = match kind {
                EnemyKind::Goldbeetle => ("#ffd040", "#b08a20", true),
                EnemyKind::Minibeetle => ("#8a6a40", "#2a1a10", false),
                _ => ("#5a3a22", "#2a1a10", false),
            };
            let b = m.pivot(0, 0.0, 0.18 * sc, 0.0, "body");
            m.nodes[b].scale = Vec3::splat(sc);
            m.add_box(b, 0.42, 0.22, 0.5, shell, 0.0, 0.0, -0.02, "", glow);
            m.add_box(b, 0.02, 0.23, 0.5, dark, 0.0, 0.005, -0.02, "", false);
            m.add_box(b, 0.3, 0.16, 0.16, dark, 0.0, -0.02, 0.3, "", false);
            m.add_box(b, 0.04, 0.04, 0.14, dark, 0.08, 0.02, 0.42, "", false);
            m.add_box(b, 0.04, 0.04, 0.14, dark, -0.08, 0.02, 0.42, "", false);
            const LEG_NAMES: [&str; 6] = ["leg0L", "leg0R", "leg1L", "leg1R", "leg2L", "leg2R"];
            for i in 0..3 {
                for (si, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                    let lg = m.pivot(b, 0.2 * s, -0.08, -0.15 + i as f32 * 0.15, LEG_NAMES[i * 2 + si]);
                    m.add_box(lg, 0.16, 0.03, 0.03, dark, 0.08 * s, -0.04, 0.0, "", false);
                }
            }
        }
        EnemyKind::Wasp => {
            let b = m.pivot(0, 0.0, 0.2, 0.0, "body");
            m.add_box(b, 0.16, 0.16, 0.2, "#1c1a22", 0.0, 0.0, 0.12, "", false);
            m.add_box(b, 0.2, 0.2, 0.3, "#f2c230", 0.0, -0.02, -0.12, "", false);
            m.add_box(b, 0.21, 0.05, 0.31, "#1c1a22", 0.0, -0.02, -0.1, "", false);
            m.add_box(b, 0.21, 0.05, 0.31, "#1c1a22", 0.0, 0.06, -0.14, "", false);
            m.add_box(b, 0.04, 0.04, 0.1, "#1c1a22", 0.0, -0.06, -0.3, "", false);
            for s in [-1.0f32, 1.0] {
                let w = m.pivot(b, 0.08 * s, 0.1, 0.06, if s < 0.0 { "wingL" } else { "wingR" });
                m.add_box_a(w, 0.3, 0.02, 0.14, "#e8f4ff", 0.15 * s, 0.0, 0.0, "", false, 0.55);
            }
            m.add_box(b, 0.17, 0.05, 0.05, "#ff3a2a", 0.0, 0.03, 0.2, "", true);
        }
        EnemyKind::Bat => {
            let b = m.pivot(0, 0.0, 0.2, 0.0, "body");
            m.add_box(b, 0.2, 0.24, 0.2, "#4a3a52", 0.0, 0.0, 0.0, "", false);
            m.add_box(b, 0.05, 0.08, 0.04, "#4a3a52", 0.06, 0.15, 0.02, "", false);
            m.add_box(b, 0.05, 0.08, 0.04, "#4a3a52", -0.06, 0.15, 0.02, "", false);
            m.add_box(b, 0.04, 0.04, 0.02, "#ff5a4a", 0.05, 0.05, 0.1, "", true);
            m.add_box(b, 0.04, 0.04, 0.02, "#ff5a4a", -0.05, 0.05, 0.1, "", true);
            for s in [-1.0f32, 1.0] {
                let w = m.pivot(b, 0.1 * s, 0.05, 0.0, if s < 0.0 { "wingL" } else { "wingR" });
                m.add_box(w, 0.4, 0.02, 0.24, "#6b5878", 0.2 * s, 0.0, 0.0, "", false);
            }
        }
        EnemyKind::Snake => {
            const SEG_NAMES: [&str; 6] = ["seg0", "seg1", "seg2", "seg3", "seg4", "seg5"];
            for i in 0..6 {
                let s = m.pivot(0, 0.0, 0.07, 0.3 - i as f32 * 0.16, SEG_NAMES[i]);
                m.add_box(
                    s,
                    0.14 - i as f32 * 0.012,
                    0.12 - i as f32 * 0.01,
                    0.17,
                    if i % 2 != 0 { "#3a6a2a" } else { "#5a9a3a" },
                    0.0,
                    0.0,
                    0.0,
                    "",
                    false,
                );
                if i == 0 {
                    m.add_box(s, 0.04, 0.03, 0.02, "#ffd040", 0.05, 0.04, 0.08, "", true);
                    m.add_box(s, 0.04, 0.03, 0.02, "#ffd040", -0.05, 0.04, 0.08, "", true);
                }
            }
        }
        EnemyKind::Marten => {
            let b = m.pivot(0, 0.0, 0.25, 0.0, "body");
            m.add_box(b, 0.28, 0.24, 0.7, "#6b4428", 0.0, 0.0, 0.0, "", false);
            m.add_box(b, 0.22, 0.12, 0.2, "#e8c890", 0.0, -0.04, 0.28, "", false);
            let h = m.pivot(b, 0.0, 0.08, 0.42, "head");
            m.add_box(h, 0.24, 0.2, 0.26, "#6b4428", 0.0, 0.0, 0.0, "", false);
            m.add_box(h, 0.12, 0.1, 0.1, "#1c1a22", 0.0, -0.02, 0.15, "", false);
            m.add_box(h, 0.04, 0.04, 0.02, "#ffe060", 0.07, 0.04, 0.13, "", true);
            m.add_box(h, 0.04, 0.04, 0.02, "#ffe060", -0.07, 0.04, 0.13, "", true);
            m.add_box(b, 0.12, 0.12, 0.4, "#6b4428", 0.0, 0.05, -0.5, "", false);
            const LEG_NAMES: [&str; 4] = ["leg0", "leg1", "leg2", "leg3"];
            for i in 0..4 {
                let lg = m.pivot(b, if i % 2 != 0 { 0.1 } else { -0.1 }, -0.12, if i < 2 { 0.22 } else { -0.22 }, LEG_NAMES[i]);
                m.add_box(lg, 0.08, 0.2, 0.08, "#1c1a22", 0.0, -0.1, 0.0, "", false);
            }
        }
        EnemyKind::Spider => {
            let b = m.pivot(0, 0.0, 0.25, 0.0, "body");
            m.add_box(b, 0.42, 0.3, 0.46, "#2a2030", 0.0, 0.0, -0.1, "", false);
            m.add_box(b, 0.3, 0.24, 0.26, "#2a2030", 0.0, -0.02, 0.24, "", false);
            m.add_box(b, 0.2, 0.05, 0.2, "#9a6bd0", 0.0, 0.16, -0.1, "", false);
            for s in [-1.0f32, 1.0] {
                m.add_box(b, 0.05, 0.05, 0.02, "#ff3a6a", 0.06 * s, 0.04, 0.38, "", true);
            }
            const LEG_NAMES: [&str; 8] = ["leg0L", "leg0R", "leg1L", "leg1R", "leg2L", "leg2R", "leg3L", "leg3R"];
            for i in 0..4 {
                for (si, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                    let lg = m.pivot(b, 0.18 * s, 0.0, 0.2 - i as f32 * 0.14, LEG_NAMES[i * 2 + si]);
                    m.nodes[lg].rot.z = -0.5 * s;
                    m.add_box(lg, 0.42, 0.04, 0.04, "#2a2030", 0.2 * s, 0.06, 0.0, "", false);
                }
            }
        }
        EnemyKind::Hawklet => {
            let b = m.pivot(0, 0.0, 0.25, 0.0, "body");
            m.add_box(b, 0.26, 0.24, 0.5, "#7d8794", 0.0, 0.0, 0.0, "", false);
            m.add_box(b, 0.22, 0.14, 0.36, "#e0dcd4", 0.0, -0.06, 0.02, "", false);
            let h = m.pivot(b, 0.0, 0.12, 0.26, "head");
            m.add_box(h, 0.2, 0.18, 0.2, "#7d8794", 0.0, 0.0, 0.0, "", false);
            m.add_box(h, 0.06, 0.06, 0.1, "#3a3a3a", 0.0, -0.02, 0.13, "", false);
            m.add_box(h, 0.21, 0.04, 0.04, "#ffb000", 0.0, 0.03, 0.08, "", true);
            for s in [-1.0f32, 1.0] {
                let wp = m.pivot(b, 0.13 * s, 0.06, 0.0, if s < 0.0 { "wingL" } else { "wingR" });
                m.add_box(wp, 0.55, 0.03, 0.3, "#7d8794", 0.27 * s, 0.0, 0.0, "", false);
            }
            m.add_box(b, 0.16, 0.03, 0.3, "#7d8794", 0.0, 0.03, -0.38, "", false);
        }
    }
    m
}

pub fn build_boss(kind: BossKind) -> Model {
    let mut m = Model::new();
    match kind {
        BossKind::Queen => {
            let b = m.pivot(0, 0.0, 0.9, 0.0, "body");
            m.add_box(b, 1.8, 1.1, 2.4, "#4a2a14", 0.0, 0.0, -0.2, "", false);
            m.add_box(b, 0.06, 1.12, 2.4, "#1e120c", 0.0, 0.01, -0.2, "", false);
            m.add_box(b, 1.3, 0.8, 0.9, "#1e120c", 0.0, -0.1, 1.3, "", false);
            m.add_box(b, 0.12, 0.12, 0.8, "#1e120c", 0.35, 0.1, 1.9, "", false);
            m.add_box(b, 0.12, 0.12, 0.8, "#1e120c", -0.35, 0.1, 1.9, "", false);
            for i in 0..5 {
                m.add_box(b, 0.16, 0.3, 0.16, "#ffd040", -0.4 + i as f32 * 0.2, 0.45, 1.3, "", true);
            }
            for s in [-1.0f32, 1.0] {
                m.add_box(b, 0.18, 0.14, 0.04, "#ff3a2a", 0.35 * s, 0.05, 1.76, "", true);
            }
            const LEG_NAMES: [&str; 6] = ["leg0L", "leg0R", "leg1L", "leg1R", "leg2L", "leg2R"];
            for i in 0..3 {
                for (si, s) in [-1.0f32, 1.0].into_iter().enumerate() {
                    let lg = m.pivot(b, 0.9 * s, -0.35, -0.7 + i as f32 * 0.7, LEG_NAMES[i * 2 + si]);
                    m.nodes[lg].rot.z = -0.5 * s;
                    m.add_box(lg, 0.9, 0.12, 0.12, "#1e120c", 0.4 * s, -0.25, 0.0, "", false);
                }
            }
        }
        BossKind::Owl => {
            let b = m.pivot(0, 0.0, 1.0, 0.0, "body");
            m.add_box(b, 1.3, 1.6, 1.1, "#8a6a48", 0.0, 0.0, 0.0, "", false);
            m.add_box(b, 1.0, 1.1, 0.2, "#c9b08a", 0.0, -0.15, 0.5, "", false);
            let h = m.pivot(b, 0.0, 1.05, 0.05, "head");
            m.add_box(h, 1.2, 0.9, 1.0, "#8a6a48", 0.0, 0.0, 0.0, "", false);
            for s in [-1.0f32, 1.0] {
                m.add_box(h, 0.36, 0.36, 0.06, "#c9b08a", 0.28 * s, 0.0, 0.5, "", false);
                m.add_box(h, 0.2, 0.2, 0.06, "#ff9a20", 0.28 * s, 0.0, 0.53, "", true);
                m.add_box(h, 0.08, 0.1, 0.06, "#2a1e16", 0.28 * s, 0.0, 0.56, "", false);
                m.add_box(h, 0.14, 0.3, 0.14, "#8a6a48", 0.45 * s, 0.55, 0.0, "", false);
            }
            m.add_box(h, 0.12, 0.2, 0.14, "#3a3a3a", 0.0, -0.2, 0.56, "", false);
            for s in [-1.0f32, 1.0] {
                let w = m.pivot(b, 0.65 * s, 0.4, 0.0, if s < 0.0 { "wingL" } else { "wingR" });
                m.add_box(w, 1.4, 0.12, 0.9, "#8a6a48", 0.7 * s, 0.0, 0.0, "", false);
                m.add_box(w, 1.2, 0.13, 0.3, "#c9b08a", 0.7 * s, 0.0, -0.3, "", false);
            }
        }
        BossKind::Worm => {
            const SEG_NAMES: [&str; 14] = [
                "seg0", "seg1", "seg2", "seg3", "seg4", "seg5", "seg6",
                "seg7", "seg8", "seg9", "seg10", "seg11", "seg12", "seg13",
            ];
            for i in 0..14 {
                let s = m.pivot(0, 0.0, 0.0, 0.0, SEG_NAMES[i]);
                let r = if i == 0 { 1.4 } else { 1.25 - i as f32 * 0.04 };
                m.add_box(s, r, r, r, if i % 2 != 0 { "#a05a4a" } else { "#c87a6a" }, 0.0, 0.0, 0.0, "", false);
                if i == 0 {
                    for k in [-1.0f32, 1.0] {
                        m.add_box(s, 0.18, 0.18, 0.05, "#ffe060", 0.35 * k, 0.25, 0.71, "", true);
                    }
                    m.add_box(s, 0.9, 0.3, 0.06, "#2a0a0a", 0.0, -0.25, 0.71, "", false);
                    for t in 0..4 {
                        m.add_box(s, 0.08, 0.14, 0.06, "#f4f1e8", -0.3 + t as f32 * 0.2, -0.12, 0.73, "", false);
                    }
                }
            }
        }
        BossKind::Hawk => {
            let b = m.pivot(0, 0.0, 1.0, 0.0, "body");
            m.add_box(b, 1.0, 0.9, 1.9, "#5a6370", 0.0, 0.0, 0.0, "", false);
            m.add_box(b, 0.85, 0.55, 1.3, "#e0dcd4", 0.0, -0.25, 0.1, "", false);
            for i in 0..4 {
                m.add_box(b, 0.86, 0.06, 0.1, "#8a7a6a", 0.0, -0.25, -0.3 + i as f32 * 0.25, "", false);
            }
            let h = m.pivot(b, 0.0, 0.45, 1.0, "head");
            m.add_box(h, 0.8, 0.7, 0.8, "#5a6370", 0.0, 0.0, 0.0, "", false);
            m.add_box(h, 0.25, 0.25, 0.4, "#3a3a3a", 0.0, -0.1, 0.5, "", false);
            m.add_box(h, 0.82, 0.12, 0.12, "#ffb000", 0.0, 0.12, 0.35, "", true);
            for i in 0..3 {
                m.add_box(h, 0.14, 0.22, 0.14, "#ffd040", -0.22 + i as f32 * 0.22, 0.45, 0.0, "", true);
            }
            for s in [-1.0f32, 1.0] {
                let wp = m.pivot(b, 0.5 * s, 0.25, 0.0, if s < 0.0 { "wingL" } else { "wingR" });
                m.add_box(wp, 2.4, 0.1, 1.1, "#5a6370", 1.2 * s, 0.0, 0.0, "", false);
                for f in 0..4 {
                    m.add_box(wp, 0.5, 0.11, 0.18, "#e0dcd4", (1.8 + f as f32 * 0.05) * s, 0.0, -0.35 + f as f32 * 0.25, "", false);
                }
            }
            m.add_box(b, 0.6, 0.08, 1.0, "#5a6370", 0.0, 0.1, -1.3, "", false);
        }
    }
    m
}
