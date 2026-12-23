use std::time::SystemTime;

use jiff::civil::Date;

use crate::date::take_date;
use crate::names::{key, typed};
use crate::path::called;
use crate::sets::{detail, split_details};
use crate::undo::Done;
use crate::{Did, Error, Id, Result, Things};

#[derive(Debug, PartialEq, Eq)]
pub enum Written {
    Added {
        /// The steps above the value, one list per place.
        paths: Vec<Vec<String>>,
        /// The value's shown id, when it is a piece.
        id: Option<String>,
        value: String,
        date: Option<Date>,
        /// The steps that had to be made.
        new: Vec<String>,
    },
    /// Nothing was written; the path to what is there.
    Already(Vec<String>),
    /// Sections were linked, and nothing written.
    Linked {
        paths: Vec<Vec<String>>,
        /// The steps that had to be made.
        new: Vec<String>,
    },
    AlreadyLinked(Vec<Vec<String>>),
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

    pub(crate) fn write_in_turn(
        &mut self,
        typed: &[String],
        at: SystemTime,
    ) -> Result<(Written, Done)> {
        let groups: Vec<&[String]> = typed.split(|word| word == "+").collect();
        if groups.len() > 1 && groups.iter().any(|group| group.is_empty()) {
            return Err(Error::Plus);
        }
        if typed.iter().any(|word| word.trim().is_empty()) {
            return Err(Error::Empty);
        }
        let Some((&whole, others)) = groups.split_last() else {
            return Err(Error::Empty);
        };
        // Out first, so that a date never makes a set.
        let (whole, date) = take_date(whole)?;
        let whole = whole.as_slice();
        if date.is_some() && whole.is_empty() {
            return Err(Error::DateNew);
        }
        let (mut last, details) = split_details(whole);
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

        let plus = !others.is_empty();
        let mut places = Vec::new();
        let mut new = Vec::new();
        for steps in others {
            let place = self.walk(steps, &mut new, at)?;
            add_place(&mut places, place);
        }
        // Looked for after the other paths, which can make a section of a piece.
        if plus
            && value.is_some()
            && let Some(end) = self.section_at(whole)?
        {
            if date.is_some() {
                return Err(Error::DateNew);
            }
            let ends = places
                .into_iter()
                .filter_map(|place| place.above.map(|id| (id, place.path)))
                .chain([end])
                .collect();
            let (written, thing) = self.link(ends, new, at)?;
            return Ok((written, Done::of(Did::Link, thing)));
        }
        let place = self.walk(last, &mut new, at)?;
        // An id is only looked for where the last path leads. With a date it is
        // no text either: `edit` was left out.
        let by_id = match value {
            Some(value) if plus || date.is_some() => self.with_id(place.above, value)?,
            _ => None,
        };
        add_place(&mut places, place);
        let (written, thing) = match value {
            Some(value) => {
                let meant = match by_id {
                    Some(id) => Some(id),
                    None => self.meant(&places, value, &new, plus)?,
                };
                if date.is_some() && meant.is_some() {
                    return Err(Error::DateNew);
                }
                self.put_value(places, meant, value, date, new, at)?
            }
            None => self.put_set(places, &details, date, new, at)?,
        };
        Ok((written, Done::of(Did::Write, thing)))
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
                Some(id) if !self.would_hide(id, &key, None)? => id,
                // The top can't have a second of the name.
                Some(id) if place.above.is_none() => {
                    return Err(Error::There(self.value(id)?));
                }
                _ => {
                    let id = self.add_thing(step, false, None, at)?;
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

    // Whether a piece, made a section by what is put under it, would come before
    // one of its name in another place, which no path could then lead to. `joining`
    // is the section that becomes one with it.
    pub(crate) fn would_hide(&self, id: Id, key: &str, joining: Option<Id>) -> Result<bool> {
        if !self.is_piece(id)? {
            return Ok(false);
        }
        for above in self.above(id)? {
            for other in self.named(above, key)? {
                if Some(other) != joining && !self.is_piece(other)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    // What a value names where it is written: a section there, or what the top
    // has of the name. With `+` a section is never hung somewhere else.
    fn meant(
        &self,
        places: &[Place],
        value: &str,
        new: &[(Id, String)],
        plus: bool,
    ) -> Result<Option<Id>> {
        let key = key(value);
        let mut meant = None;
        for place in places {
            if place.above.is_none() {
                // The top has one thing per name, holding or not.
                meant = self.named(None, &key)?.first().copied();
            } else if let Some(id) = self.section_in(place.above, &key)?
                // A step just made and still empty is no section to name.
                && (new.iter().all(|(made, _)| *made != id) || self.holds(id)?)
            {
                if plus {
                    return Err(self.not_hung(places, place, id)?);
                }
                meant = Some(id);
            }
        }
        Ok(meant)
    }

    // Why a section is not hung, and how to link it instead.
    fn not_hung(&self, places: &[Place], holder: &Place, section: Id) -> Result<Error> {
        let name = self.value(section)?;
        let place = called(&holder.path);
        let others: Vec<&Place> = places
            .iter()
            .filter(|other| other.above.is_some() && other.above != holder.above)
            .collect();
        if others.is_empty() {
            return Ok(Error::AlreadyIn { name, place });
        }
        let mut path = holder.path.clone();
        path.push(name.clone());
        let command: Vec<String> = others
            .iter()
            .map(|other| typed(&other.path))
            .chain([typed(&path)])
            .collect();
        Ok(Error::LinkIt {
            name,
            place,
            command: command.join(" + "),
        })
    }

    // Hangs what the value names, or a new thing, in every place it isn't in.
    fn put_value(
        &mut self,
        places: Vec<Place>,
        meant: Option<Id>,
        value: &str,
        date: Option<Date>,
        new: Vec<(Id, String)>,
        at: SystemTime,
    ) -> Result<(Written, Id)> {
        let thing = match meant {
            Some(id) => id,
            None => self.add_thing(value, true, date, at)?,
        };
        if places.iter().any(|place| place.above == Some(thing)) {
            return Err(Error::Itself(self.text(thing)?));
        }
        let hung = self.above(thing)?;
        let missing: Vec<Option<Id>> = places
            .iter()
            .map(|place| place.above)
            .filter(|above| !hung.contains(above))
            .collect();
        if missing.is_empty() {
            let mut path = match &places[..] {
                [only] => only.path.clone(),
                _ => Vec::new(),
            };
            path.push(self.text(thing)?);
            return Ok((Written::Already(path), thing));
        }
        for above in missing {
            self.add_link(above, thing, at)?;
        }
        Ok((self.added(places, thing, new)?, thing))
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
            date: self.thing(thing)?.date,
            new: new.into_iter().map(|(_, name)| name).collect(),
        })
    }
}

// One place for each thing, however many paths lead to it.
fn add_place(places: &mut Vec<Place>, place: Place) {
    if places.iter().all(|other| other.above != place.above) {
        places.push(place);
    }
}
