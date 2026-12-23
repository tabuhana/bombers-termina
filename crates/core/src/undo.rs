// A row for each turn that changed something, and taking the last one back.

use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};

use crate::db::id;
use crate::{Change, Did, Error, Id, Result, Shown, Things, Version, What};

/// What a turn did, and to what.
pub(crate) struct Done {
    did: Did,
    thing: Id,
    /// The turn an undo took back.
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

#[derive(Debug, PartialEq, Eq)]
pub struct Undone {
    pub did: Did,
    /// As it is now; an undone write's as it was.
    pub thing: Shown,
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
    pub fn undo(&mut self, at: SystemTime) -> Result<Option<Undone>> {
        match self.save(|things| things.undo_in_turn(at)) {
            Err(Error::NothingToUndo) => Ok(None),
            undone => undone.map(Some),
        }
    }

    fn undo_in_turn(&mut self, at: SystemTime) -> Result<(Undone, Done)> {
        let (turn, did, thing) = self.to_undo()?;
        // What a write made is gone afterwards.
        let was = match did {
            Did::Write => Some(self.as_shown(thing)?),
            _ => None,
        };
        for change in self.turn_backwards(turn)? {
            self.reverse(change, at)?;
        }
        let shown = match was {
            Some(was) => was,
            None => self.as_shown(thing)?,
        };
        let done = Done {
            did: Did::Undo,
            thing,
            undoes: Some(turn),
        };
        Ok((Undone { did, thing: shown }, done))
    }

    // The newest turn; an undo stands for itself and the turn it took back.
    fn to_undo(&self) -> Result<(i64, Did, Id)> {
        let mut statement = self.db.prepare_cached(
            "SELECT number, did, thing, undoes FROM turns
             WHERE number < ?1 ORDER BY number DESC LIMIT 1",
        )?;
        let mut before = i64::MAX;
        loop {
            let turn = statement
                .query_row([before], |row| {
                    let did = match row.get::<_, i64>(1)? {
                        0 => Did::Write,
                        1 => Did::Delete,
                        2 => Did::Move,
                        3 => Did::Edit,
                        4 => Did::Undo,
                        5 => Did::Link,
                        _ => Did::Unlink,
                    };
                    let undoes: Option<i64> = row.get(3)?;
                    Ok((row.get(0)?, did, id(row, 2)?, undoes))
                })
                .optional()?;
            match turn {
                None => return Err(Error::NothingToUndo),
                Some((_, _, _, Some(undone))) => before = undone,
                Some((number, did, thing, None)) => return Ok((number, did, thing)),
            }
        }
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

    // Runs a command, takes it back, and finds every row as it was.
    fn takes_back(did: Did, command: impl FnOnce(&mut Things, SystemTime)) {
        let mut things = garden();
        let before = saved(&things);
        let now = SystemTime::now();

        command(&mut things, now);
        assert_ne!(saved(&things), before);
        let undone = things.undo(now).unwrap().unwrap();

        assert_eq!(undone.did, did);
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
        things.undo(now).unwrap().unwrap();

        assert_eq!(saved(&things), before);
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
