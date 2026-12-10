#!/usr/bin/env python3
"""Playback + settings fixes: Rust decoding for every audio format, library preview through Rust, arrow keys stay in the
visible list, settings apply instantly (audio output keeps an Apply button), two more fonts. Idempotent."""
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parent.parent
mt = root / "src/renderer/main.tsx"
src = mt.read_text(encoding="utf8")
MARK = "/* ui-playback v1 */"
if MARK in src:
    print("playback patch already applied"); sys.exit(0)

def sub_once(s, old, new, what):
    n = s.count(old)
    if n != 1:
        sys.exit(f"patch failed ({what}): expected 1 match, found {n}")
    return s.replace(old, new)

s = src
# --- fonts (Taipei Sans TC from npm; Cubic 11 is bundled in public/fonts and declared in user-features.css)
s = sub_once(s, "import './user-features.css'\n", "import './user-features.css'\nimport '@vp-tw/taipei-sans-tc/dist/Regular/TaipeiSansTCBeta-Regular.css'\nimport '@vp-tw/taipei-sans-tc/dist/Bold/TaipeiSansTCBeta-Bold.css'\n", "font css imports")
s = sub_once(s, "<option value=\"mono\">{tr('等寬 / 像素感')}</option></select>", "<option value=\"mono\">{tr('等寬 / 像素感')}</option><option value=\"cubic11\">{tr('俐方體 11 號（像素中文）')}</option><option value=\"taipei\">{tr('台北黑體')}</option><option value=\"gensen\">{tr('源泉圓體')}</option></select>", "font options")
s = sub_once(s, "'--core-font-family':fontFamily === 'mono' ?", "'--core-font-family':fontFamily === 'cubic11' ? \"'Cubic 11', 'PingFang TC', system-ui, sans-serif\" : fontFamily === 'taipei' ? \"'Taipei Sans TC', 'PingFang TC', system-ui, sans-serif\" : fontFamily === 'gensen' ? \"'GenSen Rounded TW', 'PingFang TC', system-ui, sans-serif\" : fontFamily === 'mono' ?", "font stack")

# --- every audio format: decode with the Rust decoder (web view decoder only as a fallback)
pat = re.compile(r"(\w+)\.decodeAudioData\(bytes\.buffer\.slice\(bytes\.byteOffset, ?bytes\.byteOffset ?\+ ?bytes\.byteLength\)( as ArrayBuffer)?\)")
s, k = pat.subn(lambda m: f"decodeAny({m.group(1)},bytes)", s)
if k != 5: sys.exit(f"patch failed (decode sites): replaced {k}, expected 5")
s = sub_once(s, "import './user-features.css'\n", "import './user-features.css'\nimport { decodeAny } from './decodeAny'\n/* ui-playback v1 */\n", "decodeAny import")

# --- library preview through the Rust engine
prev = """  // Tauri: the SPD Pad source list preview is played by the Rust engine (any format, selected output device).
  async function rustPreview(filePath:string):Promise<boolean>{
    const au=(window as any).spd?.audio;if(!au||!audioEngine.rustReady)return false
    try{await au.preview(filePath,musicVolume)}catch(e){setStatus(tr('播放失敗：{0}',String((e as any)?.message||e)))}
    return true
  }
  async function previewComputerFile("""
s = sub_once(s, "  async function previewComputerFile(", prev, "rustPreview helper")
s = sub_once(s, "    if(index!=null&&await rustHit(index,[[layer,filePath]],velocity))return\n", "    if(index!=null&&await rustHit(index,[[layer,filePath]],velocity))return\n    if(index==null&&await rustPreview(filePath))return\n", "preview delegation")

# --- arrow keys: stay inside the list that is on screen (selected category / search result)
s = sub_once(s, "const locked=!!sourceSearch||sourceTag!=='ALL';const pool=locked&&props.allFiles.length?props.allFiles:props.files;if(!pool.length)return;", "const locked=!!sourceSearch||sourceTag!=='ALL';const pool=searchableFiles;if(!pool.length)return;", "arrow key pool")

# --- settings apply instantly
i = s.index("function SettingsPage(")
m = re.compile(r"useEffect\(\(\)\s*=>\s*setDraft\(").search(s, i)
if not m: sys.exit("patch failed (settings sync effect)")
auto = """const lastApplied=useRef<string|null>(null)
  useEffect(()=>{const j=JSON.stringify(draft);if(lastApplied.current===null){lastApplied.current=j;return}if(j===lastApplied.current)return;const h=window.setTimeout(()=>{lastApplied.current=j;props.onApply(draft)},120);return()=>window.clearTimeout(h)},[draft])
  """
