use crate::{Id, Result, Things};

/// One match of a path and everything under it.
pub struct Tree {
    /// From the top down to the match.
    pub path: Vec<String>,
    /// The other places it hangs in.
    pub also: Vec<Vec<String>>,
    pub under: Vec<Line>,
}

pub struct Line {
    pub depth: usize,
    /// The shown id, of a piece.
    pub id: Option<String>,
    pub value: String,
    pub also: Vec<Vec<String>>,
    /// Already open above this line, so not opened again.
    pub again: bool,
}

impl Things {
    pub fn view(&self, path: &[String]) -> Result<Vec<Tree>> {
        self.read(|| self.trees(path))
    }

    fn trees(&self, path: &[String]) -> Result<Vec<Tree>> {
        self.find(path)?
            .into_iter()
            .map(|found| {
                let parent = found.route.iter().rev().nth(1).copied();
                let mut under = Vec::new();
                self.ladder(&mut vec![found.id], &mut under)?;
                Ok(Tree {
                    path: self.names_of(&found.route)?,
                    also: self.places(found.id, parent)?,
                    under,
                })
            })
            .collect()
    }

    fn ladder(&self, open: &mut Vec<Id>, lines: &mut Vec<Line>) -> Result<()> {
        let above = open.last().copied();
        for id in self.below(above)? {
            let again = open.contains(&id);
            lines.push(Line {
                depth: open.len(),
                id: self.shown(id)?,
                value: self.text(id)?,
                also: if again {
                    Vec::new()
                } else {
                    self.places(id, above)?
                },
                again,
            });
            // A set is all on its line.
            if !again && !self.thing(id)?.is_set() {
                open.push(id);
                self.ladder(open, lines)?;
                open.pop();
            }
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
                Ok(Line {
                    depth: 0,
                    id: self.shown(id)?,
                    value: self.text(id)?,
                    also: Vec::new(),
                    again: false,
                })
            })
            .collect()
    }

    /// The values directly under each match.
    pub fn get_under(&self, path: &[String]) -> Result<Vec<String>> {
        self.read(|| self.values_under(path))
    }

    fn values_under(&self, path: &[String]) -> Result<Vec<String>> {
        let mut values = Vec::new();
        for found in self.find(path)? {
            for id in self.below(Some(found.id))? {
                values.push(self.as_typed(id)?);
            }
        }
        Ok(values)
    }
}
