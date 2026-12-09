//! Which speakers play Dolby Atmos. A speaker that answers a height level has up-firing drivers. A bar
//! like the Beam (Gen 2) plays Atmos without them, so the model name counts too.

use super::state::State;

/// Does this speaker play Atmos from the TV?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plays {
    Yes,
    No,
    /// The speaker has no TV input, so there is no TV to get Atmos from.
    NoTvInput,
    /// No height answer and a model we don't know (or the model could not be read).
    Unknown,
}

/// Models that play Atmos. The name is matched whole, so "Sonos Arc" does not match "Sonos Arc SL".
const ATMOS: &[&str] = &["arc", "arc sl", "arc ultra", "beam (gen 2)", "era 300"];

/// Models known not to: the soundbars without Atmos.
const NO_ATMOS: &[&str] = &["ray", "playbar", "playbase", "beam (gen 1)"];

/// The model name without the brand: "Sonos Arc Ultra" is "arc ultra".
fn short(model: &str) -> String {
    let m = model.trim().to_lowercase();
    m.strip_prefix("sonos ").unwrap_or(&m).trim().to_string()
}

/// The model as the description gives it: the name and the model number. Both Beams are called "Sonos Beam",
/// so the number tells them apart: S14 is the first generation, S31 the second. A Beam with another number,
/// or none, stays a plain "Sonos Beam", which we don't know the generation of.
pub fn model_from_description(name: &str, number: Option<&str>) -> String {
    let name = name.trim();
    if short(name) != "beam" {
        return name.to_string();
    }
    match number.map(|n| n.trim().to_uppercase()).as_deref() {
        Some("S14") => "Sonos Beam (Gen 1)".to_string(),
        Some("S31") => "Sonos Beam (Gen 2)".to_string(),
        _ => name.to_string(),
    }
}

/// What the model name says: Some(true) plays Atmos, Some(false) does not, None when we don't know the model.
/// A plain "Beam" is either generation, so it stays None.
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
        return Plays::NoTvInput;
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
        State { caps: Capabilities { sub: false, surrounds: false, height, tv, line_in: false, fixed_volume: false }, model: model.into(), ..Default::default() }
    }

    #[test]
    fn the_known_atmos_models_play_atmos() {
        for m in ["Sonos Arc", "Sonos Arc SL", "Sonos Arc Ultra", "Sonos Beam (Gen 2)", "Sonos Era 300", "sonos arc ultra", " Sonos Arc "] {
            assert_eq!(model_plays(m), Some(true), "{m}");
        }
    }

    #[test]
    fn the_known_bars_without_atmos_do_not() {
        for m in ["Sonos Ray", "Sonos Playbar", "Sonos Playbase", "Sonos Beam (Gen 1)"] {
            assert_eq!(model_plays(m), Some(false), "{m}");
        }
    }

    #[test]
    fn an_unknown_or_missing_model_is_not_guessed() {
        for m in ["", "  ", "Sonos Beam", "Sonos Future 9", "Sonos Arc Ultra Max", "Sonos Era 100", "Arcade"] {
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
        assert_eq!(plays(&st(true, false, "Sonos Arc")), Plays::NoTvInput, "no TV input, no Atmos from a TV");
        assert_eq!(plays(&st(false, false, "")), Plays::NoTvInput);
        assert_eq!(plays(&st(false, false, "Sonos Era 300")), Plays::NoTvInput);
        assert_eq!(plays(&st(false, true, "Sonos Beam")), Plays::Unknown, "a Beam of an unknown generation");
        assert_eq!(plays(&st(false, true, "Sonos Beam (Gen 1)")), Plays::No);
    }

    #[test]
    fn the_two_beams_are_told_apart_by_their_model_number() {
        assert_eq!(model_from_description("Sonos Beam", Some("S14")), "Sonos Beam (Gen 1)");
        assert_eq!(model_from_description("Sonos Beam", Some("S31")), "Sonos Beam (Gen 2)");
        assert_eq!(model_from_description(" Sonos Beam ", Some(" s31 ")), "Sonos Beam (Gen 2)");
        // no number, or one we don't know: the generation is not guessed
        assert_eq!(model_from_description("Sonos Beam", None), "Sonos Beam");
        assert_eq!(model_from_description("Sonos Beam", Some("")), "Sonos Beam");
        assert_eq!(model_from_description("Sonos Beam", Some("S99")), "Sonos Beam");
        // other models keep their name, whatever the number
        assert_eq!(model_from_description("Sonos Arc", Some("S31")), "Sonos Arc");
        assert_eq!(model_from_description("", None), "");
        assert_eq!(model_plays(&model_from_description("Sonos Beam", Some("S31"))), Some(true));
        assert_eq!(model_plays(&model_from_description("Sonos Beam", Some("S14"))), Some(false));
        assert_eq!(model_plays(&model_from_description("Sonos Beam", None)), None);
    }
}
