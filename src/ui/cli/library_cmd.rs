//! Music servers, the library and favourites on the command line.

use super::*;
use crate::app::inside::{self, Inside};
use crate::app::playlist_edit;
use crate::app::library::library_line;
use crate::app::ports::MediaServer;
use crate::app::regroup::quoted;

/// The servers, numbered, with how to look inside one.
pub(super) fn servers_table(list: &[Server]) -> String {
    let n_w = list.len().to_string().len();
    let name_w = list.iter().map(|s| clean_text(&s.name).chars().count()).max().unwrap_or(4).min(40);
    let mut out = String::new();
    for (i, s) in list.iter().enumerate() {
        out += &format!("  {:>n_w$}  {:name_w$}  {}\n", i + 1, clean_text(&s.name), s.address);
    }
    out += &format!("\n  {}\n", msg!("cli-servers-hint", one = "sonostune library 1", two = library_line(&clean_text(&list[0].name), None, None, "")));
    out
}

/// What is in a folder, numbered, with how to open one and how to play it.
pub(super) fn music_table(server: &Server, path: &str, view: &music::View) -> String {
    let mut out = String::new();
    let name = clean_text(&server.name);
    let (title, children) = match view {
        music::View::Song(t) => {
            let len = t.duration.map(|d| format!("  {}", musicserver::length(d))).unwrap_or_default();
            let by = if t.artist.is_empty() { String::new() } else { format!("  {}", t.artist) };
            // a song opened by its id has no path: it is played by the id again
            let play = if path.trim_matches('/').is_empty() { library_line(&name, None, Some(&t.id), "--play") } else { library_line(&name, Some(path), None, "--play") };
            out += &format!("  {}\n\n  {}\n  {}\n", msg!("cli-music-song", details = format!("{}{by}{len}", t.title)), msg!("cli-music-play-it", command = play), msg!("cli-music-or-add"));
            return out;
        }
        music::View::Folder { title, children, .. } => (title, children),
    };
    let speakers = crate::domain::speakerlib::is_speakers(&server.id);
    if children.nodes.is_empty() {
        let found_none = matches!(view, music::View::Folder { id, .. } if speakers && crate::domain::speakerlib::is_search(id));
        let nothing = match view {
            music::View::Folder { id, .. } if found_none => msg!("cli-music-search-none", folder = clean_text(&crate::domain::speakerlib::name_of_id(id)), words = clean_text(&crate::domain::speakerlib::search_words(id).unwrap_or_default())),
            _ => msg!("cli-music-empty", title = clean_text(title)),
        };
        out += &format!("  {nothing}\n");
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
        if speakers {
            out += &format!("  {}\n", msg!("cli-music-try-search", command = library_line(&name, Some("Albums"), None, "--search abbey")));
        }
    }
    if children.elsewhere > 0 {
        out += &format!("\n  {}\n", musicserver::elsewhere_note(children.elsewhere, server));
    }
    if children.skipped > 0 {
        out += &format!("\n  {}\n", msg!("cli-music-skipped", count = (children.skipped as i64)));
    }
    if !children.nodes.is_empty() {
        // a list made from a search has no path to it: results are opened and played by their id
        let search = matches!(view, music::View::Folder { id, .. } if speakers && crate::domain::speakerlib::is_search(id));
        if search {
            let first = children.nodes[0].id();
            out += &format!("\n  {}\n", msg!("cli-music-search-open", command = library_line(&name, None, Some(first), "")));
            out += &format!("  {}\n", msg!("cli-music-search-play", command = library_line(&name, None, Some(first), "--play")));
        } else {
            let at = |n: usize| if path.is_empty() { n.to_string() } else { format!("{}/{n}", path.trim_matches('/')) };
            out += &format!("\n  {}\n", msg!("cli-music-open", command = library_line(&name, Some(&at(1)), None, "")));
            // a whole group of the speaker's own library is far too much to play: no hint that would be refused
            let refused = matches!(view, music::View::Folder { id, .. } if crate::app::speakerlib::refuses_whole(server, id));
            if !path.trim_matches('/').is_empty() && !refused {
                out += &format!("  {}\n", msg!("cli-music-play-all", command = library_line(&name, Some(path.trim_matches('/')), None, "--play")));
            }
        }
    }
    out
}

