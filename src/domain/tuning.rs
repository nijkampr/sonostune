//! The room tuning a speaker reports (what Trueplay made), kept exactly as
//! the speaker gave it. Nothing here is interpreted: we don't know the format
//! of the coefficients, so every value is a string and stays one.
//!
//! The speaker reports it in a notice about the volume and sound settings
//! (RenderingControl "LastChange", an XML document escaped inside another).
//! The little readers below are our own, so a value is unescaped exactly as
//! many times as the speaker escaped it.

/// What one run of `sonostune tuning save` keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tuning {
    /// Seconds since 1970 (UTC) when it was saved.
    pub saved_unix: u64,
    pub room: String,
    pub model: String,
    pub software: String,
    /// Every `RoomCalibration*` value in the speaker's notice, in order.
    pub event: Vec<(String, String)>,
    /// The same, from asking the speaker (GetRoomCalibrationStatus).
    pub status: Vec<(String, String)>,
    /// The notice's own document (unescaped once), to find out what we missed.
    pub raw: String,
}

/// The format version of a saved file.
const FORMAT: &str = "1";

impl Tuning {
    /// Read a notice from the speaker (the body of its NOTIFY).
    pub fn from_notice(body: &str) -> Tuning {
        let raw = between(body, "LastChange").map(|s| unescape(&s)).unwrap_or_default();
        let event = calibration_fields(if raw.is_empty() { body } else { &raw });
        Tuning { event, raw, ..Tuning::default() }
    }

    fn first<'a>(&'a self, name: &str) -> Option<&'a str> {
        self.event.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn id(&self) -> Option<&str> {
        self.first("RoomCalibrationID")
    }

    pub fn coefficients(&self) -> Option<&str> {
        self.first("RoomCalibrationCoefficients")
    }

    pub fn mode(&self) -> Option<&str> {
        self.first("RoomCalibrationCalibrationMode")
    }

    /// The three values a restore sends back, when all are there.
    pub fn restore_values(&self) -> Option<(&str, &str, &str)> {
        Some((self.id()?, self.coefficients()?, self.mode()?))
    }

    /// One line for the screen after a save.
    pub fn summary(&self) -> String {
        let id = if self.id().is_some() { "yes" } else { "no" };
        let coefficients = self.coefficients().map_or("none".to_string(), |c| format!("{} characters", c.chars().count()));
        let mode = self.mode().map_or("none".to_string(), clean);
        format!("Calibration ID: {id}. Coefficients: {coefficients}. Mode: {mode}.")
    }

    /// The file's text: one `key=value` per line, values kept as they are
    /// (a backslash, a new line and a carriage return are written as \\, \n and \r).
    pub fn to_text(&self) -> String {
        let mut s = String::from("# sonostune room tuning: a saved copy of what the speaker reported. Saving it changed nothing on the speaker.\n");
        let mut put = |k: &str, v: &str| {
            s.push_str(k);
            s.push('=');
            s.push_str(&escape_line(v));
            s.push('\n');
        };
        put("format", FORMAT);
        put("saved", &iso(self.saved_unix));
        put("saved_unix", &self.saved_unix.to_string());
        put("room", &self.room);
        put("model", &self.model);
        put("software", &self.software);
        for (k, v) in &self.event {
            put(&format!("event.{k}"), v);
        }
        for (k, v) in &self.status {
            put(&format!("status.{k}"), v);
        }
        put("raw", &self.raw);
        s
    }

    /// Read a file written by `to_text`.
    pub fn from_text(text: &str) -> Result<Tuning, String> {
        let mut t = Tuning::default();
        let mut format = None;
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return Err(format!("a line without an \"=\" in it: {}.", clean(line)));
            };
            let v = unescape_line(v);
            match k {
                "format" => format = Some(v),
                "saved_unix" => t.saved_unix = v.parse().map_err(|_| format!("the saved time is not a number: {}.", clean(&v)))?,
                "room" => t.room = v,
                "model" => t.model = v,
                "software" => t.software = v,
                "raw" => t.raw = v,
                _ => {
                    if let Some(name) = k.strip_prefix("event.") {
                        t.event.push((name.to_string(), v));
                    } else if let Some(name) = k.strip_prefix("status.") {
                        t.status.push((name.to_string(), v));
                    }
                }
            }
        }
        match format.as_deref() {
            Some(FORMAT) => Ok(t),
            Some(other) => Err(format!("this file has format {}, and this sonostune reads format {FORMAT}. Update sonostune and try again.", clean(other))),
            None => Err("this doesn't look like a file from `sonostune tuning save` (no format line).".to_string()),
        }
    }

    /// The saved file for a person to read. Long values are cut: the file has them whole.
    pub fn describe(&self) -> String {
        let mut s = String::from("Saved room tuning\n");
        s += &format!("  saved      {}\n", iso(self.saved_unix));
        s += &format!("  room       {}\n", clean(&self.room));
        s += &format!("  model      {}\n", clean(&self.model));
        s += &format!("  software   {}\n", clean(&self.software));
        let mut group = |title: &str, list: &[(String, String)]| {
            if list.is_empty() {
                s += &format!("\n{title}: nothing\n");
                return;
            }
            s += &format!("\n{title}:\n");
            for (k, v) in list {
                s += &format!("  {k}  {}\n", preview(v));
            }
        };
        group("From the speaker's notice", &self.event);
        group("From asking the speaker", &self.status);
        s += "\n";
        s += &self.summary();
        s += "\nThe file holds every value in full.";
        s
    }
}

