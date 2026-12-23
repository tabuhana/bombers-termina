use std::time::SystemTime;

use crate::names::key;
use crate::sets::{detail, split_details};
use crate::undo::Done;
use crate::{Did, Error, Id, Result, Shown, Thing, Things};

#[derive(Debug, PartialEq, Eq)]
pub enum Edited {
    Changed {
        now: Shown,
        /// The section already there that it became one with.
        joined: Option<String>,
    },
    /// Nothing was saved; what it says.
    Already(String),
}

impl Things {
    /// Gives the thing the words point at the new text they end with.
    pub fn edit(&mut self, words: &[String], at: SystemTime) -> Result<Edited> {
        self.save(|things| things.edit_in_turn(words, at))
    }

    fn edit_in_turn(&mut self, words: &[String], at: SystemTime) -> Result<(Edited, Done)> {
        if words.iter().any(|word| word.trim().is_empty()) {
            return Err(Error::Empty);
        }
        let Some((text, others)) = words.split_last() else {
            return Err(Error::Edit);
        };
        let (before, details) = split_details(words);
        // Details can be several words; any other new text is one.
        let what = if details.len() > 1 { before } else { others };
        if what.is_empty() {
            return Err(Error::Edit);
        }
        let thing = self.thing(self.target(what, false)?.link.below)?;
        let id = thing.id;

        let mut result = id;
        if thing.is_set() {
            if details.is_empty() {
                return Err(Error::SetText);
            }
            self.change_details(id, &details, at)?;
        } else if details.len() > 1 {
            return Err(Error::Details);
        } else if thing.value != *text {
            result = self.rename(thing, text, at)?;
        }

        let edited = if self.newest()? < self.turn {
            Edited::Already(self.text(id)?)
        } else {
            let joined = match result == id {
                true => None,
                false => Some(self.value(result)?),
            };
            Edited::Changed {
                now: self.as_shown(result)?,
                joined,
            }
        };
        Ok((edited, Done::of(Did::Edit, id)))
    }

    // Gives what the thing is now, which is another when two sections became one.
    fn rename(&mut self, thing: Thing, text: &str, at: SystemTime) -> Result<Id> {
        let id = thing.id;
        if !self.is_piece(id)? && (text == "+" || detail(text).is_some()) {
            return Err(Error::NoName(text.to_string()));
        }
        // Only the letter case or the punctuation changing clashes with nothing new.
        let another = key(&thing.value) != key(text);
        let value = text.to_string();
        self.change_thing(Thing { value, ..thing }, at)?;
        match another {
            true => self.join_namesakes(id, text, at),
            false => Ok(id),
        }
    }
}
