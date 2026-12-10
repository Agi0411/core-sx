//! Core SX (Tauri shell). All logic lives in `core-sx-core`; this file only maps the
//! `window.spd` API of the original Electron preload onto Tauri commands and events.
use core_sx_core::audio_out::{list_output_devices, AudioHandle, OutputDeviceInfo};
use core_sx_core::device::{default_volumes_dir, find_spd_root};
use core_sx_core::engine::{test_tone, LayerPayload, MetronomeConfig, MetronomeRoute, PadBank, Routing, PAD_COUNT};
use core_sx_core::midi::{MidiEvent, MidiManager, MidiPorts, MidiStatus, MidiPortInfo};
use core_sx_core::models::{DeviceStatus, KitModel, ProjectModel};
use core_sx_core::project;
use core_sx_core::session::{midi_snapshot, DevicePoller, POLL_INTERVAL};
use core_sx_core::sound;
use core_sx_core::spd::parse_project;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

type CmdResult<T> = Result<T, String>;
fn err<E: ToString>(e: E) -> String { e.to_string() }

pub struct AppState { midi: Mutex<MidiManager>, bank: Mutex<PadBank>, audio: Mutex<Option<AudioHandle>>, metronome_cfg: Mutex<(MetronomeConfig, MetronomeRoute, bool)>, metronome_pulse: Arc<AtomicU64> }

fn current_device() -> DeviceStatus { find_spd_root(default_volumes_dir(), midi_snapshot) }

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn header(req: &Request<'_>, name: &str) -> CmdResult<String> {
    req.headers().get(name).and_then(|v| v.to_str().ok()).map(percent_decode).ok_or_else(|| format!("missing header {name}"))
}
fn raw_body<'a>(req: &'a Request<'_>) -> CmdResult<&'a Vec<u8>> {
    match req.body() { InvokeBody::Raw(b) => Ok(b), _ => Err("expected a raw binary body".into()) }
}
fn bytes_response(r: Result<Option<Vec<u8>>, String>) -> CmdResult<Response> { r.map(|o| Response::new(o.unwrap_or_default())) }

// ------------------------------------------------------------------ app / project
#[tauri::command] fn app_version(app: AppHandle) -> String { app.package_info().version.to_string() }

#[tauri::command]
async fn project_open(app: AppHandle) -> CmdResult<Option<ProjectModel>> {
    // the native picker of Tauri cannot choose a folder *or* a zip in one dialog, so ask first
    let folder = app.dialog().message("要開啟哪一種 SPD-SX 備份？").title("開啟 SPD-SX 備份")
        .buttons(MessageDialogButtons::OkCancelCustom("資料夾".into(), "ZIP 檔".into())).blocking_show();
    let picked = if folder { app.dialog().file().set_title("選擇 SPD-SX 備份資料夾").blocking_pick_folder() }
                 else { app.dialog().file().set_title("選擇 SPD-SX 備份 ZIP").add_filter("SPD-SX Backup", &["zip"]).blocking_pick_file() };
    let Some(p) = picked else { return Ok(None) };
    project::open_project(&p.into_path().map_err(err)?).map(Some).map_err(err)
}

#[tauri::command]
fn project_open_device() -> CmdResult<ProjectModel> {
    let d = current_device();
    match (&d.connected, &d.root_path) {
        (true, Some(root)) => parse_project(Path::new(root)).map_err(err),
        _ => Err(d.reason.unwrap_or_else(|| "找不到 SPD-SX。請確認 SPD-SX 已連接，且 USB MODE = WAVE MGR。".into())),
    }
}

#[tauri::command]
async fn project_export(app: AppHandle, project: ProjectModel) -> CmdResult<Value> {
    let Some(p) = app.dialog().file().set_title("選擇匯出 SPD-SX 備份的位置").blocking_pick_folder() else { return Ok(json!({ "canceled": true })) };
    let dest = project::export_project(&project, &p.into_path().map_err(err)?).map_err(err)?;
    reveal(&dest);
    Ok(json!({ "canceled": false, "path": dest.to_string_lossy() }))
}

fn reveal(path: &Path) {
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").arg("-R").arg(path).spawn(); }
    #[cfg(not(target_os = "macos"))] { let _ = path; }
}