fn preview(v: &str) -> String {
    const SHOWN: usize = 60;
    let n = v.chars().count();
    let head: String = v.chars().take(SHOWN).collect();
    if n > SHOWN {
        format!("{}... ({n} characters)", clean(&head))
    } else {
        clean(&head)
    }
}

/// Safe to print: no control characters.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// Every element whose name starts with `RoomCalibration`, as (name, value): the
/// value of its `val` attribute (how a LastChange document writes it) or else its
/// text. Values are unescaped once. Anything else in the document is skipped.
pub fn calibration_fields(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = xml[from..].find("<RoomCalibration") {
        let start = from + i + 1;
        let rest = &xml[start..];
        let name_len = rest.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(rest.len());
        let Some(gt) = tag_end(rest) else { break };
        let head = &rest[name_len.min(gt)..gt];
        from = start + gt + 1;
        let name = &rest[..name_len];
        let value = match val_attribute(head) {
            Some(v) => Some(unescape(v)),
            None if head.trim_end().ends_with('/') => None,
            None => rest[gt + 1..].find(&format!("</{name}>")).map(|end| unescape(&rest[gt + 1..gt + 1 + end])),
        };
        if let Some(v) = value {
            out.push((name.to_string(), v));
        }
    }
    out
}

/// Where the tag that starts `s` ends: its ">" outside any quotes.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// The text of the `val="..."` attribute in the attributes of a tag.
fn val_attribute(head: &str) -> Option<&str> {
    let (i, _) = head.match_indices("val=\"").find(|(i, _)| head[..*i].ends_with(char::is_whitespace))?;
    let from = i + 5;
    let end = head[from..].find('"')?;
    Some(&head[from..from + end])
}

/// The text inside the first `<name>...</name>`, not yet unescaped.
fn between(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&format!("</{name}>"))? + a;
    Some(xml[a..b].to_string())
}

