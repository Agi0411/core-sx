#!/usr/bin/env bash
# One-time move of this project into an EXISTING GitHub clone (the old Electron repo), keeping its git history:
#   ./core-sx-app/tools/migrate_to_repo.sh /path/to/your/clone-of-the-repo
# It tags the old state (electron-<version>), removes the old files, copies this project in (no build output) and
# stops there so you can look at `git status`. Then run ./core-sx-app/release.sh X.Y.Z --publish inside the clone.
set -euo pipefail
DEST="${1:-}"
[ -n "$DEST" ] && [ -d "$DEST/.git" ] || { echo "usage: $0 /path/to/a/git/clone"; exit 2; }
SRC="$(cd "$(dirname "$0")/../.." && pwd)"
DEST="$(cd "$DEST" && pwd)"
[ "$SRC" != "$DEST" ] || { echo "source and destination are the same folder"; exit 2; }
cd "$DEST"
[ -z "$(git status --porcelain)" ] || { echo "the clone has uncommitted changes — commit or stash them first"; exit 1; }

OLD="$(python3 -c "import json;print(json.load(open('package.json'))['version'])" 2>/dev/null || echo old)"
TAG="electron-$OLD"
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then echo "tag $TAG already exists"; else git tag -a "$TAG" -m "Last Electron version ($OLD)"; echo "tagged the old state as $TAG (push it with: git push origin $TAG)"; fi

echo "removing the old files (history stays in git)…"
git rm -r -q --ignore-unmatch . >/dev/null
git clean -fdxq -e .git

echo "copying the new project from $SRC …"
( cd "$SRC" && tar --exclude=target --exclude=node_modules --exclude=dist --exclude=gen --exclude=.DS_Store --exclude=.git -cf - . ) | tar -xf -

git add -A
echo; echo "Done. Review:  git status --short | head -30"
git status --short | head -15; echo "…"; echo "$(git status --short | wc -l | tr -d ' ') changed paths"
echo "Next:  ./core-sx-app/release.sh 2.0.0 --publish"
