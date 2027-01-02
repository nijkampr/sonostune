//! What sonostune remembers about the tunings it sent to a room: each one with its own number and date, and what it believes
//! the speakers hold now. A speaker can't tell us (it does not report the calibration ID), so this record is the only memory.
//!
//! The record must never claim something untrue, also after a crash. So a send writes `pending` first, then sends, then
//! writes what it found. A record that still has `pending` says that something did not finish, and the belief above it is not trusted.
//!
//! ~~~text
//! sonostune-own-tunings 1
//! room Living Room
//! next 3
//! on ours 2 trueplay_..._2027-01-01_10-00-00 1798790400
//! pending send 3 1798794000
//! tuning 1 1798700000
//! name Evening
//! L peak 125 -1.5 1.4
//! end
//! ~~~
//!
//! `on` is `unknown` (nothing of ours is known to be there, or the last try did not end well), `nothing` (we removed it and
//! every speaker confirmed) or `ours` (the number, the ID we sent and when). The last line of a tuning is `end`, so a cut file is noticed.

use super::now::clean_text;
use super::own_tuning::Tuning;

pub const MAGIC: &str = "sonostune-own-tunings";
pub const VERSION: u32 = 1;
/// A record file is read up to this size.
pub const MAX_BYTES: u64 = 1024 * 1024;
/// A room keeps this many tunings at most. The oldest go first, and never the one on the speakers or the one being sent.
pub const MAX_KEPT: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum On {
    Unknown,
    Nothing,
    Ours { number: u32, id: String, at: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Sending(u32),
    Removing,
}

/// A change that was started and not written down as finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pending {
    pub doing: Doing,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub number: u32,
    pub at: u64,
    pub tuning: Tuning,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub room: String,
    /// The number the next tuning gets. Numbers are never used twice, also after one is dropped.
    pub next: u32,
    pub on: On,
    pub pending: Option<Pending>,
    pub kept: Vec<Kept>,
}

/// Why a record could not be read: the line, or that it is from a newer sonostune.
#[derive(Debug, PartialEq, Eq)]
pub enum Damaged {
    Line(usize),
    Newer,
}

impl Record {
    pub fn new(room: &str) -> Record {
        Record { room: clean_text(room), next: 1, on: On::Unknown, pending: None, kept: Vec::new() }
    }

    pub fn get(&self, number: u32) -> Option<&Kept> {
        self.kept.iter().find(|k| k.number == number)
    }

    /// Keep a tuning under the next number.
    pub fn add(&mut self, tuning: Tuning, at: u64) -> u32 {
        let number = self.next;
        self.next += 1;
        self.kept.push(Kept { number, at, tuning });
        while self.kept.len() > MAX_KEPT {
            let held = [match &self.on {
                On::Ours { number, .. } => Some(*number),
                _ => None,
            }, match self.pending {
                Some(Pending { doing: Doing::Sending(n), .. }) => Some(n),
                _ => None,
            }, Some(number)];
            match self.kept.iter().position(|k| !held.contains(&Some(k.number))) {
                Some(i) => {
                    self.kept.remove(i);
                }
                None => break,
            }
        }
        number
    }
}

pub fn to_text(record: &Record) -> String {
    let mut s = format!("{MAGIC} {VERSION}\nroom {}\nnext {}\n", record.room, record.next);
    s += &match &record.on {
        On::Unknown => "on unknown\n".to_string(),
        On::Nothing => "on nothing\n".to_string(),
        On::Ours { number, id, at } => format!("on ours {number} {id} {at}\n"),
    };
    match record.pending {
        Some(Pending { doing: Doing::Sending(n), at }) => s += &format!("pending send {n} {at}\n"),
        Some(Pending { doing: Doing::Removing, at }) => s += &format!("pending remove {at}\n"),
        None => {}
    }
    for k in &record.kept {
        s += &format!("tuning {} {}\n{}end\n", k.number, k.at, k.tuning.to_text());
    }
    s
}

