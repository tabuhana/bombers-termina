use std::collections::HashSet;
use std::time::SystemTime;

use crate::ids::{told_apart, typed_as};
use crate::names::key;
use crate::path::called;
use crate::undo::Done;
use crate::{Did, Error, Id, Link, Result, Things};

#[derive(Debug, PartialEq, Eq)]
pub enum Deleted {
    Piece {
        place: Vec<String>,
        value: String,
    },
    Section {
        path: Vec<String>,
        /// How many pieces went with it.
        pieces: usize,
        /// What was met inside and stays, being somewhere else too.
        kept: Vec<String>,
    },
    /// Only taken out of one place: the top still reaches it.
    Taken {
        place: Vec<String>,
        value: String,
        /// An empty path is the top.
        still: Vec<Vec<String>>,
    },
    /// The link between sections, taken away.
    Unlinked {
        paths: Vec<Vec<String>>,
        /// How many pieces they still share.
        shared: usize,
    },
}

// What the words of a delete or a move point at.
pub(crate) struct Target {
    /// The one that holds it in the place named.
    pub link: Link,
    pub place: Vec<String>,
}

impl Things {
    /// Takes a thing out of the place named; what the top then can't reach is gone.
    /// With `+` between paths, takes the link between them away.
    pub fn delete(&mut self, words: &[String], recursive: bool, at: SystemTime) -> Result<Deleted> {
        self.save(|things| {
            if words.iter().any(|word| word == "+") {
                return things.unlink(words, at);
            }
            let target = things.target(words, recursive)?;
            let done = Done::of(Did::Delete, target.link.below);
            Ok((things.delete_in_turn(target, recursive, at)?, done))
        })
    }

    pub(crate) fn delete_in_turn(
        &mut self,
        Target { link, place }: Target,
        recursive: bool,
        at: SystemTime,
    ) -> Result<Deleted> {
        let thing = link.below;
        let name = self.text(thing)?;
        let tree = self.tree(thing)?;
        // Told apart before any link goes, which could make a section look like a piece.
        let mut pieces = HashSet::new();
        for &id in &tree {
            if self.is_piece(id)? {
                pieces.insert(id);
            }
        }
        // A set goes as one piece, whatever is in it.
        let holds = !pieces.contains(&thing) && self.holds(thing)?;

        // A refusal below puts this link back, with the rest of the turn.
        self.remove_link(link, at)?;
        let kept = self.still_reached(&tree)?;
        let still = match kept.contains(&thing) {
            true => Some(self.still_in(thing)?),
            false => None,
        };
        if holds && !recursive {
            let pieces = tree[1..].iter().filter(|&id| pieces.contains(id)).count();
            return Err(match still {
                Some(still) => Error::HoldsShared {
                    name,
                    pieces,
                    from: called(&place),
                    still: still
                        .iter()
                        .map(|path| called(path))
                        .collect::<Vec<_>>()
                        .join(", "),
                },
                None => Error::Holds { name, pieces },
            });
        }

        if let Some(still) = still {
            return Ok(Deleted::Taken {
                place,
                value: name,
                still,
            });
        }
        let shared = self.clear(&tree, &kept, at)?;
        if pieces.contains(&thing) {
            return Ok(Deleted::Piece { place, value: name });
        }
        let count = tree
            .iter()
            .filter(|&id| pieces.contains(id) && !kept.contains(id))
            .count();
        let mut path = place;
        path.push(name);
        Ok(Deleted::Section {
            path,
            pieces: count,
            kept: shared,
        })
    }

    /// Takes a thing out of every place, and what the top then can't reach is gone.
    pub(crate) fn delete_everywhere(&mut self, id: Id, at: SystemTime) -> Result<()> {
        let tree = self.tree(id)?;
        for link in self.links_over(id)? {
            self.remove_link(link, at)?;
        }
        let kept = self.still_reached(&tree)?;
        self.clear(&tree, &kept, at)?;
        Ok(())
    }

