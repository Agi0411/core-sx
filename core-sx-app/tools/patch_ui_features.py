#!/usr/bin/env python3
"""Adds: saved themes, personal FX presets, FX parameter copy/paste, UI-sound on/off, double-click slider reset,
and flat (background-less) text. Idempotent; stops loudly when the original source differs from what it expects."""
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parent.parent
mt = root / "src/renderer/main.tsx"
src = mt.read_text(encoding="utf8")
MARK = "/* ui-features v1 */"
if MARK in src:
    print("ui features already applied"); sys.exit(0)

def sub_once(s, old, new, what):
    n = s.count(old)
    if n != 1:
        sys.exit(f"patch failed ({what}): expected 1 match, found {n}")
    return s.replace(old, new)

# 1) imports + translations + global double-click reset
s = sub_once(src, "import './sx-design.css'\n", "import './sx-design.css'\nimport './user-features.css'\n"
  "import { USER_FEATURE_L10N, installSliderDoubleClickReset, uiSoundsAllowed, loadFxUserPresets, saveFxUserPresets, upsertFxUserPreset, removeFxUserPreset, copyFxParams, pasteFxParams, canPasteFx, saveFxClip } from './userFeatures'\n"
  "import { NameDialog, SoundToggleRow, StageModeButton, UserThemeSection, useFxClip } from './UserFeatureViews'\n", "imports")
m = re.search(r"^function tr\(zh:string,.*\}$", s, re.M)
if not m: sys.exit("patch failed (tr function not found)")
s = s[:m.end()] + "\n" + MARK + "\nObject.assign(L10N,USER_FEATURE_L10N)\nif(typeof window!=='undefined')installSliderDoubleClickReset()" + s[m.end():]

# 2) UI sounds: stop completely when switched off
s = sub_once(s, "async function playUiSfx(name: string) {\n    const style = soundStyleRef.current",
             "async function playUiSfx(name: string) {\n    if (!uiSoundsAllowed()) return\n    const style = soundStyleRef.current", "playUiSfx gate")
s = sub_once(s, "<label className=\"settings-row\"><span>{props.t('soundStyle')}</span>", "<SoundToggleRow tr={tr}/><label className=\"settings-row\"><span>{props.t('soundStyle')}</span>", "sound toggle row")

# 3) double-click a slider -> default (data-default on every range input)
s = sub_once(s, "const slider=(label:string,value:number,min:number,max:number,step:number,onChange:(v:number)=>void,out:string,stack=false)=>",
                "const slider=(label:string,value:number,min:number,max:number,step:number,onChange:(v:number)=>void,out:string,stack=false,def?:number)=>", "slider signature")
s = sub_once(s, '<input className="sx-slider" type="range" min={min} max={max} step={step} value={value}', '<input className="sx-slider" type="range" data-default={def} min={min} max={max} step={step} value={value}', "slider input")
for key, d in (("fadeInCurve", ".5"), ("fadeOutCurve", ".5")):
    s, k = re.subn(r"(slider\(props\.t\('%s'\),edits\.%s,\.05,\.95,\.01,v=>setEdit\('%s',v\),edits\.%s\.toFixed\(2\),true)\)" % (key, key, key, key), r"\1,%s)" % d, s)
    if k != 1: sys.exit(f"patch failed (slider call {key}): {k}")
for label, group, field, d in (("MAIN VOL","main","volume","100"),("MAIN PAN","main","pan","0"),("SUB VOL","sub","volume","100"),("SUB PAN","sub","pan","0")):
    mix = "mainMix" if group == "main" else "subMix"
    pat = r"(slider\('%s',props\.%s\.%s\?\?%s,[^;]*?\)\))\}" % (label, mix, field, "100" if field=="volume" else "0")
    pat = r"(slider\('%s',props\.%s\.%s\?\?%s,-?\d+,\d+,1,v=>props\.onMixChange\('%s',\{%s:v\}\),(?:String\(props\.%s\.%s\?\?%s\)|panLabel\(props\.%s\.pan\?\?0\)))\)" % (label, mix, field, "100" if field=="volume" else "0", group, field, mix, field, "100", mix)
    s, k = re.subn(pat, r"\1,false,%s)" % d, s)
    if k != 1: sys.exit(f"patch failed (slider call {label}): {k}")
for old, new, what in (
  ('<span>FADE IN CURVE</span><input type="range"', '<span>FADE IN CURVE</span><input type="range" data-default="0.5"', "fade in curve"),
  ('<span>FADE OUT CURVE</span><input type="range"', '<span>FADE OUT CURVE</span><input type="range" data-default="0.5"', "fade out curve"),
  ('<span>ZOOM</span><input type="range"', '<span>ZOOM</span><input type="range" data-default="1"', "zoom"),
  ('<input type="range" min="0" max="100" value={draft.musicVolume}', '<input type="range" data-default="90" min="0" max="100" value={draft.musicVolume}', "music volume"),
  ('<input type="range" min="0" max="100" value={draft.soundVolume}', '<input type="range" data-default="55" min="0" max="100" value={draft.soundVolume}', "sound volume"),
  ('<input type="range" min="25" max="200" value={v}', '<input type="range" data-default="100" min="25" max="200" value={v}', "pad sensitivity"),
  ('<input type="range" min="2" max="12" step="1" value={draft.themePixelSize}', '<input type="range" data-default="6" min="2" max="12" step="1" value={draft.themePixelSize}', "pixel size"),
  ('<input type="range" min="0" max="100" value={pad.waveLevel}', '<input type="range" data-default="100" min="0" max="100" value={pad.waveLevel}', "pad level"),
  ('<input type="range" min="0" max="30" value={pad.wavePan}', '<input type="range" data-default="15" min="0" max="30" value={pad.wavePan}', "pad pan"),
):
    s = sub_once(s, old, new, what)

