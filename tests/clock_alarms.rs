//! The window tells the phone when the clock rules change, and asks whether alarms may come late (#88). The phone's side
//! is installed once per process, so this is a test of its own.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use sonostune::app::clock::{install, may_be_late, rules_changed, Alarms};

struct Phone {
    changed: AtomicUsize,
    late: bool,
}

impl Alarms for Phone {
    fn rules_changed(&self) {
        self.changed.fetch_add(1, Ordering::SeqCst);
    }
    fn may_be_late(&self) -> bool {
        self.late
    }
}

#[test]
fn a_computer_has_no_alarms_and_a_phone_hears_about_every_change() {
    // nothing installed: nothing happens, and the window knows it is not on a phone
    rules_changed();
    assert_eq!(may_be_late(), None);
    let phone = Arc::new(Phone { changed: AtomicUsize::new(0), late: true });
    install(phone.clone());
    rules_changed();
    rules_changed();
    assert_eq!(phone.changed.load(Ordering::SeqCst), 2);
    assert_eq!(may_be_late(), Some(true));
    // the first one stays: a second install changes nothing
    install(Arc::new(Phone { changed: AtomicUsize::new(0), late: false }));
    assert_eq!(may_be_late(), Some(true));
}
