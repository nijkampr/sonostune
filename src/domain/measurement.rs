//! The maths of measuring what a setting changes (Trueplay first of all). No speaker and no
//! microphone in here, only signals and statistics, so all of it is tested
//! on synthetic rooms.
//!
//! The method: one continuous pink-noise stream through the speaker, Trueplay
//! switched ON/OFF/ON/OFF underneath it, any microphone (a laptop's own is
//! fine) recording from the listening spot. The mic's colouring, the room and
//! the position are the same in every pass, so they cancel in the ON minus
//! OFF difference. What is left is the correction.
//!
//! Honesty built in:
//! * passes are interleaved, so slow drift (a fridge, traffic, a mic settling)
//!   hits both settings equally;
//! * same-setting passes are compared with each other (ON vs ON, OFF vs OFF):
//!   that null test is the method's own noise, and a band only counts as a
//!   real Trueplay change when it clearly beats it;
//! * room noise is measured for as long as a pass and subtracted per band;
//! * nothing below 50 Hz is reported: a laptop mic can't hear it honestly.

use std::path::PathBuf;

use rustfft::{num_complex::Complex, FftPlanner};

use super::player::{is_tv, Media};
use super::{Change, Setting, State, Value};

pub const WAV_SR: u32 = 44_100;
pub const NFFT: usize = 32_768;
/// A pass counts as heard from this share of the time asked (see the per-pass check in `app::measure`).
pub const HEARD_SHARE: f64 = 0.8;

/// The shortest pass (seconds, to a tenth) that still gives the analysis one full window, for a microphone that listens at
/// `rate` Hz. A pass shorter than this has no frames, and the answer would be "0 bands changed".
pub fn least_pass_secs(rate: u32) -> f64 {
    if rate == 0 {
        return f64::INFINITY;
    }
    (NFFT as f64 / (HEARD_SHARE * f64::from(rate)) * 10.0).ceil() / 10.0
}

pub const LOWEST_HZ: f64 = 50.0;
pub const HIGHEST_HZ: f64 = 16_500.0;
/// The loudest a measurement plays, whatever the volume was left at.
pub const MAX_VOLUME: i64 = 40;
/// Quieter than this and the noise drowns in the room.
pub const MIN_VOLUME: i64 = 5;

/// One 1/6-octave band of the result.
#[derive(Clone, Debug)]
pub struct Band {
    pub hz: f64,
    /// Mean level with the setting at its second / first value (Trueplay on / off; dB, room noise subtracted).
    pub on_db: f64,
    pub off_db: f64,
    /// Mean ON−OFF difference over the pairs.
    pub diff_db: f64,
    /// Null test: RMS difference between same-setting passes.
    pub null_db: f64,
    /// 95 % interval half-width of `diff_db` (2 × null / √pairs).
    pub ci_db: f64,
    /// Worst signal-over-room-noise of any pass in this band.
    pub snr_db: f64,
}

/// The most the same-setting passes may differ (RMS, dB) in a band we trust.
pub const TRUSTED_NULL_DB: f64 = 1.0;
/// In a run with no change, the most the "on" passes may differ from the "off" ones (dB, the broadband offset taken
/// out) in a band we trust. A plain limit, not a significance test: with some fifty bands, a test flags one or two by
/// chance, and a chance flag must not take a stretch of bands out of the answer.
pub const TRUSTED_SHAPE_DB: f64 = 1.0;
/// The top of the range the "trusted from" answer looks at. The bands above it are the microphone's own business.
pub const TRUSTED_CEILING_HZ: f64 = 10_000.0;
/// The bottom of the range a laptop or phone microphone can be believed. Below it they roll off, so a quiet bass there
/// may be the microphone and not the room.
pub const TRUSTED_FLOOR_HZ: f64 = 150.0;
/// Fewer trusted bands than this is not an answer. The bands are a sixth of an octave wide, so three are half an octave.
const TRUSTED_MIN_BANDS: usize = 3;

/// What a run with no change vouches for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trusted {
    /// The lowest frequency of the trusted stretch.
    pub from_hz: f64,
    /// The highest frequency of the trusted stretch. It can be below 10 kHz: above it nothing is vouched for.
    pub to_hz: f64,
    /// The largest difference between repeats (dB) over the bands of the stretch only.
    pub max_null_db: f64,
}

impl Band {
    /// Heard well above the room noise, and the repeats agree: this band can be read.
    pub fn steady(&self) -> bool {
        // a NaN null (no repeats) compares false: not steady
        self.snr_db >= 6.0 && self.null_db <= TRUSTED_NULL_DB
    }

    /// A change we'd put our name to, judged on the same number the chart
    /// shows (the shape: diff minus the broadband offset): above the room
    /// noise, beyond the null test's interval, and big enough to matter.
    pub fn significant(&self, offset_db: f64) -> bool {
        let d = (self.diff_db - offset_db).abs();
        self.snr_db >= 6.0 && d > self.ci_db && d >= 0.5
    }
}

