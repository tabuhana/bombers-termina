// Details typed together, `reps=12 weight=60`: a set, under it each name, under
// that its values.

use std::time::SystemTime;

use jiff::civil::Date;

use crate::names::key;
use crate::things::Place;
use crate::{Error, Id, Link, Result, Thing, Things, Written};

impl Thing {
    // No typed value is ever empty.
    pub(crate) fn is_set(&self) -> bool {
        !self.is_named() && self.drawing.is_none()
    }

    // A set and a drawing have no name, and nothing is put in them.
    pub(crate) fn is_named(&self) -> bool {
        !self.value.is_empty()
    }
}

// The words before the details a group ends with, and the details.
pub(crate) fn split_details(words: &[String]) -> (&[String], Vec<(&str, &str)>) {
    let start = words
        .iter()
        .rposition(|word| detail(word).is_none())
        .map_or(0, |last| last + 1);
    let (before, after) = words.split_at(start);
    (
        before,
        after.iter().filter_map(|word| detail(word)).collect(),
    )
}

pub(crate) fn detail(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    is_detail_name(name).then_some((name, value))
}

pub(crate) fn is_detail_name(name: &str) -> bool {
    let mut letters = name.chars();
    letters.next().is_some_and(char::is_alphabetic)
        && letters.all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

struct Named<'a> {
    key: String,
    name: &'a str,
    values: Vec<&'a str>,
}

// Each name once, as first typed, with all its values.
fn grouped<'a>(details: &[(&'a str, &'a str)]) -> Vec<Named<'a>> {
    let mut names: Vec<Named> = Vec::new();
    for &(name, value) in details {
        let key = key(name);
        match names.iter_mut().find(|other| other.key == key) {
            Some(named) => named.values.push(value),
            None => names.push(Named {
                key,
                name,
                values: vec![value],
            }),
        }
    }
    names
}

