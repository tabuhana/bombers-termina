// The only place things and links change, so that no change goes unrecorded.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;

use crate::names::{key, words};
use crate::{Id, Link, Result, Thing, Things, Version, What};

impl Things {
    pub(crate) fn add_thing(&mut self, value: &str, written: bool, at: SystemTime) -> Result<Id> {
        let id = self.new_id(at)?;
        self.db
            .prepare_cached(
                "INSERT INTO things (id, value, name, written) VALUES (?1, ?2, ?3, ?4)",
            )?
            .execute(params![id.to_bytes(), value, key(value), written])?;
        for word in words(value) {
            self.db
                .prepare_cached("INSERT OR IGNORE INTO words (word, thing) VALUES (?1, ?2)")?
                .execute(params![word, id.to_bytes()])?;
        }
        let thing = Thing {
            id,
            value: value.to_string(),
            written,
        };
        self.log(What::Made, &Version::Thing(thing), at)?;
        Ok(id)
    }

    /// The thing must hang nowhere and hold nothing by now.
    pub(crate) fn remove_thing(&mut self, id: Id, at: SystemTime) -> Result<()> {
        let thing = self.thing(id)?;
        self.db
            .prepare_cached("DELETE FROM words WHERE thing = ?1")?
            .execute([id.to_bytes()])?;
        self.db
            .prepare_cached("DELETE FROM things WHERE id = ?1")?
            .execute([id.to_bytes()])?;
        self.log(What::Deleted, &Version::Thing(thing), at)
    }

    pub(crate) fn add_link(&mut self, above: Option<Id>, below: Id, at: SystemTime) -> Result<()> {
        let id = self.new_id(at)?;
        let link = Link {
            id,
            above,
            below,
            order: id,
        };
        self.db
            .prepare_cached(
                "INSERT INTO links (id, above, below, name, place)
                 VALUES (?1, ?2, ?3, (SELECT name FROM things WHERE id = ?3), ?4)",
            )?
            .execute(params![
                id.to_bytes(),
                above.map(|id| id.to_bytes()),
                below.to_bytes(),
                id.to_bytes()
            ])?;
        self.log(What::Made, &Version::Link(link), at)
    }

    pub(crate) fn change_link(&mut self, link: Link, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached(
                "UPDATE links SET above = ?2, below = ?3, place = ?4,
                 name = (SELECT name FROM things WHERE id = ?3) WHERE id = ?1",
            )?
            .execute(params![
                link.id.to_bytes(),
                link.above.map(|id| id.to_bytes()),
                link.below.to_bytes(),
                link.order.to_bytes()
            ])?;
        self.log(What::Changed, &Version::Link(link), at)
    }

    pub(crate) fn remove_link(&mut self, link: Link, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached("DELETE FROM links WHERE id = ?1")?
            .execute([link.id.to_bytes()])?;
        self.log(What::Deleted, &Version::Link(link), at)
    }

    // A deleted record is logged as it last was.
    fn log(&self, what: What, version: &Version, at: SystemTime) -> Result<()> {
        let (thing, link) = match version {
            Version::Thing(thing) => (Some(thing), None),
            Version::Link(link) => (None, Some(link)),
        };
        let at = at.duration_since(UNIX_EPOCH).unwrap_or_default();
        self.db
            .prepare_cached(
                "INSERT INTO changes
                 (turn, at, device, what, record, value, written, above, below, place)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?
            .execute(params![
                self.turn,
                at.as_millis() as i64,
                self.device.to_bytes(),
                what as i64,
                version.id().to_bytes(),
                thing.map(|thing| &thing.value),
                thing.map(|thing| thing.written),
                link.and_then(|link| link.above).map(|id| id.to_bytes()),
                link.map(|link| link.below.to_bytes()),
                link.map(|link| link.order.to_bytes()),
            ])?;
        Ok(())
    }
}
