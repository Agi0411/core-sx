//! Port of the project-manipulating handlers in `main.ts`: writing kits back, creating /
//! deleting kits, waves and tags, export, device sync and zip handling.
use crate::models::*;
use crate::spd::*;
use regex::Regex;
use std::fs;
use std::path::{Component, Path, PathBuf};

fn err<T>(m: impl Into<String>) -> Result<T> { Err(SpdError::Msg(m.into())) }
fn pad3(n: i64) -> String { format!("{:03}", n) }
fn js_round(x: f64) -> f64 { (x + 0.5).floor() }

/// (tag, value) pairs for every editable PadPrm field, in the TS order.
fn pad_replacements(p: &PadModel) -> Vec<(&'static str, f64)> {
    vec![
        ("Wv", p.wave_id as f64), ("WvLevel", p.wave_level), ("WvPan", p.wave_pan), ("PlayMode", p.play_mode),
        ("OutAsgn", p.output_assign), ("MuteGrp", p.mute_group), ("TempoSync", p.tempo_sync), ("PadMidiCh", p.midi_channel),
        ("NoteNum", p.note_number), ("MidiCtrl", p.midi_ctrl), ("Loop", p.loop_), ("TrigType", p.trigger_type), ("GateTime", p.gate_time),
        ("Dynamics", p.dynamics), ("VoiceAsgn", p.voice_assign), ("Reverse", p.reverse), ("SubWv", p.sub_wave_id as f64),
        ("SubWvLevel", p.sub_wave_level), ("SubWvPan", p.sub_wave_pan),
    ]
}

fn patch_kit_text(kit: &KitModel, mut raw: String) -> String {
    raw = replace_roland_name(&raw, &kit.name, "Nm", 8);
    raw = replace_numeric_tag(&raw, "Level", kit.level);
    raw = replace_numeric_tag(&raw, "Tempo", js_round(kit.tempo * 10.0));
    let re = Regex::new(r"(?s)<PadPrm>.*?</PadPrm>").unwrap();
    let mut i = 0usize;
    re.replace_all(&raw, |c: &regex::Captures| {
        let section = c[0].to_string();
        let out = match kit.pads.get(i) {
            Some(pad) => pad_replacements(pad).into_iter().fold(section, |acc, (t, v)| replace_numeric_tag(&acc, t, v)),
            None => section,
        };
        i += 1;
        out
    }).into_owned()
}

/// Writes the kit's edited fields into the `.spd` text file at `kit.source_path`.
pub fn apply_kit_updates(kit: &KitModel) -> Result<()> {
    let raw = String::from_utf8_lossy(&fs::read(&kit.source_path)?).into_owned();
    fs::write(&kit.source_path, patch_kit_text(kit, raw))?;
    Ok(())
}

pub fn make_empty_kit_from_template(template: &KitModel, slot: i64) -> KitModel {
    let mut raw = template.raw_text.clone();
    let name = format!("Kit {}", pad3(slot));
    raw = replace_roland_name(&raw, &name, "Nm", 8);
    raw = replace_numeric_tag(&raw, "Level", 100.0);
    raw = replace_numeric_tag(&raw, "Tempo", 1200.0);
    let defaults: [(&str, f64); 18] = [
        ("Wv", -1.0), ("WvLevel", 100.0), ("WvPan", 15.0), ("PlayMode", -1.0), ("OutAsgn", 0.0), ("MuteGrp", 0.0),
        ("TempoSync", 0.0), ("PadMidiCh", -1.0), ("MidiCtrl", 0.0), ("Loop", 0.0), ("TrigType", 0.0), ("GateTime", -1.0),
        ("Dynamics", 0.0), ("VoiceAsgn", 0.0), ("Reverse", 0.0), ("SubWv", -1.0), ("SubWvLevel", 100.0), ("SubWvPan", 15.0),
    ];
    let re = Regex::new(r"(?s)<PadPrm>.*?</PadPrm>").unwrap();
    raw = re.replace_all(&raw, |c: &regex::Captures| {
        defaults.iter().fold(c[0].to_string(), |acc, (t, v)| replace_numeric_tag(&acc, t, *v))
    }).into_owned();
    let pads = template.pads.iter().enumerate().map(|(index, p)| {
        let mut q = p.clone();
        q.index = index as i64; q.wave_id = -1; q.wave_name = None; q.wave_path = None; q.wave_data_path = None; q.wave_tag = None;
        q.wave_exists = false; q.wave_level = 100.0; q.wave_pan = 15.0; q.play_mode = -1.0; q.sub_wave_id = -1;
        q.note_number = if p.note_number >= 0.0 { p.note_number } else { 60.0 + index as f64 };
        q
    }).collect();
    KitModel {
        slot, file_name: format!("kit{}.spd", pad3(slot)), name, subtitle: String::new(), level: 100.0, tempo: 120.0,
        pads, raw_text: raw, source_path: template.source_path.clone(), is_new: Some(true),
    }
}

