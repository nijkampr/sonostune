//! A room's tuning over UPnP: reading it (the status question, the model and
//! software version) and, for code and tests only, sending a saved one back.
//!
//! Nothing in the command line reaches the sending half. It is here so a save
//! can be proven to hold everything a restore needs, and so the day a restore
//! is wanted it exists and is tested. Until then a bad value could leave a
//! person with a room that sounds wrong and only the Sonos app to fix it.

use std::time::Duration;

use super::http::{get, soap, RENDER};
use super::speaker::UpnpSpeaker;
use super::xml::tag;
use crate::app::ports::{About, RoomTuning, Speaker};
use crate::domain::tuning::{calibration_action_names, calibration_fields, watch_fields, Field, Tuning};
use crate::i18n::msg;
use crate::R;

impl RoomTuning for UpnpSpeaker {
    fn player(&self) -> &crate::domain::Player {
        Speaker::player(self)
    }

    fn about(&self) -> R<About> {
        let body = get(&Speaker::player(self).address, "/xml/device_description.xml", Duration::from_millis(1500))?;
        let text = |name: &str| tag(&body, name).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let software = match (text("softwareVersion"), text("displayVersion")) {
            (Some(s), Some(d)) if s != d => format!("{s} ({d})"),
            (Some(s), _) | (None, Some(s)) => s,
            (None, None) => String::new(),
        };
        Ok(About { model: text("modelName").unwrap_or_default(), software })
    }

    fn calibration_status(&self) -> R<Vec<Field>> {
        let reply = soap(&Speaker::player(self).address, RENDER, "GetRoomCalibrationStatus", "<InstanceID>0</InstanceID>")?;
        Ok(calibration_fields(&reply).0)
    }

    fn watch_status(&self) -> R<Vec<Field>> {
        let reply = soap(&Speaker::player(self).address, RENDER, "GetRoomCalibrationStatus", "<InstanceID>0</InstanceID>")?;
        Ok(watch_fields(&reply).0)
    }

    /// A read (GET) of the description of the sound service; only the names of its calibration actions are kept.
    fn calibration_actions(&self) -> R<Vec<String>> {
        let body = get(&Speaker::player(self).address, "/xml/RenderingControl1.xml", Duration::from_millis(2500))?;
        Ok(calibration_action_names(&body))
    }
}

/// The arguments of SetRoomCalibrationX for a saved tuning, exactly as saved:
/// each value is the speaker's own text, still escaped, so nothing is changed
/// on the way. Refuses a tuning that is missing any of the three values.
pub fn restore_args(saved: &Tuning) -> R<String> {
    let Some((id, coefficients, mode)) = saved.restore_raw() else {
        return Err(msg!("calibration-incomplete").into());
    };
    Ok(format!(
        "<InstanceID>0</InstanceID><CalibrationID>{id}</CalibrationID><Coefficients>{coefficients}</Coefficients><CalibrationMode>{mode}</CalibrationMode>"
    ))
}

impl UpnpSpeaker {
    /// Send a saved tuning back to the speaker. Not reachable from the command
    /// line or the window; see the note at the top of this file.
    pub fn restore_room_calibration(&self, saved: &Tuning) -> R<()> {
        let args = restore_args(saved)?;
        soap(&Speaker::player(self).address, RENDER, "SetRoomCalibrationX", &args)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, raw: &str) -> Field {
        Field { name: name.into(), value: crate::domain::tuning::unescape(raw), raw: raw.into() }
    }

    #[test]
    fn the_request_holds_the_speakers_own_text_untouched() {
        let t = Tuning {
            event: vec![
                field("RoomCalibrationID", "id&lt;&amp;&gt;"),
                field("RoomCalibrationCoefficients", "a &quot;b&quot; &apos;c&apos; &amp;lt; line&#10;two &#x41;"),
                field("RoomCalibrationCalibrationMode", "MADE_UP"),
            ],
            ..Tuning::default()
        };
        assert_eq!(
            restore_args(&t).unwrap(),
            "<InstanceID>0</InstanceID><CalibrationID>id&lt;&amp;&gt;</CalibrationID><Coefficients>a &quot;b&quot; &apos;c&apos; &amp;lt; line&#10;two &#x41;</Coefficients><CalibrationMode>MADE_UP</CalibrationMode>"
        );
    }

    #[test]
    fn nothing_is_built_from_a_tuning_with_a_missing_value() {
        let t = Tuning { event: vec![field("RoomCalibrationID", "x")], ..Tuning::default() };
        assert!(restore_args(&t).err().unwrap().to_string().contains("nothing is sent"));
        assert!(restore_args(&Tuning::default()).is_err());
    }
}
