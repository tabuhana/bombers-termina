//! How fast it is with a lot in it. Run with:
//! `cargo test --release -p termina-core a_million_things -- --ignored --nocapture`

use std::time::{Duration, Instant, SystemTime};

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::{Error, Things, Written};

const WRITES: u64 = 1_000_000;
const BATCH: u64 = 10_000;
const PAYMENTS: u64 = 50_000;
const APART: Duration = Duration::from_secs(60);
// Far above what each takes, so that only something gone wrong goes past.
const QUICK: Duration = Duration::from_secs(1);
const SLOW: Duration = Duration::from_secs(20);
const SLOWEST: Duration = Duration::from_secs(120);

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

// 8 areas, 8 topics in each and 6 parts in each topic: 456 places.
fn place(n: u64) -> [String; 3] {
    [
        format!("area{}", n % 8),
        format!("topic{}", n / 8 % 8),
        format!("part{}", n / 64 % 6),
    ]
}

// Half numbers, half sentences from a few hundred words.
fn value(n: u64) -> String {
    if n.is_multiple_of(2) {
        return (n % 200).to_string();
    }
    let word = |i: u64| format!("word{}", (n / 2 * 7 + i * i * 31) % 300);
    let mut sentence: Vec<String> = (0..6).map(word).collect();
    if n.is_multiple_of(100_001) {
        sentence.push("zyzzyvas".to_string());
    }
    sentence.join(" ")
}

fn fill(things: &mut Things, start: SystemTime) {
    let mut at = start;
    for batch in 0..WRITES / BATCH {
        let turn = things.save(|things| {
            let mut done = Err(Error::Empty);
            for i in 0..BATCH {
                let n = batch * BATCH + i;
                at += APART;
                let [area, topic, part] = place(n / 3);
                let words = [area, topic, part, value(n)];
                done = Ok(things.write_in_turn(&words, at)?.1);
                // Every so often two parts of two areas are linked.
                if n % 5_000 == 4_999 {
                    let [area, topic, part, _] = words;
                    let other = format!("area{}", (n / 3 + 1) % 8);
                    let words = [
                        area,
                        topic.clone(),
                        part.clone(),
                        "+".to_string(),
                        other,
                        topic,
                        part,
                    ];
                    things.write_in_turn(&words, at)?;
                }
            }
            Ok(((), done?))
        });
        turn.unwrap();
    }
}

fn payment(n: u64) -> [String; 5] {
    [
        "bank".to_string(),
        "account".to_string(),
        format!("shop=shop{}", n % 200),
        format!("amount={n}"),
        format!("date=2026-{:02}-{:02}", n % 12 + 1, n % 28 + 1),
    ]
}

// All in one place. Gives when the last was written.
fn pay(things: &mut Things, start: SystemTime) -> SystemTime {
    let mut at = start;
    for batch in 0..PAYMENTS / BATCH {
        let turn = things.save(|things| {
            let mut done = Err(Error::Empty);
            for i in 0..BATCH {
                at += APART;
                done = Ok(things.write_in_turn(&payment(batch * BATCH + i), at)?.1);
            }
            Ok(((), done?))
        });
        turn.unwrap();
    }
    at
}

fn timed<T>(what: &str, limit: Duration, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = run();
    let took = start.elapsed();
    println!("{what}: {took:?}");
    assert!(took < limit, "{what} took {took:?}, more than {limit:?}");
    result
}

