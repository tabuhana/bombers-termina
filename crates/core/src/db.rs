use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use jiff::civil::Date;
use rusqlite::types::Type;
use rusqlite::{Connection, Params, Row, Transaction, TransactionBehavior};
use ulid::Generator;

use crate::undo::Done;
use crate::{Error, Id, Link, Result, Thing};

const FORMAT: i64 = 5;
// What format 2 added to a format 1 file.
const TURNS: &str = "CREATE TABLE turns (
    number INTEGER PRIMARY KEY,
    did INTEGER NOT NULL,
    thing BLOB NOT NULL,
    undoes INTEGER
) STRICT";
// What format 3 added, as schema.sql has it.
const TIES: &str = "
    CREATE TABLE ties (
        id BLOB PRIMARY KEY,
        one BLOB NOT NULL REFERENCES things,
        other BLOB NOT NULL REFERENCES things,
        CHECK (one < other)
    ) STRICT, WITHOUT ROWID;
    CREATE UNIQUE INDEX ties_one ON ties (one, other);
    CREATE UNIQUE INDEX ties_other ON ties (other, one);
    ALTER TABLE changes ADD COLUMN one BLOB;
    ALTER TABLE changes ADD COLUMN other BLOB;
";
// What format 4 added.
const DATES: &str = "
    ALTER TABLE things ADD COLUMN date TEXT;
    ALTER TABLE changes ADD COLUMN date TEXT;
    DROP INDEX things_written;
    CREATE INDEX things_undated ON things (id) WHERE written AND date IS NULL;
    CREATE INDEX things_dated ON things (date, id) WHERE date IS NOT NULL;
";
// What format 5 added.
const DRAWINGS: &str = "
    ALTER TABLE things ADD COLUMN drawing BLOB;
    ALTER TABLE changes ADD COLUMN drawing BLOB;
    CREATE TABLE drawings (
        hash BLOB PRIMARY KEY,
        size INTEGER NOT NULL,
        parts BLOB NOT NULL
    ) STRICT;
    CREATE TABLE drawing_parts (
        hash BLOB PRIMARY KEY,
        bytes BLOB NOT NULL
    ) STRICT;
";
// How long a program waits for its turn to save.
const WAIT: Duration = Duration::from_secs(5);

