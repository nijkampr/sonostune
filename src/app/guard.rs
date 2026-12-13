//! A speaker that only does what it is told while the device at its address is still the room we mean.
//!
//! Two speakers can swap addresses (a router that restarts hands them out again). The background service keeps a room's
//! address for days, so a write could land in the wrong room. Every room of the service gets its speaker through this: a
//! change goes through only when the address answered as the room not long ago (`confirm_for`), and is asked again when
//! that is longer ago. A read is let through, unless the address is known to belong to another speaker now.
//!
//! Idle looks cost nothing: only a change asks. The put-back when a loop ends is a change, so it asks too. The
//! window that is left is `confirm_for`: a swap in the few seconds after the last answer is not seen until the next one.

use std::sync::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::ports::{Device, Identity, Speaker};
use crate::domain::{AudioFormat, Media, NowPlaying, Player, Setting, State, Value};
use crate::domain::library::Page;
use crate::i18n::msg;
use crate::R;

/// How long an answer counts for a change, in the real service.
pub const CONFIRM_FOR: Duration = Duration::from_secs(5);

pub struct Guarded {
    inner: Arc<dyn Device>,
    confirm_for: Duration,
    seen: Mutex<Option<(Instant, Identity)>>,
}

impl Guarded {
    pub fn new(inner: Arc<dyn Device>, confirm_for: Duration) -> Guarded {
        Guarded { inner, confirm_for, seen: Mutex::new(None) }
    }

    /// Ask the device now, and keep the answer.
    pub fn check(&self) -> Identity {
        let now = self.inner.identity();
        *self.seen.lock().unwrap() = Some((Instant::now(), now));
        now
    }

    /// The last answer. None: it was never asked.
    pub fn last(&self) -> Option<Identity> {
        self.seen.lock().unwrap().map(|(_, i)| i)
    }

    /// Is a change allowed now? Asks when the last answer is older than `confirm_for`.
    fn may_write(&self) -> R<()> {
        let kept = *self.seen.lock().unwrap();
        let now = match kept {
            Some((at, Identity::Same)) if at.elapsed() < self.confirm_for => Identity::Same,
            _ => self.check(),
        };
        let room = crate::domain::now::clean_text(&self.inner.player().room);
        match now {
            Identity::Same => Ok(()),
            Identity::Other => Err(msg!("guard-other-speaker", room = room.as_str(), address = self.inner.player().address.as_str()).into()),
            Identity::Silent => Err(msg!("guard-not-confirmed", room = room.as_str()).into()),
        }
    }

    /// A read is refused only when the address is known to belong to another speaker.
    fn may_read(&self) -> R<()> {
        if self.last() == Some(Identity::Other) {
            let room = crate::domain::now::clean_text(&self.inner.player().room);
            return Err(msg!("guard-other-speaker", room = room.as_str(), address = self.inner.player().address.as_str()).into());
        }
        Ok(())
    }
}

impl Speaker for Guarded {
    fn player(&self) -> &Player { self.inner.player() }
    fn read(&self) -> R<State> { self.may_read()?; self.inner.read() }
    fn write(&self, s: Setting, v: Value) -> R<()> { self.may_write()?; self.inner.write(s, v) }
    fn software(&self) -> Option<String> { self.inner.software() }
    fn input_format(&self) -> R<AudioFormat> { self.may_read()?; self.inner.input_format() }
    fn has_line_in(&self) -> Option<bool> { self.inner.has_line_in() }
    fn has_fixed_volume(&self) -> Option<bool> { self.inner.has_fixed_volume() }
    fn last_known_fixed(&self) -> Option<bool> { self.inner.last_known_fixed() }
    fn media(&self) -> R<Media> { self.may_read()?; self.inner.media() }
    fn set_media(&self, m: &Media) -> R<()> { self.may_write()?; self.inner.set_media(m) }
    fn play_url(&self, u: &str, t: &str) -> R<()> { self.may_write()?; self.inner.play_url(u, t) }
    fn play_web(&self, u: &str, t: &str, live: bool) -> R<()> { self.may_write()?; self.inner.play_web(u, t, live) }
    fn play(&self) -> R<()> { self.may_write()?; self.inner.play() }
    fn resume(&self) -> R<()> { self.may_write()?; self.inner.resume() }
    fn stop(&self) -> R<()> { self.may_write()?; self.inner.stop() }
    fn transport(&self) -> R<String> { self.may_read()?; self.inner.transport() }
    fn now_playing(&self) -> R<NowPlaying> { self.may_read()?; self.inner.now_playing() }
    fn pause(&self) -> R<()> { self.may_write()?; self.inner.pause() }
    fn next(&self) -> R<()> { self.may_write()?; self.inner.next() }
    fn previous(&self) -> R<()> { self.may_write()?; self.inner.previous() }
    fn seek(&self, to: Duration) -> R<()> { self.may_write()?; self.inner.seek(to) }
    fn seek_track(&self, n: usize) -> R<()> { self.may_write()?; self.inner.seek_track(n) }
    fn grouped_with(&self) -> R<Vec<String>> { self.may_read()?; self.inner.grouped_with() }
    fn coordinator_of(&self, uuid: &str) -> R<String> { self.may_read()?; self.inner.coordinator_of(uuid) }
    fn layout_rooms(&self) -> R<Vec<Player>> { self.inner.layout_rooms() }
    fn identify(&self, a: &str) -> R<String> { self.inner.identify(a) }
    fn identity(&self) -> Identity { self.check() }
    fn join(&self, c: &str) -> R<()> { self.may_write()?; self.inner.join(c) }
    fn leave(&self) -> R<()> { self.may_write()?; self.inner.leave() }
    fn room_volume(&self, r: &Player) -> R<i64> { self.inner.room_volume(r) }
    fn room_has_fixed_volume(&self, r: &Player) -> Option<bool> { self.inner.room_has_fixed_volume(r) }
    fn room_last_known_fixed(&self, r: &Player) -> Option<bool> { self.inner.room_last_known_fixed(r) }
    fn set_room_volume(&self, r: &Player, v: i64) -> R<()> { self.may_write()?; self.inner.set_room_volume(r, v) }
    fn group_volume(&self, l: &Player) -> R<i64> { self.inner.group_volume(l) }
    fn snapshot_group_volume(&self, l: &Player) -> R<()> { self.may_write()?; self.inner.snapshot_group_volume(l) }
    fn set_group_volume(&self, l: &Player, v: i64) -> R<()> { self.may_write()?; self.inner.set_group_volume(l, v) }
    fn step_room_volume(&self, r: &Player, d: i64) -> R<i64> { self.may_write()?; self.inner.step_room_volume(r, d) }
    fn step_group_volume(&self, l: &Player, d: i64) -> R<i64> { self.may_write()?; self.inner.step_group_volume(l, d) }
    fn join_room(&self, r: &Player, c: &str) -> R<()> { self.may_write()?; self.inner.join_room(r, c) }
    fn leave_room(&self, r: &Player) -> R<()> { self.may_write()?; self.inner.leave_room(r) }
    fn hand_over(&self, l: &Player, n: &str) -> R<()> { self.may_write()?; self.inner.hand_over(l, n) }
    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> { self.may_write()?; self.inner.set_sleep_timer(after) }
    fn sleep_timer(&self) -> R<Option<Duration>> { self.may_read()?; self.inner.sleep_timer() }
    fn browse(&self, id: &str, start: usize, count: usize) -> R<Page> { self.inner.browse(id, start, count) }
    fn play_media(&self, item: &Media) -> R<()> { self.may_write()?; self.inner.play_media(item) }
}