#[test]
#[ignore = "fills a few gigabytes and takes a long while"]
fn a_million_things() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("termina.db");
    let now = SystemTime::now();
    let mut things = Things::open(&path).unwrap();
    // Only for the filling: what is measured runs as `tatl` does.
    things
        .db
        .execute_batch("PRAGMA synchronous = OFF; PRAGMA cache_size = -1000000;")
        .unwrap();
    timed("filling", SLOWEST * 10, || {
        let paid = pay(&mut things, now - APART * ((WRITES + PAYMENTS) as u32 + 1));
        fill(&mut things, paid);
        for reps in ["12", "14", "16"] {
            let words = owned(&["gym", "monday", "bench", "reps", reps]);
            things.write(&words, now).unwrap();
        }
    });
    drop(things);
    // Closed, so all of it is in the one file.
    let size = std::fs::metadata(&path).unwrap().len();
    println!("the file: {} MB", size / 1_000_000);

    let mut things = Things::open(&path).unwrap();
    let one = timed("one write", QUICK, || {
        let words = owned(&["area1", "topic2", "part3", "one more"]);
        things.write(&words, SystemTime::now()).unwrap()
    });
    let Written::Added { id: Some(one), .. } = one else {
        panic!("a value has an id");
    };
    timed("an edit", QUICK, || {
        let words = owned(&["area1", "topic2", "part3", &one, "reworded"]);
        things.edit(&words, SystemTime::now()).unwrap()
    });
    timed("view of a small place", QUICK, || {
        things.view(&owned(&["gym"])).unwrap()
    });
    timed("get with skipped steps", QUICK, || {
        things.get_under(&owned(&["gym", "reps"])).unwrap()
    });
    let rare = timed("a rare word", QUICK, || things.search("zyzzyvas").unwrap());
    println!("  {} found", rare.len());
    let common = timed("a common word", SLOW, || things.search("word7").unwrap());
    println!("  {} found", common.len());
    let typo = timed("a typo", QUICK, || things.search("zyzyvas").unwrap());
    println!("  {} found", typo.len());
    let latest = timed("the latest timeline", QUICK, || {
        let day = |at: SystemTime| {
            Timestamp::try_from(at)
                .unwrap()
                .to_zoned(TimeZone::UTC)
                .date()
        };
        let first = day(SystemTime::now() - Duration::from_secs(6 * 86_400));
        things.timeline(&[], day, |shown| shown >= first).unwrap()
    });
    println!("  {} shown", latest.entries.len());
    let more = timed("one more payment", QUICK, || {
        things.write(&payment(PAYMENTS), SystemTime::now()).unwrap()
    });
    let Written::Added { id: Some(id), .. } = more else {
        panic!("a payment has an id");
    };
    timed("moving it", QUICK, || {
        let words = owned(&["bank", "account", &id, "to", "area1", "topic2", "part3"]);
        things.move_thing(&words, SystemTime::now()).unwrap()
    });
    timed("moving it back", QUICK, || {
        let words = owned(&["area1", "topic2", "part3", &id, "to", "bank", "account"]);
        things.move_thing(&words, SystemTime::now()).unwrap()
    });
    timed("deleting it", QUICK, || {
        let words = owned(&["bank", "account", &id]);
        things.delete(&words, false, SystemTime::now()).unwrap()
    });
    let amounts = timed("get every amount", SLOW, || {
        things.get_under(&owned(&["bank", "amount"])).unwrap()
    });
    println!("  {} got", amounts.len());
    let paid = timed("two words of one payment", QUICK, || {
        things.search("shop145 12345").unwrap()
    });
    timed("a common and a rare word of one", QUICK, || {
        things.search("amount 12345").unwrap()
    });
    println!("  {} found", paid.len());
    let turn = things.save(|things| {
        let mut done = Err(Error::Empty);
        for n in 0..1_000 {
            let words = owned(&["hub", "+", "spoke", &format!("shared {n}")]);
            done = Ok(things.write_in_turn(&words, SystemTime::now())?.1);
        }
        Ok(((), done?))
    });
    turn.unwrap();
    timed("a link", QUICK, || {
        let words = owned(&["hub", "+", "spoke"]);
        things.write(&words, SystemTime::now()).unwrap()
    });
    timed("view of a place with 1,000 shared pieces", QUICK, || {
        things.view(&owned(&["hub"])).unwrap()
    });
    timed("renaming an area", QUICK, || {
        let words = owned(&["area2", "storehouse"]);
        things.edit(&words, SystemTime::now()).unwrap()
    });
    timed("deleting an area", SLOWEST, || {
        let words = owned(&["area3"]);
        things.delete(&words, true, SystemTime::now()).unwrap()
    });
    let undone = timed("undoing that", SLOWEST, || {
        things.undo(SystemTime::now()).unwrap()
    });
    assert!(undone.is_some());
}
