//! Haupt-App-Loop: `winit` + nativer Vulkan-1.2-Renderer (`ash 0.38`) + Asynchroner Multi-Thread Greedy-Mesher + Audio + Gamepad.

use crate::audio_game::{GameAudio, Sfx, Track};
use crate::data::icons::IconAtlas;
use crate::data::textures::TextureAtlas;
use crate::engine::audio::AudioOutput;
use crate::engine::vk_ui::VkUi;
use crate::engine::{Color, Font, Input, Key};
use crate::game::{GameState, Overlay, Screen};
use crate::gfx::menu_scene::MenuScene;
use crate::gfx::{SceneParams, SpriteInstance, VkRenderer};
use crate::persistence;
use crate::ui::hud::{draw_hud, HudPerf};
use crate::ui::inventory::{draw_inventory, draw_map, draw_shop};
use crate::ui::screens::{
    draw_achievements, draw_controls, draw_death, draw_loading, draw_main_menu, draw_options,
    draw_pause, draw_win, MenuAction,
};
use crate::world::lod::{build_lod_mesh, LodMesh};
use crate::world::mesher::{build_section, SectionMesh, TexLookup};
use crate::world::{sec_coords, sec_key, Chunk, ChunkKey, SecKey, World, CS, NCY};
use glam::Mat4;
use std::collections::HashSet;
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};

struct AsyncWorldGen {
    job_tx: mpsc::Sender<(ChunkKey, u32, [i32; 3], u64)>,
    res_rx: mpsc::Receiver<(ChunkKey, u64, Chunk)>,
    in_flight: HashSet<ChunkKey>,
}

impl AsyncWorldGen {
    fn new() -> Self {
        let (job_tx, job_rx) = mpsc::channel::<(ChunkKey, u32, [i32; 3], u64)>();
        let (res_tx, res_rx) = mpsc::channel::<(ChunkKey, u64, Chunk)>();
        let shared_rx = Arc::new(Mutex::new(job_rx));
        let n_workers = std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(2))
            .unwrap_or(4)
            .clamp(2, 10);
        for _ in 0..n_workers {
            let rx = Arc::clone(&shared_rx);
            let tx = res_tx.clone();
            std::thread::spawn(move || loop {
                let msg = {
                    let guard = rx.lock().unwrap();
                    guard.recv()
                };
                let Ok(((cx, cz), seed, spawn, gen)) = msg else { break; };
                let mut ch = crate::world::gen::generate_chunk(seed, spawn, cx, cz);
                crate::world::light::init_chunk_light_direct(&mut ch);
                if tx.send(((cx, cz), gen, ch)).is_err() {
                    break;
                }
            });
        }
        Self { job_tx, res_rx, in_flight: HashSet::new() }
    }

    fn enqueue(&mut self, cx: i32, cz: i32, seed: u32, spawn: [i32; 3], gen: u64) {
        if self.in_flight.insert((cx, cz)) {
            let _ = self.job_tx.send(((cx, cz), seed, spawn, gen));
        }
    }

    fn drain_into(&mut self, world: &Arc<RwLock<World>>, cur_gen: u64, budget_ms: f32, max_count: usize) -> usize {
        let t0 = Instant::now();
        let mut inserted = 0usize;
        let mut batch = Vec::new();
        while let Ok((key, gen, ch)) = self.res_rx.try_recv() {
            if gen != cur_gen { continue; }
            self.in_flight.remove(&key);
            batch.push((key, ch));
            inserted += 1;
            if inserted >= max_count || t0.elapsed().as_secs_f32() * 1000.0 > budget_ms {
                break;
            }
        }
        if !batch.is_empty() {
            let mut w = world.write().unwrap();
            for ((cx, cz), ch) in batch {
                w.insert_generated_chunk(cx, cz, ch, true);
            }
        }
        inserted
    }

    fn clear(&mut self) {
        self.in_flight.clear();
    }
}

struct AsyncMesher {
    job_tx: mpsc::Sender<(SecKey, u64)>,
    res_rx: mpsc::Receiver<(SecKey, u64, SectionMesh)>,
    in_flight: HashSet<SecKey>,
    overflow: Vec<(SecKey, u64, SectionMesh)>,
}