/// The sources `library` lists: the music servers of the network, and the speaker's own library first when the room has one.
/// The speaker is asked on the side: a speaker that can't be found is no reason to fail the search for servers.
pub(super) fn library_sources(room: Option<&str>) -> (WithSpeaker<'static>, Option<UpnpSpeaker>) {
    let own = speaker(room).ok();
    let opener = own.as_ref().map(|sp| crate::adapters::speakerlib::opener(sp.player().clone()));
    let name = own.as_ref().map(|sp| clean_text(&sp.player().room)).unwrap_or_default();
    (WithSpeaker::new(&UpnpServers, opener, &name), own)
}

/// The sources found, or why there are none. A speaker without a library says so in the same breath as "no server".
pub(super) fn library_servers(src: &WithSpeaker) -> R<Vec<Server>> {
    music::servers(src).map_err(|e| match src.note() {
        Some(note) => format!("{e} {note}").into(),
        None => e,
    })
}

/// What is under the servers table that a person should know: the library of the speaker is not set up or still being read.
fn note_after(src: &WithSpeaker) -> String {
    src.note().map(|n| format!("\n  {n}\n")).unwrap_or_default()
}

/// The speaker to put things on, and the lead of its group: handed to `with`.
type PutOn<'a> = &'a dyn Fn(Go) -> R<Placed>;

/// What is done on that speaker.
type Go<'a> = &'a mut dyn FnMut(&dyn QueueSpeaker, &Lead) -> R<Placed>;

/// The room that leads the group of the speaker the library was opened from (or the room asked for), and its lead.
fn real_put_on<'a>(room: Option<&'a str>, own: &'a Option<UpnpSpeaker>) -> impl Fn(Go) -> R<Placed> + 'a {
    move |go: Go| -> R<Placed> {
        let (sp, lead) = match own {
            Some(sp) => leading(&UpnpNetwork, UpnpSpeaker::new(sp.player().clone()))?,
            None => playing_speaker(room)?,
        };
        go(&sp, &lead)
    }
}

/// Browse a music server or the speaker's own library, or put an album or a song from it on the speaker.
#[allow(clippy::too_many_arguments)]
pub(super) fn library_command(room: Option<&str>, server: Option<String>, path: Option<String>, id: Option<String>, search: Option<String>, play: bool, add: bool, yes: bool) -> R<()> {
    let (src, own) = library_sources(room);
    let put_on = real_put_on(room, &own);
    library_flow(&src, server, path, id, search, play, add, yes, &put_on)
}

/// `library SERVER PATH --play` or `--add` as JSON: the same work, the answer as one line, and no question: a queue that would be
/// replaced needs `--yes`.
pub(super) fn json_library_put(room: Option<&str>, query: &str, path: Option<&str>, id: Option<&str>, play: bool, yes: bool) -> R<String> {
    let (src, own) = library_sources(room);
    let list = library_servers(&src)?;
    let server = music::pick_server(&list, query)?;
    let ms = src.open(server);
    let what = library_playable(&*ms, path, id)?;
    let put_on = real_put_on(room, &own);
    json_library_put_on(server, &what, if play { Mode::Replace } else { Mode::Add }, yes, &put_on)
}

/// [json_library_put] once the music is found: the part after the speaker is known.
pub(super) fn json_library_put_on(server: &Server, what: &music::Playable, mode: Mode, yes: bool, put_on: PutOn) -> R<String> {
    json_run(|say, ask| library_put(server, what, mode, yes, put_on, say, ask))
}

/// What `library SERVER [PATH]` prints for a folder or a song, and whether it was a folder.
pub(super) fn library_listing(server: &Server, ms: &dyn MediaServer, path: Option<&str>, id: Option<&str>, search: Option<&str>) -> R<(String, bool)> {
    let view = match search {
        Some(words) => music::look_for(ms, path, id, words)?,
        None => music::look(ms, path, id)?,
    };
    Ok((music_table(server, path.unwrap_or(""), &view), matches!(view, music::View::Folder { .. })))
}

