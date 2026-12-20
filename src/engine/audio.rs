//! Ultraleichter prozeduraler Echtzeit-Synth (identisch zu 2D-Rust-Version, inkl. Wald-Echo).

use std::f32::consts::TAU;
use std::sync::mpsc::{self, Sender};

#[derive(Clone, Copy, Debug)]
pub enum Wave { Sine, Square, Triangle, Sawtooth }
#[derive(Clone, Copy, Debug)]
pub enum FilterKind { Lowpass, Bandpass, Highpass }
#[derive(Clone, Copy, Debug)]
pub enum Bus { Sfx, Music, MusicEcho }

#[derive(Clone, Copy, Debug)]
pub enum VoiceSpec {
    Tone { freq: f32, dur: f32, wave: Wave, vol: f32, slide: Option<f32>, delay: f32, bus: Bus, detune_cents: f32, pad_env: bool },
    Noise { dur: f32, vol: f32, freq: f32, q: f32, filter: FilterKind, delay: f32, bus: Bus },
}

pub enum AudioCmd { Play(VoiceSpec), SetVol { sfx: f32, music: f32 } }

#[derive(Clone)]
pub struct AudioHandle { tx: Option<Sender<AudioCmd>> }

impl AudioHandle {
    pub fn dummy() -> Self { Self { tx: None } }
    pub fn set_vol(&self, sfx: f32, music: f32) {
        if let Some(tx) = &self.tx { let _ = tx.send(AudioCmd::SetVol { sfx, music }); }
    }
    pub fn tone(&self, freq: f32, dur: f32, wave: Wave, vol: f32, slide: Option<f32>, delay: f32, bus: Bus) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(AudioCmd::Play(VoiceSpec::Tone { freq, dur, wave, vol, slide, delay, bus, detune_cents: 0.0, pad_env: false }));
        }
    }
    pub fn pad(&self, freq: f32, dur: f32, vol: f32, delay: f32, detune_cents: f32) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(AudioCmd::Play(VoiceSpec::Tone { freq, dur, wave: Wave::Triangle, vol, slide: None, delay, bus: Bus::Music, detune_cents, pad_env: true }));
        }
    }
    pub fn noise(&self, dur: f32, vol: f32, freq: f32, q: f32, filter: FilterKind, delay: f32, bus: Bus) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(AudioCmd::Play(VoiceSpec::Noise { dur, vol, freq, q, filter, delay, bus }));
        }
    }
}

struct Biquad { b0: f32, b1: f32, b2: f32, a1: f32, a2: f32, x1: f32, x2: f32, y1: f32, y2: f32 }
impl Biquad {
    fn new(kind: FilterKind, freq: f32, q: f32, sr: f32) -> Self {
        let f = freq.clamp(20.0, sr * 0.45);
        let w0 = TAU * f / sr;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q.max(0.1));
        let (b0, b1, b2) = match kind {
            FilterKind::Lowpass => ((1.0 - cos_w) * 0.5, 1.0 - cos_w, (1.0 - cos_w) * 0.5),
            FilterKind::Highpass => ((1.0 + cos_w) * 0.5, -(1.0 + cos_w), (1.0 + cos_w) * 0.5),
            FilterKind::Bandpass => (alpha, 0.0, -alpha),
        };
        let a0 = 1.0 + alpha;
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: -2.0 * cos_w / a0, a2: (1.0 - alpha) / a0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1; self.x1 = x; self.y2 = self.y1; self.y1 = y; y
    }
}

struct ActiveVoice { spec: VoiceSpec, delay_left: i32, pos: usize, total: usize, phase: f32, seed: u32, filter: Option<Biquad> }

struct Synth {
    sr: f32, sfx_vol: f32, mus_vol: f32, voices: Vec<ActiveVoice>,
    echo_buf: Vec<f32>, echo_idx: usize, echo_lp: Biquad, rx: mpsc::Receiver<AudioCmd>, rng: u32,
}