#[tauri::command] fn project_create_kit(project: ProjectModel) -> CmdResult<KitModel> { project::create_kit(&project).map_err(err) }
#[tauri::command] fn project_delete_kit(project: ProjectModel, slot: i64) -> CmdResult<ProjectModel> { project::delete_kit(&project, slot).map_err(err) }
#[tauri::command] fn wave_add_many(project: ProjectModel, sources: Vec<String>, tag_index: i64) -> CmdResult<ProjectModel> {
    let paths: Vec<PathBuf> = sources.into_iter().map(PathBuf::from).collect();
    project::add_waves(&project, &paths, tag_index).map_err(err)
}
#[tauri::command]
async fn wave_add(app: AppHandle, project: ProjectModel, tag_index: i64) -> CmdResult<Option<ProjectModel>> {
    if project.root_path.is_empty() { return Err("目前沒有開啟專案。".into()); }
    let Some(p) = app.dialog().file().set_title("選擇 Wave Sample").add_filter("WAV Audio", &["wav", "wave"]).blocking_pick_file() else { return Ok(None) };
    project::add_waves(&project, &[p.into_path().map_err(err)?], tag_index).map(Some).map_err(err)
}
#[tauri::command] fn wave_delete(project: ProjectModel, wave_id: i64) -> CmdResult<ProjectModel> { project::delete_wave(&project, wave_id).map_err(err) }
#[tauri::command] fn tag_add(project: ProjectModel, name: String) -> CmdResult<ProjectModel> { project::add_tag(&project, &name).map_err(err) }

