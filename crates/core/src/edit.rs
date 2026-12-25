// The only place things, links and ties change, so that no change goes unrecorded.

use std::time::{SystemTime, UNIX_EPOCH};

use jiff::civil::Date;
use rusqlite::params;

use crate::names::{key, words};
use crate::{Id, Link, Result, Thing, Things, Tie, Version, What};

impl Things {
    pub(crate) fn add_thing(
        &mut self,
        value: &str,
        written: bool,
        date: Option<Date>,
        at: SystemTime,
    ) -> Result<Id> {
        let id = self.new_thing_id(at)?;
        let thing = Thing {
            id,
            value: value.to_string(),
            written,
            date,
            drawing: None,
        };
        self.put_thing(thing, at)?;
        Ok(id)
    }

    /// With the id it has, which is how a deleted thing comes back.
    pub(crate) fn put_thing(&mut self, thing: Thing, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached(
                "INSERT INTO things (id, value, name, written, date, drawing)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?
            .execute(params![
                thing.id.to_bytes(),
                thing.value,
                key(&thing.value),
                thing.written,
                thing.date.map(|date| date.to_string()),
                thing.drawing
            ])?;
        self.add_words(&thing)?;
        self.log(What::Made, &Version::Thing(thing), at)
    }

    /// The thing keeps its id and places; its words and the name on its links follow.
    pub(crate) fn change_thing(&mut self, thing: Thing, at: SystemTime) -> Result<()> {
        let name = key(&thing.value);
        self.remove_words(thing.id)?;
        self.db
            .prepare_cached(
                "UPDATE things SET value = ?2, name = ?3, written = ?4, date = ?5, drawing = ?6
                 WHERE id = ?1",
            )?
            .execute(params![
                thing.id.to_bytes(),
                thing.value,
                name,
                thing.written,
                thing.date.map(|date| date.to_string()),
                thing.drawing
            ])?;
        self.add_words(&thing)?;
        self.db
            .prepare_cached("UPDATE links SET name = ?2 WHERE below = ?1")?
            .execute(params![thing.id.to_bytes(), name])?;
        self.log(What::Changed, &Version::Thing(thing), at)
    }

    fn add_words(&self, thing: &Thing) -> Result<()> {
        for word in words(&thing.value) {
            self.db
                .prepare_cached("INSERT OR IGNORE INTO words (word, thing) VALUES (?1, ?2)")?
                .execute(params![word, thing.id.to_bytes()])?;
        }
        Ok(())
    }

    fn remove_words(&self, id: Id) -> Result<()> {
        self.db
            .prepare_cached("DELETE FROM words WHERE thing = ?1")?
            .execute([id.to_bytes()])?;
        Ok(())
    }

    /// The thing must hang nowhere and hold nothing by now. Its ties go with it.
    pub(crate) fn remove_thing(&mut self, id: Id, at: SystemTime) -> Result<()> {
        for tie in self.ties_of(id)? {
            self.remove_tie(tie, at)?;
        }
        let thing = self.thing(id)?;
        self.remove_words(id)?;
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
        self.put_link(link, at)
    }

    /// With the id and place it has.
    pub(crate) fn put_link(&mut self, link: Link, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached(
                "INSERT INTO links (id, above, below, name, place)
                 VALUES (?1, ?2, ?3, (SELECT name FROM things WHERE id = ?3), ?4)",
            )?
            .execute(params![
                link.id.to_bytes(),
                link.above.map(|id| id.to_bytes()),
                link.below.to_bytes(),
                link.order.to_bytes()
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

    pub(crate) fn add_tie(&mut self, one: Id, other: Id, at: SystemTime) -> Result<()> {
        let id = self.new_id(at)?;
        self.put_tie(Tie::new(id, one, other), at)
    }

    pub(crate) fn put_tie(&mut self, tie: Tie, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached("INSERT INTO ties (id, one, other) VALUES (?1, ?2, ?3)")?
            .execute(params![
                tie.id.to_bytes(),
                tie.one.to_bytes(),
                tie.other.to_bytes()
            ])?;
        self.log(What::Made, &Version::Tie(tie), at)
    }

    pub(crate) fn change_tie(&mut self, tie: Tie, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached("UPDATE ties SET one = ?2, other = ?3 WHERE id = ?1")?
            .execute(params![
                tie.id.to_bytes(),
                tie.one.to_bytes(),
                tie.other.to_bytes()
            ])?;
        self.log(What::Changed, &Version::Tie(tie), at)
    }

    pub(crate) fn remove_tie(&mut self, tie: Tie, at: SystemTime) -> Result<()> {
        self.db
            .prepare_cached("DELETE FROM ties WHERE id = ?1")?
            .execute([tie.id.to_bytes()])?;
        self.log(What::Deleted, &Version::Tie(tie), at)
    }

    // A deleted record is logged as it last was.
    fn log(&self, what: What, version: &Version, at: SystemTime) -> Result<()> {
        let (thing, link, tie) = match version {
            Version::Thing(thing) => (Some(thing), None, None),
            Version::Link(link) => (None, Some(link), None),
            Version::Tie(tie) => (None, None, Some(tie)),
        };
        let at = at.duration_since(UNIX_EPOCH).unwrap_or_default();
        self.db
            .prepare_cached(
                "INSERT INTO changes
                 (turn, at, device, what, record, value, written, above, below, place, one, other,
                  date, drawing)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
                tie.map(|tie| tie.one.to_bytes()),
                tie.map(|tie| tie.other.to_bytes()),
                thing
                    .and_then(|thing| thing.date)
                    .map(|date| date.to_string()),
                thing.and_then(|thing| thing.drawing),
            ])?;
        Ok(())
    }
}
