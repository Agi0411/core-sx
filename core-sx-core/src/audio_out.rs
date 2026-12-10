//! Audio-device output (cpal; CoreAudio on macOS). Enable with `--features audio-out`.
//! Main output may be any device (BlackHole / Loopback / Scarlett 6i6 …) with per-pad channel pairs;
//! an optional monitor device receives the same hits as a stereo mix, and an optional metronome
//! device/channel route isolates the click track for live performance console routing.
use crate::engine::{MetronomeConfig, MetronomeRoute, Mixer, Prepared, Routing};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutputDeviceInfo {
    pub id: String,
    pub name: String,
    pub channels: u16,
    pub sample_rate: u32,
    pub is_default: bool,
    pub channel_names: Vec<String>,
}

fn default_channel_names(channels: u16) -> Vec<String> {
    (1..=channels).map(|c| format!("Out {}", c)).collect()
}

#[cfg(target_os = "macos")]
fn macos_output_channel_names(device_name: &str, channels: u16) -> Vec<String> {
    use coreaudio_sys::{
        kAudioDevicePropertyDeviceNameCFString, kAudioDevicePropertyScopeOutput,
        kAudioDevicePropertyStreamConfiguration, kAudioHardwarePropertyDevices,
        kAudioObjectPropertyElementName, kAudioObjectPropertyScopeGlobal,
        kAudioObjectSystemObject, AudioBufferList, AudioDeviceID, AudioObjectGetPropertyData,
        AudioObjectGetPropertyDataSize, AudioObjectPropertyAddress, CFStringRef,
    };
    use std::ffi::{c_char, c_void, CStr};
    use std::ptr::null;

    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
    extern "C" {
        fn CFStringGetCString(theString: CFStringRef, buffer: *mut c_char, bufferSize: isize, encoding: u32) -> u8;
        fn CFRelease(cf: *const c_void);
    }

    unsafe fn cf_to_string(cf: CFStringRef) -> Option<String> {
        if cf.is_null() {
            return None;
        }
        let mut buf = [0i8; 256];
        let ok = CFStringGetCString(cf, buf.as_mut_ptr(), buf.len() as isize, UTF8);
        CFRelease(cf as *const c_void);
        if ok != 0 {
            Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().trim().to_string())
        } else {
            None
        }
    }

    let mut fallback = default_channel_names(channels);
    if channels == 0 {
        return fallback;
    }

    unsafe {
        let addr = AudioObjectPropertyAddress {
            mSelector: kAudioHardwarePropertyDevices,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: 0,
        };
        let mut size: u32 = 0;
        if AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &addr, 0, null(), &mut size) != 0 || size == 0 {
            return fallback;
        }
        let count = (size as usize) / std::mem::size_of::<AudioDeviceID>();
        let mut ids = vec![0 as AudioDeviceID; count];
        if AudioObjectGetPropertyData(kAudioObjectSystemObject, &addr, 0, null(), &mut size, ids.as_mut_ptr() as *mut c_void) != 0 {
            return fallback;
        }

        for id in ids {
            let name_addr = AudioObjectPropertyAddress {
                mSelector: kAudioDevicePropertyDeviceNameCFString,
                mScope: kAudioObjectPropertyScopeGlobal,
                mElement: 0,
            };
            let mut cf_name: CFStringRef = std::ptr::null();
            let mut nsize = std::mem::size_of::<CFStringRef>() as u32;
            if AudioObjectGetPropertyData(id, &name_addr, 0, null(), &mut nsize, &mut cf_name as *mut _ as *mut c_void) != 0 {
                continue;
            }
            let Some(name) = cf_to_string(cf_name) else { continue };
            if name != device_name {
                continue;
            }

            let stream_addr = AudioObjectPropertyAddress {
                mSelector: kAudioDevicePropertyStreamConfiguration,
                mScope: kAudioDevicePropertyScopeOutput,
                mElement: 0,
            };
            let mut ssize: u32 = 0;
            if AudioObjectGetPropertyDataSize(id, &stream_addr, 0, null(), &mut ssize) != 0 || ssize == 0 {
                continue;
            }
            let mut raw_buf = vec![0u8; ssize as usize];
            if AudioObjectGetPropertyData(id, &stream_addr, 0, null(), &mut ssize, raw_buf.as_mut_ptr() as *mut c_void) != 0 {
                continue;
            }
            let abl = &*(raw_buf.as_ptr() as *const AudioBufferList);
            let n_bufs = abl.mNumberBuffers as usize;
            let buffers = std::slice::from_raw_parts(abl.mBuffers.as_ptr(), n_bufs);
            let out_ch: u32 = buffers.iter().map(|b| b.mNumberChannels).sum();
            if out_ch == 0 {
                continue;
            }

            for idx in 0..(channels as usize) {
                let ch_num = (idx + 1) as u32;
                let ch_addr = AudioObjectPropertyAddress {
                    mSelector: kAudioObjectPropertyElementName,
                    mScope: kAudioDevicePropertyScopeOutput,
                    mElement: ch_num,
                };
                let mut cf_ch: CFStringRef = std::ptr::null();
                let mut csize = std::mem::size_of::<CFStringRef>() as u32;
                if AudioObjectGetPropertyData(id, &ch_addr, 0, null(), &mut csize, &mut cf_ch as *mut _ as *mut c_void) == 0 {
                    if let Some(label) = cf_to_string(cf_ch) {
                        if !label.is_empty() && label != ch_num.to_string() {
                            fallback[idx] = label;
                        }
                    }
                }
            }
            return fallback;
        }
    }
    fallback
}

