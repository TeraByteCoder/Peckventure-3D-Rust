# Peckventure-3D-Rust

fast rust version of peckventure by cheatkurtl. original 2d game by me.

## Architektur & Optimierungen
- **OpenGL 3.3 Core (`glow` + `glutin` + `winit`)** statt Three.js / EffectComposer / Canvas2D.
- **Greedy Meshing** (`src/world/mesher.rs`) für opake Würfel & Wasser mit `GL_REPEAT` `sampler2DArray`, **16-Byte-Vertex-Format** (`ChunkVert`) und `u16`-Indizes.
- **Multi-Threaded WorldGen** (`std::thread::scope`) über alle verfügbaren CPU-Kerne (Höhenkarte, Säulen, 3D-Höhlen-Grid, vertikaler Himmelslicht-Pass).
- **Asynchroner Chunk-Mesher-Pool** (`src/app.rs` mit `Arc<RwLock<World>>` + `mpsc`) — Abbauen, Baumfällen und Laufen erzeugen keine Frame-Spikes.
- **Frustum-Culling**, **1024×1024 Sonnenschatten-Tiefenkarte** (alle 4 Frames / Texel-Snapping), **Instanced Boxes** (Figuren, Bosse, Wolken, Partikel, Regen), **HDR Half-Float Bloom** + **ACES Filmic Tone Mapping**.
- **Batched GPU-2D-UI (`src/engine/gl_ui.rs`)** für HUD, Inventar, Werkbank, Kuno-Tausch, Minimap, Weltkarte und Menüs.
- **Saubere Erweiterbarkeit**: Alle 37 Blöcke, 40 Items, 18 Rezepte, 9 Gegner, 4 Bosse, 14 Quests und 18 Erfolge liegen deklarativ in `src/data/`.

## Benchmark (Seed `123456`, Welt `384×96×384` = 14.155.776 Voxel)
| Kennzahl | Original JS (Node.js V8 `v26.15.1`) | Rust 3D Release (`--bench`) | Faktor |
|---|---:|---:|---:|
| WorldGen | `10.704,16 ms` | **`125,80 ms`** | **85× schneller** |
| Chunk-Meshing (678 Sekt., R=6, 1T) | `3.674,24 ms` | **`209,92 ms`** | **17,5× schneller** |
| Chunk-Meshing (678 Sekt., R=6, 4T Pool) | — | **`69,64 ms`** | **52,8× schneller** |
| Quads (R=6) | `376.050` | **`343.145`** | **-8,8 % Quads** |
| Mesh-VRAM (R=6) | `27,26 MB` | **`24,87 MB`** | **-8,8 % VRAM** |
| Save-Serialize (`5,69 MB` Base64) | `340,43 ms` | **`27,84 ms`** | **12,2× schneller** |
| RSS RAM (Headless Bench) | `336,53 MB` | **`75,33 MB`** | **4,5× weniger RAM** |
| Release-Binary | Browser + Electron / Three.js | **`3,3 MB`** | Einzeldatei |

## Starten & Benchmark
```bash
cargo run --release
cargo run --release -- --bench
```
