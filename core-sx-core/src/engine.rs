//! Instrument-mode engine (port of `prepareComputerLayer` / `triggerComputerPad` / DAW + SPD note handling).
//! `Mixer` is the real-time part (no allocation-heavy work, no I/O) and renders interleaved f32;
//! `PadBank` owns assignments, edits, decoded / baked caches and turns hits into voices.
//! The same code is driven by the audio-device callback in `audio_out` and by offline tests.
use crate::decode::decode_file;
use crate::edit::{edit_range, render_modulated_buffer};
use crate::fx::{bake_fx, fx_signature, has_active_fx, AudioBuf, FxSlot};
use crate::models::WaveformEditState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub const PAD_COUNT: usize = 10;   // PAD 1-9 + KICK
pub const MAX_VOICES: usize = 128;
fn clamp(n: f64, lo: f64, hi: f64) -> f64 { lo.max(hi.min(n)) }
fn js_round(x: f64) -> f64 { (x + 0.5).floor() }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer { Main, Sub }
impl Layer { pub fn as_str(self) -> &'static str { match self { Layer::Main => "main", Layer::Sub => "sub" } } }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PadLayerCfg {
    #[serde(skip_serializing_if = "Option::is_none", default)] pub file_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)] pub file_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)] pub source_id: Option<String>,
    pub volume: f64, pub pan: f64,
    #[serde(skip_serializing_if = "Option::is_none", default)] pub fx: Option<Vec<FxSlot>>,
}
impl Default for PadLayerCfg { fn default() -> Self { Self { file_path: None, file_name: None, source_id: None, volume: 100.0, pan: 0.0, fx: None } } }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PadAssignment {
    pub main: PadLayerCfg, pub sub: PadLayerCfg, pub midi_note: i32,
    #[serde(skip_serializing_if = "Option::is_none", default)] pub midi_channel: Option<i32>,
}
pub fn default_assignments() -> Vec<PadAssignment> {
    (0..PAD_COUNT).map(|i| PadAssignment { main: PadLayerCfg::default(), sub: PadLayerCfg::default(), midi_note: 36 + i as i32, midi_channel: None }).collect()
}
pub fn pad_label(i: usize) -> String { if i == 9 { "KICK".into() } else { format!("{}", i + 1) } }

// ------------------------------- real-time mixer -------------------------------
#[derive(Debug)]
pub struct Prepared { pub buf: Arc<AudioBuf>, pub start_frame: f64, pub end_frame: f64, pub gain: f32, pub pan: f32 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Routing { Stereo, PerPad }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetronomeRoute {
    Pair(usize),
    Mono(usize),
}

impl Default for MetronomeRoute {
    fn default() -> Self {
        Self::Pair(0)
    }
}

impl MetronomeRoute {
    pub fn parse(spec: &str) -> Self {
        let s = spec.trim();
        if let Some(rest) = s.strip_prefix("mono:") {
            if let Ok(ch) = rest.parse::<usize>() {
                return Self::Mono(ch);
            }
        }
        if let Some(rest) = s.strip_prefix("pair:") {
            if let Ok(p) = rest.parse::<usize>() {
                return Self::Pair(p);
            }
        }
        if let Ok(p) = s.parse::<usize>() {
            return Self::Pair(p);
        }
        Self::Pair(0)
    }
}

pub struct Voice { pad: Option<usize>, data: Arc<Prepared>, pos: f64, m: [f32; 4] /* a b c d (stereo) or gl gr (mono) */, mono: bool }

/// Web Audio `StereoPannerNode` (equal power) + gain, folded into one 2×2 matrix.
fn pan_matrix(channels: usize, pan: f32, gain: f32) -> ([f32; 4], bool) {
    let pi = std::f32::consts::PI;
    if channels < 2 {
        let x = (pan + 1.0) / 2.0;
        ([(x * pi / 2.0).cos() * gain, (x * pi / 2.0).sin() * gain, 0.0, 0.0], true)
    } else if pan <= 0.0 {
        let x = pan + 1.0; let (gl, gr) = ((x * pi / 2.0).cos(), (x * pi / 2.0).sin());
        ([gain, gl * gain, 0.0, gr * gain], false)
    } else {
        let (gl, gr) = ((pan * pi / 2.0).cos(), (pan * pi / 2.0).sin());
        ([gl * gain, 0.0, gr * gain, gain], false)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MetronomeConfig {
    pub enabled: bool,
    pub muted: bool,
    pub bpm: f64,
    pub beats: usize,
    pub subdivisions: usize,
    pub every_beat_accent: bool,
    pub preset: String,
    pub pitch_st: f64,
    pub volume: f64,
}

impl Default for MetronomeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            muted: false,
            bpm: 120.0,
            beats: 4,
            subdivisions: 1,
            every_beat_accent: false,
            preset: "rw200_1".into(),
            pitch_st: 0.0,
            volume: 85.0,
        }
    }
}

