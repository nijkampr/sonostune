# Playing music

## Playing files

In the window, **Play from this computer** is under More and shows with **Expert settings** on (0.5.1 showed it without the switch; a file dropped on the window works either way, and so does `sonostune play`). Sonos plays a file by fetching it from your computer over the network. For the file you pick, we run a tiny web server built for what Sonos is picky about:

- **The size up front.** We always send the file's length, never in pieces, so the speaker starts sooner.
- **Seeking works.** Requests for part of the file get exactly that part.
- **The file as it is.** FLAC, MP3, WAV, AAC and AIFF go out untouched, nothing re-encoded.
- **Only that file, only on your network.** The server listens only on the network that leads to the speaker, behind a link nobody can guess, and it stops when playback is replaced or sonostune closes.

`sonostune play song.flac --timing` shows how many milliseconds the speaker took to start fetching.

### A web radio stream or an audio link

```
sonostune play http://radio.example:8000/jazz       a radio stream
sonostune play https://radio.example/jazz           an https radio stream
sonostune play https://radio.example/station.pls    a playlist (.m3u, .m3u8 or .pls): the first stream in it plays
sonostune play https://example.com/talk.mp3         an audio file on the internet
```

The speaker fetches the link itself, so sonostune doesn't need to keep running: the command starts it and ends. `sonostune pause` stops it. In a group, the room that leads plays it, like a file. The window has a box for the link and a **play link** button.

Before the speaker is asked anything, we check the link, for `https://` links too. Only `http://` and `https://` links work. We ask the server for its headers only, and the whole check (a playlist and the stream inside it together) ends after 8 seconds, so a link that doesn't answer gives "That link didn't answer in time" and nothing is sent. A name on the internet that leads to a device on your own network or to this computer is refused, also after a redirect, because that is how a web page could make us knock on your router. Give the address or short network name of your own device directly (`http://192.168.1.20:8000/stream`, `http://nas.local/stream`) and it works. A link that opens a web page, a picture or a video is refused with a sentence that says what to look for instead (a link that ends in `.mp3`, `.aac` or `.m3u`, or the station's stream link). So is a playlist link that really gives a web page. In a playlist, a line that isn't a web link is skipped. A radio stream goes to the speaker as a radio station, with the name the station gives itself, or else the name of the site. A link that is only an HLS stream can't be played from a link, and we say so. Nothing on the speaker changes except what it plays. `--queue`, `--add`, `--shuffle`, `--timing` and `--yes` are for files and folders (`--add` and `--yes` also go with `--favourite` and `--playlist`, see below, and `--add` there ends at once), and `--json` doesn't work with `play`.

An `https://` stream goes to the speaker as it is. This hasn't been tried on a real speaker yet, so if one won't play it, look for the station's `http://` stream link. Very old stations (Shoutcast version 1) answer in an older way than the web does. We read that too, over `http://` links, and only ever the headers. `https://` Shoutcast links, and a link that redirects to an old server, are still refused. None of this has been tried on a real speaker yet, so if a station won't play, look for another stream link.

### A folder or a playlist

```bash
sonostune play ~/Music/Jazz              every song in the folder and the folders inside it
sonostune play ~/Music/evening.m3u8      a playlist file (.m3u or .m3u8)
sonostune play ~/Music/Jazz --shuffle    mix the order once
```

A folder plays in the order a person would sort it, so "2 song" comes before "10 song". In a playlist, paths start from the playlist's own folder, `/` and `\` both work, and `file://` addresses are fine. Lines that point to a missing file, another file type or a web address are left out, and the count is printed. If nothing is left, we say what we looked for.

sonostune keeps the list on your computer and gives the speaker one file at a time. It asks the speaker once a second, and when the speaker has stopped (not paused) it starts the next track. While it runs, type `n` and Enter for the next track, `p` for the previous one (or the start of this one if it is more than 3 seconds in) and `q` to stop. Ctrl-C stops it too. If you pick something else in the Sonos app, the list stops and says so. Stopping in the Sonos app does not stop the list: the speaker counts that as the track ending, so the next track starts. Use `q` or Ctrl-C to stop the list, or pause to hold it. On the last track, `n` just says so and the track keeps playing. When the last track ends it says how many it played and exits.

