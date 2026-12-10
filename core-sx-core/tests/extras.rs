use core_sx_core::app_control::*;
use core_sx_core::browser::*;
use core_sx_core::engine::PadBank;
use core_sx_core::models::*;
use core_sx_core::ui_sounds::*;
use std::path::Path;

fn wave(id: i64, name: &str, path: &str, tag: Option<&str>) -> WaveModel {
    WaveModel { id, bank: id / 100, slot: id % 100, name: name.into(), path: path.into(), tag_index: 0, tag_name: tag.map(str::to_string), data_path: None, exists: true, size_bytes: None, source_prm_path: None, is_new: None }
}
fn tag(i: i64, n: &str) -> TagModel { TagModel { index: i, name: n.into(), order: i as f64 } }

#[test]
fn wave_search_and_category_filters() {
    let w = vec![wave(7, "Kick 01", "00/Kick_01.wav", Some("Drums")), wave(120, "Snare Hard", "01/Snare.wav", Some("Drums")), wave(300, "Ocean FX", "03/waves.wav", None)];
    let ids = |v: Vec<&WaveModel>| v.iter().map(|x| x.id).collect::<Vec<_>>();
    assert_eq!(ids(filter_waves_basic(&w, "", "ALL")), [7, 120, 300]);
    assert_eq!(ids(filter_waves_basic(&w, "  SNARE ", "ALL")), [120]);
    assert_eq!(ids(filter_waves_basic(&w, "120", "ALL")), [120], "matches the id");
    assert_eq!(ids(filter_waves_basic(&w, "drums", "ALL")), [7, 120], "matches the category name");
    assert_eq!(ids(filter_waves_basic(&w, "", "Drums")), [7, 120]);
    assert_eq!(ids(filter_waves_basic(&w, "", "drums")), Vec::<i64>::new(), "category must match exactly here");
    // editor browser: whitespace-insensitive, category case-insensitive, id / category text not searched
    assert_eq!(ids(filter_waves_browser(&w, "kick01", "ALL")), [7]);
    assert_eq!(ids(filter_waves_browser(&w, "snare hard", "ALL")), [120]);
    assert_eq!(ids(filter_waves_browser(&w, "", "DRUMS")), [7, 120]);
    assert_eq!(ids(filter_waves_browser(&w, "120", "ALL")), Vec::<i64>::new());
    assert_eq!(ids(filter_waves_browser(&w, "wav", "ALL")), [7, 120, 300], "path matches");
}

#[test]
fn browser_keyboard_navigation() {
    let tags = vec![tag(0, "Drums"), tag(1, "FX")];
    let names = category_names(&tags); assert_eq!(names, ["ALL", "Drums", "FX"]);
    assert_eq!(step_selection(None, 5, true), Some(0)); assert_eq!(step_selection(None, 5, false), Some(4));
    assert_eq!(step_selection(Some(4), 5, true), Some(4)); assert_eq!(step_selection(Some(0), 5, false), Some(0)); assert_eq!(step_selection(Some(2), 5, true), Some(3));
    assert_eq!(step_selection(None, 0, true), None);
    assert_eq!(step_category(&names, "ALL", true), "Drums"); assert_eq!(step_category(&names, "FX", true), "FX");
    assert_eq!(step_category(&names, "ALL", false), "ALL"); assert_eq!(step_category(&names, "gone", true), "Drums");
    assert_eq!(resolve_wave_tag("FX", &tags), "FX"); assert_eq!(resolve_wave_tag("Old", &tags), "ALL"); assert_eq!(resolve_wave_tag("ALL", &[]), "ALL");
}

#[test]
fn ui_sounds_styles_fallback_and_volume() {
    let t = tempfile::tempdir().unwrap();
    let audio = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/audio");
    for (style, file, src) in [("soft", "select.mp3", "tone.mp3"), ("soft", "hover.ogg", "tone.ogg"), ("zen", "select.ogg", "tone.ogg")] {
        std::fs::create_dir_all(t.path().join(style)).unwrap(); std::fs::copy(audio.join(src), t.path().join(style).join(file)).unwrap();
    }
    let mut u = UiSounds::new(t.path(), "soft", 50.0);
    let p = u.prepare("select").expect("mp3 cue"); assert!((p.gain - 0.5).abs() < 1e-6 && p.pan == 0.0 && p.buf.len() > 1000);
    assert!(u.prepare("hover").is_some(), "falls back to ogg");
    assert!(u.prepare("connect").is_none(), "missing cue is silent");
    assert!(u.prepare("../zen/select").is_none(), "no path tricks");
    u.set_volume(150.0); assert_eq!(u.prepare("select").unwrap().gain, 1.0); u.set_volume(-5.0); assert_eq!(u.prepare("select").unwrap().gain, 0.0);
    u.set_style("zen"); assert_eq!(u.style(), "zen"); assert!(u.prepare("select").is_some() && u.prepare("hover").is_none());
    let mut h = HoverGate::default();
    assert!(h.enter("a") && !h.enter("a") && h.enter("b") && h.enter("a"));
}

