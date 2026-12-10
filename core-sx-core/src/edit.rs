//! Waveform editing pipeline (port of `renderEditedBuffer`, `makeEditedBuffer`, `encodeWav`)
//! plus WAV decoding. Reverse follows the v1.1.1 behaviour: the WHOLE file is mirrored first and
//! START / END then select a range on the mirrored waveform (handles stay put on a fixed waveform).
use crate::fx::{AudioBuf, Chs};
use crate::models::WaveformEditState;

fn clamp(n: f64, min: f64, max: f64) -> f64 { min.max(max.min(n)) }

pub fn default_edits() -> WaveformEditState {
    WaveformEditState { start: 0.0, end: 1.0, fade_in: 0.0, fade_out: 0.0, normalize: false, pitch: 0.0, speed: 1.0, fade_in_curve: 0.5, fade_out_curve: 0.5, play_mode: Some("oneShot".into()), reverse: Some(false) }
}
pub fn fade_in_gain(t: f64, curve: f64) -> f64 { clamp(t, 0.0, 1.0).powf((curve * 2.0).max(0.05)) }
pub fn fade_out_gain(t: f64, curve: f64) -> f64 { clamp(t, 0.0, 1.0).powf((curve * 2.0).max(0.05)) }

/// START / END (ratios) → sample range, exactly as `renderEditedBuffer` computes it.
pub fn edit_range(len: usize, e: &WaveformEditState) -> (usize, usize) {
    let rs = ((clamp(e.start, 0.0, 0.999) * len as f64).floor().max(0.0)) as usize;
    let re = len.min((rs + 1).max((clamp(e.end, e.start + 0.001, 1.0) * len as f64).floor() as usize));
    (rs, re)
}

/// Phase-locked multi-channel WSOLA time-stretching (`alpha` = target_len / input_len).
/// Preserves pitch while changing duration; uses channel 0 (or mono sum) for similarity search
/// so stereo channels stay phase-coherent.
pub fn time_stretch(channels: &[Vec<f32>], alpha: f64, sample_rate: f64) -> Vec<Vec<f32>> {
    if channels.is_empty() { return vec![]; }
    let in_len = channels[0].len();
    if in_len == 0 { return channels.to_vec(); }
    let alpha = clamp(alpha, 0.1, 10.0);
    let out_len = ((in_len as f64) * alpha).round().max(1.0) as usize;
    if (alpha - 1.0).abs() < 1e-4 || in_len < 64 {
        return channels.iter().map(|c| {
            let mut v = vec![0f32; out_len];
            for i in 0..out_len.min(c.len()) { v[i] = c[i]; }
            v
        }).collect();
    }

    // ~24 ms Hann window (even, >= 32, <= in_len/2) with 75% overlap (synthesis hop = win/4)
    let mut win = ((sample_rate * 0.020).round() as usize).clamp(32, 1024);
    if win > in_len / 2 { win = (in_len / 2).max(16); }
    win = (win / 4).max(4) * 4;
    let hop_s = (win / 4).max(1);
    let hop_a = (hop_s as f64) / alpha;
    let search = (win / 4).max(4);

    // Symmetric non-zero-endpoint Hann window (`i + 0.5`) so sample 0 is never divided by 0
    let hann: Vec<f64> = (0..win)
        .map(|i| 0.5 * (1.0 - (2.0 * std::f64::consts::PI * (i as f64 + 0.5) / win as f64).cos()))
        .collect();

    // Mono reference for similarity matching
    let mono: Vec<f64> = (0..in_len).map(|i| {
        channels.iter().map(|c| c[i] as f64).sum::<f64>() / channels.len() as f64
    }).collect();

    let mut out_chs: Vec<Vec<f64>> = vec![vec![0.0; out_len + win]; channels.len()];
    let mut norm = vec![0.0f64; out_len + win];

    let mut out_pos = 0usize;
    let mut step = 0usize;
    let mut prev_in_pos = 0isize;
    let inv_ch = 1.0 / channels.len() as f64;
    let mut tail = Vec::with_capacity(256);

    while out_pos < out_len {
        let target_in = ((step as f64) * hop_a).round() as isize;
        let max_start = (in_len as isize - win as isize).max(0);
        let in_start = if step == 0 {
            0
        } else {
            // Ideal continuation from previous frame if no stretch were happening
            let natural = prev_in_pos + hop_s as isize;
            let lo = (target_in - search as isize).clamp(0, max_start);
            let hi = (target_in + search as isize).clamp(0, max_start);
            if natural >= 0 && natural <= max_start && lo == hi {
                lo as usize
            } else {
                // Precompute normalized mono tail once per hop (~100x faster than computing inside cand loop)
                let ov = (win - hop_s).min(out_len.saturating_sub(out_pos)).min(256).max(1);
                tail.clear();
                let mut den_a = 0.0f64;
                for k in 0..ov {
                    let mut synth_val = 0.0;
                    for ch in out_chs.iter() { synth_val += ch[out_pos + k]; }
                    let a = (synth_val * inv_ch) / norm[out_pos + k].max(1e-9);
                    den_a += a * a;
                    tail.push(a);
                }
                let score_at = |cand: isize| -> f64 {
                    let c = cand as usize;
                    let mut num = 0.0f64;
                    let mut den_b = 0.0f64;
                    for k in 0..ov {
                        let b = mono[c + k];
                        num += tail[k] * b;
                        den_b += b * b;
                    }
                    let denom = (den_a * den_b).sqrt();
                    if denom > 1e-12 { num / denom } else { 0.0 }
                };
                let mut best = target_in.clamp(0, max_start);
                let mut best_score = f64::NEG_INFINITY;
                let mut cand = lo;
                while cand <= hi {
                    let score = score_at(cand);
                    if score > best_score { best_score = score; best = cand; }
                    cand += 4;
                }
                let fine_lo = (best - 3).max(lo);
                let fine_hi = (best + 3).min(hi);
                for fcand in fine_lo..=fine_hi {
                    let score = score_at(fcand);
                    if score > best_score { best_score = score; best = fcand; }
                }
                best as usize
            }
        };

        for k in 0..win {
            let w = hann[k];
            let src_idx = (in_start + k).min(in_len - 1);
            for (ch_i, ch) in channels.iter().enumerate() {
                out_chs[ch_i][out_pos + k] += (ch[src_idx] as f64) * w;
            }
            norm[out_pos + k] += w;
        }
        prev_in_pos = in_start as isize;
        out_pos += hop_s;
        step += 1;
    }

    out_chs.into_iter().map(|ch| {
        (0..out_len).map(|i| {
            let n = norm[i];
            if n > 1e-9 { (ch[i] / n) as f32 } else { 0.0 }
        }).collect()
    }).collect()
}

