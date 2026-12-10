//! App-session logic that does not belong to any UI: undo / redo history, the auto-sync scheduler
//! (debounce + 5-minute safety sync) and the device poller (1.2 s, broadcast only on change).
use crate::device::{default_volumes_dir, find_spd_root, status_changed, MidiSnapshot};
use crate::models::{DeviceMode, DeviceStatus};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Undo / redo like the waveform editor: 50 steps each way, committing clears the redo stack.
#[derive(Debug, Clone)]
pub struct History<T: Clone> { current: T, past: Vec<T>, future: Vec<T> }
const HISTORY_LIMIT: usize = 50;
impl<T: Clone> History<T> {
    pub fn new(initial: T) -> Self { Self { current: initial, past: vec![], future: vec![] } }
    pub fn current(&self) -> &T { &self.current }
    pub fn can_undo(&self) -> bool { !self.past.is_empty() }
    pub fn can_redo(&self) -> bool { !self.future.is_empty() }
    /// A user change that is part of the history (`commit`).
    pub fn commit(&mut self, next: T) { self.push_past(self.current.clone()); self.future.clear(); self.current = next; }
    /// Live changes (e.g. while dragging) that must not create a history step.
    pub fn set_without_history(&mut self, next: T) { self.current = next; }
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.past.pop() else { return false };
        self.future.insert(0, self.current.clone()); self.future.truncate(HISTORY_LIMIT);
        self.current = prev; true
    }
    pub fn redo(&mut self) -> bool {
        if self.future.is_empty() { return false }
        let next = self.future.remove(0);
        self.push_past(self.current.clone()); self.current = next; true
    }
    /// Loading another wave starts a fresh history.
    pub fn reset(&mut self, initial: T) { *self = Self::new(initial); }
    fn push_past(&mut self, v: T) { self.past.push(v); if self.past.len() > HISTORY_LIMIT { self.past.remove(0); } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTrigger { Debounced, Periodic }

/// Auto-sync to the SPD-SX: a change schedules a sync after `delay` (new changes push it back);
/// while everything is connected a safety sync also runs every 5 minutes.
#[derive(Debug)]
pub struct AutoSync {
    pub enabled: bool, pub delay: Duration, ready: bool,
    deadline: Option<Instant>, periodic_anchor: Option<Instant>, pending_waves: BTreeSet<PathBuf>,
}
pub const PERIODIC_SYNC: Duration = Duration::from_secs(5 * 60);
impl AutoSync {
    pub fn new(enabled: bool, delay_secs: f64) -> Self { Self { enabled, delay: Duration::from_secs_f64(delay_secs.max(0.0)), ready: false, deadline: None, periodic_anchor: None, pending_waves: BTreeSet::new() } }
    /// sync is possible only with WAVE_MGR mode, a connected device and an open project
    pub fn conditions_ok(&self, device: &DeviceStatus, project_root: &str) -> bool { self.enabled && device.mode == DeviceMode::WaveMgr && device.connected && !project_root.is_empty() }
    /// call whenever the toggle, device, project or delay changes (re-arms the 5-minute timer)
    pub fn reconfigure(&mut self, device: &DeviceStatus, project_root: &str, now: Instant) {
        self.ready = self.conditions_ok(device, project_root);
        self.periodic_anchor = if self.ready { Some(now) } else { None };
    }
    /// returns false (and schedules nothing) when sync is not possible
    pub fn schedule(&mut self, now: Instant) -> bool { if !self.ready { return false } self.deadline = Some(now + self.delay); true }
    pub fn add_pending_wave(&mut self, p: PathBuf) { self.pending_waves.insert(p); }
    pub fn take_pending_waves(&mut self) -> Vec<PathBuf> { std::mem::take(&mut self.pending_waves).into_iter().collect() }
    /// drive from a timer; returns when a sync should run now
    pub fn tick(&mut self, now: Instant) -> Option<SyncTrigger> {
        if let Some(d) = self.deadline { if now >= d { self.deadline = None; return Some(SyncTrigger::Debounced); } }
        if let (true, Some(a)) = (self.ready, self.periodic_anchor) { if now.duration_since(a) >= PERIODIC_SYNC { self.periodic_anchor = Some(now); return Some(SyncTrigger::Periodic); } }
        None
    }
    pub fn cancel(&mut self) { self.deadline = None; }
}

/// MIDI snapshot for device detection (`listMidiPorts` → likely SPD ports).
pub fn midi_snapshot() -> Result<MidiSnapshot, String> {
    let p = crate::midi::MidiManager::list_ports()?;
    Ok(MidiSnapshot { has_ports: !p.inputs.is_empty() || !p.outputs.is_empty(), likely_spd: p.likely_spd })
}

/// Polls the device every 1.2 s; `tick` yields a status only when it changed (the original's `broadcastDeviceStatus`).
pub struct DevicePoller { last: Option<DeviceStatus> }
pub const POLL_INTERVAL: Duration = Duration::from_millis(1200);
impl DevicePoller {
    pub fn new() -> Self { Self { last: None } }
    pub fn tick(&mut self, volumes: Option<&std::path::Path>, midi: impl FnOnce() -> Result<MidiSnapshot, String>) -> Option<DeviceStatus> {
        let next = find_spd_root(volumes, midi);
        let changed = self.last.as_ref().map_or(true, |l| status_changed(l, &next));
        if changed { self.last = Some(next.clone()); Some(next) } else { None }
    }
    pub fn last(&self) -> Option<&DeviceStatus> { self.last.as_ref() }
    /// Background thread: sends changes over `tx` every 1.2 s until the receiver is dropped.
    pub fn spawn(tx: std::sync::mpsc::Sender<DeviceStatus>) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || { let mut p = DevicePoller::new(); loop {
            if let Some(s) = p.tick(default_volumes_dir(), midi_snapshot) { if tx.send(s).is_err() { break; } }
            std::thread::sleep(POLL_INTERVAL);
        } })
    }
}
impl Default for DevicePoller { fn default() -> Self { Self::new() } }
