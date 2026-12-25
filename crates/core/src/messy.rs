//! Long runs of commands picked by chance, with everything that must always hold
//! looked at after each. A seed gives the same run every time, and a failure
//! prints the commands that led to it. Many more seeds:
//! `cargo test --release -p termina-core messy_for_long -- --ignored`

use std::collections::{BTreeMap, HashSet};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::names::{key, words};
use crate::testing::saved;
use crate::{
    Error, Id, Line, Link, Math, Order, Result, Said, Spot, Things, Turn, Undated, Version, What,
};

// Few enough that names meet all the time.
const NAMES: [&str; 9] = [
    "jobs",
    "rust",
    "Rust!",
    "learning",
    "tools",
    "12",
    "?!",
    "two words",
    "one longer thought, about rust",
];
const DETAILS: [&str; 5] = ["reps=12", "Reps=8", "weight=60", "tag=a", "tag=two words"];
const DATES: [&str; 3] = ["date=2025-02-28", "date=2026-12-01", "date=2027-01-01"];

#[derive(Debug)]
enum Command {
    Write(Vec<String>),
    Edit(Vec<String>),
    Move(Vec<String>),
    Delete(Vec<String>, bool),
    Undo,
    Redo,
    /// What a program does; with true it goes on after a refusal.
    Turn(Vec<Act>, bool),
}

#[derive(Debug)]
enum Act {
    Add(Spot, Said, Option<Date>),
    Draw(Spot, u8),
    Redraw(Id, u8),
    Say(Id, Said),
    Day(Id, Option<Date>),
    Delete(Id),
    TakeOut(Id, Option<Id>),
    Section(String, String),
    NewSection(Spot, String),
    Rename(Id, String),
    Place(Id, Option<Id>, Spot),
    Tie(Id, Id),
    /// What is added after it was written so many days before.
    Written(u64),
    Stays,
}

impl Act {
    fn run(&self, turn: &mut Turn) -> Result<()> {
        match self {
            Act::Add(spot, said, date) => turn.add(*spot, said, *date).map(drop),
            Act::Draw(spot, bytes) => turn.add_drawing(*spot, &[*bytes]).map(drop),
            Act::Redraw(id, bytes) => turn.redraw(*id, &[*bytes]),
            Act::Say(id, said) => turn.say(*id, said),
            Act::Day(id, date) => turn.set_date(*id, *date),
            Act::Delete(id) => turn.delete(*id),
            Act::TakeOut(id, above) => turn.take_out(*id, *above),
            Act::Section(one, other) => turn.section(&[one, other]).map(drop),
            Act::NewSection(spot, name) => turn.new_section(*spot, name).map(drop),
            Act::Rename(id, name) => turn.rename(*id, name).map(drop),
            Act::Place(id, from, to) => turn.place(*id, *from, *to).map(drop),
            Act::Tie(one, other) => turn.link(*one, *other),
            Act::Written(days) => {
                let first = UNIX_EPOCH + Duration::from_secs(1_798_000_000);
                turn.written(Some(first - Duration::from_secs(days * 86_400)));
                Ok(())
            }
            Act::Stays => {
                turn.stays();
                Ok(())
            }
        }
    }
}

impl Act {
    // What it can make a section of, which can then become one with another.
    fn opens(&self) -> [Option<Id>; 2] {
        match self {
            Act::Add(spot, ..)
            | Act::Draw(spot, _)
            | Act::NewSection(spot, _)
            | Act::Place(_, _, spot) => [spot.above, None],
            Act::Tie(one, other) => [Some(*one), Some(*other)],
            _ => [None, None],
        }
    }
}

// Nothing was refused; something went wrong.
fn is_broken(error: &Error) -> bool {
    matches!(
        error,
        Error::Disk(_) | Error::Damaged | Error::Busy | Error::Ids(_) | Error::Dropped
    )
}

// SplitMix64.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % sides as u64) as usize
    }

    fn one_in(&mut self, sides: usize) -> bool {
        self.roll(sides) == 0
    }

    fn pick(&mut self, from: &[&str]) -> String {
        from[self.roll(from.len())].to_string()
    }
}

