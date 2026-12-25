// Changes made by a program: by whole ids, as they are, and several as one turn.

use std::ops::Deref;
use std::time::SystemTime;

use jiff::civil::Date;

use crate::delete::Target;
use crate::names::key;
use crate::sets::{detail, is_detail_name};
use crate::undo::Done;
use crate::{Did, Error, Id, Order, Result, Said, Spot, Thing, Things};

/// One turn of saving, which reads like `Things` and sees what it did so far.
pub struct Turn<'a> {
    things: &'a mut Things,
    at: SystemTime,
    acts: Vec<Act>,
    stays: bool,
}

struct Act {
    did: Did,
    thing: Id,
    /// Only a place was looked for, and some of its steps had to be made.
    steps: bool,
}

impl Deref for Turn<'_> {
    type Target = Things;

    fn deref(&self) -> &Things {
        self.things
    }
}

impl Things {
    /// Saves all that the work does as one turn, or none of it when it gives an
    /// error, which can be the caller's own. One undo takes all of it back.
    pub fn change<T, E: From<Error>>(
        &mut self,
        at: SystemTime,
        work: impl FnOnce(&mut Turn) -> Result<T, E>,
    ) -> Result<T, E> {
        let saved = self.hold(|things| {
            let mut turn = Turn {
                things,
                at,
                acts: Vec::new(),
                stays: false,
            };
            let saved = work(&mut turn)?;
            turn.still_open()?;
            if let Some(done) = turn.done()? {
                turn.things.keep(&done)?;
            }
            Ok(saved)
        });
        self.written = None;
        saved
    }
}