impl AsyncMesher {
    fn new(world: Arc<RwLock<World>>, tex: Arc<TexLookup>) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<(SecKey, u64)>();
        let (res_tx, res_rx) = mpsc::channel::<(SecKey, u64, SectionMesh)>();
        let shared_rx = Arc::new(Mutex::new(job_rx));
        let n_workers = std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(2))
            .unwrap_or(4)
            .clamp(2, 10);
        for _ in 0..n_workers {
            let rx = Arc::clone(&shared_rx);
            let tx = res_tx.clone();
            let w = Arc::clone(&world);
            let t = Arc::clone(&tex);
            std::thread::spawn(move || loop {
                let msg = {
                    let guard = rx.lock().unwrap();
                    guard.recv()
                };
                let Ok((key, gen)) = msg else { break; };
                let (cx, cy, cz) = sec_coords(key);
                let mesh = {
                    let w_guard = w.read().unwrap();
                    build_section(&w_guard, &t, cx, cy, cz)
                };
                if tx.send((key, gen, mesh)).is_err() {
                    break;
                }
            });
        }
        Self { job_tx, res_rx, in_flight: HashSet::new(), overflow: Vec::new() }
    }

    fn enqueue(&mut self, key: SecKey, gen: u64) {
        if self.in_flight.insert(key) {
            let _ = self.job_tx.send((key, gen));
        }
    }

    fn drain_uploads(&mut self, renderer: &mut VkRenderer, cur_gen: u64, budget_ms: f32, max_count: usize) -> usize {
        let t0 = Instant::now();
        let mut uploaded = 0usize;
        // Zuerst gepufferte Meshes aus dem letzten Frame (falls Staging-Ring voll war)
        while let Some((key, gen, mesh)) = self.overflow.pop() {
            if gen != cur_gen { continue; }
            if !renderer.upload_section(key, &mesh) {
                self.overflow.push((key, gen, mesh));
                return uploaded;
            }
            self.in_flight.remove(&key);
            uploaded += 1;
            if uploaded >= max_count || t0.elapsed().as_secs_f32() * 1000.0 > budget_ms {
                return uploaded;
            }
        }
        while let Ok((key, gen, mesh)) = self.res_rx.try_recv() {
            if gen != cur_gen { continue; }
            if !renderer.upload_section(key, &mesh) {
                self.overflow.push((key, gen, mesh));
                break;
            }
            self.in_flight.remove(&key);
            uploaded += 1;
            if uploaded >= max_count || t0.elapsed().as_secs_f32() * 1000.0 > budget_ms {
                break;
            }
        }
        uploaded
    }
}

enum GenPhase {
    Idle,
    WarmingChunks,
}

struct AppState {
    // `renderer` muss vor `window` gedroppt werden, damit VkSwapchainKHR/VkSurfaceKHR
    // vor der Wayland-/X11-Surface zerstört werden (verhindert SIGSEGV beim Beenden).
    renderer: VkRenderer,
    window: Window,
    ui: VkUi,
    icons: IconAtlas,
    menu_scene: MenuScene,
    world: Arc<RwLock<World>>,
    tex_lookup: Arc<TexLookup>,
    worldgen: AsyncWorldGen,
    mesher: AsyncMesher,
    world_gen: u64,
    gen_phase: GenPhase,
    gs: GameState,
    input: Input,
    audio: GameAudio,
    _audio_out: AudioOutput,
    win_w: i32,
    win_h: i32,
    last_frame: Instant,
    acc: f32,
    fps_ema: f32,
    frame_ms_ema: f32,
    cursor_locked: bool,
    save_timer: f32,
    gc_tick: u32,
    has_save: bool,
    lod_rx: Option<mpsc::Receiver<((i32, i32), [i32; 4], LodMesh)>>,
    lod_anchor: Option<(i32, i32)>,
    lod_building: bool,
    lod_rd: f32,
    map_center: (f32, f32),
}

struct App {
    state: Option<AppState>,
}