struct Messy {
    /// The seed and the commands so far, printed when something is wrong.
    log: String,
    things: Things,
    dice: Dice,
    now: SystemTime,
    /// Every row as it was where undo goes no further.
    start: Vec<String>,
    /// Every row as it was before each command that undo can take back.
    done: Vec<Vec<String>>,
    /// And before each undo that redo can take back.
    undone: Vec<Vec<String>>,
    /// What the history alone says there is.
    told: BTreeMap<Id, Version>,
    heard: u64,
}

impl Messy {
    fn new(seed: u64) -> Self {
        Self {
            log: format!("seed {seed}\n"),
            things: Things::in_memory().unwrap(),
            dice: Dice(seed),
            now: UNIX_EPOCH + Duration::from_secs(1_798_000_000),
            start: Vec::new(),
            done: Vec::new(),
            undone: Vec::new(),
            told: BTreeMap::new(),
            heard: 0,
        }
    }

    fn one_of(&mut self, sql: &str) -> Option<Id> {
        let ids = self.things.ids(sql, []).unwrap();
        (!ids.is_empty()).then(|| ids[self.dice.roll(ids.len())])
    }

    // What leads to a thing that is there, in one of its places.
    fn there(&mut self) -> Vec<String> {
        let Some(id) = self.one_of("SELECT id FROM things ORDER BY id") else {
            return self.anywhere();
        };
        let above = self.things.above(id).unwrap();
        let mut path = match above[self.dice.roll(above.len())] {
            Some(above) => self.things.path_of(above).unwrap(),
            None => Vec::new(),
        };
        path.push(match self.things.shown(id).unwrap() {
            Some(id) => id,
            None => self.things.value(id).unwrap(),
        });
        path
    }

    fn anywhere(&mut self) -> Vec<String> {
        let steps = 1 + self.dice.roll(3);
        (0..steps).map(|_| self.dice.pick(&NAMES)).collect()
    }

    // By names alone, so what is written can go under a piece too.
    fn place(&mut self) -> Vec<String> {
        let named = "SELECT id FROM things WHERE written OR name != '' ORDER BY id";
        match self.one_of(named) {
            Some(id) if self.dice.one_in(2) => self.things.path_of(id).unwrap(),
            _ => self.anywhere(),
        }
    }

    // Brings two sections that share something nearer to being one.
    fn together(&mut self) -> Option<Command> {
        let shared = "SELECT below FROM links WHERE above IS NOT NULL
             GROUP BY below HAVING count(*) > 1 ORDER BY below";
        let shared = self.one_of(shared)?;
        let above = self.things.above(shared).unwrap();
        let sections: Vec<Id> = above.into_iter().flatten().collect();
        let (one, other) = (sections[0], sections[1]);
        let mut words = self.things.path_of(one).unwrap();
        let goal = self.things.path_of(other).unwrap();
        let (name, place) = goal.split_last()?;
        if words[..words.len() - 1] == *place {
            words.push(name.clone());
            return Some(Command::Edit(words));
        }
        words.push("to".to_string());
        match place.is_empty() {
            true => words.push("top".to_string()),
            false => words.extend_from_slice(place),
        }
        Some(Command::Move(words))
    }

    // Paths with a `+` between them.
    fn joined(&mut self, mut one: Vec<String>, other: Vec<String>) -> Vec<String> {
        one.push("+".to_string());
        one.extend(other);
        one
    }

    fn details(&mut self) -> Vec<String> {
        let count = 1 + self.dice.roll(3);
        (0..count).map(|_| self.dice.pick(&DETAILS)).collect()
    }

    fn tied(&mut self) -> Option<Vec<String>> {
        let one = self.one_of("SELECT one FROM ties ORDER BY id")?;
        let other = self.things.ties_of(one).unwrap()[0].across(one);
        let one = self.things.path_of(one).unwrap();
        let other = self.things.path_of(other).unwrap();
        Some(self.joined(one, other))
    }

    fn any(&mut self) -> Option<Id> {
        self.one_of("SELECT id FROM things ORDER BY id")
    }

    // A place to put something, most often a section, beside something there.
    fn spot(&mut self) -> Spot {
        let sections = "SELECT id FROM things WHERE NOT written ORDER BY id";
        let above = match self.dice.roll(6) {
            0 => None,
            1 => self.any(),
            _ => self.one_of(sections),
        };
        let there = self.things.below(above).unwrap();
        let beside = match there.is_empty() {
            true => None,
            false => Some(there[self.dice.roll(there.len())]),
        };
        let order = match (self.dice.roll(4), beside) {
            (0, _) => Order::First,
            (1, Some(id)) => Order::Before(id),
            (2, Some(id)) => Order::After(id),
            _ => Order::Last,
        };
        Spot { above, order }
    }

