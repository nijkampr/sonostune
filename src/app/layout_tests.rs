//! Which speaker does which job (#273): the system check, a backup and a restore. All reads, against the fakes.

use std::time::Duration;

use super::backup::{apply, plan, take, Stopper};
use super::check::{check, check_against, Against};
use super::fakes::{FakeEvents, FakePairing, FakeSpeaker, FakeSurvey, FakeUnit, MemStore};
use super::ports::{Described, Speaker};
use crate::domain::backup::{decode, encode, Backup};
use crate::domain::channels::{Channels, Difference, Job};
use crate::domain::check::Pairing;
use crate::domain::Player;

const ARC: &str = "RINCON_AAAA01400";
const SUB: &str = "RINCON_BBBB01400";
const LR: &str = "RINCON_CCCC01400";
const RR: &str = "RINCON_DDDD01400";
const SUB2: &str = "RINCON_EEEE01400";

fn described(id: &str, room: &str, model: &str) -> Option<Described> {
    Some(Described { unit: id.into(), room: room.into(), model: model.into(), software: "98.1-83231 (16.2)".into() })
}

/// A room whose main unit is `ARC` at 192.168.1.50, with the other units of `parts` (id, model) as speakers that are not rooms,
/// and `map` as the main unit's map of who plays what. A part left out of `parts` is a unit the map names that the network
/// does not show.
fn house(map: &str, parts: &[(&str, &str)]) -> FakeSurvey {
    let main = Pairing { sub: map.contains("SW"), surrounds: map.contains("LR"), stereo_pair: map.contains("RF,RF"), ..Pairing::default() };
    let mut units = vec![FakeUnit { address: "192.168.1.50".into(), described: described(ARC, "Living Room", "Sonos Arc Ultra"), pairing: FakePairing::Answers(main) }];
    for (i, (id, model)) in parts.iter().enumerate() {
        units.push(FakeUnit { address: format!("192.168.1.{}", 51 + i), described: described(id, "Living Room", model), pairing: FakePairing::Answers(Pairing { satellite: true, ..Pairing::default() }) });
    }
    let mut survey = FakeSurvey::with(units);
    // like a real room: the search finds the main unit only, and the layout lists the others with an address
    survey.searched.addresses = vec!["192.168.1.50".into()];
    survey.listed = parts.iter().enumerate().map(|(i, (id, _))| (id.to_string(), format!("192.168.1.{}", 51 + i))).collect();
    survey.channels.insert("192.168.1.50".into(), Channels::read(Some(map)));
    survey
}

fn run(survey: &FakeSurvey, against: Option<&Against>) -> crate::domain::check::Report {
    let events = FakeEvents::new(Duration::from_secs(60));
    check_against(survey, &move |_| Box::new(events.clone()), Duration::from_millis(20), against)
}

fn layout_part(text: &str) -> String {
    text.lines().skip_while(|l| !l.contains("What each speaker does")).take_while(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

/// The map of a real Arc Ultra with a Sub 4 and two Era 300 rears (the upward channels are LTR and RTR), with made up ids.
const FULL: &str = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:LR,LTR;RINCON_DDDD01400:RR,RTR";

fn backup_of(map: &str) -> Backup {
    let survey = house(map, &[]);
    let r = run(&survey, None);
    // a backup room carries the main unit's id, as `take` writes it
    let mut b = Backup { created: 1_765_187_000, ..Backup::default() };
    b.rooms.push(crate::domain::backup::RoomEntry {
        id: ARC.into(),
        name: "Living Room".into(),
        model: r.speakers[0].model.clone(),
        has: Default::default(),
        settings: Vec::new(),
        group: crate::domain::backup::Grouping::Alone,
        layout: Channels::read(Some(map)).seats_for(ARC).unwrap_or_default(),
    });
    b
}

#[test]
fn a_bar_on_its_own_says_nothing_about_a_layout() {
    let r = run(&house("RINCON_AAAA01400:LF,RF", &[]), None);
    let text = r.text();
    assert!(!text.contains("What each speaker does"), "{text}");
    // a speaker that gives no map at all says nothing either
    assert!(!run(&house("", &[]), None).text().contains("What each speaker does"));
    // the data is there for a script, in the documented fields
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!(v["speakers"][0]["layout"]["speakers"][0]["job"], "front");
    assert!(serde_json::from_str::<serde_json::Value>(&crate::ui::json::check(&run(&house("", &[]), None))).unwrap()["speakers"][0]["layout"].is_null());
}

#[test]
fn a_bar_with_a_sub_lists_both_with_their_models() {
    let text = run(&house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &[(SUB, "Sonos Sub")]), None).text();
    assert!(text.contains("    What each speaker does in this room:\n      Front speaker, left and right: Sonos Arc Ultra\n      Sub: Sonos Sub\n"), "{text}");
}

#[test]
fn a_bar_with_rears_and_a_sub_lists_each_speaker_front_first_and_the_sub_last() {
    let text = run(&house(FULL, &[(SUB, "Sonos Sub"), (RR, "Sonos One SL"), (LR, "Sonos One SL")]), None).text();
    let want = "    What each speaker does in this room:
      Front speaker, left and right: Sonos Arc Ultra
      Left rear speaker: Sonos One SL
      Right rear speaker: Sonos One SL
      Sub: Sonos Sub
";
    assert!(text.contains(want), "{text}");
    // rears alone
    let text = run(&house("RINCON_AAAA01400:LF,RF;RINCON_CCCC01400:LR,LTR;RINCON_DDDD01400:RR,RTR", &[(LR, "Sonos One"), (RR, "Sonos One")]), None).text();
    assert!(text.contains("      Left rear speaker: Sonos One\n      Right rear speaker: Sonos One\n") && !text.contains("Sub:"), "{text}");
}

#[test]
fn two_subs_are_two_lines() {
    let map = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_EEEE01400:SW";
    let text = run(&house(map, &[(SUB, "Sonos Sub"), (SUB2, "Sonos Sub Mini")]), None).text();
    assert!(text.contains("      Sub: Sonos Sub\n      Sub: Sonos Sub Mini\n"), "{text}");
}

#[test]
fn a_stereo_pair_and_a_pair_with_a_sub() {
    let pair = "RINCON_AAAA01400:LF,LF;RINCON_CCCC01400:RF,RF";
    let text = run(&house(pair, &[(LR, "Sonos Era 100")]), None).text();
    assert!(text.contains("      Left speaker of the pair: Sonos Arc Ultra\n      Right speaker of the pair: Sonos Era 100\n"), "{text}");
    let with_sub = format!("{pair};RINCON_BBBB01400:SW");
    let text = run(&house(&with_sub, &[(LR, "Sonos Era 100"), (SUB, "Sonos Sub")]), None).text();
    assert!(text.contains("      Right speaker of the pair: Sonos Era 100\n      Sub: Sonos Sub\n"), "{text}");
}

#[test]
fn a_map_that_cannot_be_read_says_so_and_never_shows_a_layout() {
    let r = run(&house("RINCON_AAAA01400;;garbage", &[(SUB, "Sonos Sub")]), None);
    let text = r.text();
    assert!(text.contains("    What each speaker does in this room could not be read. Run the check again in a minute."), "{text}");
    assert!(!text.contains("Front speaker") && !text.contains("Sub:"), "{text}");
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!((v["speakers"][0]["layout"]["state"].as_str(), v["speakers"][0]["layout"]["speakers"].as_array().map(Vec::len)), (Some("map_unreadable"), Some(0)));
}

#[test]
fn a_channel_we_do_not_know_is_a_job_we_do_not_know() {
    let text = run(&house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:HF", &[(SUB, "Sonos Sub")]), None).text();
    assert!(text.contains("      A job sonostune doesn't know: Sonos Sub\n"), "{text}");
    assert!(!text.contains("Sub: Sonos Sub"), "never guessed as a Sub: {text}");
}

#[test]
fn a_speaker_the_map_names_but_the_network_does_not_show_is_not_found_now_and_never_removed() {
    let text = run(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One")]), None).text();
    assert!(text.contains("      Right rear speaker: not found now. Check that it is still part of this room in the Sonos app, then run the check again.\n"), "{text}");
    assert!(text.contains("      Left rear speaker: Sonos One\n"), "{text}");
    assert!(!text.contains("Compared with") && !text.contains("not part of"), "no backup, nothing is said to be removed: {text}");
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&run(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One")]), None))).unwrap();
    let seats = v["speakers"][0]["layout"]["speakers"].as_array().unwrap();
    let missing = seats.iter().find(|s| s["job"] == "right-rear").unwrap();
    assert_eq!((missing["status"].as_str(), missing["model"].is_null()), (Some("not_listed"), true));
}

#[test]
fn left_and_right_swapped_since_the_backup_is_said_as_such() {
    let backup = backup_of(FULL);
    let swapped = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:RR,RTR;RINCON_DDDD01400:LR,LTR";
    let survey = house(swapped, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]);
    let r = run(&survey, Some(&Against { backup: &backup, file: None, offset: 0 }));
    let text = r.text();
    assert!(text.contains("    Compared with your backup from 2025-12-08 09:43:20:\n      The left and the right rear speaker have swapped places since the backup. If that is not what you want, swap them back in the Sonos app.\n"), "{text}");
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    let d = &v["speakers"][0]["layout"]["compared_with"];
    assert_eq!((d["backup_made"].as_str(), d["differences"][0]["change"].as_str(), d["differences"][0]["job"].as_str(), d["differences"][0]["other_job"].as_str()), (Some("2025-12-08 09:43:20"), Some("swapped"), Some("left-rear"), Some("right-rear")));
}

#[test]
fn one_that_was_in_the_backup_and_is_not_in_the_layout_now_is_gone() {
    let backup = backup_of(FULL);
    // the right rear is no longer in the map (taken out of the room), and the network shows the others
    let survey = house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:LR,LTR", &[(SUB, "Sonos Sub"), (LR, "Sonos One")]);
    let text = run(&survey, Some(&Against { backup: &backup, file: None, offset: 0 })).text();
    assert!(text.contains("      Right rear speaker: it was part of this room in the backup. It is not part of it now. Check first that it is plugged in and on. If you did not take it out on purpose, add it to the room again in the Sonos app.\n"), "{text}");
    // the same layout: said to be the same
    let same = house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]);
    let text = run(&same, Some(&Against { backup: &backup, file: None, offset: 0 })).text();
    assert!(text.contains("    The speakers do the same jobs as in your backup from 2025-12-08 09:43:20.\n"), "{text}");
    // a speaker that is only off does not answer and is not "gone": the map still has it
    let mut off = house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]);
    off.units[3].described = None;
    let text = run(&off, Some(&Against { backup: &backup, file: None, offset: 0 })).text();
    assert!(text.contains("does not answer") && text.contains("The speakers do the same jobs") && !text.contains("not part of it now"), "{text}");
    // a speaker the layout does not list is not found now, and not gone either while the map has it
    let text = run(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One")]), Some(&Against { backup: &backup, file: None, offset: 0 })).text();
    assert!(text.contains("not found now") && text.contains("The speakers do the same jobs") && !text.contains("not part of it now"), "{text}");
}

