use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rusqlite::{Connection, Params, Row, Transaction, TransactionBehavior};
use ulid::Generator;

use crate::{Error, Id, Link, Result, Thing};

const FORMAT: i64 = 1;
// How long a program waits for its turn to save.
const WAIT: Duration = Duration::from_secs(5);

/// Everything that was written, in one file that several programs can have open.
pub struct Things {
    pub(crate) db: Connection,
    ids: Generator,
    pub(crate) device: Id,
    /// The number the current turn's first change gets.
    pub(crate) turn: i64,
}

impl Things {
    pub fn open(file: &Path) -> Result<Self> {
        Self::on(Connection::open(file)?)
    }

    /// Kept in memory only, and gone when dropped.
    pub fn in_memory() -> Result<Self> {
        Self::on(Connection::open_in_memory()?)
    }

    fn on(db: Connection) -> Result<Self> {
        db.busy_timeout(WAIT)?;
        // Room for every statement, so that none is prepared twice.
        db.set_prepared_statement_cache_capacity(32);
        // SQLite refuses some first steps at once, without waiting, when others are at them.
        let started = Instant::now();
        loop {
            match prepare(&db) {
                Err(Error::Busy) if started.elapsed() < WAIT => {
                    thread::sleep(Duration::from_millis(5));
                }
                done => break done?,
            }
        }
        let device = db.query_row("SELECT value FROM meta WHERE name = 'device'", [], |row| {
            id(row, 0)
        })?;
        Ok(Self {
            db,
            ids: Generator::new(),
            device,
            turn: 0,
        })
    }

