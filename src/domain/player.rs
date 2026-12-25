//! Players (one per room), what they are playing, and which one to control.

use super::now::{clean_text, Source};

/// The speaker that runs a room. Satellites (a sub, surrounds, the second
/// speaker of a stereo pair) are never players here: settings go to the main
/// unit, which passes them on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    /// IP address, or `host:port` when not on Sonos's port 1400.
    pub address: String,
    pub uuid: String,
    pub room: String,
}

impl Player {
    /// A player as the network describes it. The room name comes from the speaker (or from whatever answers as
    /// one), so control characters and look-alike tricks are taken out here, once, and nowhere else needs to.
    pub fn new(address: &str, uuid: &str, room: &str) -> Player {
        Player { address: address.to_string(), uuid: uuid.to_string(), room: clean_text(room) }
    }

    /// The speaker's own TV input, as a source.
    pub fn tv_uri(&self) -> String {
        format!("x-sonos-htastream:{}:spdif", self.uuid)
    }

    /// How to name this room on the command line, before quoting: its name, or its address
    /// when the name has a quote mark or hidden characters in it, which a typed command couldn't carry
    /// (on Windows also a $ and a few others, see `shell::can_be_pasted`).
    pub fn room_arg(&self) -> String {
        if self.room.contains('"') || clean_text(&self.room) != self.room || !super::shell::can_be_pasted(&self.room) {
            clean_text(&self.address)
        } else {
            self.room.clone()
        }
    }

    /// The speaker's own play queue, as a source.
    pub fn queue_uri(&self) -> String {
        format!("x-rincon-queue:{}#0", self.uuid)
    }
}

/// A source as the speaker holds it: the URI plus its metadata, kept opaque so
/// it can be put back exactly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Media {
    pub uri: String,
    pub meta: String,
}

pub fn is_tv(uri: &str) -> bool {
    Source::classify(uri, None) == Source::Tv
}

/// A name for a source a person can read: the TV input, line-in, or the file name.
pub fn source_label(uri: &str) -> String {
    // a session from another app is named by its app: its address is a link that can carry account details
    if let Some(s) = crate::domain::Session::of(uri) {
        return s.word();
    }
    match Source::classify(uri, None) {
        s @ (Source::Tv | Source::LineIn) => s.word(),
        // only the queue itself; a track in it (x-file-cifs:, x-sonos-http:) shows its own name
        Source::Queue if is_queue_itself(uri) => crate::i18n::msg!("source-queue-label"),
        _ => uri.rsplit('/').next().unwrap_or(uri).to_string(),
    }
}

/// The queue itself, not a track in it (x-file-cifs:, x-sonos-http:).
fn is_queue_itself(uri: &str) -> bool {
    uri.trim().to_ascii_lowercase().starts_with("x-rincon-queue:")
}

fn label_after(kind: &str, label: String) -> String {
    crate::i18n::msg!("source-label-after", kind = kind, label = label.as_str())
}

/// `plain_source_label` as it reads after "on", "to" or "was playing": some languages put an article before the queue and
/// the radio. Bare places (the log line, the window, `--json`) keep `plain_source_label`.
pub fn plain_label_after(uri: &str) -> String {
    label_after(source_kind(uri).0, plain_source_label(uri))
}

/// The same for `source_label`, which names a track in the queue by its file, so only the queue itself gets the queue key.
pub fn label_after_word(uri: &str) -> String {
    // a track in the queue is named by its file
    if source_kind(uri).0 == "queue" && !is_queue_itself(uri) {
        return label_after("other", source_label(uri));
    }
    // a radio station or a web stream is never named by its address (it can carry account details): its plain word is
    let kind = source_kind(uri).0;
    let label = if matches!(kind, "radio" | "other") { plain_source_label(uri) } else { source_label(uri) };
    label_after(kind, label)
}

/// What an address plays, for a message: a fixed key the message picks its sentence by (tv, line-in, queue, radio,
/// session, other, unknown) and, for a session or another source, a name. The name never holds an address: an address
/// can carry account data. Keys are never shown.
pub fn source_kind(uri: &str) -> (&'static str, String) {
    if let Some(s) = crate::domain::Session::of(uri) {
        return ("session", s.word());
    }
    match Source::classify(uri, None) {
        Source::Tv => ("tv", String::new()),
        Source::LineIn => ("line-in", String::new()),
        Source::Queue => ("queue", String::new()),
        Source::Radio => ("radio", String::new()),
        Source::Spotify => ("session", Source::Spotify.word()),
        Source::Nothing => ("unknown", String::new()),
        other => ("other", other.word()),
    }
}