# 4) saved themes
s = sub_once(s, '<section className="theme-panel-section theme-picker-section">',
  '<UserThemeSection tr={tr} current={{mode:draft.themeMode,bg:draft.themeBg,line:draft.themeLine,accent:draft.themeAccent,gs:draft.themeGradStart,ge:draft.themeGradEnd,pixelSize:draft.themePixelSize}} '
  'onApply={p=>setDraft(d=>({...d,themeMode:p.mode,themeBg:p.bg,themeLine:p.line,themeAccent:p.accent,themeGradStart:p.gs,themeGradEnd:p.ge,themePixelSize:p.pixelSize}))}/>\n          <section className="theme-panel-section theme-picker-section">', "theme section")

# 5) FX rack: personal presets + copy / paste parameters
s = sub_once(s, "const [drag,setDrag]=useState<{id:string;over:string|null}|null>(null)\n  const selected=props.slots.find(x=>x.id===sel)||null,def=selected?FX_DEFS[selected.type]:null",
  "const [drag,setDrag]=useState<{id:string;over:string|null}|null>(null)\n  const [nameDlg,setNameDlg]=useState(false),[userTick,setUserTick]=useState(0),fxClip=useFxClip()\n"
  "  const selected=props.slots.find(x=>x.id===sel)||null,def=selected?FX_DEFS[selected.type]:null\n"
  "  void userTick;const userList=selected?(loadFxUserPresets()[selected.type]||[]):[]", "fx state")
s = sub_once(s, "{divider:true},{label:tr('重設參數'),onSelect:()=>commit(slotsRef.current.map(x=>x.id===selected.id?{...x,p:withDefaults(x.type,undefined)}:x))}]:",
  "...(userList.length?[{divider:true},...userList.map(u=>({label:u.name,onSelect:()=>commit(slotsRef.current.map(x=>x.id===selected.id?{...x,p:{...withDefaults(x.type,undefined),...u.p}}:x))}))]:[]),"
  "{divider:true},{label:tr('儲存為我的預設…'),onSelect:()=>setNameDlg(true)},"
  "...(userList.length?[{label:tr('刪除我的預設'),sub:userList.map(u=>({label:u.name,danger:true,onSelect:()=>{saveFxUserPresets(removeFxUserPreset(loadFxUserPresets(),selected.type,u.id));setUserTick(t=>t+1)}}))}]:[]),"
  "{divider:true},{label:tr('重設參數'),onSelect:()=>commit(slotsRef.current.map(x=>x.id===selected.id?{...x,p:withDefaults(x.type,undefined)}:x))}]:", "preset menu")
s = sub_once(s, "<div className=\"sx-fx-tools\"><button type=\"button\" className=\"sx-btn\" onClick={e=>openMenu(e,'preset',selected.id,true)}>",
  "<div className=\"sx-fx-tools\"><button type=\"button\" className=\"sx-btn\" onClick={()=>saveFxClip(copyFxParams(selected))}>{tr('複製參數')}</button>"
  "<button type=\"button\" className=\"sx-btn\" disabled={!canPasteFx(fxClip,selected)} title={canPasteFx(fxClip,selected)?undefined:tr('只能貼到相同種類的效果器')} onClick={()=>commit(slotsRef.current.map(x=>x.id===selected.id&&fxClip?pasteFxParams(fxClip,x):x))}>{tr('貼上參數')}</button>"
  "<button type=\"button\" className=\"sx-btn\" onClick={e=>openMenu(e,'preset',selected.id,true)}>", "fx tools")
s = sub_once(s, "{label:tr('複製'),onSelect:()=>duplicate(menu.id as string)},{divider:true}",
  "{label:tr('複製'),onSelect:()=>duplicate(menu.id as string)},{label:tr('複製參數'),onSelect:()=>{const x=slotsRef.current.find(q=>q.id===menu.id);if(x)saveFxClip(copyFxParams(x))}},"
  "...(()=>{const x=slotsRef.current.find(q=>q.id===menu.id);return x&&canPasteFx(fxClip,x)?[{label:tr('貼上參數'),onSelect:()=>commit(slotsRef.current.map(q=>q.id===x.id&&fxClip?pasteFxParams(fxClip,q):q))}]:[]})(),{divider:true}", "slot menu")
s = sub_once(s, "  </div>\n}\n// ---- quick output picker (SPD Pad toolbar) ----",
  "    {nameDlg&&selected&&<NameDialog tr={tr} eyebrow=\"FX PRESET\" title={tr('儲存為我的預設…')} placeholder={tr('預設名稱')} onCancel={()=>setNameDlg(false)} onConfirm={name=>{saveFxUserPresets(upsertFxUserPreset(loadFxUserPresets(),selected.type,name,selected.p));setNameDlg(false);setUserTick(t=>t+1)}}/>}\n"
  "  </div>\n}\n// ---- quick output picker (SPD Pad toolbar) ----", "name dialog")

# 6) stage mode button on the SPD Pad page (key S)
s = sub_once(s, '<div className="spd-pad-head-controls">\n        <OutputPicker/>', '<div className="spd-pad-head-controls">\n        <StageModeButton tr={tr}/>\n        <OutputPicker/>', "stage mode button")

mt.write_text(s, encoding="utf8")
print("ui features applied: saved themes, FX presets, FX copy/paste, UI-sound switch, slider double-click reset, flat text, stage mode")
