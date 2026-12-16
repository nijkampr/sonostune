//! The Android entry point. The Gradle project next to this file starts a
//! `GameActivity`, which loads this library and calls `android_main`.
//! Everything here is empty on other systems.

#![cfg(target_os = "android")]

mod bridge;
mod phone;

use android_activity::AndroidApp;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JString};
use jni::EnvUnowned;

/// Logging to logcat. Safe to call again; both the window's process and the service's process need it.
fn init_log() {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("sonostune"));
}

#[no_mangle]
fn android_main(app: AndroidApp) {
    init_log();
    // Settings live in the app's own folder. Set this before anything reads it.
    if let Some(dir) = app.internal_data_path() {
        std::env::set_var("SONOSTUNE_CONFIG", dir.join("sonostune"));
        // Temporary files (the spoken message's sound file) go in the app's own folder: the system's default, /data/local/tmp,
        // is not ours to write to. A run that was killed left its folder behind: take it away before any new one is made.
        let tmp = dir.join("tmp");
        if std::fs::create_dir_all(&tmp).is_ok() {
            std::env::set_var("TMPDIR", &tmp);
            sonostune::ui::gui::clear_temporary_leftovers(&tmp);
        }
    }
    if let Err(e) = sonostune::ui::gui::run_android(app) {
        log::error!("{e}");
    }
    // The window is over: closed, or the activity destroyed (the speaker is put back by now). winit makes one
    // event loop per process, so a window that opens again needs a new process. End this one at once: no
    // clean-up of a window that is gone. The notification's service lives in its own process (the manifest).
    // the multicast lock is let go by Java when the window is destroyed; this covers a loop that ended by itself.
    // _exit runs no destructors, so a search that still holds the lock would never let it go otherwise.
    sonostune::app::find::release_all();
    log::info!("the window is over, ending the window's process");
    unsafe { libc::_exit(0) }
}

/// MainActivity.onCreate calls this before the Rust side starts: the window then counts only destroys after this point.
/// It is also where the phone's side of a search is handed over (the class is found here, in a call Java made).
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_windowCreated<'a>(mut env: EnvUnowned<'a>, class: JClass<'a>) {
    init_log();
    sonostune::ui::gui::activity_created();
    env.with_env(|env| -> jni::errors::Result<()> {
        phone::register(env, &class);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `App.onCreate` calls this first in every process (the window's and the service's), with the phone's language
/// (`Locale.getDefault().toLanguageTag()`) and the app's files folder. The language is chosen here, before any message is made:
/// the one picked in the window (kept in the settings folder), else the phone's, else English. Only the first choice counts.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_language<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, tag: JString<'a>, files_dir: JString<'a>) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        // the same folder android_main names (internal_data_path is the files folder)
        let saved = sonostune::adapters::store::FileStore::at(std::path::Path::new(&files_dir.to_string()).join("sonostune")).saved_language();
        sonostune::i18n::init_with(saved.as_deref(), Some(&tag.to_string()));
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity calls this with the phone's text size setting, when it opens and when the setting changes. The window follows it.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_textScale<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, scale: f32) {
    // through with_env, so a panic throws in Java instead of aborting the process
    env.with_env(|_env| -> jni::errors::Result<()> {
        sonostune::ui::gui::set_text_scale(scale);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity calls this with whether the phone allows animations, when it opens and when it comes back to the front.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_animations<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, on: jni::sys::jboolean) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        sonostune::ui::gui::set_animations(on);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity calls this with the spaces the phone keeps for itself, in dp, when the window opens and when they change (the phone is turned,
/// the keyboard comes or goes). The window keeps clear of them itself.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_insets<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, left: f32, top: f32, right: f32, bottom: f32, keyboard: f32) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        sonostune::ui::gui::set_insets(left, top, right, bottom, keyboard);
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Another app shared something (#41), passed on by MainActivity: a file ("file", with the content address) or a text. It is only kept,
/// after a check, until a room is picked and the person says yes. Never logged: the address is the person's.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_shared<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, kind: JString<'a>, value: JString<'a>, name: JString<'a>, mime: JString<'a>) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        sonostune::app::incoming::receive(&kind.to_string(), &value.to_string(), &name.to_string(), &mime.to_string());
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity.onDestroy calls this, so the Rust side knows to stop (winit does not pass the event on).
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_windowGone<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        sonostune::ui::gui::activity_destroyed();
        // a search that is still running must not keep the multicast lock
        sonostune::app::find::release_all();
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity.onResume calls this when the person came back from the settings with the home network now allowed: a window
/// that said it found nothing looks again.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_lookAgain<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        sonostune::ui::gui::look_again();
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity.onStop calls this (#38): the window is off the screen, so any measurement stops and puts the speaker back.
/// It waits a moment for that (see `bridge::window_stopped`), on the main thread, and answers a line of JSON for the log.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_windowStopped<'a>(env: EnvUnowned<'a>, _class: JClass<'a>) -> JString<'a> {
    init_log();
    let mut env = env;
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::window_stopped()) }).resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity.onStart calls this: the window is on the screen again, so the readers that paused in `windowStopped` read now.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_windowShown<'a>(_env: EnvUnowned<'a>, _class: JClass<'a>) {
    sonostune::app::screen::set_on_screen(true);
}

/// MainActivity gives each press of the phone's volume keys here: 1 for up, -1 for down. It runs on the activity's
/// own thread, so it only counts the press and wakes the window; nothing here touches the network. True when the
/// window took the key, and Java then keeps the phone's own volume from changing.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_volumeKey<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, direction: jni::sys::jint) -> jni::sys::jboolean {
    // a panic throws in Java (which then lets the phone take the key) instead of aborting the process
    env.with_env(|_env| -> jni::errors::Result<_> { Ok(sonostune::ui::gui::volume_key(direction)) }).resolve::<ThrowRuntimeExAndDefault>()
}

/// MainActivity gives each press of Back here (#205). True when the window went one screen back (sound to room), and Java
/// then keeps the activity open; false when there is nothing to go back to, and Java lets Back leave the app.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_backPressed<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>) -> jni::sys::jboolean {
    env.with_env(|_env| -> jni::errors::Result<_> { Ok(sonostune::ui::gui::back_key()) }).resolve::<ThrowRuntimeExAndDefault>()
}

