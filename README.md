# Core SX

Editor, MIDI controller and computer instrument for the **Roland SPD-SX** (macOS). 繁體中文說明在下方。

- Edit Kits, pads and waves of an SPD-SX backup (folder or .zip) and sync them back over USB (WAVE MGR mode).
- Trim, fade, pitch, reverse and normalise waves; up to six effects per pad layer; export WAV.
- Play the SPD-SX from your computer: pads with MAIN + SUB layers, any output device, per-pad outputs, monitor output, DAW input through the virtual MIDI port **Core SX**.

Built with **Rust** (`core-sx-core`: parser, DSP, audio engine, MIDI) and **Tauri** with a React UI (`core-sx-app`).

## Install
Download the `.dmg` from the [Releases](../../releases) page, drag **Core SX** to Applications. The app is not code-signed: the first time, right-click it -> **Open**. If macOS still blocks it: `xattr -cr "/Applications/Core SX.app"`.

## Build from source
Needs macOS, [Rust](https://rustup.rs), Node 20+ and the Xcode command-line tools.
```bash
git clone https://github.com/<your-account>/core-sx.git && cd core-sx
cd core-sx-app && npm install
npm run tauri:dev      # run with hot reload
npm run tauri:build    # unsigned .dmg -> target/release/bundle/dmg/
```
Opus files: `brew install opus pkg-config`, then `npm run tauri:dev:opus` / `npm run tauri:build:opus`.
Tests: `cargo test --release -p core-sx-core` and `cd core-sx-app && npm run test:ui`.
Hardware / latency checks: `cargo run --release -p core-sx-cli -- devices` (see `HARDWARE_TEST.md`).

Releasing a new version: see [RELEASING.md](RELEASING.md).

## 繁體中文
Core SX 是給 **Roland SPD-SX** 用的編輯器、MIDI 控制器與電腦演奏工具（macOS）。可編輯並同步 SPD-SX 備份、剪裁與加效果、用電腦演奏（任意輸出裝置、每個 PAD 獨立輸出、監聽輸出、DAW 透過虛擬 MIDI 埠「Core SX」演奏）。
從 [Releases](../../releases) 下載 `.dmg`，拖進「應用程式」；未簽名，第一次請按右鍵 -> 打開。

## License
MIT - see [LICENSE](LICENSE) and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
