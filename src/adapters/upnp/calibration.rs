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
use super::xml::{escape, tag};
use crate::app::ports::{About, RoomTuning, Speaker};
use crate::domain::tuning::{calibration_fields, Tuning};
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

    fn calibration_status(&self) -> R<Vec<(String, String)>> {
        let reply = soap(&Speaker::player(self).address, RENDER, "GetRoomCalibrationStatus", "<InstanceID>0</InstanceID>")?;
        Ok(calibration_fields(&reply))
    }
}

/// The arguments of SetRoomCalibrationX for a saved tuning, exactly as saved.
/// Refuses a tuning that is missing any of the three values.
pub fn restore_args(saved: &Tuning) -> R<String> {
    let Some((id, coefficients, mode)) = saved.restore_values() else {
        return Err("this saved tuning doesn't have all three values (ID, coefficients and mode), so nothing is sent".into());
    };
    Ok(format!(
        "<InstanceID>0</InstanceID><CalibrationID>{}</CalibrationID><Coefficients>{}</Coefficients><CalibrationMode>{}</CalibrationMode>",
        escape(id),
        escape(coefficients),
        escape(mode)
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

    #[test]
    fn the_request_holds_the_saved_values_escaped_once() {
        let t = Tuning {
            event: vec![
                ("RoomCalibrationID".into(), "id<&>".into()),
                ("RoomCalibrationCoefficients".into(), "a \"b\" 'c' &lt;".into()),
                ("RoomCalibrationCalibrationMode".into(), "MADE_UP".into()),
            ],
            ..Tuning::default()
        };
        let args = restore_args(&t).unwrap();
        assert_eq!(
            args,
            "<InstanceID>0</InstanceID><CalibrationID>id&lt;&amp;&gt;</CalibrationID><Coefficients>a &quot;b&quot; &apos;c&apos; &amp;lt;</Coefficients><CalibrationMode>MADE_UP</CalibrationMode>"
        );
    }

    #[test]
    fn nothing_is_built_from_a_tuning_with_a_missing_value() {
        let t = Tuning { event: vec![("RoomCalibrationID".into(), "x".into())], ..Tuning::default() };
        assert!(restore_args(&t).err().unwrap().to_string().contains("nothing is sent"));
        assert!(restore_args(&Tuning::default()).is_err());
    }
}