/// A name for a source that is safe to show in any text: the same words as `source_label` for the TV, the line-in, the
/// queue and an app, and a plain word (never the address) for the rest, such as "radio". Empty for an empty address.
pub fn plain_source_label(uri: &str) -> String {
    match source_kind(uri) {
        ("queue", _) => crate::i18n::msg!("source-queue-label"),
        ("unknown", _) => String::new(),
        ("session" | "other", name) => name,
        _ => Source::classify(uri, None).word(),
    }
}

/// The outcome of looking for a speaker to control.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Use(Player),
    /// Several rooms and nothing to go on: the person picks.
    Ask(Vec<Player>),
    NoneFound,
    /// A room was asked for by name and isn't there.
    NoMatch(String, Vec<Player>),
    /// Two or more rooms have the name that was asked for: the address or the id says which.
    Duplicate(String, Vec<Player>),
}

/// How a room asked for by name, address or id matches the rooms found.
#[derive(Debug, PartialEq, Eq)]
pub enum Found<'a> {
    One(&'a Player),
    /// Same name, different rooms.
    Several(Vec<&'a Player>),
    Nobody,
}

/// The room called `wanted`. An address or an id is exact, so it wins over a name; a name that two rooms
/// share is not a match for either one, because which one answered first would decide.
pub fn find_room<'a>(found: &'a [Player], wanted: &str) -> Found<'a> {
    let w = wanted.trim();
    if let Some(p) = found.iter().find(|p| p.address == w || p.uuid == w) {
        return Found::One(p);
    }
    let mut named: Vec<&Player> = Vec::new();
    for p in found.iter().filter(|p| super::rooms::same(&p.room, w)) {
        // the same unit heard twice is one room
        if !named.iter().any(|n| n.uuid == p.uuid) {
            named.push(p);
        }
    }
    match named.len() {
        0 => Found::Nobody,
        1 => Found::One(named.remove(0)),
        _ => Found::Several(named),
    }
}

/// Which room to control: the one asked for (by name or address), else the
/// one used last time, else the only one there is.
pub fn choose(mut found: Vec<Player>, wanted: Option<&str>, last_uuid: Option<&str>) -> Choice {
    found.sort_by_key(|p| p.room.to_lowercase());
    if let Some(w) = wanted.map(str::trim).filter(|w| !w.is_empty()) {
        return match find_room(&found, w) {
            Found::One(p) => Choice::Use(p.clone()),
            Found::Several(same) => Choice::Duplicate(w.to_string(), same.into_iter().cloned().collect()),
            Found::Nobody => Choice::NoMatch(w.to_string(), found),
        };
    }
    if let Some(p) = last_uuid.and_then(|u| found.iter().find(|p| p.uuid == u)) {
        return Choice::Use(p.clone());
    }
    match found.len() {
        0 => Choice::NoneFound,
        1 => Choice::Use(found.remove(0)),
        _ => Choice::Ask(found),
    }
}