// ------------------------------------------------------------------ files / sound library
#[tauri::command] fn wave_read(file_path: String) -> CmdResult<Response> { bytes_response(sound::read_audio_file(Path::new(&file_path))) }
#[tauri::command] fn sound_read(file_path: String) -> CmdResult<Response> { bytes_response(sound::read_audio_file(Path::new(&file_path))) }
#[tauri::command] fn sound_list_files(dir_path: String) -> CmdResult<Vec<sound::AudioFile>> { sound::list_audio_files_in_dir(Path::new(&dir_path)).map_err(err) }
#[tauri::command] fn sound_scan_library(root_path: String) -> CmdResult<sound::AudioLibrary> { sound::scan_audio_library(Path::new(&root_path)) }
#[tauri::command]
async fn sound_choose_folder(app: AppHandle) -> CmdResult<Option<String>> {
    Ok(app.dialog().file().set_title("選擇 SPD Pad 音源資料夾").blocking_pick_folder().and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned()))
}
fn safe_kit_filename(name: &str, idx: usize) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
    let trimmed = cleaned.trim();
    let base = if trimmed.is_empty() { format!("kit_{}", idx + 1) } else { trimmed.to_string() };
    format!("{:02}_{}.json", idx + 1, base)
}
#[tauri::command]
async fn kit_export_folder(app: AppHandle, kits: Vec<Value>) -> CmdResult<Value> {
    if kits.is_empty() { return Err("目前沒有可匯出的 Kit。".into()); }
    let Some(parent) = app.dialog().file().set_title("選擇匯出 Kit 資料夾的位置").blocking_pick_folder() else { return Ok(json!({ "canceled": true })) };
    let parent_path = parent.into_path().map_err(err)?;
    let dest = parent_path.join(format!("CoreSX-Kits-{}", project::export_stamp()));
    std::fs::create_dir_all(&dest).map_err(err)?;
    let manifest = json!({
        "format": "core-sx-kit-folder",
        "version": 1,
        "exportedAt": core_sx_core::settings::iso_now(),
        "kits": kits,
    });
    std::fs::write(dest.join("manifest.json"), serde_json::to_vec_pretty(&manifest).map_err(err)?).map_err(err)?;
    for (idx, kit) in kits.iter().enumerate() {
        let name = kit.get("name").and_then(|v| v.as_str()).unwrap_or("Kit");
        let file_name = safe_kit_filename(name, idx);
        std::fs::write(dest.join(file_name), serde_json::to_vec_pretty(kit).map_err(err)?).map_err(err)?;
    }
    reveal(&dest);
    Ok(json!({ "canceled": false, "path": dest.to_string_lossy(), "count": kits.len() }))
}
#[tauri::command]
async fn kit_import_folder(app: AppHandle) -> CmdResult<Value> {
    let Some(picked) = app.dialog().file().set_title("選擇要匯入的 Kit 資料夾").blocking_pick_folder() else { return Ok(json!({ "canceled": true })) };
    let dir = picked.into_path().map_err(err)?;
    let mut files: Vec<Value> = Vec::new();
    let collect_dir = |d: &Path, out: &mut Vec<Value>| -> Result<(), std::io::Error> {
        if !d.is_dir() { return Ok(()); }
        let mut entries: Vec<_> = std::fs::read_dir(d)?.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("json")).unwrap_or(false) {
                if let Ok(content) = std::fs::read_to_string(&p) {
                    out.push(json!({ "name": entry.file_name().to_string_lossy(), "content": content }));
                }
            }
        }
        Ok(())
    };
    collect_dir(&dir, &mut files).map_err(err)?;
    collect_dir(&dir.join("kits"), &mut files).map_err(err)?;
    Ok(json!({ "canceled": false, "path": dir.to_string_lossy(), "files": files }))
}
#[tauri::command]
async fn setlist_export_file(app: AppHandle, default_name: String, content: String) -> CmdResult<Value> {
    let safe_name = if default_name.trim().is_empty() { "CoreSX-Setlist.json".to_string() } else { default_name };
    let Some(p) = app.dialog().file().set_title("匯出歌單").set_file_name(&safe_name).add_filter("Core SX Setlist", &["json"]).blocking_save_file()
        else { return Ok(json!({ "canceled": true })) };
    let path = p.into_path().map_err(err)?;
    std::fs::write(&path, content).map_err(err)?;
    reveal(&path);
    Ok(json!({ "canceled": false, "path": path.to_string_lossy() }))
}
#[tauri::command]
async fn setlist_import_file(app: AppHandle) -> CmdResult<Value> {
    let Some(p) = app.dialog().file().set_title("選擇要匯入的歌單檔案").add_filter("Core SX Setlist", &["json"]).blocking_pick_file()
        else { return Ok(json!({ "canceled": true })) };
    let path = p.into_path().map_err(err)?;
    let content = std::fs::read_to_string(&path).map_err(err)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("setlist.json").to_string();
    Ok(json!({ "canceled": false, "path": path.to_string_lossy(), "name": name, "content": content }))
}
/// Decodes any supported audio file with the Rust decoder and returns it for the waveform display:
/// `[u32 channels][u32 sampleRate][u32 frames]` + planar little-endian f32 samples. Empty = file not found.
#[tauri::command]
async fn sound_decode(state: State<'_, AppState>, file_path: String) -> CmdResult<Response> {
    if file_path.is_empty() || !Path::new(&file_path).is_absolute() || !Path::new(&file_path).exists() { return Ok(Response::new(Vec::new())); }
    let buf = state.bank.lock().unwrap().decode_cached(&file_path).map_err(err)?;
    let out = sound::pack_decoded(&buf);
    Ok(Response::new(out))
}
#[tauri::command] fn sound_exists(file_path: String) -> bool { let p = Path::new(&file_path); !file_path.is_empty() && p.is_absolute() && p.is_file() }
#[tauri::command]
fn wave_write(request: Request<'_>) -> CmdResult<Value> {
    let path = header(&request, "x-file-path")?;
    let written = sound::write_wave(Path::new(&path), raw_body(&request)?)?;
    Ok(json!({ "written": true, "path": written.to_string_lossy() }))
}
#[tauri::command]
async fn wave_save(app: AppHandle, request: Request<'_>) -> CmdResult<Value> {
    let name = header(&request, "x-default-name").unwrap_or_else(|_| "edited-wave.wav".into());
    let bytes = raw_body(&request)?.clone();
    let Some(p) = app.dialog().file().set_title("儲存編輯後的 Wave").set_file_name(if name.is_empty() { "edited-wave.wav" } else { &name }).add_filter("WAV Audio", &["wav"]).blocking_save_file()
        else { return Ok(json!({ "canceled": true })) };
    let path = p.into_path().map_err(err)?;
    std::fs::write(&path, bytes).map_err(err)?;
    reveal(&path);
    Ok(json!({ "canceled": false, "path": path.to_string_lossy() }))
}