// Quoted where a shell would take it apart or away.
fn quoted(value: &str) -> String {
    if value
        .chars()
        .all(|c| c.is_alphanumeric() || "-_.:/,@%+".contains(c))
    {
        return value.to_string();
    }
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Things {
    pub(crate) fn put_set(
        &mut self,
        places: Vec<Place>,
        details: &[(&str, &str)],
        date: Option<Date>,
        new: Vec<(Id, String)>,
        at: SystemTime,
    ) -> Result<(Written, Id)> {
        let set = self.add_thing("", true, date, at)?;
        for place in &places {
            self.add_link(place.above, set, at)?;
        }
        for named in grouped(details) {
            let name = self.add_inside(set, named.name, at)?;
            for value in named.values {
                self.add_inside(name, value, at)?;
            }
        }
        Ok((self.added(places, set, new)?, set))
    }

    // What each name given holds becomes what is given; the other names stay.
    pub(crate) fn change_details(
        &mut self,
        set: Id,
        details: &[(&str, &str)],
        at: SystemTime,
    ) -> Result<()> {
        if let Some((name, _)) = details.iter().find(|(_, value)| value.trim().is_empty()) {
            return Err(Error::NoValue(name.to_string()));
        }
        for named in grouped(details) {
            let mut found = None;
            for id in self.below(Some(set))? {
                if key(&self.value(id)?) == named.key {
                    found = Some(id);
                }
            }
            let name = match found {
                Some(id) => id,
                None => self.add_inside(set, named.name, at)?,
            };
            let held = self.below(Some(name))?;
            for (&id, &value) in held.iter().zip(&named.values) {
                let thing = self.thing(id)?;
                if thing.value != value {
                    let value = value.to_string();
                    self.change_thing(Thing { value, ..thing }, at)?;
                }
            }
            for &value in named.values.iter().skip(held.len()) {
                self.add_inside(name, value, at)?;
            }
            for &id in held.iter().skip(named.values.len()) {
                for link in self.links_over(id)? {
                    self.remove_link(link, at)?;
                }
                self.remove_thing(id, at)?;
            }
        }
        Ok(())
    }

    // Makes a set hold these details and no others, in this order.
    pub(crate) fn be_details(
        &mut self,
        set: Id,
        details: &[(&str, &str)],
        at: SystemTime,
    ) -> Result<()> {
        self.change_details(set, details, at)?;
        let wanted = grouped(details);
        let mut there = Vec::new();
        for link in self.links_under(Some(set))? {
            let thing = self.thing(link.below)?;
            let key = key(&thing.value);
            let Some(named) = wanted.iter().find(|named| named.key == key) else {
                for value in self.links_under(Some(link.below))? {
                    let id = value.below;
                    self.remove_link(value, at)?;
                    self.remove_thing(id, at)?;
                }
                self.remove_link(link, at)?;
                self.remove_thing(thing.id, at)?;
                continue;
            };
            if thing.value != named.name {
                let value = named.name.to_string();
                self.change_thing(Thing { value, ..thing }, at)?;
            }
            there.push((key, link));
        }
        if !there
            .iter()
            .map(|(key, _)| key)
            .eq(wanted.iter().map(|named| &named.key))
        {
            for named in wanted {
                for (_, link) in there.iter().filter(|(key, _)| *key == named.key) {
                    let order = self.new_id(at)?;
                    self.change_link(
                        Link {
                            order,
                            ..link.clone()
                        },
                        at,
                    )?;
                }
            }
        }
        Ok(())
    }

    fn add_inside(&mut self, above: Id, value: &str, at: SystemTime) -> Result<Id> {
        let id = self.add_thing(value, false, None, at)?;
        self.add_link(Some(above), id, at)?;
        Ok(id)
    }

    // Each name and value of a set, names in the order first typed.
    pub(crate) fn details(&self, set: Id) -> Result<Vec<(String, String)>> {
        let mut details = Vec::new();
        for name in self.below(Some(set))? {
            let called = self.value(name)?;
            for value in self.below(Some(name))? {
                details.push((called.clone(), self.value(value)?));
            }
        }
        Ok(details)
    }

    /// What a thing is shown and named as.
    pub(crate) fn text(&self, id: Id) -> Result<String> {
        let thing = self.thing(id)?;
        if thing.drawing.is_some() {
            return Ok("a drawing".to_string());
        }
        if !thing.is_set() {
            return Ok(thing.value);
        }
        let parts: Vec<String> = self
            .details(id)?
            .into_iter()
            .map(|(name, value)| format!("{name} {value}"))
            .collect();
        Ok(parts.join(", "))
    }

    // Like `text`, but a set as it can be typed again.
    pub(crate) fn as_typed(&self, id: Id) -> Result<String> {
        let thing = self.thing(id)?;
        if !thing.is_set() {
            return self.text(id);
        }
        let mut words: Vec<String> = self
            .details(id)?
            .into_iter()
            .map(|(name, value)| format!("{name}={}", quoted(&value)))
            .collect();
        if let Some(date) = thing.date {
            words.push(format!("date={date}"));
        }
        Ok(words.join(" "))
    }

    // A thing and, of a set, all that is inside it.
    pub(crate) fn parts(&self, id: Id) -> Result<Vec<Id>> {
        let mut parts = vec![id];
        if self.thing(id)?.is_set() {
            for name in self.below(Some(id))? {
                parts.push(name);
                parts.extend(self.below(Some(name))?);
            }
        }
        Ok(parts)
    }

    // The set a thing is inside, else the thing itself.
    pub(crate) fn whole(&self, id: Id) -> Result<Id> {
        if self.thing(id)?.written {
            return Ok(id);
        }
        // A name is one step below its set, a value two.
        let mut reached = id;
        for _ in 0..2 {
            let Some(&Some(above)) = self.above(reached)?.first() else {
                break;
            };
            if self.thing(above)?.is_set() {
                return Ok(above);
            }
            reached = above;
        }
        Ok(id)
    }
}
