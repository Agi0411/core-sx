# Core SX — Tauri app (existing React UI + Rust backend)

The React UI of the original project is reused unchanged; `src/tauri-bridge.ts` implements the old
`window.spd` API with Tauri commands, and `src-tauri/` forwards them to `core-sx-core` (project files,
MIDI, devices, sound library). Nothing of the UI is rewritten.

## 1. One-time setup
```bash
cd core-sx-app
./setup.sh "/path/to/your/ORIGINAL/core-sx"      # the folder that contains src/renderer and public/sounds
```
`setup.sh` copies the UI (`src/renderer`, `src/shared`, `public`, `index.html`), applies two small patches
(`tools/patch_frontend.py`), installs npm packages and generates the app icons from `assets/logo-source.png`.
Needs: Node 20+, Rust (already installed), Xcode command-line tools.

## 2. Run / build
```bash
npm run tauri:dev      # window with hot reload
npm run tauri:build    # unsigned .dmg → ../target/release/bundle/dmg/
```

## 3. What changed compared with the Electron build
| Area | Now |
| --- | --- |
| Open backup | A small question first (“資料夾 / ZIP 檔”), then the native picker — Tauri cannot pick a folder or a zip in one dialog |
| Add sample (“新增 Sample”) | Native multi-file picker; dropping files from Finder onto that dialog is not available (Tauri cannot give drop paths while internal drag & drop works) |
| MIDI, device detection, project / wave / tag / sync / export, sound library | Rust (`core-sx-core`), same JSON as before |
| Built-in UI sounds | Served from the web bundle (`public/sounds`) |
| **Audio playback** | **Still Web Audio inside the web view.** Output-device choice, per-pad channel pairs and the monitor output rely on `setSinkId`, which WKWebView does not provide — they come back when playback moves to the Rust engine (next step) |

## 4. Please test
1. Open a backup folder and a .zip; edit a kit; export; sync with the SPD-SX connected (WAVE MGR).
2. “新增 Sample”: pick files, drop files from Finder.
3. MIDI: virtual port “Core SX” appears in the DAW; notes from the SPD-SX / a controller trigger pads.
4. Internal drag & drop (pads, effects, files onto layers) — needs `"dragDropEnabled": false` on the window in `src-tauri/tauri.conf.json` (already set). Side effect: dropping files from Finder onto the Add-Sample dialog does nothing; use its click-to-pick button.

## 5. New UI features (added by `tools/patch_ui_features.py`, applied by `setup.sh`)
| Request | What it does |
| --- | --- |
| Text has no background | `output` readouts, `.wave-readout`, `.waveform-hint` are transparent; the container supplies the colour (`user-features.css`) |
| Save my own theme colours | Settings → theme panel → **我的配色**: type a name, **儲存目前配色**; click to apply, ✕ to delete; same name overwrites |
| Double-click a slider to reset | Every slider has a default (`data-default`): fades, curves, zoom, MAIN / SUB volume and pan, pad level / pan, music / UI-sound volume, pad sensitivity, pixel size. Knobs, EQ nodes and fields already did |
| Personal FX presets | FX panel → **預設 ▾** → *儲存為我的預設…*; your presets are listed under the built-in ones; *刪除我的預設* removes one |
| Copy FX parameters | **複製參數** / **貼上參數** in the FX panel (and in the slot's right-click menu); paste only into the same effect type; works across pads / MAIN / SUB |
| UI sounds on / off | Settings → **介面音效** switch (next to the volume). Takes effect immediately and is remembered — switch it off before a show |

Tests: `npm run test:ui` (logic + DOM smoke test with jsdom).
Note: these lists are stored in the web view's local storage. `tauri dev` and the built `.app` have different storage, so presets saved in one do not appear in the other.

## 6. Playback, settings and fonts (added by `tools/patch_ui_audio.py` and `tools/patch_ui_playback.py`)
| Item | What it does now |
| --- | --- |
| Pad hits, source-list preview | Played by the **Rust engine** (not the web view): any output device, per-pad outputs, monitor, low latency. The settings page lists **every** CoreAudio output device (also BlackHole etc.) |
| All audio formats | Decoding (waveform, durations, playback) is done in Rust: WAV, AIFF, MP3, OGG, FLAC, M4A/AAC, WebM(Vorbis). **Opus** (`.opus`, WebM/Ogg Opus) needs libopus: `brew install opus pkg-config`, then `npm run tauri:dev:opus` / `npm run tauri:build:opus`. Without it Opus files fall back to the web view's decoder |
| Arrow keys in the source list | Up / Down stay inside the list that is on screen (selected category or search result) — they no longer jump to another category |
| Settings | Everything applies **instantly**; there is no Apply button any more. **Audio output** keeps an explicit **套用** button (it re-opens the device) |
| MIDI monitor / audio settings page | Their long lists scroll inside their own box; the page no longer shrinks |
| Stage mode | Button **舞台模式 · S** on the SPD Pad page; key **S** toggles it (not while typing, ⌘S still saves a Kit). On = all UI sounds off |
| Fonts | Settings → font: **俐方體 11 號（像素中文）**, **台北黑體** and **源泉圓體** (TW, Regular + Bold) added (all OFL, see `THIRD_PARTY_FONTS.md`) |
| App icon | `tools/app-icon.png` — rounded, lit version of the original logo; `setup.sh` runs `tauri icon` on it |

Tests: `npm run test:ui` (logic, decoding, DOM) · `cargo test --release -p core-sx-core [--features opus]` (engine, decoder, payloads).
