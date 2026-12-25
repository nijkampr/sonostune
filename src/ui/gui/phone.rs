//! The phone shell: which screen the window shows, and what is on it, decided from numbers so it can be
//! tested without drawing anything. `panel.rs` draws what this says.
//!
//! The layout follows the width of the window, not the kind of computer: under [PHONE_MAX_WIDTH] points
//! (a phone upright, or a narrow window on a computer) the window shows one screen at a time; wider, it
//! shows the whole column as always. The screen the person is on is kept in [Nav], which never looks at the
//! width, so turning the phone to landscape and back leaves them where they were.

use std::sync::atomic::{AtomicU32, Ordering};

use eframe::egui;

use crate::domain::{Capabilities, Setting};

/// Narrower than this (in points, which are dp on a phone) is the phone layout. The window on a computer opens
/// wider than this, so it keeps the whole column.
pub const PHONE_MAX_WIDTH: f32 = 600.0;

/// The smallest thing a finger should have to hit, in points (dp on a phone).
pub const TOUCH: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    /// The whole column, as on a computer.
    Wide,
    /// One room, one screen at a time.
    Phone,
}

pub fn shell_for(width: f32) -> Shell {
    // a width we can't read (NaN) gets the whole column, which works at any size
    if width < PHONE_MAX_WIDTH {
        Shell::Phone
    } else {
        Shell::Wide
    }
}

/// The shell for a window `width` by `height` points. On a computer only the width counts. On a touch screen (Android) the shorter side counts: a phone
/// held sideways is wide and short, and the computer's window would give its whole height to the player, so it keeps the phone's screens. A tablet,
/// 600 points or more on both sides, gets the computer's window (with controls for a finger).
pub fn shell_by_size(width: f32, height: f32, touch: bool) -> Shell {
    if touch && height < PHONE_MAX_WIDTH {
        return Shell::Phone;
    }
    shell_for(width)
}

/// [shell_by_size] for the window `ctx` draws in, on this device.
pub fn shell_in(ctx: &egui::Context) -> Shell {
    let r = ctx.content_rect();
    shell_by_size(r.width(), r.height(), touch_device())
}

/// Is the phone's page held sideways: wide and not tall (more than 6 to 5)? Then Playing is the strip, not the tall page, so the transport and the
/// volume are in the first screenful. A portrait page, and a window that is not the phone's, are not.
pub fn sideways(ctx: &egui::Context) -> bool {
    let r = ctx.content_rect();
    shell_in(ctx) == Shell::Phone && r.width() > r.height() * 1.2
}

/// The screens of one room on a phone. The list of rooms before a room is chosen is not one of them: it is the same page as on a
/// computer, and has no bar at the bottom (`Leave::SwitchRoom`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// Now playing, volume, profiles, undo.
    #[default]
    Playing,
    /// Bass, treble and the rest of the sound.
    Sound,
    /// The sleep timer: the same lengths as the computer, and off, and the fade by hand.
    Sleep,
    /// Everything that has no place of its own in the bar: the list of the pages below.
    More,
    /// The queue: the tracks, tap one to play it, take one out. Opened from Playing.
    Queue,
    /// The rooms: switch room, play together, move the music, pause everywhere, the volume of each room. Opened from the room's name and from More.
    Rooms,
    /// Under More: the speaker's favourites, one tap plays.
    Favourites,
    /// Under More: the alarms, the list, on or off, and a new one.
    Alarms,
    /// Under More: automatic profiles and the clock rules.
    Automatic,
    /// Under More: measuring the room. The seats and the blind test are rows inside it.
    Measure,
    /// Under More: the language of the app, by its own name.
    Language,
    /// Under More: the report on the network and the speakers, to copy when asking for help.
    Check,
    /// Under More: save a backup of the whole system with the phone's file picker, and put one back (#280).
    Backup,
    /// Under More: a spoken message in the room. It plays out loud, and only from its button.
    Say,
    /// Under Measure the room: the same room at different seats.
    Seats,
    /// Under Measure the room: which of two sounds is better, without knowing which is which.
    Blind,
}

/// The four places of the bar at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Playing,
    Sound,
    Sleep,
    More,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Playing, Tab::Sound, Tab::Sleep, Tab::More];

    /// The screen a tap on this place opens.
    pub fn screen(self) -> Screen {
        match self {
            Tab::Playing => Screen::Playing,
            Tab::Sound => Screen::Sound,
            Tab::Sleep => Screen::Sleep,
            Tab::More => Screen::More,
        }
    }

    /// The word on the bar and what a screen reader says, and the hover text.
    pub fn labels(self) -> (String, String) {
        use crate::i18n::msg;
        match self {
            Tab::Playing => (msg!("window-phone-playing"), msg!("window-phone-playing-tip")),
            Tab::Sound => (msg!("window-phone-sound"), msg!("window-phone-sound-tip")),
            Tab::Sleep => (msg!("window-sleep"), msg!("window-phone-sleep-tip")),
            Tab::More => (msg!("window-phone-more"), msg!("window-phone-more-tip")),
        }
    }
}

impl Screen {
    /// The place of the bar this screen belongs to: the queue is a page on top of Playing, the rest under More.
    pub fn tab(self) -> Tab {
        match self {
            Screen::Playing | Screen::Queue => Tab::Playing,
            Screen::Sound => Tab::Sound,
            Screen::Sleep => Tab::Sleep,
            Screen::More | Screen::Rooms | Screen::Favourites | Screen::Alarms | Screen::Automatic | Screen::Measure | Screen::Language | Screen::Check | Screen::Backup | Screen::Say | Screen::Seats | Screen::Blind => Tab::More,
        }
    }

    /// Does the window keep this page's way back and heading at the top while the page scrolls under them? Every page but Playing, which has
    /// no heading, and Sound and the queue, which keep theirs in their own way.
    pub fn fixed_heading(self) -> bool {
        !matches!(self, Screen::Playing | Screen::Sound | Screen::Queue)
    }

    /// Where Back goes from here, or None where Back leaves the app: a page under More goes back to More, everything else to Playing.
    /// This is where a page goes back to when nothing says where it was opened from (see [Screen::back_from]).
    pub fn back_to(self) -> Option<Screen> {
        match self {
            Screen::Playing => None,
            Screen::Sound | Screen::Sleep | Screen::More | Screen::Queue => Some(Screen::Playing),
            Screen::Rooms | Screen::Favourites | Screen::Alarms | Screen::Automatic | Screen::Measure | Screen::Language | Screen::Check | Screen::Backup | Screen::Say => Some(Screen::More),
            Screen::Seats | Screen::Blind => Some(Screen::Measure),
        }
    }

    /// Where Back goes from here when the page was opened from `from`: the list of rooms opened by the room's name goes back to
    /// Playing, where it was opened, and not to More, where it was not.
    pub fn back_from(self, from: Option<Screen>) -> Option<Screen> {
        match (self, from) {
            (Screen::Rooms, Some(Screen::Playing)) => Some(Screen::Playing),
            _ => self.back_to(),
        }
    }

    /// Does the page have a way back of its own at the top, next to its heading? The pages under More and the queue do. The places of the
    /// bar do not: the bar is the way out of them.
    pub fn has_back_arrow(self) -> bool {
        !matches!(self, Screen::Playing | Screen::Sound | Screen::Sleep | Screen::More)
    }

    /// The name of the way back that leads to this page, for a screen reader: only the pages a way back leads to have one (see [Screen::back_to]).
    pub fn back_name(self) -> Option<String> {
        use crate::i18n::msg;
        match self {
            Screen::Playing => Some(msg!("window-phone-back-to-playing")),
            Screen::More => Some(msg!("window-phone-back-to-more")),
            Screen::Measure => Some(msg!("window-phone-back-to-measure")),
            _ => None,
        }
    }

    /// The name of the page, for its heading and for its row in More.
    pub fn title(self) -> String {
        use crate::i18n::msg;
        match self {
            Screen::Playing => msg!("window-phone-playing"),
            Screen::Sound => msg!("window-phone-sound"),
            Screen::Sleep => msg!("window-sleep"),
            Screen::More => msg!("window-phone-more"),
            Screen::Queue => msg!("window-phone-queue"),
            Screen::Rooms => msg!("window-phone-rooms"),
            Screen::Favourites => msg!("window-phone-favourites"),
            Screen::Alarms => msg!("window-phone-alarms"),
            Screen::Automatic => msg!("window-section-auto"),
            Screen::Measure => msg!("window-phone-measure"),
            Screen::Language => msg!("window-phone-language"),
            Screen::Check => msg!("window-check-title"),
            Screen::Backup => msg!("window-phone-backup"),
            Screen::Say => msg!("window-phone-say"),
            Screen::Seats => msg!("window-section-seats"),
            Screen::Blind => msg!("window-section-blind"),
        }
    }

