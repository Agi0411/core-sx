#!/usr/bin/env python3
"""Adapts the copied Electron renderer to Tauri. Idempotent; stops loudly if the source changed."""
import pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent

# 1) load the bridge before the app bundle
idx = root / "index.html"
html = idx.read_text(encoding="utf8")
tag = '<script type="module" src="/src/tauri-bridge.ts"></script>'
if tag not in html:
    needle = '<script type="module" src="/src/renderer/main.tsx"></script>'
    assert needle in html, "index.html: app script tag not found"
    html = html.replace(needle, tag + "\n    " + needle)
    idx.write_text(html, encoding="utf8")

# 2) "add sample" dialog: Electron gave File.path, Tauri uses the native picker and drop events
mt = root / "src/renderer/main.tsx"
src = mt.read_text(encoding="utf8")
if "spd:files-dropped" not in src:
    a = "onClick={()=>inputRef.current?.click()}"
    assert src.count(a) == 1, "main.tsx: sample picker click handler not found exactly once"
    src = src.replace(a, "onClick={()=>{void window.spd.pickWavFiles().then(paths=>setFiles(prev=>Array.from(new Set([...prev,...paths]))))}}")
    b = "const add=(list:FileList|null)=>{if(!list)return;const paths=Array.from(list).map((f:any)=>f.path).filter(Boolean);setFiles(prev=>Array.from(new Set([...prev,...paths])))}"
    assert src.count(b) == 1, "main.tsx: sample add helper not found exactly once"
    listener = ("useEffect(()=>{const h=(e:Event)=>{const paths:string[]=((e as CustomEvent).detail?.paths||[]).filter((p:string)=>/\\.(wav|wave)$/i.test(p));"
                "if(paths.length)setFiles(prev=>Array.from(new Set([...prev,...paths])))};window.addEventListener('spd:files-dropped',h);return()=>window.removeEventListener('spd:files-dropped',h)},[])")
    src = src.replace(b, b + "\n  " + listener)
    mt.write_text(src, encoding="utf8")
# 3) type-check the bridge too
import json
tc = root / "tsconfig.json"
cfg = json.loads(tc.read_text(encoding="utf8"))
if "src/tauri-bridge.ts" not in cfg.get("include", []):
    cfg["include"] = cfg.get("include", []) + ["src/tauri-bridge.ts"]
    tc.write_text(json.dumps(cfg, indent=2), encoding="utf8")
print("frontend patched for Tauri")
