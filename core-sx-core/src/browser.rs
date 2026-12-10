//! Wave Browser logic (search, category filter, keyboard navigation) — pure functions the UI will call.
use crate::models::{TagModel, WaveModel};

/// SPD Pad page filter: case-insensitive substring of `"name id path tag"`, tag must match exactly.
pub fn filter_waves_basic<'a>(waves: &'a [WaveModel], search: &str, tag: &str) -> Vec<&'a WaveModel> {
    let q = search.trim().to_lowercase();
    waves.iter().filter(|w| {
        let hay = format!("{} {} {} {}", w.name, w.id, w.path, w.tag_name.as_deref().unwrap_or("")).to_lowercase();
        (q.is_empty() || hay.contains(&q)) && (tag == "ALL" || w.tag_name.as_deref() == Some(tag))
    }).collect()
}

fn squash(s: &str) -> String { s.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect() }

/// Editor page filter: whitespace-insensitive match on name or path, category compared case-insensitively.
pub fn filter_waves_browser<'a>(waves: &'a [WaveModel], search: &str, tag: &str) -> Vec<&'a WaveModel> {
    let q = squash(search);
    waves.iter().filter(|w| {
        (q.is_empty() || squash(&w.name).contains(&q) || squash(&w.path).contains(&q))
            && (tag == "ALL" || w.tag_name.as_deref().unwrap_or("").to_lowercase() == tag.to_lowercase())
    }).collect()
}

pub fn category_names(tags: &[TagModel]) -> Vec<String> { std::iter::once("ALL".to_string()).chain(tags.iter().map(|t| t.name.clone())).collect() }

/// A category that no longer exists falls back to ALL.
pub fn resolve_wave_tag(tag: &str, tags: &[TagModel]) -> String { if tag != "ALL" && !tags.iter().any(|t| t.name == tag) { "ALL".into() } else { tag.to_string() } }

/// Up / Down in the list: from "nothing selected" Down picks the first and Up the last; otherwise clamped (no wrap).
pub fn step_selection(current: Option<usize>, len: usize, down: bool) -> Option<usize> {
    if len == 0 { return None; }
    Some(match current { None => if down { 0 } else { len - 1 }, Some(c) => if down { (c + 1).min(len - 1) } else { c.saturating_sub(1) } })
}

/// Left / Right between categories, clamped; an unknown current category counts as the first.
pub fn step_category(names: &[String], current: &str, right: bool) -> String {
    let ci = names.iter().position(|n| n == current).unwrap_or(0);
    let ni = if right { (ci + 1).min(names.len().saturating_sub(1)) } else { ci.saturating_sub(1) };
    names.get(ni).cloned().unwrap_or_else(|| "ALL".into())
}
