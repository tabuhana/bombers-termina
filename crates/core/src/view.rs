use std::collections::HashSet;

use jiff::civil::Date;

use crate::{Id, Result, Things};

/// One match of a path and everything under it.
pub struct Tree {
    /// From the top down to the match.
    pub path: Vec<String>,
    pub under: Vec<Line>,
}

/// A thing as it is now: where it hangs, but for the top, and what it says.
#[derive(Debug, PartialEq, Eq)]
pub struct Shown {
    pub paths: Vec<Vec<String>>,
    /// The shown id, of a piece.
    pub id: Option<String>,
    pub value: String,
    pub date: Option<Date>,
}

pub enum Line {
    Thing {
        depth: usize,
        /// The shown id, of a piece.
        id: Option<String>,
        value: String,
        date: Option<Date>,
        /// Already open above this line, so not opened again.
        again: bool,
    },
    /// A heading over what also hangs in these places; over nothing for a
    /// section that is only linked.
    Linked {
        depth: usize,
        places: Vec<Vec<String>>,
    },
}

impl Things {
    pub fn view(&self, path: &[String]) -> Result<Vec<Tree>> {
        self.read(|| self.trees(path))
    }

    fn trees(&self, path: &[String]) -> Result<Vec<Tree>> {
        // What this view has printed: no thing is printed twice.
        let mut printed = HashSet::new();
        let mut trees = Vec::new();
        let mut pieces = Vec::new();
        for found in self.find(path)? {
            if self.is_piece(found.id)? {
                pieces.push(found);
                continue;
            }
            let mut under = Vec::new();
            if printed.insert(found.id) {
                self.ladder(&mut vec![found.id], 1, &mut printed, &mut under)?;
            }
            trees.push(Tree {
                path: self.names_of(&found.route)?,
                under,
            });
        }
        // Last, since one inside a section above is there with its id.
        for piece in pieces {
            if printed.insert(piece.id) {
                trees.push(Tree {
                    path: self.names_of(&piece.route)?,
                    under: Vec::new(),
                });
            }
        }
        Ok(trees)
    }

    // What hangs only in the last open place, then what it shares, by where else.
    fn ladder(
        &self,
        open: &mut Vec<Id>,
        depth: usize,
        printed: &mut HashSet<Id>,
        lines: &mut Vec<Line>,
    ) -> Result<()> {
        let above = open[open.len() - 1];
        let mut only = Vec::new();
        // The other places, and what hangs in just those.
        let mut shared: Vec<(Vec<Id>, Vec<Id>)> = Vec::new();
        for id in self.below(Some(above))? {
            let mut others: Vec<Id> = self.above(id)?.into_iter().flatten().collect();
            others.retain(|&other| other != above);
            others.sort();
            if others.is_empty() {
                only.push(id);
                continue;
            }
            match shared.iter_mut().find(|(places, _)| *places == others) {
                Some((_, things)) => things.push(id),
                None => shared.push((others, vec![id])),
            }
        }
        for tie in self.ties_of(above)? {
            let linked = tie.across(above);
            if !shared.iter().any(|(places, _)| places.contains(&linked)) {
                shared.push((vec![linked], Vec::new()));
            }
        }

        for id in only {
            self.rung(id, open, depth, printed, lines)?;
        }
        for (places, things) in shared {
            let places = match things.first() {
                Some(&first) => self.places_but(first, Some(above))?,
                None => vec![self.path_of(places[0])?],
            };
            lines.push(Line::Linked { depth, places });
            for id in things {
                self.rung(id, open, depth + 1, printed, lines)?;
            }
        }
        Ok(())
    }

    // One thing and what is under it. The second time, a piece is left out and a
    // section is only named.
    fn rung(
        &self,
        id: Id,
        open: &mut Vec<Id>,
        depth: usize,
        printed: &mut HashSet<Id>,
        lines: &mut Vec<Line>,
    ) -> Result<()> {
        let again = open.contains(&id);
        let first = printed.insert(id);
        let shown = self.shown(id)?;
        if !first && shown.is_some() {
            return Ok(());
        }
        lines.push(Line::Thing {
            depth,
            id: shown,
            value: self.text(id)?,
            date: self.thing(id)?.date,
            again,
        });
        // A set is all on its line.
        if first && !self.thing(id)?.is_set() {
            open.push(id);
            self.ladder(open, depth + 1, printed, lines)?;
            open.pop();
        }
        Ok(())
    }

    /// Everything at the top.
    pub fn top(&self) -> Result<Vec<Line>> {
        self.read(|| self.top_lines())
    }

    fn top_lines(&self) -> Result<Vec<Line>> {
        self.below(None)?
            .into_iter()
            .map(|id| {
                Ok(Line::Thing {
                    depth: 0,
                    id: self.shown(id)?,
                    value: self.text(id)?,
                    date: self.thing(id)?.date,
                    again: false,
                })
            })
            .collect()
    }

    pub(crate) fn as_shown(&self, id: Id) -> Result<Shown> {
        Ok(Shown {
            paths: self.places_but(id, None)?,
            id: self.shown(id)?,
            value: self.text(id)?,
            date: self.thing(id)?.date,
        })
    }

    /// The values directly under each match.
    pub fn get_under(&self, path: &[String]) -> Result<Vec<String>> {
        self.read(|| {
            let under = self.reached(path, false)?;
            under.into_iter().map(|(_, id)| self.as_typed(id)).collect()
        })
    }

    /// The values under each match, all the way down, each with how deep it is.
    pub fn get_all(&self, path: &[String]) -> Result<Vec<(usize, String)>> {
        self.read(|| {
            let under = self.reached(path, true)?;
            under
                .into_iter()
                .map(|(depth, id)| Ok((depth, self.as_typed(id)?)))
                .collect()
        })
    }

    // What is under each match and how deep, in every place it hangs. `get` doesn't
    // say where a value is from, so a section the whole path names is the only match.
    pub(crate) fn reached(&self, path: &[String], all: bool) -> Result<Vec<(usize, Id)>> {
        let matches = match self.section_at(path)? {
            Some((id, _)) => vec![id],
            None => self.find(path)?.into_iter().map(|found| found.id).collect(),
        };
        let mut opened = HashSet::new();
        let mut under = Vec::new();
        for id in matches {
            if all {
                self.cascade(id, 0, &mut opened, &mut under)?;
            } else {
                under.extend(self.below(Some(id))?.into_iter().map(|id| (0, id)));
            }
        }
        Ok(under)
    }

    // A section is opened once, so a loop ends; after that it is only named.
    pub(crate) fn cascade(
        &self,
        above: Id,
        depth: usize,
        opened: &mut HashSet<Id>,
        under: &mut Vec<(usize, Id)>,
    ) -> Result<()> {
        if !opened.insert(above) {
            return Ok(());
        }
        for id in self.below(Some(above))? {
            under.push((depth, id));
            // A set is all on its line.
            if !self.thing(id)?.is_set() {
                self.cascade(id, depth + 1, opened, under)?;
            }
        }
        Ok(())
    }
}
