//! The UI sends each layer as a self-contained payload; this checks that path (and the cache-invalidation rules).
use core_sx_core::edit::default_edits;
use core_sx_core::engine::*;
use core_sx_core::fx::{new_slot, FxType};
use serde_json::json;
use std::path::Path;

fn wav(dir: &Path, name: &str, frames: usize, f: impl Fn(usize) -> f32) -> String {
    let p = dir.join(name);
    let spec = hound::WavSpec { channels: 1, sample_rate: 48000, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(&p, spec).unwrap();
    for i in 0..frames { w.write_sample(f(i)).unwrap(); }
    w.finalize().unwrap();
    p.to_string_lossy().into_owned()
}
fn render(m: &mut Mixer, frames: usize) -> Vec<f32> { let mut o = vec![0f32; frames * 2]; m.render(&mut o, 2, None); o }

#[test]
fn json_payload_from_the_ui_plays_like_a_bank_assignment() {
    let t = tempfile::tempdir().unwrap();
    let file = wav(t.path(), "r.wav", 480, |i| i as f32 / 480.0);
    let mut bank = PadBank::new();
    // exactly what the renderer's JSON.stringify produces (extra unknown fields included)
    let payload: LayerPayload = serde_json::from_value(json!({
        "layer": "main", "filePath": file, "volume": 80, "pan": -50, "fx": null,
        "edits": { "start": 0.5, "end": 1, "fadeIn": 0, "fadeOut": 0, "normalize": false, "pitch": 0, "fadeInCurve": 0.5, "fadeOutCurve": 0.5, "playMode": "oneShot", "reverse": false, "someFutureField": 1 }
    })).unwrap();
    bank.music_volume = 90.0;
    let p = bank.prepare_payload(Some(3), &payload, 127.0).unwrap();
    assert!((p.gain - 0.8 * 0.9).abs() < 1e-6 && (p.pan + 0.5).abs() < 1e-6);
    assert_eq!(p.start_frame as usize, 240, "START edit honoured");
    let mut m = Mixer::new(48000.0); m.start(Some(3), vec![p]);
    let o = render(&mut m, 20);
    assert!(o[0] > 0.0 && o[1] > 0.0, "audible, panned left-ish: {} {}", o[0], o[1]); assert!(o[0] > o[1], "pan −50 favours the left channel");
    // missing optional fields fall back to the defaults (volume 100, pan 0, no fx, no edits)
    let minimal: LayerPayload = serde_json::from_value(json!({ "layer": "sub", "filePath": file })).unwrap();
    let q = bank.prepare_payload(None, &minimal, 127.0).unwrap();
    assert_eq!((q.start_frame, q.pan), (0.0, 0.0)); assert!((q.gain - 0.9).abs() < 1e-6);
    assert!(bank.prepare_payload(None, &serde_json::from_value(json!({"layer":"main","filePath":"/no/such.wav"})).unwrap(), 100.0).is_err());
}

#[test]
fn changing_an_edit_never_serves_a_stale_effect_bake() {
    // regression: the baked-FX cache must notice edits (fade-in) that change the audio but not its length
    let t = tempfile::tempdir().unwrap();
    let file = wav(t.path(), "c.wav", 4800, |_| 0.5);
    let mut bank = PadBank::new();
    let mk = |fade_in: f64| LayerPayload { layer: Layer::Main, file_path: file.clone(), volume: 100.0, pan: 0.0, fx: Some(vec![new_slot(FxType::Eq)]), edits: Some({ let mut e = default_edits(); e.fade_in = fade_in; e }) };
    let slots = mk(0.0).fx.unwrap(); let _ = slots;
    let a = bank.prepare_payload(Some(0), &mk(0.0), 127.0).unwrap();
    let b = bank.prepare_payload(Some(0), &mk(0.05), 127.0).unwrap();
    assert!((a.buf.channels[0][0] - 0.5).abs() < 1e-3, "no fade: full level at the first sample");
    assert!(b.buf.channels[0][0].abs() < 0.05, "with a fade-in the first sample must be quiet, got {}", b.buf.channels[0][0]);
    let c = bank.prepare_payload(Some(0), &mk(0.05), 127.0).unwrap();
    assert!(std::sync::Arc::ptr_eq(&b.buf, &c.buf), "identical settings reuse the cached bake (no re-render per hit)");
}

#[test]
fn hits_share_the_decoded_buffer_instead_of_copying_it() {
    let t = tempfile::tempdir().unwrap();
    let file = wav(t.path(), "s.wav", 96000, |i| (i as f32 * 0.01).sin() * 0.3);
    let mut bank = PadBank::new();
    let l = LayerPayload { layer: Layer::Main, file_path: file, volume: 100.0, pan: 0.0, fx: None, edits: None };
    let a = bank.prepare_payload(Some(1), &l, 100.0).unwrap(); let b = bank.prepare_payload(Some(1), &l, 60.0).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a.buf, &b.buf), "same Arc, no per-hit copy of a 2-second sample");
    assert!(a.gain > b.gain);
}

#[test]
fn test_tone_is_a_short_audible_blip() {
    let t = test_tone();
    assert!((t.buf.duration() - 0.55).abs() < 0.01); assert_eq!(t.buf.channels.len(), 1);
    let peak = t.buf.channels[0].iter().fold(0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.15 && peak < 0.3, "{peak}");
    let mut m = Mixer::new(48000.0); m.start(Some(0), vec![t]);
    let mut o = vec![0f32; 48000 * 2]; m.render(&mut o, 2, None); assert_eq!(m.active_voices(), 0);
}
