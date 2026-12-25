// Drawings: bytes that are never read. They are cut where their content says, and
// each different part is kept once, so a version costs only what is new in it.

use std::time::SystemTime;

use fastcdc::v2020::FastCDC;
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};

use crate::{Error, Hash, Id, Result, Thing, Things};

// The least, the usual and the most bytes in a part.
const PART: [usize; 3] = [1 << 10, 1 << 12, 1 << 14];

impl Things {
    pub fn drawing(&self, id: Id) -> Result<Vec<u8>> {
        self.read(|| {
            if !self.has(id)? {
                return Err(Error::Gone);
            }
            let drawing = self.thing(id)?.drawing.ok_or(Error::Gone)?;
            let parts: Vec<u8> = self.db.query_row(
                "SELECT parts FROM drawings WHERE hash = ?1",
                [drawing],
                |row| row.get(0),
            )?;
            let mut statement = self
                .db
                .prepare_cached("SELECT bytes FROM drawing_parts WHERE hash = ?1")?;
            let mut bytes = Vec::new();
            for part in parts.chunks(size_of::<Hash>()) {
                bytes.extend(statement.query_row([part], |row| row.get::<_, Vec<u8>>(0))?);
            }
            Ok(bytes)
        })
    }

    pub(crate) fn drawing_size(&self, drawing: Hash) -> Result<usize> {
        let mut statement = self
            .db
            .prepare_cached("SELECT size FROM drawings WHERE hash = ?1")?;
        Ok(statement.query_row([drawing], |row| row.get::<_, i64>(0))? as usize)
    }

    pub(crate) fn add_drawn(&mut self, bytes: &[u8], at: SystemTime) -> Result<Id> {
        let thing = Thing {
            id: self.new_thing_id(at)?,
            value: String::new(),
            written: true,
            date: None,
            drawing: Some(self.keep_bytes(bytes)?),
        };
        let id = thing.id;
        self.put_thing(thing, at)?;
        Ok(id)
    }

    // Nothing kept here is ever taken away: the history goes back to it.
    pub(crate) fn keep_bytes(&mut self, bytes: &[u8]) -> Result<Hash> {
        let drawing = hash(bytes);
        let known = self
            .db
            .prepare_cached("SELECT 1 FROM drawings WHERE hash = ?1")?
            .query_row([drawing], |_| Ok(()))
            .optional()?;
        if known.is_some() {
            return Ok(drawing);
        }
        let mut parts = Vec::new();
        let [least, usual, most] = PART;
        for cut in FastCDC::new(bytes, least, usual, most) {
            let part = &bytes[cut.offset..cut.offset + cut.length];
            let name = hash(part);
            self.db
                .prepare_cached(
                    "INSERT OR IGNORE INTO drawing_parts (hash, bytes) VALUES (?1, ?2)",
                )?
                .execute((name, part))?;
            parts.extend(name);
        }
        self.db
            .prepare_cached("INSERT INTO drawings (hash, size, parts) VALUES (?1, ?2, ?3)")?
            .execute((drawing, bytes.len() as i64, parts))?;
        Ok(drawing)
    }
}