#[derive(Clone, Debug)]
pub struct Curve {
    pub bands: Vec<Band>,
    /// Broadband level change (median diff, 100 Hz to 10 kHz); removed from the chart.
    pub offset_db: f64,
    pub pairs: usize,
    pub secs: f64,
    pub vol: i64,
    pub mic: String,
    pub mic_sr: u32,
    pub when: u64,
    /// What was switched: the result is the second value against the first.
    pub change: Change,
    /// Where the sub, bass and treble were when it was measured (only the ones the speaker has). A suggestion
    /// from it holds only while they are still there. Empty in files from before this was kept.
    pub dials: Vec<(Setting, i64)>,
    /// The speaker's software version when it was measured, as the speaker names it. Empty when it could not be
    /// read, and in files saved before this was kept: those say nothing about it.
    pub software: String,
    /// The unit id of the room it was measured in (kept on this computer only, like the other files that name a room).
    /// Empty in files saved before this was kept.
    pub room: String,
    /// The name of the seat it was measured at ("sofa"). Empty for a measurement that is not of a seat, and in files
    /// saved before seats were kept.
    pub seat: String,
    /// Where it was saved, once it was.
    pub file: Option<PathBuf>,
}

impl Curve {
    pub fn shape(&self, b: &Band) -> f64 {
        b.diff_db - self.offset_db
    }
    /// For a run with no change (the null test): the stretch of bands that can be trusted. A band is steady when it is heard
    /// well above the room noise, its repeats agree, and "on" and "off" show no change beyond a dB where there was none.
    /// The stretch is the run of steady bands (up to 10 kHz) that ends at the highest steady band, so a top band the
    /// microphone has rolled off does not spoil it. None when that run is shorter than a few bands.
    pub fn trusted(&self) -> Option<Trusted> {
        let steady = |b: &Band| b.steady() && (b.diff_db - self.offset_db).abs() <= TRUSTED_SHAPE_DB;
        let bands: Vec<&Band> = self.bands.iter().filter(|b| b.hz <= TRUSTED_CEILING_HZ).collect();
        let top = bands.iter().rposition(|b| steady(b))?;
        let start = bands[..=top].iter().rposition(|b| !steady(b)).map_or(0, |i| i + 1);
        let run = &bands[start..=top];
        if run.len() < TRUSTED_MIN_BANDS {
            return None;
        }
        Some(Trusted { from_hz: run[0].hz, to_hz: run[run.len() - 1].hz, max_null_db: run.iter().map(|b| b.null_db).fold(0.0, f64::max) })
    }

    /// The lowest frequency of [Curve::trusted].
    pub fn trusted_from(&self) -> Option<f64> {
        self.trusted().map(|t| t.from_hz)
    }

    /// How many bands changed by more than the measurement's own noise, and whether that picture (neighbours moving together,
    /// or many bands) is more than luck gives.
    pub fn bands_changed(&self) -> (usize, super::chance::BandsChanged) {
        let moved: Vec<super::chance::Moved> = self
            .bands
            .iter()
            .map(|b| {
                let d = b.diff_db - self.offset_db;
                if !b.significant(self.offset_db) {
                    super::chance::Moved::NOT
                } else {
                    super::chance::Moved { sign: if d > 0.0 { 1 } else { -1 }, far: super::chance::is_far(d.abs(), b.ci_db) }
                }
            })
            .collect();
        super::chance::bands_changed(&moved, self.bands.len())
    }

    /// Median null-test error across bands with usable signal.
    pub fn typical_null_db(&self) -> f64 {
        let mut v: Vec<f64> = self.bands.iter().filter(|b| b.snr_db >= 6.0).map(|b| b.null_db).collect();
        median(&mut v)
    }
}

/// The dials that shape the bass and treble, as the speaker has them now: what a measurement is made with.
pub fn dials_of(st: &State) -> Vec<(Setting, i64)> {
    [Setting::Sub, Setting::Bass, Setting::Treble]
        .into_iter()
        .filter(|&s| st.supports(s))
        .filter_map(|s| match st.value(s) {
            Some(Value::Level(n)) => Some((s, n)),
            _ => None,
        })
        .collect()
}

/// The middle value, leaving out anything that isn't a number (those would break the sort).
pub(super) fn median(v: &mut [f64]) -> f64 {
    let mut ok: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if ok.is_empty() {
        return 0.0;
    }
    ok.sort_by(|a, b| a.total_cmp(b));
    ok[ok.len() / 2]
}

// ------------------------------------------------------------------ signal

/// Pink noise, mono: Paul Kellet's filter over xorshift white noise, ~-20 dBFS RMS,
/// 100 ms fades so the start and end don't click.
pub fn pink(n: usize, sr: u32) -> Vec<f32> {
    let fade = ((0.1 * sr as f64) as usize).max(1);
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut b = [0f64; 7];
    (0..n)
        .map(|i| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let w = (seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
            b[0] = 0.99886 * b[0] + w * 0.0555179;
            b[1] = 0.99332 * b[1] + w * 0.0750759;
            b[2] = 0.96900 * b[2] + w * 0.1538520;
            b[3] = 0.86650 * b[3] + w * 0.3104856;
            b[4] = 0.55000 * b[4] + w * 0.5329522;
            b[5] = -0.7616 * b[5] - w * 0.0168980;
            let p = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362;
            b[6] = w * 0.115926;
            let env = (i.min(n - 1 - i) as f64 / fade as f64).min(1.0);
            (p * 0.06 * env).clamp(-1.0, 1.0) as f32
        })
        .collect()
}