// ------------------------------------------------------------------ device
#[tauri::command] fn device_status() -> DeviceStatus { current_device() }
#[tauri::command]
fn device_sync_project(project: ProjectModel, wave_paths: Option<Vec<String>>) -> CmdResult<project::SyncResult> {
    let paths: Vec<PathBuf> = wave_paths.unwrap_or_default().into_iter().map(PathBuf::from).collect();
    project::sync_project(&project, &paths, &current_device()).map_err(err)
}

// ------------------------------------------------------------------ MIDI
#[tauri::command] fn midi_ports() -> CmdResult<MidiPorts> { MidiManager::list_ports() }
#[tauri::command] fn midi_status(state: State<AppState>) -> MidiStatus { state.midi.lock().unwrap().status() }
#[tauri::command] fn midi_open_input(state: State<AppState>, port_index: usize) -> CmdResult<MidiPortInfo> { state.midi.lock().unwrap().open_input(port_index) }
#[tauri::command] fn midi_open_output(state: State<AppState>, port_index: usize) -> CmdResult<MidiPortInfo> { state.midi.lock().unwrap().open_output(port_index) }
#[tauri::command] fn midi_close_input(state: State<AppState>) -> MidiStatus { let mut m = state.midi.lock().unwrap(); m.close_input(); m.status() }
#[tauri::command] fn midi_close_output(state: State<AppState>) -> MidiStatus { let mut m = state.midi.lock().unwrap(); m.close_output(); m.status() }
#[tauri::command] fn midi_virtual(state: State<AppState>, enabled: bool) -> MidiStatus { state.midi.lock().unwrap().set_virtual_port(enabled) }
#[tauri::command] fn midi_send(state: State<AppState>, bytes: Vec<u8>) -> CmdResult<Vec<u8>> { state.midi.lock().unwrap().send(&bytes) }
#[tauri::command] fn midi_program_change(state: State<AppState>, channel: f64, program: f64) -> CmdResult<Vec<u8>> { state.midi.lock().unwrap().send_program_change(channel, program) }
#[tauri::command] fn midi_note(state: State<AppState>, channel: f64, note: f64, velocity: Option<f64>) -> CmdResult<()> { state.midi.lock().unwrap().send_note(channel, note, velocity.unwrap_or(110.0)) }
#[tauri::command] fn midi_identity_request(state: State<AppState>, device_id: Option<f64>) -> CmdResult<Vec<u8>> { state.midi.lock().unwrap().send_identity_request(device_id.unwrap_or(16.0)) }

// ------------------------------------------------------------------ audio engine (replaces Web Audio for pad playback)
fn pairs_from(v: &[usize]) -> [usize; PAD_COUNT] { std::array::from_fn(|i| v.get(i).copied().unwrap_or(i)) }
fn routing_from(s: &str) -> Routing { if s == "perPad" { Routing::PerPad } else { Routing::Stereo } }
fn audio_info(h: &AudioHandle) -> Value { json!({ "channels": h.channels, "sampleRate": h.sample_rate, "bufferFrames": h.buffer_frames, "monitor": h.has_monitor(), "metronomeChannels": h.metronome_channels, "dedicatedMetronome": h.has_dedicated_metronome() }) }

/// Every output device of the system (CoreAudio), including virtual ones such as BlackHole.
#[tauri::command] fn audio_outputs() -> CmdResult<Vec<OutputDeviceInfo>> { list_output_devices() }

