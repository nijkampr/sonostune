//! A suggestion from a measurement: the one part of the sound that clearly stands out, and one small step to try.
//! Pure maths on a saved curve and what the speaker has. It never changes anything and never plays anything.
//!
//! The levels are the room's response (room_db, so a flat room is a flat line), measured against the middle of
//! the sound. A band counts only when it is heard well above the room noise, stands out by more than its own
//! wobble (the 95 % interval, strictly: a band exactly as far out as its wobble does not count), and by at
//! least MIN_DEVIATION_DB. A run of at least three neighbouring bands that stand out the same way gets a
//! suggestion. One band alone is the sort of thing a few bands do by chance when there are this many.

use super::measurement::{median, room_db, Band, Curve, TRUSTED_CEILING_HZ, TRUSTED_FLOOR_HZ};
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

/// Where the words are shown: the command line says which command to type, the window points at its own button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Command,
    Window,
}

/// A measurement older than this many days still works, but says how old it is.
pub const OLD_AFTER_DAYS: u64 = 30;

/// "Measure again", in the words of the place it is said: a command to type, or the window's button.
pub fn measure_again(on: Surface) -> String {
    match on {
        Surface::Command => msg!("suggest-measure-again", command = "sonostune measure"),
        Surface::Window => msg!("suggest-measure-again-window", button = msg!("window-measure-start")),
    }
}

/// How old a measurement is when it is at least OLD_AFTER_DAYS, in a sentence that says to measure again. Nothing for a
/// younger one, and nothing when the file has no date (the demo).
pub fn age_note(when: u64, now: u64, on: Surface) -> Option<String> {
    if when == 0 {
        return None;
    }
    age_note_from_days(age_days(when, now), on)
}

/// The note for a verdict, for every verdict. One that already says to measure again (a suggestion, a dip or a peak, a noisy
/// one, a changed one, an old file) gets the age alone, so the line is not said twice.
pub fn age_note_for(verdict: &Verdict, days: u64, on: Surface) -> Option<String> {
    if verdict.asks_to_measure() {
        return (days >= OLD_AFTER_DAYS).then(|| msg!("suggest-age", days = (days as i64)));
    }
    age_note_from_days(days, on)
}

/// The same, from a number of whole days.
pub fn age_note_from_days(days: u64, on: Surface) -> Option<String> {
    (days >= OLD_AFTER_DAYS).then(|| format!("{} {}", msg!("suggest-age", days = (days as i64)), measure_again(on)))
}

/// Whole days between a measurement and now (0 for one from the future).
pub fn age_days(when: u64, now: u64) -> u64 {
    now.saturating_sub(when) / 86_400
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
    /// The measured setting, or the sub, bass or treble, is not where it was at the measurement, so the curve no
    /// longer describes the speaker.
    Changed(Setting),
    /// A file from before the dials were kept: it cannot say whether they have moved.
    Old,
    /// A narrow dip in the bass: usually the room, and more bass barely fills it.
    Dip { hz: f64, db: f64 },
    /// A narrow peak in the bass: often a room mode that is there at this seat and not a step away.
    Peak { hz: f64, db: f64 },
    /// A broad dip in the low bass: laptop and phone microphones roll off there, so it may be the microphone.
    LowRolloff { hz: f64, db: f64 },
    /// The top end falls away: it may be the microphone and not the room.
    Rolloff { hz: f64, db: f64 },
    /// The top end stands out as louder: a hot microphone does that too, so it is not advice for the room.
    Bright { hz: f64, db: f64 },
}

impl Suggestion {
    pub fn louder(&self) -> bool {
        self.db > 0.0
    }

    pub fn value(&self) -> Value {
        Value::Level(self.to)
    }

    /// One whole sentence: what stands out at the place it was measured, what to try, and that it is only a suggestion.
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

    /// How sure the measurement is, that it was made at one seat, and that a room is rarely flat.
    pub fn confidence(&self) -> String {
        msg!("suggest-confidence", wobble = format!("{:.1}", self.wobble_db))
    }
}

impl Verdict {
    /// The words for a person. A suggestion is its sentence; the rest say why there is none and what to do next.
    pub fn say(&self) -> String {
        self.say_on(Surface::Command)
    }

    /// The same words for the window, which has no command to type.
    pub fn say_window(&self) -> String {
        self.say_on(Surface::Window)
    }

