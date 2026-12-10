//! Runs every effect (defaults + all presets, 4 input kinds) and three chains, and compares the
//! result with the output of the original TypeScript engine (tests/golden/fx_golden.json).
use core_sx_core::fx::*;
use serde_json::Value;
use std::path::Path;

const SR: f64 = 44100.0;
fn sine(f: f64, amp: f64, n: usize) -> Vec<f32> { (0..n).map(|i| (amp * (2.0 * std::f64::consts::PI * f * i as f64 / SR).sin()) as f32).collect() }
fn input(kind: &str) -> Chs {
    let n = 4410;
    match kind {
        "sine" => vec![sine(220.0, 0.5, n)],
        "stereo" => vec![sine(180.0, 0.6, n), sine(270.0, 0.4, n)],
        "burst" => {
            let mut seed: u64 = 1; let mut x = vec![0f32; n];
            for i in 0..n {
                // like the TS, the generator only advances once the burst is over
                x[i] = if i < 1500 { (0.8 * (2.0 * std::f64::consts::PI * 330.0 * i as f64 / SR).sin() * (-(i as f64) / 700.0).exp()) as f32 } else {
                    seed = (seed * 16807) % 2147483647; ((seed as f64 / 2147483647.0 - 0.5) * 0.003) as f32 };
            }
            vec![x]
        }
        _ => { let mut x = vec![0f32; n]; x[0] = 1.0; vec![x] }
    }
}
fn slot_from(v: &Value) -> FxSlot { serde_json::from_value(v.clone()).unwrap() }

fn compare(id: &str, out: &Chs, gold: &Value) -> Option<String> {
    let lens: Vec<usize> = gold["len"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
    if out.iter().map(|c| c.len()).collect::<Vec<_>>() != lens { return Some(format!("{id}: lengths {:?} vs {:?}", out.iter().map(|c| c.len()).collect::<Vec<_>>(), lens)); }
    for (c, g) in out.iter().zip(gold["ch"].as_array().unwrap()) {
        let (peak, sumsq) = (c.iter().fold(0f64, |m, v| m.max((*v as f64).abs())), c.iter().map(|v| (*v as f64).powi(2)).sum::<f64>());
        let (gp, gq) = (g["peak"].as_f64().unwrap(), g["sumsq"].as_f64().unwrap());
        if (peak - gp).abs() > 2e-3 + gp * 2e-3 { return Some(format!("{id}: peak {peak} vs {gp}")); }
        if (sumsq - gq).abs() > 1e-6 + gq * 3e-3 { return Some(format!("{id}: energy {sumsq} vs {gq}")); }
        for (k, gv) in g["pts"].as_array().unwrap().iter().enumerate() {
            let idx = (k * c.len() / 48).min(c.len() - 1);
            if (c[idx] as f64 - gv.as_f64().unwrap()).abs() > 2e-3 { return Some(format!("{id}: sample#{k} {} vs {}", c[idx], gv)); }
        }
    }
    None
}

fn golden() -> Value { serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/fx_golden.json")).unwrap()).unwrap() }

#[test]
fn every_effect_matches_typescript() {
    let g = golden(); let mut bad = vec![]; let mut n = 0;
    for c in g["cases"].as_array().unwrap() {
        let slot = FxSlot { id: "x".into(), type_: serde_json::from_value(c["type"].clone()).unwrap(), on: true, p: serde_json::from_value(c["p"].clone()).unwrap() };
        let out = process_slot(&slot, &input(c["kind"].as_str().unwrap()), SR);
        if let Some(m) = compare(c["id"].as_str().unwrap(), &out, &c["out"]) { bad.push(m); }
        n += 1;
    }
    assert!(bad.is_empty(), "{} of {} cases differ:\n{}", bad.len(), n, bad.join("\n"));
}

#[test]
fn chains_and_limiter_match_typescript() {
    let g = golden();
    for c in g["chainCases"].as_array().unwrap() {
        let slots: Vec<FxSlot> = c["slots"].as_array().unwrap().iter().map(slot_from).collect();
        let out = process_chain(&input(c["kind"].as_str().unwrap()), SR, &slots);
        if let Some(m) = compare(c["id"].as_str().unwrap(), &out, &c["out"]) { panic!("{m}"); }
        let peak = out.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak <= 1.0001, "limiter: {peak}");
    }
}

#[test]
fn eq_response_and_param_mapping_match_typescript() {
    let g = golden();
    for e in g["eqResp"].as_array().unwrap() {
        let mut p = default_params(FxType::Eq);
        for (k, v) in e["p"].as_object().unwrap() { p.insert(k.clone(), v.as_f64().unwrap()); }
        let db = eq_response_db(&p, e["f"].as_f64().unwrap(), SR);
        assert!((db - e["db"].as_f64().unwrap()).abs() < 1e-9, "{db} vs {}", e["db"]);
    }
    let s = &fx_def(FxType::Compressor).params[2];
    let u = param_to_unit(s, 12.0);
    assert!((u - g["knob"]["u"].as_f64().unwrap()).abs() < 1e-12);
    assert!((unit_to_param(s, u) - 12.0).abs() < 1e-6);
    let f = g["knob"]["fmt"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let got = vec![
        format_param(&fx_def(FxType::Eq).params[0], 1500.0), format_param(&fx_def(FxType::Compressor).params[1], 4.0), format_param(&fx_def(FxType::Gate).params[0], -42.0),
        format_param(&fx_def(FxType::Delay).params[1], 280.0), format_param(&fx_def(FxType::Delay).params[0], 2.0), format_param(&fx_def(FxType::Reverb).params[0], 1.8), format_param(&fx_def(FxType::Chorus).params[1], 50.4),
    ];
    assert_eq!(got, f);
}
