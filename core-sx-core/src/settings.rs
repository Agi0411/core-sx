//! Persistent settings, pad assignments and Kit presets (replaces the UI's `localStorage` keys).
//! One JSON file, written atomically; a corrupt file is moved to `.bak` and defaults are used.
use crate::engine::{default_assignments, Layer, PadAssignment, PadBank, PAD_COUNT};
use crate::models::WaveformEditState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioPref { pub device_id: String, pub routing: String, pub pairs: Vec<usize>, pub monitor_id: String }
impl Default for AudioPref { fn default() -> Self { Self { device_id: "default".into(), routing: "stereo".into(), pairs: (0..PAD_COUNT).collect(), monitor_id: String::new() } } }
impl AudioPref {
    /// Same validation as `readAudioPref`.
    pub fn sanitized(mut self) -> Self {
        if self.device_id.is_empty() { self.device_id = "default".into(); }
        if self.routing != "perPad" { self.routing = "stereo".into(); }
        if self.pairs.len() != PAD_COUNT { self.pairs = (0..PAD_COUNT).collect(); }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioSourceTab { pub id: String, pub name: String, pub path: String, #[serde(skip_serializing_if = "Option::is_none", default)] pub root_path: Option<String> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KitPreset { pub id: String, pub name: String, pub created_at: String, pub updated_at: String, pub assignments: Vec<PadAssignment>, pub learn_map: Vec<i32>, pub edit_settings: HashMap<String, WaveformEditState> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub language: String, pub page: String,
    pub theme: String, pub theme_accent: String, pub theme_bg: String, pub theme_line: String, pub theme_grad_start: String, pub theme_grad_end: String, pub theme_pixel_size: f64,
    pub font_family: String, pub font_size: f64, pub font_size_unit: String,
    pub sound_volume: f64, pub sound_style: String,
    pub music_volume: f64, pub velocity_sensitivity: f64, pub pad_sensitivities: Vec<f64>,
    pub auto_sync: bool, pub sync_delay: f64, pub midi_app_control: bool, pub virtual_midi: bool,
    pub audio: AudioPref,
    pub pad_assignments: Vec<PadAssignment>, pub pad_learn_maps: HashMap<String, Vec<i32>>,
    pub audio_sources: Vec<AudioSourceTab>, pub active_audio_source: String, pub audio_tags: Vec<String>, pub hidden_audio_tags: Vec<String>,
    pub kit_presets: Vec<KitPreset>,
    /// unknown keys written by newer builds survive a load / save cycle
    #[serde(flatten)] pub extra: BTreeMap<String, Value>,
}
impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "zh-TW".into(), page: "editor".into(),
            theme: "system".into(), theme_accent: String::new(), theme_bg: String::new(), theme_line: String::new(), theme_grad_start: String::new(), theme_grad_end: String::new(), theme_pixel_size: 0.0,
            font_family: String::new(), font_size: 0.0, font_size_unit: "px".into(),
            sound_volume: 50.0, sound_style: "minimal".into(),
            music_volume: 90.0, velocity_sensitivity: 100.0, pad_sensitivities: vec![100.0; PAD_COUNT],
            auto_sync: true, sync_delay: 10.0, midi_app_control: false, virtual_midi: true,
            audio: AudioPref::default(), pad_assignments: default_assignments(), pad_learn_maps: HashMap::new(),
            audio_sources: vec![], active_audio_source: String::new(), audio_tags: vec![], hidden_audio_tags: vec![], kit_presets: vec![], extra: BTreeMap::new(),
        }
    }
}

pub struct SettingsStore { path: PathBuf, pub settings: AppSettings }