s = s[:m.start()] + auto + s[m.start():]
s = sub_once(s, "<button className=\"btn primary\" onClick={()=>props.onApply(draft)}>\u2713 {props.t('applySettings')}</button>", "", "apply button")
s = sub_once(s, "props.t('settingsApplyHint')", "tr('設定會立即生效；音訊輸出需按「套用」。')", "apply hint")
s = sub_once(s, "tr('可先選風格與推薦配色，再自行調整 RGB / HEX；設定會在右下角按「套用」後生效。')", "tr('可先選風格與推薦配色，再自行調整 RGB / HEX；設定會立即生效。')", "theme hint")

# --- audio output keeps an explicit Apply
s = sub_once(s, "async rustRouting(){", """async applyPrefs(p:{deviceId:string;monitorId:string;routing:'stereo'|'perPad';pairs:number[]}){
    this.pref.deviceId=p.deviceId||'default';this.pref.monitorId=p.monitorId;this.pref.routing=p.routing;this.pref.pairs=[...p.pairs];this.error=''
    this.rebuild();await this.get(false);await this.applySink();await this.openMonitor();await this.syncRust();this.save();this.emit()
  },
  async rustRouting(){""", "applyPrefs")
ia = s.index("function AudioOutputSettings(")
ja = s.index("\nfunction ", ia + 20)
seg = s[ia:ja]
def seg_sub(old, new, what):
    global seg
    if seg.count(old) != 1: sys.exit(f"patch failed (audio settings: {what}): {seg.count(old)}")
    seg = seg.replace(old, new)
seg_sub("const pref=audioEngine.pref,maxCh=audioEngine.maxCh,",
        "const [edit,setEdit]=useState<null|{deviceId:string;monitorId:string;routing:'stereo'|'perPad';pairs:number[]}>(null),[busy,setBusy]=useState(false)\n  const pref=edit?{...audioEngine.pref,...edit}:audioEngine.pref\n  const cur4=()=>({deviceId:pref.deviceId,monitorId:pref.monitorId,routing:pref.routing,pairs:[...pref.pairs]})\n  const applyEdit=async()=>{if(!edit)return;setBusy(true);try{await audioEngine.applyPrefs(edit)}finally{setBusy(false);setEdit(null)}}\n  const maxCh=audioEngine.maxCh,", "state")
seg_sub("onChange={e=>void audioEngine.setDevice(e.target.value)}", "onChange={e=>setEdit({...cur4(),deviceId:e.target.value})}", "device")
seg_sub("onChange={e=>void audioEngine.setMonitor(e.target.value)}", "onChange={e=>setEdit({...cur4(),monitorId:e.target.value})}", "monitor")
seg_sub("onClick={()=>void audioEngine.setRouting('stereo')}", "onClick={()=>setEdit({...cur4(),routing:'stereo'})}", "stereo")
seg_sub("onClick={()=>void audioEngine.setRouting('perPad')}", "onClick={()=>setEdit({...cur4(),routing:'perPad'})}", "perPad")
seg_sub("onChange={e=>audioEngine.setPair(i,Number(e.target.value))}", "onChange={e=>setEdit({...cur4(),pairs:pref.pairs.map((v,k)=>k===i?Number(e.target.value):v)})}", "pair")
seg_sub("<DawSettings/>", "<div className=\"sx-audio-applybar\"><span>{edit?tr('已變更，按「套用」後才會切換音訊輸出'):tr('變更輸出裝置後，需按「套用」才會生效')}</span><button type=\"button\" className=\"sx-btn\" disabled={!edit||busy} onClick={()=>setEdit(null)}>{tr('取消')}</button><button type=\"button\" className=\"sx-btn is-primary\" disabled={!edit||busy} onClick={()=>void applyEdit()}>{tr('✓ 套用')}</button></div>\n    <DawSettings/>", "apply bar")
s = s[:ia] + seg + s[ja:]

mt.write_text(s, encoding="utf8")
print("playback patch applied: Rust decoding, library preview, arrow keys, instant settings, audio-output Apply, fonts")
