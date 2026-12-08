//! Which speakers play Dolby Atmos. A speaker that answers a height level has up-firing drivers. A bar
//! like the Beam (Gen 2) plays Atmos without them, so the model name counts too.

use super::state::State;

/// Does this speaker play Atmos from the TV?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plays {
    Yes,
    No,
    /// No height answer and a model we don't know (or the model could not be read).
    Unknown,
}

/// Models that play Atmos. The name is matched whole, so "Sonos Arc" does not match "Sonos Arc SL".
const ATMOS: &[&str] = &["arc", "arc sl", "arc ultra", "beam (gen 2)", "era 300"];

/// Models known not to: the soundbars without Atmos.
const NO_ATMOS: &[&str] = &["ray", "playbar", "playbase", "beam"];

/// The model name without the brand: "Sonos Arc Ultra" is "arc ultra".
fn short(model: &str) -> String {
    let m = model.trim().to_lowercase();
    m.strip_prefix("sonos ").unwrap_or(&m).trim().to_string()
}

/// What the model name says: Some(true) plays Atmos, Some(false) does not, None when we don't know the model.
/// A plain "Beam" is the first generation, which has no Atmos; the second is "Beam (Gen 2)".
pub fn model_plays(model: &str) -> Option<bool> {
    let m = short(model);
    if m.is_empty() {
        None
    } else if ATMOS.contains(&m.as_str()) {
        Some(true)
    } else if NO_ATMOS.contains(&m.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// A speaker needs a TV input to get Atmos from a TV. Height speakers settle it; otherwise the model does.
pub fn plays(st: &State) -> Plays {
    if !st.caps.tv {
        return Plays::No;
    }
    if st.caps.height {
        return Plays::Yes;
    }
    match model_plays(&st.model) {
        Some(true) => Plays::Yes,
        Some(false) => Plays::No,
        None => Plays::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Capabilities;

    fn st(height: bool, tv: bool, model: &str) -> State {
        State { caps: Capabilities { sub: false, surrounds: false, height, tv, line_in: false }, model: model.into(), ..Default::default() }
    }

    #[test]
    fn the_known_atmos_models_play_atmos() {
        for m in ["Sonos Arc", "Sonos Arc SL", "Sonos Arc Ultra", "Sonos Beam (Gen 2)", "Sonos Era 300", "sonos arc ultra", " Sonos Arc "] {
            assert_eq!(model_plays(m), Some(true), "{m}");
        }
    }

    #[test]
    fn the_known_bars_without_atmos_do_not() {
        for m in ["Sonos Ray", "Sonos Playbar", "Sonos Playbase", "Sonos Beam"] {
            assert_eq!(model_plays(m), Some(false), "{m}");
        }
    }

    #[test]
    fn an_unknown_or_missing_model_is_not_guessed() {
        for m in ["", "  ", "Sonos Future 9", "Sonos Arc Ultra Max", "Sonos Era 100", "Arcade"] {
            assert_eq!(model_plays(m), None, "{m:?}");
        }
    }

    #[test]
    fn a_height_answer_or_a_known_model_is_enough_and_a_tv_input_is_needed() {
        assert_eq!(plays(&st(true, true, "")), Plays::Yes);
        // a Beam (Gen 2) gives no height answer
        assert_eq!(plays(&st(false, true, "Sonos Beam (Gen 2)")), Plays::Yes);
        assert_eq!(plays(&st(false, true, "Sonos Ray")), Plays::No);
        assert_eq!(plays(&st(false, true, "")), Plays::Unknown);
        assert_eq!(plays(&st(false, true, "Sonos Future 9")), Plays::Unknown);
        assert_eq!(plays(&st(true, false, "Sonos Arc")), Plays::No, "no TV input, no Atmos from a TV");
        assert_eq!(plays(&st(false, false, "")), Plays::No);
    }
}
