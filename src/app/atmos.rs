//! Why a speaker that can play Atmos is not getting it. When the TV sends something lesser, there are
//! only a few usual causes, and which ones depend on the format we see. This reads the format the
//! speaker reports (`HTAudioIn`) and nothing else; it changes nothing on the speaker.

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
    /// No TV input, or no height speakers: this speaker does not play Atmos.
    NoAtmos,
    /// The TV is sending Atmos, the best the speaker plays.
    Best,
    /// Nothing is coming in from the TV, so there is no lesser format to explain.
    Quiet,
    Why(Why),
}

/// A speaker plays Atmos when it has a TV input and height speakers (the up-firing drivers).
pub fn plays_atmos(st: &State) -> bool {
    st.caps.tv && st.caps.height
}

/// The kinds of lesser format that have their own explanation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lesser {
    Stereo,
    MultiPcm,
    Dolby,
    Dts,
    Other,
}

fn lesser(format: AudioFormat) -> Option<Lesser> {
    Some(match (format.family(), format.code()) {
        (Family::Atmos | Family::Silent, _) => return None,
        (Family::Pcm, 84934658) => Lesser::MultiPcm,
        (Family::Pcm, _) => Lesser::Stereo,
        (Family::Dolby, 84934721) => Lesser::Dts,
        (Family::Dolby, _) => Lesser::Dolby,
        (Family::Other, _) => Lesser::Other,
    })
}

/// Explain the format, or say why there is nothing to explain.
pub fn explain(st: &State) -> Outcome {
    if !plays_atmos(st) {
        return Outcome::NoAtmos;
    }
    let family = st.format.family();
    let Some(kind) = lesser(st.format) else {
        return if family == Family::Atmos { Outcome::Best } else { Outcome::Quiet };
    };
    let (summary, tv) = match kind {
        Lesser::Stereo => (msg!("atmos-why-stereo"), msg!("atmos-fix-stereo-tv")),
        Lesser::MultiPcm => (msg!("atmos-why-multi-pcm"), msg!("atmos-fix-multi-pcm-tv")),
        Lesser::Dolby => (msg!("atmos-why-dolby"), msg!("atmos-fix-dolby-tv")),
        Lesser::Dts => (msg!("atmos-why-dts"), msg!("atmos-fix-dts-tv")),
        Lesser::Other => (msg!("atmos-why-other"), msg!("atmos-fix-other-tv")),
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

/// Only when there is something to say: a speaker that plays Atmos, and a lesser format coming in.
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
        Outcome::Best => vec![msg!("atmos-why-best")],
        Outcome::Quiet => vec![msg!("atmos-why-quiet")],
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
        let kinds = [(2, "stereo"), (33554434, "stereo"), (84934658, "multi"), (7, "dolby"), (18, "dolby"), (84934714, "dolby"), (84934716, "dolby"), (118489146, "dolby"), (84934721, "dts"), (999, "other")];
        let mut summaries = std::collections::BTreeSet::new();
        for (code, _) in kinds {
            let w = why_for(code);
            assert!(w.summary.ends_with('.') && w.summary.len() < 140, "{code}: {}", w.summary);
            assert!((3..=4).contains(&w.causes.len()), "{code}");
            summaries.insert(w.summary);
        }
        assert_eq!(summaries.len(), 5, "stereo, multichannel PCM, Dolby, DTS and anything else each read differently");
    }

    #[test]
    fn the_four_usual_causes_are_named() {
        let all = why_for(33554434).causes.join(" ");
        for want in ["TV", "eARC", "app", "Atmos"] {
            assert!(all.contains(want), "{want}: {all}");
        }
        // DTS is the content's choice, so the cable is left out
        assert!(!why_for(84934721).causes.join(" ").contains("eARC"));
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
    fn nothing_on_a_speaker_that_does_not_play_atmos() {
        for caps in [
            Capabilities { sub: true, surrounds: true, height: false, tv: true, line_in: true },
            Capabilities { sub: true, surrounds: true, height: true, tv: false, line_in: true },
        ] {
            let mut st = read(33554434);
            st.caps = caps;
            assert_eq!(explain(&st), Outcome::NoAtmos);
            assert!(why(&st).is_none());
        }
        let plain = FakeSpeaker::new().without_height();
        plain.edit(|s| s.format = AudioFormat(2));
        assert!(why(&plain.read().unwrap()).is_none());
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
        for code in [2, 84934658, 7, 84934721, 999] {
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
        });
    }
}