The Sonos app only sees the current track, and skipping from the Sonos app does not move through the list. To get a list the Sonos app can see and skip through, use the speaker's own queue (next section). Keep the window open while it plays. The window has the same: "play a folder", or drop a folder or playlist on it, and "previous track" and "next track" buttons show while it plays. The window has no shuffle: use `--shuffle` on the command line. `--timing` only works with a single file.

### In the speaker's own queue

```bash
sonostune play ~/Music/Jazz --queue         replace the queue with the list and play it from track 1
sonostune play ~/Music/Jazz --add           add the list to the end of the queue; what plays carries on
sonostune play ~/Music/Jazz --queue -y      replace without asking (-y is --yes)
```

The speaker keeps the list, so the Sonos app shows every song with its title, artist and length (read from the file's tags, or the file name when there are none: a file without tags, and every WAV file, shows its file name). Next, previous, shuffle and repeat work from the Sonos app, the speaker's buttons and `sonostune next`. The speaker fetches each song itself, so there is no gap between tracks. `--shuffle` mixes the order once before it goes in. A single song works too.

`--queue` can't put the old queue back, so it first says how many tracks it replaces and asks: "This replaces the queue in Kitchen (12 tracks). Go on? [y/N]". An empty queue gets no question, and `--yes` skips it. `--add` never asks and never changes what plays. A room that plays together with another room has no queue of its own, so the queue of the room that leads the group is used. We say so ("Using Kitchen's queue, because Living Room plays together with Kitchen.") and the question names that room.

The songs stay on your computer, so sonostune has to keep running while the queue plays. It says "Keep sonostune running while the queue plays".

- **Ctrl-C** stops sharing your songs but leaves the track that is playing: it plays on until the speaker needs the next song, and then there is none.
- **`q` and Enter** stops sharing too, and with `--queue` it stops the music as well (only while the speaker is still on the queue). After `--add`, `q` never stops the music.
- **With `--add`,** sonostune keeps sharing until you type `q` (or Ctrl-C), even when what plays is not the queue yet. It lets go by itself once the speaker has played the queue and then moved on to something else (Spotify, the TV, a radio station).
- The end of the queue is not the end: you can start it again from the Sonos app while sonostune runs.

After sonostune stops, the songs stay in the queue but won't play until you run the command again.

With Expert settings on (the switch under More), the window has "add a folder to the queue" and "replace the queue with a folder" next to "play a folder". Replacing asks first in a dialog when the queue has songs in it; a folder dropped on the window is played as a list and leaves the queue alone. While your songs are shared, the window says so and shows a "stop sharing" button (the music carries on); closing the window stops sharing too.

### Seeing and editing the queue

```bash
sonostune queue                    # the tracks, numbered, with the one that plays marked
sonostune queue play 4             # play the queue from track 4
sonostune queue remove 4           # take track 4 out (the numbers after it move down)
sonostune queue remove 4-6         # take out tracks 4 to 6
sonostune queue move 5 to 2        # put track 5 in place 2
sonostune queue clear              # empty the queue; asks first (--yes or -y skips the question)
sonostune queue save Friday night  # keep the queue as a Sonos playlist
```

`queue remove` and `queue move` show which tracks they will change and ask first (`--yes` or `-y` skips the question). In a script, add `--expect "Title"` to `--yes`: if the track at that number has another name, nothing changes. The speaker also checks that the queue is the one sonostune just read, so a change made in the Sonos app in that moment between reading and editing is turned down ("The queue changed in the Sonos app. Run sonostune queue to look again, then retry."). That check does not cover a queue that changed since you last ran `sonostune queue`: the numbers on your screen can be old, which is why the tracks are shown before anything is changed. Emptying and removing can't be undone, so they ask. Saving under the name of a playlist that already exists asks too, because it makes a second one with the same name. In the window, play only starts if the clicked track is still at that number. A room that plays together with another room has no queue of its own: the commands work on the queue of the room that leads the group, and say so. With `--json` nothing is asked, even at a terminal: what would be asked needs `--yes`, and the answer says what would happen (see [Scripts](scripts.md#putting-music-on-and-changing-the-queue)).

### Shuffle, repeat and crossfade

These only do something for music that plays from the speaker's own queue. Radio, the TV input, a line-in, a file played straight from this computer (`play` without `--queue`), an internet stream and Spotify have no queue, so there is nothing to shuffle or repeat.

```bash
sonostune shuffle            shows if shuffle is on
sonostune shuffle on         mix the order (off puts it back in order)
sonostune repeat all         go round again at the end (off stops at the end, one plays the same track again)
sonostune crossfade on       fade one track into the next
```

Each one changes only itself: turning shuffle on leaves repeat and crossfade as they were. In a group the speaker that leads holds them, so the command goes there and says so. For any of those and when the queue is empty, the command says it can't be done here and what to do. If the speaker is in a play mode sonostune doesn't know, it leaves shuffle and repeat alone and says so, so nothing is overwritten by accident. `--json` is in [Scripts](scripts.md).

A measurement, an announcement (`say`, `announce`) and moving the music to another room write the queue's modes down first and put them back when they are done. A `line-in` that did not start puts the source back, and the modes with it. When you switch to the line-in or the TV on purpose and it works, the modes are not put back, because you asked for the switch. `sonostune tv` does not put the source back when it fails, so it does not touch the modes either. If a speaker can't be put back, you are told which. A move that can't put the rooms back does not write them either, because the queue may be with the other room, and it says to check them yourself. The same goes for a move where the speakers don't say who has the music: nothing is put back, the modes are left alone, and the message says to check them. `recover` after a crash can't know them, so it says to check them. `play` with a file list replaces the queue's play, so it does not keep them.

Not tried on a real speaker yet. The calls are the ones the Sonos app uses, and the tests run against a fake speaker.

The window has a **queue** section: a **crossfade** switch, play, up, down and remove for each track, **save as playlist**, and **empty the queue** (it asks once more).

## Favourites and playlists

The speaker keeps your Sonos favourites and Sonos playlists itself, so sonostune reads them straight from it. No Sonos account is needed here, and we never sign in to a music service. A favourite from Spotify or another service plays the way the speaker plays it.

```bash
sonostune favourites                    # a numbered list: radio, playlist, album, song
sonostune play --favourite 2            # by number
sonostune play --favourite "Radio 2"    # by name, or a part of it that fits only one
sonostune playlists                     # the playlists made in the Sonos app
sonostune playlists Friday              # the songs in one: number, title and artist (a number works too)
sonostune play --playlist Friday
sonostune playlists Friday --delete     # delete one, after asking (see below)
```

A radio station or a single song starts at once. A playlist or an album goes into the speaker's queue and replaces what was there. If the queue holds songs, sonostune says how many and asks first, the same way `play --queue` does, and a room that follows another room is refused. Add `--yes` to skip the question.

The window has a Favourites tab with a play button for each one, and a button to read the list again. The Sonos playlists are on the same page under their own heading, with the same play and queue actions. If playing would replace the queue, it asks first there too.

### Look inside a playlist

`sonostune playlists Friday` shows the songs in a Sonos playlist, numbered, with the artist. It only reads: nothing is played, renamed, changed or deleted. (Deleting is its own option, see below.) In the window, open **Queue** on a Sonos playlist and tap **Look inside**; the songs come under the playlist, and **Close the list**, right under the first line, puts them away. The page shows 50 songs at a time with a count ("50 of 120 songs shown") and **Show more songs** for the next 50. A second tap on **Queue** closes the songs together with the actions.

- **Only part of a long one.** At most 500 songs are read, a page at a time, and for no more than 20 seconds. When fewer songs were read than the speaker says there are (the playlist is longer, the speaker is slow, it stopped giving songs, or a later part could not be read) the songs read are shown and the answer says how many there are in all and why the rest is missing. Only when the very first part can't be read is it an error. In `--json`, `more` is true in all these cases.
- **An empty playlist, a playlist that is gone, a speaker that says no and a speaker that is slow** each get a sentence that says what to do (add songs in the Sonos app, run `sonostune playlists` again (the window names its own Read the list again button), try again).
- **Only Sonos playlists.** A favourite that is a playlist from a music service (Spotify and so on) can't be opened: the speaker keeps its address, not its songs, and we never sign in to a service. Those have no Look inside. A favourite that points at a Sonos playlist can be opened.
- Not tried on a real speaker yet. The tests run against a fake speaker.

### Delete a playlist

```bash
sonostune playlists Friday --delete        # asks first
sonostune playlists Friday --delete --yes  # without asking
sonostune playlists 3 --delete             # by number
```

Give the playlist's number in `sonostune playlists` or its whole name (capitals don't matter). Part of a name is not enough, because a deleted playlist can't be put back. A number is a place in the list, so it moves when a playlist is added, renamed or deleted: with `--yes`, use the name. `--delete` is an option, so a playlist that is called "delete" or "rename" is still shown with `sonostune playlists delete`.