/// Does this look like an address rather than a room name?
pub fn looks_like_address(s: &str) -> bool {
    let s = s.trim();
    let hostname = s.contains('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c));
    s.parse::<std::net::IpAddr>().is_ok() || s.parse::<std::net::SocketAddr>().is_ok() || hostname
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(room: &str, uuid: &str) -> Player {
        Player { address: format!("192.0.2.{}", uuid.len()), uuid: uuid.into(), room: room.into() }
    }

    #[test]
    fn a_room_name_from_the_network_is_cleaned_when_the_player_is_made() {
        let p = Player::new("192.0.2.5", "RINCON_A", "Kit\x1b[2Jchen\u{202E}\n");
        assert_eq!(p.room, "Kit[2Jchen");
        assert_eq!(Player::new("192.0.2.5", "RINCON_A", "Living Room").room, "Living Room");
        assert_eq!(Player::new("192.0.2.5", "RINCON_A", "Café 日本").room, "Café 日本", "letters from any language stay");
    }

    #[test]
    fn source_labels() {
        assert_eq!(source_label("x-sonos-htastream:RINCON_X:spdif"), "TV");
        assert_eq!(source_label("x-rincon-stream:RINCON_X"), "line-in");
        assert_eq!(source_label("http://10.0.0.2:5000/My%20Song.flac"), "My%20Song.flac");
        assert!(is_tv(&p("Den", "RINCON_A").tv_uri()));
        assert_eq!(source_label(&p("Den", "RINCON_A").queue_uri()), "queue");
        assert_eq!(source_label("x-rincon-queue:RINCON_X#0"), "queue");
        assert_eq!(source_label("x-file-cifs://nas/music/My%20Track.flac"), "My%20Track.flac", "a track keeps its name");
        assert_eq!(source_label("x-sonos-http:song%3a123.mp4?sid=204&flags=8224&sn=1"), "x-sonos-http:song%3a123.mp4?sid=204&flags=8224&sn=1", "as before: no slash, so the whole address");
        assert_eq!(source_label("x-sonos-spotify:spotify%3atrack%3a1"), "x-sonos-spotify:spotify%3atrack%3a1");
        assert_eq!(source_label(""), "");
        assert!(is_tv("X-Sonos-HTAStream:RINCON_X:spdif"), "case does not matter, as in classify");
        assert!(!is_tv("http://host/x-sonos-htastream:"));
    }

    #[test]
    fn a_source_is_named_by_a_key_and_a_plain_word_and_never_by_its_address() {
        let radio = "x-sonosapi-stream:s24861?sid=254&flags=8224&sn=0";
        let spotify = "x-sonos-vli:RINCON_X:2,spotify:secret";
        for (uri, key) in [
            ("x-sonos-htastream:RINCON_X:spdif", "tv"),
            ("x-rincon-stream:RINCON_X", "line-in"),
            ("x-rincon-queue:RINCON_X#0", "queue"),
            ("x-sonos-http:song%3a123.mp4?sid=204&flags=8224&sn=1", "queue"),
            ("x-file-cifs://nas/music/My%20Track.flac", "queue"),
            (radio, "radio"),
            (spotify, "session"),
            ("x-sonos-vli:RINCON_X:2,airplay:secret", "session"),
            ("http://192.0.2.5:5000/stream?token=secret", "other"),
            ("x-rincon:RINCON_Y", "other"),
            ("", "unknown"),
        ] {
            let (k, name) = source_kind(uri);
            assert_eq!(k, key, "{uri}");
            let plain = plain_source_label(uri);
            for shown in [name.as_str(), plain.as_str()] {
                assert!(!shown.contains("x-") && !shown.contains("://") && !shown.contains("secret") && !shown.contains("sid="), "{uri} shows {shown}");
            }
        }
        assert_eq!(plain_source_label(radio), "radio");
        assert_eq!(plain_source_label(spotify), "Spotify");
        assert_eq!(plain_source_label("x-rincon-queue:RINCON_X#0"), "queue");
        assert_eq!(plain_source_label("x-sonos-htastream:RINCON_X:spdif"), "TV");
        assert_eq!(plain_source_label(""), "");
    }

    #[test]
    fn one_room_is_used_several_are_asked_about() {
        assert_eq!(choose(vec![], None, None), Choice::NoneFound);
        assert_eq!(choose(vec![p("Den", "A")], None, None), Choice::Use(p("Den", "A")));
        let both = vec![p("Kitchen", "B"), p("Den", "A")];
        assert_eq!(choose(both.clone(), None, None), Choice::Ask(vec![p("Den", "A"), p("Kitchen", "B")]));
        assert_eq!(choose(both.clone(), None, Some("B")), Choice::Use(p("Kitchen", "B")), "last used wins");
        assert_eq!(choose(both.clone(), None, Some("GONE")), Choice::Ask(vec![p("Den", "A"), p("Kitchen", "B")]));
    }

    #[test]
    fn a_room_can_be_asked_for_by_name_or_address() {
        let both = vec![p("Kitchen", "B"), p("Living Room", "AAAA")];
        assert_eq!(choose(both.clone(), Some("living room"), Some("B")), Choice::Use(p("Living Room", "AAAA")));
        assert_eq!(choose(both.clone(), Some("192.0.2.1"), None), Choice::Use(p("Kitchen", "B")));
        assert!(matches!(choose(both, Some("Garage"), None), Choice::NoMatch(w, l) if w == "Garage" && l.len() == 2));
    }

    #[test]
    fn two_rooms_with_one_name_are_never_picked_by_luck() {
        let (a, b) = (Player { address: "192.0.2.5".into(), uuid: "RINCON_A".into(), room: "Kitchen".into() }, Player { address: "192.0.2.6".into(), uuid: "RINCON_B".into(), room: "kitchen".into() });
        let both = vec![a.clone(), b.clone()];
        let flipped = vec![b.clone(), a.clone()];
        for found in [both, flipped] {
            assert!(matches!(choose(found.clone(), Some("KITCHEN"), None), Choice::Duplicate(w, l) if w == "KITCHEN" && l.len() == 2));
            assert_eq!(choose(found.clone(), Some("192.0.2.6"), None), Choice::Use(b.clone()), "an address says which");
            assert_eq!(choose(found.clone(), Some("RINCON_A"), None), Choice::Use(a.clone()), "so does an id");
            assert_eq!(choose(found, None, Some("RINCON_B")), Choice::Use(b.clone()), "last used is by id too");
        }
    }

    #[test]
    fn addresses_are_told_apart_from_room_names() {
        assert!(looks_like_address("192.168.1.20"));
        assert!(looks_like_address("127.0.0.1:5555"));
        assert!(looks_like_address("fe80::1"));
        assert!(looks_like_address("living-room.local"));
        assert!(!looks_like_address("Living Room"));
        assert!(!looks_like_address("Kitchen:2"));
    }
}
