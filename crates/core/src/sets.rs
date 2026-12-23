// Details typed together, `reps=12 weight=60`: a set, under it each name, under
// that its values.

use std::time::SystemTime;

use crate::names::key;
use crate::things::Place;
use crate::{Id, Result, Thing, Things, Written};

impl Thing {
    // No typed value is ever empty.
    pub(crate) fn is_set(&self) -> bool {
        self.value.is_empty()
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
    let mut letters = name.chars();
    let named = letters.next()?.is_alphabetic()
        && letters.all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    named.then_some((name, value))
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
        new: Vec<(Id, String)>,
        at: SystemTime,
    ) -> Result<Written> {
        let set = self.add_thing("", true, at)?;
        for place in &places {
            self.add_link(place.above, set, at)?;
        }
        let mut names: Vec<(String, Id)> = Vec::new();
        for &(name, value) in details {
            let name_key = key(name);
            let above = match names.iter().find(|(other, _)| *other == name_key) {
                Some(&(_, id)) => id,
                None => {
                    let id = self.add_inside(set, name, at)?;
                    names.push((name_key, id));
                    id
                }
            };
            self.add_inside(above, value, at)?;
        }
        self.added(places, set, new)
    }

    fn add_inside(&mut self, above: Id, value: &str, at: SystemTime) -> Result<Id> {
        let id = self.add_thing(value, false, at)?;
        self.add_link(Some(above), id, at)?;
        Ok(id)
    }

    // Each name and value of a set, names in the order first typed.
    fn details(&self, set: Id) -> Result<Vec<(String, String)>> {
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
            return Ok(thing.value);
        }
        let words: Vec<String> = self
            .details(id)?
            .into_iter()
            .map(|(name, value)| format!("{name}={}", quoted(&value)))
            .collect();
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
