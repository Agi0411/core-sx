# Testing the Rust engine on your Mac

The development sandbox has no audio or MIDI hardware, so everything that touches a device
(`audio_out`, `midi`) is compiled but not yet heard. This checklist does that on a real Mac.

## 1. Build
```bash
curl https://sh.rustup.rs -sSf | sh        # once; then restart the terminal
cd core-sx-rs
cargo test --release                       # all 34 tests should pass
cargo build --release -p core-sx-cli
```

## 2. See what the engine finds
```bash
./target/release/core-sx-cli devices
```
Expect your speakers / interface / BlackHole under *Audio outputs*, the SPD-SX (and "Core SX" once `live` runs) under *MIDI*.

## 3. Latency and routing
```bash
# one sound, small buffer (try 64 / 128 / 256 — lower = less latency, more risk of crackles)
./target/release/core-sx-cli play ~/Desktop/kick.wav --buffer 128

# live: pads 1 and 10 (KICK) on notes 36 and 45 from a DAW or the SPD-SX
./target/release/core-sx-cli live --assign 1=~/Desktop/snare.wav --assign 10=~/Desktop/kick.wav \
    --buffer 128 --midi-in 0
```
In Logic / any DAW send notes to the MIDI destination **Core SX**. Each hit prints
`prepare+start x ms` — it should stay well under 1 ms after the first load.
Per-pad outputs on an interface with ≥ 4 outputs: add `--perpad --pair 1=1 --pair 10=2`
(pad → output pair number) and check each pad comes out of its own pair.
Monitor mix on a second device: add `--monitor "MacBook Pro Speakers"`.

## 4. What to report back
- the line `output: … buffer …` (channels, rate, frames ≈ ms)
- any crackles at a given `--buffer` value, and for how long you played
- whether notes from the SPD-SX **and** from the DAW both trigger the right pads
- whether the "Core SX" virtual port shows up in your DAW
