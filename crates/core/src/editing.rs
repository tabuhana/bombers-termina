use std::time::SystemTime;

use jiff::civil::Date;

use crate::date::take_date;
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
    /// Gives the thing the words point at the new text they end with, or the
    /// date among them, or both.
    pub fn edit(&mut self, words: &[String], at: SystemTime) -> Result<Edited> {
        self.save(|things| things.edit_in_turn(words, at))
    }

    fn edit_in_turn(&mut self, words: &[String], at: SystemTime) -> Result<(Edited, Done)> {
        if words.iter().any(|word| word.trim().is_empty()) {
            return Err(Error::Empty);
        }
        let (words, date) = take_date(words)?;
        // With a date, words that lead to a thing as they are hold no new text.
        let dated = match date {
            Some(_) => match self.target(&words, false) {
                Ok(target) => Some(target.link.below),
                Err(Error::Empty | Error::Nothing(_) | Error::NoId { .. }) => None,
                Err(error) => return Err(error),
            },
            None => None,
        };
        let (was, result) = match dated {
            Some(id) => (self.thing(id)?, id),
            None => self.reword(&words, at)?,
        };
        let id = was.id;
        if let Some(date) = date {
            self.set_date(&was, result, date, at)?;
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

    // Gives the thing that was meant, as it was, and what it is now.
    fn reword(&mut self, words: &[String], at: SystemTime) -> Result<(Thing, Id)> {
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
        if thing.drawing.is_some() {
            return Err(Error::Drawing);
        } else if thing.is_set() {
            if details.is_empty() {
                return Err(Error::SetText);
            }
            self.change_details(id, &details, at)?;
        } else if details.len() > 1 {
            return Err(Error::Details);
        } else if self.with_id(Some(id), text)?.is_some() {
            // The id of a piece in it: the new text was left out.
            return Err(Error::Edit);
        } else if thing.value != *text {
            result = self.rename_thing(thing.clone(), text, at)?;
        }
        Ok((thing, result))
    }

    // `now` is another thing when two sections became one, which a date never follows.
    fn set_date(&mut self, was: &Thing, now: Id, date: Date, at: SystemTime) -> Result<()> {
        if was.id != now || !self.is_piece(now)? {
            return Err(Error::DateSection(was.value.clone()));
        }
        let thing = self.thing(now)?;
        if thing.date != Some(date) {
            let date = Some(date);
            self.change_thing(Thing { date, ..thing }, at)?;
        }
        Ok(())
    }

    // Gives what the thing is now, which is another when two sections became one.
    pub(crate) fn rename_thing(&mut self, thing: Thing, text: &str, at: SystemTime) -> Result<Id> {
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