fn hash(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{owned, saved};
    use crate::{Is, Order, Said, Spot};

    // Bytes with no pattern in them, as pen strokes have none.
    fn strokes(count: usize, mut seed: u64) -> Vec<u8> {
        (0..count)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (seed >> 56) as u8
            })
            .collect()
    }

    fn drawn(bytes: &[u8]) -> (Things, Id) {
        let mut things = Things::in_memory().unwrap();
        let id = things.change(SystemTime::now(), |turn| {
            let spot = Spot {
                above: Some(turn.section(&["notes", "trip"])?),
                order: Order::Last,
            };
            turn.add_drawing(spot, bytes)
        });
        (things, id.unwrap())
    }

    fn redraw(things: &mut Things, id: Id, bytes: &[u8]) {
        let done: Result<()> = things.change(SystemTime::now(), |turn| turn.redraw(id, bytes));
        done.unwrap();
    }

    fn kept(things: &Things) -> i64 {
        things
            .db
            .query_row("SELECT sum(length(bytes)) FROM drawing_parts", [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    #[test]
    fn a_drawing_comes_back_as_it_was() {
        for count in [0, 1, 1_000, 5_000, 300_000] {
            let bytes = strokes(count, 7);
            let (things, id) = drawn(&bytes);

            assert_eq!(things.drawing(id).unwrap(), bytes);
            let found = things.look(id).unwrap().unwrap();
            assert_eq!(found.is, Is::Drawing { bytes: count });
        }
    }

    #[test]
    fn a_new_version_costs_about_what_is_new_in_it() {
        let mut bytes = strokes(1_000_000, 7);
        let (mut things, id) = drawn(&bytes);
        assert_eq!(kept(&things), 1_000_000);

        for n in 0..20 {
            bytes.extend(strokes(500, 100 + n));
            redraw(&mut things, id, &bytes);
        }
        let added = kept(&things) - 1_000_000;
        assert!(added < 20 * 20_000, "{added} for 10,000 new bytes");

        // A stroke rubbed out in the middle.
        let before = kept(&things);
        bytes.drain(400_000..400_300);
        redraw(&mut things, id, &bytes);
        let added = kept(&things) - before;
        assert!(added < 50_000, "{added} for one stroke less");
        assert_eq!(things.drawing(id).unwrap(), bytes);
    }

    #[test]
    fn a_drawing_is_undone_moved_and_deleted_like_a_piece() {
        let (mut things, id) = drawn(b"one");
        let now = SystemTime::now();
        let first = saved(&things);
        redraw(&mut things, id, b"one two");
        let second = saved(&things);
        assert_ne!(first, second);
        redraw(&mut things, id, b"one two");
        assert_eq!(things.history_of(id).unwrap().len(), 2);

        things.undo(now).unwrap().unwrap();
        assert_eq!(saved(&things), first);
        assert_eq!(things.drawing(id).unwrap(), b"one");
        things.redo(now).unwrap().unwrap();
        assert_eq!(things.drawing(id).unwrap(), b"one two");

        let short = crate::ids::short_id(id);
        let moved = owned(&["notes", "trip", &short, "to", "sketches"]);
        things.move_thing(&moved, now).unwrap();
        assert_eq!(things.places(id).unwrap(), [["sketches"]]);
        let words = owned(&["sketches", &short]);
        things.delete(&words, false, now).unwrap();
        assert!(matches!(things.drawing(id), Err(Error::Gone)));
        things.undo(now).unwrap().unwrap();
        assert_eq!(things.drawing(id).unwrap(), b"one two");
    }

    #[test]
    fn a_drawing_is_no_text() {
        let (mut things, id) = drawn(b"lines");
        let now = SystemTime::now();
        let short = crate::ids::short_id(id);

        assert!(things.search("drawing").unwrap().is_empty());
        assert!(things.search("lines").unwrap().is_empty());
        let words = owned(&["notes", "trip", &short, "new text"]);
        assert!(matches!(things.edit(&words, now), Err(Error::Drawing)));
        let said = Said::Text("new text".to_string());
        let refused = things.change(now, |turn| turn.say(id, &said));
        assert!(matches!(refused, Err(Error::Drawing)));
        let on_top = Spot {
            above: Some(id),
            order: Order::Last,
        };
        let refused = things.change(now, |turn| turn.add(on_top, &said, None));
        assert!(matches!(refused, Err(Error::HoldsNothing(_))));
        let trip = things.section_id(&["notes", "trip"]).unwrap().unwrap();
        assert!(matches!(things.drawing(trip), Err(Error::Gone)));
        let day = Some("2026-12-25".parse().unwrap());
        let dated: Result<()> = things.change(now, |turn| turn.set_date(id, day));
        dated.unwrap();
        assert_eq!(things.look(id).unwrap().unwrap().date, day);
    }
}