    fn said(&mut self) -> Said {
        if self.dice.one_in(3) {
            let mut details = Vec::new();
            for name in ["reps", "weight", "tag"] {
                let values = (0..self.dice.roll(3))
                    .map(|_| self.dice.pick(&NAMES))
                    .collect();
                details.push((name.to_string(), values));
            }
            // With all of them empty it is refused.
            details.retain(|(_, values): &(String, Vec<String>)| !values.is_empty());
            let first = self.dice.roll(details.len().max(1));
            details.rotate_left(first);
            return Said::Details(details);
        }
        match self.dice.one_in(3) {
            true => Said::Text(self.dice.pick(&["x=5", "+", "date=2026-12-12", "a\nb"])),
            false => Said::Text(self.dice.pick(&NAMES)),
        }
    }

    fn day(&mut self) -> Option<Date> {
        let days = ["2025-02-28", "2026-12-01", "2027-01-01"];
        (!self.dice.one_in(3)).then(|| self.dice.pick(&days).parse().unwrap())
    }

    fn act(&mut self) -> Option<Act> {
        let id = self.any()?;
        let above = self.things.above(id).unwrap();
        let above = above[self.dice.roll(above.len())];
        let bytes = self.dice.roll(3) as u8;
        Some(match self.dice.roll(19) {
            0..=2 => Act::Add(self.spot(), self.said(), self.day()),
            3 => Act::Draw(self.spot(), bytes),
            4 => {
                let drawn = "SELECT id FROM things WHERE drawing IS NOT NULL ORDER BY id";
                Act::Redraw(self.one_of(drawn).unwrap_or(id), bytes)
            }
            5 | 6 => Act::Say(id, self.said()),
            7 => Act::Day(id, self.day()),
            8 => Act::Delete(id),
            9 => Act::TakeOut(id, above),
            10 => Act::Section(self.dice.pick(&NAMES), self.dice.pick(&NAMES)),
            11 => Act::NewSection(self.spot(), self.dice.pick(&NAMES)),
            12 => Act::Rename(id, self.dice.pick(&NAMES)),
            18 => Act::Tie(id, self.any()?),
            13 if self.dice.one_in(6) => Act::Stays,
            13 => Act::Written(self.dice.roll(1000) as u64),
            _ => Act::Place(id, above, self.spot()),
        })
    }

    fn command(&mut self) -> Command {
        match self.dice.roll(35) {
            27.. => {
                let acts = (0..1 + self.dice.roll(3))
                    .filter_map(|_| self.act())
                    .collect();
                Command::Turn(acts, self.dice.one_in(3))
            }
            0..=5 => {
                let mut words = self.place();
                words.push(self.dice.pick(&NAMES));
                if self.dice.one_in(4) {
                    words.push(self.dice.pick(&DATES));
                }
                Command::Write(words)
            }
            6 => {
                let mut words = self.place();
                words.extend(self.details());
                if self.dice.one_in(4) {
                    words.push(self.dice.pick(&DATES));
                }
                Command::Write(words)
            }
            7 => {
                let (one, other) = (self.place(), self.place());
                let mut words = self.joined(one, other);
                match self.dice.one_in(3) {
                    true => words.extend(self.details()),
                    false => words.push(self.dice.pick(&NAMES)),
                }
                Command::Write(words)
            }
            8 => {
                let (one, other) = (self.place(), self.there());
                Command::Write(self.joined(one, other))
            }
            9 | 10 => {
                let (one, other) = (self.there(), self.there());
                Command::Write(self.joined(one, other))
            }
            11 => {
                let words = match self.tied() {
                    Some(words) => words,
                    None => {
                        let (one, other) = (self.there(), self.there());
                        self.joined(one, other)
                    }
                };
                Command::Delete(words, false)
            }
            12 | 13 => {
                let recursive = self.dice.one_in(2);
                Command::Delete(self.there(), recursive)
            }
            14..=16 => {
                let mut words = self.there();
                words.push("to".to_string());
                match self.dice.one_in(4) {
                    true => words.push("top".to_string()),
                    false => words.extend(self.place()),
                }
                Command::Move(words)
            }
            17..=19 => {
                let mut words = self.there();
                match self.dice.roll(4) {
                    0 => words.extend(self.details()),
                    1 => words.push(self.dice.pick(&DATES)),
                    2 => {
                        words.push(self.dice.pick(&NAMES));
                        words.push(self.dice.pick(&DATES));
                    }
                    _ => words.push(self.dice.pick(&NAMES)),
                }
                Command::Edit(words)
            }
            20..=22 => Command::Undo,
            23 => Command::Redo,
            _ => match self.together() {
                Some(command) => command,
                None => Command::Delete(self.there(), true),
            },
        }
    }

