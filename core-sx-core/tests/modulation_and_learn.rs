use std::sync::Arc;
use std::time::Instant;
use core_sx_core::edit::{default_edits, render_modulated_buffer};
use core_sx_core::engine::{metronome_click, MetronomeConfig, MetronomeRoute, Mixer, PadBank, Prepared};
use core_sx_core::fx::AudioBuf;

fn sine_buf(sr: u32, seconds: f64, freq: f64) -> AudioBuf {
    let n = (sr as f64 * seconds) as usize;
    let mut ch = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / sr as f64;
        ch.push((2.0 * std::f64::consts::PI * freq * t).sin() as f32 * 0.5);
    }
    AudioBuf {
        sample_rate: sr as f64,
        channels: vec![ch],
    }
}

#[test]
fn modulated_buffer_preserves_duration_when_pitch_changes() {
    let sr = 44_100;
    let buf = sine_buf(sr, 0.5, 440.0);
    let mut edits = default_edits();
    edits.pitch = 7.0;
    edits.speed = 1.0;

    let (out, rs, out_len) = render_modulated_buffer(&buf, &edits);
    assert_eq!(rs, 0);
    assert_eq!(out_len, buf.channels[0].len());
    assert_eq!(out.channels[0].len(), buf.channels[0].len());
    let energy: f32 = out.channels[0].iter().map(|s| s * s).sum();
    assert!(energy > 1.0, "expected audible energy, got {energy}");
}

#[test]
fn modulated_buffer_scales_duration_independently_by_speed() {
    let sr = 44_100;
    let buf = sine_buf(sr, 0.5, 330.0);
    let orig_len = buf.channels[0].len();

    let mut fast = default_edits();
    fast.pitch = -5.0;
    fast.speed = 2.0;
    let (fast_out, _, fast_len) = render_modulated_buffer(&buf, &fast);
    assert_eq!(fast_len, fast_out.channels[0].len());
    assert!((fast_out.channels[0].len() as isize - (orig_len / 2) as isize).abs() <= 2);

    let mut slow = default_edits();
    slow.pitch = 4.0;
    slow.speed = 0.5;
    let (slow_out, _, slow_len) = render_modulated_buffer(&buf, &slow);
    assert_eq!(slow_len, slow_out.channels[0].len());
    assert!((slow_out.channels[0].len() as isize - (orig_len * 2) as isize).abs() <= 2);
}

#[test]
fn wsola_modulation_completes_quickly_for_live_playback() {
    let sr = 44_100;
    let one_ch = sine_buf(sr, 1.0, 220.0).channels.pop().unwrap();
    let stereo = AudioBuf { sample_rate: sr as f64, channels: vec![one_ch.clone(), one_ch] };
    let mut edits = default_edits();
    edits.pitch = 5.0;
    edits.speed = 1.25;

    let t0 = Instant::now();
    let (out, _, _) = render_modulated_buffer(&stereo, &edits);
    let elapsed_ms = t0.elapsed().as_millis();
    assert!(out.channels[0].len() > 30_000);
    assert!(elapsed_ms < 250, "WSOLA took too long in debug build: {elapsed_ms} ms");
}

#[test]
fn midi_learn_toggles_active_pad_off() {
    let mut bank = PadBank::new();
    assert_eq!(bank.toggle_midi_learn(2), Some(2));
    assert_eq!(bank.midi_learn_pad, Some(2));

    assert_eq!(bank.toggle_midi_learn(2), None);
    assert_eq!(bank.midi_learn_pad, None);

    assert_eq!(bank.toggle_midi_learn(5), Some(5));
    assert_eq!(bank.toggle_midi_learn(1), Some(1));
    assert_eq!(bank.toggle_midi_learn(1), None);
}

#[test]
fn mixer_mono_mode_folds_panned_stereo_to_center() {
    let buf = Arc::new(sine_buf(48_000, 0.05, 440.0));
    let prep_left = Arc::new(Prepared {
        buf: buf.clone(),
        start_frame: 0.0,
        end_frame: 256.0,
        gain: 1.0,
        pan: -1.0,
    });

    let mut stereo_mixer = Mixer::new(48_000.0);
    stereo_mixer.mono = false;
    stereo_mixer.start(Some(0), vec![prep_left.clone()]);
    let mut stereo_out = vec![0.0f32; 256 * 2];
    stereo_mixer.render(&mut stereo_out, 2, None);
    // Left channel has signal, right channel near 0
    assert!(stereo_out[20].abs() > 0.05);
    assert!(stereo_out[21].abs() < 1e-4);

    let mut mono_mixer = Mixer::new(48_000.0);
    mono_mixer.mono = true;
    mono_mixer.start(Some(0), vec![prep_left]);
    let mut mono_out = vec![0.0f32; 256 * 2];
    mono_mixer.render(&mut mono_out, 2, None);
    // In Mono mode both L and R receive equal summed signal
    assert!((mono_out[20] - mono_out[21]).abs() < 1e-6);
    assert!(mono_out[20].abs() > 0.02);
}

#[test]
fn rw200_metronome_clicks_render_distinct_presets() {
    let c1 = metronome_click("accent", "rw200_1", 0.0, 100.0);
    let c2 = metronome_click("accent", "rw200_2", 0.0, 100.0);
    assert!(c1.buf.channels[0].len() > 500);
    assert_ne!(c1.buf.channels[0].len(), c2.buf.channels[0].len());
}