pub struct MetronomeClock {
    pub cfg: MetronomeConfig,
    sample_rate: f64,
    next_step_in: f64,
    beat_idx: usize,
    sub_idx: usize,
    active_kind: Option<u8>,
    active_pos: usize,
    preview_buf: Option<Vec<f32>>,
    preview_pos: usize,
    click_accent: Vec<f32>,
    click_beat: Vec<f32>,
    click_sub: Vec<f32>,
    pulse: Arc<AtomicU64>,
    seq: u32,
}

impl MetronomeClock {
    pub fn new(sample_rate: f64, pulse: Arc<AtomicU64>) -> Self {
        let mut s = Self {
            cfg: MetronomeConfig::default(),
            sample_rate: sample_rate.max(8000.0),
            next_step_in: 0.0,
            beat_idx: 0,
            sub_idx: 0,
            active_kind: None,
            active_pos: 0,
            preview_buf: None,
            preview_pos: 0,
            click_accent: vec![],
            click_beat: vec![],
            click_sub: vec![],
            pulse,
            seq: 0,
        };
        s.rebuild_clicks();
        s
    }

    pub fn is_active(&self) -> bool {
        self.cfg.enabled || self.preview_buf.is_some()
    }

    pub fn trigger_preview(&mut self, kind: &str, preset: &str, pitch_st: f64, volume: f64) {
        self.preview_buf = Some(render_click_samples(kind, preset, pitch_st, volume, self.sample_rate));
        self.preview_pos = 0;
    }

    fn rebuild_clicks(&mut self) {
        self.click_accent = render_click_samples("accent", &self.cfg.preset, self.cfg.pitch_st, self.cfg.volume, self.sample_rate);
        self.click_beat = render_click_samples("beat", &self.cfg.preset, self.cfg.pitch_st, self.cfg.volume, self.sample_rate);
        self.click_sub = render_click_samples("sub", &self.cfg.preset, self.cfg.pitch_st, self.cfg.volume, self.sample_rate);
    }

    pub fn set_sample_rate(&mut self, sr: f64) {
        let sr = sr.max(8000.0);
        if (self.sample_rate - sr).abs() > 0.5 {
            self.sample_rate = sr;
            self.rebuild_clicks();
        }
    }

    pub fn configure(&mut self, mut next: MetronomeConfig) {
        next.bpm = clamp(next.bpm, 30.0, 300.0);
        next.beats = next.beats.clamp(1, 16);
        next.subdivisions = next.subdivisions.clamp(1, 4);
        next.pitch_st = clamp(next.pitch_st, -12.0, 12.0);
        next.volume = clamp(next.volume, 0.0, 100.0);

        let was_enabled = self.cfg.enabled;
        let need_rebuild = self.cfg.preset != next.preset
            || (self.cfg.pitch_st - next.pitch_st).abs() > 1e-4
            || (self.cfg.volume - next.volume).abs() > 1e-4;
        self.cfg = next;
        if need_rebuild || self.click_accent.is_empty() {
            self.rebuild_clicks();
        }
        if self.cfg.enabled && !was_enabled {
            self.beat_idx = 0;
            self.sub_idx = 0;
            self.next_step_in = 0.0;
            self.active_kind = None;
            self.active_pos = 0;
        } else if !self.cfg.enabled {
            self.active_kind = None;
            self.active_pos = 0;
        } else {
            self.beat_idx %= self.cfg.beats;
            self.sub_idx %= self.cfg.subdivisions;
            let max_step = (self.sample_rate * 60.0 / self.cfg.bpm) / (self.cfg.subdivisions as f64);
            if self.next_step_in > max_step {
                self.next_step_in = max_step;
            }
        }
    }