#[test]
fn a_new_speaker_and_a_new_job_are_told_too_and_a_backup_of_another_room_or_an_older_one_compares_nothing() {
    let backup = backup_of("RINCON_AAAA01400:LF,RF");
    let survey = house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &[(SUB, "Sonos Sub")]);
    let text = run(&survey, Some(&Against { backup: &backup, file: None, offset: 0 })).text();
    assert!(text.contains("      Sub: this speaker was not part of this room in the backup.\n"), "{text}");
    let mut other = backup_of(FULL);
    other.rooms[0].id = "RINCON_OTHER01400".into();
    let mut older = backup_of(FULL);
    older.rooms[0].layout.clear();
    for b in [&other, &older] {
        let text = run(&survey, Some(&Against { backup: b, file: None, offset: 0 })).text();
        assert!(!text.contains("Compared with") && !text.contains("do the same jobs"), "{text}");
    }
    // a layout that cannot be read is not compared
    let text = run(&house("garbage", &[]), Some(&Against { backup: &backup_of(FULL), file: None, offset: 0 })).text();
    assert!(!text.contains("Compared with") && !text.contains("do the same jobs") && text.contains("could not be read"), "{text}");
}

#[test]
fn the_report_never_holds_a_unit_id() {
    let backup = backup_of(FULL);
    let r = run(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One")]), Some(&Against { backup: &backup, file: None, offset: 0 }));
    for shown in [r.text(), crate::ui::json::check(&r), format!("{r:?}")] {
        for secret in [ARC, SUB, LR, RR, "RINCON", "AAAA01400"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
    }
    // a model with an address in it is cleaned like every name
    let mut survey = house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &[(SUB, "Sonos Sub 192.168.1.77")]);
    survey.channels.insert("192.168.1.50".into(), Channels::read(Some("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW")));
    assert!(!run(&survey, None).text().contains("192.168.1.77"));
}

#[test]
fn the_layout_in_the_other_languages_is_whole_sentences() {
    let backup = backup_of(FULL);
    let survey = house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:RR,RTR;RINCON_DDDD01400:LR,LTR", &[(SUB, "Sonos Sub"), (LR, "Sonos One")]);
    crate::i18n::tests::in_language("nl", || {
        let text = run(&survey, Some(&Against { backup: &backup, file: None, offset: 0 })).text();
        assert!(text.contains("Wat elke speaker in deze kamer doet:") && text.contains("Rechter achterspeaker: Sonos One") && text.contains("Linker achterspeaker: nu niet gevonden."), "{text}");
        assert!(text.contains("Vergeleken met je back-up van 2025-12-08 09:43:20:") && text.contains("zijn sinds de back-up van plaats gewisseld"), "{text}");
    });
    crate::i18n::tests::in_language("xx", || {
        let text = run(&survey, Some(&Against { backup: &backup, file: None, offset: 0 })).text();
        let part = layout_part(&text);
        assert!(!part.is_empty());
        for line in part.lines().map(str::trim).filter(|l| !l.is_empty()) {
            assert!(line.starts_with("xx: "), "not in the language: {line}\n{text}");
        }
    });
}

// ---- backup and restore

fn bar() -> FakeSpeaker {
    FakeSpeaker::with_player(Player { address: "192.0.2.9".into(), uuid: ARC.into(), room: "Living room".into() }).with_model("Sonos Arc").stopped()
}

#[test]
fn a_backup_keeps_the_layout_and_reads_back_with_it() {
    let sp = bar();
    sp.set_channels(Channels::read(Some(FULL)));
    let taken = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap();
    let seats = &taken.backup.rooms[0].layout;
    assert_eq!(seats.iter().map(|s| (s.unit.as_str(), s.job.key())).collect::<Vec<_>>(), [(ARC, "front"), (SUB, "sub"), (LR, "left-rear"), (RR, "right-rear")]);
    assert_eq!(decode(&encode(&taken.backup)).unwrap(), taken.backup);
    // a speaker that gives no map is the main unit alone, and one that cannot be read keeps nothing: the backup still works
    sp.set_channels(Channels::None);
    let alone = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    assert_eq!(alone.rooms[0].layout.iter().map(|s| (s.unit.as_str(), s.job.key())).collect::<Vec<_>>(), [(ARC, "front")]);
    assert_eq!(decode(&encode(&alone)).unwrap(), alone);
    sp.set_channels(Channels::Unreadable);
    assert!(take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup.rooms[0].layout.is_empty());
}

/// What was written to a room by a restore of `b` after the volume was changed, and what the preview and the result said.
fn restore(b: &Backup, now: Channels) -> (Vec<crate::domain::Setting>, String, String, usize) {
    let sp = bar();
    sp.edit(|s| s.volume = 50);
    sp.set_channels(now);
    let store = MemStore::default();
    let rooms: [&dyn Speaker; 1] = [&sp];
    let p = plan(b, &rooms, &sp, &store);
    let result = apply(&p, &rooms, &sp, &store, &Stopper::default());
    assert!(result.is_ok(), "{}", result.text());
    (sp.writes(), p.text(), result.text(), p.count())
}

#[test]
fn a_restore_with_another_layout_says_so_and_sends_nothing_about_it() {
    let sp = bar();
    sp.edit(|s| s.volume = 33);
    sp.set_channels(Channels::read(Some(FULL)));
    let b = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    let (same_writes, same_preview, same_result, same_count) = restore(&b, Channels::read(Some(FULL)));
    assert!(!same_preview.contains("never changes how speakers") && !same_result.contains("never changes how speakers"), "{same_preview}");

    let swapped = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:RR,RTR;RINCON_DDDD01400:LR,LTR";
    let (writes, preview, result, count) = restore(&b, Channels::read(Some(swapped)));
    let note = "In Living room, the speakers are not set up the way they were in the backup. A restore never changes how speakers are set up, so this stays as it is.\n  The left and the right rear speaker have swapped places since the backup. If that is not what you want, swap them back in the Sonos app.";
    assert!(preview.contains(note), "{preview}");
    assert!(result.contains(note), "{result}");
    // the same writes as when nothing differs: the layout adds no step and the restore goes through
    assert_eq!((writes, count), (same_writes, same_count));
    assert!(same_result.starts_with("Done."), "{same_result}");

    let gone = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:LR,LTR";
    let (_, preview, _, _) = restore(&b, Channels::read(Some(gone)));
    assert!(preview.contains("In Living room, the speakers are not set up the way they were in the backup. A restore never changes") && preview.contains("  Right rear speaker: it was part of this room in the backup."), "{preview}");
    // a speaker that gives no map now is a layout that is gone, said too; one that cannot be read is not said to be different
    assert!(restore(&b, Channels::None).1.contains("it was part of this room in the backup."));
    assert!(!restore(&b, Channels::Unreadable).1.contains("never changes how speakers"));
}

#[test]
fn a_backup_from_before_the_layout_was_kept_restores_without_a_word_about_it() {
    let sp = bar();
    sp.edit(|s| s.volume = 33);
    let mut b = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    b.rooms[0].layout.clear();
    let b = decode(&encode(&b)).unwrap();
    let (_, preview, result, _) = restore(&b, Channels::read(Some(FULL)));
    assert!(!preview.contains("never changes how speakers") && !result.contains("never changes how speakers"), "{preview}");
}

#[test]
fn a_restore_in_the_other_languages_says_it_whole() {
    let sp = bar();
    sp.set_channels(Channels::read(Some(FULL)));
    let b = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    let now = Channels::read(Some("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:RR,RTR;RINCON_DDDD01400:LR,LTR"));
    crate::i18n::tests::in_language("nl", || {
        let preview = restore(&b, now.clone()).1;
        assert!(preview.contains("In Living room zijn de speakers niet ingesteld zoals in de back-up. Een herstel verandert nooit hoe speakers zijn ingesteld") && preview.contains("De linker en de rechter achterspeaker zijn sinds de back-up van plaats gewisseld."), "{preview}");
    });
    crate::i18n::tests::in_language("xx", || {
        let preview = restore(&b, now.clone()).1;
        assert!(preview.contains("A restore never changes how speakers are set up"), "{preview}");
        assert!(preview.contains("xx: In Living room, the speakers are not set up") && preview.contains("xx: The left and the right rear speaker have swapped places"), "{preview}");
    });
}

#[test]
fn the_normal_check_still_works_with_no_backup() {
    let events = FakeEvents::new(Duration::from_secs(60));
    let r = check(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]), &move |_| Box::new(events.clone()), Duration::from_millis(20));
    assert!(r.speakers[0].compared.is_none());
    assert_eq!(Job::from_key("sub"), Job::Sub);
}

