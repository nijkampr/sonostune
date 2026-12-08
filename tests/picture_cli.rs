//! "sonostune measure --show ... --picture ..." from the outside. It reads a saved measurement and
//! writes a file: no speaker is asked anything, no noise plays and nothing opens a network
//! connection. The settings folder is a fresh temporary one.
#![cfg(feature = "measure")]

use std::path::PathBuf;
use std::process::{Command, Output};

use sonostune::adapters::store::curve_csv;
use sonostune::domain::measurement::{Band, Curve};
use sonostune::domain::Change;

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("sonostune-picture-cli-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sonostune")).args(args).env("SONOSTUNE_CONFIG", &self.0).env_remove("NO_COLOR").env_remove("SONOSTUNE_LANGUAGE").output().unwrap()
    }

    /// A saved measurement the command can read, named like the real ones.
    fn saved(&self) -> PathBuf {
        let band = |hz: f64, diff: f64| Band { hz, on_db: diff, off_db: 0.0, diff_db: diff, null_db: 0.3, ci_db: 0.5, snr_db: 20.0 };
        let c = Curve {
            bands: vec![band(100.0, -3.0), band(1000.0, 2.0), band(5000.0, 0.1)],
            offset_db: 0.0,
            pairs: 3,
            secs: 10.0,
            vol: 20,
            mic: "Test Mic".into(),
            mic_sr: 48_000,
            when: 1_796_632_800,
            change: Change::trueplay(),
            file: None,
            software: String::new(),
            dials: Vec::new(),
            room: String::new(),
            seat: String::new(),
        };
        let file = self.0.join("one.csv");
        std::fs::write(&file, curve_csv::to_csv(&c)).unwrap();
        file
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn say(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))
}

#[test]
fn a_saved_measurement_becomes_a_png() {
    let home = Home::new("ok");
    let csv = home.saved();
    let out = home.0.join("out.png");
    let o = home.run(&["measure", "--show", csv.to_str().unwrap(), "--picture", out.to_str().unwrap()]);
    assert!(o.status.success(), "{}", say(&o));
    assert!(say(&o).contains("Saved the picture to"), "{}", say(&o));
    let bytes = std::fs::read(&out).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    // the window's button makes the same picture from the same measurement (the zone is the computer's)
    let c = curve_csv::load(&csv).unwrap();
    assert_eq!(bytes, sonostune::ui::picture::png(&c, sonostune::adapters::clock::local_offset()).unwrap());
}

#[test]
fn the_newest_saved_measurement_is_last() {
    let home = Home::new("last");
    let csv = home.saved();
    std::fs::create_dir_all(home.0.join("curves")).unwrap();
    std::fs::copy(&csv, home.0.join("curves").join("trueplay-1796632800.csv")).unwrap();
    let out = home.0.join("last.png");
    let o = home.run(&["measure", "--show", "last", "--picture", out.to_str().unwrap()]);
    assert!(o.status.success(), "{}", say(&o));
    assert!(out.exists());
}

#[test]
fn nothing_saved_says_so_and_writes_nothing() {
    let home = Home::new("none");
    let out = home.0.join("none.png");
    let o = home.run(&["measure", "--show", "last", "--picture", out.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(say(&o).contains("no saved measurements"), "{}", say(&o));
    assert!(!out.exists());
}

#[test]
fn a_name_that_is_not_png_is_refused_and_a_picture_needs_show() {
    let home = Home::new("name");
    let csv = home.saved();
    let o = home.run(&["measure", "--show", csv.to_str().unwrap(), "--picture", home.0.join("x.jpg").to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(say(&o).contains(".png"), "{}", say(&o));
    // a file that is already there is left as it is
    let mine = home.0.join("mine.png");
    std::fs::write(&mine, b"mine").unwrap();
    let o = home.run(&["measure", "--show", csv.to_str().unwrap(), "--picture", mine.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(say(&o).contains("already a file"), "{}", say(&o));
    assert_eq!(std::fs::read(&mine).unwrap(), b"mine");
    // the microphone test never goes with a saved measurement: --picture can't open the microphone
    for args in [&["measure", "--mic-test", "--show", "last"][..], &["measure", "--mic-test", "--show", "last", "--picture", "x.png"][..], &["measure", "--mic-test", "--picture", "x.png"][..]] {
        let o = home.run(args);
        assert!(!o.status.success(), "{args:?}");
        assert!(say(&o).contains("cannot be used with"), "{args:?}: {}", say(&o));
        assert!(!say(&o).contains("listening"), "{args:?}: the microphone was opened");
    }
    // --picture alone would start measuring: clap refuses before anything happens
    let o = home.run(&["measure", "--picture", home.0.join("x.png").to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(say(&o).contains("--show"), "{}", say(&o));
}