impl Turn<'_> {
    /// Makes undo stop at this turn: neither it nor what came before is taken back.
    pub fn stays(&mut self) {
        self.stays = true;
    }

    /// What is added from here on was written then; with None, now.
    pub fn written(&mut self, then: Option<SystemTime>) {
        self.things.written = then;
    }

    /// Adds a piece that says exactly this; no word of it is read as anything else.
    pub fn add(&mut self, spot: Spot, said: &Said, date: Option<Date>) -> Result<Id> {
        self.act(Did::Write, |things, at| {
            things.can_hold(spot.above)?;
            let id = match said {
                Said::Text(text) => {
                    things.can_say(text)?;
                    things.free_at_top(spot.above, text)?;
                    things.add_thing(text, true, date, at)?
                }
                Said::Details(details) => {
                    let details = checked(details)?;
                    let id = things.add_thing("", true, date, at)?;
                    things.be_details(id, &details, at)?;
                    id
                }
            };
            things.hang(id, spot, at)?;
            Ok((id, id))
        })
    }

    pub fn add_drawing(&mut self, spot: Spot, bytes: &[u8]) -> Result<Id> {
        self.act(Did::Write, |things, at| {
            things.can_hold(spot.above)?;
            let id = things.add_drawn(bytes, at)?;
            things.hang(id, spot, at)?;
            Ok((id, id))
        })
    }

    /// Makes a drawing these bytes.
    pub fn redraw(&mut self, id: Id, bytes: &[u8]) -> Result<()> {
        self.act(Did::Edit, |things, at| {
            let thing = things.whole_thing(id)?;
            if thing.drawing.is_none() {
                return Err(Error::Gone);
            }
            let drawing = Some(things.keep_bytes(bytes)?);
            if thing.drawing != drawing {
                things.change_thing(Thing { drawing, ..thing }, at)?;
            }
            Ok(((), id))
        })
    }

    /// Makes a piece say exactly this: a detail that isn't in it is gone.
    pub fn say(&mut self, id: Id, said: &Said) -> Result<()> {
        self.act(Did::Edit, |things, at| {
            let thing = things.whole_thing(id)?;
            if thing.drawing.is_some() {
                return Err(Error::Drawing);
            }
            if !things.is_piece(id)? {
                return Err(Error::Section(thing.value));
            }
            match said {
                Said::Details(details) => {
                    let details = checked(details)?;
                    if !thing.is_set() {
                        let value = String::new();
                        things.change_thing(Thing { value, ..thing }, at)?;
                    }
                    things.be_details(id, &details, at)?;
                }
                Said::Text(text) => {
                    things.can_say(text)?;
                    if thing.is_set() {
                        things.be_details(id, &[], at)?;
                    }
                    if thing.value != *text {
                        things.rename_thing(thing, text, at)?;
                    }
                }
            }
            Ok(((), id))
        })
    }

    /// Sets the day of a piece, or takes it away.
    pub fn set_date(&mut self, id: Id, date: Option<Date>) -> Result<()> {
        self.act(Did::Edit, |things, at| {
            let thing = things.whole_thing(id)?;
            if !things.is_piece(id)? {
                return Err(Error::DateSection(thing.value));
            }
            if thing.date != date {
                things.change_thing(Thing { date, ..thing }, at)?;
            }
            Ok(((), id))
        })
    }

    /// Takes a thing out of every place, with all in it that is nowhere else.
    pub fn delete(&mut self, id: Id) -> Result<()> {
        self.act(Did::Delete, |things, at| {
            things.whole_thing(id)?;
            things.delete_everywhere(id, at)?;
            Ok(((), id))
        })
    }

    /// Takes a thing out of one place; it is gone if that was the last.
    pub fn take_out(&mut self, id: Id, above: Option<Id>) -> Result<()> {
        self.act(Did::Delete, |things, at| {
            things.whole_thing(id)?;
            let link = things.link_in(id, above)?;
            let place = Vec::new();
            things.delete_in_turn(Target { link, place }, true, at)?;
            Ok(((), id))
        })
    }

    /// The section at an exact path; the steps that are missing are made.
    pub fn section(&mut self, path: &[impl AsRef<str>]) -> Result<Id> {
        let made = self.acts.len();
        let id = self.act(Did::Write, |things, at| {
            for name in path {
                can_name(name.as_ref())?;
            }
            let path: Vec<String> = path.iter().map(|name| name.as_ref().into()).collect();
            let place = things.walk(&path, &mut Vec::new(), at)?;
            let id = place.above.ok_or(Error::Empty)?;
            Ok((id, id))
        })?;
        if let Some(act) = self.acts.get_mut(made) {
            act.steps = true;
        }
        Ok(id)
    }

    /// Makes a section with nothing in it, where none has that name.
    pub fn new_section(&mut self, spot: Spot, name: &str) -> Result<Id> {
        self.act(Did::Write, |things, at| {
            can_name(name)?;
            things.can_hold(spot.above)?;
            things.free_at_top(spot.above, name)?;
            if things.section_in(spot.above, &key(name))?.is_some() {
                return Err(Error::There(name.to_string()));
            }
            let id = things.add_thing(name, false, None, at)?;
            things.hang(id, spot, at)?;
            Ok((id, id))
        })
    }

    /// Gives the id it has now: another one, when it became one with a section
    /// of that name.
    pub fn rename(&mut self, id: Id, name: &str) -> Result<Id> {
        self.act(Did::Edit, |things, at| {
            let thing = things.whole_thing(id)?;
            if things.is_piece(id)? {
                return Err(Error::Piece(things.text(id)?));
            }
            can_name(name)?;
            let now = match thing.value == name {
                true => id,
                false => things.rename_thing(thing, name, at)?,
            };
            Ok((now, id))
        })
    }

    /// Puts a thing somewhere else, or elsewhere in the same place. `from` is the
    /// place it leaves. Gives the id it has now, as `rename` does.
    pub fn place(&mut self, id: Id, from: Option<Id>, to: Spot) -> Result<Id> {
        self.act(Did::Move, |things, at| {
            things.whole_thing(id)?;
            let link = things.link_in(id, from)?;
            let mut now = id;
            if to.above != from {
                things.can_hold(to.above)?;
                now = things.rehang(link, to.above, at)?;
            }
            things.arrange(now, to.above, to.order, at)?;
            Ok((now, id))
        })
    }

    /// Links two sections, as `+` does; nothing when they are linked already.
    pub fn link(&mut self, one: Id, other: Id) -> Result<()> {
        self.act(Did::Link, |things, at| {
            things.can_hold(Some(one))?;
            things.can_hold(Some(other))?;
            // Two pieces would become two sections of one name.
            let name = things.value(other)?;
            let places = things.above(one)?;
            if one != other
                && key(&things.value(one)?) == key(&name)
                && things
                    .above(other)?
                    .iter()
                    .any(|above| places.contains(above))
            {
                return Err(Error::There(name));
            }
            let ends = [one, other].map(|end| (end, Vec::new()));
            let (_, thing) = things.link(ends.into(), Vec::new(), at)?;
            Ok(((), thing))
        })
    }

    // Does one thing, or nothing of it: its caller may go on after an error.
    fn act<T>(
        &mut self,
        did: Did,
        work: impl FnOnce(&mut Things, SystemTime) -> Result<(T, Id)>,
    ) -> Result<T> {
        self.still_open()?;
        let before = self.newest()?;
        self.db.execute_batch("SAVEPOINT act")?;
        match work(self.things, self.at) {
            Ok((given, thing)) => {
                self.db.execute_batch("RELEASE act")?;
                if self.newest()? > before {
                    self.acts.push(Act {
                        did,
                        thing,
                        steps: false,
                    });
                }
                Ok(given)
            }
            Err(error) => {
                if !self.db.is_autocommit() {
                    self.db.execute_batch("ROLLBACK TO act; RELEASE act")?;
                }
                Err(error)
            }
        }
    }

    // A full disk can end a turn while the caller goes on.
    fn still_open(&self) -> Result<()> {
        match self.db.is_autocommit() {
            true => Err(Error::Dropped),
            false => Ok(()),
        }
    }

    // What the turn was, for undo; None when it changed nothing.
    fn done(&self) -> Result<Option<Done>> {
        let asked: Vec<&Act> = self.acts.iter().filter(|act| !act.steps).collect();
        let acts = match asked.is_empty() {
            true => self.acts.iter().collect(),
            false => asked,
        };
        if self.stays {
            return Ok(acts.first().map(|act| Done::of(Did::Stays, act.thing)));
        }
        if let [act] = acts[..] {
            return Ok(Some(Done::of(act.did, act.thing)));
        }
        for act in &acts {
            if self.has(act.thing)? {
                return Ok(Some(Done::of(Did::Several, act.thing)));
            }
        }
        Ok(acts.first().map(|act| Done::of(Did::Several, act.thing)))
    }
}