#[test]
fn the_report_names_the_backup_file_and_its_date_when_it_has_them() {
    let backup = backup_of(FULL);
    let survey = house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]);
    let said = |b: &Backup, file| run(&survey, Some(&Against { backup: b, file, offset: 0 })).text();
    assert!(said(&backup, Some("sonostune-backup.txt")).contains("    The speakers do the same jobs as in your backup sonostune-backup.txt from 2025-12-08 09:43:20.\n"));
    assert!(said(&backup, None).contains("as in your backup from 2025-12-08 09:43:20.\n"));
    // a backup that does not say when it was made, with and without a name
    let mut undated = backup_of(FULL);
    undated.created = 0;
    assert!(said(&undated, Some("house.txt")).contains("as in your backup house.txt.\n"));
    assert!(said(&undated, None).contains("as in your backup.\n"));
    // only the name is shown, and it is cleaned like the rest of the report
    let r = run(&survey, Some(&Against { backup: &backup, file: Some("house.txt"), offset: 0 }));
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    let c = &v["speakers"][0]["layout"]["compared_with"];
    assert_eq!((c["backup_file"].as_str(), c["backup_made"].as_str()), (Some("house.txt"), Some("2025-12-08 09:43:20")));
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&run(&survey, Some(&Against { backup: &undated, file: None, offset: 0 })))).unwrap();
    let c = &v["speakers"][0]["layout"]["compared_with"];
    assert!(c["backup_file"].is_null() && c["backup_made"].is_null(), "{c}");
}

#[test]
fn one_unit_that_plays_both_rears_has_its_own_job_and_the_surround_controls_stay() {
    let amp = "RINCON_AAAA01400:LF,RF;RINCON_CCCC01400:LR,RR";
    let text = run(&house(amp, &[(LR, "Sonos Amp")]), None).text();
    assert!(text.contains("Rear speakers, left and right: Sonos Amp"), "{text}");
    assert!(!text.contains("A job sonostune doesn't know"), "{text}");
}

/// The address `house` gives the part number `n` (counted from 0).
fn part(n: usize) -> String {
    format!("192.168.1.{}", 51 + n)
}

#[test]
fn units_the_search_did_not_find_are_asked_at_the_address_the_layout_gives_and_each_outcome_has_its_words() {
    let parts = [(SUB, "Sonos Sub"), (LR, "Sonos Era 300"), (RR, "Sonos Era 300")];
    // they answer, though the search never saw them
    let survey = house(FULL, &parts);
    assert_eq!(survey.search_addresses(), ["192.168.1.50"]);
    let text = run(&survey, None).text();
    assert!(text.contains("      Sub: Sonos Sub
") && text.contains("      Left rear speaker: Sonos Era 300
") && text.contains("      Right rear speaker: Sonos Era 300
"), "{text}");
    assert!(!text.contains("not found now") && !text.contains("does not answer"), "{text}");
    // listed with an address but silent: said so, with what to do, and not "not found"
    let mut silent = house(FULL, &parts);
    silent.units[1].described = None;
    let text = run(&silent, None).text();
    assert!(text.contains("      Sub: it does not answer. Check that it is plugged in and on the same network, then run the check again.\n"), "{text}");
    assert!(!text.contains("not found now"), "{text}");
    // named by the map and not listed by the layout
    let text = run(&house(FULL, &parts[..2]), None).text();
    assert!(text.contains("      Right rear speaker: not found now."), "{text}");
    assert!(text.contains("Sub: Sonos Sub") && !text.contains("does not answer"), "{text}");
    // the three are told apart in the JSON, with no bool that lumps two of them
    let mut both = house(FULL, &parts[..2]);
    both.units[1].described = None;
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&run(&both, None))).unwrap();
    let status = |job: &str| v["speakers"][0]["layout"]["speakers"].as_array().unwrap().iter().find(|s| s["job"] == job).unwrap()["status"].as_str().unwrap().to_string();
    assert_eq!((status("front").as_str(), status("sub").as_str(), status("right-rear").as_str(), status("left-rear").as_str()), ("answers", "silent", "not_listed", "answers"));
    assert!(v["speakers"][0]["layout"]["speakers"][0].get("found").is_none());
    // nothing sent anywhere: the rest of the report has no address of those units
    assert!(!text.contains(&part(0)), "{text}");
}