    #[inline]
    pub fn next_sample(&mut self, emit_pulse: bool) -> f32 {
        let mut out = 0.0f32;
        if self.cfg.enabled {
            let step_samples = (self.sample_rate * 60.0 / self.cfg.bpm) / (self.cfg.subdivisions as f64);
            if self.next_step_in <= 0.0 {
                let cur_beat = self.beat_idx % self.cfg.beats.max(1);
                let cur_sub = self.sub_idx % self.cfg.subdivisions.max(1);
                let kind: u8 = if cur_sub == 0 {
                    if cur_beat == 0 || self.cfg.every_beat_accent { 0 } else { 1 }
                } else {
                    2
                };
                self.active_kind = Some(kind);
                self.active_pos = 0;
                if emit_pulse {
                    self.seq = self.seq.wrapping_add(1).max(1);
                    let packed = ((self.seq as u64) << 16)
                        | (((cur_beat as u64) & 0xff) << 8)
                        | (((cur_sub as u64) & 0x3f) << 2)
                        | ((kind as u64) & 0x3);
                    self.pulse.store(packed, Ordering::Relaxed);
                }
                self.sub_idx = (cur_sub + 1) % self.cfg.subdivisions.max(1);
                if self.sub_idx == 0 {
                    self.beat_idx = (cur_beat + 1) % self.cfg.beats.max(1);
                }
                self.next_step_in += step_samples;
            }
            self.next_step_in -= 1.0;

            if let Some(kind) = self.active_kind {
                let buf = match kind {
                    0 => &self.click_accent,
                    1 => &self.click_beat,
                    _ => &self.click_sub,
                };
                if self.active_pos < buf.len() {
                    if !self.cfg.muted {
                        out += buf[self.active_pos];
                    }
                    self.active_pos += 1;
                } else {
                    self.active_kind = None;
                }
            }
        }
        if let Some(pbuf) = self.preview_buf.as_ref() {
            if self.preview_pos < pbuf.len() {
                out += pbuf[self.preview_pos];
                self.preview_pos += 1;
            } else {
                self.preview_buf = None;
                self.preview_pos = 0;
            }
        }
        out
    }
}

pub struct Mixer { sample_rate: f64, voices: Vec<Voice>, pub routing: Routing, pub pairs: [usize; PAD_COUNT], pub master: f32, pub mono: bool, pub metronome: MetronomeClock, pub metronome_route: MetronomeRoute, pub emit_pulse: bool }

impl Mixer {
    pub fn new(sample_rate: f64) -> Self { Self::with_pulse(sample_rate, Arc::new(AtomicU64::new(0))) }
    pub fn with_pulse(sample_rate: f64, pulse: Arc<AtomicU64>) -> Self {
        Self { sample_rate, voices: vec![], routing: Routing::Stereo, pairs: std::array::from_fn(|i| i), master: 1.0, mono: false, metronome: MetronomeClock::new(sample_rate, pulse), metronome_route: MetronomeRoute::Pair(0), emit_pulse: true }
    }
    pub fn set_sample_rate(&mut self, sr: f64) { self.sample_rate = sr; self.metronome.set_sample_rate(sr); }
    pub fn active_voices(&self) -> usize { self.voices.len() }
    /// All voices of one hit start together (MAIN + SUB share the same render block).
    pub fn start(&mut self, pad: Option<usize>, layers: Vec<Arc<Prepared>>) {
        for data in layers {
            let (m, mono) = pan_matrix(data.buf.channels.len(), data.pan, data.gain);
            self.voices.push(Voice { pad, pos: data.start_frame, data, m, mono });
        }
        while self.voices.len() > MAX_VOICES { self.voices.remove(0); }
    }
    pub fn stop_pad(&mut self, pad: usize) { self.voices.retain(|v| v.pad != Some(pad)); }
    pub fn stop_all(&mut self) { self.voices.clear(); }
    /// Stops library previews (voices that do not belong to a pad).
    pub fn stop_unassigned(&mut self) { self.voices.retain(|v| v.pad.is_some()); }