fn resample_linear(channels: &[Vec<f32>], rate: f64, target_len: usize) -> Vec<Vec<f32>> {
    channels.iter().map(|src| {
        let slen = src.len();
        if slen == 0 { return vec![0.0; target_len]; }
        (0..target_len).map(|i| {
            let pos = ((i as f64) * rate).min((slen - 1) as f64);
            let i0 = pos.floor() as usize;
            let i1 = (slen - 1).min(i0 + 1);
            let frac = pos - i0 as f64;
            (src[i0] as f64 * (1.0 - frac) + src[i1] as f64 * frac) as f32
        }).collect()
    }).collect()
}

/// Output buffer plus `(rs, region_len)` when independent pitch & speed modulation are applied.
/// When `pitch == 0` and `speed == 1.0`, output matches `render_edited_buffer` bit-for-bit.
pub fn render_modulated_buffer(buf: &AudioBuf, e: &WaveformEditState) -> (AudioBuf, usize, usize) {
    let len_total = buf.len();
    let (rs, re) = edit_range(len_total, e);
    let in_len = (re - rs).max(1);
    let reverse = e.reverse.unwrap_or(false);
    let speed = if e.speed.is_finite() && e.speed > 0.0 { clamp(e.speed, 0.25, 4.0) } else { 1.0 };
    let pitch = if e.pitch.is_finite() { clamp(e.pitch, -24.0, 24.0) } else { 0.0 };
    let pitch_rate = 2f64.powf(pitch / 12.0);
    let out_len = ((in_len as f64) / speed).round().max(1.0) as usize;
    let duration = buf.duration().max(0.001);

    let mirrored: Vec<Vec<f32>> = buf.channels.iter().map(|ch| {
        if reverse { ch.iter().rev().copied().collect() } else { ch.clone() }
    }).collect();
    let region_in: Vec<Vec<f32>> = mirrored.iter().map(|ch| ch[rs..re].to_vec()).collect();

    let mut processed = if pitch.abs() > 0.001 || (speed - 1.0).abs() > 0.001 {
        let stretch_alpha = pitch_rate / speed;
        let stretched = if (stretch_alpha - 1.0).abs() > 1e-4 {
            time_stretch(&region_in, stretch_alpha, buf.sample_rate)
        } else {
            region_in
        };
        if (pitch_rate - 1.0).abs() > 1e-4 {
            resample_linear(&stretched, pitch_rate, out_len)
        } else {
            stretched
        }
    } else {
        region_in
    };

    let region_dur = (out_len as f64 / buf.sample_rate.max(1.0)).max(0.001);
    let orig_region_dur = (in_len as f64 / buf.sample_rate.max(1.0)).max(0.001);
    // Keep fade-in/out proportion consistent with source timeline (scaled by 1/speed)
    let fade_scale = region_dur / orig_region_dur;
    let fi = out_len.min(((e.fade_in * fade_scale) / duration * out_len as f64).floor() as usize);
    let fo = out_len.min(((e.fade_out * fade_scale) / duration * out_len as f64).floor() as usize);

    for ch_vec in processed.iter_mut() {
        if ch_vec.len() < out_len { ch_vec.resize(out_len, 0.0); }
        for i in 0..out_len {
            let mut v = ch_vec[i] as f64;
            if fi > 0 && i < fi { v *= ((i as f64) / ((fi - 1).max(1) as f64)).powf((e.fade_in_curve * 2.0).max(0.05)); }
            if fo > 0 && i >= out_len - fo { v *= (((out_len - 1 - i) as f64) / ((fo - 1).max(1) as f64)).powf((e.fade_out_curve * 2.0).max(0.05)); }
            ch_vec[i] = v as f32;
        }
    }

    if e.normalize {
        let mut peak = 0f64;
        for c in &processed { for v in &c[..out_len] { peak = peak.max((*v as f64).abs()); } }
        if peak > 1e-5 {
            let mul = 0.98 / peak;
            for c in processed.iter_mut() { for v in c[..out_len].iter_mut() { *v = (*v as f64 * mul) as f32; } }
        }
    }

    let mut out: Chs = Vec::with_capacity(buf.channels.len());
    for (idx, src_ch) in mirrored.iter().enumerate() {
        let mut dst = Vec::with_capacity(rs + out_len + (len_total - re));
        dst.extend_from_slice(&src_ch[..rs]);
        dst.extend_from_slice(&processed[idx][..out_len]);
        dst.extend_from_slice(&src_ch[re..]);
        out.push(dst);
    }

    (AudioBuf { channels: out, sample_rate: buf.sample_rate }, rs, out_len)
}