    fn say_on(&self, on: Surface) -> String {
        let then = |main: String| format!("{main} {}", measure_again(on));
        match self {
            Verdict::Try(s) => s.sentence(),
            Verdict::Flat => msg!("suggest-flat"),
            Verdict::Noisy => then(msg!("suggest-noisy")),
            Verdict::NoSetting { hz, db } => {
                let (hz, db_text) = (format!("{hz:.0}"), format!("{:.0}", db.abs()));
                if *db > 0.0 {
                    msg!("suggest-other-louder", db = db_text, hz = hz)
                } else {
                    msg!("suggest-other-quieter", db = db_text, hz = hz)
                }
            }
            Verdict::AtLimit { setting, value } => msg!("suggest-at-limit", name = setting.name(), value = setting.shown(Value::Level(*value))),
            Verdict::Changed(setting) => then(msg!("suggest-changed", name = setting.name())),
            Verdict::Old => then(msg!("suggest-old")),
            Verdict::Dip { hz, db } => msg!("suggest-dip", db = format!("{:.0}", db.abs()), hz = format!("{hz:.0}")),
            Verdict::Rolloff { hz, db } => msg!("suggest-rolloff", db = format!("{:.0}", db.abs()), hz = format!("{hz:.0}")),
            Verdict::Peak { hz, db } => msg!("suggest-peak", db = format!("{:.0}", db.abs()), hz = format!("{hz:.0}")),
            Verdict::Bright { hz, db } => msg!("suggest-bright", db = format!("{:.0}", db.abs()), hz = format!("{hz:.0}")),
            Verdict::LowRolloff { hz, db } => msg!("suggest-low-rolloff", db = format!("{:.0}", db.abs()), hz = format!("{hz:.0}")),
        }
    }

    /// Does its own text already say to measure again?
    pub fn asks_to_measure(&self) -> bool {
        matches!(self, Verdict::Try(_) | Verdict::Noisy | Verdict::Changed(_) | Verdict::Old | Verdict::Dip { .. } | Verdict::Peak { .. })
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
            Verdict::Old => "old_file",
            Verdict::Dip { .. } => "room_dip",
            Verdict::Rolloff { .. } => "rolloff",
            Verdict::Peak { .. } => "room_peak",
            Verdict::LowRolloff { .. } => "low_rolloff",
            Verdict::Bright { .. } => "bright",
        }
    }
}

/// A stretch of neighbouring bands that stand out the same way: (band hz, difference, wobble) for each.
type Run = Vec<(f64, f64, f64)>;

/// A narrow stretch is shorter than this many octaves from its lowest band to its highest (five bands or fewer). A room
/// mode is a spot, not a slope.
const NARROW_OCTAVES: f64 = 0.75;
/// A fall or a rise that reaches this far up is taken for the microphone, not the room.
const ROLLOFF_FROM_HZ: f64 = 8_000.0;

/// What to do about a stretch that stands out.
enum Plan {
    /// Turn this dial.
    Dial(Setting),
    /// Say so and send the person to the room, not the dial.
    Dip,
    /// A narrow peak: it may be this seat only.
    Peak,
    /// A broad dip in the low bass: it may be the microphone.
    LowRolloff,
    /// Say so and leave the dial alone.
    Rolloff,
    /// The top end is louder: as likely the microphone.
    Bright,
    /// No dial moves that part of the sound.
    Nothing,
}

/// The dial that moves a stretch of the sound on this speaker, or why not. A narrow stretch of bass, a dip or a peak, is
/// usually a room mode: it is there at the seat that was measured and not a step away, and a dial does not move it. A broad
/// dip in the low bass is as likely the microphone, which rolls off there. A treble that falls away to the top, or rises
/// to it, is as likely the microphone too (one measurement carries the microphone's own response). None of these gets a dial.
fn plan_for(run: &Run, st: &State) -> Plan {
    let (hz, db, _) = peak(run);
    let (low, high) = (run[0].0, run[run.len() - 1].0);
    let setting = if hz < BASS_BELOW_HZ {
        if (high / low).log2() < NARROW_OCTAVES {
            return if db < 0.0 { Plan::Dip } else { Plan::Peak };
        }
        // decided by where it is deepest, not by where it starts: a dip that bottoms out above the floor is the room's
        if db < 0.0 && hz < TRUSTED_FLOOR_HZ {
            return Plan::LowRolloff;
        }
        if st.supports(Setting::Sub) { Setting::Sub } else { Setting::Bass }
    } else if hz >= TREBLE_FROM_HZ {
        if high >= ROLLOFF_FROM_HZ {
            return if db < 0.0 { Plan::Rolloff } else { Plan::Bright };
        }
        Setting::Treble
    } else {
        return Plan::Nothing;
    };
    if st.supports(setting) && matches!(st.value(setting), Some(Value::Level(_))) { Plan::Dial(setting) } else { Plan::Nothing }
}

