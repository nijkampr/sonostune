//! The room tuning a speaker reports (what Trueplay made), kept exactly as
//! the speaker gave it. Nothing here is interpreted: we don't know the format
//! of the coefficients, so every value is a string and stays one.
//!
//! The speaker reports it in a notice about the volume and sound settings
//! (RenderingControl "LastChange", an XML document escaped inside another).
//! The little readers below are our own, so a value is unescaped exactly as
//! many times as the speaker escaped it.

use crate::i18n::msg;

/// One value the speaker reported. `value` is the text a person would read;
/// `raw` is the same text as the speaker wrote it (escaped, numeric
/// references and all), which is what goes back to the speaker in a restore,
/// so what comes back is exactly what was saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub value: String,
    pub raw: String,
}

/// What one run of `sonostune tuning save` keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tuning {
    /// Seconds since 1970 (UTC) when it was saved.
    pub saved_unix: u64,
    pub room: String,
    pub model: String,
    pub software: String,
    /// Every `RoomCalibration*` value in the speaker's notice, in order.
    pub event: Vec<Field>,
    /// The same, from asking the speaker (GetRoomCalibrationStatus).
    pub status: Vec<Field>,
    /// The names of the elements the notice held, with no values (a notice can carry more than tuning, and the
    /// rest is never written down), to find out what we missed.
    pub names: String,
}

/// The format version of a saved file.
const FORMAT: &str = "1";

impl Tuning {
    /// Read a notice from the speaker (the body of its NOTIFY), and the names
    /// of the `RoomCalibration*` elements in it that had no value we could read.
    pub fn from_notice(body: &str) -> (Tuning, Vec<String>) {
        let heard = hear(body);
        (Tuning { event: heard.fields, names: heard.names.join(", "), ..Tuning::default() }, heard.unreadable)
    }

    fn first(&self, name: &str) -> Option<&Field> {
        self.event.iter().find(|f| f.name == name)
    }

    pub fn id(&self) -> Option<&str> {
        self.first("RoomCalibrationID").map(|f| f.value.as_str())
    }

    pub fn coefficients(&self) -> Option<&str> {
        self.first("RoomCalibrationCoefficients").map(|f| f.value.as_str())
    }

    pub fn mode(&self) -> Option<&str> {
        self.first("RoomCalibrationCalibrationMode").map(|f| f.value.as_str())
    }

    /// The three values a restore sends back, as the speaker wrote them
    /// (still escaped, ready to go into the request), when all are there.
    pub fn restore_raw(&self) -> Option<(&str, &str, &str)> {
        Some((&self.first("RoomCalibrationID")?.raw, &self.first("RoomCalibrationCoefficients")?.raw, &self.first("RoomCalibrationCalibrationMode")?.raw))
    }

    /// Which of the three values a restore needs are missing, and which are there.
    pub fn restore_gaps(&self) -> (Vec<&'static str>, Vec<&'static str>) {
        let all = [("ID", self.id().is_some()), ("coefficients", self.coefficients().is_some()), ("mode", self.mode().is_some())];
        (all.iter().filter(|(_, has)| *has).map(|(n, _)| *n).collect(), all.iter().filter(|(_, has)| !*has).map(|(n, _)| *n).collect())
    }