/// Full-length output: samples outside [START, END] keep the (possibly mirrored) source.
pub fn render_edited_buffer(buf: &AudioBuf, e: &WaveformEditState) -> AudioBuf {
    let len_total = buf.len();
    let (rs, re) = edit_range(len_total, e);
    let len = (re - rs).max(1);
    let reverse = e.reverse.unwrap_or(false);
    let duration = buf.duration().max(0.001);
    let pitch_rate = 2f64.powf(e.pitch / 12.0);
    let mut out: Chs = Vec::with_capacity(buf.channels.len());
    for ch in &buf.channels {
        let src: Vec<f32> = if reverse { ch.iter().rev().copied().collect() } else { ch.clone() };
        let mut dst = src.clone();
        let mut selected: Vec<f32> = src[rs..re].to_vec();
        if e.pitch.abs() > 0.001 {
            let mut pitched = vec![0f32; len];
            for i in 0..len {
                let pos = ((i as f64) * pitch_rate).min((len - 1) as f64);
                let i0 = pos.floor() as usize; let i1 = (len - 1).min(i0 + 1); let frac = pos - i0 as f64;
                pitched[i] = (selected.get(i0).copied().unwrap_or(0.0) as f64 * (1.0 - frac) + selected.get(i1).copied().unwrap_or(0.0) as f64 * frac) as f32;
            }
            selected = pitched;
        }
        let fi = len.min((e.fade_in / duration * len as f64).floor() as usize);
        let fo = len.min((e.fade_out / duration * len as f64).floor() as usize);
        for i in 0..len {
            let mut v = selected[i] as f64;
            if fi > 0 && i < fi { v *= ((i as f64) / ((fi - 1).max(1) as f64)).powf((e.fade_in_curve * 2.0).max(0.05)); }
            if fo > 0 && i >= len - fo { v *= (((len - 1 - i) as f64) / ((fo - 1).max(1) as f64)).powf((e.fade_out_curve * 2.0).max(0.05)); }
            dst[rs + i] = v as f32;
        }
        out.push(dst);
    }
    if e.normalize {
        let mut peak = 0f64;
        for c in &out { for v in &c[rs..re] { peak = peak.max((*v as f64).abs()); } }
        if peak > 1e-5 { let mul = 0.98 / peak; for c in out.iter_mut() { for v in c[rs..re].iter_mut() { *v = (*v as f64 * mul) as f32; } } }
    }
    AudioBuf { channels: out, sample_rate: buf.sample_rate }
}

