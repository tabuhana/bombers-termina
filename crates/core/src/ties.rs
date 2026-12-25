// Ties, the links between sections: reading them, making one and taking it away.

use std::collections::HashSet;
use std::time::SystemTime;

use rusqlite::{Params, Row};

use crate::db::id;
use crate::delete::Target;
use crate::path::called;
use crate::undo::Done;
use crate::{Deleted, Did, Error, Id, Result, Things, Tie, Written, listed};

impl Tie {
    pub(crate) fn new(id: Id, a: Id, b: Id) -> Self {
        Self {
            id,
            one: a.min(b),
            other: a.max(b),
        }
    }

    // The end that is not `from`.
    pub(crate) fn across(&self, from: Id) -> Id {
        if self.one == from {
            self.other
        } else {
            self.one
        }
    }
}

impl Things {
    // A thing's ties, oldest first.
    pub(crate) fn ties_of(&self, end: Id) -> Result<Vec<Tie>> {
        self.ties(
            "SELECT id, one, other FROM ties WHERE one = ?1
             UNION ALL SELECT id, one, other FROM ties WHERE other = ?1
             ORDER BY id",
            [end.to_bytes()],
        )
    }

    pub(crate) fn tie_between(&self, a: Id, b: Id) -> Result<Option<Tie>> {
        let ties = self.ties(
            "SELECT id, one, other FROM ties WHERE one = ?1 AND other = ?2",
            [a.min(b).to_bytes(), a.max(b).to_bytes()],
        )?;
        Ok(ties.into_iter().next())
    }

    fn ties(&self, sql: &str, params: impl Params) -> Result<Vec<Tie>> {
        let mut statement = self.db.prepare_cached(sql)?;
        let ties = statement
            .query_map(params, tie)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ties)
    }

    // Links every two of the sections. Gives the last one, which undo goes by.
    pub(crate) fn link(
        &mut self,
        ends: Vec<(Id, Vec<String>)>,
        new: Vec<(Id, String)>,
        at: SystemTime,
    ) -> Result<(Written, Id)> {
        let mut missing = Vec::new();
        for (index, &(end, _)) in ends.iter().enumerate() {
            for &(earlier, _) in &ends[..index] {
                if end == earlier {
                    return Err(Error::Itself(self.value(end)?));
                }
                for (inner, outer) in [(end, earlier), (earlier, end)] {
                    if self.is_inside(inner, outer)? {
                        return Err(Error::AlreadyIn {
                            name: self.value(inner)?,
                            place: self.value(outer)?,
                        });
                    }
                }
                if self.tie_between(earlier, end)?.is_none() {
                    missing.push((earlier, end));
                }
            }
        }
        let last = ends[ends.len() - 1].0;
        let linked = !missing.is_empty();
        for (one, other) in missing {
            self.add_tie(one, other, at)?;
        }
        let paths = ends.into_iter().map(|(_, path)| path).collect();
        let written = match linked {
            true => Written::Linked {
                paths,
                new: new.into_iter().map(|(_, name)| name).collect(),
            },
            false => Written::AlreadyLinked(paths),
        };
        Ok((written, last))
    }

    // Takes away the ties between the sections that paths with `+` between name.
    pub(crate) fn unlink(&mut self, words: &[String], at: SystemTime) -> Result<(Deleted, Done)> {
        let mut ends = Vec::new();
        let mut paths = Vec::new();
        for group in words.split(|word| word == "+") {
            if group.is_empty() {
                return Err(Error::Plus);
            }
            let Target { link, mut place } = self.target(group, true)?;
            place.push(self.value(link.below)?);
            ends.push(link.below);
            paths.push(place);
        }
        let mut ties = Vec::new();
        for (index, &end) in ends.iter().enumerate() {
            for &earlier in &ends[..index] {
                if let Some(tie) = self.tie_between(earlier, end)?
                    && !ties.contains(&tie)
                {
                    ties.push(tie);
                }
            }
        }
        let shared = self.shared_pieces(&ends)?;
        if ties.is_empty() {
            let names: Vec<String> = paths.iter().map(|path| called(path)).collect();
            let names = listed(&names);
            return Err(match shared {
                0 => Error::NotLinked(names),
                pieces => Error::SharedOnly { names, pieces },
            });
        }
        for tie in ties {
            self.remove_tie(tie, at)?;
        }
        let done = Done::of(Did::Unlink, ends[ends.len() - 1]);
        Ok((Deleted::Unlinked { paths, shared }, done))
    }

    // Whether a thing is anywhere under another, found by climbing.
    pub(crate) fn is_inside(&self, inner: Id, outer: Id) -> Result<bool> {
        let mut open = vec![inner];
        let mut seen = HashSet::new();
        while let Some(id) = open.pop() {
            for above in self.above(id)?.into_iter().flatten() {
                if above == outer {
                    return Ok(true);
                }
                if seen.insert(above) {
                    open.push(above);
                }
            }
        }
        Ok(false)
    }

    // How many pieces hang in two or more of the places.
    fn shared_pieces(&self, places: &[Id]) -> Result<usize> {
        let mut shared = HashSet::new();
        for &place in places {
            for id in self.below(Some(place))? {
                let mut others = self.above(id)?.into_iter().flatten();
                if others.any(|other| other != place && places.contains(&other))
                    && self.is_piece(id)?
                {
                    shared.insert(id);
                }
            }
        }
        Ok(shared.len())
    }
}

