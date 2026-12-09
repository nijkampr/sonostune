//! The speaker answered, but its UPnP switch is off. The Sonos app has a switch for it (Account, Privacy &
//! Security, UPnP). With it off the speaker still shows up in a search and still describes itself, but
//! it answers every control call and every request for live updates with HTTP 403 and nothing else.
//! So "found, and a control call said 403" means the switch is off.

/// What to tell someone. The first sentence is the problem, the rest is what to do.
pub fn text() -> String {
    crate::i18n::msg!("upnp-off")
}

/// The speaker said 403 to a control call or a request for live updates.
#[derive(Debug)]
pub struct UpnpOff;

impl std::fmt::Display for UpnpOff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&text())
    }
}

impl std::error::Error for UpnpOff {}

/// Is this error the UPnP switch being off?
pub fn is_off(e: &(dyn std::error::Error + 'static)) -> bool {
    e.downcast_ref::<UpnpOff>().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_says_what_is_wrong_where_to_go_and_what_sonos_advises() {
        for want in ["UPnP setting", "lets other apps", "Sonos app", "Privacy & Security", "Sonos advises", "troubleshooting page", "docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off", "found"] {
            assert!(text().contains(want), "{want}");
        }
        assert!(!text().contains(['\u{2014}', '\u{2013}']), "no em or en dashes");
        assert!(!text().to_lowercase().contains("no speaker found"));
    }

    #[test]
    fn it_is_found_through_a_box() {
        let e: Box<dyn std::error::Error + Send + Sync> = Box::new(UpnpOff);
        assert!(is_off(&*e));
        let other: Box<dyn std::error::Error + Send + Sync> = "boom".into();
        assert!(!is_off(&*other));
    }
}
