#!/usr/bin/env bash
# Builds the macOS app (.dmg) and, with --publish, tags the version and creates the GitHub release.
#   ./core-sx-app/release.sh 2.0.0                  build only (tests + version bump + dmg)
#   ./core-sx-app/release.sh 2.0.0 --publish        … then commit, tag v2.0.0, push and create the GitHub release
#   options: --opus (build with Opus support, needs `brew install opus pkg-config`) · --dry-run (print what would happen)
set -euo pipefail
VER="${1:-}"; shift || true
PUBLISH=0; OPUS=0; DRY=0
for a in "$@"; do case "$a" in --publish) PUBLISH=1;; --opus) OPUS=1;; --dry-run) DRY=1;; *) echo "unknown option $a"; exit 2;; esac; done
[[ "$VER" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || { echo "usage: $0 MAJOR.MINOR.PATCH [--publish] [--opus] [--dry-run]"; exit 2; }

ROOT="$(cd "$(dirname "$0")/.." && pwd)"; cd "$ROOT"
run() { echo "+ $*"; if [ "$DRY" = 0 ]; then "$@"; fi; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "missing tool: $1"; exit 1; }; }
need node; need npm; need cargo; need python3
[ "$PUBLISH" = 1 ] && { need git; need gh; [ "$DRY" = 1 ] || gh auth status >/dev/null 2>&1 || { echo "run 'gh auth login' first"; exit 1; }; }
[ -d core-sx-app/src/renderer ] || { echo "core-sx-app/src/renderer is missing — run core-sx-app/setup.sh first (or copy the UI in)"; exit 1; }

[ -d core-sx-app/node_modules ] || { echo "installing npm packages (first run)…"; ( cd core-sx-app && run npm install ); }

echo "== 1/5 version → $VER"
if [ "$DRY" = 1 ]; then python3 core-sx-app/tools/bump_version.py "$VER" --dry-run; else python3 core-sx-app/tools/bump_version.py "$VER"; fi
grep -Eq "^## ${VER}([[:space:]]|$)" CHANGELOG.md || { echo "CHANGELOG.md needs a '## $VER' section (it becomes the release notes)"; exit 1; }

echo "== 2/5 tests"
run cargo test --release -p core-sx-core
( cd core-sx-app && run npm run test:ui )

echo "== 3/5 build the app"
if [ "$OPUS" = 1 ]; then ( cd core-sx-app && run npm run tauri:build:opus ); else ( cd core-sx-app && run npm run tauri:build ); fi

echo "== 4/5 locate the .dmg"
DMG=""
if [ "$DRY" = 0 ]; then
  DMG="$(ls -t target/release/bundle/dmg/*"_${VER}_"*.dmg 2>/dev/null | head -1 || true)"
  [ -n "$DMG" ] || { echo "no .dmg for $VER found under target/release/bundle/dmg"; exit 1; }
  shasum -a 256 "$DMG" | tee "$DMG.sha256"
  echo "built: $DMG ($(du -h "$DMG" | cut -f1))"
else echo "(dry run) target/release/bundle/dmg/Core SX_${VER}_*.dmg"; fi

echo "== 5/5 publish"
if [ "$PUBLISH" = 0 ]; then if [ -n "$DMG" ]; then echo "Not publishing (add --publish). Test the app first:  open \"$DMG\""; else echo "Not publishing (add --publish)."; fi; exit 0; fi
NOTES="$(mktemp -t core-sx-notes.XXXXXX)"; awk -v v="$VER" '$0 ~ "^## "v"([ ]|$)"{f=1;next} /^## /{if(f)exit} f' CHANGELOG.md > "$NOTES"
cat >> "$NOTES" <<'TXT'

---
**Install:** open the `.dmg` and drag Core SX to Applications. The app is not code-signed: the first time, right-click it → Open. If macOS still blocks it, run `xattr -cr "/Applications/Core SX.app"`.
TXT
echo "---- release notes ----"; cat "$NOTES"; echo "-----------------------"
git status --short | head -20
if [ "$DRY" = 0 ]; then read -r -p "Commit, tag v$VER, push and create the release? [y/N] " ok; [ "$ok" = y ] || { echo "stopped"; exit 0; }; fi
run git add -A
run git commit -m "Release v$VER"
run git tag -a "v$VER" -m "Core SX $VER"
run git push origin HEAD --follow-tags
run gh release create "v$VER" "$DMG" "$DMG.sha256" --title "Core SX v$VER" --notes-file "$NOTES"
echo "done: v$VER"
