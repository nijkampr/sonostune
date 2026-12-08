//! Music servers, the library and favourites on the command line.

use super::*;

/// A word for a command line: in quotes when it has a space in it.
pub(super) fn quoted(s: &str) -> String {
    if s.contains(' ') { format!("\"{s}\"") } else { s.to_string() }
}

/// The servers, numbered, with how to look inside one.
pub(super) fn servers_table(list: &[Server]) -> String {
    let n_w = list.len().to_string().len();
    let name_w = list.iter().map(|s| clean_text(&s.name).chars().count()).max().unwrap_or(4).min(40);
    let mut out = String::new();
    for (i, s) in list.iter().enumerate() {
        out += &format!("  {:>n_w$}  {:name_w$}  {}\n", i + 1, clean_text(&s.name), s.address);
    }
    out += &format!("\n  {}\n", msg!("cli-servers-hint", one = "sonostune library 1", two = format!("sonostune library {}", quoted(&clean_text(&list[0].name)))));
    out
}

/// What is in a folder, numbered, with how to open one and how to play it.
pub(super) fn music_table(server: &Server, path: &str, view: &music::View) -> String {
    let mut out = String::new();
    let name = quoted(&clean_text(&server.name));
    let (title, children) = match view {
        music::View::Song(t) => {
            let len = t.duration.map(|d| format!("  {}", musicserver::length(d))).unwrap_or_default();
            let by = if t.artist.is_empty() { String::new() } else { format!("  {}", t.artist) };
            out += &format!("  {}\n\n  {}\n  {}\n", msg!("cli-music-song", details = format!("{}{by}{len}", t.title)), msg!("cli-music-play-it", command = format!("sonostune library {name} {} --play", quoted(path))), msg!("cli-music-or-add"));
            return out;
        }
        music::View::Folder { title, children, .. } => (title, children),
    };
    if children.nodes.is_empty() {
        out += &format!("  {}\n", msg!("cli-music-empty", title = clean_text(title)));
    }
    let n_w = children.nodes.len().to_string().len();
    let kind_w = children.nodes.iter().map(|n| n.shown().chars().count()).max().unwrap_or(4);
    let title_w = children.nodes.iter().map(|n| clean_text(n.title()).chars().count()).max().unwrap_or(5).min(48);
    for (i, n) in children.nodes.iter().enumerate() {
        let extra = match n {
            Node::Track(t) => [Some(t.artist.clone()).filter(|a| !a.is_empty()), t.duration.map(musicserver::length)].into_iter().flatten().collect::<Vec<_>>().join("  "),
            Node::Folder(f) => f.count.map(|c| msg!("cli-items-count", count = (c as i64))).unwrap_or_default(),
        };
        out += &format!("  {:>n_w$}  {:kind_w$}  {:title_w$}  {extra}\n", i + 1, n.shown(), clean_text(n.title()));
    }
    if children.truncated {
        out += &format!("\n  {}\n", msg!("cli-music-truncated", shown = (children.nodes.len() as i64), total = (children.total as i64)));
    }
    if children.elsewhere > 0 {
        out += &format!("\n  {}\n", musicserver::elsewhere_note(children.elsewhere, server));
    }
    if children.skipped > 0 {
        out += &format!("\n  {}\n", msg!("cli-music-skipped", count = (children.skipped as i64)));
    }
    if !children.nodes.is_empty() {
        let at = |n: usize| if path.is_empty() { n.to_string() } else { format!("{}/{n}", path.trim_matches('/')) };
        out += &format!("\n  {}\n", msg!("cli-music-open", command = format!("sonostune library {name} {}", quoted(&at(1)))));
        if !path.trim_matches('/').is_empty() {
            out += &format!("  {}\n", msg!("cli-music-play-all", command = format!("sonostune library {name} {} --play", quoted(path.trim_matches('/')))));
        }
    }
    out
}

