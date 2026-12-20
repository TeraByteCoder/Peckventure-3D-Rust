//! Alle Soundeffekte (inkl. `Step` für 3D!) + prozeduraler Musik-Tracker.

use crate::engine::audio::{AudioHandle, Bus, FilterKind, Wave};
use crate::engine::Rng;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Track { Menu, Day, Night, Cave, Boss, Victory }

#[derive(Clone, Copy, Debug)]
pub enum Sfx {
    Peck, PeckWood, Clank, Break, Leaves, Hit, Hurt, Flap, Jump, Pickup, Craft,
    Ui, UiHover, Eat, Boom, Roar, Hoot, Screech, Kill, Tongue, Place, Heal, Lvl,
    Shot, Dig, Win, Bird, OwlFar, Fail, Step(bool),
}

struct TrackDef { bpm: f32, root: i32, prog: [(i32, bool); 4], scale: &'static [i32], dens: f32, inst: Wave, pad: f32, bass: Wave, drums: bool, drip: bool }
const TRACK_DEFS: [TrackDef; 6] = [
    TrackDef { bpm: 78.0, root: 62, prog: [(0, true), (9, false), (5, true), (7, true)], scale: &[0, 2, 4, 7, 9], dens: 0.38, inst: Wave::Triangle, pad: 0.025, bass: Wave::Sine, drums: false, drip: false },
    TrackDef { bpm: 92.0, root: 60, prog: [(0, true), (5, true), (9, false), (7, true)], scale: &[0, 2, 4, 7, 9], dens: 0.50, inst: Wave::Triangle, pad: 0.020, bass: Wave::Sine, drums: false, drip: false },
    TrackDef { bpm: 68.0, root: 57, prog: [(0, false), (8, true), (3, true), (10, true)], scale: &[0, 3, 5, 7, 10], dens: 0.30, inst: Wave::Sine, pad: 0.028, bass: Wave::Sine, drums: false, drip: false },
    TrackDef { bpm: 60.0, root: 50, prog: [(0, false), (0, false), (3, true), (10, true)], scale: &[0, 2, 3, 7, 9], dens: 0.18, inst: Wave::Sine, pad: 0.030, bass: Wave::Sine, drums: false, drip: true },
    TrackDef { bpm: 138.0, root: 45, prog: [(0, false), (0, false), (8, true), (10, true)], scale: &[0, 3, 5, 7, 10], dens: 0.45, inst: Wave::Square, pad: 0.0, bass: Wave::Sawtooth, drums: true, drip: false },
    TrackDef { bpm: 100.0, root: 60, prog: [(0, true), (5, true), (7, true), (0, true)], scale: &[0, 2, 4, 7, 9], dens: 0.60, inst: Wave::Square, pad: 0.020, bass: Wave::Sine, drums: true, drip: false },
];

#[inline]
fn mtof(m: i32) -> f32 { 440.0 * 2.0f32.powf((m - 69) as f32 / 12.0) }

pub struct GameAudio {
    pub handle: AudioHandle,
    track: Option<Track>,
    want_track: Track,
    step: usize,
    step_timer: f32,
    phrase: Option<[[Option<i32>; 16]; 4]>,
    phrase_count: u32,
    rng: Rng,
    pub sfx_vol: f32,
    pub music_vol: f32,
}

impl GameAudio {
    pub fn new(handle: AudioHandle) -> Self {
        Self { handle, track: None, want_track: Track::Menu, step: 0, step_timer: 0.0, phrase: None, phrase_count: 0, rng: Rng::new(0x5EED_3D3D), sfx_vol: 0.7, music_vol: 0.45 }
    }
    pub fn apply_vol(&mut self, sfx: f32, music: f32) { self.sfx_vol = sfx; self.music_vol = music; self.handle.set_vol(sfx, music); }
    pub fn set_track(&mut self, t: Track) { self.want_track = t; }

