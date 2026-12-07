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
        let config = cfg.config();
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => input::<f32>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::F64 => input::<f64>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::I8 => input::<i8>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::I16 => input::<i16>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::I24 => input::<cpal::I24>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::I32 => input::<i32>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::U8 => input::<u8>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::U16 => input::<u16>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::U24 => input::<cpal::U24>(&dev, &config, &buf, ch)?,
            cpal::SampleFormat::U32 => input::<u32>(&dev, &config, &buf, ch)?,
            f => return Err(format!("the microphone {name} sends {f:?} samples, which sonostune can't read. Pick another microphone in your system's sound settings, or set this one to 16-bit or 24-bit audio there, then try again.").into()),
        };
        stream.play()?;
        // the first moments after opening are often silent or clicky
        sleep(Duration::from_millis(600));
        Ok(CpalMic { _stream: stream, buf, rate, name })
    }
}

/// Listen to the input in whatever sample type the device uses, mixed down to mono f32.
fn input<T>(dev: &cpal::Device, config: &cpal::StreamConfig, buf: &Arc<Mutex<Vec<f32>>>, ch: usize) -> Result<cpal::Stream, cpal::Error>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let b = buf.clone();
    dev.build_input_stream::<T, _, _>(
        *config,
        move |d: &[T], _: &_| {
            if let Ok(mut g) = b.lock() {
                g.extend(d.chunks(ch).map(|f| f.iter().map(|&x| cpal::Sample::to_sample::<f32>(x)).sum::<f32>() / ch as f32));
            }
        },
        |e| eprintln!("microphone error: {e}"),
        None,
    )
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