/// (Re)opens the output. `deviceId` / `monitorId` / `metronomeDeviceId` are device names, `"default"`, `"same"`, `"monitor"` or empty.
#[tauri::command]
fn audio_start(state: State<AppState>, device_id: Option<String>, monitor_id: Option<String>, metronome_device_id: Option<String>, routing: Option<String>, pairs: Option<Vec<usize>>, buffer_frames: Option<u32>, mono: Option<bool>) -> CmdResult<Value> {
    let mut guard = state.audio.lock().unwrap();
    *guard = None;   // closes the old streams first (some interfaces cannot be opened twice)
    let main = device_id.filter(|d| !d.is_empty());
    let monitor = monitor_id.filter(|d| !d.is_empty() && Some(d) != main.as_ref());
    let met_dev = metronome_device_id.filter(|d| !d.is_empty());
    let h = AudioHandle::start_full(main, monitor, met_dev, routing_from(routing.as_deref().unwrap_or("stereo")), pairs_from(&pairs.unwrap_or_default()), buffer_frames, state.metronome_pulse.clone())?;
    h.set_mono(mono.unwrap_or(false));
    let (mcfg, mroute, mon_only) = state.metronome_cfg.lock().unwrap().clone();
    if mcfg.enabled { h.set_metronome(mcfg, mroute, mon_only); }
    let info = audio_info(&h);
    *guard = Some(h);
    Ok(info)
}
#[tauri::command] fn audio_stop(state: State<AppState>) { *state.audio.lock().unwrap() = None; }
#[tauri::command]
fn audio_routing(state: State<AppState>, routing: String, pairs: Vec<usize>) -> CmdResult<()> {
    match state.audio.lock().unwrap().as_ref() { Some(h) => { h.set_routing(routing_from(&routing), pairs_from(&pairs)); Ok(()) } None => Err("音訊輸出尚未啟動".into()) }
}
#[tauri::command]
fn audio_mono(state: State<AppState>, mono: bool) -> CmdResult<()> {
    match state.audio.lock().unwrap().as_ref() { Some(h) => { h.set_mono(mono); Ok(()) } None => Err("音訊輸出尚未啟動".into()) }
}
#[tauri::command]
async fn audio_warm(state: State<'_, AppState>, pad: usize, layers: Vec<LayerPayload>) -> CmdResult<()> {
    if pad >= PAD_COUNT { return Err(format!("PAD {pad} 不存在")); }
    let mut bank = state.bank.lock().unwrap();
    for l in &layers {
        let _ = bank.prepare_payload(Some(pad), l, 127.0);
    }
    Ok(())
}
#[tauri::command]
fn audio_click(state: State<AppState>, kind: String, preset: String, pitch: f64, volume: f64, channel: Option<String>, monitor_only: Option<bool>) -> CmdResult<()> {
    let route = MetronomeRoute::parse(channel.as_deref().unwrap_or("pair:0"));
    match state.audio.lock().unwrap().as_ref() {
        Some(h) => { h.preview_metronome(&kind, &preset, pitch, volume, route, monitor_only.unwrap_or(false)); Ok(()) }
        None => Err("音訊輸出尚未啟動".into()),
    }
}
#[tauri::command]
fn audio_metronome_set(state: State<AppState>, enabled: bool, bpm: f64, beats: usize, note_value: String, every_beat_accent: bool, preset: String, pitch: f64, volume: f64, channel: Option<String>, monitor_only: Option<bool>) -> CmdResult<()> {
    let subdivisions = match note_value.as_str() { "1/8" => 2, "1/8t" => 3, "1/16" => 4, _ => 1 };
    let cfg = MetronomeConfig { enabled, muted: false, bpm, beats, subdivisions, every_beat_accent, preset, pitch_st: pitch, volume };
    let route = MetronomeRoute::parse(channel.as_deref().unwrap_or("pair:0"));
    let mon_only = monitor_only.unwrap_or(false);
    *state.metronome_cfg.lock().unwrap() = (cfg.clone(), route, mon_only);
    if !enabled { state.metronome_pulse.store(0, Ordering::Relaxed); }
    if let Some(h) = state.audio.lock().unwrap().as_ref() { h.set_metronome(cfg, route, mon_only); }
    Ok(())
}
#[tauri::command]
fn audio_metronome_pulse(state: State<AppState>) -> Value {
    let p = state.metronome_pulse.load(Ordering::Relaxed);
    let seq = (p >> 16) as u32;
    let beat = ((p >> 8) & 0xff) as u8;
    let sub = ((p >> 2) & 0x3f) as u8;
    let kind = match p & 0x3 { 0 => "accent", 1 => "beat", _ => "sub" };
    json!({ "seq": seq, "beat": beat, "sub": sub, "kind": kind })
}
/// One pad hit: every layer is prepared first, then all layers start together (MAIN + SUB).
#[tauri::command]
async fn audio_hit(state: State<'_, AppState>, pad: usize, velocity: f64, music_volume: f64, layers: Vec<LayerPayload>) -> CmdResult<()> {
    if pad >= PAD_COUNT { return Err(format!("PAD {pad} 不存在")); }
    let prepared = {
        let mut bank = state.bank.lock().unwrap();
        bank.music_volume = music_volume;
        layers.iter().map(|l| bank.prepare_payload(Some(pad), l, velocity)).collect::<Result<Vec<_>, _>>().map_err(err)?
    };
    match state.audio.lock().unwrap().as_ref() { Some(h) => { h.start_voices(Some(pad), prepared); Ok(()) } None => Err("音訊輸出尚未啟動".into()) }
}
/// Library preview (SPD Pad source list): replaces the previous preview, pad voices are untouched.
#[tauri::command]
async fn audio_preview(state: State<'_, AppState>, file_path: String, music_volume: f64) -> CmdResult<()> {
    let layer = LayerPayload { layer: core_sx_core::engine::Layer::Main, file_path, volume: 100.0, pan: 0.0, fx: None, edits: None };
    let prepared = { let mut bank = state.bank.lock().unwrap(); bank.music_volume = music_volume; bank.prepare_payload(None, &layer, 127.0).map_err(err)? };
    match state.audio.lock().unwrap().as_ref() { Some(h) => { h.start_preview(prepared); Ok(()) } None => Err("音訊輸出尚未啟動".into()) }
}
#[tauri::command] fn audio_stop_preview(state: State<AppState>) { if let Some(h) = state.audio.lock().unwrap().as_ref() { h.stop_preview(); } }
#[tauri::command] fn audio_stop_pad(state: State<AppState>, pad: usize) { if let Some(h) = state.audio.lock().unwrap().as_ref() { h.stop_pad(pad); } }
#[tauri::command] fn audio_stop_all(state: State<AppState>) { if let Some(h) = state.audio.lock().unwrap().as_ref() { h.stop_all(); } }
#[tauri::command]
fn audio_test_tone(state: State<AppState>, pad: Option<usize>) -> CmdResult<()> {
    match state.audio.lock().unwrap().as_ref() { Some(h) => { h.start_voices(Some(pad.unwrap_or(0).min(PAD_COUNT - 1)), vec![test_tone()]); Ok(()) } None => Err("音訊輸出尚未啟動".into()) }
}
#[tauri::command]
fn audio_status(state: State<AppState>) -> Value {
    match state.audio.lock().unwrap().as_ref() { Some(h) => { let mut v = audio_info(h); v["running"] = json!(true); v["voices"] = json!(h.active_voices()); v } None => json!({ "running": false }) }
}

