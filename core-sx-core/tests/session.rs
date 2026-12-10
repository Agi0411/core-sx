use core_sx_core::models::*;
use core_sx_core::session::*;
use std::time::{Duration, Instant};

#[test]
fn undo_redo_follows_the_editor_rules() {
    let mut h = History::new(0);
    assert!(!h.can_undo() && !h.can_redo() && !h.undo() && !h.redo());
    h.commit(1); h.commit(2); h.commit(3);
    assert_eq!(*h.current(), 3);
    assert!(h.undo() && h.undo()); assert_eq!(*h.current(), 1);
    assert!(h.redo()); assert_eq!(*h.current(), 2);
    h.commit(9); assert!(!h.can_redo(), "a new change clears redo");
    assert!(h.undo()); assert_eq!(*h.current(), 2);
    h.set_without_history(5); assert!(h.undo()); assert_eq!(*h.current(), 1, "live drags add no step");
    // 50-step limit
    let mut h = History::new(0); for i in 1..=80 { h.commit(i); }
    let mut n = 0; while h.undo() { n += 1; } assert_eq!(n, 50); assert_eq!(*h.current(), 30);
    h.reset(7); assert!(!h.can_undo() && *h.current() == 7);
}

fn dev(mode: DeviceMode, connected: bool) -> DeviceStatus { DeviceStatus { connected, root_path: None, volume_path: None, volume_name: None, mode, detected_at: None, reason: None } }

#[test]
fn auto_sync_debounces_and_runs_a_safety_sync() {
    let t0 = Instant::now();
    let mut a = AutoSync::new(true, 10.0);
    assert!(!a.schedule(t0), "nothing is scheduled before the device is ready");
    a.reconfigure(&dev(DeviceMode::AudioMidi, true), "/p", t0); assert!(!a.schedule(t0), "only WAVE_MGR mode syncs");
    a.reconfigure(&dev(DeviceMode::WaveMgr, true), "", t0); assert!(!a.schedule(t0), "needs an open project");
    a.reconfigure(&dev(DeviceMode::WaveMgr, true), "/p", t0);
    assert!(a.schedule(t0));
    assert_eq!(a.tick(t0 + Duration::from_secs(9)), None);
    assert!(a.schedule(t0 + Duration::from_secs(9)), "another edit pushes the sync back");
    assert_eq!(a.tick(t0 + Duration::from_secs(15)), None);
    assert_eq!(a.tick(t0 + Duration::from_secs(19)), Some(SyncTrigger::Debounced));
    assert_eq!(a.tick(t0 + Duration::from_secs(20)), None, "fires once");
    assert_eq!(a.tick(t0 + Duration::from_secs(299)), None);
    assert_eq!(a.tick(t0 + Duration::from_secs(300)), Some(SyncTrigger::Periodic));
    assert_eq!(a.tick(t0 + Duration::from_secs(301)), None);
    a.reconfigure(&dev(DeviceMode::WaveMgr, false), "/p", t0 + Duration::from_secs(302));
    assert_eq!(a.tick(t0 + Duration::from_secs(900)), None, "disconnecting stops the safety sync");
    let mut off = AutoSync::new(false, 1.0); off.reconfigure(&dev(DeviceMode::WaveMgr, true), "/p", t0); assert!(!off.schedule(t0));
    a.add_pending_wave("/b.wav".into()); a.add_pending_wave("/a.wav".into()); a.add_pending_wave("/a.wav".into());
    assert_eq!(a.take_pending_waves().len(), 2); assert!(a.take_pending_waves().is_empty());
}

#[test]
fn poller_reports_only_changes() {
    let vols = tempfile::tempdir().unwrap();
    let none = || Ok(core_sx_core::device::MidiSnapshot { likely_spd: vec![], has_ports: false });
    let mut p = DevicePoller::new();
    assert!(p.tick(Some(vols.path()), none).is_some(), "first reading is always reported");
    assert!(p.tick(Some(vols.path()), none).is_none());
    let spd = || Ok(core_sx_core::device::MidiSnapshot { likely_spd: vec!["SPD-SX".into()], has_ports: true });
    let s = p.tick(Some(vols.path()), spd).unwrap(); assert_eq!(s.mode, DeviceMode::AudioMidi);
    assert!(p.tick(Some(vols.path()), spd).is_none());
    assert_eq!(p.tick(Some(vols.path()), none).unwrap().mode, DeviceMode::Disconnected);
}
