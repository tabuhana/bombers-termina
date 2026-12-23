use std::time::SystemTime;

use crate::names::key;
use crate::path::called;
use crate::sets::{detail, split_details};
use crate::{Error, Id, Result, Things};

#[derive(Debug, PartialEq, Eq)]
pub enum Written {
    Added {
        /// The steps above the value, one list per place.
        paths: Vec<Vec<String>>,
        /// The value's shown id, when it is a piece.
        id: Option<String>,
        value: String,
        /// The steps that had to be made.
        new: Vec<String>,
    },
    /// Nothing was written; the path to what is there.
    Already(Vec<String>),
}

pub(crate) struct Place {
    pub above: Option<Id>,
    /// The thing each step was, down to `above`.
    pub route: Vec<Id>,
    pub path: Vec<String>,
}

impl Things {
    /// Writes what was typed: paths parted by `+`, then the value or the details.
    pub fn write(&mut self, typed: &[String], at: SystemTime) -> Result<Written> {
        self.save(|things| things.write_in_turn(typed, at))
    }

    pub(crate) fn write_in_turn(&mut self, typed: &[String], at: SystemTime) -> Result<Written> {
        let groups: Vec<&[String]> = typed.split(|word| word == "+").collect();
        if groups.len() > 1 && groups.iter().any(|group| group.is_empty()) {
            return Err(Error::Plus);
        }
        if typed.iter().any(|word| word.trim().is_empty()) {
            return Err(Error::Empty);
        }
        let Some((last, others)) = groups.split_last() else {
            return Err(Error::Empty);
        };
        let (mut last, details) = split_details(last);
        let mut steps = others.iter().copied().chain([last]).flatten();
        if steps.any(|word| detail(word).is_some()) {
            return Err(Error::DetailsLast);
        }
        if let Some((name, _)) = details.iter().find(|(_, value)| value.trim().is_empty()) {
            return Err(Error::NoValue(name.to_string()));
        }
        let mut value = None;
        if details.is_empty() {
            let Some((word, before)) = last.split_last() else {
                return Err(Error::Empty);
            };
            (value, last) = (Some(word), before);
        }

        let mut places: Vec<Place> = Vec::new();
        let mut new = Vec::new();
        for steps in others.iter().copied().chain([last]) {
            let place = self.walk(steps, &mut new, at)?;
            if places.iter().all(|other| other.above != place.above) {
                places.push(place);
            }
        }
        match value {
            Some(value) => self.put_value(places, value, new, at),
            None => self.put_set(places, &details, new, at),
        }
    }

    // Finds each step under the one before, or makes it there. `new` gets those made.
    pub(crate) fn walk(
        &mut self,
        steps: &[String],
        new: &mut Vec<(Id, String)>,
        at: SystemTime,
    ) -> Result<Place> {
        let mut place = Place {
            above: None,
            route: Vec::new(),
            path: Vec::new(),
        };
        for step in steps {
            let key = key(step);
            let id = match self.step(place.above, &key)? {
                Some(id) => id,
                None => {
                    let id = self.add_thing(step, false, at)?;
                    self.add_link(place.above, id, at)?;
                    new.push((id, step.clone()));
                    id
                }
            };
            place.path.push(self.value(id)?);
            place.route.push(id);
            place.above = Some(id);
        }
        Ok(place)
    }

    fn put_value(
        &mut self,
        places: Vec<Place>,
        value: &str,
        new: Vec<(Id, String)>,
        at: SystemTime,
    ) -> Result<Written> {
        let key = key(value);

        // The things of this name that are places, each with the first place it is in.
        let mut found: Vec<(Id, usize)> = Vec::new();
        for (index, place) in places.iter().enumerate() {
            // The top has one thing per name, holding or not.
            let id = match place.above {
                None => self.named(None, &key)?.first().copied(),
                // A step just made and still empty is no section to name.
                above => match self.section_in(above, &key)? {
                    Some(id) if new.iter().all(|(made, _)| *made != id) || self.holds(id)? => {
                        Some(id)
                    }
                    _ => None,
                },
            };
            if let Some(id) = id
                && found.iter().all(|&(other, _)| other != id)
            {
                found.push((id, index));
            }
        }
        if let [(id, first), (_, second), ..] = found[..] {
            return Err(Error::TwoPlaces {
                first: called(&places[first].path),
                second: called(&places[second].path),
                name: self.value(id)?,
            });
        }

        let (thing, missing) = match found.first() {
            Some(&(id, _)) => {
                let mut missing = Vec::new();
                for place in &places {
                    if !self.named(place.above, &key)?.contains(&id) {
                        missing.push(place.above);
                    }
                }
                (id, missing)
            }
            None => {
                let id = self.add_thing(value, true, at)?;
                (id, places.iter().map(|place| place.above).collect())
            }
        };
        if missing.is_empty() {
            let mut path = match &places[..] {
                [only] => only.path.clone(),
                _ => Vec::new(),
            };
            path.push(self.value(thing)?);
            return Ok(Written::Already(path));
        }
        for above in missing {
            self.add_link(above, thing, at)?;
        }
        self.added(places, thing, new)
    }

    pub(crate) fn added(
        &self,
        places: Vec<Place>,
        thing: Id,
        new: Vec<(Id, String)>,
    ) -> Result<Written> {
        Ok(Written::Added {
            paths: places.into_iter().map(|place| place.path).collect(),
            id: self.shown(thing)?,
            value: self.text(thing)?,
            new: new.into_iter().map(|(_, name)| name).collect(),
        })
    }
}