    /// The hover text of its row in More.
    pub fn tip(self) -> String {
        use crate::i18n::msg;
        match self {
            Screen::Rooms => msg!("window-phone-rooms-tip"),
            Screen::Favourites => msg!("window-phone-favourites-tip"),
            Screen::Alarms => msg!("window-phone-alarms-tip"),
            Screen::Automatic => msg!("window-auto-switch-tip"),
            Screen::Measure => msg!("window-phone-measure-tip"),
            Screen::Queue => msg!("window-phone-queue-tip"),
            Screen::Language => msg!("window-phone-language-tip"),
            Screen::Check => msg!("window-check-open-tip"),
            Screen::Backup => msg!("window-phone-backup-tip"),
            Screen::Say => msg!("window-phone-say-tip"),
            Screen::Seats | Screen::Blind | Screen::Playing | Screen::Sound | Screen::Sleep | Screen::More => String::new(),
        }
    }
}

/// What this room has to offer on the phone's list of pages under More. Rooms and alarms are always there; the others are left out when
/// they would have nothing to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// The demo has no favourites.
    pub favourites: bool,
    /// The switch of automatic profiles, or the clock rules, has something to show (see [Running]).
    pub automatic: bool,
    /// This build can measure (the `measure` feature).
    pub measure: bool,
    /// The demo keeps no choice of language, as the computer's window does not either.
    pub language: bool,
    /// The phone has a file picker to save and read a backup (#280). A computer's narrow window has none, and the demo has no rooms to back up.
    pub backup: bool,
}

/// The screen a picture is asked for by name (`SONOSTUNE_SCREEN`, with `SONOSTUNE_SHOT`). "playing" is the default.
pub fn screen_named(name: &str) -> Option<Screen> {
    Some(match name {
        "sound" => Screen::Sound,
        "sleep" => Screen::Sleep,
        "more" => Screen::More,
        "queue" => Screen::Queue,
        "rooms" => Screen::Rooms,
        "favourites" => Screen::Favourites,
        "alarms" => Screen::Alarms,
        "automatic" => Screen::Automatic,
        "measure" => Screen::Measure,
        "language" => Screen::Language,
        "check" => Screen::Check,
        "backup" => Screen::Backup,
        "say" => Screen::Say,
        "seats" => Screen::Seats,
        "blind" => Screen::Blind,
        _ => return None,
    })
}

/// The groups of the list in More, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoreGroup {
    /// What belongs to the room: its rooms, alarms, favourites, a spoken message and the automatic profiles.
    Speaker,
    /// What belongs to the app: its language, and the check of the system.
    App,
    /// Measuring the room, with the seats and the blind test inside.
    Measure,
}

impl MoreGroup {
    /// The name over the group, for a screen reader too.
    pub fn name(self) -> String {
        use crate::i18n::msg;
        match self {
            MoreGroup::Speaker => msg!("window-phone-group-speaker"),
            MoreGroup::App => msg!("window-phone-group-app"),
            MoreGroup::Measure => msg!("window-phone-group-measure"),
        }
    }
}

/// The groups of More and the pages their rows open, in the order of the rows. A group with no row is left out.
pub fn more_groups(offer: Offer) -> Vec<(MoreGroup, Vec<Screen>)> {
    let mut speaker = vec![Screen::Rooms, Screen::Alarms];
    if offer.favourites {
        speaker.push(Screen::Favourites);
    }
    speaker.push(Screen::Say);
    if offer.automatic {
        speaker.push(Screen::Automatic);
    }
    let mut app = Vec::new();
    if offer.language {
        app.push(Screen::Language);
    }
    if offer.backup {
        app.push(Screen::Backup);
    }
    app.push(Screen::Check);
    let mut groups = vec![(MoreGroup::Speaker, speaker), (MoreGroup::App, app)];
    if offer.measure {
        groups.push((MoreGroup::Measure, vec![Screen::Measure]));
    }
    groups
}

/// The pages the rows of More open, in the order of the rows.
#[cfg(test)]
pub fn more_rows(offer: Offer) -> Vec<Screen> {
    more_groups(offer).into_iter().flat_map(|(_, rows)| rows).collect()
}

/// Does the speaker have to be there for this page? A row of the Speaker group that needs it is dimmed while the speaker is gone. Rooms is
/// the way to another room, so it stays. Language and the check have nothing to do with the speaker.
pub fn needs_speaker(screen: Screen) -> bool {
    matches!(screen, Screen::Alarms | Screen::Favourites | Screen::Say | Screen::Automatic | Screen::Measure | Screen::Backup)
}

/// What the rows of More know about the room, for the word at the right of each row.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The name of the room.
    pub room: String,
    /// How many alarms are on and how many there are, once they are read.
    pub alarms: Option<(usize, usize)>,
    /// How many automatic rules there are.
    pub rules: usize,
    /// The language, by its own name.
    pub language: String,
}

/// The word at the right of a row of More: what is behind it, or nothing.
pub fn more_value(screen: Screen, facts: &Facts) -> String {
    use crate::i18n::msg;
    match screen {
        Screen::Rooms => facts.room.clone(),
        Screen::Alarms => match facts.alarms {
            None => String::new(),
            Some((_, 0)) => msg!("window-phone-more-alarms-none"),
            Some((on, _)) => msg!("window-phone-more-alarms-on", count = (on as i64)),
        },
        Screen::Automatic if facts.rules > 0 => msg!("window-phone-more-rules", count = (facts.rules as i64)),
        Screen::Language => facts.language.clone(),
        _ => String::new(),
    }
}

/// Where the person is on the phone. It lives as long as the room's window and does not depend on the width.
#[derive(Clone, Copy, Debug, Default)]
pub struct Nav {
    screen: Screen,
    /// The screen the person opened this page from, for the pages that go back to where they were opened (see [Screen::back_from]).
    from: Option<Screen>,
}

impl Nav {
    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// Open a page from the one that is shown now.
    pub fn open(&mut self, screen: Screen) {
        if screen != self.screen {
            self.from = Some(self.screen);
        }
        self.screen = screen;
    }

    /// Start on a page, as when a picture is asked for it: nothing says where it was opened from.
    pub fn start_at(&mut self, screen: Screen) {
        self.screen = screen;
        self.from = None;
    }

    /// Where one page back is from here, or None on Playing.
    pub fn back_target(&self) -> Option<Screen> {
        self.screen.back_from(self.from)
    }

    /// A tap on the bar: the first page of that place, also from a page below it (the bar is the way back to More on a window
    /// that has no Back key).
    pub fn select(&mut self, tab: Tab) {
        self.screen = tab.screen();
        self.from = None;
    }

    /// One page back. False when there is none (Playing): the app leaves.
    pub fn back(&mut self) -> bool {
        match self.back_target() {
            Some(screen) => {
                self.screen = screen;
                self.from = None;
                true
            }
            None => false,
        }
    }
}

/// One block of a phone screen, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// All of Playing: the room's name and the queue, the cover, what plays, the transport, the volume and the profiles (`phone_playing`).
    Player,
    /// The body of [Screen::Rooms] (`phone_rooms`): the rooms, what can be done with them, and the volume of each room of a group.
    RoomsPage,
    /// The rows of [Screen::More].
    MoreList,
    /// The body of [Screen::Language].
    LanguageList,
    /// The body of [Screen::Check].
    CheckReport,
    /// The body of [Screen::Backup] (`phone_backup`): the two buttons, what is waiting, and the question before a restore.
    BackupPage,
    /// The body of [Screen::Say].
    SayForm,
    /// The rows inside [Screen::Measure] that open the seats and the blind test.
    MeasureRows,
    /// The body of [Screen::Seats].
    SeatsBody,
    /// The body of [Screen::Blind].
    BlindBody,
    /// The body of [Screen::Favourites].
    FavouritesList,
    /// The body of [Screen::Sleep].
    SleepTimer,
    /// The fade by hand, under the sleep timer.
    FadeByHand,
    /// The body of [Screen::Alarms].
    AlarmList,
    /// The body of [Screen::Queue].
    QueueList,
    /// The top of Sound: the four fixed profiles and your own, as the buttons of Playing.
    SoundProfiles,
    /// Under the sound: saving a profile, removing one, for a while, sharing and the NFC tag.
    YourProfiles,
    /// The last block of Sound: the volume ceiling and the limit of the volume keys.
    Limits,
    /// The switch for automatic profiles, shown while they are on or running: they change the speaker by themselves,
    /// so the phone must be able to turn them off.
    Automatic,
    /// Clock rules that run with the app closed (#88). Only where the phone can schedule alarms.
    Clock,
    Eq,
    Modes,
    /// The measurement: the button that starts one (#38), and while one runs its stop button, which must stay in reach.
    Measurement,
    /// What was done last, or what went wrong.
    Status,
}

