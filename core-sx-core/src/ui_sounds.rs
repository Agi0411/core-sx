//! Built-in interface sounds (click = `select`, hover = `hover`, device = `connect`): one folder per style,
//! `mp3` first then `ogg`, volume 0–100. The host plays the returned voice on its UI mixer
//! (normally the system default output, not the performance device).
use crate::decode::decode_audio;
use crate::engine::Prepared;
use crate::fx::AudioBuf;
use crate::sound::read_builtin;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub struct UiSounds { base: PathBuf, style: String, volume: f64, cache: HashMap<String, Arc<AudioBuf>> }

impl UiSounds {
    pub fn new(base: impl Into<PathBuf>, style: &str, volume: f64) -> Self { Self { base: base.into(), style: style.to_string(), volume, cache: HashMap::new() } }
    pub fn style(&self) -> &str { &self.style }
    /// Changing the style drops the cache, like the original.
    pub fn set_style(&mut self, style: &str) { if style != self.style { self.style = style.to_string(); self.cache.clear(); } }
    pub fn set_volume(&mut self, v: f64) { self.volume = v; }

    /// `None` when the cue does not exist in the style (silently, like the original).
    pub fn prepare(&mut self, cue: &str) -> Option<Arc<Prepared>> {
        let key = format!("{}:{}", self.style, cue);
        let buf = match self.cache.get(&key) {
            Some(b) => b.clone(),
            None => {
                let decoded = ["mp3", "ogg"].iter().find_map(|ext| {
                    let bytes = read_builtin(&self.base, &self.style, &format!("{}.{}", cue, ext))?;
                    decode_audio(&bytes, Some(ext)).ok()
                })?;
                let a = Arc::new(decoded); self.cache.insert(key, a.clone()); a
            }
        };
        let frames = buf.len() as f64; let sr = buf.sample_rate;
        let _ = sr;
        Some(Arc::new(Prepared { buf: buf.clone(), start_frame: 0.0, end_frame: frames, gain: (self.volume / 100.0).clamp(0.0, 1.0) as f32, pan: 0.0 }))
    }
}

/// Hover sound fires once per control: only when the hovered control changes.
#[derive(Default)]
pub struct HoverGate { last: Option<String> }
impl HoverGate { pub fn enter(&mut self, id: &str) -> bool { if self.last.as_deref() == Some(id) { false } else { self.last = Some(id.to_string()); true } } }