// ------------------------------------------------------------------ start-up
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // MIDI events → renderer ("midi:message" / "midi:status")
            let (tx, rx) = std::sync::mpsc::channel();
            app.manage(AppState { midi: Mutex::new(MidiManager::new(tx)), bank: Mutex::new(PadBank::new()), audio: Mutex::new(None), metronome_cfg: Mutex::new((MetronomeConfig::default(), MetronomeRoute::Pair(0), false)), metronome_pulse: Arc::new(AtomicU64::new(0)) });
            let handle = app.handle().clone();
            std::thread::spawn(move || { for ev in rx { match ev {
                MidiEvent::Message(m) => { let _ = handle.emit("midi:message", m); }
                MidiEvent::Status(s) => { let _ = handle.emit("midi:status", s); }
            } } });
            // device polling every 1.2 s → "device:status" (only when it changed)
            let handle = app.handle().clone();
            std::thread::spawn(move || { let mut poller = DevicePoller::new(); loop {
                if let Some(s) = poller.tick(default_volumes_dir(), midi_snapshot) { let _ = handle.emit("device:status", s); }
                std::thread::sleep(POLL_INTERVAL);
            } });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_version, project_open, project_open_device, project_export, project_create_kit, project_delete_kit,
            wave_add, wave_add_many, wave_delete, tag_add, wave_read, wave_write, wave_save,
            sound_read, sound_list_files, sound_scan_library, sound_choose_folder,
            kit_export_folder, kit_import_folder,
            setlist_export_file, setlist_import_file,
            device_status, device_sync_project,
            midi_ports, midi_status, midi_open_input, midi_open_output, midi_close_input, midi_close_output, midi_virtual,
            midi_send, midi_program_change, midi_note, midi_identity_request,
            audio_outputs, audio_start, audio_stop, audio_routing, audio_mono, audio_warm, audio_click, audio_metronome_set, audio_metronome_pulse, audio_hit, audio_stop_pad, audio_stop_all, audio_test_tone, audio_status, audio_preview, audio_stop_preview, sound_decode, sound_exists,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Core SX");
}
