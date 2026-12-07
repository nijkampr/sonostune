//! A real speaker over UPnP/SOAP on port 1400.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::discovery::{coordinator_of, group_mates, satellites, topology};
use super::http::{soap, soap_error, Service, AVT, CONTENT, DEVICE, RENDER};
use super::library;
use super::now::{base_url, now_playing, plain as plain_button, plain_read, plain_sleep, plain_sleep_read};
use super::xml::{didl, escape, tag};
use crate::app::ports::Speaker;
use crate::domain::library::Page;
use crate::domain::now::{clean_text, clock_for_speaker};
use crate::domain::player::source_label;
use crate::domain::sleep;
use crate::domain::*;
use crate::R;

pub struct UpnpSpeaker {
    player: Player,
    /// What the room layout said about this room, and when we last asked. The
    /// layout is a large document and rarely changes, so it isn't fetched on every read.
    wired: Mutex<Option<(Instant, Layout)>>,
}

/// What we take from the room layout: the satellites and the other rooms in
/// the group (None for each when the layout doesn't list this speaker).
#[derive(Clone)]
struct Layout {
    wired: Option<Wired>,
    mates: Option<Vec<String>>,
}

impl Layout {
    fn of(layout: &str, uuid: &str) -> Layout {
        Layout { wired: satellites(layout, uuid), mates: group_mates(layout, uuid) }
    }
}

/// (a sub, surround speakers).
type Wired = (bool, bool);

/// How long a room layout is trusted before asking again.
const LAYOUT_FOR: Duration = Duration::from_secs(30);

impl UpnpSpeaker {
    pub fn new(player: Player) -> Self {
        UpnpSpeaker { player, wired: Mutex::new(None) }
    }

    /// The room layout, from the cache when it's recent.
    fn layout(&self) -> Layout {
        let mut cache = self.wired.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, known)) = &*cache {
            if at.elapsed() < LAYOUT_FOR {
                return known.clone();
            }
        }
        let known = match topology(&self.player.address) {
            Ok(l) => Layout::of(&l, &self.player.uuid),
            Err(_) => Layout { wired: None, mates: None },
        };
        *cache = Some((Instant::now(), known.clone()));
        known
    }

    /// The layout is out of date once the group changes.
    fn forget_layout(&self) {
        *self.wired.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn call(&self, svc: Service, action: &str, args: &str) -> R<String> {
        soap(&self.player.address, svc, action, args)
    }

    fn int(&self, svc: Service, action: &str, args: &str, want: &str) -> R<i64> {
        let b = self.call(svc, action, args)?;
        tag(&b, want).and_then(|v| v.trim().parse().ok()).ok_or_else(|| format!("no <{want}> in the {action} reply").into())
    }

    /// One of the GetEQ settings; None when this speaker doesn't have it.
    fn eq(&self, eqtype: &str) -> R<Option<i64>> {
        let r = self.int(RENDER, "GetEQ", &format!("<InstanceID>0</InstanceID><EQType>{eqtype}</EQType>"), "CurrentValue");
        absent_is_none(r)
    }

    fn set_eq(&self, eqtype: &str, v: i64) -> R<String> {
        self.call(RENDER, "SetEQ", &format!("<InstanceID>0</InstanceID><EQType>{eqtype}</EQType><DesiredValue>{v}</DesiredValue>"))
    }

    fn now_text(&self) -> R<String> {
        let b = self.call(AVT, "GetPositionInfo", "<InstanceID>0</InstanceID>")?;
        let meta = tag(&b, "TrackMetaData").unwrap_or_default();
        let title = clean_text(&tag(&meta, "dc:title").unwrap_or_default());
        let artist = clean_text(&tag(&meta, "dc:creator").or_else(|| tag(&meta, "r:streamContent")).unwrap_or_default());
        Ok(match (title.is_empty(), artist.is_empty()) {
            (false, false) => format!("{artist} · {title}"),
            (false, true) => title,
            _ => clean_text(&source_label(&tag(&b, "TrackURI").unwrap_or_default())),
        })
    }
}

