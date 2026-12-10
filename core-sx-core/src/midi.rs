//! Port of `midi.ts` (RtMidi) on top of `midir`: port listing, input / output, the virtual
//! "Core SX" destination for DAWs, and the message builders. Events are delivered through a
//! channel so any front end (Tauri, egui, CLI) can consume them.
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use regex::Regex;
use serde::Serialize;
use std::sync::{mpsc::Sender, Arc, Mutex};

/// Name of the virtual MIDI destination other apps (Logic Pro, Ableton, …) can send notes to.
pub const VIRTUAL_PORT_NAME: &str = "Core SX";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MidiPortInfo { pub index: usize, pub name: String }
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MidiPorts { pub inputs: Vec<MidiPortInfo>, pub outputs: Vec<MidiPortInfo>, pub likely_spd: Vec<String> }
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MidiStatus {
    pub input_open: bool, pub output_open: bool, pub virtual_open: bool,
    #[serde(skip_serializing_if = "Option::is_none")] pub virtual_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub virtual_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub input_port: Option<MidiPortInfo>,
    #[serde(skip_serializing_if = "Option::is_none")] pub output_port: Option<MidiPortInfo>,
}
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MidiMessageLog {
    pub direction: &'static str, pub delta_time: f64, pub bytes: Vec<u8>, pub hex: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub port: Option<MidiPortInfo>,
    #[serde(rename = "virtual", skip_serializing_if = "Option::is_none")] pub virtual_: Option<bool>,
}
#[derive(Debug, Clone)]
pub enum MidiEvent { Message(MidiMessageLog), Status(MidiStatus) }

// ---------- pure helpers (unit-tested) ----------
pub fn format_hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ") }
fn clamp_round(v: f64, lo: f64, hi: f64) -> u8 { (v + 0.5).floor().clamp(lo, hi) as u8 }
pub fn program_change_bytes(channel: f64, program: f64) -> [u8; 2] { [0xC0 | (clamp_round(channel, 1.0, 16.0) - 1), clamp_round(program, 0.0, 127.0)] }
pub fn note_on_bytes(channel: f64, note: f64, velocity: f64) -> [u8; 3] { [0x90 | (clamp_round(channel, 1.0, 16.0) - 1), clamp_round(note, 0.0, 127.0), clamp_round(velocity, 0.0, 127.0)] }
pub fn note_off_bytes(channel_byte_on: u8, note: u8) -> [u8; 3] { [0x80 | (channel_byte_on & 0x0f), note, 0] }
pub fn identity_request_bytes(device_id: f64) -> [u8; 6] { [0xF0, 0x7E, clamp_round(device_id, 16.0, 31.0), 0x06, 0x01, 0xF7] }
pub fn is_likely_spd(name: &str) -> bool { Regex::new(r"(?i)SPD[- ]SX|SPD[- ]SX SE|SPD[- ]SX Special|Roland SPD").unwrap().is_match(name) }

type Shared<T> = Arc<Mutex<T>>;

pub struct MidiManager {
    tx: Sender<MidiEvent>,
    input: Option<MidiInputConnection<()>>,
    output: Shared<Option<MidiOutputConnection>>,
    virtual_in: Option<MidiInputConnection<()>>,
    virtual_error: Option<String>,
    input_port: Option<MidiPortInfo>,
    output_port: Shared<Option<MidiPortInfo>>,
}

impl MidiManager {
    pub fn new(tx: Sender<MidiEvent>) -> Self {
        Self { tx, input: None, output: Arc::new(Mutex::new(None)), virtual_in: None, virtual_error: None, input_port: None, output_port: Arc::new(Mutex::new(None)) }
    }

    pub fn list_ports() -> Result<MidiPorts, String> {
        let mi = MidiInput::new("core-sx-probe-in").map_err(|e| e.to_string())?;
        let mo = MidiOutput::new("core-sx-probe-out").map_err(|e| e.to_string())?;
        // our own virtual destination also shows up as an input port — hide it so it cannot be opened by mistake
        let inputs: Vec<MidiPortInfo> = mi.ports().iter().enumerate().filter_map(|(index, p)| mi.port_name(p).ok().map(|name| MidiPortInfo { index, name }))
            .filter(|p| p.name != VIRTUAL_PORT_NAME).collect();
        let outputs: Vec<MidiPortInfo> = mo.ports().iter().enumerate().filter_map(|(index, p)| mo.port_name(p).ok().map(|name| MidiPortInfo { index, name })).collect();
        let mut likely: Vec<String> = vec![];
        for n in inputs.iter().chain(outputs.iter()).map(|p| &p.name).filter(|n| is_likely_spd(n)) { if !likely.contains(n) { likely.push(n.clone()); } }
        Ok(MidiPorts { inputs, outputs, likely_spd: likely })
    }