- **It asks first.** The question names the playlist and says it can't be put back: `This deletes the Sonos playlist "Friday". It can't be put back. Go on? [y/N]`. Anything but yes changes nothing. `--yes` (or `-y`) skips the question. With no terminal (a script, a pipe) or with `--json` it never asks: it stops with `needs_yes` and changes nothing.
- **Only Sonos playlists.** A favourite, a playlist from a music service and anything else that is not a Sonos playlist is refused before the speaker is asked anything.
- **Two playlists with the same name.** The name is refused and the answer lists their numbers. Use the number.
- **A playlist that is called "3".** When 3 is also the number of another playlist, it is not clear which one you mean. Nothing is deleted, and the answer says what to type for each of the two.
- **The list may have changed.** Between your look and the delete, the Sonos app may have deleted or renamed a playlist. The list is read again right before the delete. When that playlist is no longer there under that name, nothing is deleted and it says so. Run `sonostune playlists` and try again.
- **Done means done.** After the speaker says yes, the list is read back. Only a list without the playlist counts as deleted. If the playlist is still there, or the list can't be read, the answer says exactly that and what to run to check. When the speaker's answer gets lost, the list decides too.
- **No rename yet.** Renaming a playlist needs a request to the speaker that we have found no reliable description of for Sonos playlists, so it is not offered. Rename in the Sonos app.
- The demo has no playlists, so `--delete` says it is not in the demo.

**In the window and on the phone.** Open **Queue** on a Sonos playlist and tap **Delete playlist**, next to **Look inside**. It is there only under a real Sonos playlist, never under a favourite (not even one that points at a Sonos playlist) or a playlist from a music service. The page asks first, with the playlist's name and "It can't be put back", and two buttons, **Keep** and **Delete**. **Delete** is never where your first tap was, and a **Delete** press that lands where that tap was, a moment later, is taken for the same tap twice and does not count. Back, Escape, leaving the page, changing the room, or a list that no longer has the playlist closes the question and deletes nothing. The songs of that playlist, if they are open, are put away when it is deleted. One delete runs at a time; the actions, and Play on that playlist, are dimmed until the speaker has answered, so a double tap sends it once. The line that says how it ended stays until the next delete, a reload, a play or an add, or until you come back to the page after seeing it.

The page says what happened in its own words, without commands to type: deleted; the playlists changed since you looked (nothing was deleted); the speaker said no; the speaker said yes but the playlist is still listed; no answer and still listed; or it can't be told because the list could not be read. After a delete, after "changed" and after "can't tell" the page reads the playlists again, so what it shows is true. An answer that comes in after you changed the room is ignored. The demo has no playlists, so it deletes nothing. Pictures: `SONOSTUNE_LOOK=plain,favs,lists,actions` (the open actions), `...,delete` (the question) and `...,deleted` (the line after).

Deleting is not tried on a real speaker. The tests run against a fake speaker.

### Filter the favourites

From ten favourites and playlists on the page, a box says **filter by name**. Type part of a name and only the favourites and playlists with it in their name stay, whatever the capital letters and accents: `cafe` finds `Café` and `strasse` finds `Straße`. When nothing matches the page says so and offers **Clear the filter**. Filtering changes no number: `play --favourite 7` is the seventh favourite in `sonostune favourites` whatever the window shows.

### Put it in the queue without stopping the music

```bash
sonostune play --favourite 2 --add      # at the end of the queue
sonostune play --playlist Friday --next # right after the track that plays now (not with shuffle on, see below)
```

Nothing is started or stopped: what plays carries on, and a speaker that was paused or stopped stays so. The queue is never emptied or replaced, the volume and the play mode (shuffle, repeat) are left alone, and nobody is asked. The answer says what went in, how many tracks, and which numbers they got in the queue (no numbers for `--next` while shuffle is on, see below). `--json` answers with the title, the room and the tracks and place it got (see [Scripts](scripts.md#putting-music-on-and-changing-the-queue)).

- **Only what can wait in the queue.** A playlist, an album, an artist or one song can. A radio station, a line-in, the TV and any other single stream can't: they play now or not at all. `--add` and `--next` say so before anything is changed, and the way to play it is to leave the flag out. `--add` and `--next` can't be used with `--queue`, `--yes`, `--shuffle` or each other.
- **`--next` and a speaker that doesn't play from its queue** (radio, the TV, a line-in). No track is next then, so the list goes to the end and the answer says it won't play until you play the queue. Nothing is started.
- **`--next` and a track number that can't be read.** When the speaker does play from its queue but doesn't say which track, we can't tell what "right after" is. Nothing is added, and the answer says so and that `--add` puts it at the end. The window says the same without the flag: it names the add to the queue action.
- **`--next` and shuffle.** With shuffle on, the speaker picks the next track by itself, and a speaker with shuffle on may put the list at the end of the queue (an Arc Ultra did). So the answer says how many tracks went in and that they can come at any moment, and names no place (`position` is null in `--json`). Shuffle stays on.
- **`--next` after the last track** is the end of the queue.
- **A room that plays together with another room** has no queue of its own, so the tracks go into the queue of the room that leads the group, and the other room's queue is not touched. The command says so first ("Using Kitchen's queue, because Living Room plays together with Kitchen."). The window and the phone do the same.
- **When something goes wrong.** The queue is counted before and after. If the speaker says no and the count is the same, nothing went in and you can try again. If the count went up, the message says how many more tracks the queue holds, that this may be all of it or only part, and to look at the queue first, so it isn't added twice. If the answer was lost and the queue can't be counted, it says it can't tell, with the same advice. If the speaker says yes but the count doesn't grow, we say that too (a list from a music service can take a moment to show).
- **The window and the phone** show a quiet **queue** word beside **play** on each favourite that can wait in the queue. A tap on it opens **play next** and **add to the queue** under that favourite; a second tap closes them, and one favourite is open at a time. While an add is on its way the two actions are dimmed, so a double tap adds once, and the row closes when the speaker has answered (when it failed, the row stays open so you can try again). A radio station has no queue word. A tap on **play** does what it always did.

Not tried on a real speaker yet. The request puts the list at a track number (the end is number 0); the tests run against a fake speaker.

If the speaker refuses (a music service that needs signing in again, say), open the Sonos app, sign in there and try again.

## Music from a NAS or media server

If you keep your music on a NAS (a storage box on your network) or on a computer that shares it with a media server app (Synology, minidlna, Plex, Jellyfin), sonostune can browse it and put an album on the speaker. There is nothing to sign in to: it uses the media sharing those servers already offer on your home network (often called DLNA or UPnP; look for "media server" in the settings). The speaker fetches the songs from the server itself, so you can close sonostune once the songs are in the queue.

```bash
sonostune library                          # the servers it finds, numbered
sonostune library 1                        # the top of the first one
sonostune library Synology Music/Beatles   # folders by name, or by the numbers in the list
sonostune library 1 Music/2/1 --play       # play that album: it replaces the queue (asks first if the queue holds songs)
sonostune library 1 Music/2/1 --add        # or put it at the end of the queue and leave what plays alone
sonostune library 1 --id 57              # a folder by its own id instead of a path (--json shows the ids)
```

A path is the folder names or numbers with a `/` between them. A name with a slash in it, like AC/DC, works too. An artist plays all its albums in the order the server lists them, up to 500 songs. A single song with `--play` is pointed at directly and leaves the queue alone; `--add` puts it at the end of the queue. `--yes` skips the question about replacing the queue, and a room that follows another room plays through the room that leads the group.

Video and pictures are left out, and we say how many. So are songs whose address is on another machine than the server: a server that writes its own name in song addresses is fine (we look the name up), but if it gives another machine's address we say so and what to check (its network or base address setting). A request to a server gives up after 10 seconds, finding servers after about 30 and collecting the songs of one folder after about 60; we say what to do then (pick a smaller folder, such as one album). If no server turns up, turn on media sharing in your NAS settings and check that this computer is on the same network. A server that asks for a password isn't supported.

The window has a **music library** section (under More, with **Expert settings** on; 0.5.1 called it music server and showed it without the switch, see [Expert settings](window.md#expert-settings)): **look for music**, open one, browse with the **back** button, and **play** or **add** on every album and song.

## The music library you set up in Sonos

If you added a shared folder to the Sonos app (on a computer or a NAS, under Settings, System, Music Library), the speaker keeps its own index of it. `sonostune library` lists it first, as **Sonos library on** your room, above the media servers on the network. It is one more source in the same command and the same window page, not a separate place.

```bash
sonostune library                                   # the Sonos library comes first when the room has one
sonostune library 1                                 # its groups: Artists, Album artists, Albums, Genres, Composers, Songs, Playlists
sonostune library 1 Albums                          # the albums, in pages
sonostune library 1 Albums --search "abbey road"    # only the albums with those words
sonostune library 1 --id "A:ALBUM/Abbey%20Road" --play   # play a result by its id
sonostune library 1 Albums/3 --add                  # the third album, at the end of the queue (the path is one argument)
sonostune library 1 --id "S://nas/music/Beatles/Abbey%20Road/01.mp3" --play   # a song by the id the list shows
```

**Playing.** An album, an artist, a genre or a playlist goes into the queue as one item that the speaker opens itself, so there is no limit of 500 songs and nothing is walked song by song. A room in a group plays through the room that leads the group, the volume ceiling and Undo work as they do for any other music, and replacing a queue that holds songs asks first. A single song is handed to the speaker with the details the speaker gave us. A song id (it starts with `S://`, as the list shows it) can be opened, played and added with `--id`: we ask the speaker for that one song and play what it answers, with the same question and checks as a song picked by its path. An id the speaker does not know as a song is refused with a sentence that says to look at the list again.