    fn step(&mut self) {
        let command = self.command();
        self.log.push_str(&format!("{command:?}\n"));
        self.now += Duration::from_secs(1 + self.dice.roll(40_000) as u64);
        let at = self.now;
        let before = saved(&self.things);
        let last = self.things.last_change().unwrap();
        let was = self.told.clone();
        let mut pieces = self.all();
        pieces.retain(|&id| self.things.is_piece(id).unwrap());
        if let Command::Turn(acts, _) = &command {
            pieces.retain(|&id| !acts.iter().any(|act| act.opens().contains(&Some(id))));
        }
        let done = match &command {
            Command::Undo => return self.undo(before),
            Command::Redo => return self.redo(before),
            Command::Write(words) => self.things.write(words, at).map(|_| ()),
            Command::Edit(words) => self.things.edit(words, at).map(|_| ()),
            Command::Move(words) => self.things.move_thing(words, at).map(|_| ()),
            Command::Delete(words, recursive) => {
                self.things.delete(words, *recursive, at).map(|_| ())
            }
            Command::Turn(acts, go_on) => self.things.change(at, |turn| {
                for act in acts {
                    match act.run(turn) {
                        Err(error) if *go_on && !is_broken(&error) => {}
                        done => done?,
                    }
                }
                Ok(())
            }),
        };
        if let Err(error) = &done {
            self.log.push_str(&format!("  {error}\n"));
            assert!(!is_broken(error), "{error}");
        }
        let changed = self.things.last_change().unwrap() > last;
        assert!(done.is_ok() || !changed, "a refused command left changes");
        let stays = matches!(&command, Command::Turn(acts, _)
            if acts.iter().any(|act| matches!(act, Act::Stays)));
        if changed && stays {
            self.start = saved(&self.things);
            self.done.clear();
            self.undone.clear();
        } else if changed {
            self.done.push(before);
            self.undone.clear();
        } else {
            assert!(saved(&self.things) == before, "a change went unrecorded");
        }
        self.look_over();
        let deletes = |act: &Act| matches!(act, Act::Delete(_) | Act::TakeOut(..));
        match command {
            Command::Delete(..) => self.took_only_what_it_should(&was),
            Command::Turn(acts, _) if acts.iter().any(deletes) => {}
            _ => assert!(
                pieces.iter().all(|piece| self.told.contains_key(piece)),
                "a piece is gone, and nothing was deleted"
            ),
        }
    }

    // A delete cuts one link, and what the top then can't reach is gone. Worked
    // out here from the history alone.
    fn took_only_what_it_should(&self, was: &BTreeMap<Id, Version>) {
        let links = |all: &BTreeMap<Id, Version>| {
            let links = all.values().filter_map(|version| match version {
                Version::Link(link) => Some(link.clone()),
                _ => None,
            });
            links.collect::<Vec<_>>()
        };
        let before = links(was);
        let left = links(&self.told);
        if left.len() == before.len() {
            return;
        }
        let right = before
            .iter()
            .filter(|cut| !self.told.contains_key(&cut.id))
            .any(|cut| {
                let kept: Vec<&Link> = before.iter().filter(|link| link.id != cut.id).collect();
                let mut reached: HashSet<Option<Id>> = HashSet::from([None]);
                loop {
                    let count = reached.len();
                    for link in &kept {
                        if reached.contains(&link.above) {
                            reached.insert(Some(link.below));
                        }
                    }
                    if reached.len() == count {
                        break;
                    }
                }
                kept.into_iter()
                    .filter(|link| reached.contains(&link.above))
                    .eq(left.iter())
            });
        assert!(right, "a delete took too much or too little");
    }

