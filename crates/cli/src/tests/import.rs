use std::fs;

use tempfile::TempDir;

use super::Session;

struct Files(TempDir);

impl Files {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn put(&self, name: &str, text: &str) -> String {
        let file = self.0.path().join(name);
        fs::write(&file, text).unwrap();
        file.to_str().unwrap().to_string()
    }
}

#[test]
fn a_csv_is_a_set_for_each_row() {
    let (mut session, files) = (Session::new(), Files::new());
    let csv =
        "Date,Shop Name,amount,note\n2026-12-03,market,42.50,\n,books,120,\"a gift, late\"\n,,,\n";
    let file = files.put("bank.CSV", csv);

    assert_eq!(
        session.say(&["import", "bank", "checking", &file]),
        "Added 2 pieces to bank > checking\n"
    );
    assert_eq!(
        session.say(&["get", "bank", "checking"]),
        "shop-name=market amount=42.50 date=2026-12-03\nshop-name=books amount=120 note=\"a gift, late\"\n"
    );
    assert_eq!(
        session.say(&["get", "bank", "checking", "amount", "--sum"]),
        "162.50\n"
    );
    session.say(&["undo"]);
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
    session.say(&["redo"]);
    assert_eq!(
        session.say(&["get", "bank", "checking", "amount", "--sum"]),
        "162.50\n"
    );
}

#[test]
fn json_that_get_gives_comes_back_the_same() {
    let (mut session, files) = (Session::new(), Files::new());
    session.write(&[
        &[
            "gym",
            "monday",
            "bench",
            "reps=12",
            "weight=60.50",
            "tag=b",
            "tag=a",
            "@dec3",
        ],
        &["gym", "monday", "felt good\nand strong"],
        &["gym", "empty", "x"],
        &["gym", "42"],
    ]);
    let ids = |text: String| -> String {
        text.lines()
            .map(|line| match line.split_once("\"id\": \"") {
                Some((before, after)) => format!("{before}{}\n", &after[6..]),
                None => format!("{line}\n"),
            })
            .collect()
    };
    let json = session.say(&["get", "gym", "--all", "--json"]);
    let file = files.put("gym.json", &json);

    assert_eq!(
        session.say(&["import", "copy", &file]),
        "Added 4 pieces to copy\n"
    );
    assert_eq!(
        ids(session.say(&["get", "copy", "--all", "--json"])),
        ids(json)
    );
}

#[test]
fn any_json_with_one_level_is_details() {
    let (mut session, files) = (Session::new(), Files::new());
    let json = r#"[
        { "shop": "market", "id": 7, "paid": true, "amount": 1.10, "tags": ["a", 2], "note": null },
        "just a text",
        {},
        { "date": "2026-12-03", "drawing": 5 }
    ]"#;
    let file = files.put("any.json", json);

    assert_eq!(
        session.say(&["import", "bank", &file]),
        "Added 2 pieces to bank\nLeft out 1 drawing; a file has only its size\n"
    );
    assert_eq!(
        session.say(&["get", "bank"]),
        "shop=market id=7 paid=true amount=1.10 tags=a tags=2\njust a text\n"
    );

    let one = files.put("one.json", r#"{ "shop": "books" }"#);
    assert_eq!(
        session.say(&["import", "one", &one]),
        "Added 1 piece to one\n"
    );
}

#[test]
fn a_text_is_cut_into_its_pieces() {
    let (mut session, files) = (Session::new(), Files::new());
    let file = files.put(
        "plants.md",
        "\u{feff}# Light\r\n\r\nPlants eat\r\nlight.\r\n- x=5\r\n- +\r\n",
    );

    assert_eq!(
        session.say(&["import", "biology", &file]),
        "Added 4 pieces to biology\n"
    );
    assert_eq!(
        session.say(&["get", "biology"]),
        "# Light\nPlants eat\nlight.\n- x=5\n- +\n"
    );
}

#[test]
fn one_wrong_row_and_nothing_is_saved() {
    let (mut session, files) = (Session::new(), Files::new());
    let tries = [
        (
            "a.csv",
            "date,amount\n2026-12-03,5\n12/24/2026,6\n",
            "row 3: 12/24/2026 is not a date; write it like 2026-12-14",
        ),
        ("b.csv", "a,b\n1,2\n3\n", "row 3 has 1 cell, not 2"),
        ("c.csv", "date,b\n2026-12-03,\n", "row 2 has only a date"),
        (
            "d.csv",
            "a,\n1,2\n",
            "row 2: \"\" can't be the name of a detail",
        ),
        (
            "e.csv",
            "a,2nd\n1,2\n",
            "row 2: a detail can't be called 2nd",
        ),
        ("f.csv", "a,b\n", "nothing in"),
        (
            "g.json",
            r#"[{ "a": 1 }, { "b": { "c": 1 } }]"#,
            "item 2, b has more levels in it than can be imported",
        ),
        ("h.json", "[1, 2", "can't read"),
        (
            "i.pdf",
            "text",
            "only a csv, json, txt or md file can be imported",
        ),
        (
            "j.json",
            r#"[{ "name": "x=1", "inside": ["y"] }]"#,
            "item 1 in x=1: a section can't be called x=1: a path couldn't name it",
        ),
    ];
    for (name, text, why) in tries {
        let file = files.put(name, text);
        let said = session.say(&["import", "bank", &file]);
        assert!(said.starts_with(&format!("error: {why}")), "{name}: {said}");
    }
    let nowhere = session.say(&["import", "bank", "nowhere.csv"]);
    assert!(
        nowhere.starts_with("error: can't open nowhere.csv"),
        "{nowhere}"
    );
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn an_import_needs_a_place_and_a_file() {
    let stopped = super::stopped(&["tatl", "import", "bank.csv"]);
    assert_eq!(stopped, clap::error::ErrorKind::TooFewValues);
}
