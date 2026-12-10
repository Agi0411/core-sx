#!/usr/bin/env python3
"""Sets one version number everywhere it lives:  python3 core-sx-app/tools/bump_version.py 2.0.0 [--dry-run]
package.json (+ package-lock.json), tauri.conf.json and the three Cargo.toml files. Cargo.lock follows on the next build."""
import json, pathlib, re, sys

root = pathlib.Path(__file__).resolve().parent.parent.parent   # repo root (the Cargo workspace)
args = [a for a in sys.argv[1:] if not a.startswith("--")]
dry = "--dry-run" in sys.argv
if len(args) != 1 or not re.fullmatch(r"\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?", args[0]):
    sys.exit("usage: bump_version.py MAJOR.MINOR.PATCH   (e.g. 2.0.0, or 2.1.0-beta.1)")
ver = args[0]
changes = []

def edit_json(rel, setter):
    p = root / rel
    if not p.exists(): return
    data = json.loads(p.read_text(encoding="utf8"))
    old = data.get("version")
    setter(data)
    changes.append((rel, old, ver))
    if not dry: p.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf8")

def edit_cargo(rel):
    p = root / rel
    text = p.read_text(encoding="utf8")
    m = re.search(r'(?m)^(\[package\][^\[]*?^version\s*=\s*")([^"]+)(")', text, re.S)
    if not m: sys.exit(f"{rel}: no [package] version found")
    changes.append((rel, m.group(2), ver))
    if not dry: p.write_text(text[:m.start(2)] + ver + text[m.end(2):], encoding="utf8")

edit_json("core-sx-app/package.json", lambda d: d.__setitem__("version", ver))
edit_json("core-sx-app/package-lock.json", lambda d: (d.__setitem__("version", ver), d.get("packages", {}).get("", {}).__setitem__("version", ver)))
edit_json("core-sx-app/src-tauri/tauri.conf.json", lambda d: d.__setitem__("version", ver))
for rel in ("core-sx-core/Cargo.toml", "core-sx-cli/Cargo.toml", "core-sx-app/src-tauri/Cargo.toml"):
    edit_cargo(rel)

width = max(len(c[0]) for c in changes)
for rel, old, new in changes: print(f"  {rel:<{width}}  {old} → {new}")
print("(dry run — nothing written)" if dry else f"version set to {ver}")
cl = root / "CHANGELOG.md"
if not cl.exists() or not re.search(rf"(?m)^## {re.escape(ver)}\b", cl.read_text(encoding="utf8")):
    print(f"WARNING: CHANGELOG.md has no '## {ver}' section — the release notes would be empty.")
