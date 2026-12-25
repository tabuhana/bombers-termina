// Where a thing comes among what hangs with it.

use std::time::SystemTime;

use rusqlite::OptionalExtension;

use crate::db::id;
use crate::{Error, Id, Link, Result, Things};

// As far apart as ids made a millisecond apart.
const GAP: u128 = 1 << 80;

/// Where something goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The section it goes in; None is the top.
    pub above: Option<Id>,
    pub order: Order,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    First,
    Last,
    /// Before a thing in the same section.
    Before(Id),
    After(Id),
}

impl Things {
    /// The link a thing hangs by in a place.
    pub(crate) fn link_in(&self, thing: Id, above: Option<Id>) -> Result<Link> {
        self.links_over(thing)?
            .into_iter()
            .find(|link| link.above == above)
            .ok_or(Error::Gone)
    }

    // Gives a thing its place among the others there, without touching theirs.
    pub(crate) fn arrange(
        &mut self,
        thing: Id,
        above: Option<Id>,
        order: Order,
        at: SystemTime,
    ) -> Result<()> {
        let link = self.link_in(thing, above)?;
        let (before, after) = match order {
            Order::Before(id) | Order::After(id) if id == thing => return Ok(()),
            Order::First => (None, self.after(&link, 0)?),
            Order::Last => (self.before(&link, u128::MAX)?, None),
            Order::Before(id) => {
                let next = u128::from(self.link_in(id, above)?.order);
                (self.before(&link, next)?, Some(next))
            }
            Order::After(id) => {
                let last = u128::from(self.link_in(id, above)?.order);
                (Some(last), self.after(&link, last)?)
            }
        };
        let now = u128::from(link.order);
        if before.is_none_or(|before| before < now) && after.is_none_or(|after| now < after) {
            return Ok(());
        }
        let place = match (before, after) {
            (Some(before), None) => Some(u128::from(self.new_id(at)?).max(before + 1)),
            (None, Some(after)) if after > GAP => Some(after - GAP),
            (Some(before), Some(after)) if after - before > 1 => {
                Some(before + (after - before) / 2)
            }
            _ => None,
        };
        let Some(place) = place else {
            self.spread(above, at)?;
            return self.arrange(thing, above, order, at);
        };
        let order = Id::from(place);
        self.change_link(Link { order, ..link }, at)
    }

    // The nearest place before one, leaving out a link's own.
    fn before(&self, link: &Link, place: u128) -> Result<Option<u128>> {
        self.beside(
            "SELECT place FROM links WHERE above IS ?1 AND place < ?2 AND id != ?3
             ORDER BY place DESC LIMIT 1",
            link,
            place,
        )
    }

    fn after(&self, link: &Link, place: u128) -> Result<Option<u128>> {
        self.beside(
            "SELECT place FROM links WHERE above IS ?1 AND place > ?2 AND id != ?3
             ORDER BY place LIMIT 1",
            link,
            place,
        )
    }

    fn beside(&self, sql: &str, link: &Link, place: u128) -> Result<Option<u128>> {
        let mut statement = self.db.prepare_cached(sql)?;
        let above = link.above.map(|above| above.to_bytes());
        let found = statement
            .query_row(
                (above, Id::from(place).to_bytes(), link.id.to_bytes()),
                |row| id(row, 0),
            )
            .optional()?;
        Ok(found.map(u128::from))
    }

