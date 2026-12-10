use core_sx_core::{device::*, models::*, project::*, sound::*, spd::*};
use std::fs;
use std::path::{Path, PathBuf};

fn fixture() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture-spd") }

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap().flatten() {
        let (s, d) = (e.path(), dst.join(e.file_name()));
        if s.is_dir() { copy_dir(&s, &d) } else { fs::copy(&s, &d).unwrap(); }
    }
}
fn working_copy() -> (tempfile::TempDir, ProjectModel) {
    let t = tempfile::tempdir().unwrap();
    copy_dir(&fixture(), t.path());
    let p = parse_project(t.path()).unwrap();
    (t, p)
}
fn write_wav(path: &Path) {
    let spec = hound::WavSpec { channels: 1, sample_rate: 48000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..480 { w.write_sample((i * 10) as i16).unwrap(); }
    w.finalize().unwrap();
}

#[test]
fn unchanged_kits_round_trip_without_changing_any_field() {
    // Like the original, a no-op write may normalise the 8 name slots (trailing spaces -> 0),
    // so compare the parsed models instead of raw bytes.
    let (_t, p) = working_copy();
    for kit in &p.kits { apply_kit_updates(kit).unwrap(); }
    let q = parse_project(Path::new(&p.root_path)).unwrap();
    assert_eq!(p.kits.len(), q.kits.len());
    for (a, b) in p.kits.iter().zip(q.kits.iter()) {
        let (mut a, mut b) = (a.clone(), b.clone());
        a.raw_text.clear(); b.raw_text.clear();
        assert!(a == b, "kit {} changed on a no-op write", a.slot);
    }
}

#[test]
fn edits_are_written_and_reparsed() {
    let (_t, p) = working_copy();
    let mut kit = p.kits[0].clone();
    kit.name = "NewName".into(); kit.level = 77.0; kit.tempo = 98.6;
    kit.pads[0].wave_level = 55.0; kit.pads[0].reverse = 1.0; kit.pads[1].wave_pan = 3.0;
    apply_kit_updates(&kit).unwrap();
    let q = parse_project(Path::new(&p.root_path)).unwrap();
    let k = &q.kits[0];
    assert_eq!((k.name.as_str(), k.level, k.tempo), ("NewName", 77.0, 98.6));
    assert_eq!((k.pads[0].wave_level, k.pads[0].reverse, k.pads[1].wave_pan), (55.0, 1.0, 3.0));
}

#[test]
fn create_and_delete_kit() {
    let (_t, p) = working_copy();
    let k = create_kit(&p).unwrap();
    assert!(!p.kits.iter().any(|x| x.slot == k.slot));
    assert_eq!(k.name, format!("Kit {:03}", k.slot));
    assert!(k.pads.iter().all(|x| x.wave_id == -1 && x.wave_level == 100.0));
    assert_eq!(k.is_new, Some(true));
    let victim = p.kits[1].slot;
    let q = delete_kit(&p, victim).unwrap();
    assert_eq!(q.kits.len(), p.kits.len() - 1);
    assert!(delete_kit(&q, victim).is_err());
}

#[test]
fn wave_add_delete_and_in_use_guard() {
    let (t, p) = working_copy();
    let src = t.path().join("my sample?.WAV");
    write_wav(&src);
    let q = add_waves(&p, &[src.clone(), src.clone(), t.path().join("nope.mp3")], 1).unwrap();
    assert_eq!(q.waves.len(), p.waves.len() + 1, "duplicates / non-wav ignored");
    let w = q.waves.iter().find(|w| !p.waves.iter().any(|o| o.id == w.id)).unwrap();
    assert_eq!(w.name, "my sample_");
    assert!(w.exists);
    let used = p.kits.iter().flat_map(|k| k.pads.iter()).find(|x| x.wave_id >= 0 && p.waves.iter().any(|w| w.id == x.wave_id)).unwrap().wave_id;
    assert!(delete_wave(&p, used).unwrap_err().to_string().contains("仍被 Pad 使用"));
    let r = delete_wave(&q, w.id).unwrap();
    assert_eq!(r.waves.len(), p.waves.len());
}

#[test]
fn tags_are_appended_once() {
    let (_t, p) = working_copy();
    let q = add_tag(&p, "  Live Set ").unwrap();
    assert_eq!(q.tags.len(), p.tags.len() + 1);
    assert_eq!(q.tags.last().unwrap().name, "Live Set");
    let r = add_tag(&q, "live set").unwrap();
    assert_eq!(r.tags.len(), q.tags.len(), "case-insensitive duplicate");
    assert!(add_tag(&r, "   ").is_err());
}

#[test]
fn export_applies_edits_and_new_kits() {
    let (_t, p) = working_copy();
    let mut p = p;
    let mut nk = create_kit(&p).unwrap();
    nk.name = "Fresh".into();
    p.kits.push(nk.clone());
    p.kits[0].level = 42.0;
    let out = tempfile::tempdir().unwrap();
    let dest = export_project(&p, out.path()).unwrap();
    let q = parse_project(&dest).unwrap();
    assert_eq!(q.kits.len(), parse_project(&fixture()).unwrap().kits.len() + 1);
    assert_eq!(q.kits.iter().find(|k| k.slot == nk.slot).unwrap().name, "Fresh");
    assert_eq!(q.kits[0].level, 42.0);
    assert!(dest.file_name().unwrap().to_string_lossy().starts_with("SPD-SX-Editor-"));
}

#[test]
fn zip_backup_opens() {
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let zp = tmp.path().join("backup.zip");
    {
        let mut zw = zip::ZipWriter::new(fs::File::create(&zp).unwrap());
        let root = fixture();
        let mut stack = vec![root.clone()];
        while let Some(d) = stack.pop() {
            for e in fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() { stack.push(p); continue; }
                let name = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                zw.start_file(name, zip::write::FileOptions::default()).unwrap();
                zw.write_all(&fs::read(&p).unwrap()).unwrap();
            }
        }
        zw.finish().unwrap();
    }
    let p = open_project(&zp).unwrap();
    assert!(p.temp_root.is_some());
    assert_eq!(p.kits.len(), 26);
}

