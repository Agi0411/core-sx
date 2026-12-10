# Core SX → Rust port

Order of work (as requested): **1) make every function work, 2) lose nothing, 3) UI last.**
Each ported module is checked against the original TypeScript behaviour:
the parser against a golden file produced by the original `spdParser.ts` on the real SPD-SX fixture,
the file operations by round-trip tests on a copy of that fixture.

Build / test: `cargo test --release` (Rust ≥ 1.75; on Linux `libasound2-dev` is needed for MIDI).

## Status

### Done (crate `core-sx-core`)
| Original (Electron) | Rust | Verified by |
| --- | --- | --- |
| `shared/models.ts` | `models.rs` (same camelCase JSON) | golden test |
| `shared/spdParser.ts` – parse backup, names, tags, waves, kits, pads, warnings | `spd.rs` | **golden test: 26 kits / 443 waves / 16 tags identical to TS output** |
| `replaceNumericTag`, `replaceRolandName`, `encodeRolandName` | `spd.rs` | edit/re-parse tests |
| `main.ts` kit write-back (`applyKitUpdates`), new empty kit, create / delete kit | `project.rs` | tests |
| add wave(s) (`wave:add`, `wave:addMany`), delete wave (in-use guard), add tag (case-insensitive de-dupe) | `project.rs` | tests |
| `project:open` (folder or `.zip`, zip-slip safe), `project:export` (timestamped folder) | `project.rs` | tests |
| `device:syncProject` (kits + waves to the device) | `project.rs` | test |
| USB-mode state machine WAVE_MGR / AUDIO_MIDI / UNKNOWN / DISCONNECTED + change detection | `device.rs` | test |
| `sound:scanLibrary`, `sound:listFiles`, `sound:read`, `sound:readBuiltin`, `wave:read/write` (limits + sanitising) | `sound.rs` | tests |
| `midi.ts` – ports, input/output, **virtual “Core SX” destination**, note / program change / identity request / raw send | `midi.rs` (midir) | builders unit-tested; live ports need a Mac |
| `fx.ts` – 10 effects (gate, compressor, EQ, filter, overdrive, distortion, chorus, flanger, delay, reverb), all presets, parameter specs / mapping / formatting, 6-slot chain, soft limiter, compressor meter, `bakeFx` | `fx.rs` | **golden test: 172 effect cases (defaults + every preset × 4 inputs) + 3 chains + EQ response + knob mapping match the TS engine** |
| Decoding of wav (8/16/24/32-bit, float), aif/aiff, mp3, ogg, flac, m4a/aac | `decode.rs` (hound + symphonia) | tests with files made by ffmpeg (Opus is not supported by symphonia) |
| Instrument mode: `prepareComputerLayer`, `triggerComputerPad` (MAIN + SUB start together), Web-Audio equal-power pan, gain = volume × music volume × velocity, START/END offsets, baked-FX cache, sample-rate conversion, overlapping hits, per-pad channel-pair routing, stereo bus, monitor mix, 128-voice cap | `engine.rs` (`Mixer`, `PadBank`) | offline-render tests (gain, pan, offsets, overlap, routing, monitor, SRC, FX tail) |
| DAW notes on the virtual port (Note-On only), SPD hardware notes, per-pad velocity sensitivity curve, channel filter, MIDI Learn (DAW and hardware / per-kit map) | `engine.rs` | tests |
| Audio device output: device list, any output device incl. BlackHole / Loopback, separate monitor device, per-pad pairs | `audio_out.rs` (cpal, `--features audio-out`) | **compiles; needs a Mac with real devices to test** |
| Undo / redo (50 steps, commit clears redo), auto-sync scheduler (debounce + 5-minute safety sync, WAVE_MGR-only), device poller (1.2 s, reports only changes) | `session.rs` | tests |
| Hardware test harness (`devices`, `check`, `play`, `live` with latency report) | `core-sx-cli` | see `HARDWARE_TEST.md` |
| “MIDI app control” (SPD hardware → select pad / preview, trigger Editor or SPD Pad, MIDI Learn with per-kit map, Program Change → kit) | `app_control.rs` | tests |
| Wave Browser: both search filters, category list, Up/Down and Left/Right navigation, category fallback | `browser.rs` | tests |
| Built-in UI sounds (styles, mp3 → ogg fallback, volume, hover gate) | `ui_sounds.rs` | tests with real mp3 / ogg |
| Pad assignment: assign file, clear layer / pad, reset pads, FX slots, note resolution, kit note sync | `engine.rs` (`PadBank`) | tests |
| All persisted settings (language, theme, fonts, volumes, sensitivities, auto-sync, audio prefs, assignments, learn maps, audio sources / tags, Kit presets: save / apply / overwrite / delete) | `settings.rs` (one atomic JSON file, corrupt-file recovery, unknown keys preserved) | tests |
| `renderEditedBuffer`, `makeEditedBuffer`, fade curves, pitch, normalize, **Reverse (whole waveform mirrored, handles fixed — v1.1.1 fix)**, `encodeWav`, WAV decode | `edit.rs` | **golden test: 48 edit states; encoded WAV bytes identical to the TS encoder** |

### Verified on a Mac so far
34 core tests pass on macOS; audio output opens (buffer 64 / 128 / 256 → 1.3 / 2.7 / 5.3 ms), hits prepare in < 1 ms, no crackles heard with up to 12 overlapping voices; 64-channel BlackHole output opens.

### Still to verify on hardware
1. MIDI input from a controller / the SPD-SX and notes from a DAW into the virtual “Core SX” port (the port opens; no source was connected yet).
2. Per-pad channel pairs on BlackHole — check each pad lands on its own pair in a recorder.
3. Monitor output on a second device.

### Notes
- The old UI also mirrored MAIN's file in top-level `filePath / fileName / sourceId` of an assignment; the Rust model keeps only `main` / `sub` (old saved data still loads, the extra keys are ignored).
- UI-only state (selected pad, selected file, menus, status text, pad-hit flash) is not part of the core; it comes with the UI.

### UI — Tauri + the existing React UI (`core-sx-app/`)
Running on a Mac: project / kit / wave / tag / sync / export, sound library, MIDI (ports, virtual “Core SX”, events), device polling, native dialogs, drag & drop.
Added since: the new UI features (saved themes, personal FX presets, FX copy / paste, UI-sound switch, slider double-click reset, stage mode on key S), **pad playback and library preview in the Rust engine** (any output device, per-pad pairs, monitor), **Rust decoding for every audio format** (Opus with libopus), instant settings (audio output keeps Apply), two more fonts, rounded app icon.
Not yet moved to Rust: the Editor-mode waveform audition (`previewPad`, `previewWave`, `previewEdited`, `triggerEditorPadLayer`) still plays through the web view's Web Audio.
See `core-sx-app/README.md`.
