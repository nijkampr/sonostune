//! The phone's microphone as the person meets it (#38): the permission asked only when measuring is tapped, the
//! plain words before and after a no, and the name of the microphone shown before any noise. The phone's side
//! (Android's permission dialog and settings, its list of inputs) is behind [PhoneMic]; the rules and the words are here.
//! On a computer none is installed and none of this is asked.

use std::sync::{Arc, OnceLock};

use crate::i18n::msg;

/// What the phone says about the right to record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Granted,
    /// Never asked, or allowed once and taken away again.
    NotAsked,
    /// Said no once. It may be asked once more.
    DeniedOnce,
    /// Said no twice, or chose never to be asked. Only the phone's settings can change it.
    Blocked,
    /// The question is on the screen.
    Asking,
}

impl Access {
    /// The number the phone's side gives (see `MicPermission.java`). One it does not know counts as not asked.
    pub fn from_code(code: i32) -> Access {
        match code {
            0 => Access::Granted,
            2 => Access::DeniedOnce,
            3 => Access::Blocked,
            4 => Access::Asking,
            _ => Access::NotAsked,
        }
    }
}

/// What the phone is, behind the microphone.
pub trait PhoneMic: Send + Sync {
    fn access(&self) -> Access;
    /// Show the phone's question. The answer comes later: look at [PhoneMic::access] again.
    fn ask(&self);
    /// Open the app's page in the phone's settings.
    fn open_settings(&self);
    /// The microphone the phone listens with now: a key (builtin, headset, usb, other), a bar, and the phone's own name for it.
    fn input(&self) -> Option<String>;
    /// What the phone's maker says about each microphone, one line each (see `domain::phone_mics`). It records nothing. None: the phone can't say.
    fn facts(&self) -> Option<String>;
}

/// The stats for nerds as they are shown here: on a phone the numbers of its own microphones come after those of the speakers.
pub fn with_facts(stats: String, phone: Option<&dyn PhoneMic>) -> String {
    let Some(phone) = phone else { return stats };
    let mics = crate::domain::phone_mics::read(&phone.facts().unwrap_or_default());
    format!("{stats}\n\n{}", crate::domain::phone_mics::text(&mics))
}

/// What the window shows in the place of the "play the noise" button.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// The microphone may be used.
    Ready,
    /// The question is on the screen.
    Wait(String),
    /// The reason, and a button that shows the question (the first time, and once more after a no).
    Ask { text: String, button: String },
    /// The way to the settings.
    Settings { text: String, button: String },
}

/// What to do about the microphone right now.
pub fn next(access: Access) -> Next {
    match access {
        Access::Granted => Next::Ready,
        Access::Asking => Next::Wait(msg!("mic-phone-waiting")),
        Access::NotAsked => Next::Ask { text: msg!("mic-phone-reason"), button: msg!("mic-phone-allow") },
        Access::DeniedOnce => Next::Ask { text: msg!("mic-phone-denied"), button: msg!("mic-phone-allow") },
        Access::Blocked => Next::Settings { text: msg!("mic-phone-blocked"), button: msg!("mic-phone-open-settings") },
    }
}

/// The name shown before measuring: what kind of microphone, and the phone's name for it when it has one.
/// `input` is what [PhoneMic::input] gave; None (the phone could not say) is the phone's own.
pub fn input_name(input: Option<&str>) -> String {
    let (kind, product) = input.and_then(|i| i.split_once('|')).unwrap_or(("builtin", ""));
    let what = msg!("mic-phone-kind", kind = kind);
    // the phone's name for its own microphone is the phone's model, which says nothing more
    let product: String = product.chars().filter(|c| !c.is_control()).take(60).collect();
    if product.trim().is_empty() || kind == "builtin" {
        what
    } else {
        msg!("mic-phone-named", what = what, product = product.trim())
    }
}

static PHONE: OnceLock<Arc<dyn PhoneMic>> = OnceLock::new();

/// The Android build calls this once, as the window starts. Later calls change nothing.
pub fn install(phone: Arc<dyn PhoneMic>) {
    let _ = PHONE.set(phone);
}