    // Takes away all of a tree but what is kept. Gives what of that hung in it.
    fn clear(&mut self, tree: &[Id], kept: &HashSet<Id>, at: SystemTime) -> Result<Vec<String>> {
        let mut met = HashSet::new();
        let mut shared = Vec::new();
        for &id in tree.iter().filter(|id| !kept.contains(id)) {
            for held in self.links_under(Some(id))? {
                if kept.contains(&held.below) && met.insert(held.below) {
                    shared.push(self.text(held.below)?);
                }
                self.remove_link(held, at)?;
            }
            for over in self.links_over(id)? {
                self.remove_link(over, at)?;
            }
        }
        for &id in tree.iter().filter(|id| !kept.contains(id)) {
            self.remove_thing(id, at)?;
        }
        Ok(shared)
    }

    /// A thing and everything under it, nearest first.
    pub(crate) fn tree(&self, id: Id) -> Result<Vec<Id>> {
        let mut tree = vec![id];
        let mut seen = HashSet::from([id]);
        let mut next = 0;
        while next < tree.len() {
            for below in self.below(Some(tree[next]))? {
                if seen.insert(below) {
                    tree.push(below);
                }
            }
            next += 1;
        }
        Ok(tree)
    }

    // Of a tree, what the top still reaches: what hangs from outside it, and all under that.
    fn still_reached(&self, tree: &[Id]) -> Result<HashSet<Id>> {
        let within: HashSet<Id> = tree.iter().copied().collect();
        let mut open = Vec::new();
        for &id in tree {
            let outside = |above: &Option<Id>| above.is_none_or(|above| !within.contains(&above));
            if self.above(id)?.iter().any(outside) {
                open.push(id);
            }
        }
        let mut reached = HashSet::new();
        while let Some(id) = open.pop() {
            if reached.insert(id) {
                open.extend(self.below(Some(id))?);
            }
        }
        Ok(reached)
    }

    // The path of each place a thing still hangs in, going up by the oldest links.
    fn still_in(&self, id: Id) -> Result<Vec<Vec<String>>> {
        let mut places = Vec::new();
        for mut above in self.above(id)? {
            let mut route = Vec::new();
            while let Some(step) = above {
                if step == id || route.contains(&step) {
                    break;
                }
                route.insert(0, step);
                above = self.above(step)?.first().copied().flatten();
            }
            places.push(self.names_of(&route)?);
        }
        Ok(places)
    }

    // The last word is an id or a section's name; with `section`, only a name.
    pub(crate) fn target(&self, words: &[String], section: bool) -> Result<Target> {
        let Some((last, earlier)) = words.split_last() else {
            return Err(Error::Empty);
        };
        let (above, place) = self.exact(earlier)?;
        let piece = if section {
            None
        } else {
            self.with_id(above, last)?
        };
        let found = match piece {
            Some(id) => Some(id),
            None => self.section_in(above, &key(last))?,
        };
        let Some(thing) = found else {
            if !section {
                return Err(Error::NoId {
                    place: called(&place),
                    id: last.clone(),
                });
            }
            let named = self.named(above, &key(last))?;
            return Err(match named.first() {
                Some(&piece) => Error::Piece(self.value(piece)?),
                None => nothing(place, last),
            });
        };
        // What a place was just asked for always hangs in it.
        let link = self
            .links_over(thing)?
            .into_iter()
            .find(|link| link.above == above)
            .ok_or_else(|| nothing(place.clone(), last))?;
        Ok(Target { link, place })
    }

