use clap::error::ErrorKind;
use serde_json::{Value, json};

use super::{Session, looped, stopped};
use termina_core::{Order, Spot};

fn spending() -> (Session, Vec<String>) {
    let mut session = Session::new();
    let ids = session.write(&[
        &["spending", "shop=market", "amount=42.50", "@dec3"],
        &["spending", "shop=books", "amount=120", "@dec15"],
    ]);
    (session, ids)
}

fn read(said: &str) -> Value {
    serde_json::from_str(said).unwrap_or_else(|error| panic!("{error}: {said}"))
}

#[test]
fn json_keeps_the_levels() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["anna", "favorites", "food", "butter chicken"],
        &["anna", "favorites", "movies", "harry potter", "@dec3"],
    ]);

    let said = session.say(&["get", "anna", "favorites", "--all", "--json"]);
    assert_eq!(
        said,
        format!(
            r#"[
  {{ "name": "food", "inside": [
    {{ "id": "{}", "date": "2026-12-22", "text": "butter chicken" }}
  ] }},
  {{ "name": "movies", "inside": [
    {{ "id": "{}", "date": "2026-12-03", "text": "harry potter" }}
  ] }}
]
"#,
            ids[0], ids[1]
        )
    );
    read(&said);
    assert_eq!(
        read(&session.say(&["get", "anna", "favorites", "--json"])),
        json!([{ "name": "food" }, { "name": "movies" }])
    );
}

#[test]
fn json_has_the_details_of_a_set() {
    let (mut session, ids) = spending();
    let tags = session.write(&[&["spending", "tag=a", "tag=b"]]);

    assert_eq!(
        read(&session.say(&["get", "spending", "--json"])),
        json!([
            { "id": ids[0], "date": "2026-12-03", "details": { "shop": "market", "amount": "42.50" } },
            { "id": ids[1], "date": "2026-12-15", "details": { "shop": "books", "amount": "120" } },
            { "id": tags[0], "date": "2026-12-22", "details": { "tag": ["a", "b"] } },
        ])
    );
    // A value inside a set has the id and the day of the set.
    assert_eq!(
        read(&session.say(&["get", "spending", "amount", "--json"])),
        json!([
            { "id": ids[0], "date": "2026-12-03", "text": "42.50" },
            { "id": ids[1], "date": "2026-12-15", "text": "120" },
        ])
    );
}

#[test]
fn json_is_whole_whatever_is_in_it() {
    let mut session = Session::new();
    let text = "a \"quote\", a \\ and\na\ttab, é 日本";
    session.write(&[&["log", text], &["na\"me", "x", "y"]]);

    assert_eq!(
        read(&session.say(&["get", "log", "--json"]))[0]["text"],
        text
    );
    assert_eq!(
        read(&session.say(&["get", "na\"me", "--all", "--json"]))[0]["inside"][0]["text"],
        "y"
    );
    session.write(&[&["jobs", "z", "y"]]);
    session.write(&[&["delete", "jobs", "z", "-r"]]);
    assert_eq!(session.say(&["get", "jobs", "--json"]), "[]\n");
    let (mut session, _) = looped();
    read(&session.say(&["get", "programming", "--all", "--json"]));
}

#[test]
fn csv_has_a_column_for_each_detail() {
    let (mut session, _) = spending();

    assert_eq!(
        session.say(&["get", "spending", "--csv"]),
        "date,shop,amount\n2026-12-03,market,42.50\n2026-12-15,books,120\n"
    );
    assert_eq!(
        session.say(&["get", "spending", "amount", "--csv"]),
        "date,text\n2026-12-03,42.50\n2026-12-15,120\n"
    );

    session.write(&[
        &["spending", "Amount=5", "tag=a", "tag=b"],
        &["spending", "a gift, \"free\""],
    ]);
    assert_eq!(
        session.say(&["get", "spending", "--csv"]),
        "date,text,shop,amount,tag\n\
         2026-12-03,,market,42.50,\n\
         2026-12-15,,books,120,\n\
         2026-12-22,,,5,\"a, b\"\n\
         2026-12-22,\"a gift, \"\"free\"\"\",,,\n"
    );
}

#[test]
fn csv_leaves_out_sections_and_has_what_is_shared_once() {
    let mut session = Session::new();
    session.write(&[
        &["week", "lunch", "+", "week", "dinner", "pasta"],
        &["week", "busy"],
    ]);

    assert_eq!(
        session.say(&["get", "week", "--csv"]),
        "date,text\n2026-12-22,busy\n"
    );
    assert_eq!(
        session.say(&["get", "week", "--all", "--csv"]),
        "date,text\n2026-12-22,pasta\n2026-12-22,busy\n"
    );
    assert_eq!(session.say(&["get", "lunch", "--csv"]).lines().count(), 2);
}

#[test]
fn a_drawing_has_only_its_size() {
    let mut session = Session::new();
    let now = session.env.now;
    let drawn = session.things.change(now, |turn| {
        let spot = Spot {
            above: Some(turn.section(&["trip"])?),
            order: Order::Last,
        };
        turn.add_drawing(spot, b"lines")
    });
    drawn.unwrap();

    let drawing = &read(&session.say(&["get", "trip", "--json"]))[0];
    assert_eq!(drawing["drawing"], 5);
    assert_eq!(
        session.say(&["get", "trip", "--csv"]),
        "date,text\n2026-12-22,a drawing\n"
    );
    assert_eq!(session.say(&["get", "trip"]), "a drawing\n");
}

#[test]
fn one_form_at_a_time() {
    for flags in [["--json", "--csv"], ["--json", "--sum"], ["--avg", "--csv"]] {
        assert_eq!(
            stopped(&["tatl", "get", "log", flags[0], flags[1]]),
            ErrorKind::ArgumentConflict
        );
    }
}
