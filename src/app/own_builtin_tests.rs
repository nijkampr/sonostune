//! Your own version of one of the four built-in profiles (film, music, late, party): who gets it, how the original comes
//! back, and that a damaged one is never quietly the built-in. The uses that have their own test rig (a hold, an automatic
//! rule, a backup, the window) have their tests next to them.

use super::fakes::{FakeSpeaker, MemStore};
use super::ports::Store;
use super::{complete, control, share, tag};
use crate::domain::{profile, Setting, Value};

fn own_music(sp: &FakeSpeaker, store: &MemStore) {
    sp.edit(|s| (s.sub, s.bass) = (-6, 5));
    control::save_profile(sp, store, "Music").unwrap();
    sp.edit(|s| (s.sub, s.bass) = (0, 0));
}

fn sub_of(sound: &[(Setting, Value)]) -> Value {
    sound.iter().find(|(s, _)| *s == Setting::Sub).unwrap().1
}

#[test]
fn saving_into_a_built_in_name_keeps_your_own_version_apart_from_the_saved_profiles() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    sp.edit(|s| s.sub = -6);
    let said = control::save_profile(&sp, &store, "MUSIC").unwrap();
    assert!(said.contains("'music' now has your own sound") && said.contains("sonostune remove music"), "{said}");
    assert_eq!(store.changed_built_ins(), ["music"]);
    assert!(store.saved_profiles().is_empty(), "it is not a fifth profile");
    assert!(control::profiles(&store).iter().filter(|(n, _)| n == "music").count() == 1);
    let window = control::save_profile_in_window(&sp, &store, "late").unwrap();
    assert!(window.contains("Put the original back") && !window.contains("sonostune remove"), "{window}");
    assert_eq!(store.changed_built_ins(), ["music", "late"], "in the order of the four");
    // saving over your earlier own version says that it replaced it, on the command line and in the window, and a first one does not
    assert!(!said.contains("replaced") && !window.contains("replaced"));
    let again = control::save_profile(&sp, &store, "music").unwrap();
    assert!(again.contains("replaced your earlier one") && again.contains("sonostune remove music"), "{again}");
    let again = control::save_profile_in_window(&sp, &store, "Late").unwrap();
    assert!(again.contains("replaced your earlier one") && again.contains("Put the original back"), "{again}");
    // a name that can't be a file is still refused
    assert!(control::save_profile(&sp, &store, "no good!").is_err());
}

#[test]
fn every_capital_spelling_is_one_profile() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    for name in ["music", "Music", "MUSIC", "mUSIC"] {
        assert_eq!(sub_of(&control::profile_sound(&store, name).unwrap()), Value::Level(-6), "{name}");
        control::apply_profile(&sp, &store, name).unwrap();
        assert_eq!((sp.state().sub, sp.state().bass), (-6, 5), "{name}");
        sp.edit(|s| (s.sub, s.bass) = (0, 0));
    }
    // saving again under other capitals replaces the same one
    sp.edit(|s| s.sub = 2);
    control::save_profile(&sp, &store, "mUsIc").unwrap();
    assert_eq!(store.changed_built_ins(), ["music"]);
    assert_eq!(sub_of(&control::profile_sound(&store, "Music").unwrap()), Value::Level(2));
}

#[test]
fn without_an_own_version_every_name_gives_the_built_in_sound_and_other_profiles_are_untouched() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    let original = profile::built_in("film").unwrap();
    assert_eq!(control::profile_sound(&store, "Film").unwrap(), original, "film was not changed");
    store.save_profile("evening", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
    assert_eq!(control::profile_sound(&store, "evening").unwrap().len(), 1);
    assert!(control::profile_sound(&store, "nope").is_err());
}

#[test]
fn putting_the_original_back_removes_only_your_version_and_says_so() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    let said = control::remove_profile(&store, "MUSIC").unwrap();
    assert!(said.contains("'music' has its original sound again"), "{said}");
    assert_eq!(control::profile_sound(&store, "music").unwrap(), profile::built_in("music").unwrap());
    assert!(store.changed_built_ins().is_empty());
    // one that was not changed: it is the original, and nothing was removed
    let again = control::remove_profile(&store, "music").unwrap();
    assert!(again.contains("still has its original sound") && again.contains("nothing was removed"), "{again}");
    // a profile that is not saved is still an error
    assert!(control::remove_profile(&store, "nothing").is_err());
}

#[test]
fn a_damaged_own_version_is_an_error_that_says_what_to_do_and_never_the_built_in() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    store.damage_own_profile("music");
    for name in ["music", "Music"] {
        let e = control::profile_sound(&store, name).unwrap_err().to_string();
        assert!(e.contains("sonostune remove music") && e.contains("sonostune save music"), "{e}");
        let before = sp.state().sound();
        assert!(control::apply_profile(&sp, &store, name).is_err());
        assert_eq!(sp.state().sound(), before, "nothing was written");
        assert!(share::export(&store, name).is_err());
    }
    assert_eq!(store.changed_built_ins(), ["music"], "it still shows as changed, so it can be put back");
    // putting the original back works on a damaged one
    assert!(control::remove_profile(&store, "music").unwrap().contains("original sound again"));
    assert!(control::profile_sound(&store, "music").is_ok());
}