#[test]
fn one_slow_answer_is_asked_again_before_the_unit_is_called_silent() {
    let parts = [(SUB, "Sonos Sub"), (LR, "Sonos Era 300"), (RR, "Sonos Era 300")];
    let slow = house(FULL, &parts);
    slow.describe_fails.lock().unwrap().insert(part(0), 1);
    let text = run(&slow, None).text();
    assert!(text.contains("Sub: Sonos Sub") && !text.contains("does not answer"), "{text}");
    // twice in a row is a unit that does not answer
    let gone = house(FULL, &parts);
    gone.describe_fails.lock().unwrap().insert(part(0), 2);
    let text = run(&gone, None).text();
    assert!(text.contains("Sub: it does not answer."), "{text}");
}

#[test]
fn a_layout_that_could_not_be_read_claims_nothing_about_any_speaker_and_is_told_apart_from_a_speaker_on_its_own() {
    let mut survey = house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos Era 300"), (RR, "Sonos Era 300")]);
    survey.channels.insert("192.168.1.50".into(), Channels::NotRead);
    let r = run(&survey, Some(&Against { backup: &backup_of(FULL), file: Some("house.txt"), offset: 0 }));
    let text = r.text();
    assert!(text.contains("    What each speaker does in this room could not be read just now, so nothing is said about it. Run the check again in a minute.\n"), "{text}");
    for claim in ["Sub:", "not found now", "does not answer", "Compared with", "do the same jobs"] {
        assert!(!text.contains(claim), "{claim} in {text}");
    }
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!(v["speakers"][0]["layout"]["state"], "layout_not_read");
    assert!(v["speakers"][0]["layout"]["speakers"].as_array().unwrap().is_empty() && v["speakers"][0]["layout"]["compared_with"].is_null());
    // a speaker that gives no map is still a speaker on its own: no layout at all
    let mut alone = house("", &[]);
    alone.channels.insert("192.168.1.50".into(), Channels::None);
    assert!(run(&alone, None).text().find("What each speaker does").is_none());
}

/// The check, and the note of the setup kept from the check before, for the same room.
fn with_note(survey: &FakeSurvey, store: &MemStore, now: u64, against: Option<&Against>) -> String {
    let events = FakeEvents::new(Duration::from_secs(60));
    super::check::check_setup_against(survey, &move |_| Box::new(events.clone()), Duration::from_millis(20), store, now, 0, against).text()
}

#[test]
fn the_setup_note_and_the_layout_do_not_say_the_same_thing_twice_when_both_rears_are_gone() {
    let parts = [(SUB, "Sonos Sub"), (LR, "Sonos Era 300"), (RR, "Sonos Era 300")];
    let store = MemStore::default();
    with_note(&house(FULL, &parts), &store, 1_765_000_000, None);
    let without_rears = house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &parts[..1]);
    // without a backup the note is the one that says it
    let kept = MemStore::default();
    with_note(&house(FULL, &parts), &kept, 1_765_000_000, None);
    let text = with_note(&without_rears, &kept, 1_765_100_000, None);
    assert!(text.contains("The surround speakers of Living Room are gone. Check that they are plugged in and on."), "{text}");
    // with a backup the layout names which ones, and the note leaves them out: one voice, one piece of advice
    let backup = backup_of(FULL);
    let text = with_note(&without_rears, &store, 1_765_100_000, Some(&Against { backup: &backup, file: Some("sonostune-backup.txt"), offset: 0 }));
    assert!(text.contains("Left rear speaker: it was part of this room in the backup.") && text.contains("Right rear speaker: it was part of this room in the backup."), "{text}");
    assert!(!text.contains("surround speakers of Living Room are gone") && !text.contains("Your setup has changed"), "{text}");
    // a change the layout does not say stays in the note: the sub going as well, for a room whose backup has no layout
    let mut no_layout = backup_of(FULL);
    no_layout.rooms[0].layout.clear();
    let again = MemStore::default();
    with_note(&house(FULL, &parts), &again, 1_765_000_000, None);
    let text = with_note(&without_rears, &again, 1_765_100_000, Some(&Against { backup: &no_layout, file: None, offset: 0 }));
    assert!(text.contains("The surround speakers of Living Room are gone."), "{text}");
}

#[test]
fn a_rear_that_is_listed_but_silent_changes_nothing_in_the_note() {
    let parts = [(SUB, "Sonos Sub"), (LR, "Sonos Era 300"), (RR, "Sonos Era 300")];
    let store = MemStore::default();
    with_note(&house(FULL, &parts), &store, 1_765_000_000, None);
    let mut silent = house(FULL, &parts);
    silent.units[3].described = None;
    let text = with_note(&silent, &store, 1_765_100_000, None);
    assert!(text.contains("Right rear speaker: it does not answer."), "{text}");
    assert!(!text.contains("Your setup has changed") && !text.contains("are gone"), "{text}");
}

// ---- a room that now gives no map is its main unit alone

fn against<'a>(b: &'a Backup) -> Against<'a> {
    Against { backup: b, file: Some("sonostune-backup.txt"), offset: 0 }
}

/// The comparison of a room as `check --json` gives it: the state of the layout, and the differences as (change, job).
fn json_compared(r: &crate::domain::check::Report) -> (String, Vec<(String, String)>) {
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(r)).unwrap();
    let l = &v["speakers"][0]["layout"];
    let diffs = l["compared_with"]["differences"].as_array().unwrap().iter().map(|d| (d["change"].as_str().unwrap().to_string(), d["job"].as_str().unwrap().to_string())).collect();
    (l["state"].as_str().unwrap().to_string(), diffs)
}

#[test]
fn a_bar_whose_sub_was_taken_out_is_a_bar_alone_and_never_said_to_be_gone_itself() {
    let backup = backup_of("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW");
    let r = run(&house("", &[]), Some(&against(&backup)));
    let text = r.text();
    assert!(text.contains("    Compared with your backup sonostune-backup.txt from 2025-12-08 09:43:20:\n      Sub: it was part of this room in the backup. It is not part of it now. Check first that it is plugged in and on. If you did not take it out on purpose, add it to the room again in the Sonos app.\n"), "{text}");
    assert_eq!(text.matches("it was part of this room in the backup").count(), 1, "only the Sub, never the bar that answers: {text}");
    assert_eq!(json_compared(&r), ("no_map".to_string(), vec![("gone".to_string(), "sub".to_string())]));
    // the same for a bar that had rears
    let text = run(&house("", &[]), Some(&against(&backup_of(FULL)))).text();
    assert_eq!(text.matches("it was part of this room in the backup").count(), 3, "{text}");
    assert!(!text.contains("Front speaker, left and right: it was"), "{text}");
    // and a pair that was split: one speaker is alone and the other is gone
    let pair = backup_of("RINCON_AAAA01400:LF,LF;RINCON_BBBB01400:RF,RF");
    let r = run(&house("", &[]), Some(&against(&pair)));
    let text = r.text();
    assert!(text.contains("Right speaker of the pair: it was part of this room in the backup."), "{text}");
    assert!(text.contains("A speaker that was \"Left speaker of the pair\" in the backup is now \"Front speaker, left and right\"."), "{text}");
    let (state, diffs) = json_compared(&r);
    assert_eq!(state, "no_map");
    assert!(diffs.contains(&("gone".to_string(), "pair-right".to_string())) && diffs.contains(&("changed".to_string(), "pair-left".to_string())), "{diffs:?}");
}

