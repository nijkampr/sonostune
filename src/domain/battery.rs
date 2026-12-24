//! The battery of a portable speaker (a Sonos Move or Roam): how full it is and whether it charges.
//!
//! Where it comes from: the speaker's own page `/status/batterystatus`, which SoCo (`get_battery_info`) and Home
//! Assistant's Sonos integration both read. Its `LocalBatteryStatus` block lists `Health`, `Level`, `Temperature` and
//! `PowerSource`. A speaker without a battery answers the page with an empty `ZPSupportInfo`, which means "no battery",
//! and is not the same as an answer we cannot read. Only `Level` and `PowerSource` are read here; the rest is dropped.

/// Below this, a battery that is not charging is worth a word in `check`.
pub const LOW_BELOW: u8 = 20;

/// Where the speaker gets its power from right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// Running on the battery: not charging.
    OnBattery,
    /// On its charging base or a USB cable.
    Charging,
    /// The speaker named a power source we don't know.
    Unknown,
}

impl Power {
    /// A fixed key a message picks its sentence by. Never shown.
    pub fn key(self) -> &'static str {
        match self {
            Power::OnBattery => "on-battery",
            Power::Charging => "charging",
            Power::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub power: Power,
}

impl Battery {
    /// Low and known not to be charging. A power source we don't know is not called "not charging".
    pub fn is_low(&self) -> bool {
        self.percent < LOW_BELOW && self.power == Power::OnBattery
    }

    /// The battery as a person reads it: "80 percent, charging".
    pub fn words(&self) -> String {
        let percent = i64::from(self.percent);
        crate::i18n::msg!("battery-level", percent = percent, power = self.power.key())
    }
}

/// What was found out about a speaker's battery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reading {
    /// This speaker has no battery (or was not asked, because its model has none). Nothing is shown.
    #[default]
    Absent,
    /// It may have a battery but the answer could not be read this time. Said as "not known", never as a fault.
    Unreadable,
    Level(Battery),
}

impl Reading {
    pub fn battery(self) -> Option<Battery> {
        match self {
            Reading::Level(b) => Some(b),
            _ => None,
        }
    }

    /// The line for `status` and the window: None for a speaker without a battery.
    pub fn words(self) -> Option<String> {
        match self {
            Reading::Absent => None,
            Reading::Unreadable => Some(crate::i18n::msg!("battery-unknown")),
            Reading::Level(b) => Some(b.words()),
        }
    }
}

/// Can a speaker of this model have a battery? Only these are asked for it, so a home without them costs no extra
/// call. Matched on whole words of the model name ("Sonos Move 2", "Sonos Roam SL"); an empty or odd name is no.
pub fn model_may_have_battery(model: &str) -> bool {
    model.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case("move") || w.eq_ignore_ascii_case("roam"))
}

