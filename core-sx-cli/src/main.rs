//! Hardware test harness for the Rust engine.
//!   core-sx-cli devices
//!   core-sx-cli check <SPD-SX folder | backup.zip>
//!   core-sx-cli play <file> [--device NAME] [--buffer FRAMES] [--seconds N]
//!   core-sx-cli live [--assign PAD=FILE]... [--device NAME] [--monitor NAME] [--buffer FRAMES]
//!                    [--perpad] [--pair PAD=N]... [--midi-in INDEX] [--no-virtual]
//! `live` opens the audio device, the virtual "Core SX" MIDI port (DAW) and optionally an SPD-SX input,
//! plays pads on notes and prints how long each hit took to prepare. Press Enter to quit.
use core_sx_core::audio_out::{list_output_devices, AudioOutput};
use core_sx_core::device::{default_volumes_dir, find_spd_root};
use core_sx_core::engine::{MidiAction, PadBank, Routing, PAD_COUNT};
use core_sx_core::midi::{MidiEvent, MidiManager};
use core_sx_core::project::open_project;
use core_sx_core::session::midi_snapshot;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn flag(args: &[String], name: &str) -> Option<String> { args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned() }
fn flags(args: &[String], name: &str) -> Vec<String> { args.iter().enumerate().filter(|(_, a)| *a == name).filter_map(|(i, _)| args.get(i + 1).cloned()).collect() }
fn ms(d: Duration) -> f64 { d.as_secs_f64() * 1000.0 }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("devices") => devices(), Some("check") => check(&args), Some("play") => play(&args), Some("live") => live(&args),
        _ => { eprintln!("{}", include_str!("usage.txt")); 2 }
    };
    std::process::exit(code);
}

fn devices() -> i32 {
    println!("== Audio outputs ==");
    match list_output_devices() {
        Ok(d) if d.is_empty() => println!("(none found)"),
        Ok(d) => for x in d { println!("{} {}  [{} ch, {} Hz]", if x.is_default { "*" } else { " " }, x.name, x.channels, x.sample_rate); },
        Err(e) => println!("error: {e}"),
    }
    println!("\n== MIDI ==");
    match MidiManager::list_ports() {
        Ok(p) => {
            for x in &p.inputs { println!("in  [{}] {}", x.index, x.name); }
            for x in &p.outputs { println!("out [{}] {}", x.index, x.name); }
            if !p.likely_spd.is_empty() { println!("SPD-SX candidates: {}", p.likely_spd.join(", ")); }
        }
        Err(e) => println!("error: {e}"),
    }
    println!("\n== SPD-SX ==");
    let s = find_spd_root(default_volumes_dir(), midi_snapshot);
    println!("mode {:?}, connected {}, {}", s.mode, s.connected, s.reason.or(s.root_path).unwrap_or_default());
    0
}

fn check(args: &[String]) -> i32 {
    let Some(path) = args.get(1) else { eprintln!("usage: core-sx-cli check <folder|zip>"); return 2 };
    match open_project(std::path::Path::new(path)) {
        Ok(p) => {
            println!("root: {}\nkits: {}  waves: {}  tags: {}  warnings: {}", p.root_path, p.kits.len(), p.waves.len(), p.tags.len(), p.warnings.len());
            for k in p.kits.iter().take(5) { println!("  KIT {:03} \"{}\"  level {}  tempo {}", k.slot, k.name, k.level, k.tempo); }
            for w in p.warnings.iter().take(5) { println!("  warning: {w}"); }
            0
        }
        Err(e) => { eprintln!("error: {e}"); 1 }
    }
}

fn start_output(args: &[String], routing: Routing, pairs: [usize; PAD_COUNT]) -> Result<AudioOutput, String> {
    let buffer = flag(args, "--buffer").and_then(|b| b.parse().ok());
    let out = AudioOutput::start(flag(args, "--device").as_deref(), flag(args, "--monitor").as_deref(), routing, pairs, buffer)?;
    let lat = out.buffer_frames.map(|f| format!("{} frames ≈ {:.1} ms", f, f as f64 / out.main_rate as f64 * 1000.0)).unwrap_or_else(|| "device default buffer".into());
    println!("output: {} ch @ {} Hz, buffer {}", out.main_channels, out.main_rate, lat);
    Ok(out)
}

fn play(args: &[String]) -> i32 {
    let Some(file) = args.get(1) else { eprintln!("usage: core-sx-cli play <file>"); return 2 };
    let mut bank = PadBank::new(); bank.assignments[0].main.file_path = Some(file.clone());
    let out = match start_output(args, Routing::Stereo, std::array::from_fn(|i| i)) { Ok(o) => o, Err(e) => { eprintln!("audio error: {e}"); return 1 } };
    let t = Instant::now();
    match bank.trigger_pad(0, 127.0) {
        Ok(layers) => { println!("decoded + prepared in {:.1} ms", ms(t.elapsed())); let d = layers[0].buf.duration(); out.start_voices(Some(0), layers); std::thread::sleep(Duration::from_secs_f64(flag(args, "--seconds").and_then(|s| s.parse().ok()).unwrap_or(d + 0.3))); 0 }
        Err(e) => { eprintln!("error: {e}"); 1 }
    }
}