impl Things {
    // A thing that isn't inside a set.
    fn whole_thing(&self, id: Id) -> Result<Thing> {
        if !self.has(id)? || self.whole(id)? != id {
            return Err(Error::Gone);
        }
        self.thing(id)
    }

    fn can_hold(&self, above: Option<Id>) -> Result<()> {
        let Some(id) = above else {
            return Ok(());
        };
        let thing = self.whole_thing(id)?;
        if !thing.is_named() {
            return Err(Error::HoldsNothing(self.text(id)?));
        }
        match self.would_hide(id, &key(&thing.value), None)? {
            true => Err(Error::There(thing.value)),
            false => Ok(()),
        }
    }

    fn can_say(&self, text: &str) -> Result<()> {
        match text.trim().is_empty() {
            true => Err(Error::Empty),
            false => Ok(()),
        }
    }

    // The top has one thing per name.
    fn free_at_top(&self, above: Option<Id>, name: &str) -> Result<()> {
        match above.is_none() && !self.named(None, &key(name))?.is_empty() {
            true => Err(Error::There(name.to_string())),
            false => Ok(()),
        }
    }

    fn hang(&mut self, id: Id, spot: Spot, at: SystemTime) -> Result<()> {
        self.add_link(spot.above, id, at)?;
        match spot.order {
            Order::Last => Ok(()),
            order => self.arrange(id, spot.above, order, at),
        }
    }
}