#[test]
fn device_sync_copies_kits_and_waves() {
    let (t, p) = working_copy();
    let dev = tempfile::tempdir().unwrap();
    let wav = Path::new(&p.root_path).join("WAVE/DATA/99/x.wav");
    fs::create_dir_all(wav.parent().unwrap()).unwrap(); write_wav(&wav);
    let status = DeviceStatus { connected: true, root_path: Some(dev.path().to_string_lossy().into()), volume_path: None, volume_name: None, mode: DeviceMode::WaveMgr, detected_at: None, reason: None };
    let r = sync_project(&p, &[wav, PathBuf::from("/etc/hostname"), t.path().join("missing.wav")], &status).unwrap();
    assert_eq!((r.kits_synced, r.waves_synced), (26, 1));
    assert!(dev.path().join("WAVE/DATA/99/x.wav").exists());
    let off = DeviceStatus { connected: false, reason: Some("等待".into()), root_path: None, volume_path: None, volume_name: None, mode: DeviceMode::Disconnected, detected_at: None };
    assert_eq!(sync_project(&p, &[], &off).unwrap_err().to_string(), "等待");
    let same_dev = DeviceStatus { connected: true, root_path: Some(p.root_path.clone()), volume_path: None, volume_name: None, mode: DeviceMode::WaveMgr, detected_at: None, reason: None };
    let inplace_wav = Path::new(&p.root_path).join("WAVE/DATA/99/x.wav");
    let before = fs::read(&inplace_wav).unwrap();
    assert!(!before.is_empty());
    sync_project(&p, &[inplace_wav.clone()], &same_dev).unwrap();
    assert_eq!(fs::read(&inplace_wav).unwrap(), before);
}