pub fn run() {
    let event_loop = EventLoop::new().expect("EventLoop fehlgeschlagen");
    let mut app = App { state: None };
    let _ = event_loop.run_app(&mut app);
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() { return; }

        let attrs = WindowAttributes::default()
            .with_title("Peckventure 3D (Rust / Vulkan)")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let window = event_loop.create_window(attrs).expect("Fenster fehlgeschlagen");
        let sz = window.inner_size();
        let win_w = sz.width.max(1) as i32;
        let win_h = sz.height.max(1) as i32;

        let tex_atlas = TextureAtlas::build();
        let tex_lookup = Arc::new(TexLookup::from_atlas(&tex_atlas));
        let icons = IconAtlas::build(&tex_atlas);
        let font = Font::new();
        let mut renderer = VkRenderer::new(&window, &tex_atlas, &icons, &font, win_w, win_h);
        let ui = VkUi::new(font);
        let menu_scene = MenuScene::new();

        let settings = persistence::load_settings();
        renderer.bloom_enabled = settings.bloom;
        renderer.shadows_enabled = settings.shadows;
        renderer.rebuild_spiral(settings.rd);

        let empty_world = World::empty();
        let gs = GameState::new(&empty_world, settings);
        let world = Arc::new(RwLock::new(empty_world));
        let worldgen = AsyncWorldGen::new();
        let mesher = AsyncMesher::new(Arc::clone(&world), Arc::clone(&tex_lookup));

        let audio_out = AudioOutput::start();
        let mut audio = GameAudio::new(audio_out.handle.clone());
        audio.apply_vol(gs.settings.sfx, gs.settings.music);
        audio.set_track(Track::Menu);

        let mut st = AppState {
            window,
            renderer,
            ui,
            icons,
            menu_scene,
            world,
            tex_lookup,
            worldgen,
            mesher,
            world_gen: 1,
            gen_phase: GenPhase::Idle,
            gs,
            input: Input::default(),
            audio,
            _audio_out: audio_out,
            win_w,
            win_h,
            last_frame: Instant::now(),
            acc: 0.0,
            fps_ema: 60.0,
            frame_ms_ema: 16.6,
            cursor_locked: false,
            save_timer: 60.0,
            gc_tick: 0,
            has_save: persistence::has_save(),
            lod_rx: None,
            lod_anchor: None,
            lod_building: false,
            lod_rd: 0.0,
            map_center: (0.0, 0.0),
        };
        st.start_menu_world();
        self.state = Some(st);
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        let Some(st) = self.state.as_mut() else { return; };
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event {
            if st.cursor_locked && st.gs.screen == Screen::Play && st.gs.overlay == Overlay::None && !st.gs.player.dead {
                st.input.look_dx += dx as f32;
                st.input.look_dy += dy as f32;
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(st) = self.state.as_mut() else { return; };
        match event {
            WindowEvent::CloseRequested => {
                if st.gs.screen == Screen::Play {
                    let w = st.world.read().unwrap();
                    let _ = persistence::save_game(&w, &st.gs);
                }
                persistence::save_settings(&st.gs.settings);
                event_loop.exit();
            }
            WindowEvent::Resized(sz) => {
                st.win_w = sz.width as i32;
                st.win_h = sz.height as i32;
                st.renderer.swapchain_dirty = true;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (vw, vh) = ui_virtual_size(st.win_w.max(1), st.win_h.max(1));
                st.input.mouse_x = position.x as f32 / st.win_w.max(1) as f32 * vw;
                st.input.mouse_y = position.y as f32 / st.win_h.max(1) as f32 * vh;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => st.input.set_mouse_btn(0, down),
                    MouseButton::Right => st.input.set_mouse_btn(1, down),
                    MouseButton::Middle => st.input.set_mouse_btn(2, down),
                    _ => {}
                }
                if down && st.gs.screen == Screen::Play && st.gs.overlay == Overlay::None && !st.gs.player.dead && !st.cursor_locked {
                    set_cursor_lock(&st.window, &mut st.cursor_locked, true);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 24.0,
                };
                if dy > 0.01 { st.input.wheel = -1; }
                else if dy < -0.01 { st.input.wheel = 1; }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                if let PhysicalKey::Code(code) = event.physical_key {
                    if let Some(k) = map_key(code) {
                        st.input.set_key(k, down);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let want_exit = st.frame();
                if want_exit {
                    event_loop.exit();
                    return;
                }
                st.window.request_redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(st) = self.state.as_ref() {
            st.window.request_redraw();
        }
    }
}

impl AppState {
    fn start_menu_world(&mut self) {
        let seed = crate::world::seed_from_str(crate::gfx::menu_scene::MENU_SEED);
        let mut w = World::generate(seed);
        let pcx = w.spawn[0].div_euclid(CS as i32);
        let pcz = w.spawn[2].div_euclid(CS as i32);
        w.ensure_chunks_rect(pcx - 1, pcz - 1, pcx + 1, pcz + 1);
        self.menu_scene.reset_world();
        self.menu_scene.sync_world(&w);
        *self.world.write().unwrap() = w;
        self.world_gen = self.world_gen.wrapping_add(1);
        self.renderer.clear_sections();
        self.worldgen.clear();
        self.mesher.in_flight.clear();
        self.mesher.overflow.clear();
        self.reset_lod();
        self.gen_phase = GenPhase::Idle;
        let a = self.menu_scene.anchor();
        self.ensure_lod(a.x, a.z);
    }

    fn start_new_world(&mut self) {
        self.gs.screen = Screen::Loading;
        self.gs.overlay = Overlay::None;
        let seed = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() ^ (d.as_secs() as u32))
            .unwrap_or(1337))
            .max(1);
        let mut w = World::generate(seed);
        let pcx = w.spawn[0].div_euclid(CS as i32);
        let pcz = w.spawn[2].div_euclid(CS as i32);
        w.ensure_chunks_rect(pcx - 1, pcz - 1, pcx + 1, pcz + 1);
        let mut gs_new = GameState::new(&w, self.gs.settings.clone());
        gs_new.map_dirty = false;
        gs_new.screen = Screen::Loading;
        let rgba = w.build_map_rgba(gs_new.player.x, gs_new.player.z);
        self.gs = gs_new;
        self.renderer.upload_map(&rgba);
        self.map_center = (self.gs.player.x, self.gs.player.z);
        *self.world.write().unwrap() = w;
        self.world_gen = self.world_gen.wrapping_add(1);
        self.renderer.clear_sections();
        self.worldgen.clear();
        self.mesher.in_flight.clear();
        self.mesher.overflow.clear();
        self.reset_lod();
        self.gen_phase = GenPhase::WarmingChunks;
    }

    fn continue_saved_world(&mut self) {
        let mut w = self.world.write().unwrap();
        let spcx = w.spawn[0].div_euclid(CS as i32);
        let spcz = w.spawn[2].div_euclid(CS as i32);
        w.ensure_chunks_rect(spcx - 1, spcz - 1, spcx + 1, spcz + 1);
        let mut gs_new = GameState::new(&w, self.gs.settings.clone());
        match persistence::load_game(&mut w, &mut gs_new) {
            Ok(()) => {
                let px = gs_new.player.x;
                let pz = gs_new.player.z;
                let pcx = (px / CS as f32).floor() as i32;
                let pcz = (pz / CS as f32).floor() as i32;
                w.ensure_chunks_rect(pcx - 1, pcz - 1, pcx + 1, pcz + 1);
                let rgba = w.build_map_rgba(px, pz);
                drop(w);
                self.renderer.upload_map(&rgba);
                self.map_center = (px, pz);
                gs_new.map_dirty = false;
                gs_new.screen = Screen::Loading;
                self.gs = gs_new;
                self.world_gen = self.world_gen.wrapping_add(1);
                self.renderer.clear_sections();
                self.worldgen.clear();
                self.mesher.in_flight.clear();
                self.mesher.overflow.clear();
                self.reset_lod();
                self.gen_phase = GenPhase::WarmingChunks;
            }
            Err(e) => {
                eprintln!("Laden fehlgeschlagen: {}", e);
                drop(w);
                self.start_new_world();
            }
        }
    }

    fn do_respawn(&mut self) {
        {
            let w = self.world.read().unwrap();
            crate::game::player::respawn(&mut self.gs, &w);
        }
        let (px, pz) = (self.gs.player.x, self.gs.player.z);
        let pcx = (px / CS as f32).floor() as i32;
        let pcz = (pz / CS as f32).floor() as i32;
        {
            let mut w = self.world.write().unwrap();
            w.ensure_chunks_rect(pcx - 1, pcz - 1, pcx + 1, pcz + 1);
            crate::game::player::respawn(&mut self.gs, &w);
        }
        self.reset_lod();
        self.gs.map_dirty = true;
    }

    fn reset_lod(&mut self) {
        self.lod_anchor = None;
        self.lod_building = false;
        self.lod_rx = None;
        self.lod_rd = 0.0;
        self.renderer.render_hole = None;
        let empty = LodMesh { verts: Vec::new(), indices: Vec::new(), opaque_idx_count: 0, cell_count: 0 };
        self.renderer.upload_lod(&empty);
    }

    fn poll_lod(&mut self) {
        let Some(rx) = &self.lod_rx else { return; };
        match rx.try_recv() {
            Ok((anchor, hole, mesh)) => {
                self.renderer.upload_lod(&mesh);
                self.renderer.render_hole = Some(hole);
                self.lod_anchor = Some(anchor);
                self.lod_building = false;
                self.lod_rx = None;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                self.lod_building = false;
                self.lod_rx = None;
            }
        }
    }

    fn ensure_lod(&mut self, center_x: f32, center_z: f32) {
        if self.lod_building { return; }
        let pcx = (center_x / CS as f32).floor() as i32;
        let pcz = (center_z / CS as f32).floor() as i32;
        let rd = self.renderer.rd;
        let need = self.lod_anchor.is_none()
            || (self.lod_rd - rd).abs() > 0.01
            || self.lod_anchor.map_or(false, |(ax, az)| (pcx - ax).abs() >= 2 || (pcz - az).abs() >= 2);
        if !need { return; }
        let rc = (rd / CS as f32).ceil() as i32 + 1;
        let hole = [
            (pcx - rc) * CS as i32,
            (pcz - rc) * CS as i32,
            (pcx + rc + 1) * CS as i32,
            (pcz + rc + 1) * CS as i32,
        ];
        if !self.renderer.hole_ready(hole) { return; }
        let seed = self.world.read().unwrap().seed;
        let (tx, rx) = mpsc::channel();
        self.lod_rx = Some(rx);
        self.lod_building = true;
        self.lod_rd = rd;
        let tex = Arc::clone(&self.tex_lookup);
        std::thread::spawn(move || {
            let mesh = build_lod_mesh(seed, hole, &tex);
            let _ = tx.send(((pcx, pcz), hole, mesh));
        });
    }

    fn ensure_world_chunks(&mut self, center_x: f32, center_z: f32, budget_ms: f32, max_new: usize) {
        // Fertige Worker-Chunks nicht-blockierend einfügen
        self.worldgen.drain_into(&self.world, self.world_gen, budget_ms, max_new);
        let pcx = (center_x / CS as f32).floor() as i32;
        let pcz = (center_z / CS as f32).floor() as i32;
        let rc = (self.renderer.rd / CS as f32).ceil() as i32 + 2;
        let mut to_enqueue: Vec<(i32, i32)> = Vec::new();
        let (seed, spawn) = {
            let w = self.world.read().unwrap();
            let mut order: Vec<(i32, i32, i32)> = Vec::with_capacity(((rc * 2 + 1) * (rc * 2 + 1)) as usize);
            for dz in -rc..=rc {
                for dx in -rc..=rc {
                    order.push((dx, dz, dx * dx + dz * dz));
                }
            }
            order.sort_by_key(|a| a.2);
            for (dx, dz, _) in order {
                let cx = pcx + dx;
                let cz = pcz + dz;
                if w.has_chunk(cx, cz) || self.worldgen.in_flight.contains(&(cx, cz)) {
                    continue;
                }
                to_enqueue.push((cx, cz));
                if to_enqueue.len() >= max_new {
                    break;
                }
            }
            (w.seed, w.spawn)
        };
        for (cx, cz) in to_enqueue {
            self.worldgen.enqueue(cx, cz, seed, spawn, self.world_gen);
        }
    }

    fn frame(&mut self) -> bool {
        let now = Instant::now();
        let dt_raw = (now - self.last_frame).as_secs_f32().clamp(0.0001, 0.1);
        self.last_frame = now;
        let dt_ms = dt_raw * 1000.0;
        self.frame_ms_ema += (dt_ms - self.frame_ms_ema) * 0.08;
        self.fps_ema = 1000.0 / self.frame_ms_ema.max(0.1);

        // Globale Tastenkürzel (Esc, Tab, M, F3)
        if self.input.just_pressed(Key::F3) {
            self.gs.settings.show_fps = !self.gs.settings.show_fps;
        }
        if self.gs.screen == Screen::Play {
            if self.input.just_pressed(Key::F4) {
                self.gs.debug_mode = !self.gs.debug_mode;
                if !self.gs.debug_mode {
                    self.gs.player.flying = false;
                    self.gs.player.fly_tap = 0;
                }
                let msg = if self.gs.debug_mode {
                    "Debugmodus AN: unverwundbar · 2× Leertaste zum Fliegen."
                } else {
                    "Debugmodus AUS."
                };
                self.gs.toast(msg, Color::hex("#ffe08a"));
                self.gs.sfx(crate::audio_game::Sfx::Ui);
            }
            if self.input.just_pressed(Key::Escape) {
                self.gs.overlay = match self.gs.overlay {
                    Overlay::None => Overlay::Pause,
                    Overlay::Opts | Overlay::Ach | Overlay::Ctrl => self.gs.opts_back,
                    _ => Overlay::None,
                };
            } else if self.input.just_pressed(Key::Tab) || self.input.just_pressed(Key::I) {
                self.gs.overlay = if self.gs.overlay == Overlay::Inv { Overlay::None } else { Overlay::Inv };
                self.gs.inv_drag = None;
            } else if self.input.just_pressed(Key::M) {
                self.gs.overlay = if self.gs.overlay == Overlay::Map { Overlay::None } else { Overlay::Map };
            }
        }

        // Maus-Sperre aktualisieren
        let want_lock = self.gs.screen == Screen::Play && self.gs.overlay == Overlay::None && !self.gs.player.dead;
        if want_lock != self.cursor_locked {
            set_cursor_lock(&self.window, &mut self.cursor_locked, want_lock);
        }

        // Maus-Blick anwenden
        if self.cursor_locked && want_lock {
            let sens = self.gs.settings.sens * 0.0024;
            self.gs.cam.yaw -= self.input.look_dx * sens;
            let inv_y = if self.gs.settings.inv_y { -1.0 } else { 1.0 };
            self.gs.cam.pitch = (self.gs.cam.pitch - self.input.look_dy * sens * inv_y).clamp(-1.45, 1.35);
        }
        self.input.look_dx = 0.0;
        self.input.look_dy = 0.0;

        // Lade-State abarbeiten
        let mut load_label = "Welt wird geformt...";
        let mut load_prog = 0.3f32;
        if self.gs.screen == Screen::Loading && matches!(self.gen_phase, GenPhase::WarmingChunks) {
            load_label = "Chunks werden gebaut (Multi-Thread + Mega-Arena)...";
            let (px, pz) = (self.gs.player.x, self.gs.player.z);
            self.ensure_world_chunks(px, pz, 14.0, 128);
            self.schedule_chunks(px, pz, 192);
            self.mesher.drain_uploads(&mut self.renderer, self.world_gen, 12.0, 128);
            self.poll_lod();
            self.ensure_lod(px, pz);
            // Sofort in die Welt springen, sobald die direkte Spawn-Umgebung (Radius 3) steht;
            // äußere Chunks & Fern-LODs streamen nahtlos im Hintergrund weiter!
            let pcx = (px / CS as f32).floor() as i32;
            let pcz = (pz / CS as f32).floor() as i32;
            let spawn_hole = [
                (pcx - 3) * CS as i32,
                (pcz - 3) * CS as i32,
                (pcx + 4) * CS as i32,
                (pcz + 4) * CS as i32,
            ];
            let cov = self.renderer.hole_progress(spawn_hole);
            load_prog = 0.25 + cov * 0.75;
            if cov >= 1.0 {
                self.gen_phase = GenPhase::Idle;
                self.gs.screen = Screen::Play;
                self.gs.title_card("Peckventure 3D", "Klopfe an einen Stamm, um Holz zu sammeln.", Color::hex("#ffe08a"));
                self.audio.set_track(Track::Day);
            }
        }

        // Fixed 60 Hz Spiel-Update & 3D-Szene vorbereiten
        let mut view = Mat4::IDENTITY;
        let mut proj = Mat4::IDENTITY;
        let mut scene = SceneParams::default();
        let ui_active = self.gs.screen == Screen::Play && (self.gs.overlay != Overlay::None || self.gs.player.dead);
        if self.gs.screen == Screen::Play {
            let ui_edges = if ui_active {
                let e = self.input.save_edges();
                self.input.clear_edges();
                Some(e)
            } else {
                None
            };
            self.acc += dt_raw;
            let step = 1.0 / 60.0;
            while self.acc >= step {
                self.acc -= step;
                let mut w = self.world.write().unwrap();
                self.gs.tick_main(&mut w, &self.input, step);
                self.input.end_tick();
                if !w.dirty.is_empty() {
                    let dirty_keys: Vec<SecKey> = w.dirty.drain().collect();
                    drop(w);
                    for k in dirty_keys {
                        self.mesher.enqueue(k, self.world_gen);
                    }
                }
            }
            if let Some(e) = ui_edges {
                self.input.restore_edges(e);
            }

            // Chunks parallel erzeugen, asynchron meshen und hochladen
            let (px, pz) = (self.gs.player.x, self.gs.player.z);
            self.ensure_world_chunks(px, pz, 4.0, 48);
            self.schedule_chunks(px, pz, 64);
            self.mesher.drain_uploads(&mut self.renderer, self.world_gen, 4.0, 64);
            self.poll_lod();
            self.ensure_lod(px, pz);
            self.gc_tick = self.gc_tick.wrapping_add(1);
            if self.gc_tick % 60 == 0 {
                self.renderer.gc_far_sections(px, pz);
                let keep = (self.renderer.rd / CS as f32).ceil() as i32 + 5;
                self.world.write().unwrap().unload_far(px, pz, keep);
            }

            // Minimap aktualisieren (Edits oder Bewegung)
            if self.gc_tick % 15 == 0 {
                let dx = px - self.map_center.0;
                let dz = pz - self.map_center.1;
                if self.gs.map_dirty || dx * dx + dz * dz > 256.0 {
                    let rgba = self.world.read().unwrap().build_map_rgba(px, pz);
                    self.renderer.upload_map(&rgba);
                    self.gs.map_dirty = false;
                    self.map_center = (px, pz);
                }
            }

            // Musik-Track wählen
            let track = if self.gs.won {
                Track::Victory
            } else if self.gs.boss.is_some() {
                Track::Boss
            } else {
                let surf = self.world.read().unwrap().surface_y(self.gs.player.x.floor() as i32, self.gs.player.z.floor() as i32);
                if self.gs.player.y < surf as f32 - 8.0 {
                    Track::Cave
                } else if self.gs.is_night() {
                    Track::Night
                } else {
                    Track::Day
                }
            };
            self.audio.set_track(track);

            // Auto-Save alle 90s
            self.save_timer -= dt_raw;
            if self.save_timer <= 0.0 {
                self.save_timer = 90.0;
                let w = self.world.read().unwrap();
                if persistence::save_game(&w, &self.gs).is_ok() {
                    self.gs.save_toast_t = 120;
                    self.has_save = true;
                }
            }

            // Auto-Auflösung
            self.renderer.auto_scale(dt_ms, self.gs.settings.auto_res);
            let scale = (self.gs.settings.res * self.renderer.dyn_scale).clamp(0.45, 1.0);
            self.renderer.resize_fbo((self.win_w as f32 * scale) as i32, (self.win_h as f32 * scale) as i32);

            // 3D-Szene vorbereiten
            self.renderer.set_time(self.gs.time, self.gs.weather.dark);
            self.renderer.push_clouds(self.gs.player.x, self.gs.player.z);
            let sun = self.renderer.sun_info;
            {
                let w = self.world.read().unwrap();
                crate::game::player::emit_player_visual(&mut self.gs, &w, &sun, &mut self.renderer.box_opaque, &mut self.renderer.box_trans);
                crate::game::enemies::emit_enemies_and_npc(&mut self.gs, &w, &sun, &mut self.renderer.box_opaque, &mut self.renderer.box_trans);
                crate::game::bosses::emit_boss(&mut self.gs, &w, &sun, &mut self.renderer.box_opaque, &mut self.renderer.box_trans);
                self.gs.emit_particles_boxes(&mut self.renderer.box_opaque, &mut self.renderer.box_trans);

                let (cp, v, p) = crate::game::player::compute_camera(&self.gs, self.win_w.max(1) as f32 / self.win_h.max(1) as f32);
                view = v;
                proj = p;
                crate::game::weather::emit_rain(&self.gs, &w, cp, self.renderer.time, &mut self.renderer.box_trans);

                if let Some(crate::game::AimTarget::Block { x, y, z, .. }) = self.gs.player.target {
                    self.renderer.push_outline(x, y, z, [1.0, 0.9, 0.5], 0.85);
                }

                for d in &self.gs.drops {
                    if let Some(uv) = self.icons.map.get(d.id.as_str()) {
                        self.renderer.sprites.push(SpriteInstance {
                            pos_scale: [d.x, d.y + 0.14 + (d.bob).sin() * 0.06, d.z, 0.34],
                            uv: [uv.u0, uv.v0, uv.u1, uv.v1],
                            col: [1.0, 1.0, 1.0, 1.0],
                        });
                    }
                }

                let underwater = crate::game::physics::head_in_water(&w, cp.x, cp.y, cp.z);
                self.renderer.near_fade = false;
                scene = SceneParams {
                    cam_pos: cp,
                    view,
                    proj,
                    underwater,
                    lightning_flash: self.gs.weather.flash,
                    hurt_flash: self.gs.flash,
                    render_3d: true,
                };
            }
        } else if self.gs.screen == Screen::Menu {
            if self.menu_scene.world_ready && matches!(self.gen_phase, GenPhase::Idle) {
                let a = self.menu_scene.anchor();
                self.ensure_world_chunks(a.x, a.z, 14.0, 128);
                self.schedule_chunks(a.x, a.z, 192);
                self.mesher.drain_uploads(&mut self.renderer, self.world_gen, 12.0, 128);
                self.poll_lod();
                self.ensure_lod(a.x, a.z);
                self.gc_tick = self.gc_tick.wrapping_add(1);
                if self.gc_tick % 60 == 0 {
                    self.renderer.gc_far_sections(a.x, a.z);
                    let keep = (self.renderer.rd / CS as f32).ceil() as i32 + 5;
                    self.world.write().unwrap().unload_far(a.x, a.z, keep);
                }
            }
            self.renderer.resize_fbo(self.win_w, self.win_h);
            self.renderer.near_fade = true;
            let w = self.world.read().unwrap();
            scene = self.menu_scene.prepare(&mut self.renderer, &w, dt_raw, self.win_w, self.win_h);
        }

        // Audio abspielen
        self.audio.apply_vol(self.gs.settings.sfx, self.gs.settings.music);
        for s in self.gs.sfx.drain(..) {
            self.audio.play(s);
        }
        self.audio.tick(dt_raw);

        // 2D-UI aufbauen
        let (vw, vh) = ui_virtual_size(self.win_w.max(1), self.win_h.max(1));
        self.ui.begin(vw, vh);
        let mut action = MenuAction::None;
        match self.gs.screen {
            Screen::Loading => {
                draw_loading(&mut self.ui, load_label, load_prog);
            }
            Screen::Menu => {
                if self.menu_scene.fade > 0.005 {
                    self.ui.rect(0.0, 0.0, vw, vh, Color::rgba_f(13, 8, 5, self.menu_scene.fade));
                }
                match self.gs.overlay {
                    Overlay::Opts => action = draw_options(&mut self.ui, &self.input, &mut self.gs),
                    Overlay::Ctrl => draw_controls(&mut self.ui, &self.input, &mut self.gs),
                    _ => action = draw_main_menu(&mut self.ui, &self.input, self.has_save, &mut self.gs),
                }
            }
            Screen::Play => {
                let perf = HudPerf {
                    fps: self.fps_ema,
                    frame_ms: self.frame_ms_ema,
                    draw_calls: self.renderer.last_draw_calls,
                    drawn_sections: self.renderer.last_drawn_sections,
                    total_sections: self.renderer.sections.len(),
                    pending_meshes: self.mesher.in_flight.len(),
                };
                draw_hud(&mut self.ui, &self.renderer, &self.icons, &self.gs, &self.world.read().unwrap(), proj * view, &perf);
                if self.gs.player.dead {
                    action = draw_death(&mut self.ui, &self.input, &self.gs);
                } else {
                    match self.gs.overlay {
                        Overlay::None => {}
                        Overlay::Inv => draw_inventory(&mut self.ui, &self.input, &self.icons, &mut self.gs),
                        Overlay::Shop => draw_shop(&mut self.ui, &self.input, &self.icons, &mut self.gs),
                        Overlay::Map => draw_map(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Pause => action = draw_pause(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Opts => action = draw_options(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Ctrl => draw_controls(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Ach => draw_achievements(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Win => action = draw_win(&mut self.ui, &self.input, &mut self.gs),
                    }
                }
            }
        }
        if self.gs.screen != Screen::Play || ui_active {
            self.input.end_tick();
        }

        // Alles in einem Vulkan-Command-Buffer rendern & präsentieren
        self.renderer.render_frame(dt_raw, self.win_w, self.win_h, &scene, &self.ui);

        // Menü-Aktionen
        match action {
            MenuAction::None => {}
            MenuAction::StartNew => self.start_new_world(),
            MenuAction::Continue => self.continue_saved_world(),
            MenuAction::Save => {
                let w = self.world.read().unwrap();
                if persistence::save_game(&w, &self.gs).is_ok() {
                    self.gs.toast("Spielstand gespeichert!", Color::hex("#9ee07a"));
                    self.gs.save_toast_t = 120;
                    self.has_save = true;
                }
            }
            MenuAction::Respawn => self.do_respawn(),
            MenuAction::BackToMenu => {
                let w = self.world.read().unwrap();
                let _ = persistence::save_game(&w, &self.gs);
                drop(w);
                self.has_save = true;
                self.gs.screen = Screen::Menu;
                self.gs.overlay = Overlay::None;
                self.audio.set_track(Track::Menu);
                self.start_menu_world();
            }
            MenuAction::ApplyGraphics => {
                self.renderer.bloom_enabled = self.gs.settings.bloom;
                self.renderer.shadows_enabled = self.gs.settings.shadows;
                self.renderer.rebuild_spiral(self.gs.settings.rd);
                self.lod_anchor = None;
                self.lod_building = false;
                self.lod_rx = None;
                self.lod_rd = 0.0;
                if self.gs.screen == Screen::Play {
                    self.ensure_lod(self.gs.player.x, self.gs.player.z);
                } else if self.gs.screen == Screen::Menu {
                    let a = self.menu_scene.anchor();
                    self.ensure_lod(a.x, a.z);
                }
                persistence::save_settings(&self.gs.settings);
            }
            MenuAction::Quit => {
                persistence::save_settings(&self.gs.settings);
                return true;
            }
        }

        let _ = Sfx::Ui;
        let _ = Duration::from_secs(0);
        false
    }

    fn schedule_chunks(&mut self, center_x: f32, center_z: f32, max_enqueue: usize) {
        let pcx = (center_x / CS as f32).floor() as i32;
        let pcz = (center_z / CS as f32).floor() as i32;
        let mut keys: Vec<SecKey> = Vec::new();
        {
            let w = self.world.read().unwrap();
            'outer: for &(dx, dz, _) in &self.renderer.spiral {
                let cx = pcx + dx;
                let cz = pcz + dz;
                if !w.has_chunk(cx, cz) { continue; }
                let mut neighbors_loaded = true;
                'neigh: for nz in -1..=1 {
                    for nx in -1..=1 {
                        if !w.has_chunk(cx + nx, cz + nz) {
                            neighbors_loaded = false;
                            break 'neigh;
                        }
                    }
                }
                if !neighbors_loaded { continue; }
                for cy in 0..NCY as i32 {
                    let k = sec_key(cx, cy, cz);
                    if !self.renderer.sections.contains_key(&k) && !self.mesher.in_flight.contains(&k) {
                        keys.push(k);
                        if keys.len() >= max_enqueue { break 'outer; }
                    }
                }
            }
        }
        for k in keys {
            self.mesher.enqueue(k, self.world_gen);
        }
    }
}

fn ui_virtual_size(win_w: i32, win_h: i32) -> (f32, f32) {
    let scale = (win_h as f32 / 270.0).max(1.0).floor();
    ((win_w as f32 / scale).max(320.0), (win_h as f32 / scale).max(180.0))
}

fn set_cursor_lock(window: &Window, locked: &mut bool, want: bool) {
    if want {
        if window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
            || window.set_cursor_grab(CursorGrabMode::Confined).is_ok()
        {
            window.set_cursor_visible(false);
            *locked = true;
        }
    } else {
        let _ = window.set_cursor_grab(CursorGrabMode::None);
        window.set_cursor_visible(true);
        *locked = false;
    }
}

fn map_key(c: KeyCode) -> Option<Key> {
    Some(match c {
        KeyCode::KeyA => Key::A, KeyCode::KeyD => Key::D, KeyCode::KeyW => Key::W, KeyCode::KeyS => Key::S,
        KeyCode::KeyQ => Key::Q, KeyCode::KeyF => Key::F, KeyCode::KeyE => Key::E, KeyCode::KeyI => Key::I,
        KeyCode::KeyM => Key::M, KeyCode::KeyV => Key::V, KeyCode::KeyC => Key::C, KeyCode::KeyT => Key::T,
        KeyCode::Space => Key::Space, KeyCode::Tab => Key::Tab, KeyCode::Escape => Key::Escape,
        KeyCode::Enter => Key::Enter, KeyCode::F3 => Key::F3, KeyCode::F4 => Key::F4,
        KeyCode::ShiftLeft => Key::ShiftLeft, KeyCode::ShiftRight => Key::ShiftRight,
        KeyCode::Digit0 => Key::Digit0, KeyCode::Digit1 => Key::Digit1, KeyCode::Digit2 => Key::Digit2,
        KeyCode::Digit3 => Key::Digit3, KeyCode::Digit4 => Key::Digit4, KeyCode::Digit5 => Key::Digit5,
        KeyCode::Digit6 => Key::Digit6, KeyCode::Digit7 => Key::Digit7, KeyCode::Digit8 => Key::Digit8,
        KeyCode::Digit9 => Key::Digit9,
        _ => return None,
    })
}
