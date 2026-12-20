//! Haupt-App-Loop: `winit` + `glutin` OpenGL 3.3 Core + Asynchroner Multi-Thread Greedy-Mesher + Audio + Gamepad.

use crate::audio_game::{GameAudio, Sfx, Track};
use crate::data::icons::IconAtlas;
use crate::data::textures::TextureAtlas;
use crate::engine::audio::AudioOutput;
use crate::engine::gl_ui::GlUi;
use crate::engine::{Color, Font, Input, Key};
use crate::game::{GameState, Overlay, Screen};
use crate::gfx::menu_scene::MenuScene;
use crate::gfx::{GlRenderer, SpriteInstance};
use crate::persistence;
use crate::ui::hud::{draw_hud, HudPerf};
use crate::ui::inventory::{draw_inventory, draw_map, draw_shop};
use crate::ui::screens::{
    draw_achievements, draw_controls, draw_death, draw_loading, draw_main_menu, draw_options,
    draw_pause, draw_win, MenuAction,
};
use crate::world::mesher::{build_section, SectionMesh, TexLookup};
use crate::world::{sec_coords, sec_key, World, CS, NCX, NCY, NCZ};
use glam::{Mat4, Vec3};
use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext, Version};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin::prelude::GlSurface;
use glutin_winit::DisplayBuilder;
use winit::raw_window_handle::HasWindowHandle;
use std::collections::HashSet;
use std::num::NonZeroU32;
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};

struct AsyncMesher {
    job_tx: mpsc::Sender<(usize, u64)>,
    res_rx: mpsc::Receiver<(usize, u64, SectionMesh)>,
    in_flight: HashSet<usize>,
}

impl AsyncMesher {
    fn new(world: Arc<RwLock<World>>, tex: Arc<TexLookup>) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<(usize, u64)>();
        let (res_tx, res_rx) = mpsc::channel::<(usize, u64, SectionMesh)>();
        let shared_rx = Arc::new(Mutex::new(job_rx));
        let n_workers = std::thread::available_parallelism()
            .map(|n| n.get() / 3)
            .unwrap_or(2)
            .clamp(2, 4);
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
        Self { job_tx, res_rx, in_flight: HashSet::new() }
    }

    fn enqueue(&mut self, key: usize, gen: u64) {
        if self.in_flight.insert(key) {
            let _ = self.job_tx.send((key, gen));
        }
    }

    fn drain_uploads(&mut self, gl: &glow::Context, renderer: &mut GlRenderer, cur_gen: u64, budget_ms: f32) -> usize {
        let t0 = Instant::now();
        let mut uploaded = 0usize;
        while let Ok((key, gen, mesh)) = self.res_rx.try_recv() {
            self.in_flight.remove(&key);
            if gen != cur_gen { continue; }
            renderer.upload_section(gl, key, mesh);
            uploaded += 1;
            if t0.elapsed().as_secs_f32() * 1000.0 > budget_ms {
                break;
            }
        }
        uploaded
    }
}

enum GenPhase {
    Idle,
    Running(mpsc::Receiver<World>),
    WarmingChunks,
}

struct AppState {
    window: Window,
    gl_surface: Surface<WindowSurface>,
    gl_ctx: PossiblyCurrentContext,
    gl: Arc<glow::Context>,
    renderer: GlRenderer,
    ui: GlUi,
    icons: IconAtlas,
    menu_scene: MenuScene,
    world: Arc<RwLock<World>>,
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
            .with_title("Peckventure 3D (Rust / OpenGL 3.3)")
            .with_inner_size(LogicalSize::new(1280.0, 720.0));
        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_depth_size(24);
        let display_builder = DisplayBuilder::new().with_window_attributes(Some(attrs));
        let (window, gl_config) = display_builder
            .build(event_loop, template, |configs| {
                configs.reduce(|acc, c| if c.num_samples() < acc.num_samples() { c } else { acc }).unwrap()
            })
            .expect("OpenGL-Fenster fehlgeschlagen");
        let window = window.expect("Kein Fenster erstellt");
        let raw_handle = window.window_handle().ok().map(|h| h.as_raw());
        let gl_display = gl_config.display();