    /// Renders `frames` into `main` (interleaved, `main_ch` channels) and, when given, a stereo monitor mix.
    /// `main_ch` is capped at 32; per-pad routing needs ≥ 4 channels like the original.
    pub fn render(&mut self, main: &mut [f32], main_ch: usize, mut monitor: Option<(&mut [f32], usize)>) {
        for s in main.iter_mut() { *s = 0.0; }
        if let Some((m, _)) = monitor.as_mut() { for s in m.iter_mut() { *s = 0.0; } }
        let main_ch = main_ch.clamp(1, 32); let frames = main.len() / main_ch;
        let per_pad = self.routing == Routing::PerPad && main_ch >= 4; let n_pairs = (main_ch / 2).max(1);
        let out_sr = self.sample_rate;
        for v in self.voices.iter_mut() {
            let d = &v.data; let step = d.buf.sample_rate / out_sr; let len = d.buf.channels[0].len();
            let end = d.end_frame.min(len as f64);
            let pair = if per_pad { v.pad.map(|p| self.pairs[p] % n_pairs).unwrap_or(0) } else { 0 };
            let (cl, cr) = (pair * 2, pair * 2 + 1);
            for f in 0..frames {
                if v.pos >= end { break; }
                let i0 = v.pos.floor() as usize; let fr = (v.pos - i0 as f64) as f32; let i1 = if (i0 + 1) < len && ((i0 + 1) as f64) < end { i0 + 1 } else { i0 };
                let at = |c: usize| { let ch = &d.buf.channels[c]; ch[i0] * (1.0 - fr) + ch[i1] * fr };
                let (l, r) = if v.mono { let s = at(0); (s * v.m[0], s * v.m[1]) } else { let (a, b) = (at(0), at(1)); (a * v.m[0] + b * v.m[1], a * v.m[2] + b * v.m[3]) };
                let (l, r) = (l * self.master, r * self.master);
                let (l, r) = if self.mono { let c = (l + r) * 0.5; (c, c) } else { (l, r) };
                if main_ch == 1 { main[f] += (l + r) * 0.5; }
                else if per_pad { main[f * main_ch + cl] += l; if cr < main_ch { main[f * main_ch + cr] += r; } }
                else { main[f * main_ch] += l; main[f * main_ch + 1] += r; }
                if let Some((m, mc)) = monitor.as_mut() { let mc = (*mc).max(1); if mc == 1 { m[f] += (l + r) * 0.5 } else { m[f * mc] += l; m[f * mc + 1] += r; } }
                v.pos += step;
            }
        }
        self.voices.retain(|v| v.pos < v.data.end_frame.min(v.data.buf.channels[0].len() as f64));
        if self.metronome.is_active() {
            let emit = self.emit_pulse;
            let route = self.metronome_route;
            for f in 0..frames {
                let c = self.metronome.next_sample(emit) * self.master;
                if c != 0.0 {
                    if main_ch == 1 {
                        main[f] += c;
                    } else {
                        match route {
                            MetronomeRoute::Pair(pair) => {
                                let p = pair % n_pairs;
                                let (cl, cr) = (p * 2, p * 2 + 1);
                                main[f * main_ch + cl] += c;
                                if cr < main_ch { main[f * main_ch + cr] += c; }
                            }
                            MetronomeRoute::Mono(ch) => {
                                main[f * main_ch + (ch % main_ch)] += c;
                            }
                        }
                    }
                    if let Some((m, mc)) = monitor.as_mut() {
                        let mc = (*mc).max(1);
                        if mc == 1 { m[f] += c; } else { m[f * mc] += c; m[f * mc + 1] += c; }
                    }
                }
            }
        }
    }
}

// --------------------------------- pad bank ---------------------------------
#[derive(Debug, thiserror::Error)]
pub enum EngineError { #[error("SPD Pad {0} 尚未指定音源")] Unassigned(String), #[error("找不到音訊檔案")] Missing, #[error("播放失敗：{0}")] Failed(String) }

#[derive(Debug, Clone, PartialEq)]
pub enum MidiAction {
    Ignored,
    /// MIDI Learn assigned `note` (and channel for hardware) to a pad
    Learned { pad: usize, note: i32 },
    Hit { pad: usize, velocity: u8, note: i32, channel: u8 },
}

pub struct PadBank {
    pub assignments: Vec<PadAssignment>,
    pub pad_sensitivities: [f64; PAD_COUNT],
    pub velocity_sensitivity: f64,
    pub music_volume: f64,
    pub midi_learn_pad: Option<usize>,
    /// hardware MIDI-learn maps per kit slot key (`standalone` when no kit is open)
    pub learn_maps: HashMap<String, Vec<i32>>,
    edit_settings: HashMap<String, WaveformEditState>,
    decoded: HashMap<String, Arc<AudioBuf>>,
    baked: HashMap<String, (String, Arc<AudioBuf>)>,
    rendered: HashMap<String, (String, Arc<AudioBuf>)>,
}

fn hundred() -> f64 { 100.0 }
/// One layer of a hit as the UI sends it: everything needed to play it, no engine-side state required.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerPayload {
    pub layer: Layer, pub file_path: String,
    #[serde(default = "hundred")] pub volume: f64, #[serde(default)] pub pan: f64,
    #[serde(default)] pub fx: Option<Vec<FxSlot>>, #[serde(default)] pub edits: Option<WaveformEditState>,
}

pub fn layer_key(pad: usize, layer: Layer, path: &str) -> String { format!("{}:{}:{}", pad, layer.as_str(), path) }

