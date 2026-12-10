//! Parses the real SPD-SX fixture and compares every field with the output of the
//! original TypeScript parser (tests/golden/parse_fixture.json).
use core_sx_core::spd::parse_project;
use serde_json::{json, Value};
use std::path::Path;

fn norm(v: Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (k, norm(v))).collect()),
        o => o,
    }
}

#[test]
fn matches_typescript_parser() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixture-spd");
    let p = parse_project(&fixture).unwrap();
    let root = p.root_path.clone();
    let rel = |s: &Option<String>| s.as_ref().map(|x| x.replace(&root, "<ROOT>"));
    let mut v = serde_json::to_value(&p).unwrap();
    v["rootPath"] = json!("<ROOT>");
    v.as_object_mut().unwrap().remove("tempRoot");
    for (i, w) in p.waves.iter().enumerate() {
        if let Some(x) = rel(&w.data_path) { v["waves"][i]["dataPath"] = json!(x); }
        if let Some(x) = rel(&w.source_prm_path) { v["waves"][i]["sourcePrmPath"] = json!(x); }
    }
    for (ki, k) in p.kits.iter().enumerate() {
        v["kits"][ki]["sourcePath"] = json!(k.source_path.replace(&root, "<ROOT>"));
        v["kits"][ki]["rawText"] = json!(k.raw_text.encode_utf16().count());
        for (pi, pad) in k.pads.iter().enumerate() {
            if let Some(x) = rel(&pad.wave_data_path) { v["kits"][ki]["pads"][pi]["waveDataPath"] = json!(x); }
        }
    }
    let gold: Value = serde_json::from_str(&std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/parse_fixture.json")).unwrap()).unwrap();
    let (a, b) = (norm(v), norm(gold));
    for key in ["warnings", "tags", "waves", "kits"] {
        assert_eq!(a[key], b[key], "mismatch in `{}`", key);
    }
    assert_eq!(a, b);
}
