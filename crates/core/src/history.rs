use std::time::{Duration, UNIX_EPOCH};

use rusqlite::{Params, Row};

use crate::db::{id, optional_date, optional_id};
use crate::{Change, Id, Link, Result, Thing, Things, Tie, Version, What};

impl Things {
    /// Which file this is: every change made in it carries this.
    pub fn device(&self) -> Id {
        self.device
    }

    /// The number of the last change, where a `watch` starts from.
    pub fn last_change(&self) -> Result<u64> {
        Ok(self.newest()? as u64)
    }

    /// Every change after the one with this number, in order.
    pub fn changes_since(&self, number: u64) -> Result<Vec<Change>> {
        self.changes(
            "SELECT number, turn, at, device, what, record, value, written, above, below, place, one, other,
                 date, drawing
             FROM changes WHERE number > ?1 ORDER BY number",
            [i64::try_from(number).unwrap_or(i64::MAX)],
        )
    }

    /// Every change to one thing or link, oldest first.
    pub fn history_of(&self, record: Id) -> Result<Vec<Change>> {
        self.changes(
            "SELECT number, turn, at, device, what, record, value, written, above, below, place, one, other,
                 date, drawing
             FROM changes WHERE record = ?1 ORDER BY number",
            [record.to_bytes()],
        )
    }

    // One turn's changes, the last first. They end where the next turn starts.
    pub(crate) fn turn_backwards(&self, turn: i64) -> Result<Vec<Change>> {
        self.changes(
            "SELECT number, turn, at, device, what, record, value, written, above, below, place, one, other,
                 date, drawing
             FROM changes
             WHERE number >= ?1 AND turn = ?1 AND number < ifnull(
                 (SELECT min(number) FROM turns WHERE number > ?1), 9223372036854775807)
             ORDER BY number DESC",
            [turn],
        )
    }

    // A record as it was before the change with this number.
    pub(crate) fn version_before(&self, record: Id, number: u64) -> Result<Version> {
        let mut statement = self.db.prepare_cached(
            "SELECT number, turn, at, device, what, record, value, written, above, below, place, one, other,
                 date, drawing
             FROM changes WHERE record = ?1 AND number < ?2 ORDER BY number DESC LIMIT 1",
        )?;
        let before = statement.query_row((record.to_bytes(), number as i64), change)?;
        Ok(before.version)
    }

    fn changes(&self, sql: &str, params: impl Params) -> Result<Vec<Change>> {
        let mut statement = self.db.prepare_cached(sql)?;
        let changes = statement
            .query_map(params, change)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(changes)
    }
}

fn change(row: &Row) -> rusqlite::Result<Change> {
    let record = id(row, 5)?;
    // Only a thing has a value, and only a tie has `one`.
    let version = match (row.get::<_, Option<String>>(6)?, optional_id(row, 11)?) {
        (Some(value), _) => Version::Thing(Thing {
            id: record,
            value,
            written: row.get(7)?,
            date: optional_date(row, 13)?,
            drawing: row.get(14)?,
        }),
        (None, Some(one)) => Version::Tie(Tie {
            id: record,
            one,
            other: id(row, 12)?,
        }),
        (None, None) => Version::Link(Link {
            id: record,
            above: optional_id(row, 8)?,
            below: id(row, 9)?,
            order: id(row, 10)?,
        }),
    };
    Ok(Change {
        number: row.get::<_, i64>(0)? as u64,
        turn: row.get::<_, i64>(1)? as u64,
        at: UNIX_EPOCH + Duration::from_millis(row.get::<_, i64>(2)? as u64),
        device: id(row, 3)?,
        what: match row.get::<_, i64>(4)? {
            0 => What::Made,
            1 => What::Changed,
            _ => What::Deleted,
        },
        version,
    })
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use crate::{Things, Version, What};

    fn write(things: &mut Things, words: &[&str]) {
        let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
        things.write(&words, SystemTime::now()).unwrap();
    }

    fn since(things: &Things, number: u64) -> Vec<(What, String)> {
        things
            .changes_since(number)
            .unwrap()
            .into_iter()
            .map(|change| {
                let name = match change.version {
                    Version::Thing(thing) => thing.value,
                    Version::Link(_) => "link".to_string(),
                    Version::Tie(_) => "tie".to_string(),
                };
                (change.what, name)
            })
            .collect()
    }

    #[test]
    fn every_thing_and_link_made_is_logged_with_number_and_device() {
        let mut things = Things::in_memory().unwrap();
        write(&mut things, &["workout", "reps", "12"]);

        let made = |name: &str| (What::Made, name.to_string());
        assert_eq!(
            since(&things, 0),
            [
                made("workout"),
                made("link"),
                made("reps"),
                made("link"),
                made("12"),
                made("link"),
            ]
        );
        let changes = things.changes_since(0).unwrap();
        let numbers: Vec<u64> = changes.iter().map(|change| change.number).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5, 6]);
        let device = things.device();
        assert!(changes.iter().all(|change| change.device == device));
        let first = changes[0].version.id();
        assert_eq!(things.history_of(first).unwrap(), &changes[..1]);
        assert_eq!(things.last_change().unwrap(), 6);
    }

    #[test]
    fn all_that_one_write_did_shares_its_turn() {
        let mut things = Things::in_memory().unwrap();
        write(&mut things, &["workout", "12"]);
        write(&mut things, &["workout", "14"]);

        let turns: Vec<u64> = things
            .changes_since(0)
            .unwrap()
            .iter()
            .map(|change| change.turn)
            .collect();
        assert_eq!(turns, [1, 1, 1, 1, 5, 5]);
    }

    #[test]
    fn what_writes_nothing_logs_nothing() {
        let mut things = Things::in_memory().unwrap();
        write(&mut things, &["workout", "reps", "12"]);

        write(&mut things, &["workout", "reps"]);

        assert!(since(&things, 6).is_empty());
    }
}