impl Default for PadBank { fn default() -> Self { Self::new() } }
impl PadBank {
    pub fn new() -> Self {
        Self { assignments: default_assignments(), pad_sensitivities: [100.0; PAD_COUNT], velocity_sensitivity: 100.0, music_volume: 90.0, midi_learn_pad: None, learn_maps: HashMap::new(),
               edit_settings: HashMap::new(), decoded: HashMap::new(), baked: HashMap::new(), rendered: HashMap::new() }
    }
    pub fn set_edit_settings(&mut self, pad: usize, layer: Layer, path: &str, e: WaveformEditState) { self.edit_settings.insert(layer_key(pad, layer, path), e); }
    pub fn edit_settings(&self, pad: usize, layer: Layer, path: &str) -> Option<&WaveformEditState> { self.edit_settings.get(&layer_key(pad, layer, path)) }
    pub fn all_edit_settings(&self) -> &HashMap<String, WaveformEditState> { &self.edit_settings }
    pub fn replace_edit_settings(&mut self, m: HashMap<String, WaveformEditState>) { self.edit_settings = m; self.baked.clear(); self.rendered.clear(); }

    /// Decoded audio of a file (cached). Shared by hits, previews and the UI's waveform display.
    pub fn decode_cached(&mut self, path: &str) -> Result<Arc<AudioBuf>, EngineError> { self.raw(path) }
    fn raw(&mut self, path: &str) -> Result<Arc<AudioBuf>, EngineError> {
        if let Some(b) = self.decoded.get(path) { return Ok(b.clone()); }
        if !Path::new(path).exists() { return Err(EngineError::Missing); }
        let b = Arc::new(decode_file(Path::new(path)).map_err(|e| EngineError::Failed(e.to_string()))?);
        if self.decoded.len() >= 64 { self.decoded.clear(); }   // same cap as the original cache
        self.decoded.insert(path.to_string(), b.clone());
        Ok(b)
    }

    /// `prepareComputerLayer` using the bank's own assignments / edit settings.
    pub fn prepare_layer(&mut self, path: &str, index: Option<usize>, layer: Layer, velocity: f64) -> Result<Arc<Prepared>, EngineError> {
        let saved = index.and_then(|i| self.edit_settings.get(&layer_key(i, layer, path)).cloned());
        let cfg = index.map(|i| match layer { Layer::Main => self.assignments[i].main.clone(), Layer::Sub => self.assignments[i].sub.clone() }).unwrap_or_default();
        self.prepare_with(path, index, layer, velocity, &cfg, saved.as_ref())
    }

    /// A layer exactly as the UI describes it (file, volume, pan, effects, saved edits).
    pub fn prepare_payload(&mut self, pad: Option<usize>, p: &LayerPayload, velocity: f64) -> Result<Arc<Prepared>, EngineError> {
        let cfg = PadLayerCfg { file_path: Some(p.file_path.clone()), volume: p.volume, pan: p.pan, fx: p.fx.clone(), ..PadLayerCfg::default() };
        self.prepare_with(&p.file_path, pad, p.layer, velocity, &cfg, p.edits.as_ref())
    }