        let ctx_attrs = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(raw_handle);
        let not_current = unsafe {
            gl_display.create_context(&gl_config, &ctx_attrs).expect("GL 3.3 Context fehlgeschlagen")
        };
        let sz = window.inner_size();
        let win_w = sz.width.max(1) as i32;
        let win_h = sz.height.max(1) as i32;
        let surf_attrs = SurfaceAttributesBuilder::<WindowSurface>::new()
            .build(raw_handle.unwrap(), NonZeroU32::new(win_w as u32).unwrap(), NonZeroU32::new(win_h as u32).unwrap());
        let gl_surface = unsafe {
            gl_display.create_window_surface(&gl_config, &surf_attrs).expect("GL Surface fehlgeschlagen")
        };
        let gl_ctx = not_current.make_current(&gl_surface).expect("GL make_current fehlgeschlagen");
        let _ = gl_surface.set_swap_interval(&gl_ctx, SwapInterval::Wait(NonZeroU32::new(1).unwrap()));

        let gl = unsafe {
            Arc::new(glow::Context::from_loader_function_cstr(|s| gl_display.get_proc_address(s) as *const _))
        };

        let tex_atlas = TextureAtlas::build();
        let tex_lookup = Arc::new(TexLookup::from_atlas(&tex_atlas));
        let icons = IconAtlas::build(&tex_atlas);
        let font = Font::new();
        let mut renderer = GlRenderer::new(&gl, &tex_atlas, &icons, win_w, win_h);
        let ui = GlUi::new(&gl, font);
        let menu_scene = MenuScene::new();

        let settings = persistence::load_settings();
        renderer.bloom_enabled = settings.bloom;
        renderer.shadows_enabled = settings.shadows;
        renderer.rebuild_spiral(settings.rd);

        let empty_world = World::empty();
        let gs = GameState::new(&empty_world, settings);
        let world = Arc::new(RwLock::new(empty_world));
        let mesher = AsyncMesher::new(Arc::clone(&world), tex_lookup);

        let audio_out = AudioOutput::start();
        let mut audio = GameAudio::new(audio_out.handle.clone());
        audio.apply_vol(gs.settings.sfx, gs.settings.music);
        audio.set_track(Track::Menu);