    pub fn status(&self) -> MidiStatus {
        MidiStatus {
            input_open: self.input.is_some(), output_open: self.output.lock().unwrap().is_some(), virtual_open: self.virtual_in.is_some(),
            virtual_name: self.virtual_in.as_ref().map(|_| VIRTUAL_PORT_NAME.to_string()), virtual_error: self.virtual_error.clone(),
            input_port: self.input_port.clone(), output_port: self.output_port.lock().unwrap().clone(),
        }
    }
    fn emit_status(&self) { let _ = self.tx.send(MidiEvent::Status(self.status())); }

    fn make_callback(tx: Sender<MidiEvent>, port: MidiPortInfo, is_virtual: bool) -> impl FnMut(u64, &[u8], &mut ()) + Send + 'static {
        let mut last: Option<u64> = None;
        move |stamp_us, message, _| {
            let delta = last.map(|l| stamp_us.saturating_sub(l) as f64 / 1e6).unwrap_or(0.0);
            last = Some(stamp_us);
            let _ = tx.send(MidiEvent::Message(MidiMessageLog { direction: "in", delta_time: delta, bytes: message.to_vec(), hex: format_hex(message), port: Some(port.clone()), virtual_: if is_virtual { Some(true) } else { None } }));
        }
    }

    pub fn open_input(&mut self, port_index: usize) -> Result<MidiPortInfo, String> {
        self.close_input();
        let mut mi = MidiInput::new("core-sx-in").map_err(|e| e.to_string())?;
        mi.ignore(Ignore::None);   // ignoreTypes(false,false,false): SysEx, clock and active sensing are delivered
        let ports = mi.ports();
        let port = ports.get(port_index).ok_or_else(|| format!("找不到 MIDI Input 埠 {}", port_index))?;
        let info = MidiPortInfo { index: port_index, name: mi.port_name(port).map_err(|e| e.to_string())? };
        let conn = mi.connect(port, "core-sx-in", Self::make_callback(self.tx.clone(), info.clone(), false), ()).map_err(|e| e.to_string())?;
        self.input = Some(conn); self.input_port = Some(info.clone());
        self.emit_status();
        Ok(info)
    }

    pub fn open_output(&mut self, port_index: usize) -> Result<MidiPortInfo, String> {
        self.close_output();
        let mo = MidiOutput::new("core-sx-out").map_err(|e| e.to_string())?;
        let ports = mo.ports();
        let port = ports.get(port_index).ok_or_else(|| format!("找不到 MIDI Output 埠 {}", port_index))?;
        let info = MidiPortInfo { index: port_index, name: mo.port_name(port).map_err(|e| e.to_string())? };
        let conn = mo.connect(port, "core-sx-out").map_err(|e| e.to_string())?;
        *self.output.lock().unwrap() = Some(conn); *self.output_port.lock().unwrap() = Some(info.clone());
        self.emit_status();
        Ok(info)
    }

    pub fn close_input(&mut self) {
        if let Some(c) = self.input.take() { c.close(); self.input_port = None; self.emit_status(); }
    }
    pub fn close_output(&mut self) {
        let had = self.output.lock().unwrap().take().is_some();
        if had { *self.output_port.lock().unwrap() = None; self.emit_status(); }
    }

    /// Creates (or removes) the virtual MIDI destination "Core SX". Notes sent to it play the Instrument-mode pads.
    pub fn set_virtual_port(&mut self, enabled: bool) -> MidiStatus {
        if enabled && self.virtual_in.is_none() {
            match Self::create_virtual(self.tx.clone()) {
                Ok(c) => { self.virtual_in = Some(c); self.virtual_error = None; }
                Err(e) => { self.virtual_in = None; self.virtual_error = Some(e); }
            }
        } else if !enabled {
            if let Some(c) = self.virtual_in.take() { c.close(); }
            self.virtual_error = None;
        }
        self.emit_status();
        self.status()
    }

    #[cfg(unix)]
    fn create_virtual(tx: Sender<MidiEvent>) -> Result<MidiInputConnection<()>, String> {
        use midir::os::unix::VirtualInput;
        let mut v = MidiInput::new("core-sx-virtual").map_err(|e| e.to_string())?;
        v.ignore(Ignore::All);     // notes / CC / program change only — no SysEx, clock or active sensing
        let info = MidiPortInfo { index: usize::MAX, name: VIRTUAL_PORT_NAME.to_string() };
        v.create_virtual(VIRTUAL_PORT_NAME, Self::make_callback(tx, info, true), ()).map_err(|e| e.to_string())
    }
    #[cfg(not(unix))]
    fn create_virtual(_tx: Sender<MidiEvent>) -> Result<MidiInputConnection<()>, String> { Err("此平台不支援建立虛擬 MIDI 埠".into()) }

    pub fn send(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        let mut guard = self.output.lock().unwrap();
        let out = guard.as_mut().ok_or_else(|| "尚未開啟 MIDI Output。".to_string())?;
        out.send(message).map_err(|e| e.to_string())?;
        let _ = self.tx.send(MidiEvent::Message(MidiMessageLog { direction: "out", delta_time: 0.0, bytes: message.to_vec(), hex: format_hex(message), port: self.output_port.lock().unwrap().clone(), virtual_: None }));
        Ok(message.to_vec())
    }
    pub fn send_program_change(&self, channel: f64, program: f64) -> Result<Vec<u8>, String> { self.send(&program_change_bytes(channel, program)) }
    pub fn send_identity_request(&self, device_id: f64) -> Result<Vec<u8>, String> { self.send(&identity_request_bytes(device_id)) }

    /// Note-on now, note-off after 60 ms (like the original `setTimeout`).
    pub fn send_note(&self, channel: f64, note: f64, velocity: f64) -> Result<(), String> {
        let on = note_on_bytes(channel, note, velocity);
        self.send(&on)?;
        if on[2] > 0 {
            let (out, port, tx) = (self.output.clone(), self.output_port.clone(), self.tx.clone());
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(60));
                let off = note_off_bytes(on[0], on[1]);
                if let Some(o) = out.lock().unwrap().as_mut() {
                    if o.send(&off).is_ok() {
                        let _ = tx.send(MidiEvent::Message(MidiMessageLog { direction: "out", delta_time: 0.0, bytes: off.to_vec(), hex: format_hex(&off), port: port.lock().unwrap().clone(), virtual_: None }));
                    }
                }
            });
        }
        Ok(())
    }

    pub fn close_all(&mut self) { self.close_input(); self.close_output(); self.set_virtual_port(false); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn message_builders_match_the_original_clamping() {
        assert_eq!(format_hex(&[0x90, 0x3c, 0x7f]), "90 3C 7F");
        assert_eq!(program_change_bytes(1.0, 5.0), [0xC0, 5]);
        assert_eq!(program_change_bytes(99.0, 200.0), [0xCF, 127]);
        assert_eq!(program_change_bytes(0.0, -4.0), [0xC0, 0]);
        assert_eq!(note_on_bytes(10.0, 36.0, 110.0), [0x99, 36, 110]);
        assert_eq!(note_on_bytes(1.0, 300.0, 300.0), [0x90, 127, 127]);
        assert_eq!(note_off_bytes(0x99, 36), [0x89, 36, 0]);
        assert_eq!(identity_request_bytes(0x10 as f64), [0xF0, 0x7E, 0x10, 0x06, 0x01, 0xF7]);
        assert_eq!(identity_request_bytes(3.0)[2], 0x10);
        assert_eq!(identity_request_bytes(99.0)[2], 0x1f);
    }
    #[test]
    fn spd_port_names_are_recognised() {
        for n in ["SPD-SX", "SPD SX SE", "Roland SPD-SX Special", "SPD-SX MIDI 1"] { assert!(is_likely_spd(n), "{n}"); }
        for n in ["IAC Driver Bus 1", "Core SX", "Launchpad"] { assert!(!is_likely_spd(n), "{n}"); }
    }
    #[test]
    fn manager_without_ports_is_closed_and_send_fails() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let m = MidiManager::new(tx);
        let s = m.status();
        assert!(!s.input_open && !s.output_open && !s.virtual_open);
        assert_eq!(m.send(&[0x90, 60, 100]).unwrap_err(), "尚未開啟 MIDI Output。");
    }
}