/// Browse a music server, or put an album or a song from it on the speaker.
pub(super) fn library_command(room: Option<&str>, server: Option<String>, path: Option<String>, id: Option<String>, play: bool, add: bool, yes: bool) -> R<()> {
    let list = music::servers(&UpnpServers)?;
    let Some(query) = server else {
        print!("{}", servers_table(&list));
        return Ok(());
    };
    let server = music::pick_server(&list, &query)?;
    let ms = UpnpServers.open(server);
    if !(play || add) {
        let view = music::look(&*ms, path.as_deref(), id.as_deref())?;
        print!("{}", music_table(server, path.as_deref().unwrap_or(""), &view));
        return Ok(());
    }
    let target = match (&id, &path) {
        (Some(id), _) => Target::Folder { id: id.clone(), title: id.clone() },
        (None, Some(p)) if !p.trim().trim_matches('/').is_empty() => music::resolve(&*ms, p)?,
        _ => return Err(msg!("cli-library-say-what", command = "sonostune library").into()),
    };
    let what = music::prepare(&*ms, target)?;
    let mode = if play { Mode::Replace } else { Mode::Add };
    let (sp, lead) = playing_speaker(room)?;
    if !what.one {
        if let Some(note) = lead.queue() {
            println!("{note}");
        }
    }
    let done = match music::start(&sp, &what, mode, yes)? {
        MusicStarted::Done(d) => d,
        MusicStarted::Replaces(replacing) => {
            if !ask(&replacing.question())? {
                nothing_changed();
                return Ok(());
            }
            match music::start(&sp, &what, mode, true)? {
                MusicStarted::Done(d) => d,
                MusicStarted::Replaces(_) => return Err(msg!("cli-queue-changed-asking").into()),
            }
        }
    };
    match (done.direct, lead.playing(&done.title)) {
        (true, Some(group)) => println!("{group}"),
        _ => println!("{}", done.words()),
    }
    println!("{}", msg!("cli-fetches", server = clean_text(&done.from)));
    Ok(())
}

/// The numbered list of favourites or playlists, with a hint on how to play one.
pub(super) fn library_table(list: &[Entry], favourites: bool) -> String {
    // the words to type, never translated
    let noun = if favourites { "favourite" } else { "playlist" };
    if list.is_empty() {
        let command = format!("sonostune {noun}s");
        return format!("{}\n", if favourites { msg!("cli-no-favourites", command = command) } else { msg!("cli-no-playlists", command = command) });
    }
    let n_w = list.len().to_string().len();
    let kind_w = list.iter().map(|e| e.kind.shown().chars().count()).max().unwrap_or(5);
    let title_w = list.iter().map(|e| e.title.chars().count()).max().unwrap_or(5).min(48);
    let mut out = String::new();
    for (i, e) in list.iter().enumerate() {
        let from = if e.service.is_empty() { String::new() } else { format!("  {}", e.service) };
        out += &format!("  {:>n_w$}  {:kind_w$}  {:title_w$}{from}\n", i + 1, e.kind.shown(), clean_text(&e.title));
    }
    let first = &list[0];
    let name = if first.title.contains(' ') { format!("\"{}\"", first.title) } else { first.title.clone() };
    out += &format!("\n  {}\n", msg!("cli-entries-hint", one = format!("sonostune play --{noun} 1"), two = format!("sonostune play --{noun} {name}")));
    out
}

/// The answer to "no" to the replace question.
pub(super) fn nothing_changed() {
    println!("{}", msg!("cli-nothing-changed"));
}

/// Play a favourite or a Sonos playlist. When it goes in the queue and the
/// queue holds songs, ask first, the same way `play --queue` does.
pub(super) fn play_library(room: Option<&str>, favourite: bool, query: &str, yes: bool) -> R<()> {
    let (sp, lead) = playing_speaker(room)?;
    let (noun, list) = if favourite { ("favourite", favourites::favourites(&sp)?) } else { ("playlist", favourites::playlists(&sp)?) };
    let entry = library::pick(&list, noun, query)?;
    if matches!(entry.how(), library::How::Queue) {
        if let Some(note) = lead.queue() {
            println!("{note}");
        }
    }
    if let Started::Replaces(replacing) = favourites::start(&sp, entry, yes)? {
        if !ask(&replacing.question())? {
            nothing_changed();
            return Ok(());
        }
        favourites::start(&sp, entry, true)?;
    }
    println!("{}", lead.playing(&entry.title).unwrap_or_else(|| msg!("cli-playing-on", title = clean_text(&entry.title), room = sp.player().room.as_str())));
    Ok(())
}