/// 16-bit stereo PCM WAV, the same signal on both channels.
pub fn wav_bytes(mono: &[f32], sr: u32) -> Vec<u8> {
    let data_len = (mono.len() * 4) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&2u16.to_le_bytes()); // stereo
    w.extend_from_slice(&sr.to_le_bytes());
    w.extend_from_slice(&(sr * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for &s in mono {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        w.extend_from_slice(&v.to_le_bytes());
        w.extend_from_slice(&v.to_le_bytes());
    }
    w
}

// ---------------------------------------------------------------- analysis

/// Welch power spectrum: Hann windows of `nfft`, 50 % overlap, averaged.
pub fn welch(x: &[f32], nfft: usize) -> Vec<f64> {
    let mut planner = FftPlanner::<f64>::new();
    let fft = planner.plan_fft_forward(nfft);
    let win: Vec<f64> = (0..nfft)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / (nfft as f64 - 1.0)).cos())
        .collect();
    let mut acc = vec![0f64; nfft / 2 + 1];
    let mut frames = 0;
    let mut start = 0;
    while start + nfft <= x.len() {
        let mut buf: Vec<Complex<f64>> =
            (0..nfft).map(|i| Complex { re: x[start + i] as f64 * win[i], im: 0.0 }).collect();
        fft.process(&mut buf);
        for (a, c) in acc.iter_mut().zip(&buf[..nfft / 2 + 1]) {
            *a += c.norm_sqr();
        }
        frames += 1;
        start += nfft / 2;
    }
    if frames > 0 {
        acc.iter_mut().for_each(|a| *a /= frames as f64);
    }
    acc
}

/// Mean power in the 1/6-octave band around `hz` (linear).
pub fn band_power(psd: &[f64], sr: u32, nfft: usize, hz: f64) -> f64 {
    let lo = hz / 2f64.powf(1.0 / 12.0);
    let hi = hz * 2f64.powf(1.0 / 12.0);
    let bin = |f: f64| ((f * nfft as f64 / sr as f64).round() as usize).min(psd.len() - 1);
    let (a, b) = (bin(lo), bin(hi).max(bin(lo) + 1));
    psd[a..b].iter().sum::<f64>() / (b - a) as f64
}

pub fn db(p: f64) -> f64 {
    10.0 * (p + 1e-30).log10()
}

/// A band level as the room's response: `band_power` is an average density,
/// so with pink noise it falls 3 dB per octave even in a flat room. This adds
/// that back, relative to 1 kHz, so a flat room reads flat.
pub fn room_db(hz: f64, level_db: f64) -> f64 {
    level_db + 10.0 * (hz / 1000.0).log10()
}

/// 1/6-octave band centres from 50 Hz up to `HIGHEST_HZ` (and below Nyquist).
pub fn band_centres(sr: u32) -> Vec<f64> {
    (-26..=30)
        .map(|k| 1000.0 * 2f64.powf(k as f64 / 6.0))
        .filter(|&hz| (LOWEST_HZ * 0.99..=HIGHEST_HZ).contains(&hz) && hz * 2f64.powf(1.0 / 12.0) < sr as f64 / 2.0)
        .collect()
}

/// The statistics, separated from the hardware so it can be tested.
/// `on[i]` and `off[i]` are the i-th interleaved passes; `floor` is room noise.
pub fn analyze(on: &[Vec<f32>], off: &[Vec<f32>], floor: &[f32], sr: u32) -> Vec<Band> {
    let pairs = on.len().min(off.len());
    let spec = |x: &[f32]| welch(x, NFFT);
    let on_s: Vec<Vec<f64>> = on[..pairs].iter().map(|x| spec(x)).collect();
    let off_s: Vec<Vec<f64>> = off[..pairs].iter().map(|x| spec(x)).collect();
    let fl_s = spec(floor);

    band_centres(sr)
        .into_iter()
        .map(|hz| {
            let pf = band_power(&fl_s, sr, NFFT, hz);
            let mut snr = f64::INFINITY;
            // level of one pass in dB with the room noise taken out
            let mut clean = |psd: &[f64]| {
                let p = band_power(psd, sr, NFFT, hz);
                snr = snr.min(db(p) - db(pf));
                db((p - pf).max(p * 0.01))
            };
            let on_db: Vec<f64> = on_s.iter().map(|s| clean(s)).collect();
            let off_db: Vec<f64> = off_s.iter().map(|s| clean(s)).collect();
            let diffs: Vec<f64> = on_db.iter().zip(&off_db).map(|(a, b)| a - b).collect();
            let diff = diffs.iter().sum::<f64>() / pairs as f64;
            // null test: consecutive same-setting passes
            let mut nulls = Vec::new();
            for w in on_db.windows(2).chain(off_db.windows(2)) {
                nulls.push(w[1] - w[0]);
            }
            let null = if nulls.is_empty() {
                f64::NAN
            } else {
                (nulls.iter().map(|d| d * d).sum::<f64>() / nulls.len() as f64).sqrt()
            };
            Band {
                hz,
                on_db: on_db.iter().sum::<f64>() / pairs as f64,
                off_db: off_db.iter().sum::<f64>() / pairs as f64,
                diff_db: diff,
                null_db: null,
                // a same-setting difference has the spread of an ON-OFF one,
                // so the mean of `pairs` diffs has standard error null/sqrt(pairs)
                ci_db: t95(nulls.len()) * null / (pairs as f64).sqrt(),
                snr_db: snr,
            }
        })
        .collect()
}

/// Two-sided 95% Student t quantile for `df` degrees of freedom: with only a
/// few passes the interval has to be much wider than the usual 2.
pub fn t95(df: usize) -> f64 {
    const T: [f64; 12] = [f64::NAN, 12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23, 2.20];
    match df {
        0 => f64::NAN,
        1..=11 => T[df],
        12..=19 => 2.15,
        20..=39 => 2.06,
        _ => 2.0,
    }
}

