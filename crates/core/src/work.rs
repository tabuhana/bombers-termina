// That a command does no more work with ten times as much saved. SQLite's own
// steps are counted, not time, so any machine gives the same answer.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::ids::short_id;
use crate::testing::owned;
use crate::{Error, Math, Order, Result, Said, Spot, Things, Undated};

const SMALL: u64 = 400;
const BIG: u64 = 10 * SMALL;

// Some hundred places, and at the end a few things of its own.
fn filled(count: u64) -> Things {
    let mut things = Things::in_memory().unwrap();
    let start = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    things
        .save(|things| {
            let mut done = Err(Error::Empty);
            for n in 0..count {
                let words = [
                    format!("area{}", n % 5),
                    format!("topic{}", n / 5 % 20),
                    format!("word{} common", n % 90),
                    format!("date=2024-{:02}-{:02}", n % 12 + 1, n % 28 + 1),
                ];
                let words = &words[..3 + (n % 2) as usize];
                done = Ok(things
                    .write_in_turn(words, start + Duration::from_secs(n))?
                    .1);
            }
            Ok(((), done?))
        })
        .unwrap();
    for words in [
        &["gym", "monday", "bench", "reps", "12"][..],
        &["gym", "monday", "bench", "reps", "14"],
        &["gym", "monday", "bench", "weight=60", "date=2026-12-20"],
        &["food", "zyzzyvas"],
    ] {
        things.write(&owned(words), now()).unwrap();
    }
    things
}

// Noon on Tuesday the 22nd of December 2026.
fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_797_940_800)
}

fn day(at: SystemTime) -> Date {
    let at = Timestamp::try_from(at).unwrap();
    at.to_zoned(TimeZone::UTC).date()
}

fn count(things: &mut Things, run: Command) -> usize {
    let steps = Arc::new(AtomicUsize::new(0));
    let counted = steps.clone();
    let step = move || {
        counted.fetch_add(1, Ordering::Relaxed);
        false
    };
    things.db.progress_handler(1, Some(step)).unwrap();
    run(things).unwrap();
    things.db.progress_handler(0, None::<fn() -> bool>).unwrap();
    steps.load(Ordering::Relaxed)
}

type Command = fn(&mut Things) -> Result<()>;

fn first_rep(things: &Things) -> Result<String> {
    let reps = things.ids("SELECT id FROM things WHERE name = 'reps'", [])?;
    Ok(short_id(things.below(Some(reps[0]))?[0]))
}

// In this order, each on what the ones before left.
const COMMANDS: [(&str, Command); 23] = [
    ("a write", |things| {
        let words = owned(&["gym", "monday", "bench", "reps", "16"]);
        things.write(&words, now()).map(drop)
    }),
    ("a write in new places", |things| {
        let words = owned(&["travel", "rome", "the pantheon", "date=2026-12-21"]);
        things.write(&words, now()).map(drop)
    }),
    ("a shared write", |things| {
        let words = owned(&["travel", "+", "food", "pasta"]);
        things.write(&words, now()).map(drop)
    }),
    ("a link", |things| {
        things.write(&owned(&["gym", "+", "food"]), now()).map(drop)
    }),
    ("an edit", |things| {
        let id = first_rep(things)?;
        let words = owned(&["gym", "monday", "bench", "reps", &id, "13"]);
        things.edit(&words, now()).map(drop)
    }),
    ("a move", |things| {
        let id = first_rep(things)?;
        let words = owned(&["gym", "monday", "bench", "reps", &id, "to", "travel"]);
        things.move_thing(&words, now()).map(drop)
    }),
    ("a rename that joins", |things| {
        things.edit(&owned(&["travel", "food"]), now()).map(drop)
    }),
    ("a view", |things| things.view(&owned(&["gym"])).map(drop)),
    ("the top", |things| things.top().map(drop)),
    ("a get with steps left out", |things| {
        things.get_under(&owned(&["gym", "reps"])).map(drop)
    }),
    ("a get of all of it", |things| {
        things.get_all(&owned(&["gym"])).map(drop)
    }),
    ("a get for a program", |things| {
        things.data(&owned(&["gym"]), true, day).map(drop)
    }),
    ("a sum", |things| {
        let path = owned(&["gym", "reps"]);
        things.work_out(&path, false, Math::Sum).map(drop)
    }),
    ("a search", |things| things.search("zyzzyvas").map(drop)),
    ("a timeline of the last week", |things| {
        let first = "2026-12-16".parse().unwrap();
        let week = things.timeline(&[], day, |day| day >= first)?;
        assert!(week.older && week.entries.len() > 5);
        Ok(())
    }),
    ("the days between two", |things| {
        let days = "2026-12-01".parse().unwrap()..="2026-12-31".parse().unwrap();
        let gym = things.section_id(&["gym"])?;
        let found = things.between(gym, days, Undated::DayWritten(&day))?;
        assert!(found.len() > 2);
        Ok(())
    }),
    ("exact characters", |things| {
        assert_eq!(things.containing(" pantheon")?.len(), 1);
        assert_eq!(things.containing("the pantheon")?.len(), 1);
        Ok(())
    }),
    ("a program's turn", |things| {
        things.change(now(), |turn| {
            let above = Some(turn.section(&["gym", "monday"])?);
            let order = Order::Last;
            let said = Said::Text("stretch".to_string());
            let id = turn.add(Spot { above, order }, &said, None)?;
            turn.say(id, &Said::Text("stretch more".to_string()))?;
            let order = Order::First;
            turn.place(id, above, Spot { above, order }).map(drop)
        })
    }),
    ("a drawing", |things| {
        things.change(now(), |turn| {
            let above = Some(turn.section(&["gym"])?);
            let order = Order::Last;
            let id = turn.add_drawing(Spot { above, order }, &[7; 5000])?;
            turn.redraw(id, &[7; 6000])?;
            turn.drawing(id).map(drop)
        })
    }),
    ("a program's delete", |things| {
        let id = things.section_id(&["gym", "monday"])?.ok_or(Error::Gone)?;
        things.change(now(), |turn| turn.delete(id))
    }),
    ("a delete", |things| {
        things.delete(&owned(&["gym"]), true, now()).map(drop)
    }),
    ("an undo", |things| things.undo(now()).map(drop)),
    ("a redo", |things| things.redo(now()).map(drop)),
];

#[test]
fn no_command_works_harder_when_more_is_saved() {
    let mut small = filled(SMALL);
    let mut big = filled(BIG);

    for (name, command) in COMMANDS {
        let few = count(&mut small, command);
        let many = count(&mut big, command);
        println!("{name}: {few}, then {many}");
        assert!(few > 0);
        assert!(many <= few + few / 4, "{name}: {few}, then {many}");
    }

    // What has more to give does cost more, so the counting works.
    let common: Command = |things| things.search("common").map(drop);
    let (few, many) = (count(&mut small, common), count(&mut big, common));
    assert!(many > 5 * few, "{few}, then {many}");
}
