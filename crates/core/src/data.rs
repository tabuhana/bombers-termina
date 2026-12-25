// What `get` finds with all that is known of it, for other programs.

use std::time::SystemTime;

use jiff::civil::Date;

use crate::ids::short_id;
use crate::{Id, Result, Things};

#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    /// Under the last row before it that is one less deep.
    pub depth: usize,
    /// The same in every place it hangs.
    pub thing: Id,
    pub data: Data,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Data {
    Section(String),
    /// A piece, or a value inside a set, which has the set's id and day.
    Piece {
        id: String,
        /// Its date, or else the day it was written.
        day: Date,
        said: Said,
    },
    Drawing {
        id: String,
        day: Date,
        bytes: usize,
    },
}

/// What a piece says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Text(String),
    /// Each name of a set once, with its values.
    Details(Vec<(String, Vec<String>)>),
}

impl Things {
    /// What is under each match, all the way down with `all`. `day_of` gives the
    /// local day of a time, for what has no date.
    pub fn data(
        &self,
        path: &[String],
        all: bool,
        day_of: impl Fn(SystemTime) -> Date,
    ) -> Result<Vec<Row>> {
        self.read(|| {
            self.reached(path, all)?
                .into_iter()
                .map(|(depth, id)| {
                    Ok(Row {
                        depth,
                        thing: id,
                        data: self.datum(id, &day_of)?,
                    })
                })
                .collect()
        })
    }

    fn datum(&self, id: Id, day_of: impl Fn(SystemTime) -> Date) -> Result<Data> {
        let whole = self.whole(id)?;
        if whole == id && !self.is_piece(id)? {
            return Ok(Data::Section(self.value(id)?));
        }
        let date = self.thing(whole)?.date;
        let day = date.unwrap_or_else(|| day_of(whole.datetime()));
        let thing = self.thing(id)?;
        if let Some(drawing) = thing.drawing {
            return Ok(Data::Drawing {
                id: short_id(whole),
                day,
                bytes: self.drawing_size(drawing)?,
            });
        }
        let said = match thing.is_set() {
            true => Said::Details(self.by_name(id)?),
            false => Said::Text(thing.value),
        };
        Ok(Data::Piece {
            id: short_id(whole),
            day,
            said,
        })
    }

    pub(crate) fn by_name(&self, set: Id) -> Result<Vec<(String, Vec<String>)>> {
        let mut names: Vec<(String, Vec<String>)> = Vec::new();
        // The values of one name come one after the other.
        for (name, value) in self.details(set)? {
            match names.last_mut() {
                Some((last, values)) if *last == name => values.push(value),
                _ => names.push((name, vec![value])),
            }
        }
        Ok(names)
    }
}