#[cfg(not(target_os = "macos"))]
fn macos_output_channel_names(_device_name: &str, channels: u16) -> Vec<String> {
    default_channel_names(channels)
}

pub fn list_output_devices() -> Result<Vec<OutputDeviceInfo>, String> {
    let host = cpal::default_host();
    let default = host.default_output_device().and_then(|d| d.name().ok());
    let devices = host.output_devices().map_err(|e| e.to_string())?;
    Ok(devices
        .filter_map(|d| {
            let name = d.name().ok()?;
            let cfg = d.default_output_config().ok()?;
            let channels = cfg.channels();
            let channel_names = macos_output_channel_names(&name, channels);
            Some(OutputDeviceInfo {
                id: name.clone(),
                is_default: default.as_deref() == Some(name.as_str()),
                name,
                channels,
                sample_rate: cfg.sample_rate().0,
                channel_names,
            })
        })
        .collect())
}

fn resolved_device_name(name: Option<&str>) -> Option<String> {
    let host = cpal::default_host();
    match name {
        None | Some("") | Some("default") => host.default_output_device().and_then(|d| d.name().ok()),
        Some(n) => Some(n.to_string()),
    }
}

fn find_device(name: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    match name {
        None | Some("") | Some("default") => host.default_output_device().ok_or_else(|| "找不到預設輸出裝置".to_string()),
        Some(n) => host
            .output_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.name().ok().as_deref() == Some(n))
            .ok_or_else(|| format!("找不到輸出裝置：{}", n)),
    }
}

fn build<T: SizedSample + FromSample<f32>>(device: &cpal::Device, config: &cpal::StreamConfig, mixer: Arc<Mutex<Mixer>>) -> Result<cpal::Stream, String> {
    let ch = (config.channels as usize).min(32).max(1);
    let device_ch = config.channels as usize;
    let mut scratch: Vec<f32> = vec![];
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let frames = data.len() / device_ch;
                scratch.resize(frames * ch, 0.0);
                if let Ok(mut m) = mixer.lock() {
                    m.render(&mut scratch, ch, None);
                } else {
                    scratch.iter_mut().for_each(|s| *s = 0.0);
                }
                for f in 0..frames {
                    for c in 0..device_ch {
                        data[f * device_ch + c] = T::from_sample(if c < ch { scratch[f * ch + c] } else { 0.0 });
                    }
                }
            },
            |e| eprintln!("audio stream error: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

fn open(device: &cpal::Device, mixer: Arc<Mutex<Mixer>>, buffer_frames: Option<u32>) -> Result<(cpal::Stream, u32, u16, Option<u32>), String> {
    let cfg = device.default_output_config().map_err(|e| e.to_string())?;
    let (fmt, sr, ch) = (cfg.sample_format(), cfg.sample_rate().0, cfg.channels());
    mixer.lock().unwrap().set_sample_rate(sr as f64);
    let fixed = match (buffer_frames, cfg.buffer_size()) {
        (Some(n), cpal::SupportedBufferSize::Range { min, max }) => Some(n.clamp(*min, *max)),
        _ => None,
    };
    let mut config: cpal::StreamConfig = cfg.into();
    if let Some(n) = fixed {
        config.buffer_size = cpal::BufferSize::Fixed(n);
    }
    let stream = match fmt {
        SampleFormat::F32 => build::<f32>(device, &config, mixer)?,
        SampleFormat::I16 => build::<i16>(device, &config, mixer)?,
        SampleFormat::U16 => build::<u16>(device, &config, mixer)?,
        SampleFormat::I32 => build::<i32>(device, &config, mixer)?,
        other => return Err(format!("不支援的取樣格式：{:?}", other)),
    };
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, sr, ch, fixed))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetronomeTarget {
    Main,
    Monitor,
    Dedicated,
}