/// What a phone screen shows. Playing a file or a folder from this computer, the folder queue and the web
/// link are not here on purpose: a phone has no files to play from (#34).
pub fn parts(screen: Screen, running: Running) -> &'static [Part] {
    use Part::*;
    // a measurement can start on a computer and the window then be made narrow: it must stay stoppable
    if running.measuring {
        return &[Measurement, Status];
    }
    match screen {
        Screen::Playing => &[Player],
        Screen::Queue => &[QueueList, Status],
        Screen::Sound => &[SoundProfiles, Eq, Modes, YourProfiles, Limits, Status],
        Screen::Sleep => &[SleepTimer, FadeByHand, Status],
        Screen::More => &[MoreList, Status],
        Screen::Rooms => &[Status, RoomsPage],
        Screen::Favourites => &[FavouritesList, Status],
        Screen::Alarms => &[AlarmList, Status],
        Screen::Automatic => &[Automatic, Clock, Status],
        Screen::Measure => &[Measurement, MeasureRows, Status],
        Screen::Language => &[LanguageList, Status],
        Screen::Check => &[CheckReport, Status],
        Screen::Backup => &[BackupPage, Status],
        Screen::Say => &[SayForm, Status],
        Screen::Seats => &[SeatsBody, Status],
        Screen::Blind => &[BlindBody, Status],
    }
}

/// Does Back do something on this screen? It closes a question or a menu that is open (`question`), on any screen. Else it goes a page back:
/// not on Playing (the app leaves), not on the wide window (it has no screens), and not while a measurement takes the window over (the
/// screen shows only that and its stop button, and the bar is gone): Back is then the phone's own.
pub fn can_go_back(shell: Shell, screen: Screen, running: Running, question: bool) -> bool {
    shell == Shell::Phone && (question || (!running.measuring && screen.back_to().is_some()))
}

/// What a press of Back did on one turn of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    /// No press came in.
    Nothing,
    /// It closes the question or the menu that is open, and the person stays on the page.
    CloseQuestion,
    /// It went one page back.
    Page,
}

/// One turn of the window for the phone's Back: tell `back` whether this screen has a page to go back to (or a question to close), and when
/// Back came in since the last turn, close the question when there is one, else go back a page. Nothing about the speaker is read here, so a
/// lost connection (the room screen keeps the last state it read and says the connection is gone) changes nothing about Back.
pub fn take_back(nav: &mut Nav, shell: Shell, running: Running, question: bool, ctx: Option<&eframe::egui::Context>) -> Back {
    super::back::set_can_go_back(can_go_back(shell, nav.screen(), running, question), ctx);
    if !super::back::take() {
        return Back::Nothing;
    }
    if question {
        return Back::CloseQuestion;
    }
    nav.back();
    Back::Page
}

/// What the window is doing to the speaker right now, which the phone screens must leave a way to stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Running {
    /// A measurement is on.
    pub measuring: bool,
    /// Automatic profiles are switched on, or their loop is still running.
    pub automatic: bool,
    /// The phone can run clock rules with the app closed (#88): the rules and the missed ones are shown.
    pub clock: bool,
}

/// The width of a box that shares a row with something else, so it never spills over a narrow screen: what is
/// left after `reserve`, at least 120 when there is room for that, and never more than the row.
pub fn field_width(available: f32, reserve: f32) -> f32 {
    (available - reserve).max(120.0).min(available.max(0.0))
}

/// Which sound sliders this speaker has. No sub, no sub slider; no surrounds, no surround slider.
pub fn eq_shown(caps: &Capabilities, setting: Setting) -> bool {
    match setting {
        Setting::Sub => caps.sub,
        Setting::Surround => caps.surrounds,
        Setting::Height => caps.height,
        Setting::Bass | Setting::Treble => true,
        _ => false,
    }
}

/// Room for a finger: every button, slider and box is at least [TOUCH] tall, with space between them.
pub fn touch_spacing(spacing: &mut egui::style::Spacing) {
    spacing.interact_size.y = spacing.interact_size.y.max(TOUCH);
    spacing.button_padding.x = spacing.button_padding.x.max(14.0);
    spacing.item_spacing.y = spacing.item_spacing.y.max(10.0);
}

/// Does the phone allow animations? Java says so when the window opens and when it comes back; a computer always does.
static ANIMATIONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The demo's banner left out of the phone's screens, to see them as on a real speaker (a picture, and the tests of the layout).
static PLAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_plain(on: bool) {
    PLAIN.store(on, Ordering::Relaxed);
}

/// A picture is made as on a touch screen (`SONOSTUNE_TOUCH`).
static TOUCH_PICTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_touch_picture(on: bool) {
    TOUCH_PICTURE.store(on, Ordering::Relaxed);
}

/// Is this a touch screen (Android), where a finger is the pointer and the window can be turned on its side?
pub fn touch_device() -> bool {
    cfg!(target_os = "android") || TOUCH_PICTURE.load(Ordering::Relaxed)
}

pub fn plain() -> bool {
    PLAIN.load(Ordering::Relaxed)
}

pub fn set_animations(on: bool) {
    ANIMATIONS.store(on, Ordering::Relaxed);
}

pub fn animations_on() -> bool {
    ANIMATIONS.load(Ordering::Relaxed)
}

/// The phone's text size setting (Android's `fontScale`, 1.0 is normal), as the bits of an f32. Java hands it
/// over when the window opens and again when it changes (the activity is kept, not restarted).
static TEXT_SCALE: AtomicU32 = AtomicU32::new(0);

pub fn set_text_scale(scale: f32) {
    TEXT_SCALE.store(scale.to_bits(), Ordering::Relaxed);
}

/// The text size setting as it is now (1.0 is normal), made sense of by [zoom_for].
#[cfg(feature = "measure")]
pub fn text_zoom_now() -> f32 {
    zoom_for(f32::from_bits(TEXT_SCALE.load(Ordering::Relaxed)))
}

/// From this text size the answers of a long page are often below the screen, and a page says so.
#[cfg(feature = "measure")]
pub const LARGE_TEXT: f32 = 1.3;

/// The text size setting as we follow it. Everything is drawn in points, so the layout grows with the text (see
/// [layout_zoom_for]) and the rest is made up in the text itself ([text_factor_for]). A setting we can't make sense of is
/// taken as normal, and a wild one is held to what a screen can hold.
pub fn zoom_for(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.8, 2.0)
    } else {
        1.0
    }
}

/// How far the layout grows with the text size: past this a 360 point phone would have too few points left for a slider.
pub const LAYOUT_ZOOM_MAX: f32 = 1.5;

/// The zoom of the layout for a text size setting: the setting, but never more than [LAYOUT_ZOOM_MAX].
pub fn layout_zoom_for(scale: f32) -> f32 {
    zoom_for(scale).min(LAYOUT_ZOOM_MAX)
}

/// What the text is made bigger by on top of the layout's zoom, so that layout and text together are the setting
/// (a setting of 2 is a layout of 1.5 and text 4/3 as big).
pub fn text_factor_for(scale: f32) -> f32 {
    zoom_for(scale) / layout_zoom_for(scale)
}

/// The text size a person asked for by hand (`SONOSTUNE_TEXT_SIZE`, for a picture of the largest text without a phone), as the setting
/// Android passes: a number from 0.8 to 2. Something that is not a number is not an answer; a number outside the range is held to it.
pub fn text_size_asked(value: Option<&str>) -> Option<f32> {
    let scale: f32 = value?.trim().parse().ok()?;
    scale.is_finite().then(|| zoom_for(scale))
}

/// The text size setting the phone asks for: normal until Java says otherwise, and always normal on a computer.
pub fn wanted_scale() -> f32 {
    match TEXT_SCALE.load(Ordering::Relaxed) {
        0 => 1.0,
        bits => zoom_for(f32::from_bits(bits)),
    }
}

/// Follow the phone's text size: sets the layout's zoom and the text's own size only when the setting changed since
/// `applied`, so a computer's own zoom keys are left alone.
pub fn follow_text_size(ctx: &egui::Context, applied: &mut f32) {
    let wanted = wanted_scale();
    if (wanted - *applied).abs() > f32::EPSILON {
        ctx.set_zoom_factor(layout_zoom_for(wanted));
        super::theme::set_text_factor(ctx, text_factor_for(wanted));
        super::phone_chrome::set_text_factor(ctx, text_factor_for(wanted));
        *applied = wanted;
    }
}

/// Drawing a phone screen in a narrow window, for the tests of the screens: where a finger can press, how far the
/// screen reaches, and a tap.
#[cfg(test)]
pub(super) mod narrow {
    use eframe::egui;

    /// A phone upright, in points.
    pub const WIDTH: f32 = 360.0;

    pub struct Frame {
        /// Everything that senses a press, in the order it was added.
        pub pressable: Vec<egui::Rect>,
        /// How far the contents reach.
        pub used: egui::Rect,
        /// All the text drawn, one piece after the other.
        pub text: String,
        /// Where each piece of text landed.
        pub texts: Vec<egui::Rect>,
        /// The same texts, each with its place.
        pub words: Vec<(egui::Rect, String)>,
        /// How wide the window was, in points.
        pub width: f32,
        /// The right edge of everything that was drawn (text, boxes, lines), whether or not the window cuts it off.
        pub reach: f32,
        /// The texts that were cut short with "..." because they did not fit (the text in full).
        pub cut: Vec<String>,
        /// Everything that was drawn, in the order of drawing, with its text when it is text.
        pub drawn: Vec<(egui::Rect, Option<String>)>,
        /// What a screen reader is told (only after `Window::context().enable_accesskit()`): every control with its role, name and place.
        pub nodes: Vec<egui::accesskit::Node>,
        /// The same with each one's id, so a node can be followed to its children.
        pub tree: Vec<(egui::accesskit::NodeId, egui::accesskit::Node)>,
        /// Every line of text as it was broken, one string each (a word that did not fit shows up cut in two).
        pub rows: Vec<String>,
        /// The lines that were broken badly: a word cut in two where the line ended, a line that starts with a space, or a line with nothing
        /// on it but a space (each as the line and, for a cut word, the start of the one after it).
        pub broken: Vec<String>,
    }

