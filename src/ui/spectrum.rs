//! A scrolling spectrum of a local audio file, in the terminal (`sonostune
//! spectrum`, feature `spectrum`). Decodes with symphonia (pure Rust, no
//! system codecs), Hann window, FFT, log-spaced bands.

use std::path::Path;

use rustfft::{num_complex::Complex, FftPlanner};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::R;

const FFT_SIZE: usize = 2048;

/// The terminal shows at most this many lines (FFT frames).
const MAX_FRAMES: usize = 400;

/// How much of a file `terminal_spectrum` reads: enough for MAX_FRAMES at
/// 30 lines a second, so a four-hour mix doesn't get decoded in full.
const READ_SECS: f64 = 30.0;

/// Decode up to `max_secs` of a file to mono f32 samples + sample rate.
pub fn decode_mono(path: &Path, max_secs: f64) -> R<(Vec<f32>, u32)> {
    let file = std::fs::File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("there is no audio in that file. Try an MP3, FLAC, WAV or M4A file.")?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or("there is no audio in that file. Try an MP3, FLAC, WAV or M4A file.")?;
    let sr = params.sample_rate.unwrap_or(44100);
    let limit = (max_secs * f64::from(sr)) as usize;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())?;

    let mut out: Vec<f32> = Vec::new();
    let mut frame_buf: Vec<f32> = Vec::new();
    while out.len() < limit {
        let Ok(Some(packet)) = format.next_packet() else { break };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let chans = decoded.num_planes().max(1);
                decoded.copy_to_vec_interleaved(&mut frame_buf);
                for frame in frame_buf.chunks(chans) {
                    out.push(frame.iter().copied().sum::<f32>() / chans as f32);
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if out.is_empty() {
        return Err("couldn't read any audio from that file. Try an MP3, FLAC, WAV or M4A file.".into());
    }
    out.truncate(limit);
    Ok((out, sr))
}

/// Log-spaced band magnitudes for one window of samples.
pub fn spectrum(window: &[f32], bands: usize) -> Vec<f32> {
    let n = window.len();
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut buf: Vec<Complex<f32>> = window
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            // Hann window
            let w = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (n as f32 - 1.0)).cos();
            Complex { re: s * w, im: 0.0 }
        })
        .collect();
    fft.process(&mut buf);

    let half = n / 2;
    let mags: Vec<f32> = buf[..half].iter().map(|c| c.norm()).collect();
    let mut out = vec![0.0f32; bands];
    for (b, slot) in out.iter_mut().enumerate() {
        let lo = (((b as f32 / bands as f32).powf(2.0)) * half as f32) as usize;
        let hi = ((((b + 1) as f32 / bands as f32).powf(2.0)) * half as f32) as usize;
        let hi = hi.max(lo + 1).min(half);
        let slice = &mags[lo..hi];
        *slot = slice.iter().copied().sum::<f32>() / slice.len().max(1) as f32;
    }
    out
}

/// Scrolling terminal spectrogram. Each printed line is one FFT frame.
pub fn terminal_spectrum(path: &Path, bands: usize) -> R<()> {
    let (samples, sr) = decode_mono(path, READ_SECS)?;
    if samples.len() < FFT_SIZE {
        return Err("that file is too short to show a spectrum".into());
    }
    let hop = (sr as usize / 30).max(256);
    let blocks = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let shown = samples.len().min((MAX_FRAMES - 1) * hop + FFT_SIZE);
    println!(
        "spectrum of {}: {} Hz, the first {:.1} s, {} bands",
        path.display(),
        sr,
        shown as f32 / sr as f32,
        bands
    );
    let mut pos = 0usize;
    let mut frames = 0usize;
    while pos + FFT_SIZE <= samples.len() && frames < MAX_FRAMES {
        let mags = spectrum(&samples[pos..pos + FFT_SIZE], bands);
        let max = mags.iter().copied().fold(1e-9f32, f32::max);
        let row: String = mags
            .iter()
            .map(|&m| {
                let h = (m / max).clamp(0.0, 1.0);
                blocks[(h * (blocks.len() - 1) as f32).round() as usize]
            })
            .collect();
        println!("{row}");
        pos += hop;
        frames += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit PCM WAV: left channel `l`, right channel `r`, `frames` long.
    fn stereo_wav(sr: u32, frames: usize, l: i16, r: i16) -> Vec<u8> {
        let data_len = (frames * 4) as u32;
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data_len).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes()); // PCM
        w.extend_from_slice(&2u16.to_le_bytes()); // channels
        w.extend_from_slice(&sr.to_le_bytes());
        w.extend_from_slice(&(sr * 4).to_le_bytes()); // bytes per second
        w.extend_from_slice(&4u16.to_le_bytes()); // block align
        w.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        w.extend_from_slice(b"data");
        w.extend_from_slice(&data_len.to_le_bytes());
        for _ in 0..frames {
            w.extend_from_slice(&l.to_le_bytes());
            w.extend_from_slice(&r.to_le_bytes());
        }
        w
    }

    #[test]
    fn decodes_a_wav_to_mono_at_its_own_rate() {
        let path =
            std::env::temp_dir().join(format!("sonostune-spectrum-{}.wav", std::process::id()));
        std::fs::write(&path, stereo_wav(22050, 5000, 16384, 0)).unwrap();
        let decoded = decode_mono(&path, 60.0);
        let short = decode_mono(&path, 0.1);
        std::fs::remove_file(&path).ok();

        let (samples, sr) = decoded.unwrap();
        assert_eq!(short.unwrap().0.len(), 2205, "stops at the limit, not the end of the file");
        assert_eq!(sr, 22050);
        assert_eq!(samples.len(), 5000);
        // left at half scale, right silent: the mono mix sits at a quarter
        assert!(
            samples.iter().all(|s| (s - 0.25).abs() < 1e-3),
            "{:?}",
            &samples[..4]
        );
    }

    #[test]
    fn a_file_that_is_not_audio_is_an_error() {
        let path =
            std::env::temp_dir().join(format!("sonostune-not-audio-{}.wav", std::process::id()));
        std::fs::write(&path, b"this is not a wav file at all").unwrap();
        let decoded = decode_mono(&path, 60.0);
        std::fs::remove_file(&path).ok();
        assert!(decoded.is_err());
    }
}