fn apply_metronome_to_mixers(
    main: &Arc<Mutex<Mixer>>,
    monitor: &Option<Arc<Mutex<Mixer>>>,
    dedicated: &Option<Arc<Mutex<Mixer>>>,
    target: MetronomeTarget,
    cfg: MetronomeConfig,
    route: MetronomeRoute,
    monitor_only: bool,
    pulse: &Arc<AtomicU64>,
) {
    if !cfg.enabled {
        pulse.store(0, Ordering::Relaxed);
    }
    let effective = if target == MetronomeTarget::Main && monitor_only && monitor.is_some() {
        MetronomeTarget::Monitor
    } else {
        target
    };
    match effective {
        MetronomeTarget::Dedicated => {
            {
                let mut m = main.lock().unwrap();
                m.emit_pulse = false;
                let mut off = cfg.clone();
                off.enabled = false;
                off.muted = true;
                m.metronome.configure(off);
            }
            if let Some(mon_arc) = monitor {
                let mut mon = mon_arc.lock().unwrap();
                mon.emit_pulse = false;
                let mut off = cfg.clone();
                off.enabled = false;
                off.muted = true;
                mon.metronome.configure(off);
            }
            if let Some(met_arc) = dedicated {
                let mut met = met_arc.lock().unwrap();
                met.emit_pulse = true;
                met.metronome_route = route;
                met.metronome.configure(cfg);
            }
        }
        MetronomeTarget::Monitor => {
            {
                let mut m = main.lock().unwrap();
                m.emit_pulse = false;
                let mut off = cfg.clone();
                off.enabled = false;
                off.muted = true;
                m.metronome.configure(off);
            }
            if let Some(mon_arc) = monitor {
                let mut mon = mon_arc.lock().unwrap();
                mon.emit_pulse = true;
                mon.metronome_route = route;
                mon.metronome.configure(cfg);
            }
        }
        MetronomeTarget::Main => {
            {
                let mut m = main.lock().unwrap();
                m.emit_pulse = true;
                m.metronome_route = route;
                m.metronome.configure(cfg.clone());
            }
            if let Some(mon_arc) = monitor {
                let mut mon = mon_arc.lock().unwrap();
                mon.emit_pulse = false;
                mon.metronome_route = MetronomeRoute::Pair(0);
                mon.metronome.configure(cfg);
            }
        }
    }
}

fn preview_metronome_on_mixers(
    main: &Arc<Mutex<Mixer>>,
    monitor: &Option<Arc<Mutex<Mixer>>>,
    dedicated: &Option<Arc<Mutex<Mixer>>>,
    target: MetronomeTarget,
    kind: &str,
    preset: &str,
    pitch: f64,
    volume: f64,
    route: MetronomeRoute,
    monitor_only: bool,
) {
    let effective = if target == MetronomeTarget::Main && monitor_only && monitor.is_some() {
        MetronomeTarget::Monitor
    } else {
        target
    };
    match effective {
        MetronomeTarget::Dedicated => {
            if let Some(met_arc) = dedicated {
                let mut met = met_arc.lock().unwrap();
                met.metronome_route = route;
                met.metronome.trigger_preview(kind, preset, pitch, volume);
            }
        }
        MetronomeTarget::Monitor => {
            if let Some(mon_arc) = monitor {
                let mut mon = mon_arc.lock().unwrap();
                mon.metronome_route = route;
                mon.metronome.trigger_preview(kind, preset, pitch, volume);
            }
        }
        MetronomeTarget::Main => {
            {
                let mut m = main.lock().unwrap();
                m.metronome_route = route;
                m.metronome.trigger_preview(kind, preset, pitch, volume);
            }
            if let Some(mon_arc) = monitor {
                let mut mon = mon_arc.lock().unwrap();
                mon.metronome_route = MetronomeRoute::Pair(0);
                mon.metronome.trigger_preview(kind, preset, pitch, volume);
            }
        }
    }
}

