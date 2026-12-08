//! A suggestion from a measurement: the one part of the sound that clearly stands out, and one small step to try.
//! Pure maths on a saved curve and what the speaker has. It never changes anything and never plays anything.
//!
//! The levels are the room's response (room_db, so a flat room is a flat line), measured against the middle of
//! the sound. A band counts only when it is heard well above the room noise, stands out by more than its own
//! wobble (the 95 % interval, strictly: a band exactly as far out as its wobble does not count), and by at
//! least MIN_DEVIATION_DB. A run of at least three neighbouring bands that stand out the same way gets a
//! suggestion. One band alone is the sort of thing a few bands do by chance when there are this many.

use super::measurement::{median, room_db, Band, Curve, TRUSTED_CEILING_HZ};
use super::{Kind, Setting, State, Value};
use crate::i18n::msg;

/// Standing out by less than this is not worth a step on a dial, however sure the measurement is.
pub const MIN_DEVIATION_DB: f64 = 3.0;
/// Heard at least this far above the room noise, or the band says nothing.
const MIN_SNR_DB: f64 = 6.0;
/// The bands are a sixth of an octave wide, so three of them are half an octave.
const MIN_RUN: usize = 3;
/// Below this a stand-out is bass: the sub, or the bass dial where there is no sub.
const BASS_BELOW_HZ: f64 = 200.0;
/// From this up a stand-out is treble.
const TREBLE_FROM_HZ: f64 = 4_000.0;
/// One step on the dial for this many dB of difference: a first try, not a full correction.
const DB_PER_STEP: f64 = 3.0;
/// Never more than this many steps in one suggestion.
const MAX_STEPS: i64 = 3;

/// One small step to try, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub setting: Setting,
    /// Where the setting is now, and where to try it.
    pub from: i64,
    pub to: i64,
    /// The strongest band of the stretch that stands out, and the stretch itself.
    pub hz: f64,
    pub from_hz: f64,
    pub to_hz: f64,
    /// How far that band is from the middle of the sound (positive: louder).
    pub db: f64,
    /// The band's own wobble (95 % interval), which the difference had to beat.
    pub wobble_db: f64,
}

/// What a measurement says to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Try(Suggestion),
    /// Nothing stands out by more than the measurement's own wobble.
    Flat,
    /// Too many bands too quiet, no wobble to judge by, or a wobble too big to see a few dB through.
    Noisy,
    /// Something stands out (db is positive when louder), but no setting this speaker has moves that part of the sound.
    NoSetting { hz: f64, db: f64 },
    /// The setting was already at the end of its range, in the direction that is needed.
    AtLimit { setting: Setting, value: i64 },
    /// The measured setting is not where it was measured, so the curve no longer describes the speaker.
    Changed(Setting),
}

impl Suggestion {
    pub fn louder(&self) -> bool {
        self.db > 0.0
    }

    pub fn value(&self) -> Value {
        Value::Level(self.to)
    }

    /// One whole sentence: what stands out, what to try, and that it is only a suggestion.
    pub fn sentence(&self) -> String {
        let (hz, db) = (format!("{:.0}", self.hz), format!("{:.0}", self.db.abs()));
        // zero reads as 0, not +0
        let (name, value) = (self.setting.name(), if self.to == 0 { "0".to_string() } else { self.setting.shown(self.value()) });
        match (self.setting == Setting::Treble, self.louder()) {
            (false, true) => msg!("suggest-bass-louder", db = db, hz = hz, name = name, value = value),
            (false, false) => msg!("suggest-bass-quieter", db = db, hz = hz, name = name, value = value),
            (true, true) => msg!("suggest-treble-louder", db = db, hz = hz, name = name, value = value),
            (true, false) => msg!("suggest-treble-quieter", db = db, hz = hz, name = name, value = value),
        }
    }

    /// How sure the measurement is, and that a room is rarely flat.
    pub fn confidence(&self) -> String {
        msg!("suggest-confidence", wobble = format!("{:.1}", self.wobble_db))
    }
}