/// Read the answer of `/status/batterystatus`. Strict: a level that is not a whole number from 0 to 100 makes the whole
/// answer unreadable, and a power source we don't know is `Power::Unknown`. Nothing but `Level` and `PowerSource` is kept.
pub fn parse_status(body: &str) -> Reading {
    let Some(root) = body.find("<ZPSupportInfo") else { return Reading::Unreadable };
    let rest = &body[root..];
    let Some(start) = rest.find("<LocalBatteryStatus") else {
        // only an empty answer (`<ZPSupportInfo></ZPSupportInfo>`, or `<ZPSupportInfo/>`) means no battery; a page with other blocks is unreadable
        let empty = rest.starts_with("<ZPSupportInfo/>")
            || rest.starts_with("<ZPSupportInfo />")
            || rest["<ZPSupportInfo".len()..].strip_prefix('>').and_then(|inner| inner.trim_start().strip_prefix("</ZPSupportInfo>")).is_some();
        return if empty { Reading::Absent } else { Reading::Unreadable };
    };
    let Some(end) = rest[start..].find("</LocalBatteryStatus>") else { return Reading::Unreadable };
    let block = &rest[start..start + end];
    let (mut level, mut power) = (None, None);
    let mut at = 0;
    while let Some(i) = block[at..].find("<Data ") {
        let tag_start = at + i;
        let Some(open_end) = block[tag_start..].find('>') else { break };
        let head = &block[tag_start..tag_start + open_end];
        let value_from = tag_start + open_end + 1;
        let Some(close) = block[value_from..].find("</Data>") else { break };
        let value = block[value_from..value_from + close].trim();
        if head.contains("name=\"Level\"") {
            level = Some(value);
        } else if head.contains("name=\"PowerSource\"") {
            power = Some(value);
        }
        at = value_from + close + "</Data>".len();
    }
    let Some(level) = level.filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit())).and_then(|v| v.parse::<u8>().ok()).filter(|n| *n <= 100) else {
        return Reading::Unreadable;
    };
    let power = match power {
        Some("BATTERY") => Power::OnBattery,
        Some("SONOS_CHARGING_RING") | Some("USB_POWER") => Power::Charging,
        _ => Power::Unknown,
    };
    Reading::Level(Battery { percent: level, power })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(level: &str, power: &str) -> String {
        format!("<?xml version=\"1.0\" ?>\n<?xml-stylesheet type=\"text/xsl\" href=\"/xml/review.xsl\"?><ZPSupportInfo><LocalBatteryStatus>\n<Data name=\"Health\">GREEN</Data>\n<Data name=\"Level\">{level}</Data>\n<Data name=\"Temperature\">NORMAL</Data>\n<Data name=\"PowerSource\">{power}</Data>\n</LocalBatteryStatus></ZPSupportInfo>")
    }

    fn level(percent: u8, power: Power) -> Reading {
        Reading::Level(Battery { percent, power })
    }

    #[test]
    fn the_page_of_a_move_on_its_charging_base_reads() {
        assert_eq!(parse_status(&page("100", "SONOS_CHARGING_RING")), level(100, Power::Charging));
    }

    #[test]
    fn on_the_battery_and_on_usb_read() {
        assert_eq!(parse_status(&page("37", "BATTERY")), level(37, Power::OnBattery));
        assert_eq!(parse_status(&page("5", "USB_POWER")), level(5, Power::Charging));
        assert_eq!(parse_status(&page("0", "BATTERY")), level(0, Power::OnBattery));
    }

    #[test]
    fn an_empty_answer_means_no_battery_and_is_not_unreadable() {
        let empty = "<?xml version=\"1.0\" ?>\n<?xml-stylesheet type=\"text/xsl\" href=\"/xml/review.xsl\"?><ZPSupportInfo></ZPSupportInfo>";
        assert_eq!(parse_status(empty), Reading::Absent);
        assert_eq!(parse_status("<ZPSupportInfo/>"), Reading::Absent);
        assert_eq!(parse_status("<ZPSupportInfo>\n</ZPSupportInfo>\n"), Reading::Absent);
    }

    #[test]
    fn a_page_with_other_blocks_but_no_battery_block_is_unreadable() {
        for body in ["<ZPSupportInfo><Other><Data name=\"x\">1</Data></Other></ZPSupportInfo>", "<ZPSupportInfo>text</ZPSupportInfo>", "<ZPSupportInfo><LocalBattery></LocalBattery></ZPSupportInfo>", "<ZPSupportInfo attr=\"1\"><A/></ZPSupportInfo>"] {
            assert_eq!(parse_status(body), Reading::Unreadable, "{body}");
        }
    }

    #[test]
    fn something_that_is_not_the_page_is_unreadable() {
        for body in ["", "   ", "<html><body>Not found</body></html>", "garbage", "<ZPSupportInfo><LocalBatteryStatus><Data name=\"Level\">50", "<ZPSupportInfo><LocalBatteryStatus></LocalBatteryStatus></ZPSupportInfo>"] {
            assert_eq!(parse_status(body), Reading::Unreadable, "{body:?}");
        }
    }

    #[test]
    fn a_level_that_is_not_a_whole_number_from_0_to_100_is_unreadable() {
        for l in ["101", "255", "256", "1000", "-1", "-0", "+5", "5.5", "", " ", "ten", "50%", "0x10", "99999999999999999999"] {
            assert_eq!(parse_status(&page(l, "BATTERY")), Reading::Unreadable, "level {l:?}");
        }
        assert_eq!(parse_status(&page(" 42 ", "BATTERY")), level(42, Power::OnBattery), "spaces around are fine");
    }

    #[test]
    fn a_page_without_a_level_is_unreadable() {
        let body = "<ZPSupportInfo><LocalBatteryStatus><Data name=\"PowerSource\">BATTERY</Data></LocalBatteryStatus></ZPSupportInfo>";
        assert_eq!(parse_status(body), Reading::Unreadable);
    }

    #[test]
    fn a_power_source_we_do_not_know_keeps_the_level_and_says_nothing_about_charging() {
        for p in ["WIRELESS_PAD", "", "battery", "SOLAR"] {
            assert_eq!(parse_status(&page("60", p)), level(60, Power::Unknown), "{p:?}");
        }
        let no_source = "<ZPSupportInfo><LocalBatteryStatus><Data name=\"Level\">60</Data></LocalBatteryStatus></ZPSupportInfo>";
        assert_eq!(parse_status(no_source), level(60, Power::Unknown));
    }

    #[test]
    fn only_the_level_and_the_power_source_are_read() {
        // a Health or Temperature of any kind changes nothing, and other fields never show up
        let body = page("70", "BATTERY").replace("GREEN", "RED").replace("NORMAL", "<script>x</script>");
        assert_eq!(parse_status(&body), level(70, Power::OnBattery));
    }

    #[test]
    fn low_means_under_the_limit_and_known_not_to_charge() {
        assert!(Battery { percent: 19, power: Power::OnBattery }.is_low());
        assert!(!Battery { percent: 20, power: Power::OnBattery }.is_low());
        assert!(!Battery { percent: 5, power: Power::Charging }.is_low());
        assert!(!Battery { percent: 5, power: Power::Unknown }.is_low(), "an unknown power source is not called not charging");
        assert!(Battery { percent: 0, power: Power::OnBattery }.is_low());
    }

    #[test]
    fn only_a_move_or_a_roam_may_have_a_battery() {
        for m in ["Sonos Move", "Sonos Move 2", "Sonos Roam", "Sonos Roam 2", "Sonos Roam SL", "sonos roam", "Move"] {
            assert!(model_may_have_battery(m), "{m}");
        }
        for m in ["", "Sonos Arc Ultra", "Sonos Beam (Gen 2)", "Sonos Era 100", "Sonos Remove", "Sonos Roaming", "Sonos Amp", "Sonos Five"] {
            assert!(!model_may_have_battery(m), "{m}");
        }
    }

    #[test]
    fn words_say_the_level_and_whether_it_charges() {
        assert_eq!(Battery { percent: 80, power: Power::Charging }.words(), "80 percent, charging");
        assert_eq!(Battery { percent: 80, power: Power::OnBattery }.words(), "80 percent, not charging");
        assert_eq!(Battery { percent: 80, power: Power::Unknown }.words(), "80 percent");
        assert_eq!(Reading::Absent.words(), None);
        assert!(Reading::Unreadable.words().unwrap().contains("not known"));
    }
}