    // The piece in a place that an id names.
    pub(crate) fn with_id(&self, above: Option<Id>, typed: &str) -> Result<Option<Id>> {
        // No id has a space or a mark, so a sentence reads nothing.
        if !typed.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Ok(None);
        }
        let mut pieces = Vec::new();
        for id in self.below(above)? {
            if typed_as(id, typed) && self.is_piece(id)? {
                pieces.push(id);
            }
        }
        match pieces[..] {
            [] => Ok(None),
            [id] => Ok(Some(id)),
            _ => Err(Error::Alike(self.alike(&pieces)?)),
        }
    }

    fn alike(&self, pieces: &[Id]) -> Result<String> {
        let mut lines = String::new();
        for (id, &piece) in told_apart(pieces).iter().zip(pieces) {
            lines.push_str(&format!("\n  {id}  {}", self.text(piece)?));
        }
        Ok(lines)
    }

    // Follows a path of sections from the top, no step left out.
    fn exact(&self, steps: &[String]) -> Result<(Option<Id>, Vec<String>)> {
        let mut above = None;
        let mut path = Vec::new();
        for step in steps {
            let Some(id) = self.section_in(above, &key(step))? else {
                return Err(nothing(path, step));
            };
            path.push(self.value(id)?);
            above = Some(id);
        }
        Ok((above, path))
    }

    // The section a whole path names, if it names one.
    pub(crate) fn section_at(&self, steps: &[String]) -> Result<Option<(Id, Vec<String>)>> {
        match self.exact(steps) {
            Ok((above, path)) => Ok(above.map(|id| (id, path))),
            Err(Error::Nothing(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    // The section a name means in a place: one that holds things before an empty one.
    pub(crate) fn section_in(&self, above: Option<Id>, key: &str) -> Result<Option<Id>> {
        let named = self.named(above, key)?;
        for &id in &named {
            if self.holds(id)? {
                return Ok(Some(id));
            }
        }
        for id in named {
            if !self.is_piece(id)? {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// The sections that can come next after a path typed from the top.
    pub fn next_sections(&self, path: &[String]) -> Result<Vec<String>> {
        self.read(|| self.sections_after(path))
    }

    fn sections_after(&self, path: &[String]) -> Result<Vec<String>> {
        let above = match self.exact(path) {
            Ok((above, _)) => above,
            Err(Error::Nothing(_)) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut names = Vec::new();
        for id in self.below(above)? {
            if !self.is_piece(id)? {
                names.push(self.value(id)?);
            }
        }
        Ok(names)
    }
}

fn nothing(mut path: Vec<String>, step: &str) -> Error {
    path.push(step.to_string());
    Error::Nothing(path.join(" > "))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use crate::testing::{filled, named, owned, saved};
    use crate::{Id, Things, Version, What};

    fn words(things: &Things) -> Vec<String> {
        let mut statement = things
            .db
            .prepare("SELECT DISTINCT word FROM words ORDER BY word")
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    fn links_of(things: &Things, ids: &[Id]) -> Vec<Id> {
        ids.iter()
            .flat_map(|&id| things.links_over(id).unwrap())
            .map(|link| link.id)
            .collect()
    }

    // Whether any row but the history's has the id.
    fn mentions(things: &Things, id: Id) -> bool {
        let hex: String = id
            .to_bytes()
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        saved(things).iter().any(|row| row.contains(&hex))
    }

    #[test]
    fn nothing_of_what_is_deleted_is_left_but_its_history() {
        let mut things = filled(&[
            &["garden", "roses", "red thorns"],
            &["kitchen", "red pepper"],
        ]);
        let gone = ["garden", "roses", "red-thorns"].map(|name| named(&things, name));
        let links = links_of(&things, &gone);
        assert!(gone.iter().chain(&links).all(|&id| mentions(&things, id)));
        let before = things.changes_since(0).unwrap().len() as u64;

        things
            .delete(&owned(&["garden"]), true, SystemTime::now())
            .unwrap();

        for &id in gone.iter().chain(&links) {
            assert!(!mentions(&things, id));
            let last = things.history_of(id).unwrap().pop().unwrap();
            assert_eq!(last.what, What::Deleted);
        }
        let changes = things.changes_since(before).unwrap();
        assert_eq!(changes.len(), 6);
        assert!(changes.iter().all(|change| change.what == What::Deleted));
        assert!(changes.iter().any(|change| matches!(
            &change.version,
            Version::Thing(thing) if thing.value == "red thorns"
        )));
        assert_eq!(words(&things), ["kitchen", "pepper", "red"]);
        assert!(things.search("thorns").unwrap().is_empty());
        assert!(things.view(&owned(&["roses"])).is_err());
        assert!(things.get_under(&owned(&["garden"])).is_err());
        let timeline = things.timeline(&[], |_| jiff::civil::Date::ZERO, |_| true);
        assert_eq!(timeline.unwrap().entries.len(), 1);
        assert_eq!(things.next_names(&[]).unwrap(), ["kitchen"]);
    }

    #[test]
    fn nothing_of_a_deleted_set_is_left_but_its_history() {
        let mut things = filled(&[&["bank", "shop=corner", "amount=forty"]]);
        let set = things.below(Some(named(&things, "bank"))).unwrap()[0];
        let mut gone = ["shop", "corner", "amount", "forty"]
            .map(|name| named(&things, name))
            .to_vec();
        gone.push(set);
        let links = links_of(&things, &gone);
        assert!(gone.iter().chain(&links).all(|&id| mentions(&things, id)));
        let before = things.changes_since(0).unwrap().len() as u64;
        let id = things.shown(set).unwrap().unwrap();

        things
            .delete(&owned(&["bank", &id]), false, SystemTime::now())
            .unwrap();

        for &id in gone.iter().chain(&links) {
            assert!(!mentions(&things, id));
            let last = things.history_of(id).unwrap().pop().unwrap();
            assert_eq!(last.what, What::Deleted);
        }
        let changes = things.changes_since(before).unwrap();
        assert_eq!(changes.len(), 10);
        assert!(changes.iter().all(|change| change.what == What::Deleted));
        assert_eq!(words(&things), ["bank"]);
    }

    #[test]
    fn a_refused_delete_or_move_saves_nothing() {
        let mut things = filled(&[&["programming", "rust", "book"]]);
        let before = saved(&things);
        let changes = things.changes_since(0).unwrap().len();
        let now = SystemTime::now();

        assert!(things.delete(&owned(&["programming"]), false, now).is_err());
        // The new step is made while walking, before the refusal.
        let inside = owned(&["programming", "to", "programming", "rust", "new"]);
        assert!(things.move_thing(&inside, now).is_err());

        assert_eq!(saved(&things), before);
        assert_eq!(things.changes_since(0).unwrap().len(), changes);
    }

    #[test]
    fn a_joined_thing_leaves_nothing_behind_and_is_logged() {
        let mut things = filled(&[&["jobs", "rust", "apply"], &["programming", "rust", "book"]]);
        let jobs = named(&things, "jobs");
        let moved = things.links_under(Some(jobs)).unwrap().remove(0);
        let before = things.changes_since(0).unwrap().len() as u64;

        let words = owned(&["jobs", "rust", "to", "programming"]);
        things.move_thing(&words, SystemTime::now()).unwrap();

        assert!(!mentions(&things, moved.below));
        assert!(!mentions(&things, moved.id));
        let changes: Vec<What> = things
            .changes_since(before)
            .unwrap()
            .iter()
            .map(|change| change.what)
            .collect();
        // The old link, apply's link and the joined thing.
        assert_eq!(changes, [What::Deleted, What::Changed, What::Deleted]);
    }

    #[test]
    fn a_link_has_the_name_of_what_is_below_it() {
        let mut things = filled(&[
            &["jobs", "Rust", "apply"],
            &["programming", "rust", "book"],
            &["garden", "roses"],
        ]);
        for words in [
            &["jobs", "rust", "to", "programming"][..],
            &["programming", "rust", "to", "garden"],
        ] {
            things.move_thing(&owned(words), SystemTime::now()).unwrap();
        }

        let wrong = things
            .ids(
                "SELECT links.id FROM links JOIN things ON things.id = links.below
                 WHERE links.name <> things.name",
                [],
            )
            .unwrap();
        assert!(wrong.is_empty());
        assert_eq!(things.below(None).unwrap().len(), 3);
    }
}
