//! Port of `spdParser.ts`: reads a Roland SPD-SX backup tree into a `ProjectModel`,
//! and the text-patching helpers used when writing kits back.
use crate::models::*;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum SpdError {
    #[error("{0}")]
    Msg(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, SpdError>;

fn read_text(p: &Path) -> Result<String> {
    let s = String::from_utf8_lossy(&fs::read(p)?).into_owned();
    Ok(s.strip_prefix('\u{feff}').map(str::to_owned).unwrap_or(s))
}

/// `<Name>number</Name>` pairs. Equivalent of the TS regex with a back-reference
/// (which the Rust regex crate lacks); later duplicates override earlier ones.
pub fn numeric_entries(section: &str) -> BTreeMap<String, f64> {
    let b = section.as_bytes();
    let mut out = BTreeMap::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' { i += 1; continue; }
        let mut j = i + 1;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') { j += 1; }
        if j == i + 1 || j >= b.len() || b[j] != b'>' { i += 1; continue; }
        let name = &section[i + 1..j];
        let mut k = j + 1;
        while k < b.len() && (b[k] as char).is_ascii_whitespace() { k += 1; }
        let ns = k;
        if k < b.len() && b[k] == b'-' { k += 1; }
        let ds = k;
        while k < b.len() && b[k].is_ascii_digit() { k += 1; }
        if k == ds { i += 1; continue; }
        if k + 1 < b.len() && b[k] == b'.' && b[k + 1].is_ascii_digit() {
            k += 1;
            while k < b.len() && b[k].is_ascii_digit() { k += 1; }
        }
        let num_end = k;
        while k < b.len() && (b[k] as char).is_ascii_whitespace() { k += 1; }
        let close = format!("</{}>", name);
        if section[k..].starts_with(&close) {
            if let Ok(v) = section[ns..num_end].parse::<f64>() { out.insert(name.to_string(), v); }
            i = k + close.len();
        } else {
            i += 1;
        }
    }
    out
}

fn re_nm() -> Regex { Regex::new(r"<Nm\d+>\s*(-?\d+)\s*</Nm\d+>").unwrap() }

fn codes_to_string(codes: impl Iterator<Item = i64>) -> String {
    // String.fromCharCode semantics (UTF-16 code units)
    let units: Vec<u16> = codes.filter(|n| *n > 0).map(|n| (n & 0xffff) as u16).collect();
    String::from_utf16_lossy(&units).replace('\0', "").trim().to_string()
}

pub fn decode_roland_name(text: &str) -> String {
    codes_to_string(re_nm().captures_iter(text).filter_map(|c| c[1].parse::<i64>().ok()))
}

fn tag_value(section: &str, tag: &str) -> Option<String> {
    let re = Regex::new(&format!(r"(?s)<{0}>(.*?)</{0}>", regex::escape(tag))).ok()?;
    re.captures(section).map(|c| c[1].trim().to_string())
}

fn f(fields: &BTreeMap<String, f64>, k: &str, d: f64) -> f64 { fields.get(k).copied().unwrap_or(d) }

fn parse_pad(section: &str, index: i64, waves: &HashMap<i64, WaveModel>) -> PadModel {
    let fields = numeric_entries(section);
    let wave_id = f(&fields, "Wv", -1.0) as i64;
    let sub_wave_id = f(&fields, "SubWv", -1.0) as i64;
    let wave = waves.get(&wave_id);
    PadModel {
        index,
        wave_id,
        wave_name: wave.map(|w| w.name.clone()),
        wave_path: wave.map(|w| w.path.clone()),
        wave_data_path: wave.and_then(|w| w.data_path.clone()),
        wave_tag: wave.and_then(|w| w.tag_name.clone()),
        wave_exists: wave.map(|w| w.exists).unwrap_or(false),
        wave_level: f(&fields, "WvLevel", 100.0),
        wave_pan: f(&fields, "WvPan", 15.0),
        play_mode: f(&fields, "PlayMode", -1.0),
        output_assign: f(&fields, "OutAsgn", 0.0),
        mute_group: f(&fields, "MuteGrp", 0.0),
        tempo_sync: f(&fields, "TempoSync", 0.0),
        midi_channel: f(&fields, "PadMidiCh", -1.0),
        note_number: f(&fields, "NoteNum", -1.0),
        midi_ctrl: f(&fields, "MidiCtrl", 0.0),
        loop_: f(&fields, "Loop", 0.0),
        trigger_type: f(&fields, "TrigType", 0.0),
        gate_time: f(&fields, "GateTime", -1.0),
        dynamics: f(&fields, "Dynamics", 0.0),
        voice_assign: f(&fields, "VoiceAsgn", 0.0),
        reverse: f(&fields, "Reverse", 0.0),
        sub_wave_id,
        sub_wave_level: f(&fields, "SubWvLevel", 100.0),
        sub_wave_pan: f(&fields, "SubWvPan", 15.0),
        source_fields: fields,
    }
}

fn parse_wave_prm(prm: &Path, id: i64, data_root: &Path, tags: &[TagModel]) -> Result<WaveModel> {
    let raw = read_text(prm)?;
    let name = decode_roland_name(&raw);
    let rel = tag_value(&raw, "Path").unwrap_or_default();
    let tag_index = tag_value(&raw, "Tag").and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0) as i64;
    let parts: Vec<String> = rel.replace('\\', "/").split('/').map(str::to_owned).collect();
    let data_path = if parts.len() > 1 {
        let mut p = data_root.to_path_buf();
        for part in &parts { p.push(part); }
        p.to_string_lossy().into_owned()
    } else { String::new() };
    let exists = !data_path.is_empty() && Path::new(&data_path).exists();
    let tag_name = tags.iter().find(|t| t.index == tag_index).map(|t| t.name.clone());
    let size = if exists { fs::metadata(&data_path).ok().map(|m| m.len()) } else { None };
    Ok(WaveModel {
        id, bank: id / 100, slot: id % 100, name, path: rel, tag_index, tag_name,
        data_path: Some(data_path), exists, size_bytes: size,
        source_prm_path: Some(prm.to_string_lossy().into_owned()), is_new: None,
    })
}

