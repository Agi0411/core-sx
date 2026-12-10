
class AudioBuffer { length:number; numberOfChannels:number; sampleRate:number; data:Float32Array[]
  constructor(o:any){ this.length=o.length; this.numberOfChannels=o.numberOfChannels; this.sampleRate=o.sampleRate; this.data=Array.from({length:o.numberOfChannels},()=>new Float32Array(o.length)) }
  get duration(){ return this.length/this.sampleRate }
  getChannelData(c:number){ return this.data[c] } }
type WaveformEditState = any
function clamp(n: number, min: number, max: number) { return Math.max(min, Math.min(max, n)) }
function renderEditedBuffer(buffer:AudioBuffer, e:WaveformEditState):AudioBuffer{
  const out=new AudioBuffer({length:buffer.length,numberOfChannels:buffer.numberOfChannels,sampleRate:buffer.sampleRate})
  const rs=Math.max(0,Math.floor(clamp(e.start,0,0.999)*buffer.length))
  const re=Math.min(buffer.length,Math.max(rs+1,Math.floor(clamp(e.end,e.start+0.001,1)*buffer.length)))
  const len=Math.max(1,re-rs)
  for(let ch=0;ch<buffer.numberOfChannels;ch++){
    const dst=out.getChannelData(ch)
    // Reverse mirrors the WHOLE waveform first; START / END then select a range on that mirrored waveform
    const src=e.reverse?Float32Array.from(buffer.getChannelData(ch)).reverse():buffer.getChannelData(ch)
    dst.set(src)
    let selected=Float32Array.from(src.subarray(rs,re))
    const pitchRate=Math.pow(2,e.pitch/12)
    if(Math.abs(e.pitch)>0.001){const pitched=new Float32Array(len);for(let i=0;i<len;i++){const pos=Math.min(len-1,i*pitchRate),i0=Math.floor(pos),i1=Math.min(len-1,i0+1),frac=pos-i0;pitched[i]=(selected[i0]||0)*(1-frac)+(selected[i1]||0)*frac}selected=pitched}
    const fi=Math.min(len,Math.floor(e.fadeIn/Math.max(buffer.duration,.001)*len)),fo=Math.min(len,Math.floor(e.fadeOut/Math.max(buffer.duration,.001)*len))
    for(let i=0;i<len;i++){let v=selected[i];if(fi&&i<fi)v*=Math.pow(i/Math.max(1,fi-1),Math.max(.05,e.fadeInCurve*2));if(fo&&i>=len-fo)v*=Math.pow((len-1-i)/Math.max(1,fo-1),Math.max(.05,e.fadeOutCurve*2));dst[rs+i]=v}
  }
  if(e.normalize){let peak=0;for(let ch=0;ch<out.numberOfChannels;ch++){const d=out.getChannelData(ch);for(let i=rs;i<re;i++)peak=Math.max(peak,Math.abs(d[i]))}if(peak>1e-5){const mul=.98/peak;for(let ch=0;ch<out.numberOfChannels;ch++){const d=out.getChannelData(ch);for(let i=rs;i<re;i++)d[i]*=mul}}}
  return out
}
function makeEdited(waveEdits:any, buffer:any){
  const fadeInGain=(t:number)=>Math.pow(clamp(t,0,1),Math.max(.05,waveEdits.fadeInCurve*2))
  const fadeOutGain=(t:number)=>Math.pow(clamp(t,0,1),Math.max(.05,waveEdits.fadeOutCurve*2))
  function makeEditedBuffer(buffer: AudioBuffer) {
    const rangeStart = Math.floor(clamp(waveEdits.start, 0, .99) * buffer.length)
    const rangeEnd = Math.min(
      buffer.length,
      Math.max(rangeStart + 1, Math.floor(clamp(waveEdits.end, waveEdits.start + .001, 1) * buffer.length))
    )
    const frameCount = rangeEnd - rangeStart
    const out = new AudioBuffer({
      length: frameCount,
      numberOfChannels: buffer.numberOfChannels,
      sampleRate: buffer.sampleRate,
    })

    for (let ch = 0; ch < buffer.numberOfChannels; ch++) {
      const source = buffer.getChannelData(ch).subarray(rangeStart, rangeEnd)
      out.getChannelData(ch).set(source)
    }

    for (let ch = 0; ch < out.numberOfChannels; ch++) {
      const data = out.getChannelData(ch)
      const editDuration = Math.max(out.duration, .001)
      const fadeInS = Math.min(data.length, Math.floor((waveEdits.fadeIn / editDuration) * data.length))
      const fadeOutS = Math.min(data.length, Math.floor((waveEdits.fadeOut / editDuration) * data.length))
      for (let i = 0; i < data.length; i++) {
        if (fadeInS > 0 && i < fadeInS) data[i] *= fadeInGain(i / Math.max(1, fadeInS - 1))
        if (fadeOutS > 0 && i >= data.length - fadeOutS) data[i] *= fadeOutGain((data.length - 1 - i) / Math.max(1, fadeOutS - 1))
      }
    }

    if (waveEdits.normalize) {
      let peak = 0
      for (let ch = 0; ch < out.numberOfChannels; ch++) {
        const d = out.getChannelData(ch)
        for (let i = 0; i < d.length; i++) peak = Math.max(peak, Math.abs(d[i]))
      }
      if (peak > 1e-5) {
        const mul = .98 / peak
        for (let ch = 0; ch < out.numberOfChannels; ch++) {
          const d = out.getChannelData(ch)
          for (let i = 0; i < d.length; i++) d[i] *= mul
        }
      }
    }
    return out
  }
  return makeEditedBuffer(buffer)
}
  function encodeWav(buffer: AudioBuffer): Uint8Array { const channels=buffer.numberOfChannels, rate=buffer.sampleRate, frames=buffer.length, dataSize=frames*channels*2, out=new ArrayBuffer(44+dataSize), view=new DataView(out); const write=(off:number,s:string)=>{for(let i=0;i<s.length;i++)view.setUint8(off+i,s.charCodeAt(i))}; write(0,'RIFF');view.setUint32(4,36+dataSize,true);write(8,'WAVE');write(12,'fmt ');view.setUint32(16,16,true);view.setUint16(20,1,true);view.setUint16(22,channels,true);view.setUint32(24,rate,true);view.setUint32(28,rate*channels*2,true);view.setUint16(32,channels*2,true);view.setUint16(34,16,true);write(36,'data');view.setUint32(40,dataSize,true);let o=44;for(let i=0;i<frames;i++)for(let ch=0;ch<channels;ch++){const s=clamp(buffer.getChannelData(ch)[i],-1,1);view.setInt16(o,s<0?s*0x8000:s*0x7fff,true);o+=2} return new Uint8Array(out) }