    /// One line for the screen after a save. "none reported" means the speaker didn't send it.
    pub fn summary(&self) -> String {
        let none = || msg!("tuning-none-reported");
        let id = if self.id().is_some() { msg!("tuning-yes") } else { none() };
        let coefficients = self.coefficients().map_or_else(none, |c| msg!("tuning-characters", count = (c.chars().count() as i64)));
        let mode = self.mode().map_or_else(none, clean);
        msg!("tuning-summary", id = id, coefficients = coefficients, mode = mode)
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
        // each value is followed by its raw text, as the speaker wrote it
        for (kind, list) in [("event", &self.event), ("status", &self.status)] {
            for f in list {
                put(&format!("{kind}.{}", f.name), &f.value);
                put(&format!("raw.{kind}.{}", f.name), &f.raw);
            }
        }
        put("names", &self.names);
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
                return Err(msg!("tuning-line-no-equals", line = clean(line)));
            };
            let v = unescape_line(v);
            match k {
                "format" => format = Some(v),
                "saved_unix" => t.saved_unix = v.parse().map_err(|_| msg!("tuning-time-bad", value = clean(&v)))?,
                "room" => t.room = v,
                "model" => t.model = v,
                "software" => t.software = v,
                "names" => t.names = v,
                // files from an earlier version kept the whole notice here: it is not read, and not kept
                "raw" => {}
                _ => {
                    // without a raw line (not written by us) the raw text is the value, escaped
                    let field = |name: &str, v: String| Field { name: name.to_string(), raw: escape_xml(&v), value: v };
                    if let Some(name) = k.strip_prefix("event.") {
                        t.event.push(field(name, v));
                    } else if let Some(name) = k.strip_prefix("status.") {
                        t.status.push(field(name, v));
                    } else if let Some((list, name)) = k.strip_prefix("raw.event.").map(|n| (&mut t.event, n)).or_else(|| k.strip_prefix("raw.status.").map(|n| (&mut t.status, n))) {
                        match list.last_mut().filter(|f| f.name == name) {
                            Some(f) => f.raw = v,
                            None => return Err(msg!("tuning-raw-orphan", name = clean(name))),
                        }
                    }
                }
            }
        }
        match format.as_deref() {
            Some(FORMAT) => Ok(t),
            Some(other) => Err(msg!("tuning-format-other", found = clean(other), wanted = FORMAT)),
            None => Err(msg!("tuning-format-none", command = "`sonostune tuning save`")),
        }
    }

    /// The saved file for a person to read. Long values are cut: the file has them whole.
    pub fn describe(&self) -> String {
        let mut s = msg!("tuning-describe-title");
        s += "\n";
        s += &format!("  {}\n", msg!("tuning-label-saved", value = iso(self.saved_unix)));
        s += &format!("  {}\n", msg!("tuning-label-room", value = clean(&self.room)));
        s += &format!("  {}\n", msg!("tuning-label-model", value = clean(&self.model)));
        s += &format!("  {}\n", msg!("tuning-label-software", value = clean(&self.software)));
        let mut group = |title: &str, list: &[Field]| {
            if list.is_empty() {
                s += &format!("\n{}\n", msg!("tuning-group-nothing", title = title));
                return;
            }
            s += &format!("\n{}\n", msg!("tuning-group-head", title = title));
            for f in list {
                s += &format!("  {}  {}\n", f.name, preview(&f.value));
            }
        };
        group(&msg!("tuning-from-notice"), &self.event);
        group(&msg!("tuning-from-asking"), &self.status);
        s += "\n";
        s += &self.summary();
        s += &format!("\n{}", msg!("tuning-describe-footer"));
        s
    }
}

fn preview(v: &str) -> String {
    const SHOWN: usize = 60;
    let n = v.chars().count();
    let head: String = v.chars().take(SHOWN).collect();
    if n > SHOWN {
        msg!("tuning-cut", head = clean(&head), count = (n as i64))
    } else {
        clean(&head)
    }
}

/// Safe to print: no control characters.
fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// The longest name of a part that is kept, and the most names kept from one notice.
const MAX_NAME: usize = 40;
const MAX_NAMES: usize = 100;

/// Is this a name of a part of a notice that is safe to keep and show? Only letters, digits, "_", ":", "-" and ".",
/// starting with a letter, short, and with no long run of digits, so that an identifier or a token that came in
/// as a name is not kept as one.
pub fn is_safe_name(name: &str) -> bool {
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-'));
    let digits = name.split(|c: char| !c.is_ascii_digit()).map(str::len).max().unwrap_or(0);
    plain && !name.is_empty() && name.len() <= MAX_NAME && name.starts_with(|c: char| c.is_ascii_alphabetic()) && digits < 6
}

/// The names of the elements in a document, each once, in the order they first appear, with no values and no
/// attributes. Enough to see what a notice holds without keeping what it says. Only safe names (see `is_safe_name`).
fn element_names(xml: &str) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    for part in xml.split('<').skip(1) {
        let name = part.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-'))).next().unwrap_or("");
        if is_safe_name(name) && !seen.contains(&name) && seen.len() < MAX_NAMES {
            seen.push(name);
        }
    }
    seen.into_iter().map(str::to_string).collect()
}

/// What one notice holds that is worth keeping: its `RoomCalibration*` values (as sent), the names of those that had
/// no value we could read, and the names of every element it held. Nothing else of the notice is kept: its values
/// (an account token among them) are dropped here and never reach a file, the screen or an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub fields: Vec<Field>,
    pub unreadable: Vec<String>,
    pub names: Vec<String>,
}

/// Read a notice from the speaker (the body of its NOTIFY).
pub fn hear(body: &str) -> Heard {
    let doc = between(body, "LastChange").map(unescape).unwrap_or_default();
    let doc = if doc.is_empty() { body } else { &doc };
    let (fields, unreadable) = watch_fields(doc);
    Heard { fields, unreadable, names: element_names(doc) }
}

/// The names of the actions in a service description (its `<action><name>` elements) that hold "Calibration" or
/// "Sonar", each once. Names only, and only safe ones: nothing else of the description is read.
pub fn calibration_action_names(description: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in description.split("<action>").skip(1) {
        let Some(name) = between(part, "name") else { continue };
        let name = name.trim();
        if (name.contains("Calibration") || name.contains("Sonar")) && is_safe_name(name) && !out.iter().any(|n| n == name) && out.len() < 50 {
            out.push(name.to_string());
        }
    }
    out
}