pub fn create_kit(project: &ProjectModel) -> Result<KitModel> {
    let used: std::collections::HashSet<i64> = project.kits.iter().map(|k| k.slot).collect();
    let mut slot = 0;
    while used.contains(&slot) && slot < 100 { slot += 1; }
    if slot >= 100 { return err("SPD-SX Kit 已達 100 組上限。"); }
    let template = project.kits.first().ok_or_else(|| SpdError::Msg("目前專案沒有可用的 Kit 範本。".into()))?;
    Ok(make_empty_kit_from_template(template, slot))
}

pub fn delete_kit(project: &ProjectModel, slot: i64) -> Result<ProjectModel> {
    if project.root_path.is_empty() { return err("目前沒有開啟 SPD-SX 專案。"); }
    let target = project.kits.iter().find(|k| k.slot == slot).ok_or_else(|| SpdError::Msg(format!("找不到 KIT {}", pad3(slot))))?;
    let name = if target.file_name.is_empty() { format!("kit{}.spd", pad3(slot)) } else { target.file_name.clone() };
    let file = Path::new(&project.root_path).join("KIT").join(name);
    if file.exists() { fs::remove_file(file)?; }
    parse_project(Path::new(&project.root_path))
}

pub fn safe_wave_file_name(value: &str) -> String {
    let base = Path::new(value).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let cleaned: String = base.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let cleaned = cleaned.trim().to_string();
    let cleaned = if cleaned.is_empty() { "sample.wav".to_string() } else { cleaned };
    if cleaned.to_lowercase().ends_with(".wav") { cleaned } else { format!("{}.wav", cleaned) }
}

fn first_free_wave_id(project: &ProjectModel) -> Result<i64> {
    let used: std::collections::HashSet<i64> = project.waves.iter().map(|w| w.id).collect();
    (0..500).find(|id| !used.contains(id)).map_or_else(|| err("SPD-SX Wave 插槽已達 500 個上限。"), Ok)
}

fn utf16_prefix(s: &str, n: usize) -> Vec<u16> { s.encode_utf16().take(n).collect() }

fn tag_prm_text(name: &str, order: usize) -> String {
    let codes = utf16_prefix(name, 12);
    let lines: Vec<String> = (0..12).map(|i| format!("\t\t<Nm{}>{}</Nm{}>", i, codes.get(i).copied().unwrap_or(0), i)).collect();
    format!("<TagPrm>\n{}\n\t\t<Order>{}</Order>\n\t</TagPrm>\n", lines.join("\n"), order)
}

pub fn append_tag(root: &Path, name: &str) -> Result<usize> {
    let tag_path = root.join("SYSTEM").join("tag_list.spd");
    if !tag_path.exists() { return err("找不到 SYSTEM/tag_list.spd"); }
    let raw = String::from_utf8_lossy(&fs::read(&tag_path)?).into_owned();
    let re = Regex::new(r"(?s)<TagPrm>(.*?)</TagPrm>").unwrap();
    let tags: Vec<String> = re.captures_iter(&raw).map(|c| decode_roland_name(&c[1])).collect();
    let wanted = name.trim().to_lowercase();
    if let Some(i) = tags.iter().position(|v| v.to_lowercase() == wanted) { return Ok(i); }
    let order = tags.len();
    let text = tag_prm_text(name.trim(), order);
    let end = Regex::new(r"(?i)</TagList>\s*$").unwrap();
    let out = end.replace(&raw, |_: &regex::Captures| format!("{}</TagList>\n", text)).into_owned();
    fs::write(&tag_path, out)?;
    Ok(order)
}