fn live(args: &[String]) -> i32 {
    let mut bank = PadBank::new();
    for a in flags(args, "--assign") {
        let Some((pad, file)) = a.split_once('=') else { eprintln!("bad --assign {a}"); return 2 };
        match pad.parse::<usize>() { Ok(n) if (1..=PAD_COUNT).contains(&n) => bank.assignments[n - 1].main.file_path = Some(file.to_string()), _ => { eprintln!("PAD must be 1-10 (10 = KICK)"); return 2 } }
    }
    let mut pairs: [usize; PAD_COUNT] = std::array::from_fn(|i| i);
    for p in flags(args, "--pair") { if let Some((pad, n)) = p.split_once('=') { if let (Ok(pad), Ok(n)) = (pad.parse::<usize>(), n.parse::<usize>()) { if (1..=PAD_COUNT).contains(&pad) { pairs[pad - 1] = n.saturating_sub(1); } } } }
    let routing = if args.iter().any(|a| a == "--perpad") { Routing::PerPad } else { Routing::Stereo };
    let out = match start_output(args, routing, pairs) { Ok(o) => o, Err(e) => { eprintln!("audio error: {e}"); return 1 } };
    for i in 0..PAD_COUNT { if bank.assignments[i].main.file_path.is_some() { let t = Instant::now(); match bank.trigger_pad(i, 127.0) { Ok(_) => println!("PAD {} ready ({:.0} ms to load)", i + 1, ms(t.elapsed())), Err(e) => println!("PAD {}: {e}", i + 1) } } }
    let (tx, rx) = mpsc::channel(); let mut midi = MidiManager::new(tx);
    if !args.iter().any(|a| a == "--no-virtual") { let s = midi.set_virtual_port(true); println!("{}", if s.virtual_open { "virtual MIDI port \"Core SX\" is open (DAW → Core SX)".to_string() } else { format!("virtual port failed: {}", s.virtual_error.unwrap_or_default()) }); }
    if let Some(i) = flag(args, "--midi-in").and_then(|v| v.parse::<usize>().ok()) { match midi.open_input(i) { Ok(p) => println!("MIDI input: {}", p.name), Err(e) => eprintln!("MIDI input error: {e}") } }
    println!("Notes: pad N = note {}…{} (KICK = {}). Press Enter to quit.", 36, 44, 45);
    let (qtx, qrx) = mpsc::channel(); std::thread::spawn(move || { let mut s = String::new(); let _ = std::io::stdin().read_line(&mut s); let _ = qtx.send(()); });
    let (mut hits, mut worst) = (0u32, 0f64);
    // --auto SECONDS: retrigger the assigned pads on a timer (no MIDI needed); --seconds N: quit after N s
    let auto: Option<Duration> = flag(args, "--auto").and_then(|v| v.parse::<f64>().ok()).map(|s| Duration::from_secs_f64(s.max(0.05)));
    let limit: Option<Duration> = flag(args, "--seconds").and_then(|v| v.parse::<f64>().ok()).map(Duration::from_secs_f64);
    let (started, mut last_auto, mut cursor) = (Instant::now(), Instant::now() - Duration::from_secs(3600), 0usize);
    let assigned: Vec<usize> = (0..PAD_COUNT).filter(|i| bank.assignments[*i].main.file_path.is_some()).collect();
    loop {
        if qrx.try_recv().is_ok() { break; }
        if limit.map_or(false, |l| started.elapsed() >= l) { break; }
        if let (Some(every), false) = (auto, assigned.is_empty()) {
            if last_auto.elapsed() >= every {
                last_auto = Instant::now(); let pad = assigned[cursor % assigned.len()]; cursor += 1;
                let t = Instant::now();
                if let Ok(layers) = bank.trigger_pad(pad, 100.0) { out.start_voices(Some(pad), layers); let d = ms(t.elapsed()); hits += 1; worst = worst.max(d); println!("PAD {:>2} auto  prepare+start {:.2} ms  (voices {})", pad + 1, d, out.active_voices()); }
            }
        }
        let Ok(ev) = rx.recv_timeout(Duration::from_millis(50)) else { continue };
        let MidiEvent::Message(m) = ev else { continue };
        if m.direction != "in" { continue; }
        let t = Instant::now();
        let action = if m.virtual_ == Some(true) { bank.handle_virtual_midi(&m.bytes) } else { bank.handle_hardware_midi(&m.bytes, "standalone") };
        if let MidiAction::Hit { pad, velocity, .. } = action {
            match bank.trigger_pad(pad, velocity as f64) {
                Ok(layers) => { out.start_voices(Some(pad), layers); let d = ms(t.elapsed()); hits += 1; worst = worst.max(d); println!("PAD {:>2} vel {:>3}  prepare+start {:.2} ms  (voices {})", pad + 1, velocity, d, out.active_voices()); }
                Err(e) => println!("PAD {:>2}: {e}", pad + 1),
            }
        }
    }
    println!("{hits} hits, worst prepare+start {worst:.2} ms"); midi.close_all(); out.stop_all(); 0
}