impl Synth {
    fn new(sr: f32, rx: mpsc::Receiver<AudioCmd>) -> Self {
        Self {
            sr, sfx_vol: 0.7, mus_vol: 0.45 * 0.55, voices: Vec::with_capacity(64),
            echo_buf: vec![0.0; (sr * 0.33).max(64.0) as usize], echo_idx: 0,
            echo_lp: Biquad::new(FilterKind::Lowpass, 2200.0, 0.707, sr), rx, rng: 0xBEEF_1337,
        }
    }
    fn drain(&mut self) {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                AudioCmd::SetVol { sfx, music } => { self.sfx_vol = sfx.clamp(0.0, 1.0); self.mus_vol = music.clamp(0.0, 1.0) * 0.55; }
                AudioCmd::Play(spec) => {
                    if self.voices.len() >= 96 { self.voices.remove(0); }
                    self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let (delay, dur, filter) = match spec {
                        VoiceSpec::Tone { delay, dur, .. } => (delay, dur, None),
                        VoiceSpec::Noise { delay, dur, freq, q, filter, .. } => (delay, dur, Some(Biquad::new(filter, freq, q, self.sr))),
                    };
                    self.voices.push(ActiveVoice { spec, delay_left: (delay.max(0.0) * self.sr) as i32, pos: 0, total: ((dur.max(0.005) + 0.015) * self.sr) as usize, phase: 0.0, seed: self.rng, filter });
                }
            }
        }
    }
    #[inline]
    fn next_sample(&mut self) -> f32 {
        let (mut sfx, mut mus, mut echo_in) = (0.0f32, 0.0f32, 0.0f32);
        let sr = self.sr;
        let mut i = 0;
        while i < self.voices.len() {
            let v = &mut self.voices[i];
            if v.delay_left > 0 { v.delay_left -= 1; i += 1; continue; }
            if v.pos >= v.total { self.voices.swap_remove(i); continue; }
            let t = v.pos as f32 / sr;
            let (sample, bus) = match v.spec {
                VoiceSpec::Tone { freq, dur, wave, vol, slide, bus, detune_cents, pad_env, .. } => {
                    let p = (t / dur.max(0.005)).min(1.0);
                    let f0 = if detune_cents != 0.0 { freq * 2.0f32.powf(detune_cents / 1200.0) } else { freq };
                    let f = slide.map_or(f0, |tgt| f0 * (tgt.max(20.0) / f0.max(20.0)).powf(p));
                    v.phase = (v.phase + f / sr).fract();
                    let raw = match wave {
                        Wave::Sine => (v.phase * TAU).sin(),
                        Wave::Square => if v.phase < 0.5 { 1.0 } else { -1.0 },
                        Wave::Triangle => 1.0 - 4.0 * (v.phase - 0.5).abs(),
                        Wave::Sawtooth => 2.0 * v.phase - 1.0,
                    };
                    let env = if pad_env {
                        let atk = dur * 0.3;
                        if t < atk { t / atk.max(0.005) } else { ((dur - t) / (dur * 0.7).max(0.005)).clamp(0.0, 1.0) }
                    } else if t < 0.005 { t / 0.005 } else { (1.0 - ((t - 0.005) / (dur - 0.005).max(0.005)).clamp(0.0, 1.0)).powi(2) };
                    (raw * vol * env, bus)
                }
                VoiceSpec::Noise { dur, vol, bus, .. } => {
                    v.seed = v.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let n = (v.seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
                    let f = v.filter.as_mut().map_or(n, |b| b.process(n));
                    (f * vol * (1.0 - (t / dur.max(0.005)).clamp(0.0, 1.0)).powi(2), bus)
                }
            };
            v.pos += 1;
            match bus { Bus::Sfx => sfx += sample, Bus::Music => mus += sample, Bus::MusicEcho => { mus += sample; echo_in += sample; } }
            i += 1;
        }
        let d = self.echo_buf[self.echo_idx];
        let lp = self.echo_lp.process(d);
        self.echo_buf[self.echo_idx] = echo_in + lp * 0.32;
        self.echo_idx = (self.echo_idx + 1) % self.echo_buf.len();
        ((sfx * self.sfx_vol + (mus + lp * 0.7) * self.mus_vol) * 0.9).clamp(-0.98, 0.98)
    }
}

#[cfg(feature = "audio")]
pub struct AudioOutput { pub handle: AudioHandle, _stream: Option<cpal::Stream> }
#[cfg(feature = "audio")]
impl AudioOutput {
    pub fn start() -> Self {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let (tx, rx) = mpsc::channel();
        let Some(dev) = cpal::default_host().default_output_device() else { return Self { handle: AudioHandle::dummy(), _stream: None }; };
        let Ok(cfg) = dev.default_output_config() else { return Self { handle: AudioHandle::dummy(), _stream: None }; };
        let sr = cfg.sample_rate().0 as f32;
        let ch = cfg.channels() as usize;
        let mut synth = Synth::new(sr, rx);
        let st = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&cfg.into(), move |data: &mut [f32], _| { synth.drain(); for fr in data.chunks_mut(ch) { let s = synth.next_sample(); for c in fr { *c = s; } } }, |_| {}, None),
            cpal::SampleFormat::I16 => dev.build_output_stream(&cfg.into(), move |data: &mut [i16], _| { synth.drain(); for fr in data.chunks_mut(ch) { let s = (synth.next_sample() * i16::MAX as f32) as i16; for c in fr { *c = s; } } }, |_| {}, None),
            _ => return Self { handle: AudioHandle::dummy(), _stream: None },
        };
        if let Ok(s) = st { if s.play().is_ok() { return Self { handle: AudioHandle { tx: Some(tx) }, _stream: Some(s) }; } }
        Self { handle: AudioHandle::dummy(), _stream: None }
    }
}
#[cfg(not(feature = "audio"))]
pub struct AudioOutput { pub handle: AudioHandle }
#[cfg(not(feature = "audio"))]
impl AudioOutput { pub fn start() -> Self { Self { handle: AudioHandle::dummy() } } }