#[test]
fn device_state_machine() {
    let vols = tempfile::tempdir().unwrap();
    let no_midi = || Ok(MidiSnapshot { likely_spd: vec![], has_ports: false });
    assert_eq!(find_spd_root(Some(vols.path()), no_midi).mode, DeviceMode::Disconnected);
    assert_eq!(find_spd_root(Some(vols.path()), || Ok(MidiSnapshot { likely_spd: vec![], has_ports: true })).mode, DeviceMode::Unknown);
    let s = find_spd_root(Some(vols.path()), || Ok(MidiSnapshot { likely_spd: vec!["SPD-SX".into()], has_ports: true }));
    assert_eq!((s.mode, s.connected), (DeviceMode::AudioMidi, true));
    assert_eq!(find_spd_root(Some(vols.path()), || Err("boom".into())).reason.unwrap(), "CoreMIDI 偵測失敗：boom");
    copy_dir(&fixture(), &vols.path().join("SPD_SX"));
    let s = find_spd_root(Some(vols.path()), no_midi);
    assert_eq!((s.mode, s.connected, s.volume_name.as_deref()), (DeviceMode::WaveMgr, true, Some("SPD_SX")));
    assert!(!status_changed(&s, &s.clone()));
}

#[test]
fn audio_library_scan_and_ordering() {
    let t = tempfile::tempdir().unwrap();
    for (d, f) in [("Kicks", "kick10.wav"), ("Kicks", "kick2.wav"), ("Kicks", "notes.txt"), ("a/Kicks", "x.flac"), (".hidden", "h.wav"), ("", "root.mp3")] {
        let dir = t.path().join(d); fs::create_dir_all(&dir).unwrap(); fs::write(dir.join(f), b"x").unwrap();
    }
    let lib = scan_audio_library(t.path()).unwrap();
    let names: Vec<_> = lib.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names.len(), 3);
    assert!(names.contains(&"a / Kicks") && names.contains(&"Kicks"));
    let kicks = lib.groups.iter().find(|g| g.name == "Kicks").unwrap();
    assert_eq!(kicks.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["kick2.wav", "kick10.wav"]);
    assert!(scan_audio_library(Path::new("relative")).is_err());
}

#[test]
fn builtin_and_file_guards() {
    let t = tempfile::tempdir().unwrap();
    fs::create_dir_all(t.path().join("soft")).unwrap(); fs::write(t.path().join("soft/ok.mp3"), b"abc").unwrap();
    assert_eq!(read_builtin(t.path(), "soft", "ok.mp3").unwrap(), b"abc");
    // like the original, the style is sanitised ("../soft" -> "soft"); traversal is blocked via the file name
    assert_eq!(read_builtin(t.path(), "../soft", "ok.mp3").unwrap(), b"abc");
    assert!(read_builtin(t.path(), "soft", "../soft/ok.mp3").is_none());
    assert!(read_builtin(t.path(), "soft", "nope.mp3").is_none());
    assert!(read_audio_file(Path::new("relative.wav")).unwrap().is_none());
    assert!(write_wave(Path::new("relative.wav"), b"").is_err());
}

#[test]
fn decoded_audio_wire_format() {
    let b = core_sx_core::fx::AudioBuf { channels: vec![vec![0.5, -0.25, 1.0], vec![0.0, 0.125, -1.0]], sample_rate: 44100.0 };
    let bytes = pack_decoded(&b);
    assert_eq!(bytes.len(), 12 + 2 * 3 * 4);
    let u = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    assert_eq!((u(0), u(4), u(8)), (2, 44100, 3));
    let f = |i: usize| f32::from_le_bytes(bytes[12 + i * 4..16 + i * 4].try_into().unwrap());
    assert_eq!([f(0), f(1), f(2), f(3), f(4), f(5)], [0.5, -0.25, 1.0, 0.0, 0.125, -1.0], "planar: channel 0 then channel 1");
}
