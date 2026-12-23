use std::collections::{BTreeSet, HashSet};
use std::time::SystemTime;

use crate::db::id;
use crate::{Id, Result, Things};

pub struct Entry {
    pub at: SystemTime,
    /// The shown id, of a piece.
    pub id: Option<String>,
    pub value: String,
    /// What it hangs off; the same for neighbours in the same place.
    pub above: Vec<Option<Id>>,
    /// The paths of those places; none for a thing that is only at the top.
    pub places: Vec<Vec<String>>,
}

pub struct Timeline {
    /// Newest first.
    pub entries: Vec<Entry>,
    /// There is more than what was kept.
    pub older: bool,
}

impl Things {
    /// What was written, all of it or only what is under a path, newest first
    /// for as long as `keep` says yes to when it was written.
    pub fn timeline(
        &self,
        path: &[String],
        keep: impl FnMut(SystemTime) -> bool,
    ) -> Result<Timeline> {
        self.read(|| self.written(path, keep))
    }

    fn written(
        &self,
        path: &[String],
        mut keep: impl FnMut(SystemTime) -> bool,
    ) -> Result<Timeline> {
        let mut timeline = Timeline {
            entries: Vec::new(),
            older: false,
        };
        if !path.is_empty() {
            for id in self.under(path)?.into_iter().rev() {
                if !self.thing(id)?.written {
                    continue;
                }
                if !keep(id.datetime()) {
                    timeline.older = true;
                    break;
                }
                timeline.entries.push(self.entry(id)?);
            }
            return Ok(timeline);
        }

        let mut newest = self
            .db
            .prepare_cached("SELECT id FROM things WHERE written ORDER BY id DESC")?;
        let mut rows = newest.query([])?;
        while let Some(row) = rows.next()? {
            let id = id(row, 0)?;
            if !keep(id.datetime()) {
                timeline.older = true;
                break;
            }
            timeline.entries.push(self.entry(id)?);
        }
        Ok(timeline)
    }

    // Everything below the matches of a path; for one inside a set, the set.
    fn under(&self, path: &[String]) -> Result<BTreeSet<Id>> {
        let mut open = Vec::new();
        let mut under = BTreeSet::new();
        for found in self.find(path)? {
            let whole = self.whole(found.id)?;
            if whole == found.id {
                open.push(whole);
            } else {
                under.insert(whole);
            }
        }
        let mut walked: HashSet<Id> = HashSet::new();
        while let Some(above) = open.pop() {
            if !walked.insert(above) {
                continue;
            }
            for id in self.below(Some(above))? {
                under.insert(id);
                open.push(id);
            }
        }
        Ok(under)
    }

    pub(crate) fn entry(&self, id: Id) -> Result<Entry> {
        Ok(Entry {
            at: id.datetime(),
            id: self.shown(id)?,
            value: self.text(id)?,
            above: self.above(id)?,
            places: self.places(id, None)?,
        })
    }
}