fn pad(index: i64, note: f64, ch: f64, wave: i64) -> PadModel {
    let mut p: PadModel = serde_json::from_value(serde_json::json!({"index":index,"waveId":wave,"waveExists":true,"waveLevel":100,"wavePan":15,"playMode":0,"outputAssign":0,"muteGroup":0,"tempoSync":0,"midiChannel":ch,"noteNumber":note,"midiCtrl":0,"loop":0,"triggerType":0,"gateTime":0,"dynamics":0,"voiceAssign":0,"reverse":0,"subWaveId":-1,"subWaveLevel":100,"subWavePan":15,"sourceFields":{}})).unwrap();
    p.index = index; p
}

#[test]
fn spd_hardware_controls_the_app() {
    let pads = vec![pad(0, 60.0, -1.0, 11), pad(1, 62.0, 2.0, 12)];
    let slots = [0i64, 5, 9];
    let ctx = |page, enabled, mode| Ctx { enabled, mode, page, kit_slot: Some(5), kit_pads: Some(&pads), kit_slots: &slots };
    let mut b = PadBank::new();
    let on = [0x90u8, 36, 127];
    assert_eq!(handle_message(&ctx(Page::SpdPad, false, DeviceMode::AudioMidi), &mut b, &on, false), ControlAction::None, "toggle off");
    assert_eq!(handle_message(&ctx(Page::SpdPad, true, DeviceMode::WaveMgr), &mut b, &on, false), ControlAction::None, "AUDIO_MIDI only");
    assert_eq!(handle_message(&ctx(Page::SpdPad, true, DeviceMode::AudioMidi), &mut b, &on, true), ControlAction::None, "virtual port ignored");
    let c = ctx(Page::SpdPad, true, DeviceMode::AudioMidi);
    assert_eq!(handle_message(&c, &mut b, &on, false), ControlAction::TriggerSpdPad { pad: 0, velocity: 127 });
    assert_eq!(handle_message(&c, &mut b, &[0x90, 36, 0], false), ControlAction::None, "note-on velocity 0 = note-off");
    // editor page uses the kit's own note / channel (channel −1 = any; 2 matches 1-based 2 and 0-based 1 → ch 2 or 3)
    let c = ctx(Page::Editor, true, DeviceMode::AudioMidi);
    assert_eq!(handle_message(&c, &mut b, &[0x90, 60, 100], false), ControlAction::TriggerEditorPad { pad: 0, velocity: 100 });
    assert_eq!(handle_message(&c, &mut b, &[0x90, 62, 100], false), ControlAction::None, "pad 2 listens on channel 2 only");
    assert_eq!(handle_message(&c, &mut b, &[0x91, 62, 100], false), ControlAction::TriggerEditorPad { pad: 1, velocity: 100 });
    // other pages: a hit only selects / previews the pad of the open kit
    let c = ctx(Page::Midi, true, DeviceMode::AudioMidi);
    assert_eq!(handle_message(&c, &mut b, &[0x90, 60, 90], false), ControlAction::SelectPad { pad_index: 0, wave_id: 11 });
    // velocity curve per pad (no minimum of 1 on this path)
    let c = ctx(Page::SpdPad, true, DeviceMode::AudioMidi);
    b.pad_sensitivities[0] = 50.0;
    assert_eq!(handle_message(&c, &mut b, &[0x90, 36, 64], false), ControlAction::TriggerSpdPad { pad: 0, velocity: 45 });
    // MIDI Learn: stores a per-kit map + the channel, and tells the UI whether a kit pad should follow
    b.midi_learn_pad = Some(3);
    assert_eq!(handle_message(&c, &mut b, &[0x92, 50, 90], false), ControlAction::Learned { pad: 3, note: 50, channel: 3, kit_pad_exists: false });
    b.midi_learn_pad = Some(1);
    assert_eq!(handle_message(&c, &mut b, &[0x90, 70, 90], false), ControlAction::Learned { pad: 1, note: 70, channel: 1, kit_pad_exists: true });
    assert_eq!(b.learn_maps["5"][3], 50); assert_eq!(b.assignments[3].midi_channel, Some(3)); assert!(b.midi_learn_pad.is_none());
    assert_eq!(handle_message(&c, &mut b, &[0x92, 50, 127], false), ControlAction::TriggerSpdPad { pad: 3, velocity: 127 }, "learned map wins");
    // Program Change selects a kit by slot number
    assert_eq!(handle_message(&c, &mut b, &[0xC0, 5], false), ControlAction::SelectKit { index: 1, slot: 5 });
    assert_eq!(handle_message(&c, &mut b, &[0xC0, 7], false), ControlAction::None);
    let none = Ctx { enabled: true, mode: DeviceMode::AudioMidi, page: Page::Editor, kit_slot: None, kit_pads: None, kit_slots: &[] };
    assert_eq!(handle_message(&none, &mut b, &[0xC0, 5], false), ControlAction::None, "no kits in the project");
    // standalone (no kit open) learn uses the 'standalone' key
    b.midi_learn_pad = Some(0);
    assert!(matches!(handle_message(&none, &mut b, &[0x90, 40, 80], false), ControlAction::Learned { pad: 0, kit_pad_exists: false, .. }));
    assert_eq!(b.learn_maps["standalone"][0], 40);
}