impl Verdict {
    /// The words for a person. A suggestion is its sentence; the rest say why there is none and what to do next.
    pub fn say(&self) -> String {
        match self {
            Verdict::Try(s) => s.sentence(),
            Verdict::Flat => msg!("suggest-flat"),
            Verdict::Noisy => msg!("suggest-noisy", command = "sonostune measure"),
            Verdict::NoSetting { hz, db } => {
                let (hz, db_text) = (format!("{hz:.0}"), format!("{:.0}", db.abs()));
                if *db > 0.0 {
                    msg!("suggest-other-louder", db = db_text, hz = hz)
                } else {
                    msg!("suggest-other-quieter", db = db_text, hz = hz)
                }
            }
            Verdict::AtLimit { setting, value } => msg!("suggest-at-limit", name = setting.name(), value = setting.shown(Value::Level(*value))),
            Verdict::Changed(setting) => msg!("suggest-changed", name = setting.name(), command = "sonostune measure"),
        }
    }

    /// A fixed word for scripts, never translated.
    pub fn code(&self) -> &'static str {
        match self {
            Verdict::Try(_) => "try",
            Verdict::Flat => "flat",
            Verdict::Noisy => "noisy",
            Verdict::NoSetting { .. } => "no_setting",
            Verdict::AtLimit { .. } => "at_limit",
            Verdict::Changed(_) => "changed",
        }
    }
}

/// A stretch of neighbouring bands that stand out the same way: (band hz, difference, wobble) for each.
type Run = Vec<(f64, f64, f64)>;

/// The setting that moves this part of the sound on this speaker, if there is one.
fn setting_for(hz: f64, st: &State) -> Option<Setting> {
    let setting = if hz < BASS_BELOW_HZ {
        if st.supports(Setting::Sub) { Setting::Sub } else { Setting::Bass }
    } else if hz >= TREBLE_FROM_HZ {
        Setting::Treble
    } else {
        return None;
    };
    (st.supports(setting) && matches!(st.value(setting), Some(Value::Level(_)))).then_some(setting)
}