    /// edits → (baked FX) → start offset / duration / gain / pan. Edited and baked audio are cached per layer.
    pub fn prepare_with(&mut self, path: &str, index: Option<usize>, layer: Layer, velocity: f64, cfg: &PadLayerCfg, saved: Option<&WaveformEditState>) -> Result<Arc<Prepared>, EngineError> {
        let raw = self.raw(path)?;
        let edits = saved.cloned().unwrap_or_else(crate::edit::default_edits);
        let key = layer_key(index.unwrap_or(99), layer, path);
        let edit_sig = saved.map(|e| serde_json::to_string(e).unwrap_or_default()).unwrap_or_default();
        let (buffer, rs, out_len): (Arc<AudioBuf>, usize, usize) = match saved {
            None => { let n = raw.len(); (raw.clone(), 0, n) },
            Some(s) => match self.rendered.get(&key) {
                Some((sig, b)) if *sig == edit_sig => {
                    let (rs, re) = edit_range(raw.len(), s);
                    let speed = if s.speed.is_finite() && s.speed > 0.0 { clamp(s.speed, 0.25, 4.0) } else { 1.0 };
                    let out_len = if s.pitch.abs() > 0.001 || (speed - 1.0).abs() > 0.001 {
                        (((re - rs).max(1) as f64) / speed).round().max(1.0) as usize
                    } else {
                        (re - rs).max(1)
                    };
                    (b.clone(), rs, out_len)
                },
                _ => {
                    let (rendered_buf, rs, out_len) = render_modulated_buffer(&raw, s);
                    let b = Arc::new(rendered_buf);
                    if self.rendered.len() >= 64 { self.rendered.clear(); }
                    self.rendered.insert(key.clone(), (edit_sig.clone(), b.clone()));
                    (b, rs, out_len)
                }
            },
        };
        let total_frames = buffer.len().max(1) as f64;
        let start_ratio = (rs as f64 / total_frames).clamp(0.0, 1.0);
        let end_ratio = (((rs + out_len) as f64) / total_frames).clamp(start_ratio + 1e-6, 1.0);
        let fx = cfg.fx.clone().unwrap_or_default();
        let fx_on = has_active_fx(&fx);
        let play: Arc<AudioBuf> = if fx_on {
            // the signature covers the effects AND every edit that changes the audio going into them
            let sig = format!("{}|{}|{}|{}", fx_signature(&fx), edit_sig, start_ratio, end_ratio);
            match self.baked.get(&key) { Some((s, b)) if *s == sig => b.clone(), _ => { let b = Arc::new(bake_fx(&buffer, start_ratio, end_ratio, &fx)); if self.baked.len() >= 64 { self.baked.clear(); } self.baked.insert(key, (sig, b.clone())); b } }
        } else { buffer };
        let dur = play.duration(); let sr = play.sample_rate;
        let (start_off, duration) = if fx_on { (0.0, dur) } else if saved.is_some() {
            let so = (rs as f64 / sr).max(0.0).min((dur - 0.001).max(0.0));
            let d = (out_len as f64 / sr).max(0.02);
            (so, d)
        } else {
            ((clamp(edits.start, 0.0, 1.0) * dur).max(0.0).min((dur - 0.001).max(0.0)), ((clamp(edits.end, 0.0, 1.0) - clamp(edits.start, 0.0, 1.0)) * dur).max(0.02))
        };
        let gain = clamp(cfg.volume / 100.0 * (self.music_volume / 100.0) * (clamp(velocity, 1.0, 127.0) / 127.0), 0.0, 1.0) as f32;
        let pan = clamp(cfg.pan / 100.0, -1.0, 1.0) as f32;
        Ok(Arc::new(Prepared { buf: play, start_frame: start_off * sr, end_frame: (start_off + duration) * sr, gain, pan }))
    }

    /// Toggles MIDI Learn for `pad`: clicking the active pad again cancels Learn mode.
    pub fn toggle_midi_learn(&mut self, pad: usize) -> Option<usize> {
        if self.midi_learn_pad == Some(pad) { self.midi_learn_pad = None; } else if pad < PAD_COUNT { self.midi_learn_pad = Some(pad); }
        self.midi_learn_pad
    }

    /// `triggerComputerPad`: prepares MAIN and SUB first, then returns them to be started together.
    pub fn trigger_pad(&mut self, index: usize, velocity: f64) -> Result<Vec<Arc<Prepared>>, EngineError> {
        let layers: Vec<(Layer, String)> = [(Layer::Main, self.assignments[index].main.file_path.clone()), (Layer::Sub, self.assignments[index].sub.file_path.clone())]
            .into_iter().filter_map(|(l, p)| p.filter(|s| !s.is_empty()).map(|p| (l, p))).collect();
        if layers.is_empty() { return Err(EngineError::Unassigned(pad_label(index))); }
        layers.into_iter().map(|(l, p)| self.prepare_layer(&p, Some(index), l, velocity)).collect()
    }
    pub fn trigger_layer(&mut self, index: usize, layer: Layer, velocity: f64) -> Result<Arc<Prepared>, EngineError> {
        let path = match layer { Layer::Main => &self.assignments[index].main.file_path, Layer::Sub => &self.assignments[index].sub.file_path }.clone().filter(|s| !s.is_empty())
            .ok_or_else(|| EngineError::Unassigned(format!("{} {}", pad_label(index), layer.as_str().to_uppercase())))?;
        self.prepare_layer(&path, Some(index), layer, velocity)
    }
    // ---- pad assignment (assignComputerFile / clearComputerLayer / clearComputerPad / resetSpdPads / updateSpdFx) ----
    fn layer_mut(&mut self, index: usize, layer: Layer) -> &mut PadLayerCfg { match layer { Layer::Main => &mut self.assignments[index].main, Layer::Sub => &mut self.assignments[index].sub } }
    /// Drops a file onto MAIN or SUB; volume, pan and effects of that layer are kept.
    pub fn assign_file(&mut self, index: usize, layer: Layer, path: &str, name: &str, source_id: Option<&str>) {
        let l = self.layer_mut(index, layer); l.file_path = Some(path.to_string()); l.file_name = Some(name.to_string()); l.source_id = source_id.map(str::to_string);
    }
    /// Clears one layer completely (file, volume 100, pan 0, no effects).
    pub fn clear_layer(&mut self, index: usize, layer: Layer) { *self.layer_mut(index, layer) = PadLayerCfg::default(); }
    pub fn clear_pad(&mut self, index: usize) { self.assignments[index].main = PadLayerCfg::default(); self.assignments[index].sub = PadLayerCfg::default(); }
    /// “Reset pads”: every layer back to empty (MIDI notes / channels stay), edit settings and baked audio dropped.
    /// The caller also stops the running voices.
    pub fn reset_pads(&mut self) { for i in 0..PAD_COUNT { self.clear_pad(i); } self.edit_settings.clear(); self.baked.clear(); self.rendered.clear(); }
    pub fn set_fx(&mut self, index: usize, layer: Layer, slots: Vec<FxSlot>) { self.layer_mut(index, layer).fx = Some(slots); }
    /// Note shown / used for a pad: learned map → kit pad note → assignment note → 36 + index.
    pub fn instrument_pad_note(&self, index: usize, kit_slot: Option<i64>, kit_note: Option<f64>) -> i32 {
        let key = kit_slot.map(|s| s.to_string()).unwrap_or_else(|| "standalone".into());
        self.learn_maps.get(&key).and_then(|m| m.get(index)).copied().or(kit_note.map(|n| n as i32)).unwrap_or(self.assignments.get(index).map(|a| a.midi_note).unwrap_or(36 + index as i32))
    }
    /// When a kit opens, pads without a note take the kit pad's note (a note of 0 counts as unset).
    pub fn sync_notes_from_kit(&mut self, kit_notes: &[f64]) {
        for (i, a) in self.assignments.iter_mut().enumerate() {
            if a.midi_note == 0 { a.midi_note = kit_notes.get(i).copied().filter(|n| *n != 0.0).map(|n| n as i32).unwrap_or(36 + i as i32); }
        }
    }

