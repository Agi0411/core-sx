#!/usr/bin/env python3
"""Rust audio engine for pad playback + the two layout fixes. Idempotent; stops loudly if the source differs."""
import pathlib, sys
root = pathlib.Path(__file__).resolve().parent.parent
mt = root / "src/renderer/main.tsx"
src = mt.read_text(encoding="utf8")
MARK = "/* ui-audio v1 */"
if MARK in src:
    print("rust audio patch already applied"); sys.exit(0)

def sub_once(s, old, new, what):
    n = s.count(old)
    if n != 1:
        sys.exit(f"patch failed ({what}): expected 1 match, found {n}")
    return s.replace(old, new)

s = src
# --- layout: scrolling boxes must not make FitPage shrink the whole page
s = sub_once(s, '<div className="instrument-log">', '<div className="instrument-log" data-scroll-ok>', "midi monitor scroll box")
s = sub_once(s, '<div className="settings-card settings-single-card sx-audio-card">', '<div className="settings-card settings-single-card sx-audio-card" data-scroll-ok>', "audio settings scroll box")

# --- audio engine: devices, output and routing come from the Rust engine
helper = """/* ui-audio v1 */
/** Tauri: the Rust engine lists every CoreAudio output (the web view only shows a few, without names). */
async function rustDevices():Promise<{list:AudioDevice[];hidden:boolean}|null>{
  const au=(window as any).spd?.audio;if(!au)return null
  try{const outs:any[]=await au.outputs();const dn=(outs.find(o=>o.isDefault)||{}).name
    const list:AudioDevice[]=[{id:'default',label:dn?`${tr('系統預設輸出')} · ${dn}`:tr('系統預設輸出'),virtual:false},...outs.map(o=>({id:o.id,label:`${o.name} · ${o.channels} ch`,virtual:VIRTUAL_RE.test(o.name)}))]
    return {list,hidden:false}}catch{return null}
}
const audioEngine={"""
s = sub_once(s, "const audioEngine={", helper, "helper before audioEngine")
s = sub_once(s, "mctx:null as AudioContext|null,mmaster:null as GainNode|null,\n", "mctx:null as AudioContext|null,mmaster:null as GainNode|null,rustReady:false,rustInfo:null as any,\n", "engine fields")
s = sub_once(s, "async devices():Promise<{list:AudioDevice[];hidden:boolean}>{\n", "async devices():Promise<{list:AudioDevice[];hidden:boolean}>{\n    const rl=await rustDevices();if(rl)return rl\n", "devices()")
s = sub_once(s, "if(typeof anyCtx.setSinkId==='function'&&cur!==want){", "if(!(window as any).spd?.audio&&typeof anyCtx.setSinkId==='function'&&cur!==want){", "applySink guard")
s = sub_once(s, "async openMonitor(){\n    const id=this.pref.monitorId", "async openMonitor(){\n    if((window as any).spd?.audio)return   // the Rust engine owns the monitor output\n    const id=this.pref.monitorId", "openMonitor guard")
s = sub_once(s, "this.maxCh=ctx.destination.maxChannelCount||2;this.rebuild()", "if(!this.rustReady)this.maxCh=ctx.destination.maxChannelCount||2;this.rebuild()", "maxCh")
rust_methods = """emit(){this.subs.forEach(f=>f())},
  /** (Re)opens the Rust output with the current preferences; falls back to the default device / no monitor when something cannot be opened. */
  async syncRust(){
    const au=(window as any).spd?.audio;if(!au)return
    const base={routing:this.pref.routing,pairs:this.pref.pairs,bufferFrames:128}
    const tries=[{deviceId:this.pref.deviceId,monitorId:this.pref.monitorId},{deviceId:this.pref.deviceId,monitorId:''},{deviceId:'default',monitorId:''}]
    let firstError='',info:any=null,used=0
    for(let i=0;i<tries.length;i++){
      if(i>0&&tries[i].deviceId===tries[i-1].deviceId&&tries[i].monitorId===tries[i-1].monitorId)continue
      try{info=await au.start({...tries[i],...base});used=i;break}catch(e){if(!firstError)firstError=String((e as any)?.message||e)}
    }
    if(info){
      this.rustReady=true;this.rustInfo=info;this.maxCh=info.channels||2;this.error=''
      if(used>=1&&this.pref.monitorId){this.pref.monitorId='';this.save()}
      if(used===2&&this.pref.deviceId!=='default'){this.pref.deviceId='default';this.save()}
      if(used>0)this.error=tr('輸出裝置切換失敗：{0}',firstError)
    }else{this.rustReady=false;this.error=tr('輸出裝置切換失敗：{0}',firstError)}
    this.emit()
  },
  async rustRouting(){const au=(window as any).spd?.audio;if(!au||!this.rustReady)return;try{await au.routing(this.pref.routing,this.pref.pairs)}catch{}},
  /** the web view has no devicechange events for CoreAudio: poll the Rust device list */
  rustWatch(){
    let last='';setInterval(async()=>{
      const r=await rustDevices();if(!r)return;const sig=r.list.map(d=>d.id).join('|');const changed=!!last&&sig!==last;last=sig
      if(changed){
        let reopen=false
        if(this.pref.deviceId!=='default'&&!r.list.some(d=>d.id===this.pref.deviceId)){this.pref.deviceId='default';reopen=true;this.save()}
        if(this.pref.monitorId&&!r.list.some(d=>d.id===this.pref.monitorId)){this.pref.monitorId='';reopen=true;this.save()}
        if(reopen){await this.syncRust();this.error=tr('先前選擇的輸出裝置已中斷，已切回系統預設')}
        this.emit()
      }
    },3000)
  },"""
