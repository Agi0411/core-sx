use core_sx_core::edit::default_edits;
use core_sx_core::engine::*;
use core_sx_core::fx::{new_slot, FxType};

#[test]
fn assign_clear_reset_and_notes() {
    let mut b = PadBank::new();
    b.assignments[0].main.volume = 60.0; b.assignments[0].main.pan = 25.0; b.set_fx(0, Layer::Main, vec![new_slot(FxType::Eq)]);
    b.assign_file(0, Layer::Main, "/a.wav", "a.wav", Some("src1"));
    let m = &b.assignments[0].main;
    assert_eq!((m.file_path.as_deref(), m.file_name.as_deref(), m.source_id.as_deref(), m.volume, m.pan, m.fx.as_ref().map(|f| f.len())), (Some("/a.wav"), Some("a.wav"), Some("src1"), 60.0, 25.0, Some(1)), "a new file keeps volume / pan / fx");
    b.assign_file(0, Layer::Sub, "/b.wav", "b.wav", None); assert_eq!(b.assignments[0].sub.file_path.as_deref(), Some("/b.wav"));
    b.clear_layer(0, Layer::Main);
    assert_eq!(b.assignments[0].main, PadLayerCfg::default(), "clearing wipes file, level, pan and effects"); assert!(b.assignments[0].sub.file_path.is_some());
    b.assign_file(0, Layer::Main, "/a.wav", "a.wav", None); b.clear_pad(0);
    assert!(b.assignments[0].main.file_path.is_none() && b.assignments[0].sub.file_path.is_none());
    // reset keeps the notes / channels the user set
    b.assign_file(2, Layer::Main, "/c.wav", "c.wav", None); b.assignments[2].midi_note = 99; b.assignments[2].midi_channel = Some(4);
    b.set_edit_settings(2, Layer::Main, "/c.wav", default_edits());
    b.reset_pads();
    assert!(b.assignments.iter().all(|a| a.main.file_path.is_none() && a.sub.file_path.is_none()));
    assert_eq!((b.assignments[2].midi_note, b.assignments[2].midi_channel), (99, Some(4)));
    assert!(b.all_edit_settings().is_empty());
    // note resolution order
    b.learn_maps.insert("3".into(), vec![50, 51]);
    assert_eq!(b.instrument_pad_note(1, Some(3), Some(70.0)), 51, "learned map first");
    assert_eq!(b.instrument_pad_note(5, Some(3), Some(70.0)), 70, "then the kit pad note");
    assert_eq!(b.instrument_pad_note(5, Some(3), None), 41, "then the assignment note (36 + 5)");
    assert_eq!(b.instrument_pad_note(0, None, None), 36);
    // opening a kit only fills unset notes
    b.assignments[0].midi_note = 0; b.assignments[1].midi_note = 61;
    b.sync_notes_from_kit(&[72.0, 73.0]);
    assert_eq!((b.assignments[0].midi_note, b.assignments[1].midi_note), (72, 61));
    b.assignments[3].midi_note = 0; b.sync_notes_from_kit(&[]); assert_eq!(b.assignments[3].midi_note, 39);
}