    fn undo(&mut self, before: Vec<String>) {
        let step = self.things.undo(self.now).unwrap();
        assert_eq!(step.is_some(), !self.done.is_empty());
        if let Some(was) = self.done.pop() {
            assert!(saved(&self.things) == was, "undo left something else");
            self.undone.push(before);
        }
        self.look_over();
    }

    fn redo(&mut self, before: Vec<String>) {
        let step = self.things.redo(self.now).unwrap();
        assert_eq!(step.is_some(), !self.undone.is_empty());
        if let Some(was) = self.undone.pop() {
            assert!(saved(&self.things) == was, "redo left something else");
            self.done.push(before);
        }
        self.look_over();
    }

    fn all(&self) -> Vec<Id> {
        self.things.ids("SELECT id FROM things", []).unwrap()
    }

    // What has to hold after any command.
    fn look_over(&mut self) {
        let things = &self.things;
        for change in things.changes_since(self.heard).unwrap() {
            self.heard = change.number;
            let id = change.version.id();
            let was = match change.what {
                What::Deleted => self.told.remove(&id),
                _ => self.told.insert(id, change.version.clone()),
            };
            match change.what {
                What::Made => assert!(was.is_none(), "made twice"),
                What::Changed => assert!(was.is_some(), "changed but never made"),
                What::Deleted => assert_eq!(was, Some(change.version)),
            }
        }

        let mut there = BTreeMap::new();
        for id in self.all() {
            let thing = things.thing(id).unwrap();
            let mut told = words(&thing.value);
            told.sort();
            told.dedup();
            assert_eq!(self.words_of(id), told);
            let name = key(&thing.value);
            let mut places = HashSet::new();
            for link in things.links_over(id).unwrap() {
                assert!(places.insert(link.above), "twice in one place: {name}");
                assert!(
                    things.named(link.above, &name).unwrap().contains(&id),
                    "not found by its name: {name}"
                );
                if link.above.is_none() && thing.is_named() {
                    let named = things.named(None, &name).unwrap();
                    assert_eq!(named, [id], "twice at the top: {name}");
                }
                there.insert(link.id, Version::Link(link));
            }
            for tie in things.ties_of(id).unwrap() {
                assert!(thing.is_named(), "a set or a drawing is linked");
                there.insert(tie.id, Version::Tie(tie));
            }
            there.insert(id, Version::Thing(thing));
        }
        assert!(there == self.told, "the history says something else");

        let mut reached = HashSet::new();
        for id in things.below(None).unwrap() {
            reached.extend(things.tree(id).unwrap());
        }
        assert_eq!(reached.len(), self.all().len(), "cut off from the top");
        self.can_be_typed();
    }

    // A path leads to every section, and to a place of every piece.
    fn can_be_typed(&self) {
        let things = &self.things;
        let mut led_to = HashSet::from([None]);
        let mut open = vec![None];
        while let Some(above) = open.pop() {
            for id in things.below(above).unwrap() {
                let name = key(&things.value(id).unwrap());
                if things.section_in(above, &name).unwrap() == Some(id) && led_to.insert(Some(id)) {
                    open.push(Some(id));
                }
            }
        }
        for id in self.all() {
            if things.whole(id).unwrap() != id {
                continue;
            }
            let led = match things.is_piece(id).unwrap() {
                true => things
                    .above(id)
                    .unwrap()
                    .iter()
                    .any(|above| led_to.contains(above)),
                false => led_to.contains(&Some(id)),
            };
            assert!(led, "no path leads to {}", things.text(id).unwrap());
        }
    }