**Searching.** `--search` works from a group (Albums, Artists and so on), not at the top and not inside one album or artist. The words are matched by the speaker. A search result is opened and played by its id, which the list shows, because it has no path. A search cannot be searched again, and the words can be up to 100 characters.

**Big libraries.** A list of the Sonos library is read in pages of 100, up to 2000 things and about 30 seconds. A music server on the network is read up to 2000 things, with no time limit. When a list is cut (too long, too slow for the Sonos library, or the speaker stops before its own count is reached), we say so, show how many there are and suggest `--search`. Playing the top, a whole group or a search result at once is refused with a sentence that says what to open first. `--id` only takes ids from this library (the top, the groups and things in them, and songs): an id from anywhere else, such as the speaker's queue or favourites, is refused before the speaker is asked.

**Numbers can shift.** When a room has a Sonos library, it is number 1 in the list and the media servers on the network move down by one. A script should use the server's name, not its number.

**Names in other languages.** The groups in a path have the name of your language (`Songs` is `Nummers` in Dutch), so a path with a group name in it only works in the language it was written in. Numbers (`1/6`) and `--id` work in every language.

**Groups.** A whole album is queued with the address of the room you browsed, and the room that leads the group plays it. This was not tried on a real group.

**No library, or one still being read.** With no library set up the Sonos library is not listed, and `sonostune library` says in one sentence that none is set up (and where to set one up). While the speaker is reading the shared folder it is listed with a note that the list can be short. We can only say so when the speaker tells us.