/// Which part of a room a speaker is. The key is fixed (it goes in the file and is never translated); the name is
/// for a person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// The room's own speaker (the bar, or the one that leads a pair).
    Main,
    Sub,
    LeftRear,
    RightRear,
    Left,
    Right,
    /// A speaker bonded to the room whose channel we don't know, numbered from 1 in the order the layout lists them.
    Other(u8),
}

impl Role {
    pub fn key(&self) -> String {
        match self {
            Role::Main => "main".into(),
            Role::Sub => "sub".into(),
            Role::LeftRear => "left-rear".into(),
            Role::RightRear => "right-rear".into(),
            Role::Left => "left".into(),
            Role::Right => "right".into(),
            Role::Other(n) => format!("other-{n}"),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Role::Other(n) => msg!("tuning-role-other", number = i64::from(*n)),
            r => msg!("tuning-role", role = r.key()),
        }
    }

    /// The role a bonded speaker has from the channels the room layout gives it ("SW", "LR", "RR", "LF,LF", "RF,RF"),
    /// or None when it names none we know.
    pub fn of_channels(channels: &str) -> Option<Role> {
        let has = |c: &str| channels.split(',').any(|x| x.trim() == c);
        if has("SW") {
            Some(Role::Sub)
        } else if has("LR") {
            Some(Role::LeftRear)
        } else if has("RR") {
            Some(Role::RightRear)
        } else if has("LF") && has("RF") {
            Some(Role::Main)
        } else if has("LF") {
            Some(Role::Left)
        } else if has("RF") {
            Some(Role::Right)
        } else {
            None
        }
    }
}

/// The start of a watch file. The speakers are named by role only: no address, no unit id.
pub fn watch_header(started_unix: u64, room: &str, roles: &[String]) -> String {
    let mut s = String::from("# sonostune tuning watch: what the speakers reported while Trueplay ran. Watching changed nothing on the speakers.\n# Each entry is one thing that came in. A value is kept exactly as sent (raw). A value that came before is not written again: \"again\" says which entry holds it.\n");
    for (k, v) in [("watch_format", WATCH_FORMAT.to_string()), ("started", iso(started_unix)), ("started_unix", started_unix.to_string()), ("room", room.to_string()), ("speakers", roles.join(", "))] {
        s += &format!("{k}={}\n", escape_line(&v));
    }
    s
}

/// The format version of a watch file.
const WATCH_FORMAT: &str = "1";

/// One entry of a watch file: the lines for `entry`, said at `at_unix` by the speaker `speaker` (its role key). The
/// `lines` are key and value pairs; a value is written on one line.
pub fn watch_entry(entry: usize, at_unix: u64, speaker: &str, kind: &str, lines: &[(&str, &str)]) -> String {
    let mut s = format!("\nentry={entry}\nat={}\nat_unix={at_unix}\nspeaker={}\nkind={}\n", iso(at_unix), escape_line(speaker), escape_line(kind));
    for (k, v) in lines {
        s += &format!("{k}={}\n", escape_line(v));
    }
    s
}

/// Every element whose name starts with `RoomCalibration`, as fields: the
/// value of its `val` attribute (how a LastChange document writes it) or else
/// its text. Anything else in the document is skipped. The second list names
/// the elements that had no value we could read. One pass over the text.
pub fn calibration_fields(xml: &str) -> (Vec<Field>, Vec<String>) {
    fields_named(xml, &["<RoomCalibration"])
}

/// The values a tuning watch keeps as they are, by name. Two of them are the speaker's own word ("Sonar") for the
/// Trueplay flags. A list of names and not a prefix: any other name that starts with Sonar or RoomCalibration only has
/// its name and the length of its value kept.
pub const WATCHED_VALUES: [&str; 7] = ["RoomCalibrationID", "RoomCalibrationCoefficients", "RoomCalibrationCalibrationMode", "RoomCalibrationEnabled", "RoomCalibrationAvailable", "SonarEnabled", "SonarCalibrationAvailable"];

/// Is this one of the values a tuning watch keeps?
pub fn is_watched_value(name: &str) -> bool {
    WATCHED_VALUES.contains(&name)
}

/// Like `calibration_fields` for a tuning watch: also the elements that start with `Sonar`. Whether a value may be kept
/// is for `is_watched_value` to say: the caller keeps the others by name and length only.
pub fn watch_fields(xml: &str) -> (Vec<Field>, Vec<String>) {
    fields_named(xml, &["<RoomCalibration", "<Sonar"])
}