    fn words_of(&self, id: Id) -> Vec<String> {
        let mut statement = self
            .things
            .db
            .prepare_cached("SELECT word FROM words WHERE thing = ?1 ORDER BY word")
            .unwrap();
        statement
            .query_map([id.to_bytes()], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    // Every way of reading shows what is there.
    fn read_all(&self) {
        let things = &self.things;
        let mut seen = HashSet::new();
        for id in things.below(None).unwrap() {
            let thing = things.thing(id).unwrap();
            if !thing.is_named() {
                continue;
            }
            let path = [thing.value];
            let mut printed = HashSet::new();
            let mut shown = 0;
            for tree in things.view(&path).unwrap() {
                // Get leaves out the matches further down.
                let whole = tree.path.len() == 1;
                for line in tree.under {
                    shown += usize::from(whole && matches!(line, Line::Thing { .. }));
                    if let Line::Thing { id: Some(id), .. } = line {
                        assert!(printed.insert(id.clone()), "{id} is printed twice");
                    }
                }
            }
            seen.extend(printed);
            things.get_under(&path).unwrap();
            // A view prints what is shared once, this in each of its places.
            let all = things.get_all(&path).unwrap().len();
            assert!(all >= shown);
            assert_eq!(things.data(&path, true, day).unwrap().len(), all);
            for math in [Math::Sum, Math::Avg, Math::Min, Math::Max] {
                match things.work_out(&path, true, math) {
                    Ok(_) | Err(Error::NoNumbers(_)) => {}
                    Err(error) => panic!("{error}"),
                }
            }
            things.next_names(&path).unwrap();
            things.next_sections(&path).unwrap();
            things.timeline(&path, day, |_| true).unwrap();
        }

        let mut written = 0;
        for id in self.all() {
            let thing = things.thing(id).unwrap();
            written += usize::from(thing.written);
            let Some(shown) = things.shown(id).unwrap() else {
                continue;
            };
            if things.above(id).unwrap().iter().any(Option::is_some) {
                assert!(seen.contains(&shown), "{shown} is in no view");
            }
            let found = things.look(id).unwrap().unwrap();
            assert_eq!(found.id, id);
            if thing.is_named() {
                let having = things.containing(&thing.value).unwrap();
                assert!(having.contains(&found), "{} is not found", thing.value);
            }
            let text = things.text(id).unwrap();
            if thing.drawing.is_some() {
                assert_eq!(things.drawing(id).unwrap().len(), 1);
            } else if !words(&text).is_empty() {
                let found = things.search(&text).unwrap();
                assert!(
                    found.iter().any(|entry| entry.id.as_ref() == Some(&shown)),
                    "{text} is not found"
                );
            }
        }
        let timeline = things.timeline(&[], day, |_| true).unwrap();
        assert_eq!(timeline.entries.len(), written);
        let ever = Date::MIN..=Date::MAX;
        let dated = things.between(None, ever, Undated::DayWritten(&day));
        assert_eq!(dated.unwrap().len(), written);

        let mut sections = self.all();
        sections.retain(|&id| things.whole(id).unwrap() == id && !things.is_piece(id).unwrap());
        sections.sort();
        let found = things.sections().unwrap();
        assert!(found.iter().map(|section| section.id).eq(sections));
        things.under(None, true).unwrap();
    }
}

impl Drop for Messy {
    fn drop(&mut self) {
        if thread::panicking() {
            println!("{}", self.log);
            for id in self.all() {
                println!("{id} {:?}", self.things.as_shown(id));
            }
        }
    }
}

fn day(at: SystemTime) -> Date {
    let at = Timestamp::try_from(at).unwrap();
    at.to_zoned(TimeZone::UTC).date()
}

fn run(seed: u64, steps: usize) {
    let mut messy = Messy::new(seed);
    for step in 0..steps {
        messy.step();
        if step % 20 == 0 {
            messy.read_all();
        }
    }
    messy.read_all();

    messy.log.push_str("all the way back, and forward again\n");
    let end = saved(&messy.things);
    let commands = messy.done.len();
    while !messy.done.is_empty() {
        let before = saved(&messy.things);
        messy.undo(before);
    }
    assert!(saved(&messy.things) == messy.start);
    assert!(messy.things.undo(messy.now).unwrap().is_none());
    for _ in 0..commands {
        let before = saved(&messy.things);
        messy.redo(before);
    }
    assert!(saved(&messy.things) == end);

    let whole: String = messy
        .things
        .db
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap();
    assert_eq!(whole, "ok");
}

#[test]
fn whatever_is_done_nothing_is_lost_and_all_of_it_can_be_undone() {
    thread::scope(|scope| {
        for seed in 0..8 {
            scope.spawn(move || run(seed, 200));
        }
    });
}

#[test]
#[ignore = "takes minutes"]
fn messy_for_long() {
    thread::scope(|scope| {
        for lane in 0..8 {
            scope.spawn(move || {
                for seed in 0..125 {
                    run(1_000 * (lane + 1) + seed, 200);
                }
            });
        }
    });
}
