use core_sx_core::midi::*;
fn main() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut m = MidiManager::new(tx);
    println!("ports: {:?}", MidiManager::list_ports());
    let s = m.set_virtual_port(true);
    println!("virtual: open={} err={:?}", s.virtual_open, s.virtual_error);
    drop(rx);
}