/// Read a saved measurement against what the speaker is now, and say what to try, or why nothing.
pub fn judge(curve: &Curve, st: &State) -> Verdict {
    // the curve shows the speaker with the measured setting at its second value: if it is not there now, it is another speaker
    let change = &curve.change;
    if st.value(change.setting) != Some(change.second) {
        return Verdict::Changed(change.setting);
    }
    let mut bands: Vec<&Band> = curve.bands.iter().filter(|b| b.hz.is_finite() && b.hz > 0.0 && b.hz <= TRUSTED_CEILING_HZ).collect();
    bands.sort_by(|a, b| a.hz.total_cmp(&b.hz));
    let judged = |b: &Band| b.snr_db >= MIN_SNR_DB && b.ci_db.is_finite() && b.on_db.is_finite();
    let usable: Vec<&&Band> = bands.iter().filter(|b| judged(b)).collect();
    let mut wobbles: Vec<f64> = usable.iter().map(|b| b.ci_db).collect();
    // most bands must be judgeable, and the wobble must be small enough to see a few dB through
    if usable.len() * 2 < bands.len() || usable.is_empty() || median(&mut wobbles) > MIN_DEVIATION_DB {
        return Verdict::Noisy;
    }
    let level = |b: &Band| room_db(b.hz, b.on_db);
    let mut mid: Vec<f64> = usable.iter().filter(|b| (100.0..=TRUSTED_CEILING_HZ).contains(&b.hz)).map(|b| level(b)).collect();
    if mid.is_empty() {
        return Verdict::Noisy;
    }
    let reference = median(&mut mid);
    // runs of neighbouring bands that stand out the same way
    let mut runs: Vec<Run> = Vec::new();
    let mut open = false;
    for b in &bands {
        let dev = level(b) - reference;
        let counts = judged(b) && dev.abs() > b.ci_db && dev.abs() >= MIN_DEVIATION_DB;
        if !counts {
            open = false;
            continue;
        }
        match runs.last_mut() {
            Some(run) if open && (run[0].1 > 0.0) == (dev > 0.0) => run.push((b.hz, dev, b.ci_db)),
            _ => runs.push(vec![(b.hz, dev, b.ci_db)]),
        }
        open = true;
    }
    runs.retain(|r| r.len() >= MIN_RUN);
    let peak = |r: &Run| *r.iter().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).expect("a run has bands");
    // the run with the biggest difference that a setting here can move
    let best = runs.iter().filter(|r| setting_for(peak(r).0, st).is_some()).max_by(|a, b| peak(a).1.abs().total_cmp(&peak(b).1.abs()));
    let Some(run) = best else {
        return match runs.iter().max_by(|a, b| peak(a).1.abs().total_cmp(&peak(b).1.abs())) {
            Some(r) => Verdict::NoSetting { hz: peak(r).0, db: peak(r).1 },
            None => Verdict::Flat,
        };
    };
    let (hz, db, wobble_db) = peak(run);
    let setting = setting_for(hz, st).expect("filtered above");
    let (Kind::Level { min, max }, Some(Value::Level(now))) = (setting.kind(), st.value(setting)) else { return Verdict::Flat };
    // louder than the rest: turn it down; quieter: turn it up
    let steps = ((db.abs() / DB_PER_STEP).round() as i64).clamp(1, MAX_STEPS);
    let to = (now - db.signum() as i64 * steps).clamp(min, max);
    if to == now {
        return Verdict::AtLimit { setting, value: now };
    }
    Verdict::Try(Suggestion { setting, from: now, to, hz, from_hz: run[0].0, to_hz: run[run.len() - 1].0, db, wobble_db })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::measurement::band_centres;
    use crate::domain::{Capabilities, Change};

    /// A saved measurement of a room whose response is "shape" dB at each band (0 is flat).
    fn curve_with(shape: impl Fn(f64) -> f64, ci: f64, snr: f64, change: Change) -> Curve {
        let bands = band_centres(48_000)
            .into_iter()
            .map(|hz| {
                let raw = shape(hz) - 10.0 * (hz / 1000.0).log10();
                Band { hz, on_db: raw, off_db: raw, diff_db: 0.0, null_db: ci / 2.0, ci_db: ci, snr_db: snr }
            })
            .collect();
        Curve { bands, offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when: 7, change, file: None }
    }

    fn curve(shape: impl Fn(f64) -> f64) -> Curve {
        curve_with(shape, 0.5, 20.0, Change::trueplay())
    }

    fn speaker() -> State {
        State { trueplay: crate::domain::Trueplay::On, sub: 2, bass: 0, treble: 1, ..State::default() }
    }

    /// A bump of "db" between two frequencies, flat elsewhere.
    fn bump(from: f64, to: f64, db: f64) -> impl Fn(f64) -> f64 {
        move |hz| if (from..=to).contains(&hz) { db } else { 0.0 }
    }

    fn tries(v: Verdict) -> Suggestion {
        match v {
            Verdict::Try(s) => s,
            other => panic!("expected a suggestion, got {other:?}"),
        }
    }

    #[test]
    fn a_known_bump_in_the_bass_says_to_turn_the_sub_down() {
        let s = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()));
        assert_eq!((s.setting, s.from, s.to), (Setting::Sub, 2, 0), "6 dB is two steps down");
        assert!(s.louder() && (s.db - 6.0).abs() < 0.01, "{s:?}");
        assert!(s.hz >= 50.0 && s.hz <= 90.0 && s.from_hz <= s.hz && s.hz <= s.to_hz);
        let said = s.sentence();
        assert!(said.contains("6 dB louder") && said.contains("only a suggestion") && said.contains("try sub 0"), "{said}");
    }

    #[test]
    fn a_known_dip_in_the_treble_says_to_turn_the_treble_up() {
        let s = tries(judge(&curve(bump(5_000.0, 9_000.0, -6.0)), &speaker()));
        assert_eq!((s.setting, s.from, s.to), (Setting::Treble, 1, 3));
        assert!(!s.louder());
        assert!(s.sentence().contains("quieter") && s.sentence().contains("treble"), "{}", s.sentence());
    }

    #[test]
    fn a_flat_measurement_gives_nothing() {
        assert_eq!(judge(&curve(|_| 0.0), &speaker()), Verdict::Flat);
        // a gentle slope is not a bump: nothing is 3 dB from the middle
        assert_eq!(judge(&curve(|hz| 0.3 * (hz / 1000.0).log2()), &speaker()), Verdict::Flat);
    }

    #[test]
    fn a_noisy_measurement_gives_nothing() {
        // the bump is there, but each band wobbles by 8 dB: nothing can be told apart from chance
        assert_eq!(judge(&curve_with(bump(45.0, 90.0, 6.0), 8.0, 20.0, Change::trueplay()), &speaker()), Verdict::Noisy);
        // most bands drowned in the room
        assert_eq!(judge(&curve_with(bump(45.0, 90.0, 6.0), 0.5, 3.0, Change::trueplay()), &speaker()), Verdict::Noisy);
        // a file from before the wobble was kept
        assert_eq!(judge(&curve_with(bump(45.0, 90.0, 6.0), f64::NAN, 20.0, Change::trueplay()), &speaker()), Verdict::Noisy);
        assert_eq!(judge(&Curve { bands: vec![], ..curve(|_| 0.0) }, &speaker()), Verdict::Noisy);
    }

    #[test]
    fn a_bump_inside_its_own_confidence_band_gives_nothing() {
        // 5 dB up, but those bands wobble by 6 dB (the rest of the measurement is steady): not beyond it
        let mut c = curve(bump(45.0, 90.0, 5.0));
        for b in c.bands.iter_mut().filter(|b| b.hz <= 90.0) {
            b.ci_db = 6.0;
        }
        assert_eq!(judge(&c, &speaker()), Verdict::Flat);
        // the same bump with a steady measurement is a suggestion
        assert!(matches!(judge(&curve(bump(45.0, 90.0, 5.0)), &speaker()), Verdict::Try(_)));
    }

    #[test]
    fn the_boundaries_are_strict_where_they_say_so() {
        // exactly as far out as the wobble does not count; a little more does
        let at = |db: f64, wobble: f64| judge(&curve_with(bump(45.0, 90.0, db), wobble, 20.0, Change::trueplay()), &speaker());
        assert_eq!(at(3.0, 3.0), Verdict::Flat);
        assert!(matches!(at(3.2, 2.0), Verdict::Try(_)));
        // 3 dB is the least that counts, and 2.9 is under it
        assert!(matches!(at(3.0, 0.5), Verdict::Try(_)));
        assert_eq!(at(2.9, 0.5), Verdict::Flat);
    }

    #[test]
    fn one_or_two_bands_are_not_a_stretch() {
        // 50 and 56 Hz only: two bands
        assert_eq!(judge(&curve(bump(49.0, 57.0, 8.0)), &speaker()), Verdict::Flat);
        // two up and one down is not a stretch either
        assert_eq!(judge(&curve(|hz| if hz < 60.0 { 8.0 } else if hz < 66.0 { -8.0 } else { 0.0 }), &speaker()), Verdict::Flat);
    }

    #[test]
    fn only_settings_this_speaker_has_are_suggested() {
        let bar = State { caps: Capabilities { sub: false, ..Capabilities::default() }, bass: 3, ..speaker() };
        let s = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &bar));
        assert_eq!((s.setting, s.from, s.to), (Setting::Bass, 3, 1), "no sub, no sub dial: the bass dial");
    }

    #[test]
    fn the_middle_of_the_sound_has_no_dial() {
        let said = match judge(&curve(bump(600.0, 1_000.0, 8.0)), &speaker()) {
            Verdict::NoSetting { hz, db } => {
                assert!((600.0..=1_000.0).contains(&hz) && db > 7.0);
                Verdict::NoSetting { hz, db }.say()
            }
            other => panic!("{other:?}"),
        };
        assert!(said.contains("no setting") && !said.contains("Try"), "{said}");
    }

    #[test]
    fn the_biggest_stand_out_that_a_dial_can_move_wins() {
        // a 5 dB bass bump and an 8 dB treble dip: the bigger one
        let s = tries(judge(&curve(|hz| if hz < 90.0 { 5.0 } else if hz > 5_000.0 { -8.0 } else { 0.0 }), &speaker()));
        assert_eq!(s.setting, Setting::Treble);
        // and a bigger one in the middle does not hide a smaller one a dial can move
        let s = tries(judge(&curve(|hz| if (500.0..1_000.0).contains(&hz) { 12.0 } else if hz < 90.0 { 5.0 } else { 0.0 }), &speaker()));
        assert_eq!(s.setting, Setting::Sub);
    }

    #[test]
    fn a_step_never_goes_past_the_end_of_the_dial() {
        let at_end = State { sub: -15, ..speaker() };
        let v = judge(&curve(bump(45.0, 90.0, 9.0)), &at_end);
        assert_eq!(v, Verdict::AtLimit { setting: Setting::Sub, value: -15 });
        assert!(v.say().contains("already") && !v.say().contains("Try"), "{}", v.say());
        // near the end it is held inside the range
        let near = State { sub: -14, ..speaker() };
        assert_eq!(tries(judge(&curve(bump(45.0, 90.0, 9.0)), &near)).to, -15);
        // a small stand-out is one step, a huge one is three
        assert_eq!(tries(judge(&curve(bump(45.0, 90.0, 3.2)), &speaker())).to, 1);
        assert_eq!(tries(judge(&curve(bump(45.0, 90.0, 20.0)), &speaker())).to, -1);
    }

    #[test]
    fn a_measurement_of_a_setting_that_has_moved_since_is_not_used() {
        let measured = Change::levels(Setting::Sub, 0, 4).unwrap();
        let c = curve_with(bump(45.0, 90.0, 6.0), 0.5, 20.0, measured);
        // the sub was measured at 4: at 4 now it describes the speaker, at 2 it does not
        assert!(matches!(judge(&c, &State { sub: 4, ..speaker() }), Verdict::Try(_)));
        let v = judge(&c, &State { sub: 2, ..speaker() });
        assert_eq!(v, Verdict::Changed(Setting::Sub));
        assert!(v.say().contains("sonostune measure"), "{}", v.say());
        // Trueplay measured and then switched off
        let off = State { trueplay: crate::domain::Trueplay::Off, ..speaker() };
        assert_eq!(judge(&curve(bump(45.0, 90.0, 6.0)), &off), Verdict::Changed(Setting::Trueplay));
    }

    #[test]
    fn a_suggestion_that_follows_the_curve_in_the_made_up_language_is_marked() {
        crate::i18n::tests::in_language("xx", || {
            let s = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()));
            assert!(s.sentence().starts_with("xx: ") && s.confidence().starts_with("xx: "));
            for v in [Verdict::Flat, Verdict::Noisy, Verdict::NoSetting { hz: 800.0, db: -5.0 }, Verdict::AtLimit { setting: Setting::Sub, value: 3 }, Verdict::Changed(Setting::Bass)] {
                assert!(v.say().starts_with("xx: "), "{v:?}");
            }
        });
    }

    #[test]
    fn the_words_are_plain() {
        let s = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()));
        for text in [s.sentence(), s.confidence(), Verdict::Flat.say(), Verdict::Noisy.say(), Verdict::NoSetting { hz: 800.0, db: 5.0 }.say(), Verdict::NoSetting { hz: 800.0, db: -5.0 }.say(), Verdict::AtLimit { setting: Setting::Sub, value: -15 }.say(), Verdict::Changed(Setting::Sub).say()] {
            assert!(!text.contains(['\u{2014}', '\u{2013}']), "{text}");
        }
    }
}