fn can_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(Error::Empty);
    }
    match name == "+" || detail(name).is_some() {
        true => Err(Error::NoName(name.to_string())),
        false => Ok(()),
    }
}

// Each name and value, when `tatl` could type them too.
fn checked(details: &[(String, Vec<String>)]) -> Result<Vec<(&str, &str)>> {
    let mut pairs = Vec::new();
    for (name, values) in details {
        if name == "date" || !is_detail_name(name) {
            return Err(Error::NoDetail(name.clone()));
        }
        if values.is_empty() || values.iter().any(|value| value.trim().is_empty()) {
            return Err(Error::NoValue(name.clone()));
        }
        pairs.extend(values.iter().map(|value| (name.as_str(), value.as_str())));
    }
    match pairs.is_empty() {
        true => Err(Error::Empty),
        false => Ok(pairs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{filled, named, owned, saved};
    use crate::{Is, Row};

    fn text(text: &str) -> Said {
        Said::Text(text.to_string())
    }

    fn details(pairs: &[(&str, &[&str])]) -> Said {
        Said::Details(
            pairs
                .iter()
                .map(|(name, values)| (name.to_string(), owned(values)))
                .collect(),
        )
    }

    fn last(above: Id) -> Spot {
        Spot {
            above: Some(above),
            order: Order::Last,
        }
    }

    fn says(things: &Things, id: Id) -> Said {
        match things.look(id).unwrap().unwrap().is {
            Is::Piece(said) => said,
            other => panic!("{other:?}"),
        }
    }

    // One change on its own, by now.
    fn one<T>(things: &mut Things, work: impl FnOnce(&mut Turn) -> Result<T>) -> Result<T> {
        things.change(SystemTime::now(), work)
    }

    #[test]
    fn what_is_added_is_kept_as_it_is_whatever_it_looks_like() {
        let mut things = filled(&[&["notes", "books", "x"]]);
        let notes = named(&things, "notes");
        let day: Date = "2026-12-25".parse().unwrap();
        let texts = [
            "x=5",
            "+",
            "date=2026-12-12",
            "@mon",
            "books",
            "books",
            "to",
            "# A title\n\n- [ ] one\n- two  ",
            "[[Gift ideas]]",
        ];

        for each in texts {
            one(&mut things, |turn| turn.add(last(notes), &text(each), None)).unwrap();
        }
        let set = details(&[("time", &["14:30"]), ("tag", &["a", "b = c"])]);
        let id = one(&mut things, |turn| turn.add(last(notes), &set, Some(day))).unwrap();

        let found = things.under(Some(notes), false).unwrap();
        let said: Vec<&Is> = found[1..=texts.len()]
            .iter()
            .map(|found| &found.is)
            .collect();
        let wanted: Vec<Is> = texts.map(|each| Is::Piece(text(each))).into();
        assert_eq!(said, wanted.iter().collect::<Vec<_>>());
        let added = found.last().unwrap();
        assert_eq!((added.id, added.date), (id, Some(day)));
        assert_eq!(added.is, Is::Piece(set));
        // The section is still what its name leads to.
        assert_eq!(
            things.get_under(&owned(&["notes", "books"])).unwrap(),
            ["x"]
        );
    }

    #[test]
    fn several_changes_are_one_undo() {
        let mut things = filled(&[&["notes", "gifts", "socks"], &["log", "see [[gifts]]"]]);
        let (gifts, link) = (named(&things, "gifts"), named(&things, "see-gifts"));
        let before = saved(&things);
        let now = SystemTime::now();

        things
            .change(now, |turn| {
                turn.rename(gifts, "presents")?;
                turn.say(link, &text("see [[presents]]"))?;
                let page = turn.section(&["notes", "ideas"])?;
                turn.add(last(page), &text("a boat"), None)?;
                assert_eq!(turn.under(Some(page), true)?.len(), 1);
                Ok::<_, Error>(())
            })
            .unwrap();
        let after = saved(&things);

        let undone = things.undo(now).unwrap().unwrap();
        assert_eq!(undone.did, Did::Several);
        assert_eq!(undone.thing.unwrap().value, "gifts");
        assert_eq!(saved(&things), before);
        let redone = things.redo(now).unwrap().unwrap();
        assert_eq!(redone.thing.unwrap().value, "presents");
        assert_eq!(saved(&things), after);
        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), before);
    }

    #[test]
    fn a_turn_of_one_change_is_undone_as_that_change() {
        let mut things = filled(&[&["log", "x"], &["log", "deep", "y"]]);
        let (log, x) = (named(&things, "log"), named(&things, "x"));
        let deep = named(&things, "deep");
        let mut undone = |work: &mut dyn FnMut(&mut Turn) -> Result<()>| {
            let before = saved(&things);
            one(&mut things, |turn| work(turn)).unwrap();
            let did = things.undo(SystemTime::now()).unwrap().unwrap().did;
            assert_eq!(saved(&things), before);
            did
        };

        assert_eq!(
            undone(&mut |turn| {
                // Making the steps on the way counts as part of it.
                let new = turn.section(&["a", "new", "place"])?;
                turn.add(last(new), &text("z"), None).map(drop)
            }),
            Did::Write
        );
        assert_eq!(
            undone(&mut |turn| turn.section(&["a", "b"]).map(drop)),
            Did::Write
        );
        assert_eq!(undone(&mut |turn| turn.say(x, &text("z"))), Did::Edit);
        assert_eq!(
            undone(&mut |turn| turn.rename(deep, "z").map(drop)),
            Did::Edit
        );
        assert_eq!(undone(&mut |turn| turn.delete(log)), Did::Delete);
        let first = Spot {
            above: Some(log),
            order: Order::First,
        };
        let mut to_front = |turn: &mut Turn| turn.place(deep, Some(log), first).map(drop);
        assert_eq!(undone(&mut to_front), Did::Move);
        // Made and gone again in the same turn.
        let mut in_between = |turn: &mut Turn| {
            let id = turn.add(last(log), &text("z"), None)?;
            turn.delete(id)
        };
        assert_eq!(undone(&mut in_between), Did::Several);
    }

    #[test]
    fn undo_stops_at_a_turn_that_stays() {
        let mut things = filled(&[&["log", "x"]]);
        let log = named(&things, "log");
        let now = SystemTime::now();
        one(&mut things, |turn| {
            turn.stays();
            turn.add(last(log), &text("y"), None)
        })
        .unwrap();
        let brought = saved(&things);

        assert!(things.undo(now).unwrap().is_none());
        assert!(things.redo(now).unwrap().is_none());
        things.write(&owned(&["log", "z"]), now).unwrap();
        let after = saved(&things);
        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), brought);
        assert!(things.undo(now).unwrap().is_none());
        things.redo(now).unwrap().unwrap();
        assert_eq!(saved(&things), after);
    }

    #[test]
    fn what_was_written_long_ago_keeps_its_time_and_comes_last() {
        let mut things = filled(&[&["log", "x"]]);
        let log = named(&things, "log");
        let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);

        let ids = one(&mut things, |turn| {
            turn.written(Some(then));
            let old = turn.add(last(log), &text("old"), None)?;
            let set = turn.add(last(log), &details(&[("reps", &["12", "8"])]), None)?;
            turn.written(None);
            Ok([old, set, turn.add(last(log), &text("new"), None)?])
        })
        .unwrap();
        let failed: Result<()> = one(&mut things, |turn| {
            turn.written(Some(then));
            Err(Error::Gone)
        });
        assert!(failed.is_err());
        things
            .write(&owned(&["log", "typed"]), SystemTime::now())
            .unwrap();

        assert_eq!([ids[0].datetime(), ids[1].datetime()], [then; 2]);
        assert!(ids[2].datetime() > then);
        assert!(named(&things, "typed").datetime() > then);
        let under = things.get_under(&owned(&["log"])).unwrap();
        assert_eq!(under, ["x", "old", "reps=12 reps=8", "new", "typed"]);
        assert_eq!(
            things
                .changes_since(0)
                .unwrap()
                .iter()
                .filter(|c| c.at <= then)
                .count(),
            0
        );
    }

    #[test]
    fn an_error_of_the_callers_own_saves_nothing() {
        #[derive(Debug, PartialEq)]
        enum Mine {
            Locked,
            Termina(String),
        }
        impl From<Error> for Mine {
            fn from(error: Error) -> Self {
                Mine::Termina(error.to_string())
            }
        }
        let mut things = filled(&[&["log", "x"]]);
        let log = named(&things, "log");
        let before = saved(&things);

        let locked: std::result::Result<(), Mine> = things.change(SystemTime::now(), |turn| {
            turn.add(last(log), &text("y"), None)?;
            Err(Mine::Locked)
        });
        let refused = things.change(SystemTime::now(), |turn| {
            turn.add(last(log), &text("y"), None)?;
            turn.add(last(log), &text("  "), None)?;
            Ok::<_, Mine>(())
        });

        assert_eq!(locked, Err(Mine::Locked));
        assert_eq!(refused, Err(Mine::Termina(Error::Empty.to_string())));
        assert_eq!(saved(&things), before);
        assert!(things.redo(SystemTime::now()).unwrap().is_none());
    }

    #[test]
    fn a_refused_step_leaves_nothing_of_itself_when_the_turn_goes_on() {
        let mut things = filled(&[&["log", "x"]]);
        let log = named(&things, "log");

        one(&mut things, |turn| {
            // The first of the steps is made before the second is refused.
            assert!(turn.section(&["new", "x=5"]).is_err());
            let ids = [Id::nil(), log];
            assert!(turn.place(ids[1], None, last(ids[0])).is_err());
            turn.add(last(log), &text("y"), None)
        })
        .unwrap();

        assert_eq!(things.get_under(&owned(&["log"])).unwrap(), ["x", "y"]);
        assert_eq!(things.under(None, false).unwrap().len(), 1);
    }

    #[test]
    fn a_piece_says_exactly_what_it_is_told() {
        let mut things = filled(&[&["gym", "reps=12", "weight=60", "tag=a", "tag=b"]]);
        let gym = named(&things, "gym");
        let id = things.under(Some(gym), false).unwrap()[0].id;

        for said in [
            details(&[("weight", &["60"]), ("reps", &["12"])]),
            details(&[("Reps", &["8"]), ("tag", &["c"]), ("weight", &["60"])]),
            details(&[("tag", &["c", "a", "b"])]),
            text("just a text"),
            details(&[("mood", &["calm"]), ("note", &["a = b, c"])]),
            text("mood"),
        ] {
            let before = saved(&things);
            one(&mut things, |turn| turn.say(id, &said)).unwrap();
            assert_eq!(says(&things, id), said);
            let changes = things.last_change().unwrap();
            one(&mut things, |turn| turn.say(id, &said)).unwrap();
            assert_eq!(
                things.last_change().unwrap(),
                changes,
                "said the same twice"
            );
            things.undo(SystemTime::now()).unwrap().unwrap();
            assert_eq!(saved(&things), before);
            things.redo(SystemTime::now()).unwrap().unwrap();
        }
        // What is left out leaves nothing behind.
        assert_eq!(things.ids("SELECT id FROM things", []).unwrap().len(), 2);
    }

    #[test]
    fn sections_are_linked_once_and_never_with_what_is_in_them() {
        let mut things = filled(&[
            &["anna", "tea"],
            &["ben", "work", "maps"],
            &["log", "reps=1"],
        ]);
        let [anna, ben, work, log] = ["anna", "ben", "work", "log"].map(|it| named(&things, it));
        let set = things.under(Some(log), false).unwrap()[0].id;
        let before = saved(&things);

        for (one_end, other) in [(anna, anna), (ben, work), (work, ben), (anna, set)] {
            assert!(one(&mut things, |turn| turn.link(one_end, other)).is_err());
        }
        assert_eq!(saved(&things), before);
        one(&mut things, |turn| turn.link(anna, ben)).unwrap();
        let linked = things.last_change().unwrap();
        one(&mut things, |turn| turn.link(ben, anna)).unwrap();
        assert_eq!(things.last_change().unwrap(), linked);
        assert_eq!(things.sections().unwrap()[0].linked, [ben]);

        let step = things.undo(SystemTime::now()).unwrap().unwrap();
        assert_eq!(step.did, Did::Link);
        assert_eq!(saved(&things), before);

        let twice = [text("same"), text("Same")]
            .map(|said| one(&mut things, |turn| turn.add(last(log), &said, None)).unwrap());
        let linked = one(&mut things, |turn| turn.link(twice[0], twice[1]));
        assert!(matches!(linked, Err(Error::There(_))));
    }

    #[test]
    fn a_day_is_set_and_taken_away() {
        let mut things = filled(&[&["log", "x"], &["log", "deep", "y"]]);
        let (x, deep) = (named(&things, "x"), named(&things, "deep"));
        let day: Option<Date> = Some("2026-12-25".parse().unwrap());

        one(&mut things, |turn| turn.set_date(x, day)).unwrap();
        assert_eq!(things.look(x).unwrap().unwrap().date, day);
        one(&mut things, |turn| turn.set_date(x, None)).unwrap();
        assert_eq!(things.look(x).unwrap().unwrap().date, None);
        let section = one(&mut things, |turn| turn.set_date(deep, day));
        assert!(matches!(section, Err(Error::DateSection(_))));
    }

    #[test]
    fn a_thing_goes_from_everywhere_or_from_one_place() {
        let start = || filled(&[&["a", "+", "b", "shared", "+", "c", "x"], &["b", "own"]]);
        let mut things = start();
        let (a, b, x) = (
            named(&things, "a"),
            named(&things, "b"),
            named(&things, "x"),
        );
        assert_eq!(things.places(x).unwrap().len(), 3);

        one(&mut things, |turn| turn.take_out(x, Some(a))).unwrap();
        assert_eq!(things.places(x).unwrap(), [vec!["b", "shared"], vec!["c"]]);
        one(&mut things, |turn| turn.delete(b)).unwrap();
        assert_eq!(things.places(x).unwrap(), [vec!["c"]]);
        assert!(things.search("own").unwrap().is_empty());
        one(&mut things, |turn| turn.delete(x)).unwrap();

        assert_eq!(things.look(x).unwrap(), None);
        assert!(matches!(things.places(x), Err(Error::Gone)));
        let again = one(&mut things, |turn| turn.delete(x));
        assert!(matches!(again, Err(Error::Gone)));
    }

    #[test]
    fn sections_that_become_one_give_the_id_that_stays() {
        let mut things = filled(&[
            &["a", "color", "x"],
            &["a", "shade", "y"],
            &["b", "color", "z"],
        ]);
        let (a, shade) = (named(&things, "a"), named(&things, "shade"));
        let color = things.section_id(&["a", "color"]).unwrap().unwrap();
        let other = things.section_id(&["b", "color"]).unwrap().unwrap();
        let b = things.section_id(&["b"]).unwrap();

        let now = one(&mut things, |turn| turn.rename(shade, "Color")).unwrap();
        assert_eq!(now, color);
        let now = one(&mut things, |turn| turn.place(other, b, last(a))).unwrap();
        assert_eq!(now, color);

        assert_eq!(things.under(Some(color), false).unwrap().len(), 3);
        assert_eq!(things.look(other).unwrap(), None);
    }

    #[test]
    fn a_page_has_a_name_before_it_has_a_word() {
        let mut things = Things::in_memory().unwrap();
        let page = one(&mut things, |turn| {
            let notes = turn.section(&["notes"])?;
            turn.new_section(last(notes), "Trip to Rome")
        })
        .unwrap();

        let path = owned(&["notes", "trip-to-rome"]);
        assert_eq!(things.under(Some(page), true).unwrap(), []);
        assert!(things.get_under(&path).unwrap().is_empty());
        assert_eq!(
            things.view(&path).unwrap()[0].path,
            ["notes", "Trip to Rome"]
        );
        let mut words = path;
        words.push("pantheon".to_string());
        things.write(&words, SystemTime::now()).unwrap();
        assert_eq!(things.under(Some(page), true).unwrap().len(), 1);

        let notes = things.section_id(&["notes"]).unwrap().unwrap();
        let twice = one(&mut things, |turn| {
            turn.new_section(last(notes), "trip to rome")
        });
        assert!(matches!(twice, Err(Error::There(_))));
    }

    #[test]
    fn what_no_path_could_name_is_refused() {
        let mut things = filled(&[&["log", "deep", "x"], &["log", "reps=12"], &["alone"]]);
        let (log, deep) = (named(&things, "log"), named(&things, "deep"));
        let set = things.under(Some(log), false).unwrap()[1].id;
        let rows: Vec<Row> = things
            .data(&owned(&["log", "reps"]), false, |_| Date::default())
            .unwrap();
        let inside = rows[0].thing;
        let top = Spot {
            above: None,
            order: Order::Last,
        };
        let before = saved(&things);

        type Is = fn(&Error) -> bool;
        type Try<'a> = &'a dyn Fn(&mut Turn) -> Result<()>;
        let tries: [(Try, Is); 15] = [
            (&|turn| turn.add(top, &text("Log"), None).map(drop), |e| {
                matches!(e, Error::There(_))
            }),
            (&|turn| turn.new_section(top, "alone").map(drop), |e| {
                matches!(e, Error::There(_))
            }),
            (
                &|turn| turn.add(last(set), &text("y"), None).map(drop),
                |e| matches!(e, Error::HoldsNothing(_)),
            ),
            (
                &|turn| turn.add(last(inside), &text("y"), None).map(drop),
                |e| matches!(e, Error::Gone),
            ),
            (&|turn| turn.say(inside, &text("y")), |e| {
                matches!(e, Error::Gone)
            }),
            (&|turn| turn.say(deep, &text("y")), |e| {
                matches!(e, Error::Section(_))
            }),
            (&|turn| turn.say(set, &Said::Details(Vec::new())), |e| {
                matches!(e, Error::Empty)
            }),
            (&|turn| turn.say(set, &details(&[("a b", &["1"])])), |e| {
                matches!(e, Error::NoDetail(_))
            }),
            (&|turn| turn.say(set, &details(&[("date", &["1"])])), |e| {
                matches!(e, Error::NoDetail(_))
            }),
            (&|turn| turn.say(set, &details(&[("a", &[])])), |e| {
                matches!(e, Error::NoValue(_))
            }),
            (
                &|turn| turn.say(set, &details(&[("a", &["1", " "])])),
                |e| matches!(e, Error::NoValue(_)),
            ),
            (&|turn| turn.rename(set, "y").map(drop), |e| {
                matches!(e, Error::Piece(_))
            }),
            (&|turn| turn.rename(deep, "x=5").map(drop), |e| {
                matches!(e, Error::NoName(_))
            }),
            (&|turn| turn.section(&[""; 0]).map(drop), |e| {
                matches!(e, Error::Empty)
            }),
            (&|turn| turn.place(log, None, last(deep)).map(drop), |e| {
                matches!(e, Error::Inside(_))
            }),
        ];
        for (index, (work, right)) in tries.into_iter().enumerate() {
            let error = one(&mut things, |turn| work(turn)).unwrap_err();
            assert!(right(&error), "{index}: {error}");
        }

        assert_eq!(saved(&things), before);
    }
}