fn fields_named(xml: &str, starts: &[&str]) -> (Vec<Field>, Vec<String>) {
    let (mut out, mut skipped) = (Vec::new(), Vec::new());
    let mut from = 0;
    while let Some(i) = starts.iter().filter_map(|s| xml[from..].find(s)).min() {
        let start = from + i + 1;
        let rest = &xml[start..];
        let name_len = rest.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(rest.len());
        let name = &rest[..name_len];
        // a name that is not safe to keep or show is passed over, with what it holds
        if !is_safe_name(name) {
            from = start + name_len.max(1);
            continue;
        }
        let Some(gt) = tag_end(rest) else {
            skipped.push(name.to_string());
            break;
        };
        let head = &rest[name_len.min(gt)..gt];
        from = start + gt + 1;
        let raw = match val_attribute(head) {
            Some(v) => Some(v),
            None if head.trim_end().ends_with('/') => None,
            None => text_of(&rest[gt + 1..], name),
        };
        match raw {
            Some(raw) => out.push(Field { name: name.to_string(), value: unescape(raw), raw: raw.to_string() }),
            None => skipped.push(name.to_string()),
        }
    }
    (out, skipped)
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

/// The text of the `val="..."` (or `val='...'`) attribute in the attributes of a
/// tag. Attributes are read one by one, so `val=` inside another attribute's
/// value, or at the end of another name (`data-val`), is not it. Spaces
/// around the `=` are fine.
fn val_attribute(head: &str) -> Option<&str> {
    let mut rest = head;
    loop {
        rest = rest.trim_start();
        let name_end = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
        let name = &rest[..name_end];
        if name.is_empty() {
            return None;
        }
        rest = rest[name_end..].trim_start();
        // a name with no value (not XML): move on to the next
        let Some(after_eq) = rest.strip_prefix('=') else { continue };
        let after_eq = after_eq.trim_start();
        let quote = after_eq.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let inner = &after_eq[1..];
        let end = inner.find(quote)?;
        if name == "val" {
            return Some(&inner[..end]);
        }
        rest = &inner[end + 1..];
    }
}

/// The text of a plain element, up to its closing tag; None when something else comes first.
fn text_of<'a>(after: &'a str, name: &str) -> Option<&'a str> {
    let end = after.find('<')?;
    let closing = after[end..].strip_prefix("</")?.strip_prefix(name)?;
    closing.starts_with('>').then(|| &after[..end])
}

/// The text inside the first `<name>...</name>`, not yet unescaped.
fn between<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&format!("</{name}>"))? + a;
    Some(&xml[a..b])
}