pub fn add_tag(project: &ProjectModel, name: &str) -> Result<ProjectModel> {
    let name = name.trim();
    if name.is_empty() { return err("分類名稱不可為空。"); }
    append_tag(Path::new(&project.root_path), name)?;
    parse_project(Path::new(&project.root_path))
}

fn import_one_wave(root: &Path, project: &ProjectModel, source: &Path, tag_index: i64) -> Result<()> {
    let id = first_free_wave_id(project)?;
    let bank = format!("{:02}", id / 100);
    let slot = id % 100;
    let file_name = safe_wave_file_name(&source.to_string_lossy());
    let data_dir = root.join("WAVE").join("DATA").join(&bank);
    let prm_dir = root.join("WAVE").join("PRM").join(&bank);
    fs::create_dir_all(&data_dir)?; fs::create_dir_all(&prm_dir)?;
    fs::copy(source, data_dir.join(&file_name))?;
    let stem = Regex::new(r"\.[^.]+$").unwrap().replace(&file_name, "").into_owned();
    let enc = utf16_prefix(&stem, 12);
    let lines: Vec<String> = (0..12).map(|i| format!("\t<Nm{}>{}</Nm{}>", i, enc.get(i).copied().unwrap_or(0), i)).collect();
    let prm = format!("<WvPrm>\n{}\n\t<Path>{}/{}</Path>\n\t<Tag>{}</Tag>\n</WvPrm>\n", lines.join("\n"), bank, file_name.replace('\\', "/"), if tag_index >= 0 { tag_index } else { 0 });
    fs::write(prm_dir.join(format!("{:02}.spd", slot)), prm)?;
    Ok(())
}

/// Imports one or more `.wav` / `.wave` files as new Wave slots (`wave:add` / `wave:addMany`).
pub fn add_waves(project: &ProjectModel, sources: &[PathBuf], tag_index: i64) -> Result<ProjectModel> {
    if project.root_path.is_empty() { return err("目前沒有開啟專案。"); }
    let mut seen = std::collections::HashSet::new();
    let sources: Vec<&PathBuf> = sources.iter().filter(|p| !p.as_os_str().is_empty() && seen.insert((*p).clone())).collect();
    if sources.is_empty() { return Ok(project.clone()); }
    let root = Path::new(&project.root_path);
    let mut next = project.clone();
    for source in sources {
        if !source.is_file() { continue; }
        let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext != "wav" && ext != "wave" { continue; }
        let current = parse_project(root)?;
        import_one_wave(root, &current, source, tag_index)?;
        next = parse_project(root)?;
    }
    Ok(next)
}

pub fn delete_wave(project: &ProjectModel, wave_id: i64) -> Result<ProjectModel> {
    let wave = project.waves.iter().find(|w| w.id == wave_id).ok_or_else(|| SpdError::Msg("找不到指定 Wave".into()))?;
    let used = project.kits.iter().any(|k| k.pads.iter().any(|p| p.wave_id == wave.id || p.sub_wave_id == wave.id));
    if used { return err(format!("Wave {} 目前仍被 Pad 使用，請先解除指派再刪除。", wave.id)); }
    if let Some(p) = &wave.source_prm_path { if Path::new(p).exists() { fs::remove_file(p)?; } }
    if let Some(p) = &wave.data_path { if !p.is_empty() && Path::new(p).exists() { fs::remove_file(p)?; } }
    parse_project(Path::new(&project.root_path))
}

fn copy_recursive(src: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "__MACOSX" || name == ".DS_Store" { continue; }
        let (s, d) = (entry.path(), dest.join(&name));
        if entry.file_type()?.is_dir() { copy_recursive(&s, &d)?; } else { fs::copy(&s, &d)?; }
    }
    Ok(())
}

/// `2026-11-13_12-34-56-789` (UTC) — the same stamp the Electron build used for export folders.
pub fn export_stamp() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let (secs, ms) = (d.as_secs() as i64, d.subsec_millis());
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}", year, month, day, rem / 3600, rem % 3600 / 60, rem % 60, ms)
}