/// A setting this speaker doesn't have (it answers a UPnP 401 or 402 fault)
/// becomes None. Anything else (a timeout, a refused connection, a 501, a
/// garbled reply) stays an error, so nobody ever shows, saves or undoes to a
/// 0 that really meant "couldn't ask".
fn absent_is_none<T>(r: R<T>) -> R<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if soap_error(e.as_ref()).is_some_and(|s| s.is_absent()) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A refused write in words a person can act on.
fn plain(setting: Setting, e: Box<dyn std::error::Error + Send + Sync>) -> Box<dyn std::error::Error + Send + Sync> {
    let Some(s) = soap_error(e.as_ref()) else { return e };
    let code = s.upnp.map(|c| format!(" (the speaker answered with error {c})")).unwrap_or_default();
    match (setting, s.upnp) {
        (Setting::Trueplay, Some(800)) => format!("{}{code}", setting.missing_hardware().unwrap_or_default()).into(),
        _ if s.is_absent() => {
            let why = setting.missing_hardware().unwrap_or_else(|| format!("this speaker has no {} setting", setting.name()));
            format!("{why}{code}").into()
        }
        _ => e,
    }
}

impl Speaker for UpnpSpeaker {
    fn player(&self) -> &Player {
        &self.player
    }

    fn read(&self) -> R<State> {
        let master = "<InstanceID>0</InstanceID><Channel>Master</Channel>";
        let zero = "<InstanceID>0</InstanceID>";
        let mut st = State { volume: self.int(RENDER, "GetVolume", master, "CurrentVolume")?, ..Default::default() };
        st.mute = absent_is_none(self.int(RENDER, "GetMute", master, "CurrentMute"))? == Some(1);
        st.bass = absent_is_none(self.int(RENDER, "GetBass", zero, "CurrentBass"))?.unwrap_or(0);
        st.treble = absent_is_none(self.int(RENDER, "GetTreble", zero, "CurrentTreble"))?.unwrap_or(0);
        st.loudness = absent_is_none(self.int(RENDER, "GetLoudness", master, "CurrentLoudness"))? == Some(1);
        let sub = self.eq("SubGain")?;
        let surround = self.eq("SurroundLevel")?;
        let height = self.eq("HeightChannelLevel")?;
        let night = self.eq("NightMode")?;
        let speech_on = self.eq("SpeechEnhanceEnabled")? == Some(1);
        let dialog = self.eq("DialogLevel")?.unwrap_or(0);
        st.sub = sub.unwrap_or(0);
        st.surround = surround.unwrap_or(0);
        st.height = height.unwrap_or(0);
        st.night = night == Some(1);
        st.speech = Speech::from_device(speech_on, dialog);

        // a sub or surrounds count when they're really there; the room layout
        // says so. Without a layout, a setting that answers is enough.
        let layout = self.layout();
        let (has_sub, has_surrounds) = layout.wired.unwrap_or((true, true));
        st.caps = Capabilities {
            sub: sub.is_some() && has_sub,
            surrounds: surround.is_some() && has_surrounds,
            height: height.is_some(),
            tv: night.is_some(),
        };

        if let Ok(b) = self.call(RENDER, "GetRoomCalibrationStatus", zero) {
            let avail = tag(&b, "RoomCalibrationAvailable").is_some_and(|v| v.trim() == "1");
            let on = tag(&b, "RoomCalibrationEnabled").is_some_and(|v| v.trim() == "1");
            st.trueplay = match (avail, on) {
                (false, _) => Trueplay::NotTuned,
                (true, true) => Trueplay::On,
                (true, false) => Trueplay::Off,
            };
        }
        st.format = self.input_format()?;
        let on_off = |b: R<String>, t: &str| b.ok().and_then(|b| tag(&b, t)).map(|v| v.trim().eq_ignore_ascii_case("on"));
        st.light = on_off(self.call(DEVICE, "GetLEDState", ""), "CurrentLEDState");
        st.lock = on_off(self.call(DEVICE, "GetButtonLockState", ""), "CurrentButtonLockState");
        st.grouped_with = layout.mates.unwrap_or_default();
        st.transport = self.transport().unwrap_or_default();
        st.now = self.now_text().unwrap_or_default();
        Ok(st)
    }

