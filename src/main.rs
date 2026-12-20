//! Einstiegspunkt für Peckventure 3D (Rust / Vulkan 1.2).
//! Unterstützt `--bench` für reproduzierbare Performance- & Footprint-Messungen.

mod app;
mod audio_game;
mod data;
mod engine;
mod game;
mod gfx;
mod persistence;
mod ui;
mod world;

use crate::data::icons::IconAtlas;
use crate::data::textures::TextureAtlas;
use crate::world::mesher::{build_section, TexLookup};
use crate::world::{sec_key, World, CS, NCY};
use std::time::Instant;

fn run_bench() {
    let t_total = Instant::now();

    let t0 = Instant::now();
    let tex_atlas = TextureAtlas::build();
    let tex_lookup = TexLookup::from_atlas(&tex_atlas);
    let _icons = IconAtlas::build(&tex_atlas);
    let init_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let mut world = World::generate(123456);
    let pcx = world.spawn[0].div_euclid(CS as i32);
    let pcz = world.spawn[2].div_euclid(CS as i32);
    world.ensure_chunks_rect(pcx - 7, pcz - 7, pcx + 7, pcz + 7);
    let worldgen_ms = t1.elapsed().as_secs_f64() * 1000.0;

    // Alle Sektionen um den Spawn (Radius 6 Chunks = 96 m Sichtweite, Preset "Mittel")
    let mut sections_built = 0usize;
    let mut raw_quads = 0usize;
    let mut greedy_quads = 0usize;
    let mut total_verts = 0usize;
    let mut total_tris = 0usize;

    let t2 = Instant::now();
    for dz in -6i32..=6 {
        for dx in -6i32..=6 {
            if dx * dx + dz * dz > 36 { continue; }
            let cx = pcx + dx;
            let cz = pcz + dz;
            for cy in 0..NCY as i32 {
                let m = build_section(&world, &tex_lookup, cx, cy, cz);
                sections_built += 1;
                raw_quads += m.raw_quads;
                greedy_quads += m.greedy_quads;
                for part in [&m.op, &m.cut, &m.wat].into_iter().flatten() {
                    total_verts += part.verts.len();
                    total_tris += part.indices.len() / 3;
                }
            }
        }
    }
    let mesh_ms = t2.elapsed().as_secs_f64() * 1000.0;

    // Paralleler Mesh-Test (4 Threads)
    let t2p = Instant::now();
    let mut keys = Vec::new();
    for dz in -6i32..=6 {
        for dx in -6i32..=6 {
            if dx * dx + dz * dz > 36 { continue; }
            let cx = pcx + dx;
            let cz = pcz + dz;
            for cy in 0..NCY as i32 {
                keys.push(sec_key(cx, cy, cz));
            }
        }
    }
    let chunk_size = (keys.len() + 3) / 4;
    std::thread::scope(|sc| {
        for part in keys.chunks(chunk_size) {
            let w_ref = &world;
            let t_ref = &tex_lookup;
            sc.spawn(move || {
                let mut acc = 0usize;
                for &(cx, cy, cz) in part {
                    acc += build_section(w_ref, t_ref, cx, cy, cz).greedy_quads;
                }
                acc
            });
        }
    });
    let mesh_par_ms = t2p.elapsed().as_secs_f64() * 1000.0;

    let t3 = Instant::now();
    let edits = world.edits_flat();
    let ser_ms = t3.elapsed().as_secs_f64() * 1000.0;

    let t4 = Instant::now();
    let mut w2 = World::generate(world.seed);
    w2.load_state(world.seed, world.spawn, edits.clone()).unwrap();
    let deser_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let t5 = Instant::now();
    let _map = world.build_map_rgba(world.spawn[0] as f32, world.spawn[2] as f32);
    let map_ms = t5.elapsed().as_secs_f64() * 1000.0;

    let t6 = Instant::now();
    let rc = 6i32;
    let hole = [(pcx - rc) * CS as i32, (pcz - rc) * CS as i32, (pcx + rc + 1) * CS as i32, (pcz + rc + 1) * CS as i32];
    let lod = crate::world::lod::build_lod_mesh(world.seed, hole, &tex_lookup);
    let lod_ms = t6.elapsed().as_secs_f64() * 1000.0;
    let lod_vram_mb = (lod.verts.len() * std::mem::size_of::<crate::world::lod::LodVert>()
        + lod.indices.len() * 4) as f64 / (1024.0 * 1024.0);

    let rss_kb = read_vm_status_kb("VmRSS:");
    let hwm_kb = read_vm_status_kb("VmHWM:");
    let vram_bytes = total_verts * std::mem::size_of::<crate::world::mesher::ChunkVert>() + total_tris * 6;
    let reduction = if raw_quads > 0 { (1.0 - greedy_quads as f64 / raw_quads as f64) * 100.0 } else { 0.0 };

    println!("=== PECKVENTURE 3D RUST BENCH ===");
    println!("threads_avail     : {}", std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));
    println!("chunks_loaded     : {} ({} voxel)", world.chunks.len(), world.chunks.len() * CS * CS * crate::world::WY);
    println!("init_assets_ms    : {:.2}", init_ms);
    println!("worldgen_ms       : {:.2}", worldgen_ms);
    println!("sections_r6       : {}", sections_built);
    println!("mesh_1t_ms        : {:.2} ({:.3} ms/section)", mesh_ms, mesh_ms / sections_built.max(1) as f64);
    println!("mesh_4t_ms        : {:.2} ({:.3} ms/section)", mesh_par_ms, mesh_par_ms / sections_built.max(1) as f64);
    println!("raw_quads         : {}", raw_quads);
    println!("greedy_quads      : {} ({:.1}% weniger Quads)", greedy_quads, reduction);
    println!("mesh_vram_mb      : {:.2} (16B Vertex + u16 Index)", vram_bytes as f64 / (1024.0 * 1024.0));
    println!("lod_3km_ms        : {:.2} ({} cells, {} verts, {:.2} MB VRAM)", lod_ms, lod.cell_count, lod.verts.len(), lod_vram_mb);
    println!("edits_flat_ms     : {:.2} ({} edits)", ser_ms, edits.len());
    println!("edits_load_ms     : {:.2}", deser_ms);
    println!("minimap_ms        : {:.2}", map_ms);
    println!("total_bench_ms    : {:.2}", t_total.elapsed().as_secs_f64() * 1000.0);
    println!("rss_mb            : {:.2}", rss_kb as f64 / 1024.0);
    println!("hwm_mb            : {:.2}", hwm_kb as f64 / 1024.0);
}
fn read_vm_status_kb(key: &str) -> usize {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(key))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|n| n.parse::<usize>().ok())
        })
        .unwrap_or(0)
}

fn main() {
    if std::env::args().any(|a| a == "--bench") {
        run_bench();
        return;
    }
    app::run();
}