/// One level of XML escaping undone: the five named references and numeric
/// ones (`&#10;`, `&#x41;`). Anything else stays as it is. One pass.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        // a reference is short: look for its ";" nearby only
        let reference = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(end, _)| &rest[1..end]);
        let decoded = reference.and_then(|r| match r {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "amp" => Some('&'),
            _ => {
                let digits = r.strip_prefix('#')?;
                let code = match digits.strip_prefix(['x', 'X']) {
                    Some(hex) if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) => u32::from_str_radix(hex, 16).ok()?,
                    Some(_) => return None,
                    None if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) => digits.parse().ok()?,
                    None => return None,
                };
                char::from_u32(code).filter(|c| *c != '\0')
            }
        });
        match (decoded, reference) {
            (Some(c), Some(r)) => {
                out.push(c);
                rest = &rest[r.len() + 2..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One level of XML escaping done.
pub fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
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
pub(crate) fn civil(unix: u64) -> (i64, i64, i64, i64, i64, i64) {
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
        escape_xml(s)
    }

    /// MADE UP for these tests: a notice shaped like the speaker's. Each value
    /// is the text as written inside the attribute (already escaped once).
    fn made_up_raw(fields: &[(&str, &str)]) -> String {
        let mut doc = String::from("<Event xmlns=\"urn:schemas-upnp-org:metadata-1-0/RCS/\"><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/>");
        for (k, v) in fields {
            doc += &format!("<{k} val=\"{v}\"/>");
        }
        doc += "</InstanceID></Event>";
        format!("<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", esc(&doc))
    }

    /// The same, from the real text of each value.
    fn made_up_notice(fields: &[(&str, &str)]) -> String {
        let escaped: Vec<(&str, String)> = fields.iter().map(|(k, v)| (*k, esc(v))).collect();
        let borrowed: Vec<(&str, &str)> = escaped.iter().map(|(k, v)| (*k, v.as_str())).collect();
        made_up_raw(&borrowed)
    }

    fn parse(body: &str) -> Tuning {
        Tuning::from_notice(body).0
    }

    fn f(name: &str, value: &str) -> Field {
        Field { name: name.into(), value: value.into(), raw: esc(value) }
    }

    const SAMPLE: [(&str, &str); 3] = [
        ("RoomCalibrationID", "MADE-UP-ID-0001"),
        ("RoomCalibrationCoefficients", "MADE_UP_COEFFICIENTS_1.0,-0.5,0.25;0.1,0.2"),
        ("RoomCalibrationCalibrationMode", "MADE_UP_MODE"),
    ];

    #[test]
    fn a_notice_gives_every_room_calibration_value_as_it_was() {
        let (t, skipped) = Tuning::from_notice(&made_up_notice(&SAMPLE));
        assert_eq!(t.id(), Some("MADE-UP-ID-0001"));
        assert_eq!(t.coefficients(), Some("MADE_UP_COEFFICIENTS_1.0,-0.5,0.25;0.1,0.2"));
        assert_eq!(t.mode(), Some("MADE_UP_MODE"));
        assert_eq!(t.event.len(), 3, "the volume is not ours to keep: {:?}", t.event);
        assert!(skipped.is_empty());
        assert!(t.names.starts_with("Event, InstanceID"), "what it held is kept: {}", t.names);
    }

    #[test]
    fn other_room_calibration_elements_are_kept_in_order_and_other_elements_are_not() {
        let t = parse(&made_up_notice(&[("RoomCalibrationEnabled", "1"), ("Mute", "0"), ("RoomCalibrationAvailable", "1"), ("RoomCalibrationSomethingNew", "x")]));
        let names: Vec<&str> = t.event.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["RoomCalibrationEnabled", "RoomCalibrationAvailable", "RoomCalibrationSomethingNew"]);
    }

    #[test]
    fn a_value_is_unescaped_as_many_times_as_the_speaker_escaped_it() {
        // the real text is: a&b <c> "d" 'e' and the literal characters &lt;
        let value = "a&b <c> \"d\" 'e' &lt; &amp;";
        let t = parse(&made_up_notice(&[("RoomCalibrationCoefficients", value)]));
        assert_eq!(t.coefficients(), Some(value));
        assert_eq!(t.event[0].raw, esc(value), "the raw text is what the speaker wrote");
    }

    #[test]
    fn numeric_references_are_read_and_the_raw_text_keeps_them() {
        let t = parse(&made_up_raw(&[("RoomCalibrationCoefficients", "a&#10;b&#x41;&#65;&#X42;c")]));
        assert_eq!(t.coefficients(), Some("a\nbAABc"));
        assert_eq!(t.event[0].raw, "a&#10;b&#x41;&#65;&#X42;c");
        assert_eq!(t.restore_raw(), None, "one value is not enough");
    }

    #[test]
    fn unescape_leaves_what_it_cannot_read_and_reads_once() {
        assert_eq!(unescape("&amp;lt;"), "&lt;", "once, not twice");
        assert_eq!(unescape("&amp;#65;"), "&#65;");
        for odd in ["&#0;", "&#xD800;", "&#;", "&#x;", "&#xZZ;", "&#99999999999;", "&unknown;", "&", "a & b", "&amp", "&#-5;", "&&amp;"] {
            let got = unescape(odd);
            assert!(got == odd || got == "&&", "{odd} -> {got}");
        }
        assert_eq!(unescape("&&amp;"), "&&");
        assert_eq!(unescape("é&lt;é"), "é<é");
    }

    #[test]
    fn single_quoted_values_are_read_too() {
        let doc = "<RoomCalibrationID val='a\"b'/><RoomCalibrationCalibrationMode  other='y' val = \"x\" val='m'/>";
        let (fields, skipped) = calibration_fields(doc);
        assert_eq!(fields.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), ["a\"b", "x"], "spaces around = are fine, the first val wins");
        assert!(skipped.is_empty(), "{skipped:?}");
    }

    #[test]
    fn val_is_only_read_as_an_attribute_name() {
        let pick = |head: &str| val_attribute(head).map(str::to_string);
        assert_eq!(pick(" other=\"val='x'\" val=\"y\"").as_deref(), Some("y"), "not inside another value");
        assert_eq!(pick(" data-val=\"z\"").as_deref(), None, "not the end of another name");
        assert_eq!(pick(" a=\"1\" b='2'  val   =   '3' ").as_deref(), Some("3"));
        assert_eq!(pick(" val").as_deref(), None);
        assert_eq!(pick(" val=bare").as_deref(), None);
        assert_eq!(pick("").as_deref(), None);
        assert_eq!(pick(" val=\"unfinished").as_deref(), None);
        assert_eq!(pick(" flag val=\"k\"").as_deref(), Some("k"));
    }

    #[test]
    fn an_element_with_no_readable_value_is_reported_by_name() {
        let doc = "<RoomCalibrationID/><RoomCalibrationCoefficients>1,2</RoomCalibrationCoefficients><RoomCalibrationCalibrationMode>no end <b/></RoomCalibrationCalibrationMode><RoomCalibrationFoo val=bare/>";
        let (fields, skipped) = calibration_fields(doc);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].name, "RoomCalibrationCoefficients");
        assert_eq!(skipped, ["RoomCalibrationID", "RoomCalibrationCalibrationMode", "RoomCalibrationFoo"]);
        assert_eq!(calibration_fields("<RoomCalibrationID val=\"x").1, ["RoomCalibrationID"]);
    }

    #[test]
    fn a_repeated_element_stays_repeated() {
        let t = parse(&made_up_notice(&[("RoomCalibrationID", "one"), ("RoomCalibrationID", "two")]));
        assert_eq!(t.event.len(), 2);
        assert_eq!(t.id(), Some("one"));
    }

    #[test]
    fn the_values_of_a_status_reply_are_read_from_its_text() {
        let reply = "<s:Envelope><s:Body><u:GetRoomCalibrationStatusResponse xmlns:u=\"x\"><RoomCalibrationEnabled>1</RoomCalibrationEnabled><RoomCalibrationAvailable>0</RoomCalibrationAvailable><Other>z</Other></u:GetRoomCalibrationStatusResponse></s:Body></s:Envelope>";
        assert_eq!(calibration_fields(reply).0, [f("RoomCalibrationEnabled", "1"), f("RoomCalibrationAvailable", "0")]);
    }

    #[test]
    fn a_notice_without_tuning_or_with_garbage_gives_nothing_and_does_not_panic() {
        assert!(parse(&made_up_notice(&[])).event.is_empty());
        for junk in ["", "x", "<LastChange>", "<RoomCalibrationID", "<RoomCalibrationID val=\"", "<LastChange>&lt;RoomCalibrationID val=&quot;a</LastChange>", "<RoomCalibrationID/>"] {
            assert!(parse(junk).event.is_empty(), "{junk}");
        }
    }

    #[test]
    fn a_greater_than_sign_inside_a_value_does_not_end_the_tag() {
        assert_eq!(calibration_fields("<RoomCalibrationID val=\"a>b\"/>").0, [Field { name: "RoomCalibrationID".into(), value: "a>b".into(), raw: "a>b".into() }]);
    }

    #[test]
    fn many_elements_are_read_in_one_pass() {
        // 20000 elements with no end tag would take minutes if each one searched to the end
        let doc = "<RoomCalibrationX>".repeat(20_000);
        let started = std::time::Instant::now();
        let (fields, skipped) = calibration_fields(&doc);
        assert!(fields.is_empty() && skipped.len() == 20_000);
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{:?}", started.elapsed());
        let many = "<RoomCalibrationID val=\"x\"/>".repeat(20_000);
        assert_eq!(calibration_fields(&many).0.len(), 20_000);
    }

    fn saved() -> Tuning {
        let mut t = parse(&made_up_notice(&SAMPLE));
        t.saved_unix = 1_000_000_000;
        t.room = "Living Room".into();
        t.model = "Made Up Bar".into();
        t.software = "99.9-12345".into();
        t.status = vec![f("RoomCalibrationEnabled", "1"), f("RoomCalibrationAvailable", "1")];
        t
    }

    #[test]
    fn the_file_round_trips_even_with_awkward_text_and_keeps_the_raw_text() {
        let mut t = saved();
        t.event.push(Field { name: "RoomCalibrationCoefficients".into(), value: "a=b # c \\ d\nnext line\r\nend \\n literal  ".into(), raw: "a=b # c \\ d&#10;next line&#13;&#10;end \\n literal  ".into() });
        t.room = "Kitchen = \"main\"".into();
        let back = Tuning::from_text(&t.to_text()).unwrap();
        assert_eq!(back, t);
        assert_eq!(back.event.last().unwrap().raw, "a=b # c \\ d&#10;next line&#13;&#10;end \\n literal  ");
    }

    #[test]
    fn a_file_without_raw_lines_uses_the_escaped_value() {
        let t = Tuning::from_text("format=1\nevent.RoomCalibrationID=a<b\n").unwrap();
        assert_eq!(t.event, [f("RoomCalibrationID", "a<b")]);
        assert_eq!(t.event[0].raw, "a&lt;b");
        assert!(Tuning::from_text("format=1\nraw.event.RoomCalibrationID=x\n").unwrap_err().contains("no value before"));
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
    fn the_summary_counts_characters_and_says_what_was_not_reported() {
        let t = parse(&made_up_notice(&[("RoomCalibrationID", "x"), ("RoomCalibrationCoefficients", "ééé"), ("RoomCalibrationCalibrationMode", "M")]));
        assert_eq!(t.summary(), "Calibration ID: yes. Coefficients: 3 characters. Mode: M.");
        assert_eq!(Tuning::default().summary(), "Calibration ID: none reported. Coefficients: none reported. Mode: none reported.");
    }

    #[test]
    fn only_the_names_of_a_notice_are_kept_never_the_rest_of_what_it_says() {
        // MADE UP: a notice with a value that must never reach a file
        let notice = "<e:propertyset><e:property><LastChange>&lt;Event&gt;&lt;InstanceID val=\"0\"&gt;&lt;Volume channel=\"Master\" val=\"33\"/&gt;&lt;AccountToken val=\"MADE-UP-SECRET-123\"/&gt;&lt;RoomCalibrationID val=\"MADE-UP-1\"/&gt;&lt;Volume channel=\"LF\" val=\"33\"/&gt;&lt;/InstanceID&gt;&lt;/Event&gt;</LastChange></e:property></e:propertyset>";
        let (t, _) = Tuning::from_notice(notice);
        assert_eq!(t.names, "Event, InstanceID, Volume, AccountToken, RoomCalibrationID", "each once, in order");
        let file = t.to_text();
        assert!(!file.contains("MADE-UP-SECRET-123") && !file.contains("channel"), "{file}");
        assert!(!format!("{t:?}").contains("MADE-UP-SECRET-123"), "not in debug output either");
        assert_eq!(t.id(), Some("MADE-UP-1"), "the tuning itself is still read");
        // a file from an earlier version, with the whole notice in it, is read and the notice is dropped
        let old = Tuning::from_text("format=1\nraw=<Volume val=\"MADE-UP-SECRET-123\"/>\n").unwrap();
        assert!(!old.to_text().contains("MADE-UP-SECRET-123"));
        let back = Tuning::from_text(&file).unwrap();
        assert_eq!(back.names, t.names);
    }

    #[test]
    fn a_restore_needs_all_three_values_and_uses_the_raw_text() {
        assert_eq!(saved().restore_raw(), Some(("MADE-UP-ID-0001", "MADE_UP_COEFFICIENTS_1.0,-0.5,0.25;0.1,0.2", "MADE_UP_MODE")));
        for name in ["RoomCalibrationID", "RoomCalibrationCoefficients", "RoomCalibrationCalibrationMode"] {
            let mut t = saved();
            t.event.retain(|f| f.name != name);
            assert_eq!(t.restore_raw(), None, "{name}");
            let (has, lacks) = t.restore_gaps();
            assert_eq!((has.len(), lacks.len()), (2, 1));
        }
        assert_eq!(Tuning::default().restore_gaps().0.len(), 0);
    }

    #[test]
    fn describe_cuts_long_values_and_prints_no_control_characters() {
        let mut t = saved();
        t.event[1].value = format!("{}\x1b[2J", "A".repeat(500));
        t.room = "Den\x1b[2Jx".into();
        let text = t.describe();
        assert!(text.contains("... (504 characters)"), "{text}");
        assert!(!text.contains('\x1b') && text.contains("Den[2Jx"), "{text}");
        assert!(text.contains("2001-09-09T01:46:40Z") && text.contains("Made Up Bar") && text.contains("From asking the speaker"));
        assert!(Tuning::default().describe().contains("nothing"));
    }
}

