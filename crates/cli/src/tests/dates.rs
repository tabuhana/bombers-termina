use std::time::SystemTime;

use jiff::Timestamp;
use jiff::tz::{TimeZone, offset};

use super::{Session, id_in};

#[test]
fn a_shorthand_is_a_day_of_this_year_and_shows_after_the_id() {
    let mut session = Session::new();

    let said = session.say(&["weight", "80.2", "@dec12"]);
    let id = id_in(&said);
    assert_eq!(said, format!("weight\n  {id}  Dec 12  80.2\nNew: weight\n"));
    assert_eq!(
        session.say(&["view", "weight"]),
        format!("weight\n  {id}  Dec 12  80.2\n")
    );
    assert_eq!(session.say(&["get", "weight"]), "80.2\n");
    for query in ["@dec12", "@DEC12", "2026-12-12"] {
        assert_eq!(
            session.say(&["search", query]),
            format!("weight\n  {id}  Dec 12  80.2\n")
        );
    }
    assert_eq!(session.say(&["search", "12"]), "Nothing found\n");
    assert_eq!(
        session.say(&["timeline"]),
        format!("Saturday, December 12, 2026\n  weight\n    {id}  80.2\n")
    );
}

#[test]
fn a_set_takes_a_shorthand_and_gets_it_back_as_a_date() {
    let mut session = Session::new();

    let said = session.say(&["spending", "shop=books", "amount=120", "@dec8"]);
    let id = id_in(&said);

    assert_eq!(
        said,
        format!("spending\n  {id}  Dec 8   shop books, amount 120\nNew: spending\n")
    );
    assert_eq!(
        session.say(&["get", "spending"]),
        "shop=books amount=120 date=2026-12-08\n"
    );
}

#[test]
fn a_mistyped_shorthand_saves_nothing() {
    let mut session = Session::new();
    let ids = session.write(&[&["weight", "80"]]);
    let changes = session.things.last_change().unwrap();

    for word in [
        "@dce12",
        "@feb30",
        "@feb29",
        "@dec",
        "@dec0",
        "@dec012",
        "@december12",
        "@12dec",
        "@sam",
        "@",
    ] {
        let said =
            format!("error: {word} is not a date; write it like @dec12 or date=2026-12-14\n");
        assert_eq!(session.say(&["weight", "81", word]), said);
        assert_eq!(session.say(&["edit", "weight", &ids[0], word]), said);
    }
    assert_eq!(
        session.say(&["weight", "81", "@dec12", "@dec13"]),
        "error: one date is enough\n"
    );
    let said = session.say(&["@dec12"]);
    assert!(
        said.starts_with("error: a date goes with something new"),
        "{said}"
    );
    assert_eq!(session.things.last_change().unwrap(), changes);
}

#[test]
fn a_sentence_or_a_detail_with_an_at_sign_is_text() {
    let mut session = Session::new();
    session.write(&[&["notes", "@sam said hi"], &["anna", "instagram=@anna"]]);

    assert_eq!(session.say(&["get", "notes"]), "@sam said hi\n");
    assert_eq!(session.say(&["get", "anna"]), "instagram=@anna\n");
    assert!(session.say(&["search", "@sam"]).contains("@sam said hi"));
}

#[test]
fn edit_move_undo_and_redo_print_the_date() {
    let mut session = Session::new();
    let ids = session.write(&[&["weight", "80", "@dec12"]]);
    let id = &ids[0];
    let at = |day: &str| format!("weight\n  {id}  {day}  80\n");
    let edit = ["edit", "weight", id, "@dec14"];

    assert_eq!(session.say(&edit), at("Dec 14"));
    assert_eq!(session.say(&edit), "It is already 80\n");
    assert_eq!(
        session.say(&["undo"]),
        format!("Undid the edit\n{}", at("Dec 12"))
    );
    assert_eq!(
        session.say(&["redo"]),
        format!("Redid the edit\n{}", at("Dec 14"))
    );
    assert_eq!(
        session.say(&["move", "weight", id, "to", "body"]),
        format!("Moved to body\n  {id}  Dec 14  80\nNew: body\n")
    );
}