**Album art** comes from the speaker through the same safe path as the cover of what plays: only the speaker's own address, a size limit and a time limit. The window shows a small cover, or a plain square when there is none. The command line shows no pictures.

**Names from the speaker are data.** Odd characters, empty names, very long names and XML inside a name are cleaned or cut before they are shown. An empty name shows as "no name".

**The demo** has a small made-up library: twelve songs, four albums, three artists, three genres and one playlist. Browsing and searching work in `sonostune --demo library` (the demo window has no music section); playing says the demo makes no sound.

**Not tried on a real speaker yet.** This is built against fake answers in the shape the Sonos documentation and the open SoCo project describe. Playing a single song, the exact address the speaker takes for a whole album, search and the "still reading" note have not been tried on a real speaker.

## What's playing

`sonostune now` asks the speaker what it is playing, whatever the source: Spotify, radio, the TV, the speaker's queue or a file from this computer. It shows the title, artist and album when the speaker knows them, how far into the track it is, and the address of the album art.

```bash
sonostune now
sonostune pause          and sonostune resume
sonostune next           and sonostune previous (or prev)
sonostune seek 1:23      or seek 83, in seconds
```

A button a source doesn't have is refused with a sentence that says why. The TV input has no next track, and radio can't jump to a time. Everything comes from the speaker itself. No Spotify account or key is involved. The window shows the same at the top of the room: the album art, title, artist and album, where the source comes from, and a bar for how far along the track is. The card also says whether Trueplay is on, whether the room is muted and, when the speaker tells us, the sound quality of the file (for example "FLAC, 16-bit, 44.1 kHz"; nothing is shown when it doesn't say, which is common for radio and streaming services). On the TV input the same card shows the TV's sound format in big letters instead of a track, and a speaker that plays nothing shows a box with the same format and status. It has only the buttons that source supports, and clicking the bar jumps to that time. It updates at once when the speaker changes (see [Live updates](window.md#live-updates)). Album art comes from your speaker. The one exception is music from the Spotify app: when the speaker has no picture for it, the window fetches that one cover from Spotify's picture server (`https://i.scdn.co`, nothing else, no redirects), sends nothing about you or your speaker, and keeps the picture in memory only. `now` and `now --json` print the art address without its query (everything from the question mark on), so your account number never shows. The `art` field is for display only: a script can't fetch the picture from it. Art on the internet for any other source shows as a plain square. `now` and `--json` still show the speaker's art address, also when the cover came from Spotify.

## Pause everywhere

Leaving the house? One command pauses every room that plays, and another starts them again.

```bash
sonostune pause --all            every room that plays
sonostune resume --all           start again only what pause --all paused
```

A group is paused once, through the room that leads it. Rooms playing the TV are left alone, because a TV can't be paused. The same goes for a room that plays a line-in. They are said in the answer, and that is not a failure. `pause --all` remembers which rooms it paused, together with a number made from the source, title, artist and album, in `paused.txt` in your settings folder. That is how a later run, even from another terminal or after a restart, knows what to start. `resume --all` starts a room only when it is still paused with the same music. A room you started, changed or grouped since is left alone and forgotten, so nothing starts that you did not mean to. A room that could not be reached is kept for the next try. A pause older than a day is not resumed. If a room could not be reached or refused, the command says which and ends with a failing exit code, so a script notices. `--all` looks at every room of the house, so it can't be combined with `--room`. `--json` has fields for what happened to each room (see [For scripts](scripts.md)).

In the computer's window, **Pause everywhere** is in the menu under the room's name at the top (the one that also switches room) and at the bottom of the Rooms tab. On a phone, **Pause everywhere** is at the top of the Rooms page, which opens from the room's name on Playing and from More. While some rooms wait, **resume what I paused** shows beside it, also when the rooms were paused from the command line.

## Announce something, and put the music back

Dinner is ready, or the doorbell rang. One command plays it and puts everything back.

```bash
sonostune say "Dinner is ready" --all     say it in every room
sonostune say "Dinner is ready"           say it in this room (and the group it plays with)
sonostune announce doorbell.mp3 --volume 45   play a sound file at volume 45
```

**What comes back.** Music from the queue goes back to the same track and the same place in it. A radio station starts again. TV sound comes back as TV sound. A room that was paused stays paused. Every room that heard it gets its own volume back, also when you used `--volume`. A group is never taken apart: it hears the announcement through the room that leads it, and `--all` plays once per group. If a room left its group while the announcement played, it joins again.

**Every way out.** It puts things back when the sound ends, when you press Ctrl-C, when the speaker says no, when the speaker never asks for the file (the firewall hint comes with it), when the sound runs longer than 2 minutes (it is stopped), and when something inside sonostune breaks. If a room is not back, the command says which room and what to do, and ends with a failing exit code. If something else started on a room while the announcement played (from the Sonos app, say), we stop waiting at once, leave that room alone and say so. A volume someone changed meanwhile is left as it is. In the window, the volume, fade and profile buttons are greyed out while an announcement plays and come back when the room is put back. It is never louder than you asked: if a room is above `--volume` and its volume can't be read or lowered, nothing plays there and the command says so.

**If sonostune is killed halfway.** A note in your settings folder keeps the volume before and what played: the address of the TV, a line-in or the queue, the track and the place in it. The next command puts back what is still ours, like after a measurement. The note never holds the speaker's own description of the music, because that can carry account details. So a radio station or a music service can't be started again from the note. The next start says what was playing and asks you to start it in the Sonos app.

**The voice.** `say` uses the voice of the computer: `say` on a Mac, the speech built into Windows (through PowerShell), and espeak-ng, espeak or flite on Linux. If none is there, we say what to install, and `announce` with a recording works anywhere. The text goes to the voice program in a file, never inside a command. A message can have 1000 characters. We have not tried the Windows and Linux voices on real computers yet. The Android app uses the phone's own text to speech engine, writes the message to a sound file in its own folder and plays that from the phone, the same way. It has no way to pick a sound file yet.

`--all` looks at every room, so it can't be combined with `--room`. `--json` gives `ok`, `message`, `heard`, `stopped`, `failed` and `problems` (see [For scripts](scripts.md)).

## What played: a history you can search

sonostune can keep a list of what each room played and when, also the songs a radio station played. It is off until you turn it on, and it stays on this computer. Nothing is sent anywhere and no account is needed.

```bash
sonostune history on                  start keeping it
sonostune history                     the newest 20 (--limit 50, or 0 for all)
sonostune history miles blue          only entries with every word, in any case (also: history search miles blue)
sonostune history export plays.csv    save everything to a new file for a spreadsheet
sonostune history record              keep what this room plays, until Ctrl-C
sonostune history off                 stop keeping it, at once. What was kept stays
sonostune history clear               empty it for good
```

**It only sees what plays while sonostune runs.** The window keeps it while it is open. Without the window, run `history record` in a terminal. Music that plays while neither runs is not in the list. `history record` follows one room and keeps only its own music. In a group, run it for the room that leads, or use the window, which follows the leader.

A line is kept when a room starts a new song while it plays. A pause and a resume of the same song is one line. The TV and a line-in have no song, so they are not kept. Each line holds the time, the room, the title, the artist and the album. For a radio station the album holds the station's name, and the title and artist are what the station says it plays now. A station that doesn't say keeps its name alone. We never keep the address of the music, anything from the speaker's notices or anything from your account. A title that is itself an address is dropped.

The list lives in `history.txt` in your settings folder (readable only by you on macOS and Linux), and `history-on` there is the switch. It holds at most about 1 MB, which is a few thousand songs. When it is full the oldest lines go first. `history off` takes effect at the next song, in the window and in `record` alike. The window has a **history** part at the bottom with the switch, a search box, the newest 30 matches and **Empty the history**. It asks once before it empties.

`export` writes a CSV file with the columns `time` (UTC), `room`, `source`, `title`, `artist` and `album`, newest first. It starts with a byte order mark so a spreadsheet program reads accents right. Only you can read the file on macOS and Linux. It never replaces a file that is there, and a save that fails leaves no half file behind. A title that starts with `=`, `+`, `-` or `@` gets a quote mark in front so a spreadsheet doesn't read it as a formula.
