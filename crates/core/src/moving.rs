use std::collections::{HashMap, HashSet, VecDeque};
use std::time::SystemTime;

use jiff::civil::Date;

use crate::delete::Target;
use crate::names::key;
use crate::things::Place;
use crate::undo::Done;
use crate::{Did, Error, Id, Link, Result, Thing, Things, Tie};

#[derive(Debug, PartialEq, Eq)]
pub struct Moved {
    /// Where to; empty is the top.
    pub path: Vec<String>,
    /// The shown id, of a piece.
    pub id: Option<String>,
    pub value: String,
    pub date: Option<Date>,
    /// The section already there that it became one with.
    pub joined: Option<String>,
    /// The steps that had to be made.
    pub new: Vec<String>,
}

impl Things {
    /// Moves what is before `to` in the words to the place after it.
    pub fn move_thing(&mut self, words: &[String], at: SystemTime) -> Result<Moved> {
        self.save(|things| things.move_in_turn(words, at))
    }

    fn move_in_turn(&mut self, words: &[String], at: SystemTime) -> Result<(Moved, Done)> {
        let parts: Vec<&[String]> = words.split(|word| word == "to").collect();
        let [what, to] = parts[..] else {
            return Err(Error::Move);
        };
        // A move takes one link, so `+` has no meaning in it.
        if what.is_empty() || to.is_empty() || to.iter().any(|word| word == "+") {
            return Err(Error::Move);
        }
        let Target { link, .. } = self.target(what, false)?;
        let thing = link.below;
        let value = self.text(thing)?;

        let mut new = Vec::new();
        let Place { above, path, .. } = if to.len() == 1 && to[0] == "top" {
            Place {
                above: None,
                path: Vec::new(),
            }
        } else if to.iter().any(|word| word.trim().is_empty()) {
            return Err(Error::Empty);
        } else {
            self.walk(to, &mut new, at)?
        };
        if above == link.above {
            return Err(Error::There(value));
        }
        let result = self.rehang(link, above, at)?;
        let joined = match result == thing {
            true => None,
            false => Some(self.value(result)?),
        };
        let moved = Moved {
            path,
            id: self.shown(result)?,
            value,
            date: self.thing(result)?.date,
            joined,
            new: new.into_iter().map(|(_, name)| name).collect(),
        };
        Ok((moved, Done::of(Did::Move, thing)))
    }

    // Takes a thing from the place a link holds it in to the end of another. Gives
    // what it is now, which is another when it became one with a section there.
    pub(crate) fn rehang(&mut self, link: Link, above: Option<Id>, at: SystemTime) -> Result<Id> {
        let thing = link.below;
        if let Some(above) = above
            && self.tree(thing)?.contains(&above)
        {
            return Err(Error::Inside(self.text(thing)?));
        }
        if self.above(thing)?.contains(&above) {
            self.remove_link(link, at)?;
            return Ok(thing);
        }
        let Thing { value, .. } = self.thing(thing)?;
        // A set and a drawing have no name to share.
        let same = match value.is_empty() {
            true => None,
            false => self.namesake(thing, above, &key(&value))?,
        };
        match same {
            Some(other) if self.joins(thing, other, above, &value)? => {
                self.remove_link(link, at)?;
                self.join(thing, other, at)
            }
            _ => {
                let order = self.new_id(at)?;
                let moved = Link {
                    above,
                    order,
                    ..link
                };
                self.change_link(moved, at)?;
                Ok(thing)
            }
        }
    }

    // What else in a place has a thing's name. The top has one thing per name,
    // so there even a piece counts.
    fn namesake(&self, thing: Id, above: Option<Id>, key: &str) -> Result<Option<Id>> {
        for other in self.named(above, key)? {
            if other != thing && (above.is_none() || !self.is_piece(other)?) {
                return Ok(Some(other));
            }
        }
        Ok(None)
    }

    // Whether a thing becomes one with its namesake, or stays a second of the name.
    fn joins(&self, thing: Id, other: Id, above: Option<Id>, value: &str) -> Result<bool> {
        if !self.is_piece(thing)? {
            return match self.would_hide(other, &key(value), Some(thing))? {
                true => Err(Error::There(value.to_string())),
                false => Ok(true),
            };
        }
        // A piece can't be joined, nor be a second of its name at the top.
        match above {
            None => Err(Error::There(value.to_string())),
            Some(_) => Ok(false),
        }
    }

    // Joins a renamed thing with its namesakes wherever it hangs. Gives what it is now.
    pub(crate) fn join_namesakes(&mut self, thing: Id, value: &str, at: SystemTime) -> Result<Id> {
        let key = key(value);
        let mut result = thing;
        'look: loop {
            for above in self.above(result)? {
                if let Some(other) = self.namesake(result, above, &key)?
                    && self.joins(result, other, above, value)?
                {
                    result = self.join(result, other, at)?;
                    continue 'look;
                }
            }
            return Ok(result);
        }
    }

    // Makes two sections one, and those of a same name under them. Gives what
    // `into` ended up as, which loops can make another thing.
    fn join(&mut self, from: Id, into: Id, at: SystemTime) -> Result<Id> {
        let mut became: HashMap<Id, Id> = HashMap::new();
        let now = |became: &HashMap<Id, Id>, mut id: Id| {
            while let Some(&next) = became.get(&id) {
                id = next;
            }
            id
        };
        let mut pairs = VecDeque::from([(from, into)]);
        while let Some((one, other)) = pairs.pop_front() {
            let (one, other) = (now(&became, one), now(&became, other));
            if one == other {
                continue;
            }
            let mut there = HashSet::new();
            let mut sections = HashMap::new();
            for below in self.below(Some(other))? {
                there.insert(below);
                if !self.is_piece(below)? {
                    let name = key(&self.value(below)?);
                    sections.entry(name).or_insert(below);
                }
            }
            for link in self.links_under(Some(one))? {
                let held = link.below;
                if held == other || there.contains(&held) {
                    self.remove_link(link, at)?;
                    continue;
                }
                let section = !self.is_piece(held)?;
                let name = key(&self.value(held)?);
                match sections.get(&name) {
                    Some(&same) if section => {
                        self.remove_link(link, at)?;
                        pairs.push_back((held, same));
                    }
                    _ => {
                        let order = self.new_id(at)?;
                        let moved = Link {
                            above: Some(other),
                            order,
                            ..link
                        };
                        self.change_link(moved, at)?;
                        there.insert(held);
                        if section {
                            sections.insert(name, held);
                        }
                    }
                }
            }
            let mut already: HashSet<Option<Id>> = self.above(other)?.into_iter().collect();
            for link in self.links_over(one)? {
                if link.above == Some(other) || !already.insert(link.above) {
                    self.remove_link(link, at)?;
                } else {
                    self.change_link(
                        Link {
                            below: other,
                            ..link
                        },
                        at,
                    )?;
                }
            }
            for tie in self.ties_of(one)? {
                let partner = tie.across(one);
                // Any other tie goes with `one`.
                if partner != other && self.tie_between(other, partner)?.is_none() {
                    self.change_tie(Tie::new(tie.id, other, partner), at)?;
                }
            }
            self.remove_thing(one, at)?;
            became.insert(one, other);
        }
        Ok(now(&became, into))
    }
}
