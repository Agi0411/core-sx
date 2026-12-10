//! Computer-audio library scanning and file access (`sound:*` and `wave:read/write/save` handlers).
use serde::Serialize;
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

pub const AUDIO_EXTENSIONS: [&str; 15] = ["wav", "wave", "aif", "aiff", "aifc", "mp3", "ogg", "oga", "opus", "m4a", "mp4", "aac", "flac", "webm", "weba"];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AudioFile { pub name: String, pub path: String, pub size: u64, pub extension: String }
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AudioGroup { pub name: String, pub path: String, pub files: Vec<AudioFile> }
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioLibrary { pub root_path: String, pub groups: Vec<AudioGroup>, pub supported_extensions: Vec<String> }

/// Case-insensitive, digit-aware ordering (≈ `localeCompare(…, {numeric:true, sensitivity:'base'})`).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().collect(), b.to_lowercase().chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() { i += 1; }
            while j < b.len() && b[j].is_ascii_digit() { j += 1; }
            let (na, nb): (String, String) = (a[si..i].iter().collect(), b[sj..j].iter().collect());
            let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
            let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
            if o != Ordering::Equal { return o; }
        } else {
            if a[i] != b[j] { return a[i].cmp(&b[j]); }
            i += 1; j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

fn ext_of(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

pub fn list_audio_files_in_dir(dir: &Path) -> std::io::Result<Vec<AudioFile>> {
    let mut v: Vec<AudioFile> = fs::read_dir(dir)?.flatten().filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .filter(|e| AUDIO_EXTENSIONS.contains(&ext_of(&e.path()).as_str()))
        .map(|e| AudioFile { name: e.file_name().to_string_lossy().into(), path: e.path().to_string_lossy().into(),
            size: e.metadata().map(|m| m.len()).unwrap_or(0), extension: ext_of(&e.path()) }).collect();
    v.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(v)
}

pub fn scan_audio_library(root: &Path) -> Result<AudioLibrary, String> {
    if root.as_os_str().is_empty() || !root.is_absolute() || !root.exists() { return Err("音源資料夾不存在。".into()); }
    let mut groups: Vec<AudioGroup> = vec![];
    let mut seen = std::collections::HashSet::<String>::new();
    let mut queue = std::collections::VecDeque::from([root.to_path_buf()]);
    while let Some(dir) = queue.pop_front() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        let entries: Vec<_> = rd.flatten().collect();
        let audio = list_audio_files_in_dir(&dir).unwrap_or_default();
        if !audio.is_empty() {
            let rel = dir.strip_prefix(root).unwrap_or(Path::new("")).to_path_buf();
            let base = if rel.as_os_str().is_empty() { root.file_name() } else { dir.file_name() }.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let mut name = if base.is_empty() { "Audio".to_string() } else { base };
            if seen.contains(&name) {
                name = if rel.as_os_str().is_empty() { format!("{} / Root", name) }
                       else { rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join(" / ") };
            }
            let (mut suffix, original) = (2, name.clone());
            while seen.contains(&name) { name = format!("{} {}", original, suffix); suffix += 1; }
            seen.insert(name.clone());
            groups.push(AudioGroup { name, path: dir.to_string_lossy().into(), files: audio });
        }
        for e in entries {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && n != "__MACOSX" && !n.starts_with('.') { queue.push_back(e.path()); }
        }
    }
    groups.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    Ok(AudioLibrary { root_path: root.to_string_lossy().into(), groups, supported_extensions: AUDIO_EXTENSIONS.iter().map(|s| s.to_string()).collect() })
}

/// Reads a bundled UI sound (`sound:readBuiltin`): sanitised style/file, ≤ 8 MB, `None` when missing.
pub fn read_builtin(base: &Path, style: &str, file_name: &str) -> Option<Vec<u8>> {
    let safe_style: String = style.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    let safe_name = Path::new(file_name).file_name()?.to_string_lossy().into_owned();
    if safe_style.is_empty() || safe_name.is_empty() || safe_name != file_name { return None; }
    let p = base.join(safe_style).join(safe_name);
    let md = fs::metadata(&p).ok()?;
    if !md.is_file() || md.len() > 8 * 1024 * 1024 { return None; }
    fs::read(p).ok()
}

/// `sound:read` / `wave:read` — absolute path required, 128 MB cap.
pub fn read_audio_file(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if path.as_os_str().is_empty() || !path.is_absolute() || !path.exists() { return Ok(None); }
    let md = fs::metadata(path).map_err(|e| e.to_string())?;
    if md.len() > 128 * 1024 * 1024 { return Err("音訊檔案超過 128 MB。".into()); }
    fs::read(path).map(Some).map_err(|e| e.to_string())
}

pub fn write_wave(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    if !path.is_absolute() { return Err("Wave 路徑無效".into()); }
    fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

/// Wire format for the UI: `[u32 channels][u32 sampleRate][u32 frames]` then planar little-endian f32 samples.
pub fn pack_decoded(buf: &crate::fx::AudioBuf) -> Vec<u8> {
    let (ch, frames) = (buf.channels.len(), buf.len());
    let mut out = Vec::with_capacity(12 + ch * frames * 4);
    out.extend_from_slice(&(ch as u32).to_le_bytes()); out.extend_from_slice(&(buf.sample_rate as u32).to_le_bytes()); out.extend_from_slice(&(frames as u32).to_le_bytes());
    for c in &buf.channels { for s in c { out.extend_from_slice(&s.to_le_bytes()); } }
    out
}