    fn write(&self, setting: Setting, value: Value) -> R<()> {
        let uuid = &self.player.uuid;
        let on = |b: bool| if b { "On" } else { "Off" };
        let r = match (setting, value) {
            (Setting::Volume, Value::Level(v)) => self.call(
                RENDER,
                "SetVolume",
                &format!("<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredVolume>{v}</DesiredVolume>"),
            ),
            (Setting::Bass, Value::Level(v)) => {
                self.call(RENDER, "SetBass", &format!("<InstanceID>0</InstanceID><DesiredBass>{v}</DesiredBass>"))
            }
            (Setting::Treble, Value::Level(v)) => {
                self.call(RENDER, "SetTreble", &format!("<InstanceID>0</InstanceID><DesiredTreble>{v}</DesiredTreble>"))
            }
            (Setting::Loudness, Value::On(b)) => self.call(
                RENDER,
                "SetLoudness",
                &format!("<InstanceID>0</InstanceID><Channel>Master</Channel><DesiredLoudness>{}</DesiredLoudness>", b as u8),
            ),
            (Setting::Sub, Value::Level(v)) => self.set_eq("SubGain", v),
            (Setting::Surround, Value::Level(v)) => self.set_eq("SurroundLevel", v),
            (Setting::Height, Value::Level(v)) => self.set_eq("HeightChannelLevel", v),
            (Setting::Night, Value::On(b)) => self.set_eq("NightMode", b as i64),
            (Setting::Speech, Value::Speech(s)) => match s.dialog_level() {
                None => self.set_eq("SpeechEnhanceEnabled", 0),
                Some(level) => self.set_eq("DialogLevel", level).and_then(|_| self.set_eq("SpeechEnhanceEnabled", 1)),
            },
            (Setting::Light, Value::On(b)) => {
                self.call(DEVICE, "SetLEDState", &format!("<DesiredLEDState>{}</DesiredLEDState>", on(b)))
            }
            (Setting::Lock, Value::On(b)) => self.call(
                DEVICE,
                "SetButtonLockState",
                &format!("<DesiredButtonLockState>{}</DesiredButtonLockState>", on(b)),
            ),
            (Setting::Trueplay, Value::On(b)) => self.call(
                RENDER,
                "SetRoomCalibrationStatus",
                &format!("<InstanceID>0</InstanceID><RoomCalibrationEnabled>{}</RoomCalibrationEnabled>", b as u8),
            ),
            (Setting::TvVolume, Value::TvVolume(None)) => {
                self.call(DEVICE, "SetUseAutoplayVolume", &format!("<UseVolume>0</UseVolume><Source>{uuid}</Source>"))
            }
            (Setting::TvVolume, Value::TvVolume(Some(v))) => self
                .call(DEVICE, "SetAutoplayVolume", &format!("<Volume>{v}</Volume><Source>{uuid}</Source>"))
                .and_then(|_| self.call(DEVICE, "SetUseAutoplayVolume", &format!("<UseVolume>1</UseVolume><Source>{uuid}</Source>"))),
            (s, v) => return Err(format!("{} can't be set to {}", s.name(), v.text()).into()),
        };
        r.map(|_| ()).map_err(|e| plain(setting, e))
    }

    fn input_format(&self) -> R<AudioFormat> {
        let zi = self.call(DEVICE, "GetZoneInfo", "")?;
        Ok(AudioFormat(tag(&zi, "HTAudioIn").and_then(|v| v.trim().parse().ok()).unwrap_or(0)))
    }

    fn media(&self) -> R<Media> {
        let b = self.call(AVT, "GetMediaInfo", "<InstanceID>0</InstanceID>")?;
        Ok(Media { uri: tag(&b, "CurrentURI").unwrap_or_default(), meta: tag(&b, "CurrentURIMetaData").unwrap_or_default() })
    }

    fn set_media(&self, m: &Media) -> R<()> {
        self.call(
            AVT,
            "SetAVTransportURI",
            &format!(
                "<InstanceID>0</InstanceID><CurrentURI>{}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>",
                escape(&m.uri),
                escape(&m.meta)
            ),
        )?;
        Ok(())
    }

    fn play_url(&self, url: &str, title: &str) -> R<()> {
        self.set_media(&Media { uri: url.into(), meta: didl(title) })?;
        self.play()
    }

    fn play(&self) -> R<()> {
        self.call(AVT, "Play", "<InstanceID>0</InstanceID><Speed>1</Speed>")?;
        Ok(())
    }

    fn resume(&self) -> R<()> {
        self.play().map_err(plain_button)
    }

    fn stop(&self) -> R<()> {
        self.call(AVT, "Stop", "<InstanceID>0</InstanceID>")?;
        Ok(())
    }

    fn transport(&self) -> R<String> {
        let b = self.call(AVT, "GetTransportInfo", "<InstanceID>0</InstanceID>")?;
        Ok(tag(&b, "CurrentTransportState").unwrap_or_default())
    }

