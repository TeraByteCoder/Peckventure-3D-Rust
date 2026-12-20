//! AABB-Physik gegen die Voxelwelt (1:1 zu `3d/src/physics.js`).

use crate::data::blocks::BlockId;
use crate::world::World;

const EPS: f32 = 0.001;

pub struct PhysBody<'a> {
    pub x: &'a mut f32,
    pub y: &'a mut f32,
    pub z: &'a mut f32,
    pub vx: &'a mut f32,
    pub vy: &'a mut f32,
    pub vz: &'a mut f32,
    pub hw: f32,
    pub h: f32,
    pub step_up: bool,
    pub on_ground: &'a mut bool,
    pub hit_x: &'a mut bool,
    pub hit_y: &'a mut bool,
    pub hit_z: &'a mut bool,
}

#[inline]
pub fn box_hits(world: &World, x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32, from_above_y: Option<f32>) -> bool {
    let ya = y0.floor() as i32;
    let yb = (y1 - EPS).floor() as i32;
    let za = z0.floor() as i32;
    let zb = (z1 - EPS).floor() as i32;
    let xa = x0.floor() as i32;
    let xb = (x1 - EPS).floor() as i32;
    for y in ya..=yb {
        for z in za..=zb {
            for x in xa..=xb {
                let id = world.get(x, y, z);
                if !crate::data::blocks::BLOCKS[id as usize].solid { continue; }
                if id == BlockId::Platform as u8 {
                    match from_above_y {
                        Some(fy) if fy >= y as f32 + 0.95 => {}
                        _ => continue,
                    }
                }
                return true;
            }
        }
    }
    false
}

#[inline]
pub fn free_at(world: &World, hw: f32, h: f32, x: f32, y: f32, z: f32) -> bool {
    !box_hits(world, x - hw, y, z - hw, x + hw, y + h, z + hw, None)
}

pub fn move_entity(world: &World, e: &mut PhysBody<'_>, dt: f32) {
    let was_ground = *e.on_ground;
    *e.on_ground = false;
    *e.hit_x = false;
    *e.hit_y = false;
    *e.hit_z = false;

    let mut dx = *e.vx * dt;
    let mut dy = *e.vy * dt;
    let mut dz = *e.vz * dt;
    let m = dx.abs().max(dy.abs()).max(dz.abs());
    let steps = (m / 0.3).ceil().max(1.0) as usize;
    dx /= steps as f32;
    dy /= steps as f32;
    dz /= steps as f32;

    for _ in 0..steps {
        // Y
        if dy != 0.0 {
            let ny = *e.y + dy;
            if box_hits(world, *e.x - e.hw, ny, *e.z - e.hw, *e.x + e.hw, ny + e.h, *e.z + e.hw, if dy < 0.0 { Some(*e.y) } else { None }) {
                if dy < 0.0 {
                    *e.y = ny.floor() + 1.0 + EPS;
                    while box_hits(world, *e.x - e.hw, *e.y, *e.z - e.hw, *e.x + e.hw, *e.y + e.h, *e.z + e.hw, Some(*e.y + 0.1)) && *e.y < ny + 2.0 {
                        *e.y = e.y.floor() + 1.0 + EPS;
                    }
                    *e.on_ground = true;
                } else {
                    *e.y = (ny + e.h).ceil() - 1.0 - e.h - EPS;
                }
                *e.vy = 0.0;
                dy = 0.0;
                *e.hit_y = true;
            } else {
                *e.y = ny;
            }
        }
        // X
        if dx != 0.0 {
            let nx = *e.x + dx;
            if box_hits(world, nx - e.hw, *e.y, *e.z - e.hw, nx + e.hw, *e.y + e.h, *e.z + e.hw, None) {
                if e.step_up
                    && (was_ground || *e.on_ground)
                    && !box_hits(world, nx - e.hw, *e.y + 1.02, *e.z - e.hw, nx + e.hw, *e.y + 1.02 + e.h, *e.z + e.hw, None)
                    && box_hits(world, nx - e.hw, *e.y, *e.z - e.hw, nx + e.hw, *e.y + 1.0, *e.z + e.hw, None)
                {
                    *e.y = e.y.floor() + 1.0 + EPS;
                    *e.x = nx;
                } else {
                    *e.x = if dx > 0.0 { (nx + e.hw).floor() - e.hw - EPS } else { (nx - e.hw).ceil() + e.hw + EPS };
                    *e.vx = 0.0;
                    dx = 0.0;
                    *e.hit_x = true;
                }
            } else {
                *e.x = nx;
            }
        }
        // Z
        if dz != 0.0 {
            let nz = *e.z + dz;
            if box_hits(world, *e.x - e.hw, *e.y, nz - e.hw, *e.x + e.hw, *e.y + e.h, nz + e.hw, None) {
                if e.step_up
                    && (was_ground || *e.on_ground)
                    && !box_hits(world, *e.x - e.hw, *e.y + 1.02, nz - e.hw, *e.x + e.hw, *e.y + 1.02 + e.h, nz + e.hw, None)
                    && box_hits(world, *e.x - e.hw, *e.y, nz - e.hw, *e.x + e.hw, *e.y + 1.0, nz + e.hw, None)
                {
                    *e.y = e.y.floor() + 1.0 + EPS;
                    *e.z = nz;
                } else {
                    *e.z = if dz > 0.0 { (nz + e.hw).floor() - e.hw - EPS } else { (nz - e.hw).ceil() + e.hw + EPS };
                    *e.vz = 0.0;
                    dz = 0.0;
                    *e.hit_z = true;
                }
            } else {
                *e.z = nz;
            }
        }
    }

    if !*e.on_ground && *e.vy <= 0.0 && box_hits(world, *e.x - e.hw, *e.y - 0.03, *e.z - e.hw, *e.x + e.hw, *e.y, *e.z + e.hw, Some(*e.y)) {
        *e.on_ground = true;
    }
    if *e.y < -10.0 {
        *e.y = 80.0;
        *e.vy = 0.0;
    }
}

#[inline]
pub fn in_water(world: &World, x: f32, y: f32, z: f32, h: f32) -> bool {
    world.get(x.floor() as i32, (y + h * 0.4).floor() as i32, z.floor() as i32) == BlockId::Water as u8
}

#[inline]
pub fn head_in_water(world: &World, x: f32, y: f32, z: f32) -> bool {
    world.get(x.floor() as i32, y.floor() as i32, z.floor() as i32) == BlockId::Water as u8
}
