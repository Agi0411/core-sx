//! JSON that reaches the React UI must keep the field names of the original Electron build.
use core_sx_core::midi::*;
use core_sx_core::models::*;
use serde_json::json;

#[test]
fn midi_and_device_json_shapes() {
    let m = MidiMessageLog { direction: "in", delta_time: 0.5, bytes: vec![0x90, 60, 100], hex: "90 3C 64".into(), port: Some(MidiPortInfo { index: 1, name: "SPD-SX".into() }), virtual_: Some(true) };
    assert_eq!(serde_json::to_value(&m).unwrap(), json!({"direction":"in","deltaTime":0.5,"bytes":[144,60,100],"hex":"90 3C 64","port":{"index":1,"name":"SPD-SX"},"virtual":true}));
    let m2 = MidiMessageLog { virtual_: None, port: None, ..m };
    let v = serde_json::to_value(&m2).unwrap(); assert!(v.get("virtual").is_none() && v.get("port").is_none());
    let s = MidiStatus { input_open: true, ..Default::default() };
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!((v["inputOpen"].clone(), v["outputOpen"].clone(), v["virtualOpen"].clone()), (json!(true), json!(false), json!(false)));
    for (mode, text) in [(DeviceMode::WaveMgr, "WAVE_MGR"), (DeviceMode::AudioMidi, "AUDIO_MIDI"), (DeviceMode::Unknown, "UNKNOWN"), (DeviceMode::Disconnected, "DISCONNECTED")] {
        assert_eq!(serde_json::to_value(mode).unwrap(), json!(text));
    }
    let d = DeviceStatus { connected: true, root_path: Some("/r".into()), volume_path: None, volume_name: Some("V".into()), mode: DeviceMode::WaveMgr, detected_at: None, reason: None };
    assert_eq!(serde_json::to_value(&d).unwrap(), json!({"connected":true,"rootPath":"/r","volumeName":"V","mode":"WAVE_MGR"}));
    let p = MidiPorts { inputs: vec![MidiPortInfo { index: 0, name: "a".into() }], outputs: vec![], likely_spd: vec!["SPD-SX".into()] };
    assert_eq!(serde_json::to_value(&p).unwrap(), json!({"inputs":[{"index":0,"name":"a"}],"outputs":[],"likelySpd":["SPD-SX"]}));
}
