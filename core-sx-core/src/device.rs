//! USB-mode state machine (`findSpdRootOnMac`): WAVE_MGR → AUDIO_MIDI → UNKNOWN → DISCONNECTED.
use crate::models::*;
use std::fs;
use std::path::Path;

/// MIDI snapshot the detector needs (kept as plain data so it is testable without hardware).
pub struct MidiSnapshot { pub likely_spd: Vec<String>, pub has_ports: bool }

fn now_iso() -> String { crate::project::export_stamp() }

/// `volumes` is `/Volumes` on macOS; `midi` is evaluated lazily and only if no storage volume matched.
pub fn find_spd_root(volumes: Option<&Path>, midi: impl FnOnce() -> Result<MidiSnapshot, String>) -> DeviceStatus {
    let Some(volumes) = volumes else {
        return DeviceStatus { connected: false, mode: DeviceMode::Disconnected, root_path: None, volume_path: None, volume_name: None, detected_at: None,
            reason: Some(format!("目前只啟用 macOS 偵測（{}）", std::env::consts::OS)) };
    };
    if volumes.exists() {
        if let Ok(rd) = fs::read_dir(volumes) {
            for entry in rd.flatten() {
                if !entry.path().is_dir() { continue; }
                let vp = entry.path();
                for root in [vp.join("Roland").join("SPD-SX"), vp.join("SPD-SX")] {
                    if root.join("KIT").exists() && root.join("WAVE").exists() {
                        return DeviceStatus { connected: true, mode: DeviceMode::WaveMgr, root_path: Some(root.to_string_lossy().into()),
                            volume_path: Some(vp.to_string_lossy().into()), volume_name: Some(entry.file_name().to_string_lossy().into()),
                            detected_at: Some(now_iso()), reason: None };
                    }
                }
            }
        }
    }
    match midi() {
        Ok(m) if !m.likely_spd.is_empty() => DeviceStatus { connected: true, mode: DeviceMode::AudioMidi, root_path: None, volume_path: None, volume_name: None,
            detected_at: Some(now_iso()), reason: Some(format!("偵測到 MIDI：{}", m.likely_spd.join(", "))) },
        Ok(m) if m.has_ports => DeviceStatus { connected: false, mode: DeviceMode::Unknown, root_path: None, volume_path: None, volume_name: None,
            detected_at: Some(now_iso()), reason: Some("偵測到 MIDI，但沒有辨識出 SPD-SX".into()) },
        Ok(_) => DeviceStatus { connected: false, mode: DeviceMode::Disconnected, root_path: None, volume_path: None, volume_name: None, detected_at: None,
            reason: Some("未偵測到 SPD-SX 的 WAVE MGR 或 AUDIO/MIDI 連線".into()) },
        Err(e) => DeviceStatus { connected: false, mode: DeviceMode::Unknown, root_path: None, volume_path: None, volume_name: None, detected_at: None,
            reason: Some(format!("CoreMIDI 偵測失敗：{}", e)) },
    }
}

/// The poller only broadcasts when one of these four fields changed.
pub fn status_changed(a: &DeviceStatus, b: &DeviceStatus) -> bool {
    (a.connected, &a.root_path, &a.volume_path, a.mode) != (b.connected, &b.root_path, &b.volume_path, b.mode)
}

pub fn default_volumes_dir() -> Option<&'static Path> { if cfg!(target_os = "macos") { Some(Path::new("/Volumes")) } else { None } }