#[cfg(test)]
mod watch_tests {
    use super::*;

    #[test]
    fn a_role_comes_from_the_channels_the_layout_gives_and_has_a_fixed_key() {
        let of = |c: &str| Role::of_channels(c);
        assert_eq!((of("SW"), of("SW,SW"), of("LR"), of("RR")), (Some(Role::Sub), Some(Role::Sub), Some(Role::LeftRear), Some(Role::RightRear)));
        assert_eq!((of("LF,RF"), of("LF,LF"), of("RF,RF"), of("XX"), of("")), (Some(Role::Main), Some(Role::Left), Some(Role::Right), None, None));
        let keys: Vec<String> = [Role::Main, Role::Sub, Role::LeftRear, Role::RightRear, Role::Left, Role::Right, Role::Other(2)].iter().map(Role::key).collect();
        assert_eq!(keys, ["main", "sub", "left-rear", "right-rear", "left", "right", "other-2"]);
        let names: Vec<String> = [Role::Main, Role::Sub, Role::LeftRear, Role::RightRear, Role::Left, Role::Right, Role::Other(2)].iter().map(Role::name).collect();
        assert_eq!(names, ["Main speaker", "Sub", "Left rear speaker", "Right rear speaker", "Left speaker", "Right speaker", "Other speaker 2"]);
    }