    /// Pre-renders every layer with effects (the original's idle "warm" pass) so the first hit never waits for the bake.
    pub fn warm_fx(&mut self) { for i in 0..PAD_COUNT { for l in [Layer::Main, Layer::Sub] { let p = match l { Layer::Main => self.assignments[i].main.clone(), Layer::Sub => self.assignments[i].sub.clone() };
        if let Some(path) = p.file_path.filter(|s| !s.is_empty()) { if has_active_fx(&p.fx.clone().unwrap_or_default()) { let _ = self.prepare_layer(&path, Some(i), l, 127.0); } } } } }

    /// Velocity curve: per-pad sensitivity 25–200 %, exponent 2 − s/100 (0.25–3).
    pub fn shape_velocity(&self, pad: usize, raw: u8, at_least_one: bool) -> u8 {
        let sens = clamp(self.pad_sensitivities.get(pad).copied().unwrap_or(self.velocity_sensitivity), 25.0, 200.0);
        let exponent = clamp(2.0 - sens / 100.0, 0.25, 3.0);
        let v = js_round((raw as f64 / 127.0).powf(exponent) * 127.0);
        (if at_least_one { v.max(1.0) } else { v }) as u8
    }

    /// Notes on the virtual "Core SX" port (DAW): Note-On only, Note-Off never cuts a one-shot sample.
    pub fn handle_virtual_midi(&mut self, bytes: &[u8]) -> MidiAction {
        let Some(&st) = bytes.first() else { return MidiAction::Ignored };
        let (ty, channel) = (st & 0xf0, (st & 0x0f) + 1);
        let (note, vel) = (bytes.get(1).copied().unwrap_or(0) as i32, bytes.get(2).copied().unwrap_or(0));
        if ty != 0x90 || vel == 0 { return MidiAction::Ignored; }
        if let Some(pad) = self.midi_learn_pad.take() { self.assignments[pad].midi_note = note; self.assignments[pad].midi_channel = None; return MidiAction::Learned { pad, note }; }
        let Some(idx) = self.assignments.iter().position(|a| a.midi_note == note && a.midi_channel.map_or(true, |c| c == channel as i32)) else { return MidiAction::Ignored };
        MidiAction::Hit { pad: idx, velocity: self.shape_velocity(idx, vel, true), note, channel }
    }

