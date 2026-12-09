//! Why a speaker that can play Atmos is not getting it. When the TV sends something lesser, there are
//! only a few usual causes, and which ones depend on the format we see. This reads the format the
//! speaker reports (`HTAudioIn`), its model and its source, and nothing else; it changes nothing on the speaker.

use crate::domain::atmos::{plays, Plays};
use crate::domain::{AudioFormat, Family, State};
use crate::i18n::msg;

/// The short explanation: one sentence for what the TV sends, then what to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Why {
    pub summary: String,
    pub causes: Vec<String>,
}

/// What there is to say about this speaker's TV input right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A model we know does not play Atmos.
    NoAtmos,
    /// The speaker has no TV input, so there is nothing to explain.
    NoTvInput,
    /// No height answer and a model we don't know: we can't say.
    CantTell,
    /// The speaker is not playing the TV, so the TV's format means nothing now.
    NotTv,
    /// The TV is sending Atmos, the best the speaker plays.
    Best,
    /// Nothing is coming in from the TV, so there is no lesser format to explain.
    Quiet,
    /// A format we have no code for: we don't guess.
    UnknownFormat,
    Why(Why),
}

/// The kinds of lesser format that have their own explanation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lesser {
    Stereo,
    MultiPcm,
    Dolby,
    Dts,
}

/// Plain stereo and PCM, multichannel PCM, Dolby that is not Atmos, and DTS (by its own codes). Nothing else is guessed at.
fn lesser(format: AudioFormat) -> Option<Lesser> {
    if format.is_dts() {
        return Some(Lesser::Dts);
    }
    match (format.family(), format.code()) {
        (Family::Pcm, 84934658) => Some(Lesser::MultiPcm),
        (Family::Pcm, _) => Some(Lesser::Stereo),
        (Family::Dolby, _) => Some(Lesser::Dolby),
        (Family::Atmos | Family::Silent | Family::Other, _) => None,
    }
}

/// Explain the format, or say why there is nothing to explain.
pub fn explain(st: &State) -> Outcome {
    match plays(st) {
        Plays::No => return Outcome::NoAtmos,
        Plays::NoTvInput => return Outcome::NoTvInput,
        Plays::Unknown => return Outcome::CantTell,
        Plays::Yes => {}
    }
    if !st.now_is_tv {
        return Outcome::NotTv;
    }
    let Some(kind) = lesser(st.format) else {
        return match st.format.family() {
            Family::Atmos => Outcome::Best,
            Family::Silent => Outcome::Quiet,
            _ => Outcome::UnknownFormat,
        };
    };
    let (summary, tv) = match kind {
        Lesser::Stereo => (msg!("atmos-why-stereo"), msg!("atmos-fix-stereo-tv")),
        Lesser::MultiPcm => (msg!("atmos-why-multi-pcm"), msg!("atmos-fix-multi-pcm-tv")),
        Lesser::Dolby => (msg!("atmos-why-dolby"), msg!("atmos-fix-dolby-tv")),
        Lesser::Dts => (msg!("atmos-why-dts"), msg!("atmos-fix-dts-tv")),
    };
    // the cable and the app matter for every kind; a DTS sound is the content's own choice, so the cable is not the first suspect
    let mut causes = vec![tv];
    if kind != Lesser::Dts {
        causes.push(msg!("atmos-fix-cable"));
    }
    causes.push(msg!("atmos-fix-app"));
    causes.push(msg!("atmos-fix-content"));
    Outcome::Why(Why { summary, causes })
}

/// Only when there is something to say: a speaker that plays Atmos, playing the TV, with a lesser format coming in.
pub fn why(st: &State) -> Option<Why> {
    match explain(st) {
        Outcome::Why(w) => Some(w),
        _ => None,
    }
}