fn parse_tags(p: &Path) -> Result<Vec<TagModel>> {
    let raw = read_text(p)?;
    let re = Regex::new(r"(?s)<TagPrm>(.*?)</TagPrm>").unwrap();
    Ok(re.captures_iter(&raw).enumerate().map(|(index, c)| {
        let sec = &c[1];
        TagModel { index: index as i64, name: decode_roland_name(sec), order: numeric_entries(sec).get("Order").copied().unwrap_or(index as f64) }
    }).collect())
}

fn num_in(name: &str) -> i64 {
    Regex::new(r"\d+").unwrap().find(name).and_then(|m| m.as_str().parse().ok()).unwrap_or(0)
}

pub fn parse_project(root: &Path) -> Result<ProjectModel> {
    let input_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let candidates: Vec<PathBuf> = vec![
        input_root.clone(), input_root.join("SPD-SX"), input_root.join("Roland").join("SPD-SX"), input_root.join("Roland"),
    ];
    let is_spd = |c: &PathBuf| {
        c.file_name().map(|n| n.to_string_lossy().to_uppercase() == "SPD-SX").unwrap_or(false)
            && c.join("KIT").exists() && c.join("WAVE").exists()
    };
    let mut spd_root = candidates.iter().find(|c| is_spd(c)).cloned();
    if spd_root.is_none() {
        if let Some(parent) = candidates.iter().find(|c| c.join("SPD-SX").join("KIT").exists() && c.join("SPD-SX").join("WAVE").exists()) {
            spd_root = Some(parent.join("SPD-SX"));
        }
    }
    let spd_root = spd_root.ok_or_else(|| SpdError::Msg(format!("找不到有效的 SPD-SX 備份資料夾：{}", input_root.display())))?;

    let kit_root = spd_root.join("KIT");
    let wave_prm_root = spd_root.join("WAVE").join("PRM");
    let wave_data_root = spd_root.join("WAVE").join("DATA");
    let system_root = spd_root.join("SYSTEM");
    let mut warnings: Vec<String> = vec![];

    let tags = if system_root.join("tag_list.spd").exists() { parse_tags(&system_root.join("tag_list.spd"))? } else { vec![] };
    let mut waves: HashMap<i64, WaveModel> = HashMap::new();
    let re_bank = Regex::new(r"^\d+$").unwrap();
    let re_slot = Regex::new(r"(?i)^(\d+)\.spd$").unwrap();
    if wave_prm_root.exists() {
        for bank_entry in fs::read_dir(&wave_prm_root)? {
            let bank_entry = bank_entry?;
            let bank_name = bank_entry.file_name().to_string_lossy().into_owned();
            if !re_bank.is_match(&bank_name) { continue; }
            let bank: i64 = bank_name.parse().unwrap_or(0);
            if let Ok(rd) = fs::read_dir(bank_entry.path()) {
                for fe in rd.flatten() {
                    let file_name = fe.file_name().to_string_lossy().into_owned();
                    if let Some(c) = re_slot.captures(&file_name) {
                        let id = bank * 100 + c[1].parse::<i64>().unwrap_or(0);
                        waves.insert(id, parse_wave_prm(&fe.path(), id, &wave_data_root, &tags)?);
                    }
                }
            }
        }
    }

    let re_kit = Regex::new(r"(?i)^kit\d+\.spd$").unwrap();
    let mut kit_files: Vec<String> = if kit_root.exists() {
        fs::read_dir(&kit_root)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| re_kit.is_match(n)).collect()
    } else { vec![] };
    kit_files.sort_by_key(|n| num_in(n));

    let re_header = Regex::new(r"(?s)<KitPrm>(.*?)<PadPrm>").unwrap();
    let re_pad = Regex::new(r"(?s)<PadPrm>(.*?)</PadPrm>").unwrap();
    let re_sub = Regex::new(r"<SubNm\d+>(-?\d+)</SubNm\d+>").unwrap();
    let mut kits = vec![];
    for file_name in kit_files {
        let source = kit_root.join(&file_name);
        let raw = read_text(&source)?;
        let header = re_header.captures(&raw).map(|c| c[1].to_string()).unwrap_or_else(|| raw.clone());
        let values = numeric_entries(&header);
        let pads: Vec<PadModel> = re_pad.captures_iter(&raw).enumerate().map(|(i, c)| parse_pad(&c[1], i as i64, &waves)).collect();
        let subtitle: String = re_sub.captures_iter(&raw).filter_map(|c| c[1].parse::<i64>().ok()).filter(|n| *n > 0)
            .map(|n| char::from_u32(n as u32).unwrap_or('\u{fffd}')).collect();
        kits.push(KitModel {
            slot: num_in(&file_name), file_name: file_name.clone(), name: decode_roland_name(&header), subtitle,
            level: values.get("Level").copied().unwrap_or(100.0), tempo: values.get("Tempo").copied().unwrap_or(1200.0) / 10.0,
            pads, raw_text: raw, source_path: source.to_string_lossy().into_owned(), is_new: None,
        });
    }
    for kit in &kits {
        for pad in &kit.pads {
            if pad.wave_id >= 0 && !waves.contains_key(&pad.wave_id) {
                warnings.push(format!("Kit {} Pad {}: Wave {} 找不到 PRM", kit.slot, pad.index + 1, pad.wave_id));
            }
        }
    }
    let mut seen = HashSet::new();
    warnings.retain(|w| seen.insert(w.clone()));
    let mut wave_list: Vec<WaveModel> = waves.into_values().collect();
    wave_list.sort_by_key(|w| w.id);
    Ok(ProjectModel { root_path: spd_root.to_string_lossy().into_owned(), kits, waves: wave_list, tags, warnings, temp_root: None })
}