/// Copies the project to `<dest_parent>/SPD-SX-Editor-<stamp>/Roland/SPD-SX` and applies all kit edits there.
pub fn export_project(project: &ProjectModel, dest_parent: &Path) -> Result<PathBuf> {
    let dest = dest_parent.join(format!("SPD-SX-Editor-{}", export_stamp()));
    let exported = dest.join("Roland").join("SPD-SX");
    copy_recursive(Path::new(&project.root_path), &exported)?;
    for kit in &project.kits {
        let target = exported.join("KIT").join(&kit.file_name);
        if !target.exists() && kit.is_new == Some(true) { fs::write(&target, &kit.raw_text)?; }
        if target.exists() {
            let mut local = kit.clone();
            local.source_path = target.to_string_lossy().into_owned();
            apply_kit_updates(&local)?;
        }
    }
    Ok(dest)
}

pub fn sync_kits_to_device(project: &ProjectModel, device_root: &Path) -> Result<usize> {
    let kit_dir = device_root.join("KIT");
    fs::create_dir_all(&kit_dir)?;
    let mut n = 0;
    for kit in &project.kits {
        let target = kit_dir.join(&kit.file_name);
        fs::write(&target, &kit.raw_text)?;
        let mut local = kit.clone();
        local.source_path = target.to_string_lossy().into_owned();
        apply_kit_updates(&local)?;
        n += 1;
    }
    Ok(n)
}

pub fn sync_waves_to_device(project_root: &Path, device_root: &Path, wave_paths: &[PathBuf]) -> Result<usize> {
    let mut n = 0;
    for wp in wave_paths {
        if !wp.is_absolute() || !wp.exists() { continue; }
        let rel = match wp.strip_prefix(project_root) { Ok(r) if !r.as_os_str().is_empty() => r, _ => continue };
        if rel.components().any(|c| matches!(c, Component::ParentDir)) { continue; }
        let target = device_root.join(rel);
        let same_target = wp == &target || matches!((fs::canonicalize(wp), fs::canonicalize(&target)), (Ok(a), Ok(b)) if a == b);
        if same_target { continue; }
        if let Some(parent) = target.parent() { fs::create_dir_all(parent)?; }
        fs::copy(wp, &target)?;
        n += 1;
    }
    Ok(n)
}

#[derive(Debug, Clone, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult { pub synced: bool, pub path: String, pub kits_synced: usize, pub waves_synced: usize }

pub fn sync_project(project: &ProjectModel, wave_paths: &[PathBuf], device: &DeviceStatus) -> Result<SyncResult> {
    let root = match (&device.connected, &device.root_path) {
        (true, Some(r)) => PathBuf::from(r),
        _ => return err(device.reason.clone().unwrap_or_else(|| "找不到 SPD-SX".into())),
    };
    let kits_synced = sync_kits_to_device(project, &root)?;
    let waves_synced = sync_waves_to_device(Path::new(&project.root_path), &root, wave_paths)?;
    Ok(SyncResult { synced: true, path: root.to_string_lossy().into_owned(), kits_synced, waves_synced })
}

/// Extracts a Roland backup `.zip` into a fresh temp folder (replaces the `/usr/bin/unzip` call).
pub fn extract_zip(zip_path: &Path) -> Result<PathBuf> {
    let temp = tempfile::Builder::new().prefix("spd-sx-editor-").tempdir().map_err(SpdError::Io)?.into_path();
    let mut archive = zip::ZipArchive::new(fs::File::open(zip_path)?).map_err(|e| SpdError::Msg(e.to_string()))?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| SpdError::Msg(e.to_string()))?;
        let Some(rel) = file.enclosed_name().map(|p| p.to_path_buf()) else { continue };
        let out = temp.join(rel);
        if file.is_dir() { fs::create_dir_all(&out)?; continue; }
        if let Some(parent) = out.parent() { fs::create_dir_all(parent)?; }
        std::io::copy(&mut file, &mut fs::File::create(&out)?)?;
    }
    Ok(temp)
}

/// `project:open` — a backup folder or a `.zip`.
pub fn open_project(selected: &Path) -> Result<ProjectModel> {
    let s = selected.to_string_lossy().replace("file://", "");
    let selected = PathBuf::from(s);
    if selected.is_file() && selected.extension().map(|e| e.to_string_lossy().to_lowercase() == "zip").unwrap_or(false) {
        let temp = extract_zip(&selected)?;
        let mut p = parse_project(&temp)?;
        p.temp_root = Some(temp.to_string_lossy().into_owned());
        return Ok(p);
    }
    parse_project(&selected)
}
