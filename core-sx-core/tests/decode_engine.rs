use core_sx_core::decode::*;
use core_sx_core::edit::default_edits;
use core_sx_core::engine::*;
use core_sx_core::fx::{new_slot, FxType};
use std::path::{Path, PathBuf};

fn audio(name: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/audio").join(name) }

#[test]
fn decodes_every_supported_format() {
    // 0.25 s, 440 Hz, 44.1 kHz stereo; lossy codecs add encoder delay / padding
    for (f, tol) in [("tone.aiff", 8), ("tone.flac", 8), ("tone24.wav", 8), ("tone.mp3", 2800), ("tone.ogg", 1500), ("tone.m4a", 2800)] {
        let b = decode_file(&audio(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!(b.sample_rate, 44100.0, "{f}");
        assert_eq!(b.channels.len(), 2, "{f}");
        assert!((b.len() as i64 - 11025).abs() <= tol, "{f}: {} frames", b.len());
        let peak = b.channels[0].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.08 && peak < 0.2, "{f}: peak {peak}");
    }
    // Vorbis inside WebM (Matroska) works out of the box
    let w = decode_file(&audio("tone-vorbis.webm")).expect("webm/vorbis");
    assert_eq!((w.sample_rate, w.channels.len()), (44100.0, 2)); assert!((w.len() as i64 - 11025).abs() < 2500);
    assert!(decode_audio(b"definitely not audio", Some("mp3")).is_err());
    assert!(decode_audio(&[], None).is_err());
}

// ------------------------------------------------------------------ engine
fn wav(dir: &Path, name: &str, sr: u32, chans: u16, frames: usize, f: impl Fn(usize, u16) -> f32) -> String {
    let p = dir.join(name);
    let spec = hound::WavSpec { channels: chans, sample_rate: sr, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(&p, spec).unwrap();
    for i in 0..frames { for c in 0..chans { w.write_sample(f(i, c)).unwrap(); } }
    w.finalize().unwrap();
    p.to_string_lossy().into_owned()
}
fn render(m: &mut Mixer, frames: usize, ch: usize) -> Vec<f32> { let mut o = vec![0f32; frames * ch]; m.render(&mut o, ch, None); o }
fn near(a: f32, b: f32) -> bool { (a - b).abs() < 1e-4 }
const G: f32 = 0.9;   // volume 100 % × music 90 % × velocity 127/127

#[test]
fn gain_pan_and_length() {
    let t = tempfile::tempdir().unwrap();
    let p = wav(t.path(), "m.wav", 48000, 1, 480, |_, _| 1.0);
    let mut bank = PadBank::new(); bank.assignments[0].main.file_path = Some(p);
    let mut m = Mixer::new(48000.0);
    m.start(Some(0), bank.trigger_pad(0, 127.0).unwrap());
    let o = render(&mut m, 600, 2);
    let c = G * (std::f32::consts::PI / 4.0).cos();
    assert!(near(o[0], c) && near(o[1], c) && near(o[2 * 479], c), "centre pan is equal-power");
    assert_eq!(o[2 * 480], 0.0); assert_eq!(m.active_voices(), 0, "voice ends with the sample");
    // hard right
    bank.assignments[0].main.pan = 100.0;
    m.start(Some(0), bank.trigger_pad(0, 127.0).unwrap());
    let o = render(&mut m, 10, 2);
    assert!(o[0].abs() < 1e-5 && near(o[1], G));
    // velocity scales linearly
    bank.assignments[0].main.pan = 0.0;
    m.start(Some(0), bank.trigger_pad(0, 64.0).unwrap());
    assert!(near(render(&mut m, 4, 2)[0], c * 64.0 / 127.0));
}

#[test]
fn stereo_source_pans_like_web_audio() {
    let t = tempfile::tempdir().unwrap();
    let p = wav(t.path(), "s.wav", 48000, 2, 100, |_, c| if c == 0 { 0.5 } else { 0.25 });
    let mut bank = PadBank::new(); bank.assignments[0].main.file_path = Some(p); bank.assignments[0].main.pan = -100.0;
    let mut m = Mixer::new(48000.0);
    m.start(Some(0), bank.trigger_pad(0, 127.0).unwrap());
    let o = render(&mut m, 4, 2);
    assert!(near(o[0], (0.5 + 0.25) * G) && o[1].abs() < 1e-5);
}

#[test]
fn start_end_edits_overlap_and_main_plus_sub() {
    let t = tempfile::tempdir().unwrap();
    let ramp = wav(t.path(), "r.wav", 48000, 1, 480, |i, _| i as f32 / 480.0);
    let one = wav(t.path(), "o.wav", 48000, 1, 480, |_, _| 0.5);
    let mut bank = PadBank::new(); bank.assignments[0].main.file_path = Some(ramp.clone());
    let mut e = default_edits(); e.start = 0.5; e.end = 1.0;
    bank.set_edit_settings(0, Layer::Main, &ramp, e);
    let c = G * (std::f32::consts::PI / 4.0).cos();
    let mut m = Mixer::new(48000.0);
    m.start(Some(0), bank.trigger_pad(0, 127.0).unwrap());
    let o = render(&mut m, 400, 2);
    assert!(near(o[0], 0.5 * c), "playback starts at START: {}", o[0]);
    assert_eq!(m.active_voices(), 0, "and ends at the sample end ({} frames)", 240);
    assert!(o[2 * 239] > 0.9 * c && o[2 * 240] == 0.0);
    // overlapping retrigger sums; MAIN + SUB start together
    bank.assignments[1].main.file_path = Some(one.clone()); bank.assignments[1].sub.file_path = Some(one);
    m.start(Some(1), bank.trigger_pad(1, 127.0).unwrap());
    assert_eq!(m.active_voices(), 2);
    m.start(Some(1), bank.trigger_pad(1, 127.0).unwrap());
    assert!(near(render(&mut m, 2, 2)[0], 4.0 * 0.5 * c));
    m.stop_pad(1); assert_eq!(m.active_voices(), 0);
}

#[test]
fn per_pad_routing_and_monitor() {
    let t = tempfile::tempdir().unwrap();
    let p = wav(t.path(), "o.wav", 48000, 1, 200, |_, _| 1.0);
    let mut bank = PadBank::new(); bank.assignments[1].main.file_path = Some(p);
    let mut m = Mixer::new(48000.0); m.routing = Routing::PerPad; m.pairs[1] = 2;
    m.start(Some(1), bank.trigger_pad(1, 127.0).unwrap());
    let mut main = vec![0f32; 8 * 8]; let mut mon = vec![0f32; 8 * 2];
    m.render(&mut main, 8, Some((&mut mon, 2)));
    for f in 0..8 { for c in 0..8 { let v = main[f * 8 + c]; if c == 4 || c == 5 { assert!(v > 0.5, "pair 3 carries the pad") } else { assert_eq!(v, 0.0) } } }
    assert!(near(mon[0], main[4]) && near(mon[1], main[5]), "monitor gets the stereo mix");
    // stereo routing → channels 0/1 even with 8 outputs; PerPad with < 4 channels falls back to stereo
    m.routing = Routing::Stereo; m.start(Some(1), bank.trigger_pad(1, 127.0).unwrap());
    let o = render(&mut m, 2, 8); assert!(o[0] > 0.5 && o[4] == 0.0);
    m.routing = Routing::PerPad; m.start(Some(1), bank.trigger_pad(1, 127.0).unwrap());
    let o = render(&mut m, 2, 2); assert!(o[0] > 0.5);
}

#[test]
fn sample_rate_conversion_and_fx_tail() {
    let t = tempfile::tempdir().unwrap();
    let slow = wav(t.path(), "24k.wav", 24000, 1, 240, |_, _| 1.0);
    let mut bank = PadBank::new(); bank.assignments[0].main.file_path = Some(slow);
    let mut m = Mixer::new(48000.0);
    m.start(Some(0), bank.trigger_pad(0, 127.0).unwrap());
    let o = render(&mut m, 700, 2);
    let last = (0..700).rev().find(|f| o[f * 2] != 0.0).unwrap();
    assert!((last as i64 - 479).abs() <= 2, "10 ms at 24 kHz lasts 480 frames at 48 kHz, got {last}");
    // an active reverb extends the voice well past the raw sample
    let short = wav(t.path(), "c.wav", 48000, 1, 480, |i, _| if i < 50 { 0.8 } else { 0.0 });
    bank.assignments[2].main.file_path = Some(short); bank.assignments[2].main.fx = Some(vec![new_slot(FxType::Reverb)]);
    m.start(Some(2), bank.trigger_pad(2, 127.0).unwrap());
    render(&mut m, 480, 2);
    assert_eq!(m.active_voices(), 1, "reverb tail still ringing after the dry sample ended");
}

#[test]
fn midi_notes_velocity_learn_and_errors() {
    let mut b = PadBank::new();
    assert_eq!(b.handle_virtual_midi(&[0x90, 36, 127]), MidiAction::Hit { pad: 0, velocity: 127, note: 36, channel: 1 });
    assert_eq!(b.handle_virtual_midi(&[0x80, 36, 0]), MidiAction::Ignored);
    assert_eq!(b.handle_virtual_midi(&[0x90, 36, 0]), MidiAction::Ignored);
    assert_eq!(b.handle_virtual_midi(&[0xB0, 36, 99]), MidiAction::Ignored);
    assert_eq!(b.handle_virtual_midi(&[0x90, 99, 100]), MidiAction::Ignored, "unmapped note");
    assert!(matches!(b.handle_virtual_midi(&[0x90, 45, 100]), MidiAction::Hit { pad: 9, .. }), "KICK is note 45");
    b.assignments[2].midi_channel = Some(10);
    assert_eq!(b.handle_virtual_midi(&[0x90, 38, 100]), MidiAction::Ignored);
    assert!(matches!(b.handle_virtual_midi(&[0x99, 38, 100]), MidiAction::Hit { pad: 2, channel: 10, .. }));
    b.pad_sensitivities[0] = 200.0; b.pad_sensitivities[1] = 50.0;
    assert!((106..=108).contains(&b.shape_velocity(0, 64, true)));
    assert_eq!(b.shape_velocity(1, 64, true), 45);
    assert_eq!(b.shape_velocity(3, 64, true), 64, "100 % is linear");
    assert_eq!(b.shape_velocity(1, 1, true), 1); assert_eq!(b.shape_velocity(1, 1, false), 0);
    // DAW learn: no channel stored
    b.midi_learn_pad = Some(3);
    assert_eq!(b.handle_virtual_midi(&[0x91, 50, 90]), MidiAction::Learned { pad: 3, note: 50 });
    assert_eq!((b.assignments[3].midi_note, b.assignments[3].midi_channel), (50, None));
    assert!(b.midi_learn_pad.is_none());
    // hardware learn: channel stored, kit-specific map wins afterwards
    b.midi_learn_pad = Some(4);
    assert_eq!(b.handle_hardware_midi(&[0x91, 61, 90], "kit7"), MidiAction::Learned { pad: 4, note: 61 });
    assert_eq!(b.assignments[4].midi_channel, Some(2));
    assert!(matches!(b.handle_hardware_midi(&[0x90, 61, 100], "kit7"), MidiAction::Hit { pad: 4, .. }));
    assert!(matches!(b.handle_hardware_midi(&[0x90, 61, 100], "kit8"), MidiAction::Ignored), "channel 1 ≠ learned channel 2 and no map for kit8");
    // unassigned pad
    assert_eq!(b.trigger_pad(9, 100.0).unwrap_err().to_string(), "SPD Pad KICK 尚未指定音源");
    assert_eq!(b.trigger_layer(0, Layer::Sub, 100.0).unwrap_err().to_string(), "SPD Pad 1 SUB 尚未指定音源");
    b.assignments[0].main.file_path = Some("/nonexistent.wav".into());
    assert!(matches!(b.trigger_pad(0, 100.0), Err(EngineError::Missing)));
}

#[cfg(feature = "opus")]
#[test]
fn decodes_opus_in_ogg_and_webm() {
    for f in ["tone.opus", "tone-opus.webm"] {
        let b = decode_file(&audio(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
        assert_eq!((b.sample_rate, b.channels.len()), (48000.0, 2), "{f}");
        assert!((b.len() as i64 - 12000).abs() < 1500, "{f}: {} frames (0.25 s at 48 kHz)", b.len());
        let peak = b.channels[0].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.08 && peak < 0.25, "{f}: peak {peak}");
    }
}
#[cfg(not(feature = "opus"))]
#[test]
fn opus_without_libopus_gives_a_clear_message() {
    let e = decode_file(&audio("tone.opus")).unwrap_err().to_string();
    assert!(e.contains("libopus") || e.to_lowercase().contains("opus") || e.contains("unsupported"), "{e}");
}