    pub struct Window {
        ctx: egui::Context,
        /// The node that had the keyboard focus in the last frame (a screen reader's tree).
        focus: std::cell::Cell<Option<egui::accesskit::NodeId>>,
        /// Files dropped on the window, handed to the next frame.
        dropped: std::cell::RefCell<Vec<egui::DroppedFileHandle>>,
    }

    /// A file dropped on the window, for a test.
    #[derive(Debug)]
    struct Dropped(std::path::PathBuf);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Err("a test file".into())
        }
    }

    impl Window {
        pub fn new() -> Window {
            Self::sized(1.0)
        }

        /// A window for the phone's text size setting `zoom`: the layout's zoom is the caller's business (it draws in
        /// `width / layout_zoom_for(zoom)` points, see [sizes]), the text's own size is made here.
        pub fn sized(zoom: f32) -> Window {
            let ctx = egui::Context::default();
            // the program's own fonts, text sizes and spacing: with egui's defaults every text is another width than on a
            // screen, and a test of the layout says nothing (the fonts take effect from the next pass)
            super::super::theme::install(&ctx);
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            // text you can select senses presses too: only what is made to be pressed is counted
            ctx.global_style_mut(|s| s.interaction.selectable_labels = false);
            super::super::theme::set_text_factor(&ctx, super::text_factor_for(zoom));
            super::super::phone_chrome::set_text_factor(&ctx, super::text_factor_for(zoom));
            ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
            Window { ctx, focus: std::cell::Cell::new(None), dropped: Default::default() }
        }

        pub fn context(&self) -> &egui::Context {
            &self.ctx
        }

        /// A file is dropped on the window: the next frame has it in its input.
        pub fn drop_file(&self, path: &str) {
            self.dropped.borrow_mut().push(std::sync::Arc::new(Dropped(std::path::PathBuf::from(path))));
        }

        /// The node that had the keyboard focus in the last frame.
        pub fn focus(&self) -> Option<egui::accesskit::NodeId> {
            self.focus.get()
        }

        /// One frame in a window `width` wide and `height` tall: the window of a phone, where a page scrolls and the bar stays at the bottom.
        pub fn frame_in(&self, width: f32, height: f32, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
            self.frame_sized(egui::vec2(width, height), events, add)
        }

        /// One frame of the screen in a window [WIDTH] wide, drawn with the phone's spacing, as the window does.
        pub fn frame(&self, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
            self.frame_at(WIDTH, events, add)
        }

        /// The same in a window `width` wide: 180 is what 360 dp is at the largest text size (a zoom of 2).
        pub fn frame_at(&self, width: f32, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
            self.frame_sized(egui::vec2(width, 8000.0), events, add)
        }

        fn frame_sized(&self, size: egui::Vec2, events: Vec<egui::Event>, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
            let width = size.x;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), events, dropped_files: self.dropped.take(), ..Default::default() };
            let mut seen = None;
            let mut out = self.ctx.run_ui(input, |ui| {
                super::touch_spacing(ui.spacing_mut());
                add(ui);
                let layer = ui.layer_id();
                let pressable = ui.ctx().viewport(|v| v.this_pass.widgets.get_layer(layer).filter(|w| w.sense.interactive()).map(|w| w.rect).collect::<Vec<_>>());
                seen = Some(Frame { pressable, used: ui.min_rect(), text: String::new(), texts: Vec::new(), words: Vec::new(), width, reach: f32::MIN, cut: Vec::new(), drawn: Vec::new(), nodes: Vec::new(), tree: Vec::new(), rows: Vec::new(), broken: Vec::new() });
            });
            out.textures_delta.clear();
            self.focus.set(out.platform_output.accesskit_update.as_ref().map(|u| u.focus));
            let tree: Vec<(egui::accesskit::NodeId, egui::accesskit::Node)> = out.platform_output.accesskit_update.as_ref().map(|u| u.nodes.clone()).unwrap_or_default();
            let nodes = tree.iter().map(|(_, n)| n.clone()).collect();
            let rows: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.rows.iter().map(|r| r.text().trim_end().to_string()).collect::<Vec<_>>()) } else { None }).flatten().collect();
            let text: String = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>().join("\n");
            // (what a scroll area or a panel clips away is not seen, so it is not on top of anything: only the part in view counts)
            let texts = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.visual_bounding_rect()).filter(|r| r.is_finite()).map(|r| r.intersect(c.clip_rect)) } else { None }).filter(|r| r.is_positive()).collect();
            let words: Vec<(egui::Rect, String)> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some((t.visual_bounding_rect(), t.galley.text().to_string())) } else { None }).collect();
            // the page's own ground is as wide as what is on it, so what is on it is what to look at
            let drawn: Vec<(egui::Rect, Option<String>)> = out
                .shapes
                .iter()
                .map(|c| (c.shape.visual_bounding_rect(), if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.text().to_string()) } else { None }))
                .filter(|(r, _)| r.is_finite() && r.width() >= 0.0 && r.height() < 1000.0)
                .collect();
            let reach = drawn.iter().map(|(r, _)| r.right()).fold(f32::MIN, f32::max);
            let cut: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { t.galley.elided.then(|| t.galley.text().to_string()) } else { None }).collect();
            let broken: Vec<String> = out.shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(Window::broken_lines(&t.galley)) } else { None }).flatten().collect();
            seen.map(|f| Frame { text, texts, words, reach, cut, drawn, nodes, tree, rows, broken, ..f }).expect("the frame was drawn")
        }

        /// The lines of one text that were broken badly (see [Frame::broken]).
        fn broken_lines(galley: &egui::Galley) -> Vec<String> {
            let mut bad = Vec::new();
            let last = galley.rows.len().saturating_sub(1);
            for (i, placed) in galley.rows.iter().enumerate() {
                let text = placed.text();
                let next = galley.rows.get(i + 1).map(|r| r.text().to_string()).unwrap_or_default();
                // a line that goes on in the next one without a space between: the word was cut where the line ended
                if i < last && !placed.ends_with_newline && !text.is_empty() && !text.ends_with(char::is_whitespace) && !next.starts_with(char::is_whitespace) {
                    bad.push(format!("{text:?} goes on as {:?}", next.chars().take(12).collect::<String>()));
                }
                // (a line that starts a paragraph may be indented by the text itself, as the report's bullets are: only a line that goes on from the
                // one above is looked at)
                let goes_on = i > 0 && !galley.rows[i - 1].ends_with_newline;
                if goes_on && text.starts_with(char::is_whitespace) && !text.trim().is_empty() {
                    bad.push(format!("{:?} starts with a space", text.trim_end()));
                }
                if goes_on && text.trim().is_empty() && !text.is_empty() {
                    bad.push("a line with only a space".to_string());
                }
            }
            bad
        }

        /// Press and let go at a point, drawing a frame for each step as a finger does.
        pub fn tap(&self, at: egui::Pos2, add: &mut dyn FnMut(&mut egui::Ui)) {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            self.frame(vec![egui::Event::PointerMoved(at)], add);
            self.frame(vec![button(true)], add);
            self.frame(vec![button(false)], add);
            self.frame(vec![], add);
        }
    }

    /// The margin on both sides of the page (the window's `page`), in points.
    pub const PAGE_MARGIN: f32 = 22.0;

    /// The widths of the window the screens are drawn for, in points: a small phone, a phone, the widest the phone layout gets (one under
    /// `PHONE_MAX_WIDTH`), and the window on a computer when it is first opened.
    pub const WIDTHS: [f32; 4] = [360.0, 400.0, 599.0, 640.0];

    /// The text size settings the screens are drawn for: normal, and the largest.
    pub const ZOOMS: [f32; 2] = [1.0, 2.0];

    /// Every width at every text size: `(the width of the window, the text size, the points left to draw in)`. The layout grows with the
    /// text up to 1.5 and the text takes the rest, so a setting of 2 leaves two thirds of the points (240 of 360), and draws the text
    /// 4/3 as big: make the window with [Window::sized].
    pub fn sizes() -> Vec<(f32, f32, f32)> {
        WIDTHS.iter().flat_map(|w| ZOOMS.iter().map(move |z| (*w, *z, *w / super::layout_zoom_for(*z)))).collect()
    }

    /// Draw a few frames, so sizes that take two passes to settle have settled, and return the last.
    pub fn settled(window: &Window, width: f32, add: &mut dyn FnMut(&mut egui::Ui)) -> Frame {
        let mut frame = window.frame_at(width, vec![], add);
        for _ in 0..3 {
            frame = window.frame_at(width, vec![], add);
        }
        frame
    }

    /// Draw a screen in English and in Dutch, in every window of [sizes], and say what is drawn past the right edge, one line for each
    /// size. Nothing is wrong when this is empty.
    pub fn everywhere(what: &str, add: &mut dyn FnMut(&mut egui::Ui)) -> Vec<String> {
        let mut problems = Vec::new();
        for language in ["en", "nl"] {
            crate::i18n::tests::in_language(language, || {
                for (width, zoom, points) in sizes() {
                    let frame = settled(&Window::sized(zoom), points, add);
                    if let Some(p) = off_the_edge(&frame).or_else(|| cut_label(&frame, points)) {
                        problems.push(format!("{language} {width} (text size {zoom}, {points} points) {what}: {p}"));
                    }
                }
            });
        }
        problems
    }

    /// Say what is wrong with a frame of a phone screen, if anything: a thing too small for a finger, or a screen wider than the window.
    pub fn problem(f: &Frame) -> Option<String> {
        if let Some(r) = f.pressable.iter().find(|r| r.height() < super::TOUCH - 0.5) {
            return Some(format!("{:?} is only {} points tall", r, r.height()));
        }
        off_the_edge(f).or_else(|| overlap(f))
    }

    /// Say if anything was drawn past the right edge of the window, or the page is wider than the window.
    pub fn off_the_edge(f: &Frame) -> Option<String> {
        off_the_edge_within(f, f.width)
    }

    /// The same for a page with a margin: nothing may be drawn past `limit`, the right edge of what is inside the margin.
    pub fn off_the_edge_within(f: &Frame, limit: f32) -> Option<String> {
        // a box or a piece of text drawn past the edge is cut off by the window, so it can't be read or pressed
        if f.reach > limit + 1.5 {
            // what comes after the first one that is too far out is only as wide as the page is by then: that one is the cause
            let first = f.drawn.iter().find(|(r, _)| r.height() > 2.0 && r.right() > limit + 1.5);
            let what = match first {
                Some((_, Some(text))) => format!("the text \"{text}\""),
                Some((r, None)) => format!("a box at {r:?} around {:?}", f.words.iter().filter(|(w, _)| (w.center().y - r.center().y).abs() < 30.0).map(|(_, t)| t.as_str()).take(4).collect::<Vec<_>>()),
                None => "a line".to_string(),
            };
            return Some(format!("{what} is drawn up to {} where the page ends at {limit} (the window is {} wide)", f.reach, f.width));
        }
        if let Some(r) = f.pressable.iter().find(|r| r.right() > limit + 1.5) {
            return Some(format!("{r:?} runs off the edge of the page, which ends at {limit} (the window is {} wide)", f.width));
        }
        if f.used.right() > f.width + 1.5 {
            return Some(format!("the screen reaches {} in a window {} wide", f.used.right(), f.width));
        }
        None
    }

    /// What may be cut short with "...": the titles and names of other people's things, whose length no message can know. Every other text
    /// (a button, a heading, a sentence) has to fit, or wrap.
    const TITLES: [&str; 9] = ["Evening with the whole", "A name that goes", "A favourite with", "Another very long", "Lantern Club", "Marit Okoye", "A room with a name", "Demo room", "Demokamer"];

    /// Say if a text that is not a title or a name was cut short.
    /// A hint in a box as wide as the screen may be cut too, at the largest text size (`points` under 280: 400 dp at layout 1.5): there is no room for more.
    pub fn cut_label(f: &Frame, points: f32) -> Option<String> {
        let hints = [crate::i18n::msg!("window-profiles-name-hint"), crate::i18n::msg!("window-share-name-hint"), crate::i18n::msg!("window-share-paste-hint"), crate::i18n::msg!("window-announce-text-hint"), "192.168.1.20".to_string()];
        f.cut
            .iter()
            .find(|t| !TITLES.iter().any(|title| t.to_lowercase().contains(&title.to_lowercase())) && !(points < 280.0 && hints.contains(t)))
            .map(|t| format!("the text \"{t}\" is cut short"))
    }

    /// Say if a word was cut in two where a line ended, or a line starts with a space or holds only one.
    pub fn broken_line(f: &Frame) -> Option<String> {
        f.broken.first().map(|b| format!("a line is broken badly: {b}"))
    }

    /// Say if two texts are printed over each other.
    pub fn overlap(f: &Frame) -> Option<String> {
        // two texts printed over each other (a sliver of touching edges does not count)
        for (i, a) in f.texts.iter().enumerate() {
            if let Some(b) = f.texts[i + 1..].iter().find(|b| a.shrink(1.5).intersects(b.shrink(1.5))) {
                return Some(format!("texts over each other: {a:?} and {b:?}"));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(sub: bool, surrounds: bool, height: bool) -> Capabilities {
        Capabilities { sub, surrounds, height, tv: true, line_in: true, fixed_volume: false }
    }

    #[test]
    fn a_word_cut_in_two_where_the_line_ends_is_found_and_a_sentence_that_wraps_at_its_spaces_is_not() {
        let window = narrow::Window::new();
        let cut = narrow::settled(&window, 120.0, &mut |ui| {
            ui.add(egui::Label::new("Pneumonoultramicroscopicsilicovolcanoconiosis and more").wrap());
        });
        assert!(narrow::broken_line(&cut).is_some(), "{:?}", cut.rows);
        let fine = narrow::settled(&window, 120.0, &mut |ui| {
            ui.add(egui::Label::new("Nothing here is longer than a line, so it wraps at its spaces and nowhere else").wrap());
        });
        assert!(fine.rows.len() > 1 && narrow::broken_line(&fine).is_none(), "{:?} {:?}", fine.rows, fine.broken);
        // a text that indents itself (the report's bullets) is not a bad line
        let indented = narrow::settled(&window, 400.0, &mut |ui| {
            ui.add(egui::Label::new("report\n  * a bullet\n  * another").wrap());
        });
        assert!(narrow::broken_line(&indented).is_none(), "{:?}", indented.broken);
    }

    #[test]
    fn the_text_size_for_a_picture_is_the_setting_android_passes() {
        assert_eq!(text_size_asked(Some("1.5")), Some(1.5));
        assert_eq!(text_size_asked(Some(" 2 ")), Some(2.0));
        assert_eq!(text_size_asked(Some("0.8")), Some(0.8));
        // held to what a phone allows, the way the real setting is
        assert_eq!(text_size_asked(Some("5")), Some(2.0));
        assert_eq!(text_size_asked(Some("0.1")), Some(0.8));
        // not an answer: the text stays as it is
        assert_eq!(text_size_asked(Some("big")), None);
        assert_eq!(text_size_asked(Some("")), None);
        assert_eq!(text_size_asked(Some("NaN")), None);
        assert_eq!(text_size_asked(Some("inf")), None);
        assert_eq!(text_size_asked(None), None);
    }

    #[test]
    fn the_width_picks_the_shell_and_600_is_the_first_wide_one() {
        assert_eq!(shell_for(480.0), Shell::Phone);
        assert_eq!(shell_for(599.9), Shell::Phone);
        assert_eq!(shell_for(600.0), Shell::Wide);
        assert_eq!(shell_for(1200.0), Shell::Wide);
        assert_eq!(shell_for(f32::NAN), Shell::Wide, "an unreadable width keeps the whole column");
    }

    #[test]
    fn a_touch_screen_is_a_phone_when_its_shorter_side_is_under_600() {
        // upright and sideways phones (dp)
        for (w, h) in [(400.0, 860.0), (860.0, 400.0), (800.0, 360.0), (360.0, 800.0), (599.0, 1200.0), (1200.0, 599.0)] {
            assert_eq!(shell_by_size(w, h, true), Shell::Phone, "{w} x {h}");
        }
        // a tablet, either way up
        for (w, h) in [(800.0, 1280.0), (1280.0, 800.0), (600.0, 600.0), (601.0, 900.0)] {
            assert_eq!(shell_by_size(w, h, true), Shell::Wide, "{w} x {h}");
        }
        // a computer: the width alone, however short the window is
        assert_eq!(shell_by_size(900.0, 360.0, false), Shell::Wide);
        assert_eq!(shell_by_size(599.0, 1200.0, false), Shell::Phone);
        assert_eq!(shell_by_size(f32::NAN, 800.0, true), Shell::Wide, "an unreadable width keeps the whole column, on a tablet too");
    }

    #[test]
    fn turning_the_phone_keeps_the_screen_it_was_on() {
        let mut nav = Nav::default();
        assert_eq!(nav.screen(), Screen::Playing);
        nav.select(Tab::Sound);
        // upright, sideways (wide), upright again: the shell comes from the width, the screen from the Nav
        for width in [480.0, 900.0, 480.0] {
            let _ = shell_for(width);
            assert_eq!(nav.screen(), Screen::Sound);
        }
        assert!(nav.back());
        assert_eq!(nav.screen(), Screen::Playing);
    }

    #[test]
    fn playing_has_what_the_decisions_leave_there_and_nothing_from_this_computer() {
        use Part::*;
        let idle = Running::default();
        // the whole player is one block (`phone_playing`), and it keeps its own status line under the room's name
        assert_eq!(parts(Screen::Playing, idle), [Player]);
        // the grouping, the other rooms' volumes, automatic profiles and measuring moved to More
        for gone in [RoomsPage, Automatic, Clock, Measurement, MoreList] {
            assert!(!parts(Screen::Playing, idle).contains(&gone), "{gone:?} is not on Playing");
        }
    }

    #[test]
    fn every_page_is_one_tap_or_two_from_a_place_of_the_bar_and_has_a_title() {
        use Part::*;
        let idle = Running::default();
        // its heading and Undo are pinned above the scroll, so Undo is always in view
        assert_eq!(parts(Screen::Sound, idle), [SoundProfiles, Eq, Modes, YourProfiles, Limits, Status]);
        assert_eq!(parts(Screen::More, idle), [MoreList, Status]);
        assert_eq!(parts(Screen::Rooms, idle), [Status, RoomsPage]);
        assert_eq!(parts(Screen::Automatic, idle), [Automatic, Clock, Status]);
        assert_eq!(parts(Screen::Measure, idle), [Measurement, MeasureRows, Status]);
        assert_eq!(parts(Screen::Language, idle), [LanguageList, Status]);
        assert_eq!(parts(Screen::Check, idle), [CheckReport, Status]);
        assert_eq!(parts(Screen::Say, idle), [SayForm, Status]);
        assert_eq!(parts(Screen::Seats, idle), [SeatsBody, Status]);
        assert_eq!(parts(Screen::Blind, idle), [BlindBody, Status]);
        // the heading of these is kept at the top by the window (see `Screen::fixed_heading`), so no part draws one
        assert_eq!(parts(Screen::Sleep, idle), [SleepTimer, FadeByHand, Status]);
        assert_eq!(parts(Screen::Favourites, idle), [FavouritesList, Status]);
        assert_eq!(parts(Screen::Alarms, idle), [AlarmList, Status]);
        assert_eq!(parts(Screen::Queue, idle), [QueueList, Status]);
        // a list is drawn on its own page only
        for part in [FavouritesList, SleepTimer, FadeByHand, AlarmList, QueueList, LanguageList, CheckReport, SayForm, MeasureRows, SeatsBody, BlindBody] {
            assert!(!parts(Screen::Playing, idle).contains(&part) && !parts(Screen::Sound, idle).contains(&part) && !parts(Screen::More, idle).contains(&part));
        }
        // a measurement that is running still takes the window over, from every screen
        let measuring = Running { measuring: true, ..Running::default() };
        for screen in ALL_SCREENS {
            assert_eq!(parts(screen, measuring), [Measurement, Status], "{screen:?}");
        }
    }

    const ALL_SCREENS: [Screen; 16] = [Screen::Playing, Screen::Sound, Screen::Sleep, Screen::More, Screen::Queue, Screen::Rooms, Screen::Favourites, Screen::Alarms, Screen::Automatic, Screen::Measure, Screen::Language, Screen::Check, Screen::Backup, Screen::Say, Screen::Seats, Screen::Blind];

    #[test]
    fn what_left_playing_is_on_sound_and_nothing_is_on_both() {
        use Part::*;
        let idle = Running::default();
        // the profiles' actions and the limits of the volume are the last blocks of Sound, in this order, and not on Playing
        let sound = parts(Screen::Sound, idle);
        let at = |p: Part| sound.iter().position(|x| *x == p).unwrap();
        assert!(at(SoundProfiles) < at(Eq) && at(Eq) < at(Modes) && at(Modes) < at(YourProfiles) && at(YourProfiles) < at(Limits) && at(Limits) < at(Status));
        // the fixed profiles are the first block (they are on Playing too, in the player's own block), the actions of your own come after the sound
        assert!(!parts(Screen::Playing, idle).contains(&YourProfiles) && !parts(Screen::Playing, idle).contains(&Limits) && !parts(Screen::Playing, idle).contains(&SoundProfiles));
    }

    #[test]
    fn the_bars_move_only_when_the_phone_allows_it() {
        // on until Java says otherwise; the gate itself is `phone_playing::bars_repaint`, tested there without touching the setting of the process
        assert!(animations_on());
    }

    #[test]
    fn automatic_profiles_and_clock_rules_are_a_row_of_more_only_where_they_have_something_to_show() {
        assert!(!more_rows(Offer::default()).contains(&Screen::Automatic));
        assert!(more_rows(Offer { automatic: true, ..Offer::default() }).contains(&Screen::Automatic));
        // the page itself holds the switch and the rules, whatever the running state
        for running in [Running { automatic: true, ..Running::default() }, Running { clock: true, ..Running::default() }] {
            assert!(parts(Screen::Automatic, running).contains(&Part::Automatic) && parts(Screen::Automatic, running).contains(&Part::Clock));
        }
    }

    #[test]
    fn back_goes_one_page_back_from_under_more_and_to_playing_from_the_places_of_the_bar() {
        // under More, one page back is More; More itself, Sound, Sleep and the queue go to Playing; Playing leaves
        for screen in [Screen::Rooms, Screen::Favourites, Screen::Alarms, Screen::Automatic, Screen::Measure, Screen::Language, Screen::Check, Screen::Say] {
            assert_eq!(screen.back_to(), Some(Screen::More), "{screen:?}");
            assert_eq!(screen.tab(), Tab::More);
        }
        // the seats and the blind test are inside measuring the room: one page back is that page
        for screen in [Screen::Seats, Screen::Blind] {
            assert_eq!(screen.back_to(), Some(Screen::Measure), "{screen:?}");
            assert_eq!(screen.tab(), Tab::More);
        }
        for screen in [Screen::Sound, Screen::Sleep, Screen::More, Screen::Queue] {
            assert_eq!(screen.back_to(), Some(Screen::Playing), "{screen:?}");
        }
        assert_eq!(Screen::Playing.back_to(), None, "Back on Playing leaves the app");
        // every screen gets to Playing in at most three presses (the seats and the blind test are two pages under More), and the walk ends
        for screen in ALL_SCREENS {
            let mut nav = Nav::default();
            nav.open(screen);
            let mut presses = 0;
            while nav.back() {
                presses += 1;
                assert!(presses <= 3, "{screen:?}");
            }
            assert_eq!(nav.screen(), Screen::Playing);
        }
    }

    #[test]
    fn the_queue_is_a_page_on_top_of_playing_and_a_tap_on_the_bar_leaves_a_page_under_more() {
        assert_eq!(Screen::Queue.tab(), Tab::Playing);
        // a window with no Back key (a narrow computer window): the bar is the way back to More from a page under it
        let mut nav = Nav::default();
        nav.open(Screen::Alarms);
        nav.select(Tab::More);
        assert_eq!(nav.screen(), Screen::More);
        nav.select(Tab::Playing);
        assert_eq!(nav.screen(), Screen::Playing);
        nav.open(Screen::Queue);
        nav.select(Tab::Playing);
        assert_eq!(nav.screen(), Screen::Playing, "the place of the bar the queue sits in opens Playing, not the queue");
        for tab in Tab::ALL {
            assert_eq!(tab.screen().tab(), tab);
        }
    }

    #[test]
    fn the_phones_back_goes_back_on_every_screen_but_playing() {
        let idle = Running::default();
        for screen in ALL_SCREENS {
            assert_eq!(can_go_back(Shell::Phone, screen, idle, false), screen != Screen::Playing, "{screen:?}");
        }
        let busy = Running { measuring: false, automatic: true, clock: true };
        assert!(!can_go_back(Shell::Phone, Screen::Playing, busy, false));
        assert!(can_go_back(Shell::Phone, Screen::Sound, busy, false));
    }

    #[test]
    fn the_phones_back_leaves_where_there_is_no_page_to_go_back_to() {
        // a measurement takes the window over, and the bar goes: Back leaves as it did
        let measuring = Running { measuring: true, ..Running::default() };
        for screen in [Screen::Sound, Screen::Favourites, Screen::Alarms] {
            assert!(!can_go_back(Shell::Phone, screen, measuring, false), "{screen:?}");
        }
        // the phone turned sideways: the wide window has no screens, whatever screen was kept
        assert!(!can_go_back(Shell::Wide, Screen::Sound, Running::default(), false));
    }

    #[test]
    fn one_back_press_goes_one_page_back_whatever_the_connection_does() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use super::super::back;
        let mut nav = Nav::default();
        nav.open(Screen::Alarms);
        // the window turns once (the connection may be lost by then: nothing here reads it) and Back comes in
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Nothing);
        assert!(back::press(), "the phone's Back is taken");
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Page);
        assert_eq!(nav.screen(), Screen::More, "one press is one page");
        assert!(back::press());
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Page);
        assert_eq!(nav.screen(), Screen::Playing);
        // the next press has no screen to go back to: the app leaves, as for any app (once the window has turned and knows it)
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Nothing);
        assert!(!back::press(), "Back on Playing is left to the phone");
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Nothing);
        assert_eq!(nav.screen(), Screen::Playing);
        back::set_can_go_back(false, None);
    }

    #[test]
    fn a_back_press_that_comes_in_before_the_window_turned_is_still_taken_once_the_screen_is_known() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use super::super::back;
        let mut nav = Nav::default();
        nav.select(Tab::Sound);
        // the window turned once and knows the screen has a page back; the press comes in; the next turn does the work
        take_back(&mut nav, Shell::Phone, Running::default(), false, None);
        assert!(back::press());
        // the press waits for the window's next turn
        assert_eq!(nav.screen(), Screen::Sound);
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Page);
        assert_eq!(nav.screen(), Screen::Playing);
        // the same on a wide window: it has no screens, so Back is not taken
        nav.select(Tab::Sound);
        take_back(&mut nav, Shell::Wide, Running::default(), false, None);
        assert!(!back::press());
        back::set_can_go_back(false, None);
    }

    #[test]
    fn the_list_of_rooms_goes_back_to_where_it_was_opened_from() {
        // opened by the room's name on Playing: back is Playing
        let mut nav = Nav::default();
        nav.open(Screen::Rooms);
        assert_eq!(nav.back_target(), Some(Screen::Playing));
        assert!(nav.back());
        assert_eq!(nav.screen(), Screen::Playing);
        // opened from the row in More: back is More, then Playing
        nav.select(Tab::More);
        nav.open(Screen::Rooms);
        assert_eq!(nav.back_target(), Some(Screen::More));
        assert!(nav.back());
        assert_eq!(nav.screen(), Screen::More);
        // a page the bar was used to leave forgets where it came from
        let mut nav = Nav::default();
        nav.open(Screen::Rooms);
        nav.select(Tab::Sound);
        nav.select(Tab::More);
        nav.open(Screen::Rooms);
        assert_eq!(nav.back_target(), Some(Screen::More));
        // asked for by name (a picture): nothing says where it came from, so it is the page under More
        let mut nav = Nav::default();
        nav.start_at(Screen::Rooms);
        assert_eq!(nav.back_target(), Some(Screen::More));
        // the other pages are not changed by where they were opened from
        for (screen, to) in [(Screen::Queue, Screen::Playing), (Screen::Alarms, Screen::More), (Screen::Measure, Screen::More), (Screen::Seats, Screen::Measure), (Screen::Blind, Screen::Measure)] {
            let mut nav = Nav::default();
            nav.open(screen);
            assert_eq!(nav.back_target(), Some(to), "{screen:?}");
        }
    }

    #[test]
    fn the_pages_under_more_and_the_queue_have_a_way_back_at_the_top_and_the_places_of_the_bar_do_not() {
        for screen in ALL_SCREENS {
            let under = !matches!(screen, Screen::Playing | Screen::Sound | Screen::Sleep | Screen::More);
            assert_eq!(screen.has_back_arrow(), under, "{screen:?}");
            // a page with an arrow has somewhere to go back to
            assert!(!screen.has_back_arrow() || screen.back_to().is_some(), "{screen:?}");
        }
    }

    #[test]
    fn sleep_and_every_page_under_more_keep_their_heading_at_the_top() {
        for screen in ALL_SCREENS {
            // Playing has no heading, Sound and the queue keep theirs in their own way
            let own = matches!(screen, Screen::Playing | Screen::Sound | Screen::Queue);
            assert_eq!(screen.fixed_heading(), !own, "{screen:?}");
        }
    }

    #[test]
    fn back_closes_a_question_or_a_menu_first_and_stays_on_the_page() {
        let _one_at_a_time = super::super::back::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use super::super::back;
        let mut nav = Nav::default();
        nav.open(Screen::Alarms);
        // a question is open: the press is taken, closes it, and the page stays
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), true, None), Back::Nothing);
        assert!(back::press());
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), true, None), Back::CloseQuestion);
        assert_eq!(nav.screen(), Screen::Alarms, "the page stays");
        // the next press, with no question, goes a page back
        take_back(&mut nav, Shell::Phone, Running::default(), false, None);
        assert!(back::press());
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), false, None), Back::Page);
        assert_eq!(nav.screen(), Screen::More);
        // also on Playing, where Back leaves the app when nothing is open: a question there is closed, not left
        let mut nav = Nav::default();
        take_back(&mut nav, Shell::Phone, Running::default(), false, None);
        assert!(!back::press(), "Playing with nothing open: the phone leaves");
        take_back(&mut nav, Shell::Phone, Running::default(), true, None);
        assert!(back::press(), "Playing with a question open: the window takes it");
        assert_eq!(take_back(&mut nav, Shell::Phone, Running::default(), true, None), Back::CloseQuestion);
        // the wide window has no screens and no phone Back at all
        assert!(!can_go_back(Shell::Wide, Screen::Playing, Running::default(), true));
        back::set_can_go_back(false, None);
    }

    #[test]
    fn a_page_is_left_out_of_more_when_the_speaker_has_nothing_for_it() {
        let all = Offer { favourites: true, automatic: true, measure: true, language: true, backup: true };
        assert_eq!(more_rows(all), [Screen::Rooms, Screen::Alarms, Screen::Favourites, Screen::Say, Screen::Automatic, Screen::Language, Screen::Backup, Screen::Check, Screen::Measure]);
        // the demo has no favourites; a build without measuring has no measure page
        assert_eq!(more_rows(Offer { favourites: false, ..all }), [Screen::Rooms, Screen::Alarms, Screen::Say, Screen::Automatic, Screen::Language, Screen::Backup, Screen::Check, Screen::Measure]);
        assert_eq!(more_rows(Offer { measure: false, ..all }), [Screen::Rooms, Screen::Alarms, Screen::Favourites, Screen::Say, Screen::Automatic, Screen::Language, Screen::Backup, Screen::Check]);
        assert_eq!(more_rows(Offer::default()), [Screen::Rooms, Screen::Alarms, Screen::Say, Screen::Check]);
        // the computer has no file picker to offer: no backup row
        assert!(!more_rows(Offer { backup: false, ..all }).contains(&Screen::Backup));
        // the demo keeps no choice of language
        assert_eq!(more_rows(Offer { language: false, ..all }), [Screen::Rooms, Screen::Alarms, Screen::Favourites, Screen::Say, Screen::Automatic, Screen::Backup, Screen::Check, Screen::Measure]);
    }

    #[test]
    fn more_has_three_groups_and_no_expert_switch_or_version_row() {
        let all = Offer { favourites: true, automatic: true, measure: true, language: true, backup: true };
        let groups = more_groups(all);
        assert_eq!(groups.iter().map(|(g, _)| *g).collect::<Vec<_>>(), [MoreGroup::Speaker, MoreGroup::App, MoreGroup::Measure]);
        // measuring is one row: the seats and the blind test are inside it
        assert_eq!(groups[2].1, [Screen::Measure]);
        assert!(!more_rows(all).contains(&Screen::Seats) && !more_rows(all).contains(&Screen::Blind));
        // a build without measuring has no empty group
        assert_eq!(more_groups(Offer { measure: false, ..all }).len(), 2);
        for g in [MoreGroup::Speaker, MoreGroup::App, MoreGroup::Measure] {
            assert!(!g.name().is_empty());
        }
    }

    #[test]
    fn the_rows_that_need_the_speaker_are_the_ones_dimmed_when_it_is_gone() {
        // the way to another room, and what has nothing to do with the speaker, stay as they are
        for screen in [Screen::Rooms, Screen::Language, Screen::Check] {
            assert!(!needs_speaker(screen), "{screen:?}");
        }
        for screen in [Screen::Alarms, Screen::Favourites, Screen::Say, Screen::Automatic, Screen::Measure] {
            assert!(needs_speaker(screen), "{screen:?}");
        }
    }

    #[test]
    fn a_row_of_more_says_what_is_behind_it_and_a_row_with_nothing_to_say_says_nothing() {
        let facts = Facts { room: "Living room".into(), alarms: Some((2, 3)), rules: 3, language: "English".into() };
        assert_eq!(more_value(Screen::Rooms, &facts), "Living room");
        assert_eq!(more_value(Screen::Alarms, &facts), "2 on");
        assert_eq!(more_value(Screen::Automatic, &facts), "3 rules");
        assert_eq!(more_value(Screen::Language, &facts), "English", "the language by its own name, not Auto");
        for screen in [Screen::Favourites, Screen::Say, Screen::Check, Screen::Measure] {
            assert_eq!(more_value(screen, &facts), "", "{screen:?}");
        }
        // alarms that are not read yet and no rules: nothing, never a made-up zero
        let blank = Facts { alarms: None, rules: 0, ..facts.clone() };
        assert_eq!(more_value(Screen::Alarms, &blank), "");
        assert_eq!(more_value(Screen::Automatic, &blank), "");
        assert_eq!(more_value(Screen::Alarms, &Facts { alarms: Some((0, 3)), ..facts.clone() }), "All off", "alarms that are all off say so, not a zero");
        assert_eq!(more_value(Screen::Alarms, &Facts { alarms: Some((0, 0)), ..facts.clone() }), "None", "no alarms at all say none");
        assert_eq!(more_value(Screen::Automatic, &Facts { rules: 1, ..facts }), "1 rule");
    }

    #[test]
    fn every_screen_a_row_of_more_opens_can_be_got_back_from() {
        // nothing opens a page that Back and the bar can't leave
        let mut nav = Nav::default();
        nav.select(Tab::More);
        for screen in more_rows(Offer { favourites: true, automatic: true, measure: true, language: true, backup: true }) {
            nav.select(Tab::More);
            nav.open(screen);
            assert_eq!(nav.screen(), screen);
            let _ = shell_for(900.0);
            assert_eq!(nav.screen(), screen, "turning the phone leaves the person where they were");
            assert!(nav.back());
            assert_eq!(nav.screen(), Screen::More);
        }
    }

    #[test]
    fn a_picture_can_be_asked_for_each_screen_by_name() {
        for (name, screen) in [("sound", Screen::Sound), ("sleep", Screen::Sleep), ("more", Screen::More), ("queue", Screen::Queue), ("rooms", Screen::Rooms), ("favourites", Screen::Favourites), ("alarms", Screen::Alarms), ("automatic", Screen::Automatic), ("measure", Screen::Measure), ("language", Screen::Language), ("check", Screen::Check), ("say", Screen::Say), ("seats", Screen::Seats), ("blind", Screen::Blind)] {
            assert_eq!(screen_named(name), Some(screen));
        }
        assert_eq!(screen_named("playing"), None, "Playing is the one it starts on");
        assert_eq!(screen_named(""), None);
    }

    #[test]
    fn every_screen_and_every_place_of_the_bar_has_its_own_name() {
        let titles: Vec<_> = ALL_SCREENS.iter().map(|s| s.title()).collect();
        for (i, title) in titles.iter().enumerate() {
            assert!(!title.is_empty());
            assert!(titles.iter().skip(i + 1).all(|t| t != title), "two screens share the name {title}");
        }
        for tab in Tab::ALL {
            let (label, tip) = tab.labels();
            assert!(!label.is_empty() && !tip.is_empty(), "{tab:?}");
        }
        for screen in more_rows(Offer { favourites: true, automatic: true, measure: true, language: true, backup: true }) {
            assert!(!screen.tip().is_empty(), "{screen:?} has no hover text");
        }
    }

    #[test]
    fn the_names_of_the_bar_and_the_pages_speak_the_chosen_language() {
        crate::i18n::tests::in_language("xx", || {
            for s in ALL_SCREENS {
                assert!(s.title().starts_with("xx: "), "{s:?}: {}", s.title());
            }
            for tab in Tab::ALL {
                let (label, tip) = tab.labels();
                assert!(label.starts_with("xx: ") && tip.starts_with("xx: "), "{label} / {tip}");
            }
        });
    }

    #[test]
    fn the_whole_width_buttons_are_as_tall_as_a_finger() {
        let window = narrow::Window::new();
        let frame = window.frame(vec![], &mut |ui| {
            super::super::phone_widgets::button(ui, "one");
            super::super::phone_widgets::button(ui, "two");
        });
        assert_eq!(frame.pressable.len(), 2);
        assert_eq!(narrow::problem(&frame), None);
        assert!(frame.pressable.iter().all(|r| r.height() >= TOUCH));
        // a screen that is too wide is noticed
        let wide = narrow::Frame { pressable: vec![], used: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 10.0)), text: String::new(), texts: vec![], words: vec![], width: narrow::WIDTH, reach: 500.0, cut: vec![], drawn: vec![], nodes: vec![], tree: vec![], rows: Vec::new(), broken: Vec::new() };
        assert!(narrow::problem(&wide).is_some());
        let small = narrow::Frame { pressable: vec![egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 30.0))], used: egui::Rect::NOTHING, text: String::new(), texts: vec![], words: vec![], width: narrow::WIDTH, reach: 130.0, cut: vec![], drawn: vec![], nodes: vec![], tree: vec![], rows: Vec::new(), broken: Vec::new() };
        assert!(narrow::problem(&small).is_some());
    }

    #[test]
    fn a_box_sharing_a_row_fits_the_narrowest_screen() {
        // 360 dp at the largest text size is about 180 points, less the margins
        for available in [136.0, 200.0, 400.0] {
            let w = field_width(available, 90.0);
            assert!(w <= available, "{w} in {available}");
        }
        assert_eq!(field_width(136.0, 90.0), 120.0);
        assert_eq!(field_width(100.0, 90.0), 100.0, "no room for 120: the row, not more");
        assert_eq!(field_width(400.0, 90.0), 310.0);
        assert_eq!(field_width(-5.0, 90.0), 0.0);
    }

    #[test]
    fn a_measurement_in_a_narrow_window_stays_in_reach() {
        use Part::*;
        // also with automatic profiles on: the measurement takes the room over from them
        for automatic in [false, true] {
            let r = Running { measuring: true, automatic, clock: true };
            assert_eq!(parts(Screen::Playing, r), [Measurement, Status]);
            assert_eq!(parts(Screen::Sound, r), [Measurement, Status]);
        }
    }

    #[test]
    fn a_speaker_shows_only_the_sliders_it_has() {
        let plain = caps(false, false, false);
        assert!(!eq_shown(&plain, Setting::Sub));
        assert!(!eq_shown(&plain, Setting::Surround));
        assert!(!eq_shown(&plain, Setting::Height));
        assert!(eq_shown(&plain, Setting::Bass) && eq_shown(&plain, Setting::Treble));
        let full = caps(true, true, true);
        assert!([Setting::Sub, Setting::Surround, Setting::Height].iter().all(|s| eq_shown(&full, *s)));
        // what is not a slider is not asked for
        assert!(!eq_shown(&full, Setting::Volume));
    }

    #[test]
    fn a_finger_gets_at_least_48_points_to_hit() {
        let mut spacing = egui::style::Spacing::default();
        assert!(spacing.interact_size.y < TOUCH);
        touch_spacing(&mut spacing);
        assert!(spacing.interact_size.y >= 48.0);
        // already big: left alone
        spacing.interact_size.y = 60.0;
        touch_spacing(&mut spacing);
        assert_eq!(spacing.interact_size.y, 60.0);
    }

    #[test]
    fn the_text_size_setting_becomes_a_zoom() {
        assert_eq!(zoom_for(1.0), 1.0);
        assert_eq!(zoom_for(1.3), 1.3);
        assert_eq!(zoom_for(0.1), 0.8, "not too small to read");
        assert_eq!(zoom_for(9.0), 2.0, "not too big for the screen");
        for odd in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(zoom_for(odd), 1.0, "{odd}");
        }
    }

    #[test]
    fn nothing_is_zoomed_until_java_says_so_and_a_change_is_followed() {
        // one test for the global, so it is not raced
        assert_eq!(wanted_scale(), 1.0, "a computer never hears from Java");
        set_text_scale(1.5);
        assert_eq!(wanted_scale(), 1.5);
        set_text_scale(f32::NAN);
        assert_eq!(wanted_scale(), 1.0);
        set_text_scale(1.0);
        assert_eq!(wanted_scale(), 1.0);
    }

    #[test]
    fn the_layout_stops_growing_at_one_and_a_half_and_the_text_takes_the_rest() {
        assert_eq!(layout_zoom_for(1.0), 1.0);
        assert_eq!(layout_zoom_for(1.3), 1.3);
        assert_eq!(layout_zoom_for(1.5), 1.5);
        assert_eq!(layout_zoom_for(2.0), 1.5, "the layout is held at 1.5");
        assert_eq!(layout_zoom_for(9.0), 1.5);
        assert_eq!(layout_zoom_for(0.1), 0.8);
        for (scale, text) in [(1.0, 1.0), (1.3, 1.0), (1.5, 1.0), (2.0, 4.0 / 3.0)] {
            assert!((text_factor_for(scale) - text).abs() < 1e-6, "{scale}");
            // layout and text together are what the person asked for
            assert!((layout_zoom_for(scale) * text_factor_for(scale) - zoom_for(scale)).abs() < 1e-6, "{scale}");
        }
        // 360 dp at the largest text is 240 points wide, not 180
        assert_eq!(360.0 / layout_zoom_for(2.0), 240.0);
    }

    #[test]
    fn the_text_factor_makes_the_text_wider_and_leaves_a_factor_of_one_alone() {
        let width = |factor: f32| {
            let window = narrow::Window::sized(1.0);
            super::super::theme::set_text_factor(window.context(), factor);
            // the fonts take effect from the next pass
            window.frame(vec![], &mut |ui| drop(ui.label("A sentence to measure")));
            let frame = window.frame(vec![], &mut |ui| drop(ui.label("A sentence to measure")));
            frame.texts[0].width()
        };
        let (one, big) = (width(1.0), width(4.0 / 3.0));
        assert!((big / one - 4.0 / 3.0).abs() < 0.02, "{one} then {big}");
    }
}