/// Editor-mode output: only the START..END region (with fades / normalize), as in `makeEditedBuffer`.
pub fn make_trimmed_buffer(buf: &AudioBuf, e: &WaveformEditState) -> AudioBuf {
    let len = buf.len();
    let range_start = (clamp(e.start, 0.0, 0.99) * len as f64).floor() as usize;
    let range_end = len.min((range_start + 1).max((clamp(e.end, e.start + 0.001, 1.0) * len as f64).floor() as usize));
    let mut out: Chs = buf.channels.iter().map(|c| c[range_start..range_end].to_vec()).collect();
    let n = range_end - range_start;
    let edit_duration = (n as f64 / buf.sample_rate).max(0.001);
    let fade_in_s = n.min((e.fade_in / edit_duration * n as f64).floor() as usize);
    let fade_out_s = n.min((e.fade_out / edit_duration * n as f64).floor() as usize);
    for d in out.iter_mut() {
        for i in 0..n {
            if fade_in_s > 0 && i < fade_in_s { d[i] = (d[i] as f64 * fade_in_gain(i as f64 / (fade_in_s - 1).max(1) as f64, e.fade_in_curve)) as f32; }
            if fade_out_s > 0 && i >= n - fade_out_s { d[i] = (d[i] as f64 * fade_out_gain((n - 1 - i) as f64 / (fade_out_s - 1).max(1) as f64, e.fade_out_curve)) as f32; }
        }
    }
    if e.normalize {
        let peak = out.iter().flatten().fold(0f64, |m, v| m.max((*v as f64).abs()));
        if peak > 1e-5 { let mul = 0.98 / peak; for d in out.iter_mut() { for v in d.iter_mut() { *v = (*v as f64 * mul) as f32; } } }
    }
    AudioBuf { channels: out, sample_rate: buf.sample_rate }
}

/// 16-bit PCM WAV, identical byte layout to the original `encodeWav`.
pub fn encode_wav(b: &AudioBuf) -> Vec<u8> {
    let (ch, rate, frames) = (b.channels.len() as u32, b.sample_rate as u32, b.len() as u32);
    let data_size = frames * ch * 2;
    let mut o = Vec::with_capacity(44 + data_size as usize);
    o.extend_from_slice(b"RIFF"); o.extend_from_slice(&(36 + data_size).to_le_bytes()); o.extend_from_slice(b"WAVE");
    o.extend_from_slice(b"fmt "); o.extend_from_slice(&16u32.to_le_bytes()); o.extend_from_slice(&1u16.to_le_bytes()); o.extend_from_slice(&(ch as u16).to_le_bytes());
    o.extend_from_slice(&rate.to_le_bytes()); o.extend_from_slice(&(rate * ch * 2).to_le_bytes()); o.extend_from_slice(&((ch * 2) as u16).to_le_bytes()); o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data"); o.extend_from_slice(&data_size.to_le_bytes());
    for i in 0..frames as usize { for c in &b.channels {
        let s = clamp(c[i] as f64, -1.0, 1.0);
        o.extend_from_slice(&((if s < 0.0 { s * 32768.0 } else { s * 32767.0 }) as i16).to_le_bytes());
    } }
    o
}

#[derive(Debug, thiserror::Error)]
pub enum DecodeError { #[error("無法解碼音訊：{0}")] Wav(String), #[error("音訊檔案是空的")] Empty }

/// Decodes a WAV (8 / 16 / 24 / 32-bit integer or 32-bit float) into planar f32.
pub fn decode_wav(bytes: &[u8]) -> Result<AudioBuf, DecodeError> {
    let mut r = hound::WavReader::new(std::io::Cursor::new(bytes)).map_err(|e| DecodeError::Wav(e.to_string()))?;
    let spec = r.spec(); let nch = spec.channels as usize;
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>().map_err(|e| DecodeError::Wav(e.to_string()))?,
        hound::SampleFormat::Int => { let scale = 1.0 / (1i64 << (spec.bits_per_sample - 1)) as f64; r.samples::<i32>().map(|s| s.map(|v| (v as f64 * scale) as f32)).collect::<Result<_, _>>().map_err(|e| DecodeError::Wav(e.to_string()))? }
    };
    if nch == 0 || interleaved.is_empty() { return Err(DecodeError::Empty); }
    let frames = interleaved.len() / nch;
    let channels = (0..nch).map(|c| (0..frames).map(|i| interleaved[i * nch + c]).collect()).collect();
    Ok(AudioBuf { channels, sample_rate: spec.sample_rate as f64 })
}