#[test]
fn mixer_metronome_fires_sample_exact_beats_across_irregular_buffers() {
    let sr = 48_000.0;
    let mut mixer = Mixer::new(sr);
    mixer.metronome.configure(MetronomeConfig {
        enabled: true,
        muted: false,
        bpm: 137.0,
        beats: 4,
        subdivisions: 2,
        every_beat_accent: false,
        preset: "rw200_1".into(),
        pitch_st: 0.0,
        volume: 100.0,
    });

    // Irregular buffer sizes simulating arbitrary OS callback boundaries over 3 seconds
    let total_frames = 48_000 * 3;
    let mut rendered = Vec::with_capacity(total_frames * 2);
    let chunk_sizes = [128usize, 64, 173, 256, 99];
    let mut remaining = total_frames;
    let mut ci = 0;
    while remaining > 0 {
        let frames = chunk_sizes[ci % chunk_sizes.len()].min(remaining);
        ci += 1;
        let mut buf = vec![0.0f32; frames * 2];
        mixer.render(&mut buf, 2, None);
        rendered.extend_from_slice(&buf);
        remaining -= frames;
    }

    // Extract onset indices by finding transitions from near-zero silence to >0.05 click transient
    let mut onsets = Vec::new();
    let mut in_click = false;
    for f in 0..total_frames {
        let v = rendered[f * 2].abs();
        if !in_click && v > 0.05 {
            onsets.push(f);
            in_click = true;
        } else if in_click && f > *onsets.last().unwrap() + 2000 && v < 0.01 {
            in_click = false;
        }
    }

    let step_samples = (sr * 60.0 / 137.0) / 2.0; // ~10510.9489 samples per 8th note
    let expected_count = (total_frames as f64 / step_samples).ceil() as usize;
    assert_eq!(onsets.len(), expected_count, "missed or extra click! onsets={onsets:?}");
    for (idx, &actual) in onsets.iter().enumerate() {
        let expected = (idx as f64 * step_samples).ceil() as isize;
        assert!(
            (actual as isize - expected).abs() <= 60,
            "beat {idx} drifted: actual={actual}, expected={expected}"
        );
    }
}

#[test]
fn metronome_route_isolates_to_target_pair_or_mono_channel() {
    let mut mixer = Mixer::new(48_000.0);
    mixer.metronome_route = MetronomeRoute::Pair(1); // ch 3-4 (Line 3 / Line 4)
    mixer.metronome.configure(MetronomeConfig {
        enabled: true,
        muted: false,
        bpm: 120.0,
        beats: 4,
        subdivisions: 1,
        every_beat_accent: false,
        preset: "rw200_1".into(),
        pitch_st: 0.0,
        volume: 100.0,
    });

    // 6-channel buffer (e.g. Scarlett 6i6 Out 1-6)
    let frames = 256;
    let ch = 6;
    let mut out = vec![0.0f32; frames * ch];
    mixer.render(&mut out, ch, None);

    let energy = |buf: &[f32], c: usize| -> f32 { (0..frames).map(|f| buf[f * ch + c].abs()).sum() };
    assert!(energy(&out, 0) < 1e-6 && energy(&out, 1) < 1e-6, "ch 1-2 must stay silent when routed to 3-4");
    assert!(energy(&out, 2) > 1.0 && energy(&out, 3) > 1.0, "ch 3-4 must carry the click");
    assert!(energy(&out, 4) < 1e-6 && energy(&out, 5) < 1e-6, "ch 5-6 must stay silent");

    // Switch to mono single channel 5 (index 4, e.g. S/PDIF L or Line Out)
    mixer.metronome_route = MetronomeRoute::Mono(4);
    mixer.metronome.trigger_preview("accent", "rw200_2", 0.0, 100.0);
    mixer.metronome.configure(MetronomeConfig {
        enabled: false,
        ..Default::default()
    });
    out.fill(0.0);
    mixer.render(&mut out, ch, None);
    for c in 0..ch {
        if c == 4 {
            assert!(energy(&out, c) > 0.5, "mono target ch 5 must carry preview click");
        } else {
            assert!(energy(&out, c) < 1e-6, "non-target ch {c} must stay silent in mono mode");
        }
    }
}

#[test]
fn metronome_route_parse_handles_pair_mono_and_fallback() {
    assert_eq!(MetronomeRoute::parse("pair:2"), MetronomeRoute::Pair(2));
    assert_eq!(MetronomeRoute::parse("mono:3"), MetronomeRoute::Mono(3));
    assert_eq!(MetronomeRoute::parse("1"), MetronomeRoute::Pair(1));
    assert_eq!(MetronomeRoute::parse("invalid"), MetronomeRoute::Pair(0));
}

#[test]
fn mixer_metronome_supports_decimal_bpm_accurately() {
    let sr = 48_000.0;
    let mut mixer = Mixer::new(sr);
    mixer.metronome.configure(MetronomeConfig {
        enabled: true,
        muted: false,
        bpm: 128.5,
        beats: 4,
        subdivisions: 1,
        every_beat_accent: false,
        preset: "rw200_1".into(),
        pitch_st: 0.0,
        volume: 100.0,
    });

    let total_frames = 48_000 * 4;
    let mut rendered = vec![0.0f32; total_frames * 2];
    mixer.render(&mut rendered, 2, None);

    let mut onsets = Vec::new();
    let mut in_click = false;
    for f in 0..total_frames {
        let v = rendered[f * 2].abs();
        if !in_click && v > 0.05 {
            onsets.push(f);
            in_click = true;
        } else if in_click && f > *onsets.last().unwrap() + 2000 && v < 0.01 {
            in_click = false;
        }
    }

    let step_samples = sr * 60.0 / 128.5;
    let expected_count = (total_frames as f64 / step_samples).ceil() as usize;
    assert_eq!(onsets.len(), expected_count);
    for (idx, &actual) in onsets.iter().enumerate() {
        let expected = (idx as f64 * step_samples).ceil() as isize;
        assert!(
            (actual as isize - expected).abs() <= 60,
            "decimal BPM beat {idx} drifted: actual={actual}, expected={expected}"
        );
    }
}