s = sub_once(s, "emit(){this.subs.forEach(f=>f())},", rust_methods, "engine methods")
s = sub_once(s, "async setDevice(id:string){this.pref.deviceId=id||'default';await this.get(false);await this.applySink()},", "async setDevice(id:string){this.pref.deviceId=id||'default';await this.get(false);await this.applySink();await this.syncRust()},", "setDevice")
s = sub_once(s, "await this.get(false);await this.openMonitor();this.save();this.emit()},", "await this.get(false);await this.openMonitor();await this.syncRust();this.save();this.emit()},", "setMonitor")
s = sub_once(s, "async setRouting(mode:'stereo'|'perPad'){this.pref.routing=mode;this.rebuild();this.save();this.emit()},", "async setRouting(mode:'stereo'|'perPad'){this.pref.routing=mode;this.rebuild();void this.rustRouting();this.save();this.emit()},", "setRouting")
s = sub_once(s, "setPair(pad:number,pair:number){this.pref.pairs=this.pref.pairs.map((v,i)=>i===pad?pair:v);this.save();this.emit()},", "setPair(pad:number,pair:number){this.pref.pairs=this.pref.pairs.map((v,i)=>i===pad?pair:v);void this.rustRouting();this.save();this.emit()},", "setPair")
s = sub_once(s, "watch(){if(this.watching||!navigator.mediaDevices?.addEventListener)return;this.watching=true;", "watch(){if(this.watching)return;if((window as any).spd?.audio){this.watching=true;this.rustWatch();return}if(!navigator.mediaDevices?.addEventListener)return;this.watching=true;", "watch()")
s = sub_once(s, "latencyMs(){const c=this.ctx;", "latencyMs(){if(this.rustReady&&this.rustInfo?.bufferFrames)return Math.max(1,Math.round(this.rustInfo.bufferFrames/this.rustInfo.sampleRate*1000));const c=this.ctx;", "latencyMs")
s = sub_once(s, "async testTone(pad=0){const ctx=await this.get();", "async testTone(pad=0){if(this.rustReady){try{await (window as any).spd.audio.testTone(pad)}catch(e){this.error=String((e as any)?.message||e);this.emit()}return}const ctx=await this.get();", "testTone")
s = sub_once(s, "o.start(t);o.stop(t+0.55)}\n}\n", "o.start(t);o.stop(t+0.55)}\n}\nif(typeof window!=='undefined'&&(window as any).spd?.audio){void audioEngine.syncRust();audioEngine.watch()}\n", "startup")

# --- pad hits are played by the Rust engine
hit_helper = """  // Tauri: pad hits are played by the Rust engine (any output device, per-pad outputs, monitor). Returns true when it took the hit.
  async function rustHit(index:number,layers:[('main'|'sub'),string|undefined][],velocity:number):Promise<boolean>{
    const au=(window as any).spd?.audio;if(!au||!audioEngine.rustReady)return false
    try{
      await au.hit(index,velocity,musicVolume,layers.filter(([,p])=>!!p).map(([layer,path])=>{const l=spdPadAssignments[index]?.[layer];const fx=l?.fx&&hasActiveFx(l.fx)?l.fx:null;return {layer,filePath:path,volume:l?.volume??100,pan:l?.pan??0,fx,edits:computerEditedSettingsRef.current.get(computerKey(index,layer,path as string))||null}}))
    }catch(e){setStatus(tr('播放失敗：{0}',String((e as any)?.message||e)))}
    return true
  }
  async function previewComputerFile("""
s = sub_once(s, "  async function previewComputerFile(", hit_helper, "rustHit helper")
s = sub_once(s, "async function previewComputerFile(filePath:string, index?:number, forceOneShot=false, layer:'main'|'sub'='main', velocity=127){\n    try{", "async function previewComputerFile(filePath:string, index?:number, forceOneShot=false, layer:'main'|'sub'='main', velocity=127){\n    if(index!=null&&await rustHit(index,[[layer,filePath]],velocity))return\n    try{", "previewComputerFile delegation")
s = sub_once(s, "return}\n    try{\n      const ready=await Promise.all(layers.map(([layer,path])=>prepareComputerLayer(path!,index,layer,velocity)))", "return}\n    if(await rustHit(index,layers,velocity))return\n    try{\n      const ready=await Promise.all(layers.map(([layer,path])=>prepareComputerLayer(path!,index,layer,velocity)))", "triggerComputerPad delegation")
s = sub_once(s, "function stopComputerPad(index:number){\n    const source=", "function stopComputerPad(index:number){\n    try{(window as any).spd?.audio?.stopPad(index)}catch{}\n    const source=", "stopComputerPad")
s = sub_once(s, "function resetSpdPads(){ instrumentSourceByPadRef.current.forEach(", "function resetSpdPads(){ try{(window as any).spd?.audio?.stopAll()}catch{}; instrumentSourceByPadRef.current.forEach(", "resetSpdPads")

mt.write_text(s, encoding="utf8")
print("rust audio + layout fixes applied")