    fn notice(inner: &str) -> String {
        let doc = format!("<Event><InstanceID val=\"0\"><Volume channel=\"Master\" val=\"33\"/>{inner}</InstanceID></Event>");
        format!("<e:propertyset><e:property><LastChange>{}</LastChange></e:property></e:propertyset>", doc.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;"))
    }

    #[test]
    fn a_notice_gives_up_its_tuning_values_and_the_names_of_the_rest_and_nothing_else() {
        let h = hear(&notice("<RoomCalibrationID val=\"X1\"/><AccountToken val=\"SECRET-TOKEN-1\"/><Owner>SECRET-TOKEN-2</Owner><RoomCalibrationCoefficients val=bare/>"));
        assert_eq!(h.fields.iter().map(|f| (f.name.as_str(), f.value.as_str())).collect::<Vec<_>>(), [("RoomCalibrationID", "X1")]);
        assert_eq!(h.unreadable, ["RoomCalibrationCoefficients"]);
        assert_eq!(h.names, ["e:propertyset", "e:property", "LastChange", "Event", "InstanceID", "Volume", "RoomCalibrationID", "AccountToken", "Owner", "RoomCalibrationCoefficients"][3..].to_vec());
        assert!(!format!("{h:?}").contains("SECRET"), "{h:?}");
        // the same notice read as a saved tuning keeps nothing of it either
        let (t, skipped) = Tuning::from_notice(&notice("<AccountToken val=\"SECRET-TOKEN-1\"/><RoomCalibrationID val=\"X1\"/>"));
        assert!(skipped.is_empty() && !t.to_text().contains("SECRET"), "{}", t.to_text());
        assert_eq!(t.names, "Event, InstanceID, Volume, AccountToken, RoomCalibrationID");
    }

    #[test]
    fn only_safe_names_of_parts_are_kept_so_a_token_never_comes_in_as_a_name() {
        for ok in ["Volume", "RoomCalibrationCalibrationMode", "e:propertyset", "a.b-c_d", "Id12345"] {
            assert!(is_safe_name(ok), "{ok}");
        }
        let long = "A".repeat(41);
        for bad in ["", "1abc", "-a", "a b", "a/b", "tok=en", &long, "RINCON_000E58123456", "Abc1234567", "caf\u{e9}"] {
            assert!(!is_safe_name(bad), "{bad}");
        }
        // a notice with a name that is no name: the part is passed over, with what it holds
        let h = hear(&notice(&format!("<{long} val=\"x\"/><RINCON_000E58123456 val=\"y\"/><Fine val=\"z\"/>")));
        assert!(h.names.contains(&"Fine".to_string()) && h.names.iter().all(|n| is_safe_name(n)), "{:?}", h.names);
        let many: String = (0..300).map(|n| format!("<Part{n} val=\"1\"/>")).collect();
        assert_eq!(hear(&notice(&many)).names.len(), 100, "no more than a hundred names from one notice");
        let (fields, skipped) = calibration_fields(&format!("<RoomCalibration{} val=\"1\"/><RoomCalibrationID val=\"2\"/>", "X".repeat(40)));
        assert_eq!((fields.len(), skipped.len()), (1, 0), "a name that is not safe is not kept, not even as one that had no value");
    }

    #[test]
    fn a_watch_reads_the_two_sonar_flags_and_every_other_sonar_or_room_calibration_name_is_not_a_kept_value() {
        let h = hear(&notice("<SonarEnabled val=\"1\"/><SonarCalibrationAvailable val=\"0\"/><SonarNewThing val=\"abc\"/><RoomCalibrationNewThing val=\"xy\"/><RoomCalibrationID val=\"7\"/>"));
        let names: Vec<&str> = h.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["SonarEnabled", "SonarCalibrationAvailable", "SonarNewThing", "RoomCalibrationNewThing", "RoomCalibrationID"], "all are found, in order");
        let kept: Vec<&str> = names.iter().copied().filter(|n| is_watched_value(n)).collect();
        assert_eq!(kept, ["SonarEnabled", "SonarCalibrationAvailable", "RoomCalibrationID"], "a list of names, not a prefix");
        // a name that only starts with a watched name is not one
        for near in ["RoomCalibrationIDX", "SonarEnabledAlso", "RoomCalibrationCoefficients2", "SonarCalibrationAvailable_old", "xRoomCalibrationID", "roomcalibrationid", ""] {
            assert!(!is_watched_value(near), "{near}");
        }
        for name in WATCHED_VALUES {
            assert!(is_watched_value(name), "{name}");
        }
        // tuning save stays as it was: no Sonar
        assert_eq!(calibration_fields("<SonarEnabled val=\"1\"/><RoomCalibrationID val=\"7\"/>").0.len(), 1);
    }