/// The broadband level change (median difference, 100 Hz to 10 kHz).
pub fn offset_of(bands: &[Band]) -> f64 {
    let mut mid: Vec<f64> = bands.iter().filter(|b| b.hz >= 100.0 && b.hz <= 10_000.0).map(|b| b.diff_db).collect();
    median(&mut mid)
}


pub fn rms_db(x: &[f32]) -> f64 {
    db(x.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / x.len().max(1) as f64)
}

/// The shortest and longest pass that is measured reliably, in seconds. The shortest is a little over what the
/// analysis needs (four windows of `NFFT` samples).
pub const MIN_SECS: f64 = 3.0;
pub const MAX_SECS: f64 = 60.0;
/// How many rounds of the setting at each of its two values: at least 2, so the result can check itself against its own repeats.
pub const MIN_PAIRS: usize = 2;
pub const MAX_PAIRS: usize = 10;

/// How a measurement runs.
#[derive(Clone, Debug)]
pub struct Opts {
    /// Volume to measure at; capped to `MIN_VOLUME..=MAX_VOLUME`. None: the current one, capped.
    pub vol: Option<i64>,
    /// Seconds of noise per pass.
    pub secs: f64,
    /// ON/OFF pairs; at least 2, the null test needs repeats.
    pub pairs: usize,
    /// Measure even if the TV is sending audio or music is playing.
    pub force: bool,
    /// The room may leave its group for the measurement; it goes back at the end.
    pub ungroup: bool,
    /// Go on although what plays (the Spotify app, AirPlay) can't be put back afterwards. Separate from `force`.
    pub anyway: bool,
    /// Seconds to wait after each Trueplay switch.
    pub settle: f64,
    /// Seconds of noise before the first pass, while the speaker gets going.
    pub lead: f64,
    /// The null test: the same passes with nothing switched, so the answer is how much the method itself moves.
    /// Nothing is saved.
    pub null: bool,
    /// The setting that is switched under the noise, and the two values. Trueplay unless a person names another.
    pub change: Change,
    /// The seat this is measured at, already cleaned (see `seats::clean_name`). Empty: not a seat. Only kept with the result.
    pub seat: String,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { vol: None, secs: 10.0, pairs: 3, force: false, ungroup: false, anyway: false, settle: 0.8, lead: 2.5, change: Change::trueplay(), null: false, seat: String::new() }
    }
}

/// How long the noise plays, for the confirm prompt.
pub fn noise_seconds(o: &Opts) -> f64 {
    o.lead + o.pairs as f64 * 2.0 * (o.secs + o.settle) + 0.5
}

/// The volume a measurement plays at: what was asked, else the current
/// volume, always inside the safe range.
pub fn measurement_volume(asked: Option<i64>, current: i64) -> i64 {
    asked.unwrap_or(current).clamp(MIN_VOLUME, MAX_VOLUME)
}

/// Where the source goes back to after a measurement: whatever was on before
/// (with its metadata), unless that was one of our own file URLs, whose
/// server is gone by then. Then `fallback`: the TV input on a speaker that has
/// one, the speaker's own queue otherwise.
pub fn restore_target(prev: Option<Media>, ours: Option<&str>, fallback: String) -> Media {
    match prev {
        Some(m) if !m.uri.is_empty() && !ours.is_some_and(|o| m.uri.starts_with(o)) => m,
        _ => Media { uri: fallback, meta: String::new() },
    }
}

/// Does `uri` resume by itself after being set, or does it need a Play?
pub fn needs_play(uri: &str) -> bool {
    // the TV input idles in PLAYING and stays silent until the TV talks
    is_tv(uri)
}

#[cfg(test)]
mod tests {
    #[test]
    fn room_db_is_flat_at_1k_and_rises_3_db_an_octave() {
        assert_eq!(room_db(1000.0, -42.5), -42.5);
        assert!((room_db(2000.0, -42.5) - (-42.5) - 3.01).abs() < 0.01);
        assert!((room_db(500.0, -42.5) - (-42.5) + 3.01).abs() < 0.01);
    }

    #[test]
    fn few_passes_get_a_wide_interval() {
        assert!((t95(2) - 4.30).abs() < 0.01);
        assert!(t95(4) > 2.7);
        assert!((t95(100) - 2.0).abs() < 1e-9);
        assert!(t95(0).is_nan());
    }

    use super::*;

    fn white(n: usize, seed: u64, amp: f32) -> Vec<f32> {
        let mut s = seed.max(1);
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                ((s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * amp
            })
            .collect()
    }

    fn one_pole_lp(x: &[f32], fc: f64, sr: u32) -> (Vec<f32>, f64) {
        let a = (-2.0 * std::f64::consts::PI * fc / sr as f64).exp();
        let mut prev = 0f64;
        let y = x
            .iter()
            .map(|&s| {
                prev = (1.0 - a) * s as f64 + a * prev;
                prev as f32
            })
            .collect();
        (y, a)
    }

