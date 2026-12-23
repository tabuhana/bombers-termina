use std::collections::hash_map::Entry;
use std::collections::{HashMap, VecDeque};

use crate::ids::short_id;
use crate::names::key;
use crate::{Error, Id, Result, Things};

// A place as it is called in what is printed.
pub(crate) fn called(path: &[String]) -> String {
    match path.is_empty() {
        true => "the top".to_string(),
        false => path.join(" > "),
    }
}

// A thing that was looked for, and the route to it from the top.
pub(crate) struct Found {
    pub id: Id,
    pub route: Vec<Id>,
}

impl Things {
    // The things a path means: any step may be left out, the last is the thing.
    pub(crate) fn find(&self, path: &[String]) -> Result<Vec<Found>> {
        let mut found = Vec::new();
        if let Some((last, earlier)) = path.split_last() {
            let wanted: Vec<String> = earlier.iter().map(|word| key(word)).collect();
            let named = self.ids(
                "SELECT id FROM things WHERE name = ?1 ORDER BY id",
                [key(last)],
            )?;
            for id in named {
                if let Some(route) = self.climb(id, &wanted)? {
                    found.push(Found { id, route });
                }
            }
        }
        if found.is_empty() {
            return Err(Error::Nothing(path.join(" > ")));
        }
        Ok(found)
    }

    // A route up from a thing that passes every wanted name, the last first.
    fn climb(&self, id: Id, wanted: &[String]) -> Result<Option<Vec<Id>>> {
        let start = (id, wanted.len());
        // Each state reached, and the one below it that it was reached from.
        let mut from: HashMap<(Id, usize), (Id, usize)> = HashMap::new();
        let mut queue = VecDeque::from([start]);
        while let Some(state @ (reached, left)) = queue.pop_front() {
            if left == 0 {
                let mut route = vec![reached];
                let mut step = state;
                while let Some(&below) = from.get(&step) {
                    route.push(below.0);
                    step = below;
                }
                return Ok(Some(self.up_from(route)?));
            }
            for above in self.above(reached)?.into_iter().flatten() {
                if above == id {
                    continue;
                }
                let matched = key(&self.value(above)?) == wanted[left - 1];
                let next = (above, left - usize::from(matched));
                if let Entry::Vacant(entry) = from.entry(next) {
                    entry.insert(state);
                    queue.push_back(next);
                }
            }
        }
        Ok(None)
    }

    // Takes a route on to the top by the oldest links, stopping at a loop.
    fn up_from(&self, mut route: Vec<Id>) -> Result<Vec<Id>> {
        while let Some(&Some(above)) = self.above(route[0])?.first() {
            if route.contains(&above) {
                break;
            }
            route.insert(0, above);
        }
        Ok(route)
    }

    // The full path of a thing, by the oldest links.
    pub(crate) fn path_of(&self, id: Id) -> Result<Vec<String>> {
        self.names_of(&self.up_from(vec![id])?)
    }

    // What a route calls each step; a set has no name, so its id.
    pub(crate) fn names_of(&self, ids: &[Id]) -> Result<Vec<String>> {
        ids.iter()
            .map(|&id| {
                let thing = self.thing(id)?;
                Ok(match thing.is_set() {
                    true => short_id(id),
                    false => thing.value,
                })
            })
            .collect()
    }

    // The path of each place a thing hangs in, but for the top and `except`.
    pub(crate) fn places(&self, id: Id, except: Option<Id>) -> Result<Vec<Vec<String>>> {
        let mut places = Vec::new();
        for above in self.above(id)?.into_iter().flatten() {
            if Some(above) != except {
                let mut route = self.up_from(vec![above, id])?;
                route.pop();
                places.push(self.names_of(&route)?);
            }
        }
        Ok(places)
    }

    // The thing a step means: of its name, one that holds things, else the oldest.
    pub(crate) fn step(&self, above: Option<Id>, key: &str) -> Result<Option<Id>> {
        let named = self.named(above, key)?;
        for &id in &named {
            if self.holds(id)? {
                return Ok(Some(id));
            }
        }
        Ok(named.first().copied())
    }

    /// The names that can come next after a path typed from the top: the things
    /// that hold something, and everything at the top.
    pub fn next_names(&self, path: &[String]) -> Result<Vec<String>> {
        self.read(|| self.names_after(path))
    }

    fn names_after(&self, path: &[String]) -> Result<Vec<String>> {
        let mut above = None;
        for step in path {
            above = self.step(above, &key(step))?;
            if above.is_none() {
                return Ok(Vec::new());
            }
        }
        let mut names = Vec::new();
        for id in self.below(above)? {
            if above.is_none() || self.holds(id)? {
                let thing = self.thing(id)?;
                if !thing.is_set() {
                    names.push(thing.value);
                }
            }
        }
        Ok(names)
    }
}