pub fn from_text(text: &str) -> Result<Record, Damaged> {
    let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim_end()));
    let (_, first) = lines.next().ok_or(Damaged::Line(1))?;
    let version = first.strip_prefix(MAGIC).and_then(|r| r.trim().parse::<u32>().ok()).ok_or(Damaged::Line(1))?;
    if version > VERSION {
        return Err(Damaged::Newer);
    }
    let mut record = Record::new("");
    let (mut saw_next, mut saw_on) = (false, false);
    while let Some((n, line)) = lines.next() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [] => {}
            ["room", ..] => record.room = clean_text(line.trim_start().strip_prefix("room").unwrap_or("").trim()),
            ["next", v] => {
                record.next = v.parse().ok().filter(|v| *v >= 1).ok_or(Damaged::Line(n))?;
                saw_next = true;
            }
            ["on", "unknown"] => {
                record.on = On::Unknown;
                saw_on = true;
            }
            ["on", "nothing"] => {
                record.on = On::Nothing;
                saw_on = true;
            }
            ["on", "ours", number, id, at] => {
                record.on = On::Ours { number: number.parse().map_err(|_| Damaged::Line(n))?, id: id.to_string(), at: at.parse().map_err(|_| Damaged::Line(n))? };
                saw_on = true;
            }
            ["pending", "send", number, at] => record.pending = Some(Pending { doing: Doing::Sending(number.parse().map_err(|_| Damaged::Line(n))?), at: at.parse().map_err(|_| Damaged::Line(n))? }),
            ["pending", "remove", at] => record.pending = Some(Pending { doing: Doing::Removing, at: at.parse().map_err(|_| Damaged::Line(n))? }),
            ["tuning", number, at] => {
                let (number, at): (u32, u64) = (number.parse().map_err(|_| Damaged::Line(n))?, at.parse().map_err(|_| Damaged::Line(n))?);
                let mut body = String::new();
                let mut ended = false;
                for (_, l) in lines.by_ref() {
                    if l.trim() == "end" {
                        ended = true;
                        break;
                    }
                    body += l;
                    body.push('\n');
                }
                if !ended {
                    return Err(Damaged::Line(n));
                }
                let tuning = Tuning::parse(&body, "").map_err(|_| Damaged::Line(n))?;
                if record.kept.iter().any(|k| k.number == number) {
                    return Err(Damaged::Line(n));
                }
                record.kept.push(Kept { number, at, tuning });
            }
            _ => return Err(Damaged::Line(n)),
        }
    }
    if !saw_next || !saw_on || record.kept.iter().any(|k| k.number >= record.next) {
        return Err(Damaged::Line(1));
    }
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning(name: &str) -> Tuning {
        Tuning::parse(&format!("name {name}\nL peak 125 -1.5 1.4\nR lowshelf 80 -2 0.7\n"), "x").unwrap()
    }

    fn full() -> Record {
        let mut r = Record::new("Living Room");
        r.add(tuning("One"), 100);
        r.add(tuning("Two"), 200);
        r.on = On::Ours { number: 2, id: "trueplay_AB_6.2.7.0_2027-01-01_10-00-00".into(), at: 300 };
        r.pending = Some(Pending { doing: Doing::Sending(3), at: 400 });
        r
    }

    #[test]
    fn a_record_is_written_and_read_back_whole() {
        let r = full();
        assert_eq!(from_text(&to_text(&r)), Ok(r));
        for on in [On::Unknown, On::Nothing] {
            let mut r = full();
            r.on = on;
            r.pending = Some(Pending { doing: Doing::Removing, at: 5 });
            assert_eq!(from_text(&to_text(&r)), Ok(r));
        }
        assert_eq!(from_text(&to_text(&Record::new("Den"))).unwrap().on, On::Unknown);
    }

    #[test]
    fn numbers_count_up_and_are_not_used_twice() {
        let mut r = Record::new("Den");
        assert_eq!((r.add(tuning("a"), 1), r.add(tuning("b"), 2)), (1, 2));
        r.kept.remove(0);
        assert_eq!(r.add(tuning("c"), 3), 3);
        assert_eq!(r.get(2).unwrap().tuning.name, "b");
        assert!(r.get(1).is_none());
    }

    #[test]
    fn the_oldest_go_first_but_never_the_one_in_use() {
        let mut r = Record::new("Den");
        r.add(tuning("first"), 1);
        r.on = On::Ours { number: 1, id: "x".into(), at: 1 };
        for i in 0..MAX_KEPT + 5 {
            r.add(tuning("n"), 10 + i as u64);
        }
        assert_eq!(r.kept.len(), MAX_KEPT);
        assert!(r.get(1).is_some(), "the one on the speakers stays");
        assert!(r.get(2).is_none() && r.get(MAX_KEPT as u32 + 6).is_some());
    }

    #[test]
    fn a_damaged_or_newer_file_is_told_apart_and_names_its_line() {
        let good = to_text(&full());
        assert_eq!(from_text(""), Err(Damaged::Line(1)));
        assert_eq!(from_text("hello\n"), Err(Damaged::Line(1)));
        assert_eq!(from_text("sonostune-own-tunings 2\nroom x\n"), Err(Damaged::Newer));
        // a cut file: the last tuning has no "end"
        let cut = &good[..good.len() - 4];
        assert!(from_text(cut).is_err());
        assert_eq!(from_text(&good.replace("next 3", "next many")), Err(Damaged::Line(3)));
        assert_eq!(from_text(&good.replace("on ours 2", "on ours two")), Err(Damaged::Line(4)));
        assert_eq!(from_text(&good.replace("pending send 3", "pending send")), Err(Damaged::Line(5)));
        assert_eq!(from_text(&good.replace("L peak 125 -1.5 1.4", "L bell 125 -1.5 1.4")), Err(Damaged::Line(6)));
        assert_eq!(from_text(&format!("{good}surprise\n")).unwrap_err(), Damaged::Line(good.lines().count() + 1));
        // a number that is not below "next", and a number twice
        assert!(from_text(&good.replace("next 3", "next 2")).is_err());
        assert!(from_text(&good.replace("tuning 2 200", "tuning 1 200")).is_err());
        // no belief written at all
        assert!(from_text("sonostune-own-tunings 1\nroom x\nnext 1\n").is_err());
    }
}