#[test]
fn a_bar_alone_in_the_backup_and_a_sub_added_since_says_so_and_a_bar_still_alone_says_it_is_the_same() {
    let backup = backup_of("");
    assert_eq!(backup.rooms[0].layout.len(), 1, "a room with no map keeps its main unit");
    let r = run(&house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &[(SUB, "Sonos Sub")]), Some(&against(&backup)));
    assert!(r.text().contains("      Sub: this speaker was not part of this room in the backup.\n"), "{}", r.text());
    assert_eq!(json_compared(&r).1, [("added".to_string(), "sub".to_string())]);
    let r = run(&house("", &[]), Some(&against(&backup)));
    // a lone bar has nothing to list, but the backup it matches is still named, in words that fit one speaker
    assert!(r.text().contains("    This speaker does the same job as in your backup sonostune-backup.txt from 2025-12-08 09:43:20.\n"), "{}", r.text());
    assert!(!r.text().contains("part of this room") && !r.text().contains("The speakers do the same jobs"), "{}", r.text());
    assert_eq!(json_compared(&r), ("no_map".to_string(), Vec::new()));
}

#[test]
fn a_restore_of_a_room_with_no_map_now_says_the_same_as_the_check() {
    let said = "never changes how speakers";
    let sp = bar();
    sp.set_channels(Channels::None);
    let alone = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    // a bar alone then and now: nothing to say
    let (_, preview, result, _) = restore(&alone, Channels::None);
    assert!(!preview.contains(said) && !result.contains(said), "{preview}");
    // a Sub added since: the speakers do not have the same jobs
    let (_, preview, _, _) = restore(&alone, Channels::read(Some("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW")));
    assert!(preview.contains("In Living room, the speakers are not set up the way they were in the backup. A restore never changes") && preview.contains("  Sub: this speaker was not part of this room in the backup."), "{preview}");
    // a bar and a Sub then and no map now: one speaker is not part of the room, and it is said once
    let sp = bar();
    sp.set_channels(Channels::read(Some("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW")));
    let with_sub = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    let (_, preview, result, _) = restore(&with_sub, Channels::None);
    assert_eq!(preview.matches("it was part of this room in the backup.").count(), 1, "{preview}");
    assert!(result.contains("it was part of this room in the backup."), "{result}");
}

#[test]
fn a_backup_that_nothing_was_compared_with_says_why_in_one_line() {
    let survey = house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]);
    // none of the rooms we see is in it
    let mut other = backup_of(FULL);
    other.rooms[0].id = "RINCON_OTHER01400".into();
    let r = run(&survey, Some(&against(&other)));
    assert!(r.text().contains("We did not compare your speakers with your backup sonostune-backup.txt from 2025-12-08 09:43:20, because none of the rooms we see now is in it. Check that it is the backup of this house.\n"), "{}", r.text());
    // the rooms are there but the backup is from before the layout was kept
    let mut older = backup_of(FULL);
    older.rooms[0].layout.clear();
    let r = run(&survey, Some(&against(&older)));
    assert!(r.text().contains("because it does not say which speaker does which job. Make a new backup with sonostune backup, and the next check can compare."), "{}", r.text());
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!((v["backup_not_compared"]["why"].as_str(), v["backup_not_compared"]["backup_file"].as_str()), (Some("no_layout"), Some("sonostune-backup.txt")));
    // a backup that was compared says nothing of the sort, and no backup at all says nothing
    let r = run(&survey, Some(&against(&backup_of(FULL))));
    assert!(!r.text().contains("We did not compare your speakers"), "{}", r.text());
    assert!(r.not_compared.is_none() && run(&survey, None).not_compared.is_none());
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert!(v["backup_not_compared"].is_null());
    // in the other languages
    crate::i18n::tests::in_language("nl", || {
        let text = run(&survey, Some(&against(&older))).text();
        assert!(text.contains("We hebben je speakers niet vergeleken met je back-up sonostune-backup.txt van 2025-12-08 09:43:20, want er staat niet in welke speaker welke taak heeft."), "{text}");
    });
}

#[test]
fn a_date_that_cannot_be_right_is_no_date() {
    for made in [0u64, 1, 999_999_999, 4_102_444_801, i64::MAX as u64, u64::MAX] {
        let mut b = backup_of(FULL);
        b.created = made;
        let text = run(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]), Some(&against(&b))).text();
        assert!(text.contains("as in your backup sonostune-backup.txt.\n"), "{made}: {text}");
    }
    let mut b = backup_of(FULL);
    b.created = 1_000_000_000;
    assert!(run(&house(FULL, &[(SUB, "Sonos Sub"), (LR, "Sonos One"), (RR, "Sonos One")]), Some(&against(&b))).text().contains("from 2001-09-09"));
}

#[test]
fn a_swap_reads_as_a_sentence_in_both_languages_whatever_order_the_two_are_in() {
    use crate::domain::channels::{Difference, Job as J, Side};
    let said = |d: Difference| d.text();
    assert_eq!(said(Difference::Swapped(J::RightRear, J::LeftRear)), "The left and the right rear speaker have swapped places since the backup. If that is not what you want, swap them back in the Sonos app.");
    assert!(said(Difference::Swapped(J::PairLeft, J::PairRight)).starts_with("The left and the right speaker of the pair have swapped places"));
    assert!(said(Difference::Swapped(J::Front(Side::Right), J::Front(Side::Left))).starts_with("The left and the right front speaker have swapped places"));
    assert!(said(Difference::Swapped(J::Sub, J::LeftRear)).starts_with("Two speakers have swapped jobs since the backup."));
    crate::i18n::tests::in_language("nl", || {
        assert_eq!(said(Difference::Swapped(J::RightRear, J::LeftRear)), "De linker en de rechter achterspeaker zijn sinds de back-up van plaats gewisseld. Wil je dat niet, wissel ze dan in de Sonos-app terug.");
        assert!(said(Difference::Swapped(J::Sub, J::LeftRear)).starts_with("Twee speakers hebben sinds de back-up van taak gewisseld."));
    });
}

#[test]
fn the_setup_note_still_says_the_right_rear_when_the_backup_only_knew_the_left() {
    let parts = [(SUB, "Sonos Sub"), (LR, "Sonos Era 300"), (RR, "Sonos Era 300")];
    // the backup holds a left rear only; the last check saw both rears; now there are none
    let backup = backup_of("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:LR,LTR");
    let store = MemStore::default();
    with_note(&house(FULL, &parts), &store, 1_765_000_000, None);
    let text = with_note(&house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &parts[..1]), &store, 1_765_100_000, Some(&against(&backup)));
    assert!(text.contains("Left rear speaker: it was part of this room in the backup."), "{text}");
    assert!(text.contains("The surround speakers of Living Room are gone. Check that they are plugged in and on."), "the right rear is told by nobody else: {text}");
    // and a Sub that is gone is told once, by the layout line
    let backup = backup_of("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW");
    let store = MemStore::default();
    with_note(&house("RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW", &parts[..1]), &store, 1_765_000_000, None);
    let text = with_note(&house("", &[]), &store, 1_765_100_000, Some(&against(&backup)));
    assert!(text.contains("Sub: it was part of this room in the backup.") && !text.contains("The sub of Living Room is gone"), "{text}");
}

