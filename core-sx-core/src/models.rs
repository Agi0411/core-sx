//! Shared data models. JSON field names are camelCase so they stay wire-compatible
//! with the original TypeScript `models.ts` (the future UI can consume them unchanged).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PadModel {
    pub index: i64,
    pub wave_id: i64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub wave_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub wave_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub wave_tag: Option<String>,
    pub wave_exists: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub wave_data_path: Option<String>,
    pub wave_level: f64,
    pub wave_pan: f64,
    pub play_mode: f64,
    pub output_assign: f64,
    pub mute_group: f64,
    pub tempo_sync: f64,
    pub midi_channel: f64,
    pub note_number: f64,
    pub midi_ctrl: f64,
    #[serde(rename = "loop")]
    pub loop_: f64,
    pub trigger_type: f64,
    pub gate_time: f64,
    pub dynamics: f64,
    pub voice_assign: f64,
    pub reverse: f64,
    pub sub_wave_id: i64,
    pub sub_wave_level: f64,
    pub sub_wave_pan: f64,
    pub source_fields: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct KitModel {
    pub slot: i64,
    pub file_name: String,
    pub name: String,
    pub subtitle: String,
    pub level: f64,
    pub tempo: f64,
    pub pads: Vec<PadModel>,
    pub raw_text: String,
    pub source_path: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub is_new: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WaveModel {
    pub id: i64,
    pub bank: i64,
    pub slot: i64,
    pub name: String,
    pub path: String,
    pub tag_index: i64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub tag_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub data_path: Option<String>,
    pub exists: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub size_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub source_prm_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub is_new: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagModel {
    pub index: i64,
    pub name: String,
    pub order: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectModel {
    pub root_path: String,
    pub kits: Vec<KitModel>,
    pub waves: Vec<WaveModel>,
    pub tags: Vec<TagModel>,
    pub warnings: Vec<String>,
    /// Temp folder created when a .zip backup was opened (cleaned up by the host app).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub temp_root: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeviceMode { WaveMgr, AudioMidi, Unknown, Disconnected }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub root_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub volume_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub volume_name: Option<String>,
    pub mode: DeviceMode,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub detected_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub reason: Option<String>,
}

fn default_speed() -> f64 { 1.0 }

/// Per-layer waveform edit state (trim / fades / pitch / speed / normalize / reverse).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WaveformEditState {
    pub start: f64,
    pub end: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    pub normalize: bool,
    pub pitch: f64,
    #[serde(default = "default_speed")]
    pub speed: f64,
    pub fade_in_curve: f64,
    pub fade_out_curve: f64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub play_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub reverse: Option<bool>,
}