fn tie(row: &Row) -> rusqlite::Result<Tie> {
    Ok(Tie {
        id: id(row, 0)?,
        one: id(row, 1)?,
        other: id(row, 2)?,
    })
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use crate::ids::short_id;
    use crate::testing::{filled, named, owned, saved};
    use crate::{Did, Things};

    // Two sections called rust, linked to each other and both to garden; one of
    // them to kitchen too.
    fn topics() -> Things {
        filled(&[
            &["jobs", "rust", "apply"],
            &["programming", "rust", "book"],
            &["garden", "roses"],
            &["kitchen", "pan"],
            &["jobs", "rust", "+", "programming", "rust"],
            &["jobs", "rust", "+", "garden"],
            &["programming", "rust", "+", "garden"],
            &["kitchen", "+", "jobs", "rust"],
        ])
    }

    fn ties(things: &Things) -> usize {
        things.ids("SELECT id FROM ties", []).unwrap().len()
    }

    // No tie points at something gone or at itself, or is there twice.
    fn sound(things: &Things) {
        let wrong = things
            .ids(
                "SELECT id FROM ties WHERE one >= other
                     OR one NOT IN (SELECT id FROM things)
                     OR other NOT IN (SELECT id FROM things)
                 UNION ALL
                 SELECT min(id) FROM ties GROUP BY min(one, other), max(one, other)
                     HAVING count(*) > 1",
                [],
            )
            .unwrap();
        assert!(wrong.is_empty());
    }

    // Runs a command, counts the ties, takes it back, and finds every row as it was.
    fn takes_back(did: Did, left: usize, command: impl FnOnce(&mut Things, SystemTime)) {
        let mut things = topics();
        assert_eq!(ties(&things), 4);
        let before = saved(&things);
        let now = SystemTime::now();

        command(&mut things, now);
        assert_eq!(ties(&things), left);
        sound(&things);
        assert_eq!(things.undo(now).unwrap().unwrap().did, did);

        assert_eq!(saved(&things), before);
        sound(&things);
    }

    fn link(left: usize, words: &[&str]) {
        takes_back(Did::Link, left, |things, now| {
            things.write(&owned(words), now).unwrap();
        });
    }

    #[test]
    fn a_link_is_taken_back() {
        link(5, &["kitchen", "+", "garden"]);
        link(5, &["cellar", "+", "garden"]);
        link(7, &["cellar", "+", "attic", "+", "garden"]);
    }

    #[test]
    fn taking_a_link_away_is_taken_back() {
        takes_back(Did::Unlink, 3, |things, now| {
            let words = owned(&["jobs", "rust", "+", "garden"]);
            things.delete(&words, false, now).unwrap();
        });
    }

    #[test]
    fn a_deleted_section_takes_its_ties_and_gets_them_back() {
        takes_back(Did::Delete, 1, |things, now| {
            let words = owned(&["jobs", "rust"]);
            things.delete(&words, true, now).unwrap();
        });
    }

    #[test]
    fn a_move_that_joins_keeps_each_tie_once_and_is_taken_back() {
        takes_back(Did::Move, 2, |things, now| {
            let words = owned(&["jobs", "rust", "to", "programming"]);
            things.move_thing(&words, now).unwrap();
        });
    }

    #[test]
    fn a_rename_that_joins_keeps_each_tie_once_and_is_taken_back() {
        takes_back(Did::Edit, 2, |things, now| {
            let words = owned(&["jobs", "programming"]);
            things.edit(&words, now).unwrap();
        });
    }

    #[test]
    fn a_piece_hung_by_its_id_is_taken_back() {
        takes_back(Did::Write, 4, |things, now| {
            let garden = named(things, "garden");
            let roses = short_id(things.below(Some(garden)).unwrap()[0]);
            let words = owned(&["kitchen", "+", "garden", &roses]);
            things.write(&words, now).unwrap();
        });
    }
}
