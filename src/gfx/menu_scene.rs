//! Stimmungs-Diorama fürs Hauptmenü (Abendwald, klopfender Specht, fallende Blätter, sanfte Kamera).

use crate::engine::{Color, Rng};
use crate::gfx::models::{build_woodpecker, BoxInstance, Model};
use crate::gfx::GlRenderer;
use glam::{EulerRot, Mat4, Vec3};

struct MenuLeaf {
    pos: Vec3,
    vy: f32,
    ph: f32,
    col: [f32; 3],
    rot: f32,
}

pub struct MenuScene {
    blocks: Vec<BoxInstance>,
    bird: Model,
    leaves: Vec<MenuLeaf>,
    t: f32,
}

impl MenuScene {
    pub fn new() -> Self {
        let mut r = Rng::new(0xC0FF_EE3D);
        let mut blocks = Vec::with_capacity(512);
        let c_grass = Color::hex("#5fa83a").to_linear_vec3();
        let c_dirt = Color::hex("#7a4a2a").to_linear_vec3();
        let c_oak = Color::hex("#6b4428").to_linear_vec3();
        let c_leaf = Color::hex("#3f8a2e").to_linear_vec3();
        let c_aut = Color::hex("#d8742a").to_linear_vec3();
        let c_fl = Color::hex("#ffd76a").to_linear_vec3();

        let add = |v: &mut Vec<BoxInstance>, x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32, c: Vec3| {
            let m = Mat4::from_translation(Vec3::new(x, y, z)) * Mat4::from_scale(Vec3::new(sx, sy, sz));
            v.push(BoxInstance::solid(m, [c.x, c.y, c.z], [0.0; 3], 1.0, 0.0));
        };

        // Hügeliger Waldboden
        for z in -10i32..=10 {
            for x in -10i32..=10 {
                let d2 = (x * x + z * z) as f32;
                if d2 > 110.0 { continue; }
                let h = ((x as f32 * 0.25).sin() * (z as f32 * 0.22).cos() * 1.4).round();
                add(&mut blocks, x as f32, h - 0.5, z as f32, 1.0, 1.0, 1.0, c_grass);
                add(&mut blocks, x as f32, h - 1.5, z as f32, 1.0, 1.0, 1.0, c_dirt);
                if d2 > 8.0 && r.chance(0.08) {
                    add(&mut blocks, x as f32 + r.range(-0.2, 0.2), h + 0.15, z as f32 + r.range(-0.2, 0.2), 0.25, 0.3, 0.25, c_fl);
                }
            }
        }
        // Zentraler Baum für den klopfenden Specht
        for y in 0..9 {
            add(&mut blocks, 0.0, y as f32 + 0.5, 0.0, 1.0, 1.0, 1.0, c_oak);
        }
        for dy in -1i32..=2 {
            for dz in -2i32..=2 {
                for dx in -2i32..=2 {
                    if dx * dx + dy * dy + dz * dz <= 6 && r.chance(0.85) {
                        add(&mut blocks, dx as f32, 7.5 + dy as f32, dz as f32, 1.0, 1.0, 1.0, c_leaf);
                    }
                }
            }
        }
        // Hintergrundbäume
        let trees = [(-5.0f32, -4.0f32, true), (5.5, -3.5, false), (-4.0, 5.0, false), (6.0, 4.5, true)];
        for (tx, tz, aut) in trees {
            let h = if aut { 6 } else { 7 };
            for y in -1..h {
                add(&mut blocks, tx, y as f32 + 0.5, tz, 1.0, 1.0, 1.0, c_oak);
            }
            let lc = if aut { c_aut } else { c_leaf };
            for dy in -1i32..=2 {
                for dz in -2i32..=2 {
                    for dx in -2i32..=2 {
                        if dx * dx + dy * dy + dz * dz <= 5 {
                            add(&mut blocks, tx + dx as f32, h as f32 - 0.5 + dy as f32, tz + dz as f32, 1.0, 1.0, 1.0, lc);
                        }
                    }
                }
            }
        }

        let mut leaves = Vec::with_capacity(32);
        for _ in 0..32 {
            let c = if r.chance(0.5) { c_aut } else { c_leaf };
            leaves.push(MenuLeaf {
                pos: Vec3::new(r.range(-7.0, 7.0), r.range(1.0, 9.0), r.range(-7.0, 7.0)),
                vy: r.range(0.35, 0.7),
                ph: r.range(0.0, 6.28),
                col: [c.x, c.y, c.z],
                rot: r.range(0.0, 6.28),
            });
        }

        Self {
            blocks,
            bird: build_woodpecker("#1c1a22", "#5a5560"),
            leaves,
            t: 0.0,
        }
    }

    pub fn render(&mut self, gl: &glow::Context, renderer: &mut GlRenderer, dt: f32, win_w: i32, win_h: i32) {
        self.t += dt;
        renderer.set_time(0.71, 0.0); // Goldene Abendstimmung!
        renderer.box_opaque.clear();
        renderer.box_trans.clear();
        renderer.sprites.clear();

        renderer.box_opaque.extend_from_slice(&self.blocks);

        // Specht am Stamm, klopfend
        let peck = (self.t * 14.0).sin().max(0.0).powf(3.0);
        let pause = ((self.t * 0.6).sin() > -0.2) as u8 as f32;
        self.bird.shade_f = 1.0;
        self.bird.block_light = 0.05;
        self.bird.flash = 0.0;
        self.bird.set_rot("body", 1.35, 0.0, 0.0);
        self.bird.set_rot("head", -0.25 + peck * pause * 0.65, (self.t * 0.8).sin() * 0.25 * (1.0 - pause), 0.0);
        self.bird.set_rot("tail", -0.35, 0.0, 0.0);
        let bird_m = Mat4::from_translation(Vec3::new(0.0, 3.0, 0.72)) * Mat4::from_euler(EulerRot::YXZ, std::f32::consts::PI, 0.0, 0.0);
        self.bird.emit_instances(bird_m, &mut renderer.box_opaque, &mut renderer.box_trans);

        // Fallende Blätter
        for lf in &mut self.leaves {
            lf.pos.y -= lf.vy * dt;
            lf.pos.x += (self.t * 1.1 + lf.ph).sin() * 0.45 * dt;
            lf.rot += dt * 1.8;
            if lf.pos.y < -0.5 {
                lf.pos.y = 8.5;
            }
            let m = Mat4::from_translation(lf.pos)
                * Mat4::from_euler(EulerRot::YXZ, lf.rot, lf.rot * 0.7, 0.0)
                * Mat4::from_scale(Vec3::new(0.18, 0.04, 0.14));
            renderer.box_opaque.push(BoxInstance::solid(m, lf.col, [0.0; 3], 1.0, 0.0));
        }

        let ang = self.t * 0.16;
        let cam_pos = Vec3::new(ang.sin() * 6.8, 3.8 + (self.t * 0.35).sin() * 0.4, ang.cos() * 6.8);
        let target = Vec3::new(0.0, 2.8, 0.0);
        let view = Mat4::look_at_rh(cam_pos, target, Vec3::Y);
        let aspect = win_w.max(1) as f32 / win_h.max(1) as f32;
        let proj = Mat4::perspective_rh_gl(52.0f32.to_radians(), aspect, 0.1, 400.0);
        renderer.render(gl, dt, win_w, win_h, cam_pos, view, proj, false, 0.0, 0.0);
    }
}