// The two calls the foreground service makes (nl.itsrene.tune.Bridge). Each takes the speaker's address
// and gives back one line of JSON. They do network work: call them off the main thread.

/// Run `call` on the address Java gave, and hand its answer back as a Java string.
fn answer<'a>(mut env: EnvUnowned<'a>, address: JString<'a>, call: fn(&str) -> String) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, call(&address.to_string())) }).resolve::<ThrowRuntimeExAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_now<'a>(env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>) -> JString<'a> {
    answer(env, address, bridge::now)
}

/// The clock rules (#88). The alarm's job in the service's process calls these, with the settings folder
/// (that process never ran `android_main`). Off the main thread: they read files, and the second talks to the speaker.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_clockEdges<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, dir: JString<'a>, minute: i32) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::clock_edges(&dir.to_string(), minute)) }).resolve::<ThrowRuntimeExAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_clockApply<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, dir: JString<'a>, minute: i32) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::clock_apply(&dir.to_string(), minute)) }).resolve::<ThrowRuntimeExAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_pause<'a>(env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>) -> JString<'a> {
    answer(env, address, bridge::pause)
}

// The calls the media notification makes (nl.itsrene.tune.Bridge): the same, one line of JSON each, off the main thread.

#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_resume<'a>(env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>) -> JString<'a> {
    answer(env, address, bridge::resume)
}

#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_next<'a>(env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>) -> JString<'a> {
    answer(env, address, bridge::next)
}

#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_previous<'a>(env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>) -> JString<'a> {
    answer(env, address, bridge::previous)
}

/// The window picked a speaker: this address means this unit (its id) from now on. Nothing is sent to another speaker at the address.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_expect<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>, unit: JString<'a>) {
    env.with_env(|_env| -> jni::errors::Result<()> {
        bridge::expect(&address.to_string(), &unit.to_string());
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// The phone's volume keys outside the window: `presses` is up minus down since the last call, `config` the settings folder
/// (the service's process does not get it from the environment). Held to a few steps, and to the key limit, in Rust.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_volumeKeys<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, address: JString<'a>, presses: jni::sys::jint, config: JString<'a>, recheck: jni::sys::jint) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::volume_keys(&address.to_string(), i64::from(presses), &config.to_string(), recheck != 0)) }).resolve::<ThrowRuntimeExAndDefault>()
}

/// A profile from a long-press shortcut on the app icon (#145): applied to the room last used. `folder` is the settings folder. Off the main thread.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_profile<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, folder: JString<'a>, name: JString<'a>) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::profile(&folder.to_string(), &name.to_string())) }).resolve::<ThrowRuntimeExAndDefault>()
}

/// An NFC tag was tapped (#145): `link` is the text on it, checked in Rust before anything is applied. Off the main thread.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_tag<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, folder: JString<'a>, link: JString<'a>) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::tag(&folder.to_string(), &link.to_string())) }).resolve::<ThrowRuntimeExAndDefault>()
}

/// The names of the profiles the app icon's shortcuts are made for, one per line. Reads files only.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_profileNames<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, folder: JString<'a>) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::profile_names(&folder.to_string())) }).resolve::<ThrowRuntimeExAndDefault>()
}

/// The widget and the quick settings tile (#40): one command for the room last used. `folder` is the app's settings folder
/// (this process never runs `android_main`, so Java says where it is) and `command` is one of the words of `favourite::Command`.
/// Like the calls above it does network work: call it off the main thread.
#[no_mangle]
pub extern "system" fn Java_nl_itsrene_tune_Bridge_favourite<'a>(mut env: EnvUnowned<'a>, _class: JClass<'a>, folder: JString<'a>, command: JString<'a>) -> JString<'a> {
    init_log();
    env.with_env(|env| -> jni::errors::Result<_> { JString::from_str(env, bridge::favourite(&folder.to_string(), &command.to_string())) }).resolve::<ThrowRuntimeExAndDefault>()
}
