// Reading for a program: whole ids, and what each thing says as it is.

use std::collections::{BTreeSet, HashSet};
use std::ops::RangeInclusive;
use std::time::SystemTime;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

use crate::{Error, Id, Result, Said, Things};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: Id,
    /// Under the last one before it that is one less deep.
    pub depth: usize,
    /// Only one that was given; `id.datetime()` is when it was written.
    pub date: Option<Date>,
    pub is: Is,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Is {
    Section(String),
    Piece(Said),
    Drawing { bytes: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dated {
    pub id: Id,
    pub day: Date,
    /// The day was given, and isn't only the one it was written.
    pub given: bool,
    /// The path of each section it hangs in; an empty path is the top.
    pub places: Vec<Vec<String>>,
    pub is: Is,
}

/// What to do with a thing that was given no day.
#[derive(Clone, Copy)]
pub enum Undated<'a> {
    LeaveOut,
    /// It counts on the day it was written, which this works out from the time.
    DayWritten(&'a dyn Fn(SystemTime) -> Date),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub id: Id,
    pub name: String,
    /// The sections it hangs in; None is the top.
    pub places: Vec<Option<Id>>,
    /// The sections it is linked to.
    pub linked: Vec<Id>,
}

impl Things {
    /// The section an exact path leads to. Makes nothing.
    pub fn section_id(&self, path: &[impl AsRef<str>]) -> Result<Option<Id>> {
        let path: Vec<String> = path.iter().map(|name| name.as_ref().into()).collect();
        self.read(|| Ok(self.section_at(&path)?.map(|(id, _)| id)))
    }

    /// A thing as it is now, or None when it is gone. For one inside a set, the set.
    pub fn look(&self, id: Id) -> Result<Option<Found>> {
        self.read(|| match self.has(id)? {
            true => Ok(Some(self.found(self.whole(id)?, 0)?)),
            false => Ok(None),
        })
    }

    /// What is in a section, in order; all the way down with `all`.
    pub fn under(&self, above: Option<Id>, all: bool) -> Result<Vec<Found>> {
        self.read(|| {
            if let Some(above) = above
                && !self.has(above)?
            {
                return Err(Error::Gone);
            }
            let mut opened: HashSet<Id> = above.into_iter().collect();
            let mut under = Vec::new();
            for id in self.below(above)? {
                under.push((0, id));
                if all && self.thing(id)?.is_named() {
                    self.cascade(id, 1, &mut opened, &mut under)?;
                }
            }
            under
                .into_iter()
                .map(|(depth, id)| self.found(id, depth))
                .collect()
        })
    }

    /// The path of each section a thing hangs in; an empty path is the top.
    pub fn places(&self, id: Id) -> Result<Vec<Vec<String>>> {
        self.read(|| match self.has(id)? {
            true => self.places_of(self.whole(id)?),
            false => Err(Error::Gone),
        })
    }

    /// What happened from one day to another, oldest first, anywhere under a
    /// section or in all there is.
    pub fn between(
        &self,
        above: Option<Id>,
        days: RangeInclusive<Date>,
        undated: Undated,
    ) -> Result<Vec<Dated>> {
        self.read(|| {
            let ends = [days.start().to_string(), days.end().to_string()];
            let mut found = Vec::new();
            for id in self.ids("SELECT id FROM things WHERE date BETWEEN ?1 AND ?2", ends)? {
                if let Some(day) = self.thing(id)?.date {
                    found.push((day, id, true));
                }
            }
            if let Undated::DayWritten(day_of) = undated {
                let written = self.ids(
                    "SELECT id FROM things
                     WHERE written AND date IS NULL AND id BETWEEN ?1 AND ?2",
                    around(&days).map(|id| id.to_bytes()),
                )?;
                for id in written {
                    let day = day_of(id.datetime());
                    if days.contains(&day) {
                        found.push((day, id, false));
                    }
                }
            }
            found.sort_unstable();

            let mut dated = Vec::new();
            for (day, id, given) in found {
                if let Some(above) = above
                    && !self.is_inside(id, above)?
                {
                    continue;
                }
                dated.push(Dated {
                    id,
                    day,
                    given,
                    places: self.places_of(id)?,
                    is: self.found(id, 0)?.is,
                });
            }
            Ok(dated)
        })
    }

    /// Every section, without what the pieces in them say.
    pub fn sections(&self) -> Result<Vec<Section>> {
        self.read(|| {
            // What was made on the way is a section, unless it is part of a set.
            let ids = self.ids(
                "SELECT id FROM things AS thing WHERE value != '' AND CASE written
                    WHEN 1 THEN EXISTS (SELECT 1 FROM links WHERE above = thing.id)
                        OR EXISTS (SELECT 1 FROM ties WHERE one = thing.id)
                        OR EXISTS (SELECT 1 FROM ties WHERE other = thing.id)
                    ELSE NOT EXISTS (
                        SELECT 1 FROM links JOIN things AS holder ON holder.id = links.above
                        WHERE links.below = thing.id AND (holder.value = '' OR EXISTS (
                            SELECT 1 FROM links AS over JOIN things AS top ON top.id = over.above
                            WHERE over.below = holder.id AND top.value = '')))
                 END ORDER BY id",
                [],
            )?;
            ids.into_iter()
                .map(|id| {
                    Ok(Section {
                        id,
                        name: self.value(id)?,
                        places: self.above(id)?,
                        linked: self.ties_of(id)?.iter().map(|tie| tie.across(id)).collect(),
                    })
                })
                .collect()
        })
    }

    /// What has exactly these characters in it, oldest first. When they are all in
    /// their first word, which can be the end of a longer one, it looks at everything.
    pub fn containing(&self, text: &str) -> Result<Vec<Found>> {
        if text.trim().is_empty() {
            return Err(Error::Empty);
        }
        self.read(|| {
            let ids = match longest_word(text) {
                Some([first, last]) => self.ids(
                    "SELECT id FROM words CROSS JOIN things ON id = thing
                     WHERE word BETWEEN ?1 AND ?2 AND instr(value, ?3)",
                    [&first, &last, text],
                )?,
                None => self.ids("SELECT id FROM things WHERE instr(value, ?1)", [text])?,
            };
            let wholes: BTreeSet<Id> = ids
                .into_iter()
                .map(|id| self.whole(id))
                .collect::<Result<_>>()?;
            wholes.into_iter().map(|id| self.found(id, 0)).collect()
        })
    }

    // A whole thing, never one inside a set.
    fn found(&self, id: Id, depth: usize) -> Result<Found> {
        let thing = self.thing(id)?;
        let is = match thing.drawing {
            Some(drawing) => Is::Drawing {
                bytes: self.drawing_size(drawing)?,
            },
            None if thing.is_set() => Is::Piece(Said::Details(self.by_name(id)?)),
            None if self.is_piece(id)? => Is::Piece(Said::Text(thing.value)),
            None => Is::Section(thing.value),
        };
        Ok(Found {
            id,
            depth,
            date: thing.date,
            is,
        })
    }

    fn places_of(&self, id: Id) -> Result<Vec<Vec<String>>> {
        let mut places = self.places_but(id, None)?;
        if self.above(id)?.contains(&None) {
            places.insert(0, Vec::new());
        }
        Ok(places)
    }
}

// The first and the last id that can be of these days, wherever on earth.
fn around(days: &RangeInclusive<Date>) -> [Id; 2] {
    let time = |day: Date, or: Timestamp| {
        let time = day.to_zoned(TimeZone::UTC).map(|day| day.timestamp());
        u64::try_from(time.unwrap_or(or).as_millisecond()).unwrap_or(0)
    };
    let first = days.start().saturating_sub(Span::new().days(2));
    let last = days.end().saturating_add(Span::new().days(3));
    [
        Id::from_parts(time(first, Timestamp::MIN), 0),
        Id::from_parts(time(last, Timestamp::MAX), u128::MAX),
    ]
}

// The first and the last word that can stand where the text's longest word is. Its
// last word can go on past the text, and its first can begin before it.
fn longest_word(text: &str) -> Option<[String; 2]> {
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    let (at, word) = words
        .iter()
        .enumerate()
        .skip(1)
        // A sigma at the end is lowercase in its own way.
        .filter(|(_, word)| !word.is_empty() && !word.ends_with(['Σ', 'ς']))
        .max_by_key(|(_, word)| word.len())?;
    let first = word.to_lowercase();
    let mut last = first.clone();
    if at == words.len() - 1 {
        last.push(char::MAX);
    }
    Some([first, last])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{filled, named};

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    fn utc(at: SystemTime) -> Date {
        let at = Timestamp::try_from(at).unwrap();
        at.to_zoned(TimeZone::UTC).date()
    }

    fn texts(found: &[Found]) -> Vec<(usize, String)> {
        found
            .iter()
            .map(|found| {
                let text = match &found.is {
                    Is::Section(name) => name.clone(),
                    Is::Piece(Said::Text(text)) => text.clone(),
                    Is::Piece(Said::Details(details)) => format!("{} details", details.len()),
                    Is::Drawing { .. } => "drawing".to_string(),
                };
                (found.depth, text)
            })
            .collect()
    }

    #[test]
    fn what_is_in_a_section_comes_with_whole_ids_and_how_deep() {
        let things = filled(&[
            &["workout", "monday", "bench", "reps=12", "weight=60"],
            &["workout", "monday", "tired"],
            &["workout", "rest"],
        ]);
        let workout = things.section_id(&["Workout"]).unwrap();

        let first = [(0, "monday".to_string()), (0, "rest".to_string())];
        assert_eq!(texts(&things.under(workout, false).unwrap()), first);
        let all = things.under(workout, true).unwrap();
        let all_of_it = [
            (0, "monday"),
            (1, "bench"),
            (2, "2 details"),
            (1, "tired"),
            (0, "rest"),
        ];
        assert_eq!(
            texts(&all),
            all_of_it.map(|(depth, text)| (depth, text.to_string()))
        );
        assert_eq!(things.under(None, true).unwrap().len(), all.len() + 1);
        assert_eq!(things.look(all[3].id).unwrap().unwrap().is, all[3].is);
        assert_eq!(things.section_id(&["monday"]).unwrap(), None);
        assert!(matches!(
            things.under(Some(Id::nil()), true),
            Err(Error::Gone)
        ));
    }

    #[test]
    fn what_is_inside_a_set_leads_to_the_set() {
        let things = filled(&[&["gym", "reps=12", "weight=60"]]);
        let set = things.under(Some(named(&things, "gym")), false).unwrap();

        for name in ["reps", "12", "60"] {
            let found = things.look(named(&things, name)).unwrap();
            assert_eq!(found.as_ref(), Some(&set[0]));
        }
        assert_eq!(things.places(named(&things, "60")).unwrap(), [["gym"]]);
    }

    #[test]
    fn what_happened_between_two_days_comes_oldest_first() {
        let mut things = filled(&[
            &["calendar", "events", "late", "date=2026-12-31"],
            &[
                "calendar",
                "events",
                "name=dentist",
                "time=14:30",
                "date=2026-12-05",
            ],
            &["calendar", "events", "before", "date=2026-11-30"],
            &["calendar", "events", "after", "date=2027-01-01"],
            &["log", "elsewhere", "date=2026-12-06"],
        ]);
        let calendar = things.section_id(&["calendar"]).unwrap();
        // Written on the 10th, with no day of its own.
        let tenth = day("2026-12-10").to_zoned(TimeZone::UTC).unwrap();
        let call: Result<Id> = things.change(SystemTime::now(), |turn| {
            let above = Some(turn.section(&["calendar", "to-do"])?);
            let order = crate::Order::Last;
            turn.written(Some(tenth.timestamp().into()));
            let call = Said::Text("call".to_string());
            turn.add(crate::Spot { above, order }, &call, None)
        });
        call.unwrap();
        let december = || day("2026-12-01")..=day("2026-12-31");
        let days = |found: Vec<Dated>| -> Vec<(String, bool)> {
            found
                .iter()
                .map(|one| (one.day.to_string(), one.given))
                .collect()
        };

        let given = things
            .between(calendar, december(), Undated::LeaveOut)
            .unwrap();
        assert_eq!(given[0].places, [["calendar", "events"]]);
        assert!(matches!(&given[0].is, Is::Piece(Said::Details(all)) if all.len() == 2));
        let of = |days: &[(&str, bool)]| -> Vec<(String, bool)> {
            days.iter()
                .map(|(day, given)| (day.to_string(), *given))
                .collect()
        };
        assert_eq!(
            days(given),
            of(&[("2026-12-05", true), ("2026-12-31", true)])
        );
        let written = Undated::DayWritten(&utc);
        let all = things.between(calendar, december(), written).unwrap();
        assert_eq!(
            days(all),
            of(&[
                ("2026-12-05", true),
                ("2026-12-10", false),
                ("2026-12-31", true)
            ])
        );
        let everywhere = things.between(None, december(), Undated::LeaveOut).unwrap();
        assert_eq!(everywhere.len(), 3);
        // A day is the caller's: here it is the next one already.
        let ahead = |at: SystemTime| utc(at).tomorrow().unwrap();
        let eleventh = day("2026-12-11")..=day("2026-12-11");
        let found = things
            .between(None, eleventh, Undated::DayWritten(&ahead))
            .unwrap();
        assert_eq!(days(found), of(&[("2026-12-11", false)]));
        let ever = Date::MIN..=Date::MAX;
        assert!(things.between(None, ever, written).unwrap().len() >= 6);
    }

    #[test]
    fn the_sections_come_without_what_is_in_them() {
        let mut things = filled(&[
            &["biology", "plants", "make sugar"],
            &["gardening", "+", "biology", "roses need water"],
            &["gardening", "+", "biology"],
            &["gym", "reps=12", "tag=a"],
            &["alone"],
        ]);
        let spot = crate::Spot {
            above: None,
            order: crate::Order::Last,
        };
        let empty = things.change(SystemTime::now(), |turn| turn.new_section(spot, "empty"));
        let sections = things.sections().unwrap();

        let names: Vec<&str> = sections.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["biology", "plants", "gardening", "gym", "empty"]);
        assert_eq!(sections[1].places, [Some(sections[0].id)]);
        assert_eq!(sections[0].linked, [sections[2].id]);
        assert_eq!(sections[2].linked, [sections[0].id]);
        assert_eq!(sections[4].id, empty.unwrap());
        assert_eq!(sections[4].places, [None]);
    }

    #[test]
    fn exact_characters_are_found_and_only_those() {
        let things = filled(&[
            &["notes", "see [[Gift ideas]] first"],
            &["notes", "see [[gift ideas]]"],
            &["notes", "Gift ideas"],
            &["notes", "about=the [[Gift ideas]]", "n=1"],
            &["notes", "5 € + 3 €"],
        ]);
        let found = |text: &str| texts(&things.containing(text).unwrap());
        let one = |text: &str| (0, text.to_string());

        assert_eq!(
            found("[[Gift ideas]]"),
            [one("see [[Gift ideas]] first"), one("2 details")]
        );
        assert_eq!(found("ift id").len(), 4);
        assert_eq!(found(" idea").len(), 4);
        assert_eq!(found("€ + "), [one("5 € + 3 €")]);
        assert_eq!(found("otes"), [one("notes")]);
        let hits = things.search("notes").unwrap();
        assert_eq!(hits[0].thing, named(&things, "notes"));
        assert!(found("[[Gift]]").is_empty());
        assert!(matches!(things.containing(" "), Err(Error::Empty)));
    }
}
