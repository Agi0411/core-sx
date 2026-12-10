//! Edit pipeline vs the original TypeScript (reverse = whole-file mirror, the v1.1.1 behaviour).
use core_sx_core::edit::*;
use core_sx_core::fx::AudioBuf;
use core_sx_core::models::WaveformEditState;
use serde_json::Value;
use std::path::Path;

fn source() -> AudioBuf {
    let (sr, n) = (44100.0, 3000usize);
    let mut seed: u64 = 7;
    let (mut a, mut b) = (vec![0f32; n], vec![0f32; n]);
    for i in 0..n {
        seed = (seed * 16807) % 2147483647; let r = seed as f64 / 2147483647.0 - 0.5;
        a[i] = (0.7 * (2.0 * std::f64::consts::PI * 500.0 * i as f64 / sr).sin() * (-(i as f64) / 1500.0).exp()) as f32;
        b[i] = (0.5 * (2.0 * std::f64::consts::PI * 130.0 * i as f64 / sr).sin() + r * 0.02) as f32;
    }
    AudioBuf { channels: vec![a, b], sample_rate: sr }
}
fn check(id: &str, buf: &AudioBuf, g: &Value) {
    assert_eq!(buf.len() as u64, g["len"].as_u64().unwrap(), "{id}: length");
    for (c, gc) in buf.channels.iter().zip(g["ch"].as_array().unwrap()) {
        let peak = c.iter().fold(0f64, |m, v| m.max((*v as f64).abs()));
        let sumsq: f64 = c.iter().map(|v| (*v as f64).powi(2)).sum();
        assert!((peak - gc["peak"].as_f64().unwrap()).abs() < 1e-4, "{id}: peak {peak} vs {}", gc["peak"]);
        assert!((sumsq - gc["sumsq"].as_f64().unwrap()).abs() < 1e-3 * (1.0 + sumsq), "{id}: energy {sumsq} vs {}", gc["sumsq"]);
        for (k, v) in gc["pts"].as_array().unwrap().iter().enumerate() {
            let i = (k * c.len() / 64).min(c.len() - 1);
            assert!((c[i] as f64 - v.as_f64().unwrap()).abs() < 1e-4, "{id}: sample#{k} {} vs {}", c[i], v);
        }
    }
}

#[test]
fn render_trim_and_wav_match_typescript() {
    let g: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/edit_golden.json")).unwrap()).unwrap();
    let src = source();
    for (n, c) in g["cases"].as_array().unwrap().iter().enumerate() {
        let e: WaveformEditState = serde_json::from_value(c["e"].clone()).unwrap();
        let id = format!("case {n} {}", c["e"]);
        check(&format!("{id} full"), &render_edited_buffer(&src, &e), &c["full"]);
        let trim = make_trimmed_buffer(&src, &e);
        check(&format!("{id} trim"), &trim, &c["trim"]);
        let wav = encode_wav(&trim);
        assert_eq!(wav.len() as u64, c["wavLen"].as_u64().unwrap(), "{id}: wav length");
        let head: Vec<u8> = c["wavHead"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
        assert_eq!(&wav[..48], &head[..], "{id}: wav header + first samples");
        let mut h: u64 = 0; for b in &wav { h = (h * 31 + *b as u64) % 1_000_000_007; }
        assert_eq!(h, c["wavHash"].as_u64().unwrap(), "{id}: wav bytes");
    }
}

#[test]
fn reverse_mirrors_the_whole_waveform_and_handles_stay_put() {
    let src = source();
    let mut e = default_edits(); e.reverse = Some(true); e.start = 0.25; e.end = 0.75;
    let out = render_edited_buffer(&src, &e);
    let n = src.len(); let (rs, re) = edit_range(n, &e);
    // inside the range: the mirrored file, sample for sample
    for i in rs..re { assert_eq!(out.channels[0][i], src.channels[0][n - 1 - i]); }
    // the same START / END on a non-reversed render select a different part of the file
    e.reverse = Some(false);
    let fwd = render_edited_buffer(&src, &e);
    assert_ne!(out.channels[0][rs + 10], fwd.channels[0][rs + 10]);
}

#[test]
fn wav_round_trip() {
    let src = source();
    let back = decode_wav(&encode_wav(&src)).unwrap();
    assert_eq!((back.channels.len(), back.len(), back.sample_rate), (2, src.len(), 44100.0));
    for (a, b) in src.channels[1].iter().zip(back.channels[1].iter()) { assert!((a - b).abs() < 1.0 / 16384.0); }
    assert!(decode_wav(b"not a wav").is_err());
}
