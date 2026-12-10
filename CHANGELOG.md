# Changelog

## 2.0.0

Core SX is now a **Rust** application with a **Tauri** window (instead of Electron). The user interface is the same React UI as before.

### Changed
- **Rust core** (`core-sx-core`): SPD-SX backup parser, kit / wave / tag editing, export and device sync, MIDI, the effect engine (10 effects), the waveform edit pipeline and the pad-playback engine are all native Rust code. The parser, effects and edit pipeline are verified against the original TypeScript implementation with golden-file tests.
- **Pad playback in Rust** (CoreAudio): any output device (also BlackHole / Loopback), per-pad output pairs, monitor output, low latency (buffer 64 / 128 / 256 frames). The settings page now lists **every** system output device.
- **Every audio format** is decoded in Rust: WAV, AIFF, MP3, OGG, FLAC, M4A/AAC, WebM; Opus with an optional build (`--features opus`, needs libopus).
- **Settings apply instantly**; only the audio output keeps an explicit Apply button.
- Much smaller download and memory use than the Electron build.

### Added
- **Stitch v2 workflow UI & game styles**: cleaner single-page workspace layout plus five UI styles and matching color presets (*GTA 6*, *Monster Hunter Wild*, *Pokemon*, *Devil May Cry*, and *Final Fantasy 7 Rebirth*).
- **Standalone TAMA RW200 Metronome & Setlists**: dedicated page and toolbar song switcher with 1/4, 1/8, triplet, and 1/16 subdivisions, Sound 1 / Sound 2 (pitch & volume), multi-setlist switching with JSON export/import, decimal BPM up to `0.01`, independent audio device/channel routing, PAD trigger mapping (`toggle`, `previous`, `next`), and Logic Pro–style vertical per-digit BPM scrubbing (`100` / `10` / `1` / `0.1` / `0.01`) with automatic carry and borrow.
- **External MIDI controller support**: auto-prioritizes saved port → SPD-SX → external MIDI controllers over IAC, with live pad triggering, MIDI Learn, and configurable note mapping.
- **SPD Pad kit folder export & import**: portable kit folders with audio assets and manifest metadata, automatic filename relinking on import, and interactive resolve/skip handling for missing samples.
- **Navigation layout & macOS Glass Dock** (*Settings → General*): fixed-left top tabs to prevent horizontal tab jumps across pages, or a floating 4-edge macOS Dock (`Bottom`, `Top`, `Left`, `Right`) with auto-hide edge sensors and visible grip handles (`Top` uses auto-hide).
- **Cursor-centered Dual-Ring Radial Assign Wheel**: dragging an audio source opens a 10-sector (`PAD 1–9` + `KICK`) dual-ring wheel centered at the cursor without text selection; configurable in *Settings → General* (enable/disable and swap `MAIN`/`SUB` inner vs outer ring).
- **My themes**: save your own theme colours under a name, re-apply or delete them.
- **Personal FX presets** and **copy / paste effect parameters** (also between pads and layers).
- **UI sounds on / off** switch and a **stage mode** button on the SPD Pad page (key **S**) that silences all UI sounds for a show.
- **Double-click any slider** to reset it to its default.
- Fonts: **俐方體 11 號 (Cubic 11)**, **台北黑體 (Taipei Sans TC)** and **源泉圓體 (GenSen Rounded TW)**.
- New rounded app icon with light and depth.
- `core-sx-cli` — a command-line harness (`devices`, `check`, `play`, `live`) for testing the engine and measuring latency on real hardware.

### Fixed
- With Reverse on, the whole waveform is mirrored and stays in place; the START / END handles trim it (the waveform no longer moves with the handle).
- The MIDI monitor and the audio settings no longer make the whole page shrink as their lists grow.
- Arrow keys in the source list stay inside the category / search result that is on screen.
- Effect bake cache could play stale audio after changing a fade.
- Text readouts no longer draw their own background.

### Known limitations
- The app is not code-signed: right-click → Open the first time.
- The Editor page's waveform audition still plays through the web view's audio (it does not follow the output-device setting).
- Dropping files from Finder onto the "Add sample" dialog is not available (use its file picker).
- Opus needs `brew install opus pkg-config` and a build with `--features opus`.
- Theme and FX-preset lists are stored per app profile: `tauri dev` and the installed app keep separate lists.

## Earlier releases (Electron)

### 1.1.0

### Added
- **Effects per layer.** Every PAD's MAIN and SUB can carry up to six effects: noise gate, compressor, channel EQ (with response curve), filter, overdrive, distortion, chorus, flanger, delay and reverb — in a Logic-style insert rack with presets, drag-to-reorder and bypass. Effects are baked ahead of time, so playback latency is the same as without them; exported WAVs include them.
- **Audio output.** Choose any system output device (including virtual devices such as BlackHole / Loopback for Logic Pro), with a quick picker in the SPD Pad toolbar and a full *Settings → Audio output* page. Optional per-PAD channel-pair routing on multi-channel devices.
- **Play from a DAW.** Core SX creates a virtual MIDI destination called “Core SX”; notes sent to it (Logic Pro External Instrument, any DAW) play the Instrument-mode pads — with or without an SPD-SX connected, on any page, with velocity shaping, MIDI Learn from the DAW, and a note map in Settings. The window no longer throttles when it is behind your DAW.
- **Monitor output.** Every pad hit can also be played through a second device while the main output feeds a DAW.
- **New app icon** and a script to regenerate every icon size from one source logo (`npm run icons`).
- Waveform editor: Logic-style fade handles and curves, waveform mirrors when Reverse is on, zoom with pan, keyboard and double-click editing of values.
- Cascading context menus that open on hover; "?" help buttons instead of inline instructions.
- Layouts that fit the window without scrolling (density levels, then scaling), including at large text sizes.
- Complete translations (English, 日本語, 한국어) for every UI string.

### Fixed
- Clicking PAD 2 right after PAD 1 could play PAD 1's sound on the first hit.
- Start / End handles could get stuck after toggling Reverse.
- MAIN and SUB of a pad did not start at the same instant.
- PAD assignments were never saved between sessions.
- Fade values were displayed in the wrong unit; fade curve dragging accelerated.
- Zoom made the trim handles drift away from the waveform.

### Changed
- Redesigned PAD cards, waveform editor, title bar, wave browser and settings pages; the title bar now shows the version from `package.json`.