/// One level of XML escaping undone.
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn escape_line(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The date and time in UTC, as 20261207-182351 (for a file name).
pub fn stamp(unix: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// The date and time in UTC, as 2026-12-07T18:23:51Z.
pub fn iso(unix: u64) -> String {
    let (y, mo, d, h, mi, s) = civil(unix);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// (year, month, day, hour, minute, second) of a time since 1970, UTC.
fn civil(unix: u64) -> (i64, i64, i64, i64, i64, i64) {
    let days = (unix / 86_400) as i64;
    let rem = (unix % 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, rem / 3600, rem / 60 % 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn esc(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }

    /// MADE UP for these tests: a notice shaped like the speaker's, with invented values.
    fn made_up_notice(fields: &[(&str, &str)]) -> String {
        let mut doc = String::from("<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/RCS/\"><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/>");
        for (k, v) in fields {
            doc += &format!("<{k} val=\"{}\"/>", esc(v));
        }
        doc += "</InstanceID></Event>";
        format!("<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", esc(&doc))
    }

    const SAMPLE: [(&str, &str); 3] = [
        ("RoomCalibrationID", "MADE-UP-ID-0001"),
        ("RoomCalibrationCoefficients", "MADE_UP_COEFFICIENTS_1.0,-0.5,0.25;0.1,0.2"),
        ("RoomCalibrationCalibrationMode", "MADE_UP_MODE"),
    ];

    #[test]
    fn a_notice_gives_every_room_calibration_value_as_it_was() {
        let t = Tuning::from_notice(&made_up_notice(&SAMPLE));
        assert_eq!(t.id(), Some("MADE-UP-ID-0001"));
        assert_eq!(t.coefficients(), Some("MADE_UP_COEFFICIENTS_1.0,-0.5,0.25;0.1,0.2"));
        assert_eq!(t.mode(), Some("MADE_UP_MODE"));
        assert_eq!(t.event.len(), 3, "the volume is not ours to keep: {:?}", t.event);
        assert!(t.raw.starts_with("<Event "), "the document is kept: {}", t.raw);
    }

    #[test]
    fn other_room_calibration_elements_are_kept_in_order_and_other_elements_are_not() {
        let t = Tuning::from_notice(&made_up_notice(&[("RoomCalibrationEnabled", "1"), ("Mute", "0"), ("RoomCalibrationAvailable", "1"), ("RoomCalibrationSomethingNew", "x")]));
        let names: Vec<&str> = t.event.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["RoomCalibrationEnabled", "RoomCalibrationAvailable", "RoomCalibrationSomethingNew"]);
    }

    #[test]
    fn a_value_is_unescaped_as_many_times_as_the_speaker_escaped_it() {
        // the real text is: a&b <c> "d" 'e' and the literal characters &lt;
        let value = "a&b <c> \"d\" 'e' &lt; &amp;";
        let t = Tuning::from_notice(&made_up_notice(&[("RoomCalibrationCoefficients", value)]));
        assert_eq!(t.coefficients(), Some(value));
    }

    #[test]
    fn a_repeated_element_stays_repeated() {
        let t = Tuning::from_notice(&made_up_notice(&[("RoomCalibrationID", "one"), ("RoomCalibrationID", "two")]));
        assert_eq!(t.event.len(), 2);
        assert_eq!(t.id(), Some("one"));
    }

    #[test]
    fn the_values_of_a_status_reply_are_read_from_its_text() {
        let reply = "<s:Envelope><s:Body><u:GetRoomCalibrationStatusResponse xmlns:u=\"x\"><RoomCalibrationEnabled>1</RoomCalibrationEnabled><RoomCalibrationAvailable>0</RoomCalibrationAvailable><Other>z</Other></u:GetRoomCalibrationStatusResponse></s:Body></s:Envelope>";
        assert_eq!(calibration_fields(reply), [("RoomCalibrationEnabled".to_string(), "1".to_string()), ("RoomCalibrationAvailable".to_string(), "0".to_string())]);
    }

    #[test]
    fn a_notice_without_tuning_or_with_garbage_gives_nothing_and_does_not_panic() {
        assert!(Tuning::from_notice(&made_up_notice(&[])).event.is_empty());
        for junk in ["", "x", "<LastChange>", "<RoomCalibrationID", "<RoomCalibrationID val=\"", "<LastChange>&lt;RoomCalibrationID val=&quot;a</LastChange>", "<RoomCalibrationID/>"] {
            assert!(Tuning::from_notice(junk).event.is_empty(), "{junk}");
        }
    }

    #[test]
    fn a_greater_than_sign_inside_a_value_does_not_end_the_tag() {
        let doc = "<RoomCalibrationID val=\"a>b\"/>";
        assert_eq!(calibration_fields(doc), [("RoomCalibrationID".to_string(), "a>b".to_string())]);
    }

    fn saved() -> Tuning {
        let mut t = Tuning::from_notice(&made_up_notice(&SAMPLE));
        t.saved_unix = 1_000_000_000;
        t.room = "Living Room".into();
        t.model = "Made Up Bar".into();
        t.software = "99.9-12345".into();
        t.status = vec![("RoomCalibrationEnabled".into(), "1".into()), ("RoomCalibrationAvailable".into(), "1".into())];
        t
    }

    #[test]
    fn the_file_round_trips_even_with_awkward_text() {
        let mut t = saved();
        t.event.push(("RoomCalibrationCoefficients".into(), "a=b # c \\ d\nnext line\r\nend \\n literal  ".into()));
        t.room = "Kitchen = \"main\"".into();
        let back = Tuning::from_text(&t.to_text()).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn a_file_that_is_not_ours_is_refused_with_what_to_do() {
        assert!(Tuning::from_text("room=x\n").unwrap_err().contains("doesn't look like a file from"));
        assert!(Tuning::from_text("format=1\nnonsense\n").unwrap_err().contains("without an \"=\""));
        assert!(Tuning::from_text("format=7\n").unwrap_err().contains("Update sonostune"));
        assert!(Tuning::from_text("format=1\nsaved_unix=soon\n").unwrap_err().contains("not a number"));
        assert!(Tuning::from_text("").is_err());
    }

    #[test]
    fn times_are_in_utc() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_000_000_000), "2001-09-09T01:46:40Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso(1_796_640_806), "2026-12-07T10:53:26Z");
        assert_eq!(stamp(1_000_000_000), "20010909-014640");
    }

    #[test]
    fn the_summary_counts_characters_not_bytes() {
        let t = Tuning::from_notice(&made_up_notice(&[("RoomCalibrationID", "x"), ("RoomCalibrationCoefficients", "ééé"), ("RoomCalibrationCalibrationMode", "M")]));
        assert_eq!(t.summary(), "Calibration ID: yes. Coefficients: 3 characters. Mode: M.");
        assert_eq!(Tuning::default().summary(), "Calibration ID: no. Coefficients: none. Mode: none.");
    }

    #[test]
    fn a_restore_needs_all_three_values() {
        assert_eq!(saved().restore_values(), Some(("MADE-UP-ID-0001", "MADE_UP_COEFFICIENTS_1.0,-0.5,0.25;0.1,0.2", "MADE_UP_MODE")));
        for name in ["RoomCalibrationID", "RoomCalibrationCoefficients", "RoomCalibrationCalibrationMode"] {
            let mut t = saved();
            t.event.retain(|(k, _)| k != name);
            assert_eq!(t.restore_values(), None, "{name}");
        }
    }

    #[test]
    fn describe_cuts_long_values_and_prints_no_control_characters() {
        let mut t = saved();
        t.event[1].1 = format!("{}\x1b[2J", "A".repeat(500));
        t.room = "Den\x1b[2Jx".into();
        let text = t.describe();
        assert!(text.contains("... (504 characters)"), "{text}");
        assert!(!text.contains('\x1b') && text.contains("Den[2Jx"), "{text}");
        assert!(text.contains("2001-09-09T01:46:40Z") && text.contains("Made Up Bar") && text.contains("From asking the speaker"));
        assert!(Tuning::default().describe().contains("nothing"));
    }
}