/// What `library SERVER PATH --play` or `--add` puts on the speaker, or why it can't.
pub(super) fn library_playable(ms: &dyn MediaServer, path: Option<&str>, id: Option<&str>) -> R<music::Playable> {
    let target = match (id, path) {
        (Some(id), _) => music::target_of_id(ms, id)?,
        (None, Some(p)) if !p.trim().trim_matches('/').is_empty() => music::resolve(ms, p)?,
        _ => return Err(msg!("cli-library-say-what", command = "sonostune library").into()),
    };
    music::prepare(ms, target)
}

/// `library` once its sources are known. `put_on` finds the speaker only when something is to be played.
#[allow(clippy::too_many_arguments)]
pub(super) fn library_flow(src: &WithSpeaker, server: Option<String>, path: Option<String>, id: Option<String>, search: Option<String>, play: bool, add: bool, yes: bool, put_on: PutOn) -> R<()> {
    let list = library_servers(src)?;
    let Some(query) = server else {
        print!("{}{}", servers_table(&list), note_after(src));
        return Ok(());
    };
    let server = music::pick_server(&list, &query)?;
    let ms = src.open(server);
    if !(play || add) {
        let (text, is_folder) = library_listing(server, &*ms, path.as_deref(), id.as_deref(), search.as_deref())?;
        print!("{text}");
        if is_folder && src.note().is_some() {
            print!("{}", note_after(src));
        }
        return Ok(());
    }
    let what = library_playable(&*ms, path.as_deref(), id.as_deref())?;
    library_put(server, &what, if play { Mode::Replace } else { Mode::Add }, yes, put_on, &mut |note| println!("{note}"), &ask_on_terminal)?.show(&|line| line.to_string());
    Ok(())
}

/// Put `what` on the speaker that leads the group. `say` hears what a person is told before the work is done (whose queue it is), so
/// an error that follows has its reason above it. A queue that would be replaced is asked about first: `ask` answers.
pub(super) fn library_put(server: &Server, what: &music::Playable, mode: Mode, yes: bool, put_on: PutOn, say: &mut dyn FnMut(&str), ask: Ask) -> R<Placed> {
    put_on(&mut |sp, lead| {
        if !what.one {
            if let Some(note) = lead.queue() {
                say(&note);
            }
        }
        let done = match music::start(sp, what, mode, yes)? {
            MusicStarted::Done(d) => d,
            MusicStarted::Replaces(replacing) => {
                if !ask(&replacing.notice(), &replacing.question())? {
                    return Ok(Placed::new(&sp.player().room, msg!("cli-nothing-changed")));
                }
                match music::start(sp, what, mode, true)? {
                    MusicStarted::Done(d) => d,
                    MusicStarted::Replaces(_) => return Err(msg!("cli-queue-changed-asking").into()),
                }
            }
        };
        let message = match (done.direct, lead.playing(&done.title)) {
            (true, Some(group)) => group,
            _ => done.words(),
        };
        let mut placed = Placed::new(&done.room, message).title(&done.title);
        // a whole folder is opened by the speaker itself: there is no count of songs
        if !done.whole {
            placed = placed.tracks(done.tracks);
        }
        // the speaker's own library is on the speaker: there is nothing it fetches from somewhere else
        if !crate::domain::speakerlib::is_speakers(&server.id) {
            placed = placed.then_say(msg!("cli-fetches", server = clean_text(&done.from)));
        }
        Ok(placed)
    })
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
    // a name that starts with a dash is joined to its option, or it would be read as another option
    let named = if first.title.starts_with('-') { format!("--{noun}={}", quoted(&first.title)) } else { format!("--{noun} {}", quoted(&first.title)) };
    out += &format!("\n  {}\n", msg!("cli-entries-hint", one = format!("sonostune play --{noun} 1"), two = format!("sonostune play {named}")));
    out
}

