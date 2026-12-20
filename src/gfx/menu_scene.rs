//! Hauptmenü-Szene: rendert die echte 3D-Spielwelt mit dem festen Seed `"peckventure"`.
//! Die Kamera fliegt gleichmäßig in einer Richtung (+Z, ~5 Blöcke/s) weich 10 Blöcke über dem Boden.
//! Nahe Bäume (Blätter/Stämme) werden über den Terrain-Shader sauber ausgeblendet (kein Clipping).

use crate::data::blocks::BlockId;
use crate::engine::{Color, Rng};
use crate::gfx::models::{build_woodpecker, BoxInstance, Model};
use crate::gfx::{SceneParams, VkRenderer};
use crate::world::{World, SEA, WX, WY, WZ};
use glam::{EulerRot, Mat4, Vec3};

pub const MENU_SEED: &str = "peckventure";

const FLY_SPEED: f32 = 5.0;
const CAM_HEIGHT: f32 = 10.0;
const LOOK_AHEAD: f32 = 26.0;
const Z_MIN: f32 = 88.0;
const Z_MAX: f32 = 272.0;
const FADE_DIST: f32 = 6.0;

struct MenuLeaf {
    pos: Vec3,
    vy: f32,
    ph: f32,
    col: [f32; 3],
    rot: f32,
}

pub struct MenuScene {
    bird: Model,
    bird_pos: Option<Vec3>,
    bird_yaw: f32,
    leaves: Vec<MenuLeaf>,
    fly_x: f32,
    fly_z: f32,
    cam_y: f32,
    look_y: f32,
    pub fade: f32,
    waiting_chunks: bool,
    t: f32,
    pub world_ready: bool,
}

impl MenuScene {
    pub fn new() -> Self {
        let fx = WX as f32 * 0.5;
        let fz = WZ as f32 * 0.5;
        Self {
            bird: build_woodpecker("#1c1a22", "#5a5560"),
            bird_pos: None,
            bird_yaw: std::f32::consts::PI,
            leaves: Vec::new(),
            fly_x: fx,
            fly_z: fz,
            cam_y: 48.0,
            look_y: 45.0,
            fade: 0.0,
            waiting_chunks: true,
            t: 0.0,
            world_ready: false,
        }
    }

    pub fn anchor(&self) -> Vec3 {
        Vec3::new(self.fly_x, self.cam_y, self.fly_z)
    }

    pub fn reset_world(&mut self) {
        self.world_ready = false;
        self.bird_pos = None;
        self.fade = 0.0;
        self.waiting_chunks = true;
    }

    pub fn sync_world(&mut self, world: &World) {
        let sx = world.spawn[0];
        let sy = world.spawn[1];
        let sz = world.spawn[2];

        self.fly_x = (sx as f32 + 0.5).clamp(96.0, WX as f32 - 96.0);
        self.fly_z = (sz as f32 - 60.0).clamp(Z_MIN, Z_MAX - 80.0);
        self.cam_y = smooth_ground_y(world, self.fly_x, self.fly_z) + CAM_HEIGHT;
        self.look_y = smooth_ground_y(world, self.fly_x, self.fly_z + LOOK_AHEAD) + 6.5;

        // Klopfenden Specht am garantierten Startbaum (spawn + 3, spawn + 2) platzieren
        self.bird_pos = None;
        let tx = sx + 3;
        let tz = sz + 2;
        let faces: [(i32, i32, f32); 4] = [
            (0, 1, std::f32::consts::PI),
            (0, -1, 0.0),
            (1, 0, -std::f32::consts::FRAC_PI_2),
            (-1, 0, std::f32::consts::FRAC_PI_2),
        ];
        'search: for y in (sy - 4).max(1)..(sy + 14).min(WY as i32 - 1) {
            let id = world.get(tx, y, tz);
            if id == BlockId::Trunk as u8 || id == BlockId::Rotwood as u8 {
                let by = y + 2;
                let check_y = if world.get(tx, by, tz) == BlockId::Trunk as u8
                    || world.get(tx, by, tz) == BlockId::Rotwood as u8
                {
                    by
                } else {
                    y
                };
                for &(dx, dz, yaw) in &faces {
                    if world.get(tx + dx, check_y, tz + dz) == 0 {
                        let ox = if dx > 0 { 1.22 } else if dx < 0 { -0.22 } else { 0.5 };
                        let oz = if dz > 0 { 1.22 } else if dz < 0 { -0.22 } else { 0.5 };
                        self.bird_pos = Some(Vec3::new(tx as f32 + ox, check_y as f32 + 0.2, tz as f32 + oz));
                        self.bird_yaw = yaw;
                        break 'search;
                    }
                }
            }
        }