#[test]
fn another_year_is_named() {
    let mut session = Session::new();

    let said = session.say(&["log", "x", "date=2025-12-08"]);

    let id = id_in(&said);
    assert_eq!(said, format!("log\n  {id}  Dec 8, 2025  x\nNew: log\n"));
}

#[test]
fn a_thing_with_no_id_shows_its_date_first() {
    let mut session = Session::new();
    session.write(&[&["log", "x", "@dec8"]]);
    let ids = session.write(&[&["log", "x", "y"]]);

    assert_eq!(
        session.say(&["view", "log"]),
        format!("log\n  Dec 8   x\n    {}  y\n", ids[0])
    );
}

#[test]
fn wrapped_lines_line_up_after_the_date() {
    let mut session = Session::new();
    let ids = session.write(&[&["notes", "plants make sugar out of sunlight", "@dec8"]]);
    session.env.width = Some(36);

    let under = " ".repeat(18);
    assert_eq!(
        session.say(&["view", "notes"]),
        format!(
            "notes\n  {}  Dec 8   plants make sugar\n{under}out of sunlight\n",
            ids[0]
        )
    );
}

#[test]
fn today_and_the_days_beside_it_have_words() {
    let mut session = Session::new();
    let new_year: Timestamp = "2027-01-01T12:00:00Z".parse().unwrap();
    session.env.now = SystemTime::from(new_year);

    for (word, shown) in [
        ("@now", "Jan 1 "),
        ("@Today", "Jan 1 "),
        ("@yesterday", "Dec 31, 2026"),
        ("@tomorrow", "Jan 2 "),
    ] {
        let said = session.say(&["log", "x", word]);
        assert!(said.contains(&format!("  {shown}  x\n")), "{said}");
    }
    assert_eq!(
        session.say(&["search", "@today"]).matches("  x\n").count(),
        2
    );
    assert!(
        session
            .say(&["log", "x", "@yesterdy"])
            .starts_with("error: ")
    );
}

#[test]
fn a_weekday_is_the_next_or_the_last_one_and_never_today() {
    let mut session = Session::new();
    // A Monday.
    let monday: Timestamp = "2026-12-07T12:00:00Z".parse().unwrap();
    session.env.now = SystemTime::from(monday);

    for (word, shown) in [
        ("@mon", "Dec 14"),
        ("@tue", "Dec 8 "),
        ("@Wed", "Dec 9 "),
        ("@thu", "Dec 10"),
        ("@fri", "Dec 11"),
        ("@sat", "Dec 12"),
        ("@sun", "Dec 13"),
        ("@lastmon", "Nov 30"),
        ("@lasttue", "Dec 1 "),
        ("@LastWed", "Dec 2 "),
        ("@lastthu", "Dec 3 "),
        ("@lastfri", "Dec 4 "),
        ("@lastsat", "Dec 5 "),
        ("@lastsun", "Dec 6 "),
    ] {
        let said = session.say(&["log", "x", word]);
        assert!(said.contains(&format!("  {shown}  x\n")), "{word}: {said}");
    }
    for word in [
        "@monday",
        "@mno",
        "@last",
        "@lastmonday",
        "@lasttoday",
        "@lastdec12",
    ] {
        assert!(session.say(&["log", "x", word]).starts_with("error: "));
    }
}

#[test]
fn this_year_is_the_one_where_you_are() {
    let mut session = Session::new();
    let late: Timestamp = "2026-12-31T23:30:00Z".parse().unwrap();
    session.env.now = SystemTime::from(late);
    session.env.zone = TimeZone::fixed(offset(1));

    session.write(&[&["log", "x", "@jan1"]]);

    assert_eq!(session.say(&["get", "log"]), "x\n");
    assert!(
        session
            .say(&["search", "2027-01-01"])
            .contains("  Jan 1   x")
    );
}
