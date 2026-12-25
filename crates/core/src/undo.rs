// A row for each turn that changed something, taking the last one back, and
// doing it again.

use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};

use crate::db::id;
use crate::{Change, Did, Error, Id, Result, Shown, Things, Version, What};

/// What a turn did, and to what.
pub(crate) struct Done {
    did: Did,
    thing: Id,
    /// The turn an undo or a redo took back.
    undoes: Option<i64>,
}

impl Done {
    pub(crate) fn of(did: Did, thing: Id) -> Self {
        Self {
            did,
            thing,
            undoes: None,
        }
    }
}

/// The command that was taken back, or done again.
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    pub did: Did,
    /// As it is now; as it was, when the step takes it away. Of several changes,
    /// the first thing; None when it was only there in between.
    pub thing: Option<Shown>,
    /// It became one with another section, so it is gone too.
    pub joined: bool,
}

// A row of `turns`.
#[derive(Clone, Copy)]
struct Turn {
    number: i64,
    did: Did,
    thing: Id,
    undoes: Option<i64>,
}

impl Things {
    // A turn that changed nothing has no row.
    pub(crate) fn keep(&self, done: &Done) -> Result<()> {
        if self.newest()? < self.turn {
            return Ok(());
        }
        self.db
            .prepare_cached(
                "INSERT INTO turns (number, did, thing, undoes) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![
                self.turn,
                done.did as i64,
                done.thing.to_bytes(),
                done.undoes
            ])?;
        Ok(())
    }

    /// Takes back the newest command not yet taken back; None when there is none.
    pub fn undo(&mut self, at: SystemTime) -> Result<Option<Step>> {
        self.take_step(|things| {
            let command = things.to_undo()?;
            things.take_back(command.number, Did::Undo, command, at)
        })
    }

    /// Does again what the last undo took back; None when a command came since,
    /// or all that was undone is done again.
    pub fn redo(&mut self, at: SystemTime) -> Result<Option<Step>> {
        self.take_step(|things| {
            let (undo, command) = things.to_redo()?;
            things.take_back(undo, Did::Redo, command, at)
        })
    }

    fn take_step(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<(Step, Done)>,
    ) -> Result<Option<Step>> {
        match self.save(work) {
            Err(Error::NothingToUndo | Error::NothingToRedo) => Ok(None),
            step => step.map(Some),
        }
    }

    // Reverses a turn: for an undo the command's own, for a redo the undo's.
    fn take_back(
        &mut self,
        turn: i64,
        did: Did,
        command: Turn,
        at: SystemTime,
    ) -> Result<(Step, Done)> {
        let thing = command.thing;
        // Looked at first, since the thing may be gone afterwards.
        let was = match (did, command.did) {
            (Did::Undo, Did::Write) | (Did::Redo, Did::Delete | Did::Move | Did::Edit) => {
                Some(self.as_shown(thing)?)
            }
            (_, Did::Several) => self.shown_if_there(thing)?,
            _ => None,
        };
        for change in self.turn_backwards(turn)? {
            self.reverse(change, at)?;
        }
        // Only a move or an edit that joins takes its thing away.
        let joined = matches!(command.did, Did::Move | Did::Edit) && self.above(thing)?.is_empty();
        let taken = joined || matches!(command.did, Did::Write | Did::Delete);
        let shown = match was {
            Some(was) if taken => Some(was),
            was => self.shown_if_there(thing)?.or(was),
        };
        let done = Done {
            did,
            thing,
            undoes: Some(turn),
        };
        let step = Step {
            did: command.did,
            thing: shown,
            joined,
        };
        Ok((step, done))
    }

    fn shown_if_there(&self, id: Id) -> Result<Option<Shown>> {
        match self.has(id)? {
            true => Ok(Some(self.as_shown(id)?)),
            false => Ok(None),
        }
    }

    // The newest command still done. An undo stands for itself and the turn it
    // took back; a redo for the command it did again.
    fn to_undo(&self) -> Result<Turn> {
        let mut before = i64::MAX;
        loop {
            let turn = self.turn_before(before)?.ok_or(Error::NothingToUndo)?;
            match (turn.did, turn.undoes) {
                (Did::Stays, _) => return Err(Error::NothingToUndo),
                (_, None) => return Ok(turn),
                (Did::Redo, Some(undo)) => {
                    let command = self.turn(undo)?.undoes.ok_or(Error::NothingToUndo)?;
                    return self.turn(command);
                }
                (_, Some(undone)) => before = undone,
            }
        }
    }

    // The newest undo not yet done again, with the command it took back. Any
    // command since ends it.
    fn to_redo(&self) -> Result<(i64, Turn)> {
        let mut before = i64::MAX;
        loop {
            let turn = self.turn_before(before)?.ok_or(Error::NothingToRedo)?;
            match (turn.did, turn.undoes) {
                (Did::Undo, Some(command)) => return Ok((turn.number, self.turn(command)?)),
                (Did::Redo, Some(undo)) => before = undo,
                _ => return Err(Error::NothingToRedo),
            }
        }
    }

    // A turn named by another row, so it is there.
    fn turn(&self, number: i64) -> Result<Turn> {
        self.turn_before(number + 1)?.ok_or(Error::NothingToUndo)
    }

    fn turn_before(&self, number: i64) -> Result<Option<Turn>> {
        let mut statement = self.db.prepare_cached(
            "SELECT number, did, thing, undoes FROM turns
             WHERE number < ?1 ORDER BY number DESC LIMIT 1",
        )?;
        let turn = statement
            .query_row([number], |row| {
                let did = match row.get::<_, i64>(1)? {
                    0 => Did::Write,
                    1 => Did::Delete,
                    2 => Did::Move,
                    3 => Did::Edit,
                    4 => Did::Undo,
                    5 => Did::Link,
                    6 => Did::Unlink,
                    7 => Did::Redo,
                    8 => Did::Several,
                    _ => Did::Stays,
                };
                Ok(Turn {
                    number: row.get(0)?,
                    did,
                    thing: id(row, 2)?,
                    undoes: row.get(3)?,
                })
            })
            .optional()?;
        Ok(turn)
    }

    fn reverse(&mut self, change: Change, at: SystemTime) -> Result<()> {
        match (change.what, change.version) {
            (What::Made, Version::Thing(thing)) => self.remove_thing(thing.id, at),
            (What::Made, Version::Link(link)) => self.remove_link(link, at),
            (What::Made, Version::Tie(tie)) => self.remove_tie(tie, at),
            (What::Deleted, Version::Thing(thing)) => self.put_thing(thing, at),
            (What::Deleted, Version::Link(link)) => self.put_link(link, at),
            (What::Deleted, Version::Tie(tie)) => self.put_tie(tie, at),
            (What::Changed, version) => match self.version_before(version.id(), change.number)? {
                Version::Thing(thing) => self.change_thing(thing, at),
                Version::Link(link) => self.change_link(link, at),
                Version::Tie(tie) => self.change_tie(tie, at),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use crate::testing::{filled, named, owned, saved};
    use crate::{Did, Edited, Things};

    use crate::ids::short_id;

    fn id_of(things: &Things, name: &str) -> String {
        short_id(named(things, name))
    }

    // `rust` hangs in jobs and in learning, and jobs is linked to programming.
    fn garden() -> Things {
        let mut things = filled(&[&["jobs", "rust"]]);
        let rust = id_of(&things, "rust");
        for words in [
            &["learning", "+", "jobs", &rust][..],
            &["jobs", "rust", "apply"],
            &["jobs", "rust", "tools", "cargo"],
            &["programming", "rust", "book"],
            &["programming", "rust", "tools", "clippy"],
            &["jobs", "+", "programming"],
            &["bank", "shop=corner", "tag=a", "tag=b"],
        ] {
            things.write(&owned(words), SystemTime::now()).unwrap();
        }
        things
    }

    // Runs a command, takes it back, does it again and takes it back once more,
    // finding every row as it was each time.
    fn takes_back(did: Did, command: impl FnOnce(&mut Things, SystemTime)) {
        let mut things = garden();
        let before = saved(&things);
        let now = SystemTime::now();

        command(&mut things, now);
        let after = saved(&things);
        assert_ne!(after, before);
        let undone = things.undo(now).unwrap().unwrap();

        assert_eq!(undone.did, did);
        assert_eq!(saved(&things), before);

        let redone = things.redo(now).unwrap().unwrap();

        assert_eq!(redone.did, did);
        assert_eq!(saved(&things), after);
        assert_eq!(things.undo(now).unwrap().unwrap().did, did);
        assert_eq!(saved(&things), before);
    }

    fn write(words: &'static [&str]) {
        takes_back(Did::Write, |things, now| {
            things.write(&owned(words), now).unwrap();
        });
    }

    fn edit(words: &'static [&str]) {
        takes_back(Did::Edit, |things, now| {
            things.edit(&owned(words), now).unwrap();
        });
    }

    fn move_to(words: &'static [&str]) {
        takes_back(Did::Move, |things, now| {
            things.move_thing(&owned(words), now).unwrap();
        });
    }

    fn set_id(things: &Things) -> String {
        let bank = named(things, "bank");
        short_id(things.below(Some(bank)).unwrap()[0])
    }

    #[test]
    fn a_write_is_taken_back() {
        write(&["new", "steps", "value"]);
        write(&["jobs", "one more"]);
        write(&["one", "+", "jobs", "two", "value"]);
        write(&["bank", "shop=market", "amount=40"]);
        // A piece hung by its id.
        takes_back(Did::Write, |things, now| {
            let words = owned(&["kitchen", "+", "jobs", "rust", &id_of(things, "apply")]);
            things.write(&words, now).unwrap();
        });
    }

    #[test]
    fn a_link_and_an_unlink_are_taken_back() {
        takes_back(Did::Link, |things, now| {
            let words = owned(&["learning", "+", "bank"]);
            things.write(&words, now).unwrap();
        });
        takes_back(Did::Unlink, |things, now| {
            let words = owned(&["jobs", "+", "programming"]);
            things.delete(&words, false, now).unwrap();
        });
    }

    #[test]
    fn a_delete_is_taken_back() {
        takes_back(Did::Delete, |things, now| {
            let words = owned(&["jobs", "rust", &id_of(things, "apply")]);
            things.delete(&words, false, now).unwrap();
        });
        takes_back(Did::Delete, |things, now| {
            let words = owned(&["bank", &set_id(things)]);
            things.delete(&words, false, now).unwrap();
        });
        // `rust` hangs in learning too, so it is kept.
        takes_back(Did::Delete, |things, now| {
            things.delete(&owned(&["jobs"]), true, now).unwrap();
        });
        takes_back(Did::Delete, |things, now| {
            let words = owned(&["programming", "rust"]);
            things.delete(&words, true, now).unwrap();
        });
    }

    #[test]
    fn a_move_is_taken_back() {
        move_to(&["jobs", "rust", "to", "new", "place"]);
        move_to(&["jobs", "rust", "to", "programming"]);
        move_to(&["jobs", "rust", "tools", "to", "top"]);
    }

    #[test]
    fn an_edit_is_taken_back() {
        takes_back(Did::Edit, |things, now| {
            let words = owned(&["jobs", "rust", &id_of(things, "apply"), "ask around"]);
            things.edit(&words, now).unwrap();
        });
        for details in [
            &["shop=market"][..],
            &["tag=c"],
            &["tag=c", "tag=d", "tag=e", "amount=40"],
        ] {
            takes_back(Did::Edit, |things, now| {
                let mut words = owned(&["bank", &set_id(things)]);
                words.extend(owned(details));
                things.edit(&words, now).unwrap();
            });
        }
        edit(&["jobs", "rust", "Ferris wheel"]);
        edit(&["jobs", "rust", "Rust"]);
        // Joins with `programming`, and all the way down.
        edit(&["jobs", "programming"]);
        edit(&["jobs", "rust", "tools", "apply things"]);
    }

    #[test]
    fn dates_are_taken_back() {
        write(&["jobs", "one more", "date=2026-12-12"]);
        write(&["bank", "shop=market", "date=2026-12-12"]);
        for words in [&["date=2026-12-12"][..], &["ask around", "date=2026-12-12"]] {
            takes_back(Did::Edit, |things, now| {
                let mut edit = owned(&["jobs", "rust", &id_of(things, "apply")]);
                edit.extend(owned(words));
                things.edit(&edit, now).unwrap();
            });
        }

        let mut things = filled(&[&["log", "x", "date=2026-12-12"]]);
        let now = SystemTime::now();
        let dated = saved(&things);
        let id = id_of(&things, "x");
        let words = owned(&["log", &id, "date=2026-12-13"]);
        things.edit(&words, now).unwrap();
        let moved = saved(&things);
        things.delete(&owned(&["log", &id]), false, now).unwrap();

        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), moved);
        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), dated);
        things.redo(now).unwrap().unwrap();
        assert_eq!(saved(&things), moved);
    }

    #[test]
    fn a_rename_that_joins_is_taken_back() {
        let mut things = filled(&[
            &["a", "color", "x"],
            &["b", "+", "a", "color"],
            &["a", "colors", "y"],
            &["b", "colors", "z"],
        ]);
        let before = saved(&things);
        let now = SystemTime::now();

        let words = owned(&["a", "color", "colors"]);
        let edited = things.edit(&words, now).unwrap();
        assert!(matches!(
            edited,
            Edited::Changed {
                joined: Some(_),
                ..
            }
        ));
        let after = saved(&things);
        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), before);
        things.redo(now).unwrap().unwrap();
        assert_eq!(saved(&things), after);
        things.undo(now).unwrap().unwrap();

        assert_eq!(saved(&things), before);
    }

    #[test]
    fn redo_goes_as_far_as_was_undone_until_a_command_comes() {
        let mut things = Things::in_memory().unwrap();
        let now = SystemTime::now();
        let mut states = vec![saved(&things)];
        for words in [["log", "one"], ["log", "two"], ["log", "three"]] {
            things.write(&owned(&words), now).unwrap();
            states.push(saved(&things));
        }
        let back = |things: &mut Things, to: usize| {
            things.undo(now).unwrap().unwrap();
            assert_eq!(saved(things), states[to]);
        };
        let again = |things: &mut Things, to: usize| {
            things.redo(now).unwrap().unwrap();
            assert_eq!(saved(things), states[to]);
        };
        let nothing = |things: &mut Things| {
            let changes = things.last_change().unwrap();
            assert!(things.redo(now).unwrap().is_none());
            assert_eq!(things.last_change().unwrap(), changes);
        };

        nothing(&mut things);
        back(&mut things, 2);
        back(&mut things, 1);
        back(&mut things, 0);
        again(&mut things, 1);
        again(&mut things, 2);
        again(&mut things, 3);
        nothing(&mut things);

        back(&mut things, 2);
        back(&mut things, 1);
        again(&mut things, 2);
        back(&mut things, 1);
        again(&mut things, 2);
        again(&mut things, 3);
        nothing(&mut things);

        // Undo steps back past redos too.
        back(&mut things, 2);
        back(&mut things, 1);
        back(&mut things, 0);
        again(&mut things, 1);
        again(&mut things, 2);
        back(&mut things, 1);

        things.write(&owned(&["log", "four"]), now).unwrap();
        nothing(&mut things);
        back(&mut things, 1);
        back(&mut things, 0);
    }

    #[test]
    fn what_changes_nothing_does_not_end_redo() {
        let mut things = filled(&[&["log", "one", "x"], &["log", "two"]]);
        let now = SystemTime::now();
        let after = saved(&things);
        things.undo(now).unwrap().unwrap();

        things.write(&owned(&["log", "one"]), now).unwrap();
        things.edit(&owned(&["log", "one", "one"]), now).unwrap();
        assert!(things.delete(&owned(&["log"]), false, now).is_err());
        things.redo(now).unwrap().unwrap();

        assert_eq!(saved(&things), after);
    }

    #[test]
    fn undo_steps_back_past_what_was_already_undone() {
        let mut things = Things::in_memory().unwrap();
        let now = SystemTime::now();
        let mut states = vec![saved(&things)];
        for words in [["log", "one"], ["log", "two"], ["log", "three"]] {
            things.write(&owned(&words), now).unwrap();
            states.push(saved(&things));
        }
        let back = |things: &mut Things, to: usize| {
            things.undo(now).unwrap().unwrap();
            assert_eq!(saved(things), states[to]);
        };

        back(&mut things, 2);
        back(&mut things, 1);
        things.write(&owned(&["log", "four"]), now).unwrap();
        back(&mut things, 1);
        back(&mut things, 0);

        let changes = things.last_change().unwrap();
        assert!(things.undo(now).unwrap().is_none());
        assert_eq!(things.last_change().unwrap(), changes);
    }

    #[test]
    fn what_changes_nothing_is_not_a_step_back() {
        let mut things = filled(&[&["log", "one", "x"]]);
        let now = SystemTime::now();

        things.write(&owned(&["log", "one"]), now).unwrap();
        things.edit(&owned(&["log", "one", "one"]), now).unwrap();
        assert!(things.delete(&owned(&["log"]), false, now).is_err());
        things.undo(now).unwrap().unwrap();

        assert!(saved(&things).is_empty());
    }

    #[test]
    fn a_renamed_section_is_found_by_its_new_name_only() {
        let mut things = filled(&[&["anna", "color", "blue"]]);

        let words = owned(&["anna", "color", "shade"]);
        things.edit(&words, SystemTime::now()).unwrap();

        assert_eq!(things.get_under(&owned(&["shade"])).unwrap(), ["blue"]);
        assert!(things.get_under(&owned(&["color"])).is_err());
        assert_eq!(things.search("shade").unwrap().len(), 1);
        assert!(things.search("color").unwrap().is_empty());
    }
}