impl SettingsStore {
    /// Loads `path`; a missing file gives defaults, a corrupt one is kept as `<name>.bak`.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let settings = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<AppSettings>(&text) {
                Ok(mut s) => { s.audio = s.audio.clone().sanitized(); if s.pad_assignments.len() != PAD_COUNT { s.pad_assignments = default_assignments(); } if s.pad_sensitivities.len() != PAD_COUNT { s.pad_sensitivities = vec![100.0; PAD_COUNT]; } s }
                Err(_) => { let _ = std::fs::rename(&path, path.with_extension("json.bak")); AppSettings::default() }
            },
            Err(_) => AppSettings::default(),
        };
        Self { path, settings }
    }
    pub fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() { std::fs::create_dir_all(dir)?; }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.settings).map_err(std::io::Error::other)?)?;
        std::fs::rename(tmp, &self.path)
    }
    pub fn path(&self) -> &Path { &self.path }

    /// push persisted pad state into the engine
    pub fn apply_to_bank(&self, bank: &mut PadBank) {
        bank.assignments = self.settings.pad_assignments.clone();
        bank.music_volume = self.settings.music_volume; bank.velocity_sensitivity = self.settings.velocity_sensitivity;
        for (i, v) in self.settings.pad_sensitivities.iter().enumerate().take(PAD_COUNT) { bank.pad_sensitivities[i] = *v; }
        bank.learn_maps = self.settings.pad_learn_maps.clone();
    }
    pub fn capture_from_bank(&mut self, bank: &PadBank) {
        self.settings.pad_assignments = bank.assignments.clone();
        self.settings.music_volume = bank.music_volume; self.settings.velocity_sensitivity = bank.velocity_sensitivity;
        self.settings.pad_sensitivities = bank.pad_sensitivities.to_vec(); self.settings.pad_learn_maps = bank.learn_maps.clone();
    }

    // ---- Kit presets (buildSpdKitPreset / apply / delete) ----
    pub fn save_preset(&mut self, bank: &PadBank, name: &str, id: Option<&str>, kit_key: &str) -> KitPreset {
        let now = iso_now();
        let existing = id.and_then(|i| self.settings.kit_presets.iter().find(|p| p.id == i));
        let created = existing.map(|p| p.created_at.clone()).unwrap_or_else(|| now.clone());
        let learn_map = bank.learn_maps.get(kit_key).cloned().unwrap_or_else(|| bank.assignments.iter().map(|a| a.midi_note).collect());
        let preset = KitPreset { id: id.map(str::to_string).unwrap_or_else(new_uuid), name: name.to_string(), created_at: created, updated_at: now, assignments: bank.assignments.clone(), learn_map, edit_settings: bank.all_edit_settings().clone() };
        match self.settings.kit_presets.iter().position(|p| p.id == preset.id) { Some(i) => self.settings.kit_presets[i] = preset.clone(), None => self.settings.kit_presets.insert(0, preset.clone()) }
        preset
    }
    pub fn apply_preset(&self, bank: &mut PadBank, id: &str, kit_key: &str) -> bool {
        let Some(p) = self.settings.kit_presets.iter().find(|p| p.id == id) else { return false };
        bank.assignments = p.assignments.clone(); bank.learn_maps.insert(kit_key.to_string(), p.learn_map.clone()); bank.replace_edit_settings(p.edit_settings.clone());
        true
    }
    pub fn delete_preset(&mut self, id: &str) -> bool { let n = self.settings.kit_presets.len(); self.settings.kit_presets.retain(|p| p.id != id); self.settings.kit_presets.len() != n }
}

/// `2026-11-13T12:34:56.789Z`
pub fn iso_now() -> String {
    let s = crate::project::export_stamp();   // 2026-11-13_12-34-56-789
    format!("{}T{}:{}:{}.{}Z", &s[0..10], &s[11..13], &s[14..16], &s[17..19], &s[20..23])
}
pub fn new_uuid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let rs = std::collections::hash_map::RandomState::new();
    let mut b = [0u8; 16];
    for chunk in b.chunks_mut(8) { let mut h = rs.build_hasher(); h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)); chunk.copy_from_slice(&h.finish().to_le_bytes()); }
    b[6] = (b[6] & 0x0f) | 0x40; b[8] = (b[8] & 0x3f) | 0x80;
    let h: Vec<String> = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}-{}-{}-{}-{}", h[0..4].concat(), h[4..6].concat(), h[6..8].concat(), h[8..10].concat(), h[10..16].concat())
}
#[allow(dead_code)] fn _layer_use(_: Layer) {}