    #[test]
    fn only_the_calibration_and_sonar_action_names_of_a_service_are_taken() {
        let xml = "<actionList><action><name>GetVolume</name><argumentList><argument><name>SetRoomCalibrationFake</name></argument></argumentList></action><action><name>GetRoomCalibrationStatus</name></action><action><name>SetRoomCalibrationStatus</name></action><action><name>SetSonarMode</name></action><action><name>SetRoomCalibrationStatus</name></action><action><name>Calibration tok=en 12345678</name></action></actionList>";
        assert_eq!(calibration_action_names(xml), ["GetRoomCalibrationStatus", "SetRoomCalibrationStatus", "SetSonarMode"], "an argument is no action, a name is once, and a name that is no name is passed over");
    }

    #[test]
    fn a_watch_file_has_a_header_and_entries_with_every_value_on_one_line() {
        let head = watch_header(1_000_000_000, "Living Room", &["main".to_string(), "sub".to_string()]);
        assert!(head.starts_with("# sonostune tuning watch:") && head.contains("\nwatch_format=1\nstarted=2001-09-09T01:46:40Z\nstarted_unix=1000000000\nroom=Living Room\nspeakers=main, sub\n"), "{head}");
        let e = watch_entry(3, 1_000_000_007, "sub", "event", &[("name", "RoomCalibrationID"), ("value", "a\nb\\c\rd"), ("raw", "a&#10;b")]);
        assert_eq!(e, "\nentry=3\nat=2001-09-09T01:46:47Z\nat_unix=1000000007\nspeaker=sub\nkind=event\nname=RoomCalibrationID\nvalue=a\\nb\\\\c\\rd\nraw=a&#10;b\n");
        assert_eq!(e.lines().filter(|l| l.starts_with("value=")).count(), 1, "a new line in a value does not start a new line in the file");
    }
}