/// The songs in the Sonos playlist a person named (its number in `playlists`, or its name), and its number. Read only.
pub(super) fn look_inside(sp: &UpnpSpeaker, query: &str) -> R<(usize, Inside)> {
    let list = favourites::playlists(sp)?;
    let at = library::pick_index(&list, |e| &e.title, "playlist", query, msg!("pick-empty", noun = "playlist"), msg!("library-see-list", command = "sonostune playlists"))?;
    Ok((at + 1, inside::look(sp, &list[at], inside::WITHIN, &|| false)?))
}

/// `playlists PLAYLIST --delete`: the playlist is found and named, asked about (unless `--yes`: `ask` answers) and deleted.
/// A "no" changes nothing. The list is read again before the delete and read back after it (see `playlist_edit`).
pub(super) fn delete_playlist_run(sp: &dyn Speaker, query: &str, yes: bool, ask: Ask) -> R<Placed> {
    let doomed = playlist_edit::find(sp, query)?;
    let room = clean_text(&sp.player().room);
    if !yes && !ask(&doomed.notice(), &doomed.question())? {
        return Ok(Placed::new(&room, msg!("cli-nothing-changed")));
    }
    Ok(Placed::new(&room, playlist_edit::delete(sp, &doomed)?).title(&doomed.title))
}

/// [delete_playlist_run] as JSON: the same work, the answer as one line, and no question: it needs `--yes`.
pub(super) fn json_delete_playlist_on(sp: &dyn Speaker, query: &str, yes: bool) -> R<String> {
    json_run(|_, ask| delete_playlist_run(sp, query, yes, ask))
}

/// The songs of a playlist, numbered, with a note when only the first part is there.
pub(super) fn inside_table(inside: &Inside) -> String {
    if inside.is_empty() {
        return format!("{}\n", inside.empty_note());
    }
    if inside.songs.is_empty() {
        // none could be read, though the speaker says there are some: the notes say why
        return inside.notes().iter().map(|n| format!("{n}\n")).collect();
    }
    let n_w = inside.songs.len().to_string().len();
    let title_w = inside.songs.iter().map(|s| s.title.chars().count()).max().unwrap_or(5).min(48);
    let mut out = format!("{}\n\n", inside.heading());
    for s in &inside.songs {
        let by = if s.artist.is_empty() { String::new() } else { format!("  {}", s.artist) };
        out += format!("  {:>n_w$}  {:title_w$}{by}", s.number, s.title).trim_end();
        out.push('\n');
    }
    for note in inside.notes() {
        out += &format!("\n  {note}\n");
    }
    out
}

/// The answer to "no" to the replace question.
pub(super) fn nothing_changed() {
    println!("{}", msg!("cli-nothing-changed"));
}

/// Which place in the queue `--add` and `--next` ask for. None: neither, so the favourite is played.
pub(super) fn queue_place(add: bool, next: bool) -> Option<favourites::Place> {
    match (add, next) {
        (_, true) => Some(favourites::Place::Next),
        (true, false) => Some(favourites::Place::End),
        (false, false) => None,
    }
}

/// Put a favourite or a Sonos playlist in the queue of the room that leads the group of `picked` (the room itself when it
/// leads or plays alone). The note about the leader goes to `say` before anything else is asked of the speaker, so an error that
/// names the leader's room has its reason above it. The text returned is what was added.
#[doc(hidden)]
pub fn add_to_queue(net: &dyn Network, picked: UpnpSpeaker, favourite: bool, query: &str, place: favourites::Place, say: &mut dyn FnMut(&str)) -> R<String> {
    add_entry(net, picked, favourite, query, place, say).map(|added| added.words())
}

/// [add_to_queue], with what was done as values.
fn add_entry(net: &dyn Network, picked: UpnpSpeaker, favourite: bool, query: &str, place: favourites::Place, say: &mut dyn FnMut(&str)) -> R<favourites::Added> {
    let (lead_sp, lead) = leading(net, picked)?;
    if let Some(note) = lead.queue() {
        say(&note);
    }
    let (noun, list) = if favourite { ("favourite", favourites::favourites(&lead_sp)?) } else { ("playlist", favourites::playlists(&lead_sp)?) };
    let entry = library::pick(&list, noun, query)?;
    match favourites::add(&lead_sp, entry, place) {
        Ok(added) => Ok(added),
        // the command line names its own flag for the end of the queue
        Err(e) => match e.downcast_ref::<favourites::NoTrackNumber>() {
            Some(t) => Err(t.for_command(favourites::Place::End.flag()).into()),
            None => Err(e),
        },
    }
}