// ---- every kind of difference, in the check, the restore, the setup note and --json

const BAR: &str = "RINCON_AAAA01400:LF,RF";
const BAR_SUB: &str = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW";
const PAIR: &str = "RINCON_AAAA01400:LF,LF;RINCON_BBBB01400:RF,RF";

/// What the four places say when the backup (and the check before it) had `then` and the room is `now`.
struct Cell {
    check: String,
    note: String,
    /// The same note when no backup is given: what the note says by itself.
    note_alone: String,
    restore: String,
    json: Vec<(String, String, Option<String>)>,
}

fn cell(then: &str, then_parts: &[(&str, &str)], now: &str, now_parts: &[(&str, &str)]) -> Cell {
    let backup = backup_of(then);
    let store = MemStore::default();
    with_note(&house(then, then_parts), &store, 1_765_000_000, None);
    let survey = house(now, now_parts);
    let events = FakeEvents::new(Duration::from_secs(60));
    let report = super::check::check_setup_against(&survey, &move |_| Box::new(events.clone()), Duration::from_millis(20), &store, 1_765_100_000, 0, Some(&against(&backup)));
    let text = report.text();
    let json: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&report)).unwrap();
    let diffs = json["speakers"][0]["layout"]["compared_with"]["differences"].as_array().map(|a| a.iter().map(|d| (d["change"].as_str().unwrap().to_string(), d["job"].as_str().unwrap().to_string(), d["other_job"].as_str().map(String::from))).collect()).unwrap_or_default();
    // the note is what comes after the layout; the setup lines start at "Your setup"
    let note = text.lines().filter(|l| l.contains("Your setup has changed") || l.starts_with("  * ")).collect::<Vec<_>>().join("\n");
    let alone = MemStore::default();
    with_note(&house(then, then_parts), &alone, 1_765_000_000, None);
    let note_alone = with_note(&survey, &alone, 1_765_100_000, None).lines().filter(|l| l.contains("Your setup has changed") || l.starts_with("  * ")).collect::<Vec<_>>().join("\n");
    let sp = bar();
    sp.set_channels(Channels::read(Some(then)));
    let taken = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    let (_, preview, _, _) = restore(&taken, Channels::read(Some(now)));
    Cell { check: text, note, note_alone, restore: preview, json: diffs }
}

const ERA: &str = "Sonos Era 300";
const FULL_PARTS: [(&str, &str); 3] = [(SUB, "Sonos Sub"), (LR, ERA), (RR, ERA)];
const NOTE: &str = "never changes";

/// A difference in every place a person can read it. Each row is one kind of difference, each column one place:
/// the check, `check --json`, the restore and the setup note. The note says it only when the layout does not already.
#[test]
fn every_kind_of_difference_is_said_once_in_the_check_the_json_the_restore_and_the_setup_note() {
    let gone = "it was part of this room in the backup.";
    // a Sub that is gone: the check says it, the note leaves it to the check, the restore says the same
    let c = cell(BAR_SUB, &[(SUB, "Sonos Sub")], BAR, &[]);
    assert!(c.note_alone.contains("The sub of Living Room is gone"), "alone: {}", c.note_alone);
    assert!(c.check.contains(&format!("Sub: {gone}")) && c.note.is_empty(), "{}", c.check);
    assert_eq!(c.json, [("gone".to_string(), "sub".to_string(), None)]);
    assert!(c.restore.contains(&format!("  Sub: {gone}")) && c.restore.matches(NOTE).count() == 1, "{}", c.restore);

    // a Sub that is new
    let c = cell(BAR, &[], BAR_SUB, &[(SUB, "Sonos Sub")]);
    assert!(c.note_alone.contains("Living Room has a sub now"), "alone: {}", c.note_alone);
    assert!(c.check.contains("Sub: this speaker was not part of this room in the backup.") && c.note.is_empty(), "{}", c.check);
    assert_eq!(c.json, [("added".to_string(), "sub".to_string(), None)]);
    assert!(c.restore.contains("  Sub: this speaker was not part of this room in the backup.") && c.restore.matches(NOTE).count() == 1, "{}", c.restore);

    // both rears gone: told by the lines, not twice
    let c = cell(FULL, &FULL_PARTS, BAR_SUB, &FULL_PARTS[..1]);
    assert!(c.note_alone.contains("The surround speakers of Living Room are gone"), "alone: {}", c.note_alone);
    assert_eq!(c.check.matches(gone).count(), 2, "{}", c.check);
    assert!(c.note.is_empty(), "{}", c.note);
    assert_eq!(c.json.len(), 2);
    assert_eq!(c.restore.matches(gone).count(), 2, "{}", c.restore);

    // one rear gone of two the backup had: the lines say that one, and the note still says the surrounds
    let one_gone = cell(FULL, &FULL_PARTS, "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:LR,LTR", &FULL_PARTS[..2]);
    assert!(one_gone.check.contains(&format!("Right rear speaker: {gone}")), "{}", one_gone.check);
    assert!(one_gone.json == [("gone".to_string(), "right-rear".to_string(), None)] && one_gone.restore.contains(&format!("  Right rear speaker: {gone}")));

    // the two rears swapped: no change in the setup, so no note
    let swapped_map = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:SW;RINCON_CCCC01400:RR,RTR;RINCON_DDDD01400:LR,LTR";
    let c = cell(FULL, &FULL_PARTS, swapped_map, &FULL_PARTS);
    assert!(c.note_alone.is_empty() && c.note.is_empty(), "{} / {}", c.note_alone, c.note);
    assert!(c.check.contains("The left and the right rear speaker have swapped places since the backup."), "{}", c.check);
    assert_eq!(c.json, [("swapped".to_string(), "left-rear".to_string(), Some("right-rear".to_string()))]);
    assert!(c.restore.contains("  The left and the right rear speaker have swapped places since the backup.") && c.restore.matches(NOTE).count() == 1, "{}", c.restore);

    // the Sub and a rear traded places: not "left and right", in the check or in the restore
    let traded_map = "RINCON_AAAA01400:LF,RF;RINCON_BBBB01400:LR,LTR;RINCON_CCCC01400:SW;RINCON_DDDD01400:RR,RTR";
    let c = cell(FULL, &FULL_PARTS, traded_map, &FULL_PARTS);
    assert!(c.check.contains("Two speakers have swapped jobs since the backup."), "{}", c.check);
    assert_eq!(c.json, [("swapped".to_string(), "sub".to_string(), Some("left-rear".to_string()))]);
    assert!(c.restore.contains("  Two speakers have swapped jobs since the backup.") && !c.restore.contains("left and right"), "{}", c.restore);

    // a swap and a missing Sub in one room: the restore says both, like the check
    let c = cell(FULL, &FULL_PARTS, "RINCON_AAAA01400:LF,RF;RINCON_CCCC01400:RR,RTR;RINCON_DDDD01400:LR,LTR", &FULL_PARTS[1..]);
    assert!(c.check.contains(&format!("Sub: {gone}")) && c.check.contains("have swapped places"), "{}", c.check);
    assert!(c.restore.contains(&format!("  Sub: {gone}")) && c.restore.contains("have swapped places"), "{}", c.restore);
    assert_eq!(c.restore.matches(NOTE).count(), 1);

    // a pair that came apart: one right speaker gone, the left one alone now. The note leaves it to the lines.
    let c = cell(PAIR, &[(SUB, "Sonos One")], "", &[]);
    assert!(c.note_alone.contains("The stereo pair in Living Room has come apart"), "alone: {}", c.note_alone);
    assert!(c.check.contains("Right speaker of the pair: it was part of this room in the backup."), "{}", c.check);
    assert!(c.check.contains("A speaker that was \"Left speaker of the pair\" in the backup is now \"Front speaker, left and right\"."), "{}", c.check);
    assert!(c.note.is_empty(), "{}", c.note);
    assert_eq!(c.json, [("gone".to_string(), "pair-right".to_string(), None), ("changed".to_string(), "pair-left".to_string(), Some("front".to_string()))]);
    assert!(c.restore.contains("Right speaker of the pair") && c.restore.contains("Left speaker of the pair"), "{}", c.restore);

    // a rear that does another job now: the lines say it, and the note still says the surrounds (it says another thing)
    let c = cell("RINCON_AAAA01400:LF,RF;RINCON_CCCC01400:LR,LTR", &[(LR, "Sonos One")], "RINCON_AAAA01400:LF,RF;RINCON_CCCC01400:LF", &[(LR, "Sonos One")]);
    assert!(c.check.contains("A speaker that was \"Left rear speaker\" in the backup is now \"Front speaker, left only\"."), "{}", c.check);
    assert!(c.note.contains("The surround speakers of Living Room are gone"), "{}", c.note);
    assert_eq!(c.json, [("changed".to_string(), "left-rear".to_string(), Some("front-left".to_string()))]);
    assert!(c.restore.contains("is now \"Front speaker, left only\"") && c.restore.matches(NOTE).count() == 1, "{}", c.restore);
}