/// Running output: keeps the streams alive and broadcasts hits to the main (and monitor) mixer,
/// plus an optional dedicated metronome stream.
pub struct AudioOutput {
    main: Arc<Mutex<Mixer>>,
    monitor: Option<Arc<Mutex<Mixer>>>,
    metronome: Option<Arc<Mutex<Mixer>>>,
    metronome_target: MetronomeTarget,
    _streams: Vec<cpal::Stream>,
    pub main_channels: u16,
    pub main_rate: u32,
    pub metronome_channels: u16,
    pub buffer_frames: Option<u32>,
    pub pulse: Arc<AtomicU64>,
}

impl AudioOutput {
    pub fn start(main_device: Option<&str>, monitor_device: Option<&str>, routing: Routing, pairs: [usize; crate::engine::PAD_COUNT], buffer_frames: Option<u32>) -> Result<Self, String> {
        Self::start_with_pulse(main_device, monitor_device, routing, pairs, buffer_frames, Arc::new(AtomicU64::new(0)))
    }
    pub fn start_with_pulse(main_device: Option<&str>, monitor_device: Option<&str>, routing: Routing, pairs: [usize; crate::engine::PAD_COUNT], buffer_frames: Option<u32>, pulse: Arc<AtomicU64>) -> Result<Self, String> {
        Self::start_full(main_device, monitor_device, None, routing, pairs, buffer_frames, pulse)
    }
    pub fn start_full(
        main_device: Option<&str>,
        monitor_device: Option<&str>,
        metronome_device: Option<&str>,
        routing: Routing,
        pairs: [usize; crate::engine::PAD_COUNT],
        buffer_frames: Option<u32>,
        pulse: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        let main = Arc::new(Mutex::new(Mixer::with_pulse(48000.0, pulse.clone())));
        {
            let mut m = main.lock().unwrap();
            m.routing = routing;
            m.pairs = pairs;
        }
        let (s1, rate, ch, frames) = open(&find_device(main_device)?, main.clone(), buffer_frames)?;
        let mut streams = vec![s1];
        let mut monitor = None;
        let mut mon_ch = ch;
        if let Some(name) = monitor_device.filter(|n| !n.is_empty()) {
            let mon = Arc::new(Mutex::new(Mixer::with_pulse(48000.0, pulse.clone())));
            match open(&find_device(Some(name))?, mon.clone(), buffer_frames) {
                Ok((s2, _, c2, _)) => {
                    streams.push(s2);
                    monitor = Some(mon);
                    mon_ch = c2;
                }
                Err(e) => return Err(format!("監聽輸出開啟失敗：{}", e)),
            }
        }

        let main_resolved = resolved_device_name(main_device);
        let mon_resolved = monitor_device.filter(|n| !n.is_empty()).and_then(|n| resolved_device_name(Some(n)));
        let met_req = metronome_device.map(str::trim).filter(|n| !n.is_empty() && *n != "same" && *n != "main");
        let mut metronome = None;
        let mut metronome_channels = ch;
        let metronome_target = match met_req {
            None => MetronomeTarget::Main,
            Some("monitor") => {
                if monitor.is_some() {
                    metronome_channels = mon_ch;
                    MetronomeTarget::Monitor
                } else {
                    MetronomeTarget::Main
                }
            }
            Some(req) => {
                let req_resolved = resolved_device_name(Some(req));
                if req_resolved == main_resolved {
                    MetronomeTarget::Main
                } else if monitor.is_some() && req_resolved == mon_resolved {
                    metronome_channels = mon_ch;
                    MetronomeTarget::Monitor
                } else {
                    let met = Arc::new(Mutex::new(Mixer::with_pulse(48000.0, pulse.clone())));
                    match open(&find_device(Some(req))?, met.clone(), buffer_frames) {
                        Ok((s3, _, c3, _)) => {
                            streams.push(s3);
                            metronome = Some(met);
                            metronome_channels = c3;
                            MetronomeTarget::Dedicated
                        }
                        Err(e) => return Err(format!("節拍器輸出開啟失敗：{}", e)),
                    }
                }
            }
        };

        Ok(Self {
            main,
            monitor,
            metronome,
            metronome_target,
            _streams: streams,
            main_channels: ch,
            main_rate: rate,
            metronome_channels,
            buffer_frames: frames,
            pulse,
        })
    }
    pub fn start_voices(&self, pad: Option<usize>, layers: Vec<Arc<Prepared>>) {
        if let Some(m) = &self.monitor { m.lock().unwrap().start(pad, layers.clone()); }
        self.main.lock().unwrap().start(pad, layers);
    }
    pub fn stop_pad(&self, pad: usize) { self.main.lock().unwrap().stop_pad(pad); if let Some(m) = &self.monitor { m.lock().unwrap().stop_pad(pad); } }
    pub fn stop_all(&self) { self.main.lock().unwrap().stop_all(); if let Some(m) = &self.monitor { m.lock().unwrap().stop_all(); } }
    pub fn set_routing(&self, routing: Routing, pairs: [usize; crate::engine::PAD_COUNT]) { let mut m = self.main.lock().unwrap(); m.routing = routing; m.pairs = pairs; }
    pub fn set_mono(&self, mono: bool) { self.main.lock().unwrap().mono = mono; if let Some(m) = &self.monitor { m.lock().unwrap().mono = mono; } }
    pub fn start_metronome(&self, click: Arc<Prepared>, monitor_only: bool) {
        if let Some(m) = &self.monitor { m.lock().unwrap().start(Some(99), vec![click.clone()]); }
        if !monitor_only || self.monitor.is_none() { self.main.lock().unwrap().start(Some(99), vec![click]); }
    }
    pub fn set_metronome(&self, cfg: MetronomeConfig, route: MetronomeRoute, monitor_only: bool) {
        apply_metronome_to_mixers(&self.main, &self.monitor, &self.metronome, self.metronome_target, cfg, route, monitor_only, &self.pulse);
    }
    pub fn preview_metronome(&self, kind: &str, preset: &str, pitch: f64, volume: f64, route: MetronomeRoute, monitor_only: bool) {
        preview_metronome_on_mixers(&self.main, &self.monitor, &self.metronome, self.metronome_target, kind, preset, pitch, volume, route, monitor_only);
    }
    pub fn metronome_pulse(&self) -> (u32, u8, u8, u8) {
        let p = self.pulse.load(Ordering::Relaxed);
        (((p >> 16) as u32), ((p >> 8) & 0xff) as u8, ((p >> 2) & 0x3f) as u8, (p & 0x3) as u8)
    }
    pub fn active_voices(&self) -> usize { self.main.lock().unwrap().active_voices() }
}