pub fn encode_roland_name(value: &str, max: usize) -> Vec<u16> {
    let mut v: Vec<u16> = value.encode_utf16().take(max).collect();
    v.resize(max, 0);
    v
}

/// Number formatting as JS would print it (integers without a decimal point).
pub fn js_num(v: f64) -> String { if v.fract() == 0.0 && v.abs() < 1e15 { format!("{}", v as i64) } else { format!("{}", v) } }

pub fn replace_numeric_tag(source: &str, tag: &str, value: f64) -> String {
    let re = Regex::new(&format!(r"(<{0}>)\s*-?\d+(?:\.\d+)?(\s*</{0}>)", regex::escape(tag))).unwrap();
    re.replace(source, |c: &regex::Captures| format!("{}{}{}", &c[1], js_num(value), &c[2])).into_owned()
}

pub fn replace_roland_name(source: &str, value: &str, prefix: &str, max: usize) -> String {
    let mut out = source.to_string();
    for (index, code) in encode_roland_name(value, max).into_iter().enumerate() {
        let tag = format!("{}{}", prefix, index);
        let re = Regex::new(&format!(r"(<{0}>)\s*-?\d+(\s*</{0}>)", regex::escape(&tag))).unwrap();
        out = re.replace(&out, |c: &regex::Captures| format!("{}{}{}", &c[1], code, &c[2])).into_owned();
    }
    out
}