/// The Sub that is only unplugged, dropped out of the layout: the line says to look at the plug before it says to add it again.
#[test]
fn a_speaker_that_is_gone_from_the_room_first_asks_whether_it_is_plugged_in_and_on() {
    let text = Difference::Gone(Job::Sub).text();
    let plug = text.find("Check first that it is plugged in and on.").expect(&text);
    assert!(plug < text.find("add it to the room again").unwrap(), "{text}");
    let nl = crate::i18n::tests::in_language("nl", || Difference::Gone(Job::Sub).text());
    assert!(nl.find("Kijk eerst of hij is aangesloten en aanstaat.").unwrap() < nl.find("voeg hem").unwrap(), "{nl}");
}

#[test]
fn a_speaker_that_does_not_take_commands_is_never_compared_and_a_backup_with_no_answer_says_so() {
    let backup = backup_of(BAR_SUB);
    for (name, pairing) in [("upnp off", FakePairing::UpnpOff), ("silent", FakePairing::Silent)] {
        let mut survey = house(BAR_SUB, &[(SUB, "Sonos Sub")]);
        survey.units[0].pairing = pairing;
        let r = run(&survey, Some(&against(&backup)));
        let text = r.text();
        // its map was never read, so the Sub is not said to be gone
        assert!(r.speakers[0].compared.is_none() && !text.contains("it was part of this room in the backup"), "{name}: {text}");
        assert!(text.contains("We did not compare your speakers with your backup sonostune-backup.txt from 2025-12-08 09:43:20, because none of the speakers we found takes commands. Follow the advice above for each speaker, then run the check again."), "{name}: {text}");
        assert!(!text.contains("because no speaker answered"), "{name}: {text}");
        let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
        assert_eq!(v["backup_not_compared"]["why"], "no_commands", "{name}");
        assert!(v["speakers"][0]["backup_not_compared"].is_null(), "said once, for the whole report: {name}");
        assert!(v["speakers"][0]["layout"].is_null(), "{name}");
    }
    // no speaker found at all
    let r = run(&FakeSurvey::with(Vec::new()), Some(&against(&backup)));
    assert!(r.text().contains("because no speaker answered."), "{}", r.text());
    assert_eq!(r.not_compared.map(|n| n.why.key()), Some("no_answer"));
    // no backup: no such line
    assert!(run(&house(BAR_SUB, &[(SUB, "Sonos Sub")]), None).not_compared.is_none());
    // a room that answers is compared even when another speaker does not take commands
    let mut survey = house(BAR_SUB, &[(SUB, "Sonos Sub")]);
    survey.units.push(FakeUnit { address: "192.168.1.60".into(), described: described("RINCON_FFFF01400", "Den", "Sonos One"), pairing: FakePairing::UpnpOff });
    survey.searched.addresses.push("192.168.1.60".into());
    // a room that is not in the backup is not "left out" of anything
    let r = run(&survey, Some(&against(&backup)));
    assert!(!r.text().contains("was not compared"), "{}", r.text());
    let mut both = backup_of(BAR_SUB);
    let mut den = both.rooms[0].clone();
    den.id = "RINCON_FFFF01400".into();
    den.name = "Den".into();
    both.rooms.push(den);
    let backup = both;
    let r = run(&survey, Some(&against(&backup)));
    assert_eq!(r.speakers.len(), 2, "{}", r.text());
    assert!(r.not_compared.is_none() && r.speakers.iter().filter(|s| s.compared.is_some()).count() == 1, "{}", r.text());
    // the room that was left out says so for itself, under its own lines, and in the JSON
    let den = r.text().split("Room 2: ").nth(1).unwrap().to_string();
    assert!(den.contains("This speaker was not compared with your backup sonostune-backup.txt from 2025-12-08 09:43:20, because it takes no commands. Follow the advice above, then run the check again."), "{den}");
    assert!(!r.text().split("Room 2: ").next().unwrap().contains("was not compared"), "{}", r.text());
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!(v["speakers"][1]["backup_not_compared"]["why"], "no_commands");
    assert!(v["speakers"][0]["backup_not_compared"].is_null() && v["backup_not_compared"].is_null());
}

#[test]
fn a_restore_where_only_the_layout_differs_has_something_to_say_and_one_that_matches_has_not() {
    let sp = bar();
    sp.edit(|s| s.volume = 50);
    sp.set_channels(Channels::read(Some(BAR_SUB)));
    let b = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    // nothing else to put back, and the layout is not the same: the layout is said, and it is not "nothing to change"
    let (writes, preview, result, count) = restore(&b, Channels::read(Some(BAR)));
    assert!(writes.is_empty() && count == 0, "{writes:?}");
    assert!(preview.contains("Nothing else is put back.") && !preview.contains("Nothing to change"), "{preview}");
    assert!(preview.contains("  Sub: it was part of this room in the backup."), "{preview}");
    assert!(result.contains("Sub: it was part of this room in the backup."), "{result}");
    // the same layout: nothing to change, and nothing about a layout
    let (_, preview, _, _) = restore(&b, Channels::read(Some(BAR_SUB)));
    assert!(preview.contains("Nothing to change") && !preview.contains("never changes how speakers"), "{preview}");
}

#[test]
fn a_backup_that_cannot_read_a_rooms_layout_says_so_when_it_is_made() {
    for broken in [Channels::Unreadable, Channels::NotRead] {
        let sp = bar();
        sp.set_channels(broken);
        let taken = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap();
        assert!(taken.backup.rooms[0].layout.is_empty());
        assert_eq!(taken.problems.len(), 1, "{:?}", taken.problems);
        assert!(taken.problems[0].starts_with("Living room: which speaker does which job could not be read just now"), "{:?}", taken.problems);
    }
    // no map is a bar alone, which is read fine; a good map too
    for fine in [Channels::None, Channels::read(Some(FULL))] {
        let sp = bar();
        sp.set_channels(fine);
        assert!(take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().problems.is_empty());
    }
    // a speaker whose layout read fails outright
    let sp = bar();
    sp.fail_group_check(true);
    let taken = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap();
    assert!(taken.problems.iter().any(|p| p.starts_with("Living room: which speaker does which job could not be read")), "{:?}", taken.problems);
}

