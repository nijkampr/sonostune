//! The computer's default microphone, through cpal.

use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::app::ports::Microphone;
use crate::R;

/// The default input, mixed down to mono.
pub struct CpalMic {
    _stream: cpal::Stream,
    buf: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    name: String,
}

impl CpalMic {
    pub fn open() -> R<CpalMic> {
        let host = cpal::default_host();
        let dev = host
            .default_input_device()
            .ok_or("no microphone found. Plug one in or pick one in your system's sound settings.")?;
        let name = dev.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "microphone".into());
        let cfg = dev.default_input_config().map_err(|e| format!("can't use the microphone {name}: {e}"))?;
        let rate = cfg.sample_rate();
        let ch = (cfg.channels() as usize).max(1);
        let buf = Arc::new(Mutex::new(Vec::<f32>::new()));
        let err = |e| eprintln!("microphone error: {e}");
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => {
                let b = buf.clone();
                dev.build_input_stream::<f32, _, _>(
                    cfg.config(),
                    move |d: &[f32], _: &_| {
                        if let Ok(mut g) = b.lock() {
                            g.extend(d.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32));
                        }
                    },
                    err,
                    None,
                )?
            }
            cpal::SampleFormat::I16 => {
                let b = buf.clone();
                dev.build_input_stream::<i16, _, _>(
                    cfg.config(),
                    move |d: &[i16], _: &_| {
                        if let Ok(mut g) = b.lock() {
                            g.extend(d.chunks(ch).map(|f| f.iter().map(|&x| x as f32 / 32768.0).sum::<f32>() / ch as f32));
                        }
                    },
                    err,
                    None,
                )?
            }
            f => return Err(format!("the microphone {name} sends {f:?} samples, which sonostune can't read").into()),
        };
        stream.play()?;
        // the first moments after opening are often silent or clicky
        sleep(Duration::from_millis(600));
        Ok(CpalMic { _stream: stream, buf, rate, name })
    }
}

impl Microphone for CpalMic {
    fn name(&self) -> &str {
        &self.name
    }

    fn rate(&self) -> u32 {
        self.rate
    }

    fn capture(&mut self, secs: f64) -> Vec<f32> {
        if let Ok(mut g) = self.buf.lock() {
            g.clear();
        }
        sleep(Duration::from_secs_f64(secs));
        self.buf.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
    }

    fn capture_or_stop(&mut self, secs: f64, cancel: &std::sync::atomic::AtomicBool) -> Vec<f32> {
        if let Ok(mut g) = self.buf.lock() {
            g.clear();
        }
        let end = std::time::Instant::now() + Duration::from_secs_f64(secs);
        while std::time::Instant::now() < end && !cancel.load(std::sync::atomic::Ordering::SeqCst) {
            sleep(Duration::from_millis(50).min(end.saturating_duration_since(std::time::Instant::now())));
        }
        self.buf.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
    }
}
