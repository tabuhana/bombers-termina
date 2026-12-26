// The day a thing happened, typed as `date=2026-12-12`.

use jiff::civil::Date;

use crate::names::key;
use crate::sets::{detail, split_details};
use crate::{Error, Result};

fn date_word(word: &str) -> Option<&str> {
    let (name, value) = detail(word)?;
    (key(name) == "date").then_some(value)
}

/// A date written like `2026-12-12`, the one form there is.
// jiff takes more forms, so the shape is checked too.
pub fn read_date(text: &str) -> Result<Date> {
    if text.trim().is_empty() {
        return Err(Error::EmptyDate);
    }
    let shaped = text.len() == 10
        && text.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    match text.parse::<Date>() {
        Ok(date) if shaped => Ok(date),
        _ => Err(Error::NoDate(text.to_string())),
    }
}

// The words without the date among the details they end with, and that date.
pub(crate) fn take_date(words: &[String]) -> Result<(Vec<String>, Option<Date>)> {
    let (before, _) = split_details(words);
    let mut rest = before.to_vec();
    let mut date = None;
    for word in &words[before.len()..] {
        match date_word(word) {
            Some(text) => {
                if date.replace(read_date(text)?).is_some() {
                    return Err(Error::OneDate);
                }
            }
            None => rest.push(word.clone()),
        }
    }
    Ok((rest, date))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::ids::short_id;
    use crate::testing::{filled, named, owned, saved};
    use crate::{Edited, Things, Written};

    fn day(text: &str) -> Date {
        text.parse().unwrap()
    }

    fn write(things: &mut Things, words: &[&str]) -> Result<Written> {
        things.write(&owned(words), SystemTime::now())
    }

    fn edit(things: &mut Things, words: &[&str]) -> Result<Edited> {
        things.edit(&owned(words), SystemTime::now())
    }

    // The dates of what hangs under the thing of a name.
    fn dates(things: &Things, name: &str) -> Vec<Option<Date>> {
        things
            .below(Some(named(things, name)))
            .unwrap()
            .into_iter()
            .map(|id| things.thing(id).unwrap().date)
            .collect()
    }

    fn first_id(things: &Things, name: &str) -> String {
        short_id(things.below(Some(named(things, name))).unwrap()[0])
    }

    // Runs what has to be refused, and finds nothing saved.
    fn refused(things: &mut Things, command: impl FnOnce(&mut Things) -> Option<Error>) -> String {
        let before = saved(things);
        let changes = things.last_change().unwrap();

        let error = command(things).expect("it was not refused");

        assert_eq!(saved(things), before);
        assert_eq!(things.last_change().unwrap(), changes);
        error.to_string()
    }

    #[test]
    fn only_a_full_date_the_calendar_has_is_read() {
        for text in [
            "2026-1-2",
            "20261212",
            "2026-13-01",
            "2026-02-30",
            "2026-02-29",
            "12-14-2026",
            "2026-12-12T00:00",
            " 2026-12-12",
            "+002026-12-12",
        ] {
            assert!(
                matches!(read_date(text), Err(Error::NoDate(_))),
                "{text} was read"
            );
        }
        assert!(matches!(read_date(""), Err(Error::EmptyDate)));
        assert_eq!(read_date("2028-02-29").unwrap(), day("2028-02-29"));
    }

    #[test]
    fn a_piece_with_a_date_is_not_a_set() {
        let mut things = filled(&[&["weight", "80.2", "date=2026-12-12"]]);

        assert_eq!(dates(&things, "weight"), [Some(day("2026-12-12"))]);
        assert_eq!(things.get_under(&owned(&["weight"])).unwrap(), ["80.2"]);
        assert!(things.search("date").unwrap().is_empty());
        write(&mut things, &["a", "+", "b", "x", "Date=2026-12-13"]).unwrap();
        assert_eq!(dates(&things, "a"), [Some(day("2026-12-13"))]);
        assert_eq!(dates(&things, "b"), [Some(day("2026-12-13"))]);
    }

    #[test]
    fn a_set_has_its_date_wherever_it_is_among_the_details() {
        let date = "date=2026-12-12";
        for details in [
            [date, "shop=books", "amount=120"],
            ["shop=books", date, "amount=120"],
            ["shop=books", "amount=120", date],
        ] {
            let mut things = Things::in_memory().unwrap();
            let words: Vec<&str> = ["spending"].into_iter().chain(details).collect();
            write(&mut things, &words).unwrap();

            assert_eq!(dates(&things, "spending"), [Some(day("2026-12-12"))]);
            assert_eq!(
                things.get_under(&owned(&["spending"])).unwrap(),
                ["shop=books amount=120 date=2026-12-12"]
            );
        }
    }

    #[test]
    fn a_wrong_date_saves_nothing() {
        let mut things = filled(&[&["weight", "80"]]);

        for (words, said) in [
            (
                &["weight", "81", "date=2026-02-30"][..],
                "2026-02-30 is not a date; write it like date=2026-12-14",
            ),
            (
                &["weight", "81", "date="],
                "date= has no date; write it like date=2026-12-14",
            ),
            (
                &["weight", "81", "date=2026-12-01", "date=2026-12-01"],
                "one date is enough",
            ),
            (
                &["weight", "date=2026-12-01", "81"],
                "details go last: tatl workout bench reps=12 weight=60",
            ),
        ] {
            let error = refused(&mut things, |things| write(things, words).err());
            assert_eq!(error, said);
        }
    }

    #[test]
    fn a_date_only_goes_with_something_new() {
        let mut things = filled(&[
            &["garden", "roses", "red"],
            &["kitchen", "pan"],
            &["biology"],
        ]);
        let pan = first_id(&things, "kitchen");
        let date = "date=2026-12-12";

        for words in [
            &[date][..],
            &["garden", "+", date],
            &["garden", "+", "kitchen", date],
            &["cellar", "+", "attic", "+", "garden", "roses", date],
            &["garden", "roses", date],
            &["biology", date],
            &["garden", "+", "kitchen", &pan, date],
            &["kitchen", &pan, date],
        ] {
            let error = refused(&mut things, |things| write(things, words).err());
            assert_eq!(
                error,
                "a date goes with something new; for a piece that is there: \
                 tatl edit weight <id> date=2026-12-14",
                "{words:?}"
            );
        }
    }

    #[test]
    fn an_edit_sets_the_date_alone_or_with_new_text() {
        let mut things = filled(&[&["weight", "80"]]);
        let id = first_id(&things, "weight");
        let dec_12 = "date=2026-12-12";

        edit(&mut things, &["weight", &id, dec_12]).unwrap();
        assert_eq!(dates(&things, "weight"), [Some(day("2026-12-12"))]);
        assert_eq!(things.get_under(&owned(&["weight"])).unwrap(), ["80"]);

        let changes = things.last_change().unwrap();
        let again = edit(&mut things, &["weight", &id, dec_12]).unwrap();
        assert!(matches!(again, Edited::Already(_)));
        assert_eq!(things.last_change().unwrap(), changes);

        edit(&mut things, &["weight", &id, "81", "date=2026-12-13"]).unwrap();
        assert_eq!(dates(&things, "weight"), [Some(day("2026-12-13"))]);
        assert_eq!(things.get_under(&owned(&["weight"])).unwrap(), ["81"]);

        // New text alone keeps the date.
        edit(&mut things, &["weight", &id, "82"]).unwrap();
        assert_eq!(dates(&things, "weight"), [Some(day("2026-12-13"))]);
    }

    #[test]
    fn an_edit_of_a_set_takes_a_detail_and_a_date() {
        let mut things = filled(&[&["spending", "amount=120"]]);
        let id = first_id(&things, "spending");

        let words = ["spending", &id, "date=2026-12-12", "amount=130"];
        edit(&mut things, &words).unwrap();

        assert_eq!(
            things.get_under(&owned(&["spending"])).unwrap(),
            ["amount=130 date=2026-12-12"]
        );
    }

    #[test]
    fn a_slip_never_renames_the_section() {
        let mut things = filled(&[&["weight"], &["weight", "80"]]);
        let id = first_id(&things, "weight");

        let mistyped = ["weight", "zzzzzz", "date=2026-12-12"];
        let error = refused(&mut things, |things| edit(things, &mistyped).err());
        assert_eq!(error, "weight is a section, and only a piece has a date");
        let error = refused(&mut things, |things| edit(things, &["weight", &id]).err());
        assert!(error.starts_with("say what to change"), "{error}");
    }

    #[test]
    fn a_section_has_no_date() {
        let mut things = filled(&[&["anna", "color", "blue"], &["anna", "hue", "red"]]);

        for words in [
            &["anna", "color", "date=2026-12-12"][..],
            &["anna", "color", "shade", "date=2026-12-12"],
            &["anna", "color", "hue", "date=2026-12-12"],
        ] {
            let error = refused(&mut things, |things| edit(things, words).err());
            assert_eq!(
                error, "color is a section, and only a piece has a date",
                "{words:?}"
            );
        }
    }
}