/// The lines for `status --why`: the explanation, or a plain sentence for why there is none.
pub fn lines(st: &State) -> Vec<String> {
    match explain(st) {
        Outcome::NoAtmos => vec![msg!("atmos-why-no-atmos")],
        Outcome::NoTvInput => vec![msg!("atmos-why-no-tv-input")],
        Outcome::CantTell => vec![msg!("atmos-why-cant-tell")],
        Outcome::NotTv => vec![msg!("atmos-why-not-tv")],
        Outcome::Best => vec![msg!("atmos-why-best")],
        Outcome::Quiet => vec![msg!("atmos-why-quiet")],
        Outcome::UnknownFormat => vec![msg!("atmos-why-unknown-format")],
        Outcome::Why(w) => std::iter::once(w.summary).chain(w.causes.into_iter().map(|c| format!("- {c}"))).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::fakes::FakeSpeaker;
    use crate::app::ports::Speaker;
    use crate::domain::Capabilities;

    fn read(format: i64) -> State {
        let sp = FakeSpeaker::new();
        sp.edit(|s| s.format = AudioFormat(format));
        sp.read().unwrap()
    }

    fn why_for(format: i64) -> Why {
        why(&read(format)).unwrap_or_else(|| panic!("format {format} should be explained"))
    }

    #[test]
    fn every_lesser_format_has_its_own_short_explanation() {
        let mut summaries = std::collections::BTreeSet::new();
        for code in [2, 33554434, 84934658, 7, 18, 84934713, 84934714, 84934716, 118489146, 33554490, 84934721] {
            let w = why_for(code);
            assert!(w.summary.ends_with('.') && w.summary.len() < 140, "{code}: {}", w.summary);
            assert!((3..=4).contains(&w.causes.len()), "{code}");
            summaries.insert(w.summary);
        }
        assert_eq!(summaries.len(), 4, "stereo, multichannel PCM, Dolby and DTS each read differently");
    }

    #[test]
    fn a_format_we_have_no_code_for_is_not_guessed_at() {
        for code in [999, 123_456, 84934722] {
            assert!(why(&read(code)).is_none(), "{code}");
            assert_eq!(explain(&read(code)), Outcome::UnknownFormat);
        }
        assert!(!lines(&read(999)).is_empty());
    }

    #[test]
    fn dts_is_found_by_its_code_and_nothing_else_is_taken_for_it() {
        let dts = why_for(84934721);
        assert_eq!(dts.summary, msg!("atmos-why-dts"));
        assert!(dts.causes[0].contains("In the TV app or on the player, pick a Dolby or Atmos audio track if there is one."));
        assert!(!dts.causes.join(" ").contains("eARC"));
        for other in [84934713, 84934714, 84934716] {
            assert_ne!(why_for(other).summary, dts.summary, "{other}");
        }
    }

    #[test]
    fn the_four_usual_causes_are_named() {
        let all = why_for(33554434).causes.join(" ");
        for want in ["TV", "eARC", "app", "Atmos"] {
            assert!(all.contains(want), "{want}: {all}");
        }
    }

    #[test]
    fn nothing_when_the_format_is_already_the_best() {
        for atmos in [59, 61, 63] {
            assert_eq!(explain(&read(atmos)), Outcome::Best, "{atmos}");
            assert!(why(&read(atmos)).is_none());
        }
    }

    #[test]
    fn nothing_to_explain_when_the_tv_is_quiet() {
        for none in [0, 21, 22] {
            assert_eq!(explain(&read(none)), Outcome::Quiet, "{none}");
            assert!(why(&read(none)).is_none());
        }
    }

    #[test]
    fn nothing_unless_the_speaker_is_playing_the_tv() {
        for (now, is_tv) in [("Some Artist · Some Song", false), ("", false)] {
            let mut st = read(33554434);
            st.now = now.into();
            st.now_is_tv = is_tv;
            assert_eq!(explain(&st), Outcome::NotTv, "{now:?}");
            assert!(why(&st).is_none());
            assert!(lines(&st)[0].contains("TV"), "{:?}", lines(&st));
        }
        assert!(why(&read(33554434)).is_some(), "on the TV it explains");
    }

    #[test]
    fn nothing_on_a_speaker_that_does_not_play_atmos() {
        let ray = FakeSpeaker::new().without_height();
        ray.edit(|s| s.format = AudioFormat(2));
        let st = ray.read().unwrap();
        assert_eq!(explain(&st), Outcome::NoAtmos);
        assert!(why(&st).is_none());
        assert_eq!(lines(&st), vec!["This speaker doesn't play Atmos, so there is nothing to explain.".to_string()]);
    }

    #[test]
    fn a_speaker_without_a_tv_input_says_so_in_its_own_words() {
        // an Era 300 plays Atmos, but without a TV input there is no TV to explain
        let mut st = read(33554434);
        st.caps = Capabilities { sub: false, surrounds: false, height: false, tv: false, line_in: true, fixed_volume: false };
        st.model = "Sonos Era 300".into();
        assert_eq!(explain(&st), Outcome::NoTvInput);
        assert!(why(&st).is_none());
        assert_eq!(lines(&st), vec!["This speaker has no TV input, so there is nothing to explain.".to_string()]);
        assert_ne!(lines(&st), lines(&FakeSpeaker::new().without_height().read().unwrap()));
    }

    #[test]
    fn a_plain_beam_is_not_guessed_at() {
        let sp = FakeSpeaker::new().without_height().with_model("Sonos Beam");
        assert_eq!(explain(&sp.read().unwrap()), Outcome::CantTell);
    }

    #[test]
    fn a_beam_gen_2_plays_atmos_without_a_height_answer() {
        let sp = FakeSpeaker::new().without_height().with_model("Sonos Beam (Gen 2)");
        sp.edit(|s| s.format = AudioFormat(2));
        assert!(why(&sp.read().unwrap()).is_some());
        sp.edit(|s| s.format = AudioFormat(59));
        assert_eq!(explain(&sp.read().unwrap()), Outcome::Best);
    }

    #[test]
    fn when_we_cannot_tell_we_say_so_and_do_not_claim_it_has_no_atmos() {
        for model in ["", "Sonos Future 9"] {
            let sp = FakeSpeaker::new().without_height().with_model(model);
            sp.edit(|s| s.format = AudioFormat(2));
            let st = sp.read().unwrap();
            assert_eq!(explain(&st), Outcome::CantTell, "{model:?}");
            assert!(why(&st).is_none());
            assert_eq!(lines(&st).len(), 1);
            assert!(lines(&st)[0].starts_with("We can't tell whether this speaker plays Atmos."), "{:?}", lines(&st));
            assert!(lines(&st)[0].contains("Sonos app") && lines(&st)[0].contains("Beam (Gen 2)"), "a next step: {:?}", lines(&st));
            assert!(!lines(&st)[0].contains("doesn't"));
        }
    }

    #[test]
    fn the_lines_for_the_command_line() {
        let l = lines(&read(2));
        assert!(l.len() >= 4 && l[1..].iter().all(|x| x.starts_with("- ")), "{l:?}");
        assert_eq!(lines(&read(59)).len(), 1);
        assert_ne!(lines(&read(59)), lines(&read(21)));
    }

    #[test]
    fn the_words_are_plain() {
        for code in [2, 84934658, 7, 84934721] {
            let w = why_for(code);
            for text in std::iter::once(&w.summary).chain(w.causes.iter()) {
                assert!(!text.contains(['\u{2014}', '\u{2013}']), "no em or en dashes: {text}");
            }
        }
    }

    #[test]
    fn the_made_up_language_covers_it() {
        crate::i18n::tests::in_language("xx", || {
            assert!(why_for(2).summary.starts_with("xx: "));
            assert!(why_for(2).causes.iter().all(|c| c.starts_with("xx: ")));
            let mut st = read(2);
            st.now_is_tv = false;
            assert!(lines(&st)[0].starts_with("xx: "));
        });
    }
}
