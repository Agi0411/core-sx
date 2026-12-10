//! “MIDI app control”: what a message from the real SPD-SX does inside the app (port of the hardware handler).
//! Only active when the toggle is on and the device is in AUDIO_MIDI mode; virtual-port (DAW) notes are ignored here.
use crate::engine::PadBank;
use crate::models::{DeviceMode, PadModel};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page { Editor, SpdPad, Midi, Settings }

pub struct Ctx<'a> {
    pub enabled: bool, pub mode: DeviceMode, pub page: Page,
    /// open kit: slot (None = standalone) and its pads
    pub kit_slot: Option<i64>, pub kit_pads: Option<&'a [PadModel]>,
    /// slots of every kit in the project (for Program Change)
    pub kit_slots: &'a [i64],
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlAction {
    None,
    /// MIDI Learn finished; `kit_pad_exists` → also set the kit pad's note and channel (channel − 1)
    Learned { pad: usize, note: i32, channel: u8, kit_pad_exists: bool },
    TriggerSpdPad { pad: usize, velocity: u8 },
    TriggerEditorPad { pad: usize, velocity: u8 },
    /// a pad of the open kit was hit: select it, preview it, open its wave in the editor
    SelectPad { pad_index: i64, wave_id: i64 },
    SelectKit { index: usize, slot: i64 },
}

fn kit_key(slot: Option<i64>) -> String { slot.map(|s| s.to_string()).unwrap_or_else(|| "standalone".into()) }
fn kit_pad_matches(p: &PadModel, note: i32, channel: u8) -> bool {
    p.note_number == note as f64 && (p.midi_channel == -1.0 || p.midi_channel == channel as f64 - 1.0 || p.midi_channel == channel as f64)
}

pub fn handle_message(ctx: &Ctx, bank: &mut PadBank, bytes: &[u8], is_virtual: bool) -> ControlAction {
    if !ctx.enabled || ctx.mode != DeviceMode::AudioMidi || bytes.is_empty() || is_virtual { return ControlAction::None; }
    let status = bytes[0]; let (ty, channel) = (status & 0xf0, (status & 0x0f) + 1);
    let note = bytes.get(1).map(|b| *b as i32).unwrap_or(-1); let raw_vel = bytes.get(2).copied().unwrap_or(0);
    if ty == 0x90 && raw_vel > 0 {
        let key = kit_key(ctx.kit_slot);
        if let Some(pad) = bank.midi_learn_pad.take() {
            let mut map: Vec<i32> = (0..crate::engine::PAD_COUNT).map(|i| bank.learn_maps.get(&key).and_then(|m| m.get(i)).copied().unwrap_or(bank.assignments[i].midi_note)).collect();
            map[pad] = note; bank.learn_maps.insert(key, map);
            bank.assignments[pad].midi_note = note; bank.assignments[pad].midi_channel = Some(channel as i32);
            return ControlAction::Learned { pad, note, channel, kit_pad_exists: ctx.kit_pads.map_or(false, |p| p.get(pad).is_some()) };
        }
        if ctx.page == Page::SpdPad || ctx.page == Page::Editor {
            let learned = bank.learn_maps.get(&key).and_then(|m| m.iter().position(|n| *n == note));
            let hit = learned.or_else(|| if ctx.page == Page::SpdPad {
                bank.assignments.iter().position(|a| a.midi_note == note && a.midi_channel.map_or(true, |c| c == channel as i32))
            } else { ctx.kit_pads.and_then(|pads| pads.iter().position(|p| kit_pad_matches(p, note, channel))) });
            if let Some(pad) = hit {
                let velocity = bank.shape_velocity(pad, raw_vel, false);
                return if ctx.page == Page::SpdPad { ControlAction::TriggerSpdPad { pad, velocity } } else { ControlAction::TriggerEditorPad { pad, velocity } };
            }
        }
        if let Some(pads) = ctx.kit_pads { if let Some(p) = pads.iter().find(|p| kit_pad_matches(p, note, channel)) { return ControlAction::SelectPad { pad_index: p.index, wave_id: p.wave_id }; } }
    }
    if ty == 0xC0 && !ctx.kit_slots.is_empty() {
        let program = bytes.get(1).map(|b| *b as i64).unwrap_or(-1);
        if let Some(index) = ctx.kit_slots.iter().position(|s| *s == program) { return ControlAction::SelectKit { index, slot: program }; }
    }
    ControlAction::None
}
