//! Port of `fx.ts`: the offline effect engine (10 effects, presets, 6-slot chain, soft limiter).
//! Sample data is `f32` like the original `Float32Array`; the arithmetic is done in `f64` exactly
//! where the TypeScript does, so results match the original within float rounding.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

pub type Chs = Vec<Vec<f32>>;
pub type Params = BTreeMap<String, f64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FxType { Gate, Compressor, Eq, Filter, Drive, Distortion, Chorus, Flanger, Delay, Reverb }

pub const FX_ORDER: [FxType; 10] = [FxType::Gate, FxType::Compressor, FxType::Eq, FxType::Filter, FxType::Drive, FxType::Distortion, FxType::Chorus, FxType::Flanger, FxType::Delay, FxType::Reverb];
pub const MAX_FX_SLOTS: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FxSlot { pub id: String, #[serde(rename = "type")] pub type_: FxType, pub on: bool, pub p: Params }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Group { Dynamics, Eq, Distortion, Modulation, Space }

#[derive(Debug, Clone, Serialize)]
pub struct ParamSpec { pub key: &'static str, pub label: &'static str, pub min: f64, pub max: f64, pub def: f64, pub unit: &'static str, pub log: bool, pub options: Option<Vec<&'static str>> }
#[derive(Debug, Clone, Serialize)]
pub struct FxPreset { pub name: &'static str, pub p: Vec<(&'static str, f64)> }
#[derive(Debug, Clone, Serialize)]
pub struct FxDef { pub label: &'static str, pub group: Group, pub params: Vec<ParamSpec>, pub presets: Vec<FxPreset> }

fn p(key: &'static str, label: &'static str, min: f64, max: f64, def: f64, unit: &'static str) -> ParamSpec { ParamSpec { key, label, min, max, def, unit, log: false, options: None } }
fn pl(key: &'static str, label: &'static str, min: f64, max: f64, def: f64, unit: &'static str) -> ParamSpec { ParamSpec { log: true, ..p(key, label, min, max, def, unit) } }
fn po(key: &'static str, label: &'static str, min: f64, max: f64, def: f64, opts: &[&'static str]) -> ParamSpec { ParamSpec { options: Some(opts.to_vec()), ..p(key, label, min, max, def, "") } }
fn pr(name: &'static str, v: &[(&'static str, f64)]) -> FxPreset { FxPreset { name, p: v.to_vec() } }

pub fn fx_def(t: FxType) -> FxDef {
    use FxType::*;
    match t {
        Gate => FxDef { label: "Noise Gate", group: Group::Dynamics,
            params: vec![p("threshold", "THRESHOLD", -80., 0., -42., "dB"), pl("attack", "ATTACK", 0.1, 50., 0.5, "ms"), p("hold", "HOLD", 0., 500., 30., "ms"), pl("release", "RELEASE", 5., 1000., 120., "ms"), p("range", "RANGE", -80., 0., -80., "dB")],
            presets: vec![pr("Tight", &[("threshold", -36.), ("attack", 0.3), ("hold", 10.), ("release", 60.), ("range", -80.)]), pr("Gentle", &[("threshold", -50.), ("attack", 1.), ("hold", 40.), ("release", 220.), ("range", -30.)]), pr("Chop", &[("threshold", -24.), ("attack", 0.2), ("hold", 5.), ("release", 25.), ("range", -80.)])] },
        Compressor => FxDef { label: "Compressor", group: Group::Dynamics,
            params: vec![p("threshold", "THRESHOLD", -60., 0., -20., "dB"), pl("ratio", "RATIO", 1., 20., 4., "x"), pl("attack", "ATTACK", 0.1, 200., 12., "ms"), pl("release", "RELEASE", 10., 2000., 160., "ms"), p("knee", "KNEE", 0., 30., 6., "dB"), p("makeup", "MAKEUP", 0., 24., 3., "dB"), p("mix", "MIX", 0., 100., 100., "%")],
            presets: vec![pr("Punch", &[("threshold", -22.), ("ratio", 4.), ("attack", 25.), ("release", 120.), ("knee", 4.), ("makeup", 4.), ("mix", 100.)]), pr("Glue", &[("threshold", -18.), ("ratio", 2.), ("attack", 30.), ("release", 250.), ("knee", 12.), ("makeup", 2.), ("mix", 100.)]), pr("Squash", &[("threshold", -32.), ("ratio", 12.), ("attack", 2.), ("release", 90.), ("knee", 2.), ("makeup", 10.), ("mix", 60.)])] },
        Eq => FxDef { label: "Channel EQ", group: Group::Eq,
            params: vec![pl("lf", "LOW", 20., 500., 90., "Hz"), p("lg", "GAIN", -18., 18., 0., "dB"), pl("m1f", "LOW MID", 80., 2000., 350., "Hz"), p("m1g", "GAIN", -18., 18., 0., "dB"), pl("m1q", "Q", 0.2, 10., 1., ""), pl("m2f", "HIGH MID", 500., 8000., 2800., "Hz"), p("m2g", "GAIN", -18., 18., 0., "dB"), pl("m2q", "Q", 0.2, 10., 1., ""), pl("hf", "HIGH", 2000., 18000., 9000., "Hz"), p("hg", "GAIN", -18., 18., 0., "dB")],
            presets: vec![pr("Flat", &[("lg", 0.), ("m1g", 0.), ("m2g", 0.), ("hg", 0.)]), pr("Bright", &[("lg", -2.), ("m1g", -1.), ("m2g", 3.), ("hg", 5.)]), pr("Warm", &[("lf", 110.), ("lg", 4.), ("m1g", 1.5), ("m2g", -2.), ("hg", -3.)]), pr("Telephone", &[("lf", 300.), ("lg", -18.), ("m1f", 900.), ("m1g", 5.), ("m1q", 1.2), ("m2f", 2600.), ("m2g", 5.), ("m2q", 1.2), ("hf", 4500.), ("hg", -18.)])] },
        Filter => FxDef { label: "Filter", group: Group::Eq,
            params: vec![po("type", "TYPE", 0., 2., 0., &["LP", "HP", "BP"]), pl("cutoff", "CUTOFF", 20., 20000., 4000., "Hz"), pl("res", "RESONANCE", 0.5, 14., 0.8, ""), p("mix", "MIX", 0., 100., 100., "%")],
            presets: vec![pr("Dark", &[("type", 0.), ("cutoff", 1800.), ("res", 0.7), ("mix", 100.)]), pr("Thin", &[("type", 1.), ("cutoff", 600.), ("res", 0.7), ("mix", 100.)]), pr("Radio", &[("type", 2.), ("cutoff", 1800.), ("res", 1.4), ("mix", 100.)])] },
        Drive => FxDef { label: "Overdrive", group: Group::Distortion,
            params: vec![p("drive", "DRIVE", 0., 40., 14., "dB"), pl("tone", "TONE", 500., 18000., 7000., "Hz"), p("level", "LEVEL", -24., 6., -4., "dB"), p("mix", "MIX", 0., 100., 100., "%")],
            presets: vec![pr("Warm", &[("drive", 8.), ("tone", 5200.), ("level", -2.), ("mix", 100.)]), pr("Crunch", &[("drive", 20.), ("tone", 7500.), ("level", -6.), ("mix", 100.)]), pr("Parallel", &[("drive", 26.), ("tone", 6000.), ("level", -8.), ("mix", 45.)])] },
        Distortion => FxDef { label: "Distortion", group: Group::Distortion,
            params: vec![po("type", "TYPE", 0., 3., 0., &["Clip", "Fuzz", "Fold", "Crush"]), p("drive", "DRIVE", 0., 100., 45., "%"), pl("tone", "TONE", 500., 18000., 9000., "Hz"), p("level", "LEVEL", -24., 6., -6., "dB"), p("mix", "MIX", 0., 100., 100., "%")],
            presets: vec![pr("Hard Clip", &[("type", 0.), ("drive", 55.), ("tone", 8000.), ("level", -8.), ("mix", 100.)]), pr("Fuzz Face", &[("type", 1.), ("drive", 70.), ("tone", 5000.), ("level", -8.), ("mix", 100.)]), pr("Wavefolder", &[("type", 2.), ("drive", 45.), ("tone", 12000.), ("level", -6.), ("mix", 80.)]), pr("Lo-Fi", &[("type", 3.), ("drive", 55.), ("tone", 9000.), ("level", -4.), ("mix", 100.)])] },
        Chorus => FxDef { label: "Chorus", group: Group::Modulation,
            params: vec![pl("rate", "RATE", 0.05, 8., 0.7, "Hz"), p("depth", "DEPTH", 0., 100., 50., "%"), p("delay", "DELAY", 4., 30., 14., "ms"), p("spread", "SPREAD", 0., 100., 100., "%"), p("mix", "MIX", 0., 100., 45., "%")],
            presets: vec![pr("Classic", &[("rate", 0.7), ("depth", 50.), ("delay", 14.), ("spread", 100.), ("mix", 45.)]), pr("Lush", &[("rate", 0.35), ("depth", 75.), ("delay", 20.), ("spread", 100.), ("mix", 55.)]), pr("Vibrato", &[("rate", 5.2), ("depth", 35.), ("delay", 8.), ("spread", 0.), ("mix", 100.)])] },
        Flanger => FxDef { label: "Flanger", group: Group::Modulation,
            params: vec![pl("rate", "RATE", 0.05, 6., 0.3, "Hz"), p("depth", "DEPTH", 0., 100., 65., "%"), pl("delay", "DELAY", 0.2, 10., 1.8, "ms"), p("feedback", "FEEDBACK", -95., 95., 55., "%"), p("spread", "SPREAD", 0., 100., 60., "%"), p("mix", "MIX", 0., 100., 50., "%")],
            presets: vec![pr("Jet", &[("rate", 0.18), ("depth", 85.), ("delay", 2.2), ("feedback", 72.), ("spread", 60.), ("mix", 50.)]), pr("Metallic", &[("rate", 0.4), ("depth", 40.), ("delay", 0.8), ("feedback", -80.), ("spread", 40.), ("mix", 50.)]), pr("Subtle", &[("rate", 0.25), ("depth", 45.), ("delay", 1.5), ("feedback", 30.), ("spread", 80.), ("mix", 35.)])] },
        Delay => FxDef { label: "Delay", group: Group::Space,
            params: vec![po("mode", "MODE", 0., 2., 1., &["Mono", "Stereo", "Ping-Pong"]), pl("time", "TIME", 1., 2000., 280., "ms"), p("feedback", "FEEDBACK", 0., 95., 38., "%"), pl("tone", "TONE", 500., 18000., 6500., "Hz"), p("mix", "MIX", 0., 100., 30., "%")],
            presets: vec![pr("Slapback", &[("mode", 0.), ("time", 95.), ("feedback", 12.), ("tone", 7000.), ("mix", 28.)]), pr("Ping-Pong", &[("mode", 2.), ("time", 320.), ("feedback", 48.), ("tone", 5500.), ("mix", 32.)]), pr("Dub", &[("mode", 1.), ("time", 450.), ("feedback", 68.), ("tone", 3200.), ("mix", 38.)])] },
        Reverb => FxDef { label: "Reverb", group: Group::Space,
            params: vec![pl("decay", "DECAY", 0.2, 10., 1.8, "s"), p("predelay", "PRE-DELAY", 0., 200., 12., "ms"), p("size", "SIZE", 20., 100., 70., "%"), p("damping", "DAMPING", 0., 100., 45., "%"), pl("lowcut", "LOW CUT", 20., 800., 120., "Hz"), p("width", "WIDTH", 0., 100., 100., "%"), p("mix", "MIX", 0., 100., 28., "%")],
            presets: vec![pr("Room", &[("decay", 0.6), ("predelay", 4.), ("size", 45.), ("damping", 55.), ("lowcut", 140.), ("width", 85.), ("mix", 22.)]), pr("Plate", &[("decay", 1.7), ("predelay", 10.), ("size", 70.), ("damping", 30.), ("lowcut", 160.), ("width", 100.), ("mix", 28.)]), pr("Hall", &[("decay", 3.6), ("predelay", 24.), ("size", 90.), ("damping", 45.), ("lowcut", 120.), ("width", 100.), ("mix", 30.)]), pr("Cathedral", &[("decay", 7.), ("predelay", 40.), ("size", 100.), ("damping", 60.), ("lowcut", 100.), ("width", 100.), ("mix", 36.)])] },
    }
}

/// UI grouping (label, member types) as shown in the add-effect menu.
pub fn fx_groups() -> Vec<(Group, &'static str, Vec<FxType>)> {
    use FxType::*;
    vec![(Group::Dynamics, "Dynamics", vec![Gate, Compressor]), (Group::Eq, "EQ & Filter", vec![Eq, Filter]), (Group::Distortion, "Distortion", vec![Drive, Distortion]), (Group::Modulation, "Modulation", vec![Chorus, Flanger]), (Group::Space, "Delay & Reverb", vec![Delay, Reverb])]
}

pub fn default_params(t: FxType) -> Params { fx_def(t).params.iter().map(|s| (s.key.to_string(), s.def)).collect() }
pub fn new_slot(t: FxType) -> FxSlot {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    FxSlot { id: format!("fx{:07x}", n.wrapping_mul(2654435761) & 0xfffffff), type_: t, on: true, p: default_params(t) }
}
pub fn with_defaults(t: FxType, pv: &Params) -> Params { let mut d = default_params(t); for (k, v) in pv { d.insert(k.clone(), *v); } d }
pub fn param_to_unit(s: &ParamSpec, v: f64) -> f64 { let t = if s.log { (v / s.min).ln() / (s.max / s.min).ln() } else { (v - s.min) / (s.max - s.min) }; t.clamp(0.0, 1.0) }
pub fn unit_to_param(s: &ParamSpec, t: f64) -> f64 { let c = t.clamp(0.0, 1.0); if s.log { s.min * (s.max / s.min).powf(c) } else { s.min + c * (s.max - s.min) } }
pub fn format_param(s: &ParamSpec, v: f64) -> String {
    if let Some(o) = &s.options { return o.get(js_round(v).max(0.0) as usize).map(|x| x.to_string()).unwrap_or_else(|| v.to_string()); }
    match s.unit {
        "dB" => format!("{}{:.1} dB", if v > 0.0 && s.min < 0.0 { "+" } else { "" }, v),
        "ms" => if v >= 100.0 { format!("{} ms", js_round(v)) } else { format!("{:.*} ms", if v < 10.0 { 2 } else { 1 }, v) },
        "Hz" => if v >= 1000.0 { format!("{:.*} kHz", if v >= 10000.0 { 1 } else { 2 }, v / 1000.0) } else { format!("{} Hz", js_round(v)) },
        "%" => format!("{}%", js_round(v)),
        "s" => format!("{:.2} s", v),
        "x" => format!("{:.*} : 1", if v < 10.0 { 1 } else { 0 }, v),
        _ => if v >= 10.0 { format!("{:.1}", v) } else { format!("{:.2}", v) },
    }
}
pub fn fx_signature(slots: &[FxSlot]) -> String {
    slots.iter().filter(|s| s.on).map(|s| { let q = with_defaults(s.type_, &s.p); format!("{:?}:{}", s.type_, fx_def(s.type_).params.iter().map(|d| format!("{:.3}", q[d.key])).collect::<Vec<_>>().join(",")) }).collect::<Vec<_>>().join("|")
}
pub fn has_active_fx(slots: &[FxSlot]) -> bool { slots.iter().any(|s| s.on) }

// ------------------------------ DSP helpers ------------------------------
fn js_round(x: f64) -> f64 { (x + 0.5).floor() }   // Math.round
fn db_to_lin(d: f64) -> f64 { 10f64.powf(d / 20.0) }
fn lin_to_db(l: f64) -> f64 { 20.0 * l.max(1e-9).log10() }
fn time_coef(ms: f64, sr: f64) -> f64 { (-1.0 / ((ms / 1000.0) * sr).max(1.0)).exp() }
fn grow(chs: &Chs, extra: usize) -> Chs { chs.iter().map(|c| { let mut o = vec![0f32; c.len() + extra]; o[..c.len()].copy_from_slice(c); o }).collect() }
fn to_stereo(chs: &Chs) -> Chs { if chs.len() >= 2 { chs.clone() } else { vec![chs[0].clone(), chs[0].clone()] } }
fn gp(pm: &Params, k: &str) -> f64 { pm[k] }

#[derive(Debug, Clone, Copy)]
pub struct Bq { pub b0: f64, pub b1: f64, pub b2: f64, pub a1: f64, pub a2: f64 }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BqType { Lp, Hp, Bp, Peak, LowShelf, HighShelf }

#[allow(unused_assignments)]
pub fn biquad(kind: BqType, f0: f64, q: f64, gain_db: f64, sr: f64) -> Bq {
    let f = f0.clamp(10.0, sr * 0.49);
    let (w0, a_) = (2.0 * std::f64::consts::PI * f / sr, 10f64.powf(gain_db / 40.0));
    let (cw, sw) = (w0.cos(), w0.sin());
    let alpha = sw / (2.0 * q.max(0.05));
    let (mut b0, mut b1, mut b2, mut a0, mut a1, mut a2) = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
    match kind {
        BqType::Lp => { b0 = (1.0 - cw) / 2.0; b1 = 1.0 - cw; b2 = b0; a0 = 1.0 + alpha; a1 = -2.0 * cw; a2 = 1.0 - alpha; }
        BqType::Hp => { b0 = (1.0 + cw) / 2.0; b1 = -(1.0 + cw); b2 = b0; a0 = 1.0 + alpha; a1 = -2.0 * cw; a2 = 1.0 - alpha; }
        BqType::Bp => { b0 = alpha; b1 = 0.0; b2 = -alpha; a0 = 1.0 + alpha; a1 = -2.0 * cw; a2 = 1.0 - alpha; }
        BqType::Peak => { b0 = 1.0 + alpha * a_; b1 = -2.0 * cw; b2 = 1.0 - alpha * a_; a0 = 1.0 + alpha / a_; a1 = -2.0 * cw; a2 = 1.0 - alpha / a_; }
        BqType::LowShelf | BqType::HighShelf => {
            let sq = 2.0 * a_.sqrt() * alpha;
            if kind == BqType::LowShelf {
                b0 = a_ * ((a_ + 1.0) - (a_ - 1.0) * cw + sq); b1 = 2.0 * a_ * ((a_ - 1.0) - (a_ + 1.0) * cw); b2 = a_ * ((a_ + 1.0) - (a_ - 1.0) * cw - sq);
                a0 = (a_ + 1.0) + (a_ - 1.0) * cw + sq; a1 = -2.0 * ((a_ - 1.0) + (a_ + 1.0) * cw); a2 = (a_ + 1.0) + (a_ - 1.0) * cw - sq;
            } else {
                b0 = a_ * ((a_ + 1.0) + (a_ - 1.0) * cw + sq); b1 = -2.0 * a_ * ((a_ - 1.0) + (a_ + 1.0) * cw); b2 = a_ * ((a_ + 1.0) + (a_ - 1.0) * cw - sq);
                a0 = (a_ + 1.0) - (a_ - 1.0) * cw + sq; a1 = 2.0 * ((a_ - 1.0) - (a_ + 1.0) * cw); a2 = (a_ + 1.0) - (a_ - 1.0) * cw - sq;
            }
        }
    }
    Bq { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}
fn run_biquad(x: &mut [f32], c: &Bq) {
    let (mut z1, mut z2) = (0f64, 0f64);
    for s in x.iter_mut() { let v = *s as f64; let y = c.b0 * v + z1; z1 = c.b1 * v - c.a1 * y + z2; z2 = c.b2 * v - c.a2 * y; *s = y as f32; }
}
pub fn biquad_mag_db(c: &Bq, f: f64, sr: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / sr;
    let (cw, sw, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
    let (nr, ni) = (c.b0 + c.b1 * cw + c.b2 * c2, -(c.b1 * sw + c.b2 * s2));
    let (dr, di) = (1.0 + c.a1 * cw + c.a2 * c2, -(c.a1 * sw + c.a2 * s2));
    10.0 * ((nr * nr + ni * ni) / (dr * dr + di * di).max(1e-20)).log10()
}
pub fn eq_bands(pm: &Params, sr: f64) -> [Bq; 4] {
    [biquad(BqType::LowShelf, pm["lf"], 0.707, pm["lg"], sr), biquad(BqType::Peak, pm["m1f"], pm["m1q"], pm["m1g"], sr), biquad(BqType::Peak, pm["m2f"], pm["m2q"], pm["m2g"], sr), biquad(BqType::HighShelf, pm["hf"], 0.707, pm["hg"], sr)]
}
pub fn eq_response_db(pm: &Params, f: f64, sr: f64) -> f64 { eq_bands(pm, sr).iter().map(|b| biquad_mag_db(b, f, sr)).sum() }

fn mix_dry_wet(dry: &Chs, wet: &Chs, mix: f64) -> Chs {
    let m = mix.clamp(0.0, 1.0);
    wet.iter().enumerate().map(|(c, w)| { let d = &dry[c.min(dry.len() - 1)]; (0..w.len()).map(|i| ((if i < d.len() { d[i] as f64 } else { 0.0 }) * (1.0 - m) + w[i] as f64 * m) as f32).collect() }).collect()
}

/// compressor gain reduction (dB, ≤ 0) of the last run, keyed by slot id
pub fn fx_meters() -> &'static Mutex<HashMap<String, f64>> { static M: OnceLock<Mutex<HashMap<String, f64>>> = OnceLock::new(); M.get_or_init(|| Mutex::new(HashMap::new())) }

// -------------------------------- effects --------------------------------
fn gate_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    let n = chs[0].len();
    let (thr, floor) = (db_to_lin(gp(pm, "threshold")), db_to_lin(gp(pm, "range")));
    let look = js_round((gp(pm, "attack") * 3.0).min(6.0) * sr / 1000.0) as usize;
    let (att, rel) = (time_coef(gp(pm, "attack"), sr), time_coef(gp(pm, "release"), sr));
    let (hold, det) = (js_round(gp(pm, "hold") * sr / 1000.0) as i64, time_coef(6.0, sr));
    let mut open = vec![0u8; n]; let (mut env, mut is_open, mut cnt) = (0f64, false, 0i64);
    for i in 0..n {
        let mut lv = 0f64; for c in chs { lv = lv.max((c[i] as f64).abs()); }
        env = lv.max(env * det);
        if !is_open { if env > thr { is_open = true; cnt = hold; } } else if env > thr * 0.7 { cnt = hold; } else if cnt > 0 { cnt -= 1; } else { is_open = false; }
        open[i] = is_open as u8;
    }
    let mut g = vec![0f32; n]; let mut gs = if open[0] != 0 { 1.0 } else { floor };
    for i in 0..n { let target = if open[(n - 1).min(i + look)] != 0 { 1.0 } else { floor }; gs = if target > gs { att * gs + (1.0 - att) * target } else { rel * gs + (1.0 - rel) * target }; g[i] = gs as f32; }
    chs.iter().map(|c| (0..n).map(|i| (c[i] as f64 * g[i] as f64) as f32).collect()).collect()
}
fn compressor_fx(chs: &Chs, sr: f64, pm: &Params, id: Option<&str>) -> Chs {
    let n = chs[0].len();
    let (thr, ratio, knee) = (gp(pm, "threshold"), gp(pm, "ratio").max(1.0), gp(pm, "knee"));
    let (att, rel) = (time_coef(gp(pm, "attack"), sr), time_coef(gp(pm, "release"), sr));
    let (makeup, mix) = (db_to_lin(gp(pm, "makeup")), gp(pm, "mix") / 100.0);
    let mut gain = vec![0f32; n]; let (mut gr, mut min_gr) = (0f64, 0f64);
    for i in 0..n {
        let mut lv = 0f64; for c in chs { lv = lv.max((c[i] as f64).abs()); }
        let x = lin_to_db(lv); let over = x - thr;
        let y = if 2.0 * over < -knee { x } else if 2.0 * over.abs() <= knee { x + (1.0 / ratio - 1.0) * (over + knee / 2.0).powi(2) / (2.0 * knee.max(1e-6)) } else { thr + over / ratio };
        let target = y - x;
        gr = if target < gr { att * gr + (1.0 - att) * target } else { rel * gr + (1.0 - rel) * target };
        if gr < min_gr { min_gr = gr; }
        gain[i] = db_to_lin(gr) as f32;
    }
    if let Some(id) = id { fx_meters().lock().unwrap().insert(id.to_string(), min_gr); }
    let wet: Chs = chs.iter().map(|c| (0..n).map(|i| (c[i] as f64 * gain[i] as f64 * makeup) as f32).collect()).collect();
    if mix >= 0.999 { wet } else { mix_dry_wet(chs, &wet, mix) }
}
fn eq_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    let bands = eq_bands(pm, sr); let active = [gp(pm, "lg"), gp(pm, "m1g"), gp(pm, "m2g"), gp(pm, "hg")].map(|g| g.abs() > 0.01);
    chs.iter().map(|c| { let mut o = c.clone(); for (i, b) in bands.iter().enumerate() { if active[i] { run_biquad(&mut o, b); } } o }).collect()
}
fn filter_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    let t = js_round(gp(pm, "type")) as i64;
    let kind = if t == 1 { BqType::Hp } else if t == 2 { BqType::Bp } else { BqType::Lp };
    let c0 = biquad(kind, gp(pm, "cutoff"), gp(pm, "res"), 0.0, sr);
    let wet: Chs = chs.iter().map(|c| { let mut o = c.clone(); run_biquad(&mut o, &c0); o }).collect();
    mix_dry_wet(chs, &wet, gp(pm, "mix") / 100.0)
}
/// 4× oversampled waveshaper (linear upsample → shaper → 2×LP → decimate)
fn shape_oversampled(x: &[f32], sr: f64, shaper: impl Fn(f64) -> f64) -> Vec<f32> {
    const F: usize = 4; let n = x.len(); let mut up = vec![0f32; n * F];
    for i in 0..n { let a = x[i] as f64; let b = if i + 1 < n { x[i + 1] as f64 } else { a }; for k in 0..F { up[i * F + k] = shaper(a + (b - a) * (k as f64 / F as f64)) as f32; } }
    let lp = biquad(BqType::Lp, sr * 0.45, 0.707, 0.0, sr * F as f64); run_biquad(&mut up, &lp); run_biquad(&mut up, &lp);
    (0..n).map(|i| up[i * F]).collect()
}
fn drive_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    let (pre, bias) = (db_to_lin(gp(pm, "drive")), 0.1f64); let off = bias.tanh(); let out = db_to_lin(gp(pm, "level"));
    let tone = biquad(BqType::Lp, gp(pm, "tone"), 0.707, 0.0, sr);
    let comp = 1.0 / (pre.min(4.0) * 0.8).tanh().max(0.35);
    let wet: Chs = chs.iter().map(|c| { let mut o = shape_oversampled(c, sr, |v| ((pre * v + bias).tanh() - off) * comp * 0.6); run_biquad(&mut o, &tone); for s in o.iter_mut() { *s = (*s as f64 * out) as f32; } o }).collect();
    mix_dry_wet(chs, &wet, gp(pm, "mix") / 100.0)
}
fn distortion_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    let ty = js_round(gp(pm, "type")) as i64; let d = gp(pm, "drive") / 100.0; let g = 1.0 + d * d * 60.0;
    let out = db_to_lin(gp(pm, "level")); let tone = biquad(BqType::Lp, gp(pm, "tone"), 0.707, 0.0, sr);
    let pi = std::f64::consts::PI;
    let wet: Chs = chs.iter().map(|c| {
        let mut o: Vec<f32>;
        if ty == 0 { o = shape_oversampled(c, sr, |v| (v * g).clamp(-1.0, 1.0) * 0.7); }
        else if ty == 1 { o = shape_oversampled(c, sr, |v| { let y = v * g; (if y > 0.0 { (y * 1.6).tanh() } else { (y * 0.5).tanh().max(-0.55) }) * 0.65 }); }
        else if ty == 2 { o = shape_oversampled(c, sr, |v| (2.0 / pi) * (v * (1.0 + d * 14.0) * pi / 2.0).sin().asin() * 0.8); }
        else {
            let mut pre = c.clone(); run_biquad(&mut pre, &tone); o = vec![0f32; c.len()];
            let bits = (16.0 - d * 13.0).max(3.0); let lv = 2f64.powf(bits - 1.0); let hold = js_round(1.0 + d * d * 14.0).max(1.0) as usize; let mut held = 0f64;
            for i in 0..c.len() { if i % hold == 0 { held = js_round(pre[i] as f64 * lv) / lv; } o[i] = (held * 0.9) as f32; }
        }
        if ty != 3 { run_biquad(&mut o, &tone); }
        for s in o.iter_mut() { *s = (*s as f64 * out) as f32; }
        o
    }).collect();
    mix_dry_wet(chs, &wet, gp(pm, "mix") / 100.0)
}
fn read_frac(buf: &[f32], pos: f64, size: usize) -> f64 {   // 4-point Hermite
    let i1 = pos.floor(); let f = pos - i1; let i1 = i1 as i64; let sz = size as i64;
    let m = |k: i64| buf[((i1 + k) % sz + sz).rem_euclid(sz) as usize] as f64;
    let (y0, y1, y2, y3) = (m(-1), m(0), m(1), m(2));
    let (c1, c2, c3) = (0.5 * (y2 - y0), y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3, 0.5 * (y3 - y0) + 1.5 * (y1 - y2));
    ((c3 * f + c2) * f + c1) * f + y1
}
struct ModDelay { rate: f64, depth_ms: f64, base_ms: f64, fb: f64, spread: f64, mix: f64, voices: usize }
fn mod_delay(chs: &Chs, sr: f64, o: &ModDelay) -> Chs {
    let st = to_stereo(chs); let n = st[0].len();
    let tail_n = if o.fb != 0.0 { js_round(sr * 0.35) as usize } else { 0 }; let big_n = n + tail_n;
    let size = ((o.base_ms + o.depth_ms + 3.0) * sr / 1000.0).ceil() as usize + 8;
    let wet: Chs = st.iter().enumerate().map(|(c, src)| {
        let mut buf = vec![0f32; size]; let mut out = vec![0f32; big_n]; let mut w = 0usize;
        for i in 0..big_n {
            let x = if i < n { src[i] as f64 } else { 0.0 }; let mut acc = 0f64;
            for v in 0..o.voices {
                let phase = (c as f64 * 0.5 * (o.spread / 100.0) + v as f64 * 0.5) % 1.0;
                let lfo = (2.0 * std::f64::consts::PI * (o.rate * i as f64 / sr + phase)).sin();
                let dms = (o.base_ms * (1.0 + v as f64 * 0.18) + o.depth_ms * lfo).max(0.05);
                acc += read_frac(&buf, w as f64 - dms * sr / 1000.0, size);
            }
            let y = acc / o.voices as f64; buf[w] = (x + o.fb * y) as f32; out[i] = y as f32; w = (w + 1) % size;
        }
        out
    }).collect();
    mix_dry_wet(&grow(&st, tail_n), &wet, o.mix)
}
fn chorus_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs { mod_delay(chs, sr, &ModDelay { rate: gp(pm, "rate"), depth_ms: gp(pm, "delay") * 0.45 * (gp(pm, "depth") / 100.0), base_ms: gp(pm, "delay"), fb: 0.0, spread: gp(pm, "spread"), mix: gp(pm, "mix") / 100.0, voices: 2 }) }
fn flanger_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs { mod_delay(chs, sr, &ModDelay { rate: gp(pm, "rate"), depth_ms: gp(pm, "delay") * 0.9 * (gp(pm, "depth") / 100.0), base_ms: gp(pm, "delay"), fb: (gp(pm, "feedback") / 100.0).clamp(-0.95, 0.95), spread: gp(pm, "spread"), mix: gp(pm, "mix") / 100.0, voices: 1 }) }
fn delay_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    let mode = js_round(gp(pm, "mode")) as i64; let st = if mode == 0 { chs.clone() } else { to_stereo(chs) };
    let fb = (gp(pm, "feedback") / 100.0).clamp(0.0, 0.95); let t = js_round(gp(pm, "time") * sr / 1000.0).max(1.0) as usize;
    let max_t = js_round(t as f64 * if mode == 1 { 1.5 } else { 1.0 }) as usize;
    let repeats = if fb < 0.01 { 1 } else { (0.001f64.ln() / fb.ln()).ceil() as usize };
    let tail_n = (js_round(6.0 * sr) as usize).min(max_t * (repeats + 1));
    let n = st[0].len(); let big_n = n + tail_n;
    let lp = (-2.0 * std::f64::consts::PI * gp(pm, "tone").clamp(200.0, 20000.0) / sr).exp(); let mix_v = gp(pm, "mix") / 100.0;
    let nc = st.len();
    let mut bufs: Vec<Vec<f32>> = (0..nc).map(|_| vec![0f32; max_t + 2]).collect();
    let (mut pos, mut lp_s) = (vec![0usize; nc], vec![0f64; nc]);
    let mut out: Chs = (0..nc).map(|_| vec![0f32; big_n]).collect();
    let times: Vec<usize> = (0..nc).map(|c| if mode == 1 && c == 1 { js_round(t as f64 * 1.5) as usize } else { t }).collect();
    for i in 0..big_n {
        let xs: Vec<f64> = st.iter().map(|c| if i < n { c[i] as f64 } else { 0.0 }).collect();
        let rd: Vec<f64> = (0..nc).map(|c| bufs[c][(pos[c] + bufs[c].len() - times[c]) % bufs[c].len()] as f64).collect();
        for c in 0..nc {
            let (mut inp, mut fb_src) = (xs[c], rd[c]);
            if mode == 2 { inp = if c == 0 { (xs[0] + if nc > 1 { xs[1] } else { 0.0 }) * 0.5 } else { 0.0 }; fb_src = rd[1 - c]; }
            lp_s[c] = (1.0 - lp) * fb_src + lp * lp_s[c];
            let l = bufs[c].len(); bufs[c][pos[c]] = (inp + fb * lp_s[c]) as f32; pos[c] = (pos[c] + 1) % l; out[c][i] = rd[c] as f32;
        }
    }
    let dry = grow(&st, tail_n);
    out.iter().enumerate().map(|(c, w)| (0..big_n).map(|i| (dry[c][i] as f64 + w[i] as f64 * mix_v) as f32).collect()).collect()
}
const FDN_BASE: [f64; 8] = [1087.0, 1201.0, 1327.0, 1451.0, 1559.0, 1697.0, 1801.0, 1931.0];
struct Ap { buf: Vec<f32>, i: usize }
fn do_ap(a: &mut Ap, x: f64) -> f64 { let d = a.buf[a.i] as f64; let y = -0.6 * x + d; a.buf[a.i] = (x + 0.6 * y) as f32; a.i = (a.i + 1) % a.buf.len(); y }
fn reverb_fx(chs: &Chs, sr: f64, pm: &Params) -> Chs {
    const M: usize = 8;
    let st = to_stereo(chs); let n = st[0].len();
    let pre = js_round(gp(pm, "predelay") * sr / 1000.0) as usize; let rt = gp(pm, "decay");
    let tail_n = js_round((rt * 1.15 + 0.1) * sr) as usize + pre; let big_n = n + tail_n;
    let scale = (sr / 44100.0) * (0.35 + gp(pm, "size") / 100.0 * 0.95);
    let dl: Vec<usize> = FDN_BASE.iter().map(|d| js_round(d * scale).max(31.0) as usize).collect();
    let mut bufs: Vec<Vec<f32>> = dl.iter().map(|d| vec![0f32; *d]).collect(); let mut pos = [0usize; M];
    let gain: Vec<f64> = dl.iter().map(|d| 10f64.powf(-3.0 * *d as f64 / (rt * 1.2 * sr))).collect();
    let damp = (gp(pm, "damping") / 100.0).clamp(0.0, 0.97) * 0.85; let mut lp_s = [0f64; M];
    let mk = |len: f64| Ap { buf: vec![0f32; js_round(len * sr / 44100.0) as usize], i: 0 };
    let mut aps = [mk(142.0), mk(107.0), mk(379.0)];
    let mut pre_buf = vec![0f32; pre.max(1) + 1]; let mut pp = 0usize;
    let (mut wl, mut wr) = (vec![0f32; big_n], vec![0f32; big_n]);
    let mut v = [0f64; M]; let sgn = [1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, -1.0]; let norm = 1.0 / (M as f64).sqrt();
    for i in 0..big_n {
        let x = if i < n { (st[0][i] as f64 + st[1][i] as f64) * 0.5 } else { 0.0 };
        pre_buf[pp] = x as f32;
        let xd = if pre > 0 { pre_buf[(pp + pre_buf.len() - pre) % pre_buf.len()] as f64 } else { x };
        pp = (pp + 1) % pre_buf.len();
        let mut inp = xd; for a in aps.iter_mut() { inp = do_ap(a, inp); }
        for k in 0..M { let o = bufs[k][pos[k]] as f64; lp_s[k] = (1.0 - damp) * o + damp * lp_s[k]; v[k] = lp_s[k] * gain[k]; }
        let mut h = 1; while h < M { let mut a = 0; while a < M { for b in a..a + h { let (x0, x1) = (v[b], v[b + h]); v[b] = x0 + x1; v[b + h] = x0 - x1; } a += h * 2; } h *= 2; }
        let (mut l, mut r) = (0f64, 0f64);
        for k in 0..M {
            let o = bufs[k][pos[k]] as f64; bufs[k][pos[k]] = (v[k] * norm + inp * sgn[k] * 0.35) as f32; pos[k] = (pos[k] + 1) % dl[k];
            if k % 2 == 0 { l += o * sgn[(k + 3) % M]; } else { r += o * sgn[(k + 5) % M]; }
        }
        wl[i] = (l * 0.5) as f32; wr[i] = (r * 0.5) as f32;
    }
    let hp = biquad(BqType::Hp, gp(pm, "lowcut"), 0.707, 0.0, sr); run_biquad(&mut wl, &hp); run_biquad(&mut wr, &hp);
    let (wdt, mix_v) = (gp(pm, "width") / 100.0, gp(pm, "mix") / 100.0);
    for i in 0..big_n { let m = (wl[i] as f64 + wr[i] as f64) * 0.5; let s = (wl[i] as f64 - wr[i] as f64) * 0.5 * wdt; wl[i] = (m + s) as f32; wr[i] = (m - s) as f32; }
    let dry = grow(&st, tail_n);
    [wl, wr].iter().enumerate().map(|(c, w)| (0..big_n).map(|i| (dry[c][i] as f64 * (1.0 - mix_v * 0.5) + w[i] as f64 * mix_v * 1.6) as f32).collect()).collect()
}