    fn make_phrase(&mut self, tr: &TrackDef) -> [[Option<i32>; 16]; 4] {
        let mut notes = Vec::with_capacity(tr.scale.len() * 2);
        for o in 0..2 { for &s in tr.scale { notes.push(12 + o * 12 + s); } }
        let mut idx = (4 + self.rng.usize(3)) as i32;
        let max_idx = notes.len() as i32 - 1;
        let mut bars = [[None; 16]; 4];
        for bar in &mut bars {
            let mut s = 0;
            while s < 16 {
                if self.rng.chance(tr.dens) || (s == 0 && self.rng.chance(0.7)) {
                    idx = (idx + self.rng.irange(-2, 2)).clamp(0, max_idx);
                    bar[s] = Some(notes[idx as usize]);
                    if self.rng.chance(0.15) && s + 1 < 16 { bar[s + 1] = Some(notes[(idx + 1).clamp(0, max_idx) as usize]); }
                }
                s += 2;
            }
        }
        bars
    }

    pub fn tick(&mut self, dt: f32) {
        if self.track != Some(self.want_track) {
            self.track = Some(self.want_track); self.step = 0; self.step_timer = 0.05; self.phrase = None; self.phrase_count = 0;
        }
        if self.music_vol <= 0.001 { return; }
        let tr = &TRACK_DEFS[self.want_track as usize];
        let sd = 60.0 / tr.bpm / 4.0;
        self.step_timer -= dt;
        while self.step_timer <= 0.0 {
            let delay = (-self.step_timer).max(0.0);
            let s = self.step % 16;
            let bar = (self.step / 16) % 4;
            if s == 0 && bar == 0 {
                if self.phrase.is_none() || self.phrase_count % 2 == 0 { let p = self.make_phrase(tr); self.phrase = Some(p); }
                self.phrase_count = self.phrase_count.wrapping_add(1);
            }
            let (cr, maj) = tr.prog[bar];
            let root = tr.root + cr;
            let third = if maj { 4 } else { 3 };
            if s == 0 {
                self.handle.tone(mtof(root - 12), sd * 14.0, tr.bass, if tr.drums { 0.05 } else { 0.11 }, None, delay, Bus::Music);
                if tr.pad > 0.0 { for iv in [0, third, 7] { let d = self.rng.range(-5.0, 5.0); self.handle.pad(mtof(root + iv), sd * 16.0, tr.pad, delay, d); } }
            }
            if tr.drums {
                if s % 2 == 0 { self.handle.tone(mtof(root - 12 + if s % 8 == 6 { 12 } else { 0 }), sd * 1.6, Wave::Sawtooth, 0.05, None, delay, Bus::Music); }
                if s % 4 == 0 { self.handle.tone(120.0, 0.16, Wave::Sine, 0.45, Some(40.0), delay, Bus::Music); }
                if s % 8 == 4 { self.handle.noise(0.14, 0.22, 1800.0, 0.8, FilterKind::Bandpass, delay, Bus::Music); }
                if s % 2 == 1 { self.handle.noise(0.03, 0.08, 7000.0, 1.0, FilterKind::Highpass, delay, Bus::Music); }
            } else if s == 8 {
                self.handle.tone(mtof(root - 12 + 7), sd * 6.0, tr.bass, 0.06, None, delay, Bus::Music);
            }
            if let Some(phrase) = self.phrase {
                if let Some(n) = phrase[bar][s] {
                    self.handle.tone(mtof(tr.root + n), (sd * 3.0).max(0.3), tr.inst, if tr.drums { 0.035 } else { 0.07 }, None, delay, Bus::MusicEcho);
                }
            }
            if tr.drip && self.rng.chance(0.05) {
                let sc = *self.rng.pick(tr.scale);
                self.handle.tone(mtof(tr.root + 36 + sc), 0.25, Wave::Sine, 0.03, None, delay, Bus::MusicEcho);
            }
            self.step_timer += sd; self.step += 1;
        }
    }