    fn now_playing(&self) -> R<NowPlaying> {
        let zero = "<InstanceID>0</InstanceID>";
        let read = || -> R<NowPlaying> {
            let position = self.call(AVT, "GetPositionInfo", zero)?;
            let transport = self.transport()?;
            let media = self.call(AVT, "GetMediaInfo", zero)?;
            Ok(now_playing(&position, &transport, &media, &base_url(&self.player.address)))
        };
        read().map_err(plain_read)
    }

    fn pause(&self) -> R<()> {
        self.call(AVT, "Pause", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(plain_button)
    }

    fn next(&self) -> R<()> {
        self.call(AVT, "Next", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(plain_button)
    }

    fn previous(&self) -> R<()> {
        self.call(AVT, "Previous", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(plain_button)
    }

    fn seek(&self, to: Duration) -> R<()> {
        let args = format!("<InstanceID>0</InstanceID><Unit>REL_TIME</Unit><Target>{}</Target>", clock_for_speaker(to));
        self.call(AVT, "Seek", &args).map(|_| ()).map_err(plain_button)
    }

    fn set_sleep_timer(&self, after: Option<Duration>) -> R<()> {
        let wanted = after.map(sleep::for_speaker).unwrap_or_default();
        let args = format!("<InstanceID>0</InstanceID><NewSleepTimerDuration>{wanted}</NewSleepTimerDuration>");
        self.call(AVT, "ConfigureSleepTimer", &args).map(|_| ()).map_err(plain_sleep)
    }

    fn sleep_timer(&self) -> R<Option<Duration>> {
        let read = || -> R<Option<Duration>> {
            let b = self.call(AVT, "GetRemainingSleepTimerDuration", "<InstanceID>0</InstanceID>")?;
            let left = tag(&b, "RemainingSleepTimerDuration").ok_or("no <RemainingSleepTimerDuration> in the GetRemainingSleepTimerDuration reply")?;
            Ok(sleep::from_speaker(&left))
        };
        read().map_err(plain_sleep_read)
    }

    fn browse(&self, id: &str, start: usize, count: usize) -> R<Page> {
        let args = format!(
            "<ObjectID>{}</ObjectID><BrowseFlag>BrowseDirectChildren</BrowseFlag><Filter>{}</Filter><StartingIndex>{start}</StartingIndex><RequestedCount>{count}</RequestedCount><SortCriteria></SortCriteria>",
            escape(id),
            library::FILTER
        );
        let body = self.call(CONTENT, "Browse", &args).map_err(library::plain_list)?;
        library::page(&body)
    }

    fn play_media(&self, item: &Media) -> R<()> {
        self.set_media(item).and_then(|_| self.play()).map_err(library::plain_play)
    }

    fn clear_queue(&self) -> R<()> {
        self.call(AVT, "RemoveAllTracksFromQueue", "<InstanceID>0</InstanceID>").map(|_| ()).map_err(library::plain_play)
    }

    fn add_to_queue(&self, item: &Media) -> R<()> {
        let args = format!(
            "<InstanceID>0</InstanceID><EnqueuedURI>{}</EnqueuedURI><EnqueuedURIMetaData>{}</EnqueuedURIMetaData><DesiredFirstTrackNumberEnqueued>0</DesiredFirstTrackNumberEnqueued><EnqueueAsNext>0</EnqueueAsNext>",
            escape(&item.uri),
            escape(&item.meta)
        );
        self.call(AVT, "AddURIToQueue", &args).map(|_| ()).map_err(library::plain_play)
    }

    fn grouped_with(&self) -> R<Vec<String>> {
        let layout = topology(&self.player.address)?;
        group_mates(&layout, &self.player.uuid).ok_or_else(|| "this speaker is not in the room layout".into())
    }

    fn coordinator_of(&self, uuid: &str) -> R<String> {
        let layout = topology(&self.player.address)?;
        coordinator_of(&layout, uuid).ok_or_else(|| "that speaker is not in the room layout".into())
    }

    fn join(&self, coordinator_uuid: &str) -> R<()> {
        let r = self.set_media(&Media { uri: format!("x-rincon:{coordinator_uuid}"), meta: String::new() });
        self.forget_layout();
        r
    }

    fn leave(&self) -> R<()> {
        let r = self.call(AVT, "BecomeCoordinatorOfStandaloneGroup", "<InstanceID>0</InstanceID>");
        self.forget_layout();
        r.map(|_| ())
    }
}