    /// Notes from the real SPD-SX while the SPD Pad page is open (kit-specific learn map first).
    pub fn handle_hardware_midi(&mut self, bytes: &[u8], kit_key: &str) -> MidiAction {
        let Some(&st) = bytes.first() else { return MidiAction::Ignored };
        let (ty, channel) = (st & 0xf0, (st & 0x0f) + 1);
        let (note, vel) = (bytes.get(1).copied().unwrap_or(0) as i32, bytes.get(2).copied().unwrap_or(0));
        if ty != 0x90 || vel == 0 { return MidiAction::Ignored; }
        if let Some(pad) = self.midi_learn_pad.take() {
            let mut map: Vec<i32> = (0..PAD_COUNT).map(|i| self.learn_maps.get(kit_key).and_then(|m| m.get(i)).copied().unwrap_or(self.assignments[i].midi_note)).collect();
            map[pad] = note; self.learn_maps.insert(kit_key.to_string(), map);
            self.assignments[pad].midi_note = note; self.assignments[pad].midi_channel = Some(channel as i32);
            return MidiAction::Learned { pad, note };
        }
        let learned = self.learn_maps.get(kit_key).and_then(|m| m.iter().position(|n| *n == note));
        let idx = learned.or_else(|| self.assignments.iter().position(|a| a.midi_note == note && a.midi_channel.map_or(true, |c| c == channel as i32)));
        match idx { Some(pad) => MidiAction::Hit { pad, velocity: self.shape_velocity(pad, vel, false), note, channel }, None => MidiAction::Ignored }
    }
}

/// The settings page “test sound”: two rising notes with a soft envelope (mono, 48 kHz).
pub fn test_tone() -> Arc<Prepared> {
    let sr = 48000.0; let n = (0.55 * sr) as usize; let mut x = vec![0f32; n];
    let mut phase = 0f64;
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / sr; let f = if t < 0.16 { 523.25 } else { 783.99 };
        phase += 2.0 * std::f64::consts::PI * f / sr;
        let env = if t < 0.02 { t / 0.02 * 0.22 } else if t < 0.28 { 0.22 } else { 0.22 * (0.0005f64 / 0.22).powf(((t - 0.28) / 0.22).min(1.0)) };
        *v = (phase.sin() * env) as f32;
    }
    Arc::new(Prepared { buf: Arc::new(AudioBuf { channels: vec![x], sample_rate: sr }), start_frame: 0.0, end_frame: n as f64, gain: 1.0, pan: 0.0 })
}

/// TAMA RW200-inspired synthesized metronome click (`kind`: `"accent"` | `"beat"` | `"sub"`, `preset`: `"rw200_1"` | `"rw200_2"`).
pub fn render_click_samples(kind: &str, preset: &str, pitch_st: f64, volume: f64, sr: f64) -> Vec<f32> {
    let pitch_mul = 2f64.powf(clamp(pitch_st, -12.0, 12.0) / 12.0);
    let vol = clamp(volume / 100.0, 0.0, 1.0);
    let (base_hz, dur_s, level): (f64, f64, f64) = match (preset, kind) {
        ("rw200_2", "accent") => (1380.0, 0.036, 0.85),
        ("rw200_2", "sub") => (720.0, 0.022, 0.42),
        ("rw200_2", _) => (960.0, 0.028, 0.65),
        (_, "accent") => (1620.0, 0.030, 0.85),
        (_, "sub") => (840.0, 0.018, 0.40),
        (_, _) => (1100.0, 0.024, 0.64),
    };
    let freq = base_hz * pitch_mul;
    let n = ((dur_s * sr).round() as usize).max(32);
    let mut x = vec![0f32; n];
    let mut ph1 = 0f64;
    let mut ph2 = 0f64;
    let mut ph3 = 0f64;
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / sr;
        let env = (-t / (dur_s * 0.28)).exp();
        let atk = (t / 0.0012).min(1.0);
        ph1 += 2.0 * std::f64::consts::PI * freq / sr;
        ph2 += 2.0 * std::f64::consts::PI * (freq * 1.48) / sr;
        ph3 += 2.0 * std::f64::consts::PI * (freq * 2.0) / sr;
        let sig = if preset == "rw200_2" {
            // Wood / rim-like click: resonant primary + damped overtone + crisp transient impulse
            let transient = if t < 0.002 { (1.0 - t / 0.002) * 0.5 } else { 0.0 };
            0.72 * ph1.sin() + 0.28 * ph2.sin() + transient
        } else {
            // Digital electronic beep (square/pulse blend)
            let s1 = ph1.sin();
            let sq = if s1 >= 0.0 { 0.45 } else { -0.45 };
            0.55 * s1 + 0.30 * sq + 0.15 * ph3.sin()
        };
        *v = (sig * atk * env * level * vol) as f32;
    }
    x
}

pub fn metronome_click(kind: &str, preset: &str, pitch_st: f64, volume: f64) -> Arc<Prepared> {
    let sr = 48000.0;
    let x = render_click_samples(kind, preset, pitch_st, volume, sr);
    let n = x.len();
    Arc::new(Prepared { buf: Arc::new(AudioBuf { channels: vec![x], sample_rate: sr }), start_frame: 0.0, end_frame: n as f64, gain: 1.0, pan: 0.0 })
}