    // Makes room between all that hang in a place. None comes later than the last
    // did, or what is written next would not come after it.
    fn spread(&mut self, above: Option<Id>, at: SystemTime) -> Result<()> {
        let links = self.links_under(above)?;
        let mut place = links.last().map_or(0, |link| u128::from(link.order));
        place = place.max(GAP * (links.len() as u128 + 1));
        for link in links.into_iter().rev() {
            let order = Id::from(place);
            if link.order != order {
                self.change_link(Link { order, ..link }, at)?;
            }
            place -= GAP;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::testing::saved;
    use crate::{Said, Turn, What};

    fn said(text: &str) -> Said {
        Said::Text(text.to_string())
    }

    fn change<T>(things: &mut Things, work: impl FnOnce(&mut Turn) -> Result<T>) -> T {
        things.change(SystemTime::now(), work).unwrap()
    }

    // A section with this many pieces, all made in the same moment.
    fn row(count: usize) -> (Things, Option<Id>, Vec<Id>) {
        let mut things = Things::in_memory().unwrap();
        let (above, ids) = change(&mut things, |turn| {
            let above = Some(turn.section(&["list"])?);
            let order = Order::Last;
            let ids: Result<Vec<Id>> = (0..count)
                .map(|n| turn.add(Spot { above, order }, &said(&n.to_string()), None))
                .collect();
            Ok((above, ids?))
        });
        (things, above, ids)
    }

    #[test]
    fn everything_comes_where_it_is_put() {
        let (mut things, above, mut ids) = row(12);
        let mut n: usize = 7;

        for turn in 0..600 {
            n = (n * 131 + 17) % 10_007;
            let id = ids.remove(n % 12);
            let beside = ids[n / 12 % 11];
            let at = ids.iter().position(|&id| id == beside).unwrap();
            let (order, at) = match n % 5 {
                0 => (Order::First, 0),
                1 => (Order::Last, 11),
                2 => (Order::Before(beside), at),
                _ => (Order::After(beside), at + 1),
            };
            ids.insert(at, id);
            change(&mut things, |turn| {
                turn.place(id, above, Spot { above, order })
            });
            assert_eq!(things.below(above).unwrap(), ids, "after {turn}");
        }
    }

    #[test]
    fn only_what_is_moved_changes_and_not_when_it_is_there_already() {
        let mut things = Things::in_memory().unwrap();
        let above = Some(change(&mut things, |turn| turn.section(&["list"])));
        let mut ids = HashMap::new();
        for name in ["one", "two", "three"] {
            let spot = Spot {
                above,
                order: Order::Last,
            };
            let id = things.change(std::time::UNIX_EPOCH + age(&ids), |turn| {
                turn.add(spot, &said(name), None)
            });
            ids.insert(name, id.unwrap());
        }
        let put = |things: &mut Things, name: &str, order: Order| {
            let last = things.last_change().unwrap();
            change(things, |turn| {
                turn.place(ids[name], above, Spot { above, order })
            });
            things.changes_since(last).unwrap()
        };

        let changes = put(&mut things, "three", Order::Before(ids["two"]));
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].what, What::Changed);
        for (name, order) in [
            ("three", Order::Before(ids["two"])),
            ("three", Order::After(ids["one"])),
            ("three", Order::After(ids["three"])),
            ("one", Order::First),
            ("two", Order::Last),
        ] {
            assert!(put(&mut things, name, order).is_empty());
        }
    }

    // Days apart, long after the first ones there could be.
    fn age(ids: &HashMap<&str, Id>) -> std::time::Duration {
        std::time::Duration::from_secs(1_700_000_000 + 86_400 * ids.len() as u64)
    }

    #[test]
    fn there_is_always_room_in_between_and_what_comes_later_is_last() {
        let (mut things, above, mut ids) = row(2);
        for n in 0..300 {
            let order = Order::After(ids[0]);
            let id = change(&mut things, |turn| {
                turn.add(Spot { above, order }, &said(&n.to_string()), None)
            });
            ids.insert(1, id);
        }
        for n in 0..300 {
            let order = Order::First;
            let id = change(&mut things, |turn| {
                turn.add(Spot { above, order }, &said(&n.to_string()), None)
            });
            ids.insert(0, id);
        }
        let words = ["list".to_string(), "typed".to_string()];
        things.write(&words, SystemTime::now()).unwrap();

        let below = things.below(above).unwrap();
        assert_eq!(below[..602], ids);
        assert_eq!(things.value(below[602]).unwrap(), "typed");
    }

    #[test]
    fn a_thing_goes_to_a_chosen_spot_somewhere_else() {
        let (mut things, above, ids) = row(3);
        let other = Some(change(&mut things, |turn| turn.section(&["other"])));
        let before = saved(&things);

        change(&mut things, |turn| {
            let order = Order::Last;
            turn.place(
                ids[0],
                above,
                Spot {
                    above: other,
                    order,
                },
            )?;
            let order = Order::Before(ids[0]);
            turn.place(
                ids[2],
                above,
                Spot {
                    above: other,
                    order,
                },
            )
        });

        assert_eq!(things.below(other).unwrap(), [ids[2], ids[0]]);
        assert_eq!(things.below(above).unwrap(), [ids[1]]);
        things.undo(SystemTime::now()).unwrap().unwrap();
        assert_eq!(saved(&things), before);

        // Beside what isn't there.
        let order = Order::After(ids[1]);
        let lost = things.change(SystemTime::now(), |turn| {
            turn.place(
                ids[0],
                above,
                Spot {
                    above: other,
                    order,
                },
            )
        });
        assert!(matches!(lost, Err(Error::Gone)));
        assert_eq!(saved(&things), before);
    }
}