    pub fn play(&mut self, sfx: Sfx) {
        if self.sfx_vol <= 0.001 { return; }
        let h = &self.handle;
        let r = self.rng.next_f32();
        match sfx {
            Sfx::Peck => { h.noise(0.035, 0.55, 1900.0 + r * 900.0, 4.0, FilterKind::Bandpass, 0.0, Bus::Sfx); h.tone(760.0 + r * 200.0, 0.03, Wave::Square, 0.05, Some(420.0), 0.0, Bus::Sfx); }
            Sfx::PeckWood => { h.noise(0.05, 0.6, 1100.0 + r * 400.0, 5.0, FilterKind::Bandpass, 0.0, Bus::Sfx); h.tone(520.0 + r * 80.0, 0.045, Wave::Triangle, 0.18, Some(300.0), 0.0, Bus::Sfx); }
            Sfx::Clank => { h.tone(1500.0, 0.09, Wave::Square, 0.07, Some(1300.0), 0.0, Bus::Sfx); h.noise(0.06, 0.3, 4000.0, 3.0, FilterKind::Bandpass, 0.0, Bus::Sfx); }
            Sfx::Break => { h.noise(0.14, 0.5, 700.0, 0.8, FilterKind::Lowpass, 0.0, Bus::Sfx); h.tone(180.0, 0.08, Wave::Triangle, 0.15, Some(90.0), 0.0, Bus::Sfx); }
            Sfx::Leaves => { h.noise(0.2, 0.25, 3000.0, 0.6, FilterKind::Highpass, 0.0, Bus::Sfx); }
            Sfx::Hit => { h.noise(0.07, 0.6, 700.0, 1.5, FilterKind::Bandpass, 0.0, Bus::Sfx); h.tone(240.0, 0.1, Wave::Square, 0.12, Some(90.0), 0.0, Bus::Sfx); }
            Sfx::Hurt => { h.tone(520.0, 0.22, Wave::Sawtooth, 0.12, Some(140.0), 0.0, Bus::Sfx); h.noise(0.1, 0.3, 500.0, 1.0, FilterKind::Bandpass, 0.0, Bus::Sfx); }
            Sfx::Flap => { h.noise(0.13, 0.38, 420.0 + r * 100.0, 0.7, FilterKind::Lowpass, 0.0, Bus::Sfx); }
            Sfx::Jump => { h.tone(330.0, 0.09, Wave::Triangle, 0.13, Some(620.0), 0.0, Bus::Sfx); }
            Sfx::Pickup => { h.tone(990.0, 0.05, Wave::Square, 0.05, None, 0.0, Bus::Sfx); h.tone(1480.0, 0.07, Wave::Square, 0.05, None, 0.05, Bus::Sfx); }
            Sfx::Craft => { for (i, f) in [523.0, 659.0, 784.0, 1046.0].iter().enumerate() { h.tone(*f, 0.12, Wave::Triangle, 0.13, None, i as f32 * 0.06, Bus::Sfx); } }
            Sfx::Ui => { h.tone(640.0, 0.04, Wave::Triangle, 0.18, Some(520.0), 0.0, Bus::Sfx); h.noise(0.02, 0.2, 2500.0, 3.0, FilterKind::Bandpass, 0.0, Bus::Sfx); }
            Sfx::UiHover => { h.tone(900.0, 0.02, Wave::Triangle, 0.05, None, 0.0, Bus::Sfx); }
            Sfx::Eat => { for i in 0..3 { h.noise(0.05, 0.35, 900.0 + i as f32 * 200.0, 2.0, FilterKind::Bandpass, i as f32 * 0.09, Bus::Sfx); } }
            Sfx::Boom => { h.tone(130.0, 0.5, Wave::Sine, 0.5, Some(35.0), 0.0, Bus::Sfx); h.noise(0.4, 0.5, 300.0, 0.7, FilterKind::Lowpass, 0.0, Bus::Sfx); }
            Sfx::Roar => { h.tone(90.0, 1.1, Wave::Sawtooth, 0.22, Some(45.0), 0.0, Bus::Sfx); h.tone(95.0, 1.1, Wave::Square, 0.1, Some(48.0), 0.0, Bus::Sfx); h.noise(1.0, 0.35, 350.0, 0.6, FilterKind::Lowpass, 0.0, Bus::Sfx); }
            Sfx::Hoot => { h.tone(330.0, 0.35, Wave::Sine, 0.3, Some(300.0), 0.0, Bus::Sfx); h.tone(310.0, 0.5, Wave::Sine, 0.3, Some(260.0), 0.4, Bus::Sfx); }
            Sfx::Screech => { h.tone(1800.0, 0.5, Wave::Sawtooth, 0.09, Some(900.0), 0.0, Bus::Sfx); h.noise(0.4, 0.2, 3000.0, 2.0, FilterKind::Bandpass, 0.0, Bus::Sfx); }
            Sfx::Kill => { h.tone(420.0, 0.16, Wave::Square, 0.08, Some(110.0), 0.0, Bus::Sfx); h.noise(0.1, 0.3, 1500.0, 1.0, FilterKind::Bandpass, 0.0, Bus::Sfx); }
            Sfx::Tongue => { h.tone(1300.0, 0.07, Wave::Sine, 0.12, Some(700.0), 0.0, Bus::Sfx); }
            Sfx::Place => { h.noise(0.05, 0.45, 900.0, 2.0, FilterKind::Bandpass, 0.0, Bus::Sfx); h.tone(200.0, 0.05, Wave::Triangle, 0.12, Some(140.0), 0.0, Bus::Sfx); }
            Sfx::Heal => { for (i, f) in [660.0, 880.0, 1100.0].iter().enumerate() { h.tone(*f, 0.1, Wave::Sine, 0.1, None, i as f32 * 0.05, Bus::Sfx); } }
            Sfx::Lvl => { for (i, f) in [392.0, 523.0, 659.0, 784.0, 1046.0].iter().enumerate() { h.tone(*f, 0.18, Wave::Square, 0.06, None, i as f32 * 0.08, Bus::Sfx); } }
            Sfx::Shot => { h.noise(0.08, 0.3, 2500.0, 1.5, FilterKind::Bandpass, 0.0, Bus::Sfx); h.tone(900.0, 0.06, Wave::Triangle, 0.05, Some(500.0), 0.0, Bus::Sfx); }
            Sfx::Dig => { h.noise(0.12, 0.25, 250.0, 0.8, FilterKind::Lowpass, 0.0, Bus::Sfx); }
            Sfx::Win => { for (i, f) in [523.0, 659.0, 784.0, 1046.0, 784.0, 1046.0, 1318.0].iter().enumerate() { h.tone(*f, 0.25, Wave::Square, 0.07, None, i as f32 * 0.14, Bus::Sfx); } }
            Sfx::Bird => { let base = 2600.0 + r * 900.0; let n = 2 + (r * 4.0) as usize; for i in 0..n { h.tone(base + if i % 2 != 0 { 400.0 } else { 0.0 }, 0.07, Wave::Sine, 0.035, Some(base + 900.0), i as f32 * 0.11, Bus::Sfx); } }
            Sfx::OwlFar => { h.tone(300.0, 0.3, Wave::Sine, 0.05, Some(280.0), 0.0, Bus::Sfx); h.tone(290.0, 0.45, Wave::Sine, 0.05, Some(250.0), 0.45, Bus::Sfx); }
            Sfx::Fail => { h.tone(200.0, 0.12, Wave::Square, 0.08, Some(120.0), 0.0, Bus::Sfx); }
            Sfx::Step(hard) => { h.noise(0.035, if hard { 0.22 } else { 0.16 }, if hard { 1400.0 + r * 300.0 } else { 650.0 + r * 200.0 }, 2.0, FilterKind::Bandpass, 0.0, Bus::Sfx); }
        }
    }
}