const sr=44100, n=3000
const buf=new AudioBuffer({length:n,numberOfChannels:2,sampleRate:sr})
let seed=7; const rnd=()=>{seed=(seed*16807)%2147483647;return seed/2147483647-0.5}
for(let i=0;i<n;i++){ buf.data[0][i]=0.7*Math.sin(2*Math.PI*500*i/sr)*Math.exp(-i/1500); buf.data[1][i]=0.5*Math.sin(2*Math.PI*130*i/sr)+rnd()*0.02 }
const summ=(b:any)=>({len:b.length,sr:b.sampleRate,ch:Array.from({length:b.numberOfChannels},(_,c)=>{const d=b.getChannelData(c);let s=0,q=0,pk=0;for(const v of d){s+=v;q+=v*v;pk=Math.max(pk,Math.abs(v))};const pts:number[]=[];for(let k=0;k<64;k++)pts.push(d[Math.min(d.length-1,Math.floor(k*d.length/64))]);return {sum:s,sumsq:q,peak:pk,pts}})})
const cases:any[]=[]
for(const reverse of [false,true]) for(const pitch of [0,7,-5]) for(const fades of [[0,0],[0.01,0.02]]) for(const normalize of [false,true]) for(const range of [[0,1],[0.2,0.7]]) {
  const e={start:range[0],end:range[1],fadeIn:fades[0],fadeOut:fades[1],normalize,pitch,fadeInCurve:0.3,fadeOutCurve:0.8,playMode:'oneShot',reverse}
  const full=renderEditedBuffer(buf as any,e), trim=makeEdited(e,buf)
  const wav=encodeWav(trim as any); let bs=0; for(const b of wav) bs=(bs*31+b)%1000000007
  cases.push({e,full:summ(full),trim:summ(trim),wavLen:wav.length,wavHash:bs,wavHead:Array.from(wav.slice(0,48))})
}
console.log(JSON.stringify({cases}))