/// The phone's microphone, when this runs on a phone.
pub fn phone() -> Option<&'static Arc<dyn PhoneMic>> {
    PHONE.get()
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// A phone that answers the way the person tells it to.
    pub struct FakePhoneMic {
        pub state: Mutex<Access>,
        /// What the next question is answered with.
        pub answer: Mutex<Access>,
        pub asked: Mutex<usize>,
        pub settings_opened: Mutex<usize>,
        pub input: Mutex<Option<String>>,
        pub facts: Mutex<Option<String>>,
    }

    impl FakePhoneMic {
        pub fn new(state: Access) -> FakePhoneMic {
            FakePhoneMic { state: Mutex::new(state), answer: Mutex::new(Access::Granted), asked: Mutex::new(0), settings_opened: Mutex::new(0), input: Mutex::new(Some("builtin|Pixel 8".into())), facts: Mutex::new(None) }
        }
    }

    impl PhoneMic for FakePhoneMic {
        fn access(&self) -> Access {
            *self.state.lock().unwrap()
        }
        fn ask(&self) {
            *self.asked.lock().unwrap() += 1;
            *self.state.lock().unwrap() = *self.answer.lock().unwrap();
        }
        fn open_settings(&self) {
            *self.settings_opened.lock().unwrap() += 1;
        }
        fn input(&self) -> Option<String> {
            self.input.lock().unwrap().clone()
        }
        fn facts(&self) -> Option<String> {
            self.facts.lock().unwrap().clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakePhoneMic;
    use super::*;

    #[test]
    fn the_phones_own_microphones_come_after_the_stats_and_only_on_a_phone() {
        assert_eq!(with_facts("the stats".into(), None), "the stats", "a computer adds nothing");
        let phone = FakePhoneMic::new(Access::NotAsked);
        let t = with_facts("the stats".into(), Some(&phone));
        assert!(t.starts_with("the stats\n\n") && t.contains("does not tell apps"), "{t}");
        *phone.facts.lock().unwrap() = Some("1|-37.0|-|-|\n".into());
        let t = with_facts("the stats".into(), Some(&phone));
        assert!(t.starts_with("the stats\n\n") && t.contains("-37.0 dBFS"), "{t}");
        assert_eq!(*phone.asked.lock().unwrap(), 0, "reading the numbers asks for nothing");
    }

    #[test]
    fn the_phones_numbers_mean_what_the_java_side_says() {
        let all = [(0, Access::Granted), (1, Access::NotAsked), (2, Access::DeniedOnce), (3, Access::Blocked), (4, Access::Asking), (99, Access::NotAsked), (-1, Access::NotAsked)];
        for (code, access) in all {
            assert_eq!(Access::from_code(code), access, "{code}");
        }
    }

    #[test]
    fn the_first_time_the_reason_comes_before_the_question() {
        let Next::Ask { text, button } = next(Access::NotAsked) else { panic!("not asked yet must show the reason") };
        assert!(text.contains("listens") && text.contains("only while a measurement runs"), "{text}");
        assert!(button.contains("allow"), "{button}");
    }

    #[test]
    fn a_no_says_what_is_lost_and_how_to_switch_it_on() {
        let Next::Ask { text, .. } = next(Access::DeniedOnce) else { panic!("one no may be asked about once more") };
        assert!(text.contains("can't measure the room") && text.contains("Everything else still works") && text.contains("allow it now"), "{text}");
        let Next::Settings { text, button } = next(Access::Blocked) else { panic!("two no's lead to the settings") };
        assert!(text.contains("Settings") && text.contains("Permissions") && text.contains("Microphone") && text.contains("sonostune"), "{text}");
        assert!(button.contains("settings"), "{button}");
    }

    #[test]
    fn nothing_is_shown_to_press_while_the_question_is_up_and_nothing_stops_a_granted_mic() {
        assert!(matches!(next(Access::Asking), Next::Wait(_)));
        assert_eq!(next(Access::Granted), Next::Ready);
    }

    #[test]
    fn every_word_comes_from_the_language_file() {
        crate::i18n::tests::in_language("xx", || {
            for a in [Access::NotAsked, Access::DeniedOnce, Access::Blocked, Access::Asking] {
                let said = match next(a) {
                    Next::Wait(t) => t,
                    Next::Ask { text, button } | Next::Settings { text, button } => format!("{text} {button}"),
                    Next::Ready => unreachable!(),
                };
                // the reason and the button are two messages, the wait is one
                assert!(said.starts_with("xx: ") && (a == Access::Asking || said.contains(" xx: ")), "{a:?}: {said}");
            }
            assert!(input_name(Some("usb|Blue Yeti")).starts_with("xx: "));
        });
    }

    #[test]
    fn the_microphone_is_named_before_measuring() {
        assert_eq!(input_name(Some("builtin|Pixel 8")), "the phone's own microphone");
        assert_eq!(input_name(None), "the phone's own microphone", "when the phone can't say");
        assert_eq!(input_name(Some("headset|Galaxy Buds")), "the microphone of your headset (Galaxy Buds)");
        assert_eq!(input_name(Some("usb|")), "a USB microphone");
        assert_eq!(input_name(Some("weird|Thing")), "a microphone (Thing)");
        assert_eq!(input_name(Some("nobar")), "the phone's own microphone");
        assert!(!input_name(Some("usb|Bad\nName")).contains('\n'), "control characters from a device name never reach the screen");
    }

    #[test]
    fn the_fake_phone_follows_the_rules_of_the_asking() {
        let phone = FakePhoneMic::new(Access::NotAsked);
        *phone.answer.lock().unwrap() = Access::DeniedOnce;
        assert!(matches!(next(phone.access()), Next::Ask { .. }));
        phone.ask();
        assert_eq!(phone.access(), Access::DeniedOnce);
        *phone.answer.lock().unwrap() = Access::Blocked;
        phone.ask();
        assert!(matches!(next(phone.access()), Next::Settings { .. }));
        assert_eq!(*phone.asked.lock().unwrap(), 2);
    }
}