    #[test]
    fn welch_band_diff_recovers_a_known_filter() {
        let sr = 48_000u32;
        let x = white(sr as usize * 8, 1, 0.3);
        let (y, a) = one_pole_lp(&x, 1000.0, sr);
        let (px, py) = (welch(&x, NFFT), welch(&y, NFFT));
        for hz in [100.0, 500.0, 1000.0, 2000.0, 4000.0] {
            let w = 2.0 * std::f64::consts::PI * hz / sr as f64;
            let h = (1.0 - a) / ((1.0 - a * w.cos()).powi(2) + (a * w.sin()).powi(2)).sqrt();
            let want = 20.0 * h.log10();
            let got = db(band_power(&py, sr, NFFT, hz)) - db(band_power(&px, sr, NFFT, hz));
            assert!((got - want).abs() < 0.5, "{hz} Hz: got {got:.2} dB, want {want:.2} dB");
        }
    }

    #[test]
    fn pink_noise_falls_3db_per_octave() {
        let sr = 48_000;
        let p = pink(sr as usize * 10, sr);
        let psd = welch(&p, NFFT);
        let lvl = |hz| db(band_power(&psd, sr, NFFT, hz));
        for (lo, hi) in [(125.0, 250.0), (500.0, 1000.0), (2000.0, 4000.0)] {
            let slope = lvl(hi) - lvl(lo);
            assert!((slope + 3.0).abs() < 1.0, "{lo}->{hi} Hz: {slope:.2} dB/oct, want -3");
        }
        let peak = p.iter().fold(0f32, |m, &s| m.max(s.abs()));
        assert!(peak < 1.0, "pink noise clips: peak {peak}");
        assert!(p[0].abs() < 1e-3 && p[p.len() - 1].abs() < 1e-3, "fades missing");
    }

