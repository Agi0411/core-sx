//! Decodes the formats the sound library supports (wav, aif/aiff/aifc, mp3, ogg/oga, flac, m4a/mp4/aac, webm/weba)
//! into planar f32. WAV takes the fast `hound` path; everything else goes through symphonia.
//! Opus (.opus, Ogg / WebM Opus) is decoded with libopus when built with `--features opus`; without it those files report a clear error.
use crate::edit::{decode_wav, DecodeError};
use crate::fx::{AudioBuf, Chs};
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub fn decode_audio(bytes: &[u8], ext_hint: Option<&str>) -> Result<AudioBuf, DecodeError> {
    let ext = ext_hint.map(|e| e.trim_start_matches('.').to_lowercase());
    if matches!(ext.as_deref(), Some("wav") | Some("wave")) || bytes.starts_with(b"RIFF") {
        if let Ok(b) = decode_wav(bytes) { return Ok(b); }
    }
    decode_with_symphonia(bytes, ext.as_deref())
}

pub fn decode_file(path: &Path) -> Result<AudioBuf, DecodeError> {
    let bytes = std::fs::read(path).map_err(|e| DecodeError::Wav(e.to_string()))?;
    decode_audio(&bytes, path.extension().map(|e| e.to_string_lossy().into_owned()).as_deref())
}

fn decode_with_symphonia(bytes: &[u8], ext: Option<&str>) -> Result<AudioBuf, DecodeError> {
    let err = |m: String| DecodeError::Wav(m);
    let mss = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes.to_vec())), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = ext { hint.with_extension(e); }
    let probed = symphonia::default::get_probe().format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default()).map_err(|e| err(e.to_string()))?;
    let mut format = probed.format;
    let track = format.default_track().ok_or_else(|| err("沒有音訊軌".into()))?.clone();
    let mut decoder = match symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()) {
        Ok(d) => d,
        Err(e) => {
            if track.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_OPUS {
                #[cfg(feature = "opus")] { return decode_opus(&mut *format, &track); }
                #[cfg(not(feature = "opus"))] { return Err(err("Opus 需要 libopus：執行 brew install opus pkg-config 後，以 --features opus 重新編譯".into())); }
            }
            return Err(err(e.to_string()));
        }
    };
    let mut planar: Chs = vec![];
    let mut rate = track.codec_params.sample_rate.unwrap_or(44100) as f64;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(err(e.to_string())),
        };
        if packet.track_id() != track.id { continue; }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec(); rate = spec.rate as f64;
                let nch = spec.channels.count();
                if planar.is_empty() { planar = vec![vec![]; nch]; }
                let mut sb = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                sb.copy_interleaved_ref(decoded);
                for frame in sb.samples().chunks(nch) { for (c, s) in frame.iter().enumerate() { planar[c].push(*s); } }
            }
            Err(SymError::DecodeError(_)) => continue,   // skip a corrupt packet like browsers do
            Err(e) => return Err(err(e.to_string())),
        }
    }
    if planar.is_empty() || planar[0].is_empty() { return Err(DecodeError::Empty); }
    Ok(AudioBuf { channels: planar, sample_rate: rate })
}

/// Opus packets → f32 at 48 kHz (mono / stereo; pre-skip and output gain from the OpusHead are applied).
#[cfg(feature = "opus")]
fn decode_opus(format: &mut dyn symphonia::core::formats::FormatReader, track: &symphonia::core::formats::Track) -> Result<AudioBuf, DecodeError> {
    let err = |m: String| DecodeError::Wav(m);
    let head = track.codec_params.extra_data.as_deref().ok_or_else(|| err("Opus 缺少標頭".into()))?;
    if head.len() < 19 || &head[..8] != b"OpusHead" { return Err(err("Opus 標頭無效".into())); }
    let channels = head[9] as usize;
    let pre_skip = u16::from_le_bytes([head[10], head[11]]) as usize;
    let gain = 10f32.powf(i16::from_le_bytes([head[16], head[17]]) as f32 / 256.0 / 20.0);
    if !(1..=2).contains(&channels) || head[18] != 0 { return Err(err("目前只支援單聲道 / 立體聲的 Opus".into())); }
    let mut dec = opus::Decoder::new(48000, if channels == 1 { opus::Channels::Mono } else { opus::Channels::Stereo }).map_err(|e| err(e.to_string()))?;
    let mut planar: Chs = vec![vec![]; channels];
    let mut buf = vec![0f32; 5760 * channels];   // 120 ms is the longest Opus frame
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(err(e.to_string())),
        };
        if packet.track_id() != track.id { continue; }
        let n = match dec.decode_float(&packet.data, &mut buf, false) { Ok(n) => n, Err(_) => continue };
        for f in 0..n { for c in 0..channels { planar[c].push(buf[f * channels + c] * gain); } }
    }
    for c in planar.iter_mut() { let skip = pre_skip.min(c.len()); c.drain(..skip); }
    if planar[0].is_empty() { return Err(DecodeError::Empty); }
    Ok(AudioBuf { channels: planar, sample_rate: 48000.0 })
}
