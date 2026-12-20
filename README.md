# Peckventure-3D-Rust

A fast, native Rust & OpenGL 3.3 Core rewrite of **Peckventure 3D** (originally by [cheatkurtl](https://github.com/cheatkurtl/peckventure)), based on my original 2D game.

Built for minimal runtime overhead, low memory usage, fast world generation, and a clean, extensible codebase—no browser, Electron, or Three.js required.

## Highlights
- **Native OpenGL 3.3 Core Renderer** (`glow` + `glutin` + `winit`) replacing Three.js, `EffectComposer`, and Canvas2D overlays.
- **Greedy Chunk Meshing** (`src/world/mesher.rs`) for opaque cubes and water using a `GL_REPEAT` `sampler2DArray`, a compact **16-byte vertex layout** (`ChunkVert`), and **`u16` index buffers** (falling back to `u32` only if a section exceeds 65,535 vertices).
- **Multi-Threaded World Generation** (`std::thread::scope`) across all available CPU cores (heightmap, columns, 3D cave noise grid, vertical skylight pass, and flat BFS light flood-fill without ring-buffer modulo).
- **Asynchronous Chunk Meshing Pool** (`src/app.rs` via `Arc<RwLock<World>>` + `mpsc`) so digging, tree felling, and exploration run smoothly without main-thread frame spikes.
- **Modern Rendering Pipeline** (`src/gfx/`):
  - Per-section frustum culling (`16×16×16`)
  - `1024×1024` orthographic sun shadow map with texel snapping (updated every 4 frames or on movement)
  - GPU instancing for characters, bosses, clouds, particles, rain, and block outlines
  - Half-resolution HDR (`RGBA16F`) 2-pass Gaussian bloom, ACES Filmic tone mapping, vignette, and dusk/hurt grading
  - Batched GPU 2D pixel overlay (`src/engine/gl_ui.rs`) for HUD, inventory, crafting, trading, minimap, world map, and menus
- **Data-Driven Architecture** (`src/data/`): 37 blocks, 40 items, 18 recipes, 9 enemies, 4 bosses, 14 quests, and 18 achievements defined declaratively for easy extension.

## Performance & Footprint
Measured on the same machine (12 CPU threads, Intel UHD Graphics 630) with seed `123456` on the full `384×96×384` world (`14,155,776` voxels).

> *Note: `3d/node_modules` / Electron are not installed in the test environment, so the original JavaScript baseline (`world.js`, `mesher.js`, `blocks.js`, `textures.js`) was benchmarked headless in Node.js V8 (`v26.15.1`).*

| Metric | Original JS (Node.js V8 `v26.15.1`) | Rust + OpenGL 3.3 Release (`--bench`) | Rust + Vulkan 1.2 Release (`--bench`) | Speedup / Savings |
|---|---:|---:|---:|---:|
| World generation | `10,704.16 ms` | `125.80 ms` | **`122.42 ms`** | **~87× faster** |
| Chunk meshing (678 sections, R=6, 1 thread) | `3,674.24 ms` (`5.419 ms/sec`) | `209.92 ms` (`0.310 ms/sec`) | **`194.90 ms`** (`0.287 ms/sec`) | **~18.9× faster** |
| Chunk meshing (678 sections, R=6, 4 threads) | — (single-threaded) | `69.64 ms` (`0.103 ms/sec`) | **`57.52 ms`** (`0.085 ms/sec`) | **~63.9× faster** |
| Quads (R=6, same seed) | `376,050` | `343,145` | **`343,145`** | **-8.8% quads** |
| Mesh VRAM (R=6) | `27.26 MB` | `24.87 MB` | **`24.87 MB`** | **-8.8% VRAM** |
| Save serialization (`5.69 MB` Base64) | `340.43 ms` | `27.84 ms` | **`26.20 ms`** | **~13.0× faster** |
| Headless RSS RAM | `336.53 MB` (heap `120.94 MB`) | `75.33 MB` | **`75.36 MB`** | **~4.5× less RAM** |
| Live GUI RSS | — | `101.21 MB` (13 threads, Wayland + Mesa GL 3.3, diorama) | **`324.43 MB`** (15 threads, Quadro T2000 Vulkan 1.4 + validation layer + live `peckventure` world) | — |
| Release binary size | Browser / Electron + Three.js | `3.3 MB` | **`3.3 MB`** | Single native binary |

## Getting Started
### Prerequisites
- Rust toolchain (tested with `rustc 1.96.0`)
- System OpenGL 3.3 Core driver, X11 or Wayland development libraries, ALSA (for optional audio)

### Build & Run
```bash
# Run the game (release build)
cargo run --release

# Run the headless benchmark
cargo run --release -- --bench
```

## Controls
| Key | Action |
|---|---|
| `W` `A` `S` `D` | Move / climb tree trunks |
| `Space` | Jump / flap / hold to glide |
| `Shift` / `C` | Dive underwater |
| Left Click | Peck / attack |
| Right Click | Place block / use item / sleep in nest |
| `Q` / Middle Click | Tongue (grab drops, larvae, resin) |
| `F` (on trunk) | Drum shockwave |
| `V` | Toggle first- / third-person camera |
| `Shift` + Scroll | Adjust camera distance |
| `Tab` / `I` | Inventory & crafting |
| `E` | Trade with Kuno |
| `M` | World map (scroll to zoom) |
| `F3` | Toggle FPS & renderer telemetry |
| `F4` | Toggle debug mode (invulnerable, no hearts; double-tap `Space` to fly — `Space` up, `Shift` down) |
| `Esc` | Pause / close overlay |

## Project Layout
```text
src/
├── engine/      # RNG, noise, color, input, bitmap font, synth audio, batched GL UI
├── data/        # Blocks, items, recipes, enemies, bosses, trades, quests, achievements, procedural textures & icons
├── world/       # Voxel storage, parallel worldgen, BFS lighting, greedy mesher, DDA raycast, RLE save format
├── gfx/         # OpenGL 3.3 Core renderer, GLSL shaders, articulated block models, menu diorama
├── game/        # Physics, player, enemies, bosses, Kuno NPC, weather, game state
├── ui/          # HUD, inventory/crafting/shop/map, menus & graphics presets
├── persistence.rs
├── app.rs       # Windowing, cursor lock, 60 Hz loop, async mesher pool
└── main.rs      # Entry point & --bench runner
```

## Credits
- **3D Edition / Inspiration:** [cheatkurtl/peckventure](https://github.com/cheatkurtl/peckventure) (`v2.1.1`)
- **Original 2D Game:** Created by me (`TeraByteCoder`)

## Notes
- Single-player parity is implemented (all blocks, items, recipes, enemies, bosses, NPC, quests, achievements, weather, and RLE save/load compatible with `~/.local/share/peckventure-3d-rs/`).
- LAN multiplayer from the original `3d/src/mp.js` is not yet ported.
