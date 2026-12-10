#!/usr/bin/env bash
# Copies the existing React UI from the original Core SX project and adapts it for Tauri.
#   ./setup.sh "/path/to/original/core-sx"
set -euo pipefail
SRC="${1:?usage: ./setup.sh /path/to/original/core-sx}"
cd "$(dirname "$0")"
[ -f "$SRC/src/renderer/main.tsx" ] || { echo "Not a Core SX project: $SRC"; exit 1; }
rm -rf src/renderer src/shared public
mkdir -p src
cp -R "$SRC/src/renderer" src/renderer
cp -R "$SRC/src/shared" src/shared
cp -R "$SRC/public" public
cp "$SRC/index.html" index.html
cp "$SRC/tsconfig.json" tsconfig.json
[ -f "$SRC/assets/logo-source.png" ] && cp "$SRC/assets/logo-source.png" tools/logo-source.png
python3 tools/patch_frontend.py
cp ui-features/userFeatures.ts ui-features/UserFeatureViews.tsx ui-features/decodeAny.ts ui-features/user-features.css src/renderer/
python3 tools/patch_ui_features.py
python3 tools/patch_ui_audio.py
python3 tools/patch_ui_playback.py
mkdir -p public/fonts && cp fonts/* public/fonts/
cp tools/global.d.ts src/shared/global.d.ts
npm install
npx tauri icon tools/app-icon.png   # rounded, lit icon (tools/make_icon.py rebuilds it from the original logo)
echo "Ready. Run:  npm run tauri:dev   (or)   npm run tauri:build"
