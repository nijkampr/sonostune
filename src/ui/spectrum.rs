//! A scrolling spectrum of a local audio file, in the terminal (`sonostune
//! spectrum`, feature `spectrum`). Decodes with symphonia (pure Rust, no
//! system codecs), Hann window, FFT, log-spaced bands.

use std::path::Path;

use rustfft::{num_complex::Complex, FftPlanner};
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::R;

const FFT_SIZE: usize = 2048;

/// Decode a file to mono f32 samples + sample rate.
pub fn decode_mono(path: &Path) -> R<(Vec<f32>, u32)> {
    use symphonia::core::audio::SampleBuffer;

    let file = std::fs::File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let mut format = probed.format;
    let track = format.default_track().ok_or("there is no audio in that file")?;
    let track_id = track.id;
    let sr = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;

    let mut out: Vec<f32> = Vec::new();
    let mut sbuf: Option<SampleBuffer<f32>> = None;
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                if sbuf.is_none() {
                    let spec = *decoded.spec();
                    let dur = decoded.capacity() as u64;
                    sbuf = Some(SampleBuffer::<f32>::new(dur, spec));
                }
                let chans = decoded.spec().channels.count().max(1);
                if let Some(buf) = sbuf.as_mut() {
                    buf.copy_interleaved_ref(decoded);
                    for frame in buf.samples().chunks(chans) {
                        out.push(frame.iter().copied().sum::<f32>() / chans as f32);
                    }
                }
            }
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if out.is_empty() {
        return Err("couldn't read any audio from that file".into());
    }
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
    let (samples, sr) = decode_mono(path)?;
    if samples.len() < FFT_SIZE {
        return Err("that file is too short to show a spectrum".into());
    }
    let hop = (sr as usize / 30).max(256);
    let blocks = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    println!(
        "spectrum of {}: {} Hz, {:.1} s, {} bands",
        path.display(),
        sr,
        samples.len() as f32 / sr as f32,
        bands
    );
    let mut pos = 0usize;
    let mut frames = 0usize;
    while pos + FFT_SIZE <= samples.len() && frames < 400 {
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