pub fn process_slot(slot: &FxSlot, chs: &Chs, sr: f64) -> Chs {
    let pm = with_defaults(slot.type_, &slot.p);
    match slot.type_ {
        FxType::Gate => gate_fx(chs, sr, &pm), FxType::Compressor => compressor_fx(chs, sr, &pm, Some(&slot.id)), FxType::Eq => eq_fx(chs, sr, &pm),
        FxType::Filter => filter_fx(chs, sr, &pm), FxType::Drive => drive_fx(chs, sr, &pm), FxType::Distortion => distortion_fx(chs, sr, &pm),
        FxType::Chorus => chorus_fx(chs, sr, &pm), FxType::Flanger => flanger_fx(chs, sr, &pm), FxType::Delay => delay_fx(chs, sr, &pm), FxType::Reverb => reverb_fx(chs, sr, &pm),
    }
}
/// transparent safety limiter so a hot chain never clips the output
fn soft_limit(chs: &mut Chs) { for c in chs.iter_mut() { for s in c.iter_mut() { let a = (*s as f64).abs(); if a > 0.9 { *s = ((*s as f64).signum() * (0.9 + 0.1 * ((a - 0.9) / 0.1).tanh())) as f32; } } } }
pub fn process_chain(chs: &Chs, sr: f64, slots: &[FxSlot]) -> Chs {
    let max_len = chs[0].len() + (8.0 * sr) as usize; let mut cur = chs.clone();
    for s in slots { if !s.on { continue; } cur = process_slot(s, &cur, sr); if cur[0].len() > max_len { cur = cur.into_iter().map(|c| c[..max_len].to_vec()).collect(); } }
    soft_limit(&mut cur); cur
}

/// Decoded audio: one `Vec<f32>` per channel.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioBuf { pub channels: Chs, pub sample_rate: f64 }
impl AudioBuf { pub fn len(&self) -> usize { self.channels[0].len() } pub fn duration(&self) -> f64 { self.len() as f64 / self.sample_rate } }

/// region [start, end] (ratios) of `buf` → FX chain → new buffer (`bakeFx` without the cache)
pub fn bake_fx(buf: &AudioBuf, start: f64, end: f64, slots: &[FxSlot]) -> AudioBuf {
    let len = buf.len();
    let rs = (start.clamp(0.0, 0.999) * len as f64).floor().max(0.0) as usize;
    let re = len.min((rs + 1).max((end.max(start + 0.001).min(1.0) * len as f64).floor() as usize));
    let src: Chs = buf.channels.iter().map(|c| c[rs..re].to_vec()).collect();
    AudioBuf { channels: process_chain(&src, buf.sample_rate, slots), sample_rate: buf.sample_rate }
}
