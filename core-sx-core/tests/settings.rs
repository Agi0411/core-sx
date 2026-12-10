use core_sx_core::edit::default_edits;
use core_sx_core::engine::*;
use core_sx_core::settings::*;

#[test]
fn defaults_round_trip_and_unknown_keys_survive() {
    let t = tempfile::tempdir().unwrap(); let p = t.path().join("cfg/settings.json");
    let mut s = SettingsStore::open(&p);
    assert_eq!(s.settings.pad_assignments.len(), 10); assert_eq!(s.settings.audio, AudioPref::default());
    s.settings.language = "ja".into(); s.settings.auto_sync = true; s.settings.audio.routing = "perPad".into(); s.settings.audio.pairs[1] = 3;
    s.settings.audio_sources.push(AudioSourceTab { id: "a".into(), name: "Kicks".into(), path: "/x".into(), root_path: None });
    s.save().unwrap();
    let text = std::fs::read_to_string(&p).unwrap().replace("\"language\"", "\"futureKey\": {\"a\":1},\n  \"language\"");
    std::fs::write(&p, text).unwrap();
    let s2 = SettingsStore::open(&p);
    assert_eq!((s2.settings.language.as_str(), s2.settings.auto_sync, s2.settings.audio.pairs[1]), ("ja", true, 3));
    assert_eq!(s2.settings.audio_sources.len(), 1);
    s2.save().unwrap(); assert!(std::fs::read_to_string(&p).unwrap().contains("futureKey"), "unknown keys are preserved");
}

#[test]
fn corrupt_or_invalid_files_fall_back_safely() {
    let t = tempfile::tempdir().unwrap(); let p = t.path().join("settings.json");
    std::fs::write(&p, "{ not json").unwrap();
    let s = SettingsStore::open(&p);
    assert_eq!(s.settings, AppSettings::default()); assert!(p.with_extension("json.bak").exists(), "the broken file is kept");
    std::fs::write(&p, r#"{"audio":{"deviceId":"","routing":"weird","pairs":[1,2],"monitorId":"m"},"padAssignments":[]}"#).unwrap();
    let s = SettingsStore::open(&p);
    assert_eq!((s.settings.audio.device_id.as_str(), s.settings.audio.routing.as_str(), s.settings.audio.pairs.len(), s.settings.audio.monitor_id.as_str()), ("default", "stereo", 10, "m"));
    assert_eq!(s.settings.pad_assignments.len(), 10);
}

#[test]
fn bank_state_and_kit_presets() {
    let t = tempfile::tempdir().unwrap(); let mut s = SettingsStore::open(t.path().join("s.json"));
    let mut bank = PadBank::new();
    bank.assignments[0].main.file_path = Some("/a.wav".into()); bank.assignments[0].main.volume = 70.0; bank.assignments[3].midi_note = 60;
    bank.music_volume = 55.0; bank.pad_sensitivities[2] = 150.0;
    bank.set_edit_settings(0, Layer::Main, "/a.wav", { let mut e = default_edits(); e.start = 0.3; e });
    let p1 = s.save_preset(&bank, "Live", None, "kit1");
    assert_eq!(p1.learn_map[3], 60, "without a learn map the pad notes are stored");
    assert!(p1.id.len() == 36 && p1.created_at.ends_with('Z') && p1.created_at.contains('T'));
    s.capture_from_bank(&bank); s.save().unwrap();
    let s2 = SettingsStore::open(s.path()); let mut b2 = PadBank::new(); s2.apply_to_bank(&mut b2);
    assert_eq!((b2.assignments[0].main.volume, b2.music_volume, b2.pad_sensitivities[2]), (70.0, 55.0, 150.0));
    // change, then re-apply the preset
    bank.assignments[0].main.volume = 10.0; bank.replace_edit_settings(Default::default());
    assert!(s.apply_preset(&mut bank, &p1.id, "kit1"));
    assert_eq!(bank.assignments[0].main.volume, 70.0);
    assert_eq!(bank.edit_settings(0, Layer::Main, "/a.wav").unwrap().start, 0.3);
    // overwrite keeps id + createdAt, newest first, delete works
    let p2 = s.save_preset(&bank, "Live 2", Some(&p1.id), "kit1");
    assert_eq!((p2.id.as_str(), p2.created_at.as_str()), (p1.id.as_str(), p1.created_at.as_str())); assert_eq!(s.settings.kit_presets.len(), 1);
    let other = s.save_preset(&bank, "B", None, "kit1"); assert_eq!(s.settings.kit_presets[0].id, other.id);
    assert!(s.delete_preset(&other.id)); assert!(!s.delete_preset("nope")); assert!(!s.apply_preset(&mut bank, "nope", "kit1"));
}
