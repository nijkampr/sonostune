//! The Android entry point. The Gradle project next to this file starts a
//! `GameActivity`, which loads this library and calls `android_main`.
//! Everything here is empty on other systems.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;

#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("sonostune"));
    // Settings live in the app's own folder. Set this before anything reads it.
    if let Some(dir) = app.internal_data_path() {
        std::env::set_var("SONOSTUNE_CONFIG", dir.join("sonostune"));
    }
    if let Err(e) = sonostune::ui::gui::run_android(app) {
        log::error!("{e}");
    }
}