#[test]
fn a_speaker_that_answered_is_never_called_gone_when_its_map_leaves_it_out_in_the_check_and_in_the_restore() {
    // the map names only the Sub, but the bar answered this check
    let only_sub = "RINCON_BBBB01400:SW";
    let backup = backup_of(BAR_SUB);
    let r = run(&house(only_sub, &[(SUB, "Sonos Sub")]), Some(&against(&backup)));
    assert!(r.speakers[0].compared.as_ref().is_some_and(|c| c.differences.is_empty()), "{}", r.text());
    assert!(!r.text().contains("it was part of this room in the backup"), "{}", r.text());
    assert_eq!(json_compared(&r).1, Vec::<(String, String)>::new());
    // the restore preview says the same
    let sp = bar();
    sp.set_channels(Channels::read(Some(BAR_SUB)));
    let taken = take(&[&sp], &sp, &MemStore::default(), 1_000).unwrap().backup;
    let (_, preview, result, _) = restore(&taken, Channels::read(Some(only_sub)));
    assert!(!preview.contains("it was part of this room in the backup") && !preview.contains("never changes how speakers"), "{preview}");
    assert!(!result.contains("it was part of this room in the backup"), "{result}");
    // a unit other than the one that answered is still gone
    let (_, preview, _, _) = restore(&taken, Channels::read(Some(BAR)));
    assert!(preview.contains("Sub: it was part of this room in the backup."), "{preview}");
}

/// Two rooms: the bar, which is in the backup with a layout, and a second room (`den`) that is in it with `den_layout`.
fn two_rooms(den: FakePairing, den_in_backup: bool, den_layout: bool, knows_itself: bool) -> crate::domain::check::Report {
    two_rooms_with(den, den_in_backup, den_layout, knows_itself, None)
}

fn two_rooms_with(den: FakePairing, den_in_backup: bool, den_layout: bool, knows_itself: bool, den_map: Option<Channels>) -> crate::domain::check::Report {
    let mut survey = house(BAR_SUB, &[(SUB, "Sonos Sub")]);
    survey.units.push(FakeUnit { address: "192.168.1.60".into(), described: if knows_itself { described("RINCON_FFFF01400", "Den", "Sonos One") } else { None }, pairing: den });
    survey.searched.addresses.push("192.168.1.60".into());
    if let Some(m) = den_map {
        survey.channels.insert("192.168.1.60".into(), m);
    }
    let mut backup = backup_of(BAR_SUB);
    if den_in_backup {
        let mut room = backup.rooms[0].clone();
        room.id = "RINCON_FFFF01400".into();
        room.name = "Den".into();
        if !den_layout {
            room.layout.clear();
        }
        backup.rooms.push(room);
    }
    run(&survey, Some(&against(&backup)))
}

#[test]
fn a_room_left_out_says_so_only_when_the_backup_has_the_room_or_we_cannot_tell_which_room_it_is() {
    let left_out = "This speaker was not compared with your backup sonostune-backup.txt from 2025-12-08 09:43:20, because it takes no commands.";
    // (a speaker that could not be read has no room name in its heading)
    let den = |r: &crate::domain::check::Report| {
        let text = r.text();
        text.split_once("Room 2: ").or_else(|| text.split_once("Speaker 2, which we could not read")).expect("the second one has a heading").1.to_string()
    };
    // its room is in the backup: left out, and said
    assert!(den(&two_rooms(FakePairing::UpnpOff, true, true, true)).contains(left_out));
    // its room is not in the backup: it was never going to be compared, so nothing is said
    assert!(!den(&two_rooms(FakePairing::UpnpOff, false, true, true)).contains("was not compared"));
    // it does not even describe itself: we cannot say which room it is, so it is said
    assert!(den(&two_rooms(FakePairing::Silent, true, true, false)).contains(left_out));
    assert!(den(&two_rooms(FakePairing::Silent, false, true, false)).contains(left_out));
    // UPnP off and a backup room with an empty layout: it takes no commands, which is the reason, not the missing layout
    let r = two_rooms(FakePairing::UpnpOff, true, false, true);
    assert!(den(&r).contains(left_out), "{}", r.text());
    assert!(!den(&r).contains("does not say which speaker does which job"), "{}", r.text());
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!(v["speakers"][1]["backup_not_compared"]["why"], "no_commands");
}

#[test]
fn a_room_that_is_not_in_the_backup_at_all_says_so_when_other_rooms_were_compared() {
    let r = two_rooms(FakePairing::Answers(Pairing::default()), false, true, true);
    let den = r.text().split("Room 2: ").nth(1).unwrap().to_string();
    assert!(den.contains("The room of this speaker is not in your backup sonostune-backup.txt from 2025-12-08 09:43:20, so there was nothing to compare it with. To include this room next time, make a new backup with sonostune backup."), "{den}");
    assert!(r.not_compared.is_none() && r.speakers[0].compared.is_some() && r.speakers[0].not_compared.is_none());
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!(v["speakers"][1]["backup_not_compared"]["why"], "not_in_backup");
    assert!(v["speakers"][0]["backup_not_compared"].is_null() && v["backup_not_compared"].is_null());
    // a room that is in the backup says nothing of the kind
    assert!(!two_rooms(FakePairing::Answers(Pairing::default()), true, true, true).text().contains("not in your backup"));
    // a speaker that does not describe itself has no room we can look up: it is left alone
    assert!(!two_rooms(FakePairing::Answers(Pairing::default()), false, true, false).text().contains("not in your backup"));
    let nl = crate::i18n::tests::in_language("nl", || two_rooms(FakePairing::Answers(Pairing::default()), false, true, true).text());
    assert!(nl.contains("De kamer van deze speaker staat niet in je back-up sonostune-backup.txt van"), "{nl}");
}

#[test]
fn a_room_whose_speaker_answers_but_whose_layout_is_not_in_the_backup_says_so_when_others_were_compared() {
    let r = two_rooms(FakePairing::Answers(Pairing::default()), true, false, true);
    let den = r.text().split("Room 2: ").nth(1).unwrap().to_string();
    assert!(den.contains("This speaker was not compared with your backup sonostune-backup.txt from 2025-12-08 09:43:20, because the backup does not say which speaker does which job in this room. Make a new backup with sonostune backup, and the next check can compare."), "{den}");
    assert!(r.not_compared.is_none() && r.speakers[0].compared.is_some() && !r.speakers[0].not_compared.is_some());
    let v: serde_json::Value = serde_json::from_str(&crate::ui::json::check(&r)).unwrap();
    assert_eq!(v["speakers"][1]["backup_not_compared"]["why"], "no_layout");
    assert!(v["speakers"][0]["backup_not_compared"].is_null() && v["backup_not_compared"].is_null());
    // a room whose layout the backup has is compared, and says nothing of the kind
    let r = two_rooms(FakePairing::Answers(Pairing::default()), true, true, true);
    assert!(!r.text().contains("was not compared"), "{}", r.text());
    // the other language says it whole
    let nl = crate::i18n::tests::in_language("nl", || two_rooms(FakePairing::Answers(Pairing::default()), true, false, true).text());
    assert!(nl.contains("Deze speaker is niet vergeleken met je back-up sonostune-backup.txt van 2025-12-08 09:43:20, omdat er in de back-up niet staat welke speaker welke taak heeft in deze kamer."), "{nl}");
}

#[test]
fn a_room_whose_layout_could_not_be_read_is_not_blamed_on_the_backup() {
    // the backup has the layout of the Den, but reading it now failed: the backup is not the one that lacks it
    let r = two_rooms_with(FakePairing::Answers(Pairing::default()), true, true, true, Some(Channels::NotRead));
    assert!(r.speakers[1].not_compared.is_none() && r.speakers[1].compared.is_none(), "{}", r.text());
    assert!(!r.text().contains("does not say which speaker does which job in this room"), "{}", r.text());
}
