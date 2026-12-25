use std::collections::{BTreeSet, HashSet};
use std::time::SystemTime;

use jiff::civil::Date;

use crate::db::{id, optional_date};
use crate::{Id, Result, Things};

pub struct Entry {
    pub at: SystemTime,
    pub thing: Id,
    /// The shown id, of a piece.
    pub id: Option<String>,
    pub value: String,
    pub date: Option<Date>,
    /// The day a timeline has it on: its date, or else the day it was written.
    pub day: Option<Date>,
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
    /// What was written, all of it or only what is under a path, newest day
    /// first for as long as `keep` says yes to the day. `day_of` gives the local
    /// day of a time, for what has no date.
    pub fn timeline(
        &self,
        path: &[String],
        day_of: impl Fn(SystemTime) -> Date,
        keep: impl FnMut(Date) -> bool,
    ) -> Result<Timeline> {
        self.read(|| match path.is_empty() {
            true => self.all_by_day(day_of, keep),
            false => self.under_by_day(path, day_of, keep),
        })
    }

    fn under_by_day(
        &self,
        path: &[String],
        day_of: impl Fn(SystemTime) -> Date,
        mut keep: impl FnMut(Date) -> bool,
    ) -> Result<Timeline> {
        let mut found = Vec::new();
        for id in self.inside(path)? {
            let thing = self.thing(id)?;
            if thing.written {
                let day = thing.date.unwrap_or_else(|| day_of(id.datetime()));
                found.push((day, id));
            }
        }
        found.sort_unstable();

        let mut timeline = Timeline {
            entries: Vec::new(),
            older: false,
        };
        for (day, id) in found.into_iter().rev() {
            if !keep(day) {
                timeline.older = true;
                break;
            }
            timeline.entries.push(self.entry(id, Some(day))?);
        }
        Ok(timeline)
    }

    // Takes the later of the two indexes each time, so that it stops early.
    fn all_by_day(
        &self,
        day_of: impl Fn(SystemTime) -> Date,
        mut keep: impl FnMut(Date) -> bool,
    ) -> Result<Timeline> {
        let mut undated = self.db.prepare_cached(
            "SELECT id FROM things WHERE written AND date IS NULL ORDER BY id DESC",
        )?;
        let mut undated = undated
            .query_map([], |row| id(row, 0))?
            .map(|found| found.map(|id| (day_of(id.datetime()), id)))
            .peekable();
        let mut dated = self.db.prepare_cached(
            "SELECT id, date FROM things WHERE date IS NOT NULL ORDER BY date DESC, id DESC",
        )?;
        let mut dated = dated
            .query_map([], |row| {
                let day = optional_date(row, 1)?.unwrap_or_default();
                Ok((day, id(row, 0)?))
            })?
            .peekable();

        let mut timeline = Timeline {
            entries: Vec::new(),
            older: false,
        };
        loop {
            let from_dated = match (undated.peek(), dated.peek()) {
                (Some(Ok(one)), Some(Ok(other))) => other > one,
                (_, Some(Err(_))) => true,
                (one, _) => one.is_none(),
            };
            let next = if from_dated {
                dated.next()
            } else {
                undated.next()
            };
            let Some((day, id)) = next.transpose()? else {
                break;
            };
            if !keep(day) {
                timeline.older = true;
                break;
            }
            timeline.entries.push(self.entry(id, Some(day))?);
        }
        Ok(timeline)
    }

    // Everything below the matches of a path; for one inside a set, the set.
    fn inside(&self, path: &[String]) -> Result<BTreeSet<Id>> {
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

    pub(crate) fn entry(&self, id: Id, day: Option<Date>) -> Result<Entry> {
        Ok(Entry {
            at: id.datetime(),
            thing: id,
            id: self.shown(id)?,
            value: self.text(id)?,
            date: self.thing(id)?.date,
            day,
            above: self.above(id)?,
            places: self.places_but(id, None)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use jiff::Timestamp;
    use jiff::tz::TimeZone;

    use super::*;
    use crate::testing::owned;

    fn day_of(at: SystemTime) -> Date {
        Timestamp::try_from(at)
            .unwrap()
            .to_zoned(TimeZone::UTC)
            .date()
    }

    fn date(text: &str) -> Date {
        text.parse().unwrap()
    }

    // Written one a day from the 10th of December 2026, some dated elsewhere.
    fn log() -> Things {
        let mut things = Things::in_memory().unwrap();
        let noon: Timestamp = "2026-12-10T12:00:00Z".parse().unwrap();
        let noon = SystemTime::from(noon);
        let lines: [&[&str]; 6] = [
            &["log", "tenth"],
            &["log", "future", "date=2027-01-01"],
            &["log", "twelfth"],
            &["log", "past", "date=2025-01-01"],
            &["log", "back to the twelfth", "date=2026-12-12"],
            &["log", "fifteenth"],
        ];
        for (days, words) in (0..).zip(lines) {
            let at = noon + Duration::from_secs(86_400 * days);
            things.write(&owned(words), at).unwrap();
        }
        things
    }

    fn values(timeline: &Timeline) -> Vec<&str> {
        timeline.entries.iter().map(|e| e.value.as_str()).collect()
    }

    fn both(days: usize) -> [Timeline; 2] {
        let things = log();
        [&[][..], &["log"]].map(|path| {
            let mut seen = BTreeSet::new();
            let keep = |day: Date| {
                seen.insert(day);
                seen.len() <= days
            };
            things.timeline(&owned(path), day_of, keep).unwrap()
        })
    }

    #[test]
    fn it_is_by_the_day_it_happened_and_on_one_day_last_written_first() {
        for timeline in both(usize::MAX) {
            assert_eq!(
                values(&timeline),
                [
                    "future",
                    "fifteenth",
                    "back to the twelfth",
                    "twelfth",
                    "tenth",
                    "past"
                ]
            );
            assert_eq!(timeline.entries[0].day, Some(date("2027-01-01")));
            assert_eq!(timeline.entries[4].day, Some(date("2026-12-10")));
            assert_eq!(timeline.entries[4].date, None);
            assert!(!timeline.older);
        }
    }

    #[test]
    fn it_stops_at_the_first_day_refused() {
        for timeline in both(3) {
            assert_eq!(
                values(&timeline),
                ["future", "fifteenth", "back to the twelfth", "twelfth"]
            );
            assert!(timeline.older);
        }
    }
}