    #[test]
    fn wav_header_is_valid_pcm() {
        let w = wav_bytes(&[0.0, 0.5, -0.5, 1.5], 44_100);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([w[22], w[23]]), 2); // stereo
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 44_100);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 16); // 4 frames × 4 bytes
        let s = |i: usize| i16::from_le_bytes([w[44 + i * 2], w[45 + i * 2]]);
        assert_eq!(s(2), 16383); // 0.5, left
        assert_eq!(s(3), 16383); // 0.5, right
        assert_eq!(s(4), -16383); // -0.5, left
        assert_eq!(s(5), -16383); // -0.5, right
        assert_eq!(s(6), 32767); // 1.5 clamps to full scale
        assert_eq!(s(7), 32767);
    }

    /// Simulated room: a known "Trueplay" filter applied to the ON passes, room
    /// noise added to everything. The analysis must find the filter, call it
    /// significant, and call an identical ON/OFF (null) insignificant.
    #[test]
    fn analyze_finds_a_real_change_and_ignores_a_null() {
        let sr = 48_000u32;
        let n = sr as usize * 6;
        let room = |seed| white(n, seed, 0.002);
        let mix = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<f32>>();
        let mut on = Vec::new();
        let mut off = Vec::new();
        let mut on_null = Vec::new();
        for i in 0..3u64 {
            let src = pink(n, sr);
            let src: Vec<f32> = src.iter().zip(white(n, 100 + i, 0.02)).map(|(a, b)| a + b).collect();
            let (filtered, _) = one_pole_lp(&src, 2000.0, sr);
            on.push(mix(&filtered, &room(10 + i)));
            off.push(mix(&src, &room(20 + i)));
            on_null.push(mix(&src, &room(30 + i)));
        }
        let floor = room(99);

        let real = analyze(&on, &off, &floor, sr);
        let at = |bands: &[Band], hz: f64| bands.iter().min_by(|a, b| (a.hz - hz).abs().partial_cmp(&(b.hz - hz).abs()).unwrap()).unwrap().clone();
        let b8k = at(&real, 8000.0);
        let real_off = offset_of(&real);
        assert!(b8k.diff_db < -8.0 && b8k.significant(real_off), "8 kHz should be a big significant cut: {b8k:?}");
        let b100 = at(&real, 100.0);
        assert!(b100.diff_db.abs() < 1.0, "100 Hz should be untouched: {b100:?}");

        let null = analyze(&on_null, &off, &floor, sr);
        let null_off = offset_of(&null);
        let fake = null.iter().filter(|b| b.significant(null_off)).count();
        assert!(fake <= 2, "null test flagged {fake} bands as changed");
    }

    #[test]
    fn bands_start_at_50hz_and_respect_nyquist() {
        let b = band_centres(48_000);
        assert!((b[0] - 49.6).abs() < 0.5, "first band {}", b[0]);
        assert!(*b.last().unwrap() <= HIGHEST_HZ);
        assert!(band_centres(16_000).last().unwrap() * 2f64.powf(1.0 / 12.0) < 8_000.0);
    }

    #[test]
    fn restore_never_points_the_speaker_at_our_own_dead_file_server() {
        let tv = || "x-sonos-htastream:RINCON_X01400:spdif".to_string();
        let m = |u: &str, meta: &str| Media { uri: u.into(), meta: meta.into() };
        let tv_media = m(&tv(), "");
        let ours = Some("http://192.0.2.38:");
        let mine = Some(m("http://192.0.2.38:60441/pink.wav", "<DIDL/>"));
        assert_eq!(restore_target(mine.clone(), ours, tv()), tv_media);
        let sp = m("x-sonos-spotify:track", "<DIDL>meta</DIDL>");
        assert_eq!(restore_target(Some(sp.clone()), ours, tv()), sp);
        assert_eq!(restore_target(None, ours, tv()), tv_media);
        assert_eq!(restore_target(Some(m("", "")), ours, tv()), tv_media);
        // no LAN address known: keep what was there rather than guess
        assert_eq!(restore_target(Some(sp.clone()), None, tv()), sp);
        // a speaker without a TV input goes back to its own queue
        let queue = "x-rincon-queue:RINCON_X01400#0".to_string();
        assert_eq!(restore_target(mine, ours, queue.clone()).uri, queue);
    }

    #[test]
    fn the_measurement_volume_is_capped_both_ways() {
        assert_eq!(measurement_volume(None, 12), 12);
        assert_eq!(measurement_volume(None, 60), MAX_VOLUME, "left at 60 must not mean noise at 60");
        assert_eq!(measurement_volume(Some(90), 12), MAX_VOLUME);
        assert_eq!(measurement_volume(None, 0), MIN_VOLUME);
        assert_eq!(measurement_volume(Some(20), 60), 20);
    }

    #[test]
    fn noise_time_counts_every_pass() {
        let o = Opts::default();
        assert!((noise_seconds(&o) - (2.5 + 3.0 * 2.0 * 10.8 + 0.5)).abs() < 1e-9);
    }

    fn flat_band(hz: f64, snr: f64, null: f64, diff: f64) -> Band {
        Band { hz, on_db: 0.0, off_db: 0.0, diff_db: diff, null_db: null, ci_db: 0.4, snr_db: snr }
    }

    fn curve_of(bands: Vec<Band>) -> Curve {
        Curve { bands, offset_db: 0.0, pairs: 3, secs: 10.0, vol: 20, mic: "m".into(), mic_sr: 48_000, when: 0, dials: Vec::new(), seat: String::new(), file: None, software: String::new(), room: String::new(), change: Change::trueplay() }
    }

    #[test]
    fn the_null_test_trusts_from_the_lowest_band_where_everything_above_it_is_steady() {
        let hz = [63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 1000.0, 4000.0, 10_000.0, 16_000.0];
        // quiet and unsteady below 125 Hz (a phone mic can't hear it), steady from there up
        let bands = hz.iter().map(|&h| if h < 125.0 { flat_band(h, 3.0, 2.5, 0.0) } else { flat_band(h, 25.0, 0.3, 0.1) }).collect();
        assert_eq!(curve_of(bands).trusted_from(), Some(125.0));
    }

    #[test]
    fn one_unsteady_band_in_the_middle_moves_the_answer_above_it() {
        let hz = [100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0];
        let bands = hz.iter().map(|&h| if h == 200.0 { flat_band(h, 25.0, 1.8, 0.0) } else { flat_band(h, 25.0, 0.3, 0.0) }).collect();
        assert_eq!(curve_of(bands).trusted_from(), Some(250.0), "everything above 200 Hz, and the 200 Hz band is not steady");
    }

    #[test]
    fn nothing_is_trusted_when_the_steady_stretch_is_too_short_or_the_top_is_not_steady() {
        let short = curve_of(vec![flat_band(4000.0, 25.0, 0.3, 0.0), flat_band(10_000.0, 25.0, 0.3, 0.0)]);
        assert_eq!(short.trusted_from(), None, "two bands are not an answer");
        let hiss = curve_of([500.0, 1000.0, 2000.0, 4000.0].iter().map(|&h| flat_band(h, 25.0, 5.0, 0.0)).collect());
        assert_eq!(hiss.trusted_from(), None);
        assert_eq!(curve_of(Vec::new()).trusted_from(), None);
    }

    /// A run in which nothing changed: the same pink noise every pass, with its own room noise on top each time, so what the
    /// analysis finds is only what chance makes of the passes. `amp` is the room noise, `seed` picks the noise.
    fn run_without_a_change(pairs: usize, secs: usize, amp: f32, seed: u64) -> Curve {
        let sr = 48_000u32;
        let n = sr as usize * secs;
        let src = pink(n, sr);
        let pass = |k: u64| -> Vec<f32> { src.iter().zip(white(n, seed * 131 + k + 1, amp)).map(|(a, b)| a + b).collect() };
        let on: Vec<Vec<f32>> = (0..pairs as u64).map(|i| pass(2 * i)).collect();
        let off: Vec<Vec<f32>> = (0..pairs as u64).map(|i| pass(2 * i + 1)).collect();
        let bands = analyze(&on, &off, &white(n, seed * 131 + 99, 0.002), sr);
        let offset_db = offset_of(&bands);
        Curve {
            bands,
            offset_db,
            pairs,
            secs: secs as f64,
            vol: 20,
            mic: "Fake Mic".into(),
            mic_sr: sr,
            when: 1,
            change: crate::domain::Change::trueplay(),
            dials: Vec::new(),
            software: String::new(),
            room: String::new(),
            seat: String::new(),
            file: None,
        }
    }

    /// How many of `trials` runs without a change are called a change by the summary of one measurement, and how many pairs of
    /// them by `compare`. The same rule, run through the program's own analysis.
    fn claims_without_a_change(pairs: usize, secs: usize, amp: f32, trials: u64) -> (usize, usize) {
        use crate::domain::chance::BandsChanged::Clear;
        let (mut one, mut two) = (0, 0);
        for t in 0..trials {
            let seed = 1000 * pairs as u64 + 7 * t;
            let (a, b) = (run_without_a_change(pairs, secs, amp, seed), run_without_a_change(pairs, secs, amp, seed + 3_000_003));
            one += (a.bands_changed().1 == Clear) as usize;
            two += (crate::domain::compare::compare(&a, &b, crate::domain::compare::Which::TrueplayOn).bands_changed().1 == Clear) as usize;
        }
        (one, two)
    }

    #[test]
    fn a_few_runs_without_a_change_are_rarely_called_a_change() {
        // the shortest passes with plenty of room noise: the worst case. A few trials, so the bound is loose; the full run is below
        for pairs in [2, 3, 4] {
            let (one, two) = claims_without_a_change(pairs, 3, 0.5, 20);
            assert!(one <= 3 && two <= 3, "{pairs} pairs: {one} and {two} of 20 called a change with none there");
        }
    }

    /// The numbers in the doc of `chance::FAR_FACTOR`. Slow: run it with `cargo test --release -- --ignored claims_without`.
    #[test]
    #[ignore]
    fn claims_without_a_change_in_1500_runs_of_each_kind() {
        for (secs, amp) in [(3, 0.2f32), (3, 0.5), (6, 0.2)] {
            for pairs in [2, 3, 4] {
                let (one, two) = claims_without_a_change(pairs, secs, amp, 1500);
                eprintln!("CLAIMS secs {secs} amp {amp} pairs {pairs}: measurement {:.4}, compare {:.4}", one as f64 / 1500.0, two as f64 / 1500.0);
                assert!(one as f64 / 1500.0 <= 0.06 && two as f64 / 1500.0 <= 0.06, "{secs} s, noise {amp}, {pairs} pairs: {one} and {two} of 1500");
            }
        }
    }

    /// How often runs without a change show two neighbouring bands that moved the same way (a pair is below the run of three
    /// that counts as a change), and how often the summary says "no clear change" for them. Slow, like the one above.
    #[test]
    #[ignore]
    fn two_neighbours_in_runs_without_a_change() {
        let trials = 500u64;
        for (secs, amp) in [(3, 0.2f32), (3, 0.5), (6, 0.2)] {
            for pairs in [2, 3, 4] {
                let (mut pair, mut said) = (0, 0);
                for t in 0..trials {
                    let c = run_without_a_change(pairs, secs, amp, 1000 * pairs as u64 + 7 * t);
                    let s: Vec<i8> = c.bands.iter().map(|b| if b.significant(c.offset_db) { if b.diff_db - c.offset_db > 0.0 { 1 } else { -1 } } else { 0 }).collect();
                    pair += s.windows(2).any(|w| w[0] != 0 && w[0] == w[1]) as usize;
                    said += (c.bands_changed().1 == crate::domain::chance::BandsChanged::Chance) as usize;
                }
                eprintln!("NEIGHBOURS secs {secs} amp {amp} pairs {pairs}: a pair of neighbours in {:.3} of runs, 'no clear change' said in {:.3}", pair as f64 / trials as f64, said as f64 / trials as f64);
            }
        }
    }

    #[test]
    fn the_room_noise_is_taken_out_before_the_difference_is_read() {
        // white noise at 0.02 through the speaker, the same noise from the room: the room is as loud as the speaker. The
        // "on" passes have the speaker 6.02 dB louder (a factor of two). Without the room taken out, the difference would
        // shrink to about 4 dB.
        let sr = 48_000u32;
        let n = sr as usize * 6;
        let (mut on, mut off) = (Vec::new(), Vec::new());
        for i in 0..3u64 {
            let (a, b) = (white(n, 100 + i, 0.02), white(n, 200 + i, 0.02));
            let room = white(n, 300 + i, 0.02);
            let mix = |x: &[f32], k: f32| x.iter().zip(&room).map(|(x, r)| x * k + r).collect::<Vec<f32>>();
            on.push(mix(&a, 2.0));
            off.push(mix(&b, 1.0));
        }
        let bands = analyze(&on, &off, &white(n, 999, 0.02), sr);
        let mid: Vec<&Band> = bands.iter().filter(|b| (500.0..=4000.0).contains(&b.hz)).collect();
        assert!(!mid.is_empty());
        for b in mid {
            assert!((b.diff_db - 6.02).abs() < 0.8, "{} Hz: {:.2} dB, want 6.02", b.hz, b.diff_db);
            assert!(b.snr_db > 2.0 && b.snr_db < 4.5, "the room is as loud as the weakest pass: {:.1}", b.snr_db);
        }
    }

    #[test]
    fn a_pass_quieter_than_the_room_is_kept_finite_and_marked_unheard() {
        // the room is louder than anything the speaker did: nothing can be subtracted, and the band must not be NaN or -inf
        let sr = 48_000u32;
        let n = sr as usize * 6;
        let quiet: Vec<Vec<f32>> = (0..2).map(|i| white(n, 10 + i, 0.001)).collect();
        let bands = analyze(&quiet, &quiet, &white(n, 5, 0.05), sr);
        assert!(!bands.is_empty());
        for b in &bands {
            assert!(b.on_db.is_finite() && b.off_db.is_finite() && b.diff_db.is_finite(), "{b:?}");
            assert!(b.snr_db < 6.0, "{} Hz heard at {:.1} dB over the room", b.hz, b.snr_db);
            assert!(!b.significant(0.0));
            // the floor is 20 dB under what was heard, not nothing
            assert!(b.on_db > -150.0, "{b:?}");
        }
    }

    #[test]
    fn the_interval_is_the_t_value_times_the_null_over_the_square_root_of_the_passes() {
        let sr = 48_000u32;
        let n = sr as usize * 6;
        // two pairs: the null test has two same-setting steps (df 2, t 4.30); three pairs have four (df 4, t 2.78)
        for (pairs, t) in [(2usize, 4.30f64), (3, 2.78), (4, 2.45)] {
            let on: Vec<Vec<f32>> = (0..pairs as u64).map(|i| white(n, 40 + i, 0.02 * (1.0 + 0.1 * i as f32))).collect();
            let off: Vec<Vec<f32>> = (0..pairs as u64).map(|i| white(n, 80 + i, 0.02)).collect();
            let bands = analyze(&on, &off, &white(n, 7, 0.0005), sr);
            let mut checked = 0;
            for b in bands.iter().filter(|b| b.null_db.is_finite() && b.null_db > 0.05) {
                let want = t * b.null_db / (pairs as f64).sqrt();
                assert!((b.ci_db - want).abs() < 1e-9, "{pairs} pairs at {} Hz: {} vs {want}", b.hz, b.ci_db);
                checked += 1;
            }
            assert!(checked > 10, "{pairs} pairs: {checked} bands checked");
        }
    }

    #[test]
    fn a_band_counts_from_half_a_decibel_and_not_below_it() {
        let band = |diff: f64, ci: f64, snr: f64| Band { hz: 1000.0, on_db: 0.0, off_db: 0.0, diff_db: diff, null_db: 0.1, ci_db: ci, snr_db: snr };
        // a tight interval and a clear signal: only the 0.5 dB floor decides
        assert!(!band(0.49, 0.01, 20.0).significant(0.0));
        assert!(band(0.5, 0.01, 20.0).significant(0.0));
        assert!(band(-0.5, 0.01, 20.0).significant(0.0), "either direction");
        assert!(!band(-0.49, 0.01, 20.0).significant(0.0));
        // measured against the broadband offset, not against zero
        assert!(!band(3.2, 0.01, 20.0).significant(3.0));
        assert!(band(3.5, 0.01, 20.0).significant(3.0));
        // the interval is strict, and the signal has to be 6 dB over the room
        assert!(!band(2.0, 2.0, 20.0).significant(0.0));
        assert!(band(2.01, 2.0, 20.0).significant(0.0));
        assert!(!band(2.0, 0.1, 5.99).significant(0.0));
        assert!(band(2.0, 0.1, 6.0).significant(0.0));
    }

    #[test]
    fn bands_above_10_khz_cannot_spoil_the_answer_and_a_nan_null_is_never_steady() {
        let mut bands: Vec<Band> = [250.0, 500.0, 1000.0, 2000.0].iter().map(|&h| flat_band(h, 25.0, 0.3, 0.0)).collect();
        bands.push(flat_band(16_000.0, 0.0, 9.0, 0.0));
        assert_eq!(curve_of(bands).trusted_from(), Some(250.0));
        assert!(!flat_band(1000.0, 25.0, f64::NAN, 0.0).steady());
    }

    #[test]
    fn a_change_that_shows_in_a_run_with_no_change_is_not_trusted() {
        // the passes agree with each other but the "on" passes are 3 dB above the "off" ones: drift, not trust
        let hz = [250.0, 500.0, 1000.0, 2000.0, 4000.0];
        let bands = hz.iter().map(|&h| flat_band(h, 25.0, 0.3, if h < 1000.0 { 3.0 } else { 0.0 })).collect();
        assert_eq!(curve_of(bands).trusted_from(), Some(1000.0));
    }

    #[test]
    fn a_small_difference_that_a_test_would_flag_by_chance_does_not_break_the_stretch() {
        // 8 kHz is 0.6 dB off with a tight interval: significant() would call it a change, a limit of a dB does not
        let hz = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 6300.0, 8000.0, 10_000.0];
        let bands: Vec<Band> = hz.iter().map(|&h| flat_band(h, 25.0, 0.3, if h == 8000.0 { 0.6 } else { 0.0 })).collect();
        assert!(bands[7].significant(0.0), "this is the kind of band the old test broke on");
        assert_eq!(curve_of(bands).trusted_from(), Some(125.0));
    }

    #[test]
    fn a_top_band_the_microphone_rolled_off_does_not_make_the_answer_none() {
        let hz = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 10_000.0];
        let bands = hz.iter().map(|&h| if h == 10_000.0 { flat_band(h, 2.0, 4.0, 0.0) } else { flat_band(h, 25.0, 0.3, 0.0) }).collect();
        let t = curve_of(bands).trusted().unwrap();
        assert_eq!((t.from_hz, t.to_hz), (125.0, 8000.0), "the stretch ends at the highest steady band, and says so");
    }

    #[test]
    fn the_noise_figure_is_the_largest_over_the_trusted_bands_only() {
        let hz = [63.0, 125.0, 250.0, 500.0, 1000.0];
        // 63 Hz is unsteady with a big null, and must not be the figure; 500 Hz is the largest of the stretch
        let bands = hz.iter().map(|&h| match h as u32 { 63 => flat_band(h, 25.0, 3.0, 0.0), 500 => flat_band(h, 25.0, 0.9, 0.0), _ => flat_band(h, 25.0, 0.2, 0.0) }).collect();
        let t = curve_of(bands).trusted().unwrap();
        assert_eq!((t.from_hz, t.to_hz, t.max_null_db), (125.0, 1000.0, 0.9));
    }
}