        self.state = Some(AppState {
            window,
            gl_surface,
            gl_ctx,
            gl,
            renderer,
            ui,
            icons,
            menu_scene,
            world,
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
        });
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
                st.win_w = sz.width.max(1) as i32;
                st.win_h = sz.height.max(1) as i32;
                st.gl_surface.resize(
                    &st.gl_ctx,
                    NonZeroU32::new(st.win_w as u32).unwrap(),
                    NonZeroU32::new(st.win_h as u32).unwrap(),
                );
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (vw, vh) = ui_virtual_size(st.win_w, st.win_h);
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
    fn start_new_world(&mut self) {
        self.gs.screen = Screen::Loading;
        self.gs.overlay = Overlay::None;
        let seed = (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() ^ (d.as_secs() as u32))
            .unwrap_or(1337))
            .max(1);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let w = World::generate(seed);
            let _ = tx.send(w);
        });
        self.gen_phase = GenPhase::Running(rx);
        self.world_gen = self.world_gen.wrapping_add(1);
        self.renderer.clear_sections(&self.gl);
        self.mesher.in_flight.clear();
    }

    fn continue_saved_world(&mut self) {
        let mut w = self.world.write().unwrap();
        let mut gs_new = GameState::new(&w, self.gs.settings.clone());
        match persistence::load_game(&mut w, &mut gs_new) {
            Ok(()) => {
                self.renderer.upload_map(&self.gl, &w.build_map_rgba());
                gs_new.map_dirty = false;
                gs_new.screen = Screen::Loading;
                self.gs = gs_new;
                self.world_gen = self.world_gen.wrapping_add(1);
                self.renderer.clear_sections(&self.gl);
                self.mesher.in_flight.clear();
                self.gen_phase = GenPhase::WarmingChunks;
            }
            Err(e) => {
                eprintln!("Laden fehlgeschlagen: {}", e);
                drop(w);
                self.start_new_world();
            }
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
        if self.gs.screen == Screen::Loading {
            match &mut self.gen_phase {
                GenPhase::Running(rx) => {
                    if let Ok(new_w) = rx.try_recv() {
                        let map_rgba = new_w.build_map_rgba();
                        self.renderer.upload_map(&self.gl, &map_rgba);
                        self.gs = GameState::new(&new_w, self.gs.settings.clone());
                        self.gs.screen = Screen::Loading;
                        self.gs.map_dirty = false;
                        *self.world.write().unwrap() = new_w;
                        self.gen_phase = GenPhase::WarmingChunks;
                    }
                }
                GenPhase::WarmingChunks => {
                    load_label = "Chunks werden gebaut (Greedy Meshing)...";
                    self.schedule_chunks(24);
                    self.mesher.drain_uploads(&self.gl, &mut self.renderer, self.world_gen, 8.0);
                    let prog = self.renderer.pending_near(self.gs.player.x, self.gs.player.z);
                    load_prog = 0.4 + prog * 0.6;
                    if prog >= 0.99 {
                        self.gen_phase = GenPhase::Idle;
                        self.gs.screen = Screen::Play;
                        self.gs.title_card("Peckventure 3D", "Klopfe an einen Stamm, um Holz zu sammeln.", Color::hex("#ffe08a"));
                        self.audio.set_track(Track::Day);
                    }
                }
                GenPhase::Idle => {}
            }
        }

        // Fixed 60 Hz Spiel-Update
        let mut view = Mat4::IDENTITY;
        let mut proj = Mat4::IDENTITY;
        let mut cam_pos = Vec3::ZERO;
        if self.gs.screen == Screen::Play {
            self.acc += dt_raw;
            let step = 1.0 / 60.0;
            while self.acc >= step {
                self.acc -= step;
                let mut w = self.world.write().unwrap();
                self.gs.tick_main(&mut w, &self.input, step);
                self.input.end_tick();
                if !w.dirty.is_empty() {
                    let dirty_keys: Vec<usize> = w.dirty.drain().collect();
                    drop(w);
                    for k in dirty_keys {
                        self.mesher.enqueue(k, self.world_gen);
                    }
                }
            }

            // Asynchrone Chunks planen & hochladen
            self.schedule_chunks(6);
            self.mesher.drain_uploads(&self.gl, &mut self.renderer, self.world_gen, 3.5);
            self.gc_tick = self.gc_tick.wrapping_add(1);
            if self.gc_tick % 60 == 0 {
                self.renderer.gc_far_sections(&self.gl, self.gs.player.x, self.gs.player.z);
            }

            // Minimap aktualisieren falls nötig
            if self.gs.map_dirty && self.gc_tick % 30 == 0 {
                let rgba = self.world.read().unwrap().build_map_rgba();
                self.renderer.upload_map(&self.gl, &rgba);
                self.gs.map_dirty = false;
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
            self.renderer.resize_fbo(&self.gl, (self.win_w as f32 * scale) as i32, (self.win_h as f32 * scale) as i32);

            // 3D-Szene vorbereiten
            self.renderer.set_time(self.gs.time, self.gs.weather.dark);
            self.renderer.push_clouds();
            let sun = self.renderer.sun_info;
            {
                let w = self.world.read().unwrap();
                crate::game::player::emit_player_visual(&mut self.gs, &w, &sun, &mut self.renderer.box_opaque, &mut self.renderer.box_trans);
                crate::game::enemies::emit_enemies_and_npc(&mut self.gs, &w, &sun, &mut self.renderer.box_opaque, &mut self.renderer.box_trans);
                crate::game::bosses::emit_boss(&mut self.gs, &w, &sun, &mut self.renderer.box_opaque, &mut self.renderer.box_trans);
                self.gs.emit_particles_boxes(&mut self.renderer.box_opaque, &mut self.renderer.box_trans);

                let (cp, v, p) = crate::game::player::compute_camera(&self.gs, self.win_w as f32 / self.win_h.max(1) as f32);
                cam_pos = cp;
                view = v;
                proj = p;
                crate::game::weather::emit_rain(&self.gs, &w, cam_pos, self.renderer.time, &mut self.renderer.box_trans);

                // Zielrahmen
                if let Some(crate::game::AimTarget::Block { x, y, z, .. }) = self.gs.player.target {
                    self.renderer.push_outline(x, y, z, [1.0, 0.9, 0.5], 0.85);
                }

                // Item-Drop-Sprites
                for d in &self.gs.drops {
                    if let Some(uv) = self.icons.map.get(d.id.as_str()) {
                        self.renderer.sprites.push(SpriteInstance {
                            pos_scale: [d.x, d.y + 0.14 + (d.bob).sin() * 0.06, d.z, 0.34],
                            uv: [uv.u0, uv.v0, uv.u1, uv.v1],
                            col: [1.0, 1.0, 1.0, 1.0],
                        });
                    }
                }

                let underwater = crate::game::physics::head_in_water(&w, cam_pos.x, cam_pos.y, cam_pos.z);
                drop(w);
                self.renderer.render(
                    &self.gl,
                    dt_raw,
                    self.win_w,
                    self.win_h,
                    cam_pos,
                    view,
                    proj,
                    underwater,
                    self.gs.weather.flash,
                    self.gs.flash,
                );
            }
        } else if self.gs.screen == Screen::Menu {
            self.renderer.resize_fbo(&self.gl, self.win_w, self.win_h);
            self.menu_scene.render(&self.gl, &mut self.renderer, dt_raw, self.win_w, self.win_h);
        }

        // Audio abspielen
        self.audio.apply_vol(self.gs.settings.sfx, self.gs.settings.music);
        for s in self.gs.sfx.drain(..) {
            self.audio.play(s);
        }
        self.audio.tick(dt_raw);

        // 2D-GPU-UI rendern
        let (vw, vh) = ui_virtual_size(self.win_w, self.win_h);
        self.ui.begin(vw, vh);
        let mut action = MenuAction::None;
        match self.gs.screen {
            Screen::Loading => {
                draw_loading(&mut self.ui, load_label, load_prog);
            }
            Screen::Menu => {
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
                        Overlay::Inv => draw_inventory(&mut self.ui, &self.input, &self.renderer, &self.icons, &mut self.gs),
                        Overlay::Shop => draw_shop(&mut self.ui, &self.input, &self.renderer, &self.icons, &mut self.gs),
                        Overlay::Map => draw_map(&mut self.ui, &self.input, &self.renderer, &mut self.gs),
                        Overlay::Pause => action = draw_pause(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Opts => action = draw_options(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Ctrl => draw_controls(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Ach => draw_achievements(&mut self.ui, &self.input, &mut self.gs),
                        Overlay::Win => action = draw_win(&mut self.ui, &self.input, &mut self.gs),
                    }
                }
            }
        }
        self.ui.flush(&self.gl, self.win_w, self.win_h);
        if self.gs.screen != Screen::Play {
            self.input.end_tick();
        }
        let _ = cam_pos;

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
            MenuAction::Respawn => {
                let w = self.world.read().unwrap();
                crate::game::player::respawn(&mut self.gs, &w);
            }
            MenuAction::BackToMenu => {
                let w = self.world.read().unwrap();
                let _ = persistence::save_game(&w, &self.gs);
                self.has_save = true;
                self.gs.screen = Screen::Menu;
                self.gs.overlay = Overlay::None;
                self.audio.set_track(Track::Menu);
            }
            MenuAction::ApplyGraphics => {
                self.renderer.bloom_enabled = self.gs.settings.bloom;
                self.renderer.shadows_enabled = self.gs.settings.shadows;
                self.renderer.rebuild_spiral(self.gs.settings.rd);
                persistence::save_settings(&self.gs.settings);
            }
            MenuAction::Quit => {
                persistence::save_settings(&self.gs.settings);
                return true;
            }
        }

        let _ = self.gl_surface.swap_buffers(&self.gl_ctx);
        let _ = Sfx::Ui;
        let _ = Duration::from_secs(0);
        false
    }

    fn schedule_chunks(&mut self, max_enqueue: usize) {
        let pcx = (self.gs.player.x / CS as f32).floor() as i32;
        let pcz = (self.gs.player.z / CS as f32).floor() as i32;
        let mut count = 0usize;
        for &(dx, dz, _) in &self.renderer.spiral {
            let cx = pcx + dx;
            let cz = pcz + dz;
            if cx < 0 || cz < 0 || cx >= NCX as i32 || cz >= NCZ as i32 { continue; }
            for cy in 0..NCY {
                let k = sec_key(cx as usize, cy, cz as usize);
                if !self.renderer.sections.contains_key(&k) && !self.mesher.in_flight.contains(&k) {
                    self.mesher.enqueue(k, self.world_gen);
                    count += 1;
                    if count >= max_enqueue { return; }
                }
            }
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
        KeyCode::Enter => Key::Enter, KeyCode::F3 => Key::F3,
        KeyCode::ShiftLeft => Key::ShiftLeft, KeyCode::ShiftRight => Key::ShiftRight,
        KeyCode::Digit0 => Key::Digit0, KeyCode::Digit1 => Key::Digit1, KeyCode::Digit2 => Key::Digit2,
        KeyCode::Digit3 => Key::Digit3, KeyCode::Digit4 => Key::Digit4, KeyCode::Digit5 => Key::Digit5,
        KeyCode::Digit6 => Key::Digit6, KeyCode::Digit7 => Key::Digit7, KeyCode::Digit8 => Key::Digit8,
        KeyCode::Digit9 => Key::Digit9,
        _ => return None,
    })
}