        // Fallende Blätter um den Kamerabereich anlegen
        let mut r = Rng::new(world.seed ^ 0xA5A5_1337);
        let c_leaf = Color::hex("#3f8a2e").to_linear_vec3();
        let c_aut = Color::hex("#d8742a").to_linear_vec3();
        self.leaves.clear();
        for _ in 0..40 {
            let c = if r.chance(0.5) { c_aut } else { c_leaf };
            self.leaves.push(MenuLeaf {
                pos: Vec3::new(
                    self.fly_x + r.range(-16.0, 16.0),
                    self.cam_y + r.range(-6.0, 10.0),
                    self.fly_z + r.range(-4.0, 28.0),
                ),
                vy: r.range(0.35, 0.7),
                ph: r.range(0.0, 6.28),
                col: [c.x, c.y, c.z],
                rot: r.range(0.0, 6.28),
            });
        }

        self.fade = 0.0;
        self.waiting_chunks = true;
        self.world_ready = true;
    }

    pub fn prepare(
        &mut self,
        renderer: &mut VkRenderer,
        world: &World,
        dt: f32,
        win_w: i32,
        win_h: i32,
    ) -> SceneParams {
        self.t += dt;
        renderer.set_time(0.71, 0.0); // Goldene Abendstimmung mit schönem Seitenlicht bei +Z
        renderer.box_opaque.clear();
        renderer.box_trans.clear();
        renderer.sprites.clear();
        renderer.push_clouds();

        if self.world_ready {
            if self.waiting_chunks {
                if renderer.pending_near(self.fly_x, self.fly_z) >= 0.99 {
                    self.waiting_chunks = false;
                }
            } else {
                self.fly_z += FLY_SPEED * dt;
                if self.fly_z >= Z_MAX {
                    // Sauberer Loop innerhalb der Inselgrenzen (Fade deckt den kurzen Chunk-Wechsel ab)
                    self.fly_z = Z_MIN;
                    self.cam_y = smooth_ground_y(world, self.fly_x, self.fly_z) + CAM_HEIGHT;
                    self.look_y = smooth_ground_y(world, self.fly_x, self.fly_z + LOOK_AHEAD) + 6.5;
                    for lf in &mut self.leaves {
                        lf.pos.z = self.fly_z + (lf.ph * 5.0).sin().abs() * 28.0;
                        lf.pos.y = self.cam_y + (lf.ph * 3.0).cos() * 6.0;
                    }
                    self.fade = 1.0;
                    self.waiting_chunks = true;
                } else if self.fly_z >= Z_MAX - FADE_DIST {
                    self.fade = ((self.fly_z - (Z_MAX - FADE_DIST)) / FADE_DIST).clamp(0.0, 1.0);
                } else {
                    self.fade = (self.fade - dt * 1.4).max(0.0);
                }
            }

            // Weich 10 Blöcke über dem Gelände (ohne Baumkronen) bleiben
            let ground_here = ground_y(world, self.fly_x.floor() as i32, self.fly_z.floor() as i32);
            let want_y = (smooth_ground_y(world, self.fly_x, self.fly_z) + CAM_HEIGHT).max(ground_here + 4.5);
            let ky = 1.0 - (-dt * 2.2).exp();
            self.cam_y += (want_y - self.cam_y) * ky;
            if self.cam_y < ground_here + 3.5 {
                self.cam_y = ground_here + 3.5;
            }

            let want_look_y = smooth_ground_y(world, self.fly_x, self.fly_z + LOOK_AHEAD) + 6.5;
            let kl = 1.0 - (-dt * 1.8).exp();
            self.look_y += (want_look_y - self.look_y) * kl;
        }

        let cam_pos = Vec3::new(self.fly_x, self.cam_y, self.fly_z);
        let look_y = self.look_y.clamp(self.cam_y - 10.0, self.cam_y + 4.0);
        let target = Vec3::new(self.fly_x, look_y, self.fly_z + LOOK_AHEAD);

        if self.world_ready {
            // Specht am Startbaum-Stamm, klopfend (nur außerhalb des Nahbereichs rendern)
            if let Some(bp) = self.bird_pos {
                if bp.distance_squared(cam_pos) > 3.24 {
                    let peck = (self.t * 14.0).sin().max(0.0).powf(3.0);
                    let pause = ((self.t * 0.6).sin() > -0.2) as u8 as f32;
                    self.bird.shade_f = 1.0;
                    self.bird.block_light = 0.05;
                    self.bird.flash = 0.0;
                    self.bird.set_rot("body", 1.35, 0.0, 0.0);
                    self.bird.set_rot(
                        "head",
                        -0.25 + peck * pause * 0.65,
                        (self.t * 0.8).sin() * 0.25 * (1.0 - pause),
                        0.0,
                    );
                    self.bird.set_rot("tail", -0.35, 0.0, 0.0);
                    let bird_m = Mat4::from_translation(bp)
                        * Mat4::from_euler(EulerRot::YXZ, self.bird_yaw, 0.0, 0.0);
                    self.bird.emit_instances(bird_m, &mut renderer.box_opaque, &mut renderer.box_trans);
                }
            }

            // Fallende Blätter rund um die fliegende Kamera (mit Abstand zur Near-Plane)
            let min_y = self.cam_y - 6.0;
            let max_y = self.cam_y + 10.0;
            let min_z = self.fly_z - 4.0;
            let max_z = self.fly_z + 28.0;
            for lf in &mut self.leaves {
                lf.pos.y -= lf.vy * dt;
                lf.pos.x += (self.t * 1.1 + lf.ph).sin() * 0.45 * dt;
                lf.rot += dt * 1.8;
                if lf.pos.y < min_y {
                    lf.pos.y = max_y;
                } else if lf.pos.y > max_y + 4.0 {
                    lf.pos.y = min_y + 2.0;
                }
                if lf.pos.z < min_z {
                    lf.pos.z += 32.0;
                } else if lf.pos.z > max_z {
                    lf.pos.z -= 32.0;
                }
                if lf.pos.distance_squared(cam_pos) < 3.24 {
                    continue;
                }
                let m = Mat4::from_translation(lf.pos)
                    * Mat4::from_euler(EulerRot::YXZ, lf.rot, lf.rot * 0.7, 0.0)
                    * Mat4::from_scale(Vec3::new(0.18, 0.04, 0.14));
                renderer.box_opaque.push(BoxInstance::solid(m, lf.col, [0.0; 3], 1.0, 0.0));
            }
        }

        let view = Mat4::look_at_rh(cam_pos, target, Vec3::Y);
        let aspect = win_w.max(1) as f32 / win_h.max(1) as f32;
        let proj = Mat4::perspective_rh_gl(52.0f32.to_radians(), aspect, 0.1, 4800.0);
        let underwater = self.world_ready
            && crate::game::physics::head_in_water(world, cam_pos.x, cam_pos.y, cam_pos.z);
        SceneParams {
            cam_pos,
            view,
            proj,
            underwater,
            lightning_flash: 0.0,
            hurt_flash: 0.0,
            render_3d: true,
        }
    }
}

#[inline]
fn ground_y(world: &World, x: i32, z: i32) -> f32 {
    let sx = x.clamp(0, WX as i32 - 1);
    let sz = z.clamp(0, WZ as i32 - 1);
    world.surface_y(sx, sz).max(SEA) as f32
}

fn smooth_ground_y(world: &World, cx: f32, cz: f32) -> f32 {
    let ix = cx.round() as i32;
    let iz = cz.round() as i32;
    let mut sum = 0.0f32;
    let mut wsum = 0.0f32;
    // Leicht nach vorne gewichtetes Mittel entlang der Flugrichtung (+Z)
    for dz in -6i32..=10 {
        let wz = 1.0 - ((dz - 2).abs() as f32 / 10.0).min(1.0);
        if wz <= 0.0 {
            continue;
        }
        for dx in -3i32..=3 {
            let wx = 1.0 - (dx.abs() as f32 / 4.0);
            let w = wx * wz;
            sum += ground_y(world, ix + dx, iz + dz) * w;
            wsum += w;
        }
    }
    if wsum > 0.0 { sum / wsum } else { ground_y(world, ix, iz) }
}