/// Thread-safe handle: the audio streams live on their own thread (cpal streams are not `Send` on every platform),
/// the mixers are shared. Dropping the handle stops the streams. This is what the app keeps in its state.
pub struct AudioHandle {
    main: Arc<Mutex<Mixer>>,
    monitor: Option<Arc<Mutex<Mixer>>>,
    metronome: Option<Arc<Mutex<Mixer>>>,
    metronome_target: MetronomeTarget,
    pulse: Arc<AtomicU64>,
    pub channels: u16,
    pub sample_rate: u32,
    pub metronome_channels: u16,
    pub buffer_frames: Option<u32>,
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
type ReadyTuple = (
    Arc<Mutex<Mixer>>,
    Option<Arc<Mutex<Mixer>>>,
    Option<Arc<Mutex<Mixer>>>,
    MetronomeTarget,
    Arc<AtomicU64>,
    u16,
    u32,
    u16,
    Option<u32>,
);
type Ready = Result<ReadyTuple, String>;

impl AudioHandle {
    pub fn start(main_device: Option<String>, monitor_device: Option<String>, routing: Routing, pairs: [usize; crate::engine::PAD_COUNT], buffer_frames: Option<u32>) -> Result<Self, String> {
        Self::start_with_pulse(main_device, monitor_device, routing, pairs, buffer_frames, Arc::new(AtomicU64::new(0)))
    }
    pub fn start_with_pulse(main_device: Option<String>, monitor_device: Option<String>, routing: Routing, pairs: [usize; crate::engine::PAD_COUNT], buffer_frames: Option<u32>, pulse: Arc<AtomicU64>) -> Result<Self, String> {
        Self::start_full(main_device, monitor_device, None, routing, pairs, buffer_frames, pulse)
    }
    pub fn start_full(
        main_device: Option<String>,
        monitor_device: Option<String>,
        metronome_device: Option<String>,
        routing: Routing,
        pairs: [usize; crate::engine::PAD_COUNT],
        buffer_frames: Option<u32>,
        pulse: Arc<AtomicU64>,
    ) -> Result<Self, String> {
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Ready>();
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("core-sx-audio".into())
            .spawn(move || {
                match AudioOutput::start_full(
                    main_device.as_deref(),
                    monitor_device.as_deref(),
                    metronome_device.as_deref(),
                    routing,
                    pairs,
                    buffer_frames,
                    pulse,
                ) {
                    Ok(out) => {
                        let _ = ready_tx.send(Ok((
                            out.main.clone(),
                            out.monitor.clone(),
                            out.metronome.clone(),
                            out.metronome_target,
                            out.pulse.clone(),
                            out.main_channels,
                            out.main_rate,
                            out.metronome_channels,
                            out.buffer_frames,
                        )));
                        let _ = stop_rx.recv(); // keep the streams alive until the handle is dropped
                        drop(out);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv().map_err(|_| "音訊執行緒意外結束".to_string())? {
            Ok((main, monitor, metronome, metronome_target, pulse, channels, sample_rate, metronome_channels, buffer_frames)) => Ok(Self {
                main,
                monitor,
                metronome,
                metronome_target,
                pulse,
                channels,
                sample_rate,
                metronome_channels,
                buffer_frames,
                stop: Some(stop_tx),
                thread: Some(thread),
            }),
            Err(e) => {
                let _ = thread.join();
                Err(e)
            }
        }
    }
    pub fn start_voices(&self, pad: Option<usize>, layers: Vec<Arc<Prepared>>) {
        if let Some(m) = &self.monitor { m.lock().unwrap().start(pad, layers.clone()); }
        self.main.lock().unwrap().start(pad, layers);
    }
    pub fn stop_pad(&self, pad: usize) { self.main.lock().unwrap().stop_pad(pad); if let Some(m) = &self.monitor { m.lock().unwrap().stop_pad(pad); } }
    pub fn stop_all(&self) { self.main.lock().unwrap().stop_all(); if let Some(m) = &self.monitor { m.lock().unwrap().stop_all(); } }
    pub fn set_routing(&self, routing: Routing, pairs: [usize; crate::engine::PAD_COUNT]) { let mut m = self.main.lock().unwrap(); m.routing = routing; m.pairs = pairs; }
    pub fn set_mono(&self, mono: bool) { self.main.lock().unwrap().mono = mono; if let Some(m) = &self.monitor { m.lock().unwrap().mono = mono; } }
    pub fn start_metronome(&self, click: Arc<Prepared>, monitor_only: bool) {
        if let Some(m) = &self.monitor { m.lock().unwrap().start(Some(99), vec![click.clone()]); }
        if !monitor_only || self.monitor.is_none() { self.main.lock().unwrap().start(Some(99), vec![click]); }
    }
    pub fn set_metronome(&self, cfg: MetronomeConfig, route: MetronomeRoute, monitor_only: bool) {
        apply_metronome_to_mixers(&self.main, &self.monitor, &self.metronome, self.metronome_target, cfg, route, monitor_only, &self.pulse);
    }
    pub fn preview_metronome(&self, kind: &str, preset: &str, pitch: f64, volume: f64, route: MetronomeRoute, monitor_only: bool) {
        preview_metronome_on_mixers(&self.main, &self.monitor, &self.metronome, self.metronome_target, kind, preset, pitch, volume, route, monitor_only);
    }
    pub fn metronome_pulse(&self) -> (u32, u8, u8, u8) {
        let p = self.pulse.load(Ordering::Relaxed);
        (((p >> 16) as u32), ((p >> 8) & 0xff) as u8, ((p >> 2) & 0x3f) as u8, (p & 0x3) as u8)
    }
    pub fn active_voices(&self) -> usize { self.main.lock().unwrap().active_voices() }
    /// Library preview: replaces the previous preview, never touches pad voices.
    pub fn start_preview(&self, layer: Arc<Prepared>) { self.stop_preview(); self.start_voices(None, vec![layer]); }
    pub fn stop_preview(&self) { self.main.lock().unwrap().stop_unassigned(); if let Some(m) = &self.monitor { m.lock().unwrap().stop_unassigned(); } }
    pub fn has_monitor(&self) -> bool { self.monitor.is_some() }
    pub fn has_dedicated_metronome(&self) -> bool { self.metronome.is_some() }
}
impl Drop for AudioHandle {
    fn drop(&mut self) { drop(self.stop.take()); if let Some(t) = self.thread.take() { let _ = t.join(); } }
}