/// The band of a stretch that is furthest from the middle.
fn peak(r: &Run) -> (f64, f64, f64) {
    *r.iter().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).expect("a run has bands")
}

/// Read a saved measurement against what the speaker is now, and say what to try, or why nothing.
pub fn judge(curve: &Curve, st: &State) -> Verdict {
    // the curve shows the speaker with the measured setting at its second value: if it is not there now, it is another speaker
    let change = &curve.change;
    if st.value(change.setting) != Some(change.second) {
        return Verdict::Changed(change.setting);
    }
    // the sub, bass and treble shape what was heard: an old file says nothing about them, and a moved one is another sound
    if curve.dials.is_empty() {
        return Verdict::Old;
    }
    if let Some(&(moved, _)) = curve.dials.iter().find(|&&(s, n)| s != change.setting && st.value(s) != Some(Value::Level(n))) {
        return Verdict::Changed(moved);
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
    // the run with the biggest difference that a dial here can move
    let biggest = |a: &&Run, b: &&Run| peak(a).1.abs().total_cmp(&peak(b).1.abs());
    let best = runs.iter().filter(|r| matches!(plan_for(r, st), Plan::Dial(_))).max_by(biggest);
    let Some(run) = best else {
        // no dial helps: say why for the biggest stretch
        return match runs.iter().max_by(biggest) {
            Some(r) => {
                let (hz, db, _) = peak(r);
                match plan_for(r, st) {
                    Plan::Dip => Verdict::Dip { hz, db },
                    Plan::Peak => Verdict::Peak { hz, db },
                    Plan::LowRolloff => Verdict::LowRolloff { hz, db },
                    Plan::Rolloff => Verdict::Rolloff { hz, db },
                    Plan::Bright => Verdict::Bright { hz, db },
                    _ => Verdict::NoSetting { hz, db },
                }
            }
            None => Verdict::Flat,
        };
    };
    let (hz, db, wobble_db) = peak(run);
    let Plan::Dial(setting) = plan_for(run, st) else { unreachable!("filtered above") };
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
    use crate::domain::measurement::{band_centres, dials_of};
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
        Curve { bands, offset_db: 0.0, pairs: 4, secs: 10.0, vol: 12, mic: "Fake Mic".into(), mic_sr: 48_000, when: 7, change, dials: dials_of(&speaker()), software: String::new(), room: String::new(), seat: String::new(), file: None }
    }

    /// The same measurement, made with the speaker as it is in this state.
    fn made_with(shape: impl Fn(f64) -> f64, st: &State) -> Curve {
        Curve { dials: dials_of(st), ..curve(shape) }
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
        let s = tries(judge(&curve(bump(4_500.0, 7_000.0, -6.0)), &speaker()));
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
        let s = tries(judge(&made_with(bump(45.0, 90.0, 6.0), &bar), &bar));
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
        let s = tries(judge(&curve(|hz| if hz < 90.0 { 5.0 } else if (5_000.0..7_500.0).contains(&hz) { -8.0 } else { 0.0 }), &speaker()));
        assert_eq!(s.setting, Setting::Treble);
        // and a bigger one in the middle does not hide a smaller one a dial can move
        let s = tries(judge(&curve(|hz| if (500.0..1_000.0).contains(&hz) { 12.0 } else if hz < 90.0 { 5.0 } else { 0.0 }), &speaker()));
        assert_eq!(s.setting, Setting::Sub);
    }

    #[test]
    fn a_step_never_goes_past_the_end_of_the_dial() {
        let at_end = State { sub: -15, ..speaker() };
        let v = judge(&made_with(bump(45.0, 90.0, 9.0), &at_end), &at_end);
        assert_eq!(v, Verdict::AtLimit { setting: Setting::Sub, value: -15 });
        assert!(v.say().contains("already") && !v.say().contains("Try"), "{}", v.say());
        // near the end it is held inside the range
        let near = State { sub: -14, ..speaker() };
        assert_eq!(tries(judge(&made_with(bump(45.0, 90.0, 9.0), &near), &near)).to, -15);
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
    fn a_dial_that_moved_since_the_measurement_is_not_suggested_from_and_so_a_second_try_is_refused() {
        let c = curve(bump(45.0, 90.0, 6.0));
        assert!(matches!(judge(&c, &speaker()), Verdict::Try(_)));
        // each of the three, moved on its own
        for (moved, st) in [(Setting::Sub, State { sub: 0, ..speaker() }), (Setting::Bass, State { bass: 1, ..speaker() }), (Setting::Treble, State { treble: 3, ..speaker() })] {
            assert_eq!(judge(&c, &st), Verdict::Changed(moved));
        }
        // after the suggestion was tried (sub 2 to 0) the same measurement says measure again, not another step
        let Verdict::Try(s) = judge(&c, &speaker()) else { panic!("a suggestion") };
        assert_eq!(judge(&c, &State { sub: s.to, ..speaker() }), Verdict::Changed(Setting::Sub));
    }

    #[test]
    fn a_file_that_does_not_say_where_the_dials_were_is_not_used() {
        let c = Curve { dials: Vec::new(), ..curve(bump(45.0, 90.0, 6.0)) };
        let v = judge(&c, &speaker());
        assert_eq!(v, Verdict::Old);
        assert!(v.say().contains("older version") && v.say().contains("sonostune measure"), "{}", v.say());
    }

    #[test]
    fn a_narrow_dip_in_the_bass_is_the_room_and_gets_no_dial() {
        // 80 to 110 Hz, well under an octave: the room, and more bass barely fills it
        let v = judge(&curve(bump(78.0, 112.0, -8.0)), &speaker());
        assert!(matches!(v, Verdict::Dip { hz, db } if (70.0..=120.0).contains(&hz) && db < -7.0), "{v:?}");
        let said = v.say();
        assert!(said.contains("room") && said.contains("moving the speaker or your seat") && !said.contains("try sub"), "{said}");
        // a dip that is a stretch higher than the floor but still narrow is the same
        assert!(matches!(judge(&curve(bump(125.0, 175.0, -8.0)), &speaker()), Verdict::Dip { .. }));
        // and a dip that a dial could move does not hide behind it: the treble is offered first
        let s = tries(judge(&curve(|hz| if (78.0..112.0).contains(&hz) { -9.0 } else if (4_500.0..7_000.0).contains(&hz) { -4.0 } else { 0.0 }), &speaker()));
        assert_eq!(s.setting, Setting::Treble);
    }

    #[test]
    fn a_broad_dip_in_the_low_bass_may_be_the_microphone_and_gets_no_dial() {
        // from 50 Hz up past the floor, wider than a room mode, deepest down low: laptop and phone microphones roll off there
        let dip = |hz: f64| if !(50.0..=190.0).contains(&hz) { 0.0 } else if hz < 120.0 { -7.0 } else { -4.0 };
        let v = judge(&curve(dip), &speaker());
        assert!(matches!(v, Verdict::LowRolloff { db, .. } if db < -6.0), "{v:?}");
        assert_eq!(v.code(), "low_rolloff");
        let said = v.say();
        assert!(said.contains("microphone") && said.contains("laptops and phones") && !said.contains("try sub"), "{said}");
        // the same on a speaker with no sub: the bass dial is left alone too
        let bar = State { caps: Capabilities { sub: false, ..Capabilities::default() }, ..speaker() };
        assert!(matches!(judge(&made_with(dip, &bar), &bar), Verdict::LowRolloff { .. }));
        // a broad bass bump is not a microphone problem
        assert!(matches!(judge(&curve(bump(50.0, 190.0, 6.0)), &speaker()), Verdict::Try(_)));
        // the floor is a number the trusted range uses
        assert_eq!(TRUSTED_FLOOR_HZ, 150.0);
    }

    #[test]
    fn a_broad_dip_that_bottoms_out_above_the_floor_is_a_normal_bass_suggestion() {
        // 140 to 300 Hz, deepest at about 190 Hz: it starts below 150 but the deepest band is not in the microphone's range
        let shape = |hz: f64| if !(140.0..=300.0).contains(&hz) { 0.0 } else if (170.0..=200.0).contains(&hz) { -8.0 } else { -4.0 };
        let s = tries(judge(&curve(shape), &speaker()));
        assert_eq!(s.setting, Setting::Sub, "{s:?}");
        assert!(s.hz > TRUSTED_FLOOR_HZ && s.hz < 200.0 && !s.louder() && s.to > s.from, "turned up: {s:?}");
        // the same width with the deepest band below the floor is the microphone
        let low = |hz: f64| if !(100.0..=300.0).contains(&hz) { 0.0 } else if (110.0..=140.0).contains(&hz) { -8.0 } else { -4.0 };
        assert!(matches!(judge(&curve(low), &speaker()), Verdict::LowRolloff { hz, .. } if hz < TRUSTED_FLOOR_HZ));
    }

    #[test]
    fn the_confidence_line_does_not_say_bass_for_a_treble_suggestion() {
        let treble = tries(judge(&curve(bump(4_500.0, 7_000.0, -6.0)), &speaker()));
        let line = treble.confidence();
        assert_eq!(treble.setting, Setting::Treble);
        assert!(line.contains("the sound can be different a step away") && !line.to_lowercase().contains("bass"), "{line}");
        let bass = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()));
        assert!(bass.confidence().contains("a step away") && bass.confidence().contains("at that one spot"), "{}", bass.confidence());
    }

    #[test]
    fn the_age_is_not_said_with_a_second_measure_again() {
        let verdicts = [
            judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()),
            Verdict::Dip { hz: 90.0, db: -6.0 },
            Verdict::Peak { hz: 90.0, db: 6.0 },
            Verdict::Rolloff { hz: 9000.0, db: -6.0 },
            Verdict::LowRolloff { hz: 80.0, db: -6.0 },
            Verdict::NoSetting { hz: 800.0, db: 5.0 },
            Verdict::AtLimit { setting: Setting::Sub, value: -15 },
            Verdict::Changed(Setting::Sub),
            Verdict::Old,
            Verdict::Noisy,
        ];
        assert!(matches!(verdicts[0], Verdict::Try(_)), "{:?}", verdicts[0]);
        for v in verdicts {
            for (on, said) in [(Surface::Command, v.say()), (Surface::Window, v.say_window())] {
                let note = age_note_for(&v, 45, on).unwrap();
                assert!(note.contains("45 days old"), "{note}");
                let all = format!("{said} {note}").to_lowercase();
                assert_eq!(all.matches("measure again").count(), 1, "{:?} said it twice: {all}", v.code());
                assert_eq!(age_note_for(&v, 29, on), None);
            }
        }
        // a verdict that does not ask to measure again gets the age with it
        let flat = age_note_for(&Verdict::Flat, 45, Surface::Command).unwrap();
        assert!(flat.contains("45 days old") && flat.contains("sonostune measure"), "{flat}");
    }

    #[test]
    fn a_narrow_peak_in_the_bass_may_be_this_seat_only_and_gets_no_dial() {
        let v = judge(&curve(bump(78.0, 112.0, 8.0)), &speaker());
        assert!(matches!(v, Verdict::Peak { hz, db } if (70.0..=120.0).contains(&hz) && db > 7.0), "{v:?}");
        assert_eq!(v.code(), "room_peak");
        let said = v.say();
        assert!(said.contains("seat") && said.contains("step away") && !said.contains("try sub"), "{said}");
        // five bands (two thirds of an octave) is still narrow, six (five sixths) is a stretch with a dial
        assert!(matches!(judge(&curve(bump(49.0, 80.0, 8.0)), &speaker()), Verdict::Peak { .. }));
        assert!(matches!(judge(&curve(bump(49.0, 89.0, 8.0)), &speaker()), Verdict::Try(_)));
        // a narrow peak in the treble is not a room mode: it still gets the treble dial
        assert!(matches!(judge(&curve(bump(5_000.0, 6_400.0, 8.0)), &speaker()), Verdict::Try(_)));
    }

    #[test]
    fn a_measurement_says_how_old_it_is_once_it_is_a_month_old() {
        let day = 86_400;
        let when = 1_000_000;
        assert_eq!(age_note(when, when + 29 * day, Surface::Command), None, "a young one says nothing");
        let note = age_note(when, when + 30 * day, Surface::Command).expect("a month old");
        assert!(note.contains("30 days old") && note.contains("sonostune measure"), "{note}");
        let window = age_note(when, when + 45 * day, Surface::Window).unwrap();
        assert!(window.contains("45 days old") && window.contains("measure the room") && !window.contains("sonostune"), "{window}");
        assert_eq!(age_note(0, 50 * day, Surface::Command), None, "no date, no age");
        assert_eq!(age_note(when, when - 5, Surface::Command), None, "a date in the future is not old");
        assert_eq!(age_days(when, when + 2 * day + 5), 2);
    }

    #[test]
    fn a_treble_that_falls_away_to_the_top_may_be_the_microphone() {
        let v = judge(&curve(bump(6_500.0, 10_000.0, -7.0)), &speaker());
        assert!(matches!(v, Verdict::Rolloff { db, .. } if db < -6.0), "{v:?}");
        assert!(v.say().contains("microphone") && !v.say().contains("try treble"), "{}", v.say());
    }

    #[test]
    fn a_treble_that_is_bright_to_the_top_may_be_the_microphone_too() {
        // a flat room with a microphone 4 dB hot from 5 to 9 kHz must not turn the treble dial
        let v = judge(&curve(bump(5_000.0, 9_000.0, 4.0)), &speaker());
        assert!(matches!(v, Verdict::Bright { db, .. } if db > 3.0), "{v:?}");
        assert_eq!(v.code(), "bright");
        assert!(v.say().contains("microphone") && !v.say().contains("try treble"), "{}", v.say());
        // a slope up to the top, as a microphone with a tilt gives
        let v = judge(&curve(|hz| if hz >= 3_000.0 { 1.5 * (hz / 3_000.0).log2() } else { 0.0 }), &speaker());
        assert!(!matches!(v, Verdict::Try(_)), "{v:?}");
        let loud = judge(&curve(bump(6_500.0, 10_000.0, 7.0)), &speaker());
        assert!(matches!(loud, Verdict::Bright { .. }), "{loud:?}");
        // a stretch that stops below the part where microphones misbehave still gets its step
        let s = tries(judge(&curve(bump(4_500.0, 6_500.0, 6.0)), &speaker()));
        assert_eq!((s.setting, s.from, s.to), (Setting::Treble, 1, -1));
    }

    #[test]
    fn a_suggestion_that_follows_the_curve_in_the_made_up_language_is_marked() {
        crate::i18n::tests::in_language("xx", || {
            let s = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()));
            assert!(s.sentence().starts_with("xx: ") && s.confidence().starts_with("xx: "));
            for v in [Verdict::Flat, Verdict::Noisy, Verdict::NoSetting { hz: 800.0, db: -5.0 }, Verdict::AtLimit { setting: Setting::Sub, value: 3 }, Verdict::Changed(Setting::Bass), Verdict::Old, Verdict::Dip { hz: 90.0, db: -6.0 }, Verdict::Rolloff { hz: 9000.0, db: -6.0 }, Verdict::Bright { hz: 9000.0, db: 6.0 }, Verdict::Peak { hz: 90.0, db: 6.0 }, Verdict::LowRolloff { hz: 80.0, db: -6.0 }] {
                assert!(v.say().starts_with("xx: "), "{v:?}");
            }
        });
    }

    #[test]
    fn the_words_are_plain() {
        let s = tries(judge(&curve(bump(45.0, 90.0, 6.0)), &speaker()));
        for text in [s.sentence(), s.confidence(), Verdict::Flat.say(), Verdict::Noisy.say(), Verdict::NoSetting { hz: 800.0, db: 5.0 }.say(), Verdict::NoSetting { hz: 800.0, db: -5.0 }.say(), Verdict::AtLimit { setting: Setting::Sub, value: -15 }.say(), Verdict::Changed(Setting::Sub).say(), Verdict::Old.say(), Verdict::Dip { hz: 90.0, db: -6.0 }.say(), Verdict::Rolloff { hz: 9000.0, db: -6.0 }.say(), Verdict::Bright { hz: 9000.0, db: 6.0 }.say(), Verdict::Peak { hz: 90.0, db: 6.0 }.say(), Verdict::LowRolloff { hz: 80.0, db: -6.0 }.say(), age_note(1, 90 * 86_400, Surface::Command).unwrap(), age_note(1, 90 * 86_400, Surface::Window).unwrap(), Verdict::Noisy.say_window(), Verdict::Old.say_window(), Verdict::Changed(Setting::Sub).say_window()] {
            assert!(!text.contains(['\u{2014}', '\u{2013}']), "{text}");
        }
    }
}