/// Everything that was written, in one file that several programs can have open.
pub struct Things {
    pub(crate) db: Connection,
    ids: Generator,
    pub(crate) device: Id,
    /// The number the current turn's first change gets.
    pub(crate) turn: i64,
    /// When what a program adds was written, if that wasn't now.
    pub(crate) written: Option<SystemTime>,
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
        db.set_prepared_statement_cache_capacity(64);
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
            written: None,
        })
    }

    /// One write's turn: others wait for theirs, and all of it is saved or none.
    /// The work has to say what it did, which `undo` goes by.
    pub(crate) fn save<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<(T, Done)>,
    ) -> Result<T> {
        self.hold(|things| {
            let (saved, done) = work(things)?;
            things.keep(&done)?;
            Ok(saved)
        })
    }

    /// Looks while nobody is saving.
    pub(crate) fn settled<T>(&mut self, look: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        self.hold(|things| look(things))
    }

    pub(crate) fn hold<T, E: From<Error>>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        self.db
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(Error::from)?;
        let done = self.in_turn(work);
        if done.is_err() && !self.db.is_autocommit() {
            // The first error is the one to report.
            let _ = self.db.execute_batch("ROLLBACK");
        }
        done
    }

    fn in_turn<T, E: From<Error>>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        self.turn = self.newest()? + 1;
        let done = work(self)?;
        self.db.execute_batch("COMMIT").map_err(Error::from)?;
        Ok(done)
    }

    /// Reads that all see the same moment, whoever saves meanwhile. In a turn they
    /// do already.
    pub(crate) fn read<T>(&self, look: impl FnOnce() -> Result<T>) -> Result<T> {
        if !self.db.is_autocommit() {
            return look();
        }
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

    // A thing's id has the time it was written.
    pub(crate) fn new_thing_id(&mut self, at: SystemTime) -> Result<Id> {
        match self.written {
            Some(written) => Ok(Id::from_datetime(written)),
            None => self.new_id(at),
        }
    }

    pub(crate) fn has(&self, id: Id) -> Result<bool> {
        let mut statement = self
            .db
            .prepare_cached("SELECT 1 FROM things WHERE id = ?1")?;
        Ok(statement.exists([id.to_bytes()])?)
    }

    pub(crate) fn thing(&self, id: Id) -> Result<Thing> {
        let mut statement = self
            .db
            .prepare_cached("SELECT value, written, date, drawing FROM things WHERE id = ?1")?;
        Ok(statement.query_row([id.to_bytes()], |row| {
            Ok(Thing {
                id,
                value: row.get(0)?,
                written: row.get(1)?,
                date: optional_date(row, 2)?,
                drawing: row.get(3)?,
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

    // A piece was written, and is a set, or holds nothing and is linked to
    // nothing; else it is a section.
    pub(crate) fn is_piece(&self, id: Id) -> Result<bool> {
        let thing = self.thing(id)?;
        Ok(thing.written && (thing.is_set() || !self.holds(id)? && self.ties_of(id)?.is_empty()))
    }
}

pub(crate) fn id(row: &Row, column: usize) -> rusqlite::Result<Id> {
    Ok(Id::from_bytes(row.get(column)?))
}

pub(crate) fn optional_id(row: &Row, column: usize) -> rusqlite::Result<Option<Id>> {
    Ok(row.get::<_, Option<[u8; 16]>>(column)?.map(Id::from_bytes))
}

pub(crate) fn optional_date(row: &Row, column: usize) -> rusqlite::Result<Option<Date>> {
    let Some(text) = row.get::<_, Option<String>>(column)? else {
        return Ok(None);
    };
    text.parse::<Date>().map(Some).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(error))
    })
}

// Makes the file ready, whether this program is the first to have it or not.
fn prepare(db: &Connection) -> Result<()> {
    let format = || db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0));
    if format()? > FORMAT {
        return Err(Error::NewerFile);
    }
    db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    db.execute_batch("PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON;")?;
    if format()? < FORMAT {
        let turn = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
        // Another program may have made the tables while this one waited.
        match format()? {
            0 => {
                db.execute_batch(include_str!("schema.sql"))?;
                db.execute(
                    "INSERT INTO meta (name, value) VALUES ('device', ?1)",
                    [Id::new().to_bytes()],
                )?;
            }
            old @ 1..=4 => {
                if old == 1 {
                    db.execute_batch(TURNS)?;
                }
                if old < 3 {
                    db.execute_batch(TIES)?;
                }
                if old < 4 {
                    db.execute_batch(DATES)?;
                }
                db.execute_batch(DRAWINGS)?;
            }
            _ => return Ok(()),
        }
        db.pragma_update(None, "user_version", FORMAT)?;
        turn.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{owned, saved};
    use crate::{Did, Order, Spot};

    fn two(folder: &Path) -> (Things, Things) {
        let file = folder.join("termina.db");
        (Things::open(&file).unwrap(), Things::open(&file).unwrap())
    }

    #[test]
    fn a_newer_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("termina.db");
        let things = Things::open(&file).unwrap();
        things
            .db
            .pragma_update(None, "user_version", FORMAT + 1)
            .unwrap();
        drop(things);

        assert!(matches!(Things::open(&file), Err(Error::NewerFile)));
    }

    #[test]
    fn a_turn_held_too_long_saves_nothing_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let (mut holder, mut waiter) = two(dir.path());
        waiter.db.busy_timeout(Duration::from_millis(50)).unwrap();

        let error = holder
            .settled(|_| Ok(waiter.write(&owned(&["a", "x"]), SystemTime::now())))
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

    // The tables as format 1 made them, with `garden > roses` in them.
    const FORMAT_1: &str = "
        CREATE TABLE meta (name TEXT PRIMARY KEY, value ANY NOT NULL) STRICT, WITHOUT ROWID;
        CREATE TABLE things (
            id BLOB PRIMARY KEY,
            value TEXT NOT NULL,
            name TEXT NOT NULL,
            written INTEGER NOT NULL
        ) STRICT, WITHOUT ROWID;
        CREATE INDEX things_named ON things (name);
        CREATE INDEX things_written ON things (id) WHERE written;
        CREATE TABLE links (
            id BLOB PRIMARY KEY,
            above BLOB REFERENCES things,
            below BLOB NOT NULL REFERENCES things,
            name TEXT NOT NULL,
            place BLOB NOT NULL
        ) STRICT, WITHOUT ROWID;
        CREATE INDEX links_under ON links (above, place, below);
        CREATE INDEX links_named ON links (above, name, below);
        CREATE INDEX links_over ON links (below, id, above);
        CREATE TABLE words (
            word TEXT,
            thing BLOB REFERENCES things,
            PRIMARY KEY (word, thing)
        ) STRICT, WITHOUT ROWID;
        CREATE INDEX words_of ON words (thing);
        CREATE TABLE changes (
            number INTEGER PRIMARY KEY,
            turn INTEGER NOT NULL,
            at INTEGER NOT NULL,
            device BLOB NOT NULL,
            what INTEGER NOT NULL CHECK (what BETWEEN 0 AND 2),
            record BLOB NOT NULL,
            value TEXT,
            written INTEGER,
            above BLOB,
            below BLOB,
            place BLOB
        ) STRICT;
        CREATE INDEX changes_of ON changes (record);
        INSERT INTO meta VALUES ('device', x'000000000000000000000000000000ff');
        INSERT INTO things VALUES
            (x'00000000000000000000000000000001', 'garden', 'garden', 0),
            (x'00000000000000000000000000000002', 'roses', 'roses', 1);
        INSERT INTO links VALUES
            (x'00000000000000000000000000000003', NULL,
             x'00000000000000000000000000000001', 'garden',
             x'00000000000000000000000000000003'),
            (x'00000000000000000000000000000004', x'00000000000000000000000000000001',
             x'00000000000000000000000000000002', 'roses',
             x'00000000000000000000000000000004');
        INSERT INTO words VALUES
            ('garden', x'00000000000000000000000000000001'),
            ('roses', x'00000000000000000000000000000002');
        INSERT INTO changes
            (turn, at, device, what, record, value, written, above, below, place)
        VALUES
            (1, 0, x'000000000000000000000000000000ff', 0,
             x'00000000000000000000000000000001', 'garden', 0, NULL, NULL, NULL),
            (1, 0, x'000000000000000000000000000000ff', 0,
             x'00000000000000000000000000000003', NULL, NULL, NULL,
             x'00000000000000000000000000000001', x'00000000000000000000000000000003'),
            (1, 0, x'000000000000000000000000000000ff', 0,
             x'00000000000000000000000000000002', 'roses', 1, NULL, NULL, NULL),
            (1, 0, x'000000000000000000000000000000ff', 0,
             x'00000000000000000000000000000004', NULL, NULL,
             x'00000000000000000000000000000001', x'00000000000000000000000000000002',
             x'00000000000000000000000000000004');
        PRAGMA user_version = 1;
    ";

    fn format_1(folder: &Path) -> std::path::PathBuf {
        let file = folder.join("termina.db");
        let db = Connection::open(&file).unwrap();
        db.execute_batch(FORMAT_1).unwrap();
        file
    }

    #[test]
    fn a_format_1_file_keeps_everything_and_can_undo_from_then_on() {
        let dir = tempfile::tempdir().unwrap();
        let file = format_1(dir.path());
        let mut things = Things::open(&file).unwrap();
        let format: i64 = things
            .db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(format, FORMAT);
        let before = saved(&things);
        assert_eq!(before.len(), 6);
        assert_eq!(things.changes_since(0).unwrap().len(), 4);
        assert!(things.undo(SystemTime::now()).unwrap().is_none());

        let words = owned(&["garden", "000002", "lilies"]);
        things.edit(&words, SystemTime::now()).unwrap();
        assert!(things.undo(SystemTime::now()).unwrap().is_some());

        assert_eq!(saved(&things), before);
        assert!(things.undo(SystemTime::now()).unwrap().is_none());
    }

    // Takes back what format 4 added.
    const UNDATE: &str = "
        DROP INDEX things_undated;
        DROP INDEX things_dated;
        ALTER TABLE things DROP COLUMN date;
        ALTER TABLE changes DROP COLUMN date;
        CREATE INDEX things_written ON things (id) WHERE written;
    ";
    const UNDRAW: &str = "
        DROP TABLE drawings;
        DROP TABLE drawing_parts;
        ALTER TABLE things DROP COLUMN drawing;
        ALTER TABLE changes DROP COLUMN drawing;
    ";

    // The tables and indexes, spacing aside.
    fn shape(things: &Things) -> Vec<String> {
        let mut statement = things
            .db
            .prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name")
            .unwrap();
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|sql| sql.unwrap().split_whitespace().collect())
            .collect()
    }

    #[test]
    fn a_format_3_file_keeps_every_row_and_can_take_a_date() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("termina.db");
        let mut things = Things::open(&file).unwrap();
        let now = SystemTime::now();
        for words in [
            &["garden", "roses"][..],
            &["spending", "date=books", "amount=1"],
            &["garden", "+", "spending"],
        ] {
            let words = owned(words);
            // Format 3 knew `date` as a detail like any other.
            if words.iter().any(|word| word.starts_with("date=")) {
                things
                    .save(|things| {
                        let place = things.walk(&words[..1], &mut Vec::new(), now)?;
                        let details = [("date", "books"), ("amount", "1")];
                        let (_, set) =
                            things.put_set(vec![place], &details, None, Vec::new(), now)?;
                        Ok(((), Done::of(Did::Write, set)))
                    })
                    .unwrap();
            } else {
                things.write(&words, now).unwrap();
            }
        }
        let rows = saved(&things);
        let changes = things.changes_since(0).unwrap();
        things.db.execute_batch(UNDRAW).unwrap();
        things.db.execute_batch(UNDATE).unwrap();
        things.db.execute_batch("PRAGMA user_version = 3;").unwrap();
        drop(things);

        let mut things = Things::open(&file).unwrap();
        assert_eq!(saved(&things), rows);
        assert_eq!(things.changes_since(0).unwrap(), changes);
        let words = owned(&["garden", "lilies", "date=2026-12-12"]);
        things.write(&words, now).unwrap();
        assert_eq!(things.search("2026-12-12").unwrap().len(), 1);
        assert_eq!(shape(&things), shape(&Things::in_memory().unwrap()));
    }

    #[test]
    fn a_format_4_file_keeps_every_row_and_can_take_a_drawing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("termina.db");
        let mut things = Things::open(&file).unwrap();
        let now = SystemTime::now();
        for words in [
            &["garden", "roses", "date=2026-12-12"][..],
            &["spending", "shop=books", "amount=1"],
            &["garden", "+", "spending"],
        ] {
            things.write(&owned(words), now).unwrap();
        }
        let rows = saved(&things);
        let changes = things.changes_since(0).unwrap();
        things.db.execute_batch(UNDRAW).unwrap();
        things.db.execute_batch("PRAGMA user_version = 4;").unwrap();
        drop(things);

        let mut things = Things::open(&file).unwrap();
        assert_eq!(saved(&things), rows);
        assert_eq!(things.changes_since(0).unwrap(), changes);
        assert_eq!(shape(&things), shape(&Things::in_memory().unwrap()));
        let garden = things.section_id(&["garden"]).unwrap();
        let spot = Spot {
            above: garden,
            order: Order::Last,
        };
        let drawn = things.change(now, |turn| turn.add_drawing(spot, b"lines"));
        assert_eq!(things.drawing(drawn.unwrap()).unwrap(), b"lines");
        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), rows);
    }

    #[test]
    fn a_carried_file_has_the_tables_of_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let things = Things::open(&format_1(dir.path())).unwrap();

        assert_eq!(shape(&things), shape(&Things::in_memory().unwrap()));
    }

    #[test]
    fn a_format_2_file_keeps_everything_and_its_turns_still_undo() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("termina.db");
        let mut things = Things::open(&file).unwrap();
        let now = SystemTime::now();
        things.write(&owned(&["garden", "roses"]), now).unwrap();
        let before = saved(&things);
        things.write(&owned(&["kitchen", "pan"]), now).unwrap();
        let after = saved(&things);
        let changes = things.changes_since(0).unwrap();
        things
            .db
            .execute_batch(
                "DROP TABLE ties;
                 ALTER TABLE changes DROP COLUMN one;
                 ALTER TABLE changes DROP COLUMN other;",
            )
            .unwrap();
        things.db.execute_batch(UNDRAW).unwrap();
        things.db.execute_batch(UNDATE).unwrap();
        things.db.execute_batch("PRAGMA user_version = 2;").unwrap();
        drop(things);

        let mut things = Things::open(&file).unwrap();
        assert_eq!(saved(&things), after);
        assert_eq!(things.changes_since(0).unwrap(), changes);
        assert!(things.undo(now).unwrap().is_some());

        assert_eq!(saved(&things), before);
    }

    #[test]
    fn many_can_open_a_format_1_file_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = format_1(dir.path());

        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| Things::open(&file).unwrap());
            }
        });

        let things = Things::open(&file).unwrap();
        assert_eq!(saved(&things).len(), 6);
    }
}