/// What an added favourite or playlist did, as a `Placed`: the tracks it got in the queue and the place of the first.
pub(super) fn added_as_placed(added: &favourites::Added) -> Placed {
    let placed = Placed::new(&added.room, added.words()).title(&added.title);
    let placed = match added.count {
        Some(count) => placed.tracks(count),
        None => placed,
    };
    match added.numbers {
        Some((first, _)) => placed.position(first),
        None => placed,
    }
}

/// Play a favourite or a Sonos playlist. When it goes in the queue and the
/// queue holds songs, ask first, the same way `play --queue` does. With a `place` it is added to
/// the queue instead and what plays carries on: nothing is replaced, so nothing is asked.
/// `say` hears what a person is told before the work is done (whose queue is used).
pub(super) fn play_library(room: Option<&str>, favourite: bool, query: &str, yes: bool, place: Option<favourites::Place>, say: &mut dyn FnMut(&str), ask: Ask) -> R<Placed> {
    if let Some(place) = place {
        return add_placed(room, favourite, query, yes, place, say);
    }
    let (sp, lead) = playing_speaker(room)?;
    play_entry(&sp, &lead, favourite, query, yes, say, ask)
}

/// `play --favourite` or `--playlist` with a place: added to the queue, nothing replaced. `--yes` makes no sense with it, and that
/// is said before the speaker is asked anything.
fn add_placed(room: Option<&str>, favourite: bool, query: &str, yes: bool, place: favourites::Place, say: &mut dyn FnMut(&str)) -> R<Placed> {
    if yes {
        return Err(msg!("cli-add-no-yes").into());
    }
    Ok(added_as_placed(&add_entry(&UpnpNetwork, speaker(room)?, favourite, query, place, say)?))
}

/// `play --favourite` and `play --playlist` as JSON: the same work, the answer as one line, and no question: a queue that would be
/// replaced needs `--yes`.
pub(super) fn json_play_library(room: Option<&str>, favourite: bool, query: &str, yes: bool, place: Option<favourites::Place>) -> R<String> {
    match place {
        Some(place) => json_run(|say, _| add_placed(room, favourite, query, yes, place, say)),
        None => {
            let (sp, lead) = playing_speaker(room)?;
            json_play_entry_on(&sp, &lead, favourite, query, yes)
        }
    }
}

/// [json_play_library] once the speaker that leads the group is known.
pub(super) fn json_play_entry_on(sp: &dyn QueueSpeaker, lead: &Lead, favourite: bool, query: &str, yes: bool) -> R<String> {
    json_run(|say, ask| play_entry(sp, lead, favourite, query, yes, say, ask))
}

/// Play the favourite or playlist `query` names on `sp`, the room that leads its group.
pub(super) fn play_entry(sp: &dyn QueueSpeaker, lead: &Lead, favourite: bool, query: &str, yes: bool, say: &mut dyn FnMut(&str), ask: Ask) -> R<Placed> {
    let (noun, list) = if favourite { ("favourite", favourites::favourites(sp)?) } else { ("playlist", favourites::playlists(sp)?) };
    let entry = library::pick(&list, noun, query)?;
    if matches!(entry.how(), library::How::Queue) {
        if let Some(note) = lead.queue() {
            say(&note);
        }
    }
    if let Started::Replaces(replacing) = favourites::start(sp, entry, yes)? {
        if !ask(&replacing.notice(), &replacing.question())? {
            return Ok(Placed::new(&sp.player().room, msg!("cli-nothing-changed")));
        }
        favourites::start(sp, entry, true)?;
    }
    let message = lead.playing(&entry.title).unwrap_or_else(|| msg!("cli-playing-on", title = clean_text(&entry.title), room = sp.player().room.as_str()));
    Ok(Placed::new(&sp.player().room, message).title(&entry.title))
}
