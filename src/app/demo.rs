//! The demo's measurement: a made-up result, so people can see what sonostune shows before they have a
//! microphone or a speaker. It plays nothing, listens to nothing and saves nothing. The numbers are a smooth,
//! invented room (a bass dip and a lift in the voice range), the same every time.

use super::measure::preflight;
use super::ports::Speaker;
use crate::domain::measurement::{Band, Curve, HIGHEST_HZ, LOWEST_HZ};
use crate::domain::Change;
use crate::i18n::msg;
use crate::R;

const PAIRS: usize = 3;

/// A bump of `height` dB centred on `centre` Hz, `width` octaves wide.
fn bump(hz: f64, centre: f64, width: f64, height: f64) -> f64 {
    let octaves = (hz / centre).log2();
    height * (-(octaves * octaves) / (2.0 * width * width)).exp()
}

/// The made-up result of switching `change` on the demo speaker. Refused like a real measurement would be
/// (a room that was never tuned has no Trueplay to switch), so the demo teaches the same rules.
pub fn measure(sp: &dyn Speaker, change: Change) -> R<Curve> {
    let st = sp.read()?;
    // the demo plays no noise, so music playing is no reason to refuse (a real measurement asks for it to be paused)
    if let Err(blocked) = preflight(&st, &sp.player().room, true, false, &change) {
        return Err(blocked.why.into());
    }
    let mut bands = Vec::new();
    let mut hz = 63.0_f64;
    while (LOWEST_HZ..=HIGHEST_HZ).contains(&hz) {
        // a dip in the bass, a lift around the voice, and a small steady ripple so it does not look drawn with a ruler
        let diff_db = bump(hz, 110.0, 0.55, -4.2) + bump(hz, 2800.0, 0.7, 1.8) + 0.25 * (hz.ln() * 5.0).sin();
        let level = -18.0 - 6.0 * (hz / 100.0).log10();
        // the top of the range is quiet in a room: it is shown, but not counted
        let snr_db = if hz > 12_000.0 { 4.0 } else { 22.0 };
        bands.push(Band { hz, off_db: level, on_db: level + diff_db, diff_db, null_db: 0.3, ci_db: 2.0 * 0.3 / (PAIRS as f64).sqrt(), snr_db });
        hz *= 2.0_f64.powf(1.0 / 6.0);
    }
    Ok(Curve { bands, offset_db: 0.4, pairs: PAIRS, secs: 10.0, vol: 20, mic: msg!("demo-mic-name"), mic_sr: 48_000, when: 0, change, software: String::new(), room: String::new(), dials: Vec::new(), seat: String::new(), file: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::demo::DemoSpeaker;
    use crate::domain::Setting;

    #[test]
    fn the_made_up_result_has_a_real_looking_shape() {
        let c = measure(&DemoSpeaker::new(), Change::trueplay()).unwrap();
        assert!(c.bands.len() > 30, "{}", c.bands.len());
        assert!(c.file.is_none(), "nothing is saved");
        let counted = c.bands.iter().filter(|b| b.significant(c.offset_db)).count();
        assert!(counted > 3 && counted < c.bands.len(), "some bands count and some do not: {counted}");
        // the bass dip is the biggest cut, and it counts
        let dip = c.bands.iter().min_by(|a, b| a.diff_db.total_cmp(&b.diff_db)).unwrap();
        assert!(dip.hz > 80.0 && dip.hz < 150.0 && dip.significant(c.offset_db), "{dip:?}");
        // the quiet top is shown but does not count
        assert!(c.bands.iter().filter(|b| b.hz > 12_000.0).all(|b| !b.significant(c.offset_db)));
    }

    #[test]
    fn it_is_the_same_every_time() {
        let a = measure(&DemoSpeaker::new(), Change::trueplay()).unwrap();
        let b = measure(&DemoSpeaker::new(), Change::trueplay()).unwrap();
        assert_eq!(a.bands.iter().map(|x| x.diff_db).collect::<Vec<_>>(), b.bands.iter().map(|x| x.diff_db).collect::<Vec<_>>());
    }

    #[test]
    fn another_setting_can_be_shown_too() {
        let sub = Change::levels(Setting::Sub, 0, 4).unwrap();
        assert_eq!(measure(&DemoSpeaker::new(), sub).unwrap().change, sub);
    }
}