#[test]
fn sharing_gives_your_own_version_and_a_shared_text_never_replaces_one_of_the_four_without_asking() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    let text = share::export(&store, "Music").unwrap();
    let other = MemStore::default();
    // the name on the text is one of the four: it is left off, and a name is asked for
    assert!(share::import_with(&other, &text, None, || share::Room::Unchecked).is_err());
    // typing one of the four as the name is refused here: the window asks first and then uses import_over
    for name in ["music", "Film"] {
        let e = share::import_with(&other, &text, Some(name), || share::Room::Unchecked).unwrap_err().to_string();
        assert!(e.contains("built-in"), "{e}");
    }
    assert!(other.changed_built_ins().is_empty());
    let said = share::import_over(None, &other, &text, "FILM").unwrap();
    assert!(said.contains("film"), "{said}");
    assert_eq!(other.changed_built_ins(), ["film"]);
    assert_eq!(sub_of(&control::profile_sound(&other, "film").unwrap()), Value::Level(-6));
    // import_over is only for the four: any other name that is taken is still refused
    other.save_profile("mine", &vec![(Setting::Sub, Value::Level(1))]).unwrap();
    assert!(share::import_over(None, &other, &text, "mine").is_err());
}

#[test]
fn a_tag_and_a_shortcut_name_the_built_in_profile_and_get_your_version() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    assert!(tag::link_for_tag(&store, "Living room", "Music").is_ok());
    assert!(tag::link_for_tag(&store, "Living room", "nope").is_err());
    store.damage_own_profile("music");
    // the name is still a profile: applying it says the version can't be read
    assert!(control::apply_profile(&sp, &store, "Music").unwrap_err().to_string().contains("sonostune remove music"));
    assert_eq!(tag::shortcut_names(&store)[..4], ["film", "music", "late", "party"]);
}

#[test]
fn completion_offers_a_changed_one_to_remove_and_lists_each_name_once() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    assert!(complete::saved_profile_names(&store).is_empty());
    own_music(&sp, &store);
    assert_eq!(complete::saved_profile_names(&store), ["music"]);
    assert_eq!(complete::profile_names(&store), ["film", "late", "music", "party"]);
}

#[test]
fn the_names_a_person_can_save_keep_the_old_rule_for_new_profiles() {
    for name in ["music", "MUSIC", "Late"] {
        assert!(profile::check_name(name).is_err(), "{name}: a new profile can't take it");
    }
}

#[test]
fn a_shared_text_named_after_one_of_the_four_is_found_so_the_window_can_ask() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    let text = share::export(&store, "Music").unwrap();
    // no name typed: the text's own name decides, in any capitals
    assert_eq!(share::built_in_named(&text, ""), Some("music"));
    assert_eq!(share::built_in_named(&text, "  "), Some("music"));
    // a typed name wins over the text's
    assert_eq!(share::built_in_named(&text, "LATE"), Some("late"));
    assert_eq!(share::built_in_named(&text, "evening"), None);
    // another name, or something that is no shared text: not one of the four (the import says what is wrong)
    let other = share::export(&{ let s = MemStore::default(); s.save_profile("evening", &vec![(Setting::Sub, Value::Level(1))]).unwrap(); s }, "evening").unwrap();
    assert_eq!(share::built_in_named(&other, ""), None);
    assert_eq!(share::built_in_named("music", ""), None);
    // without the say-so it still asks for another name, and writes nothing
    let target = MemStore::default();
    assert!(share::import_with(&target, &text, None, || share::Room::Unchecked).unwrap_err().to_string().contains("name"));
    assert!(target.changed_built_ins().is_empty());
}

#[test]
fn a_damaged_own_version_has_one_text_for_the_command_line_and_one_for_the_window() {
    let (sp, store) = (FakeSpeaker::new(), MemStore::default());
    own_music(&sp, &store);
    store.damage_own_profile("music");
    let e = control::profile_sound(&store, "music").unwrap_err();
    let line = e.to_string();
    assert!(line.contains("sonostune remove music"), "{line}");
    let window = control::window_text(&*e);
    assert!(window.contains(&crate::i18n::msg!("window-builtin-original-back")), "{window}");
    assert!(!window.contains("sonostune") && !window.contains("own-profiles") && !window.contains('/'), "{window}");
    // any other error is shown as it is
    let other: Box<dyn std::error::Error + Send + Sync> = "no".into();
    assert_eq!(control::window_text(&*other), "no");
}