    /// One write's turn: others wait for theirs, and all of it is saved or none.
    pub(crate) fn save<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let done = self.in_turn(work);
        if done.is_err() && !self.db.is_autocommit() {
            // The first error is the one to report.
            let _ = self.db.execute_batch("ROLLBACK");
        }
        done
    }

    fn in_turn<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.turn = self.newest()? + 1;
        let done = work(self)?;
        self.db.execute_batch("COMMIT")?;
        Ok(done)
    }

    /// Reads that all see the same moment, whoever saves meanwhile.
    pub(crate) fn read<T>(&self, look: impl FnOnce() -> Result<T>) -> Result<T> {
        let _moment = self.db.unchecked_transaction()?;
        look()
    }

    // The number of the last change, 0 before any.
    pub(crate) fn newest(&self) -> Result<i64> {
        let mut statement = self
            .db
            .prepare_cached("SELECT ifnull(max(number), 0) FROM changes")?;
        Ok(statement.query_row([], |row| row.get(0))?)
    }

    pub(crate) fn new_id(&mut self, at: SystemTime) -> Result<Id> {
        Ok(self.ids.generate_from_datetime(at)?)
    }

    pub(crate) fn thing(&self, id: Id) -> Result<Thing> {
        let mut statement = self
            .db
            .prepare_cached("SELECT value, written FROM things WHERE id = ?1")?;
        Ok(statement.query_row([id.to_bytes()], |row| {
            Ok(Thing {
                id,
                value: row.get(0)?,
                written: row.get(1)?,
            })
        })?)
    }

    pub(crate) fn value(&self, id: Id) -> Result<String> {
        Ok(self.thing(id)?.value)
    }

    /// The ids in the first column of what a query finds.
    pub(crate) fn ids(&self, sql: &str, params: impl Params) -> Result<Vec<Id>> {
        let mut statement = self.db.prepare_cached(sql)?;
        let ids = statement
            .query_map(params, |row| id(row, 0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(ids)
    }

    /// What hangs under a place, in order.
    pub(crate) fn below(&self, above: Option<Id>) -> Result<Vec<Id>> {
        self.ids(
            "SELECT below FROM links WHERE above IS ?1 ORDER BY place",
            [above.map(|id| id.to_bytes())],
        )
    }

    /// What a thing hangs off, oldest first.
    pub(crate) fn above(&self, below: Id) -> Result<Vec<Option<Id>>> {
        let mut statement = self
            .db
            .prepare_cached("SELECT above FROM links WHERE below = ?1 ORDER BY id")?;
        let above = statement
            .query_map([below.to_bytes()], |row| optional_id(row, 0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(above)
    }

    /// The links to what hangs under a place, in order.
    pub(crate) fn links_under(&self, above: Option<Id>) -> Result<Vec<Link>> {
        self.links(
            "SELECT id, above, below, place FROM links WHERE above IS ?1 ORDER BY place",
            above,
        )
    }

    /// The links a thing hangs by, oldest first.
    pub(crate) fn links_over(&self, below: Id) -> Result<Vec<Link>> {
        self.links(
            "SELECT id, above, below, place FROM links WHERE below = ?1 ORDER BY id",
            Some(below),
        )
    }

    fn links(&self, sql: &str, end: Option<Id>) -> Result<Vec<Link>> {
        let mut statement = self.db.prepare_cached(sql)?;
        let links = statement
            .query_map([end.map(|id| id.to_bytes())], |row| {
                Ok(Link {
                    id: id(row, 0)?,
                    above: optional_id(row, 1)?,
                    below: id(row, 2)?,
                    order: id(row, 3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(links)
    }

    // The things of a name in a place, oldest first.
    pub(crate) fn named(&self, above: Option<Id>, key: &str) -> Result<Vec<Id>> {
        self.ids(
            "SELECT below FROM links WHERE above IS ?1 AND name = ?2 ORDER BY below",
            (above.map(|id| id.to_bytes()), key),
        )
    }

    pub(crate) fn holds(&self, id: Id) -> Result<bool> {
        let mut statement = self
            .db
            .prepare_cached("SELECT 1 FROM links WHERE above = ?1")?;
        Ok(statement.exists([id.to_bytes()])?)
    }

    // A piece was written, and is a set or holds nothing; else it is a section.
    pub(crate) fn is_piece(&self, id: Id) -> Result<bool> {
        let thing = self.thing(id)?;
        Ok(thing.written && (thing.is_set() || !self.holds(id)?))
    }
}

pub(crate) fn id(row: &Row, column: usize) -> rusqlite::Result<Id> {
    Ok(Id::from_bytes(row.get(column)?))
}

pub(crate) fn optional_id(row: &Row, column: usize) -> rusqlite::Result<Option<Id>> {
    Ok(row.get::<_, Option<[u8; 16]>>(column)?.map(Id::from_bytes))
}

// Makes the file ready, whether this program is the first to have it or not.
fn prepare(db: &Connection) -> Result<()> {
    let format = || db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0));
    if format()? > FORMAT {
        return Err(Error::NewerFile);
    }
    db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    db.execute_batch("PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;")?;
    if format()? == 0 {
        let turn = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
        // Another program may have made the tables while this one waited.
        if format()? == 0 {
            db.execute_batch(include_str!("schema.sql"))?;
            db.execute(
                "INSERT INTO meta (name, value) VALUES ('device', ?1)",
                [Id::new().to_bytes()],
            )?;
            db.pragma_update(None, "user_version", FORMAT)?;
        }
        turn.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    fn two(folder: &Path) -> (Things, Things) {
        let file = folder.join("termina.db");
        (Things::open(&file).unwrap(), Things::open(&file).unwrap())
    }

    #[test]
    fn a_newer_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("termina.db");
        let things = Things::open(&file).unwrap();
        things.db.pragma_update(None, "user_version", 2).unwrap();
        drop(things);

        assert!(matches!(Things::open(&file), Err(Error::NewerFile)));
    }

    #[test]
    fn a_turn_held_too_long_saves_nothing_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let (mut holder, mut waiter) = two(dir.path());
        waiter.db.busy_timeout(Duration::from_millis(50)).unwrap();

        let error = holder
            .save(|_| Ok(waiter.write(&owned(&["a", "x"]), SystemTime::now())))
            .unwrap()
            .unwrap_err();

        assert_eq!(
            error.to_string(),
            "another program has been saving for too long; nothing was saved"
        );
        assert!(holder.changes_since(0).unwrap().is_empty());
    }

    #[test]
    fn a_read_keeps_its_moment_while_another_saves() {
        let dir = tempfile::tempdir().unwrap();
        let (reader, mut writer) = two(dir.path());
        writer
            .write(&owned(&["a", "x"]), SystemTime::now())
            .unwrap();

        reader
            .read(|| {
                let before = reader.newest()?;
                writer.write(&owned(&["b", "y"]), SystemTime::now())?;
                assert_eq!(reader.newest()?, before);
                assert_eq!(reader.below(None)?.len(), 1);
                Ok(())
            })
            .unwrap();

        assert_eq!(reader.below(None).unwrap().len(), 2);
    }
}
