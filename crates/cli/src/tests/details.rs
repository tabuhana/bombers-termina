use termina_core::Version;

use super::{Session, id_in};

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

#[test]
fn details_at_the_end_are_one_set_shown_on_one_line() {
    let mut session = Session::new();

    let said = session.say(&["workout", "monday", "bench", "reps=12", "weight=60"]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!(
            "workout > monday > bench\n  {id}  reps 12, weight 60\nNew: workout, monday, bench\n"
        )
    );
    assert_eq!(
        session.say(&["view", "workout"]),
        format!("workout\n  monday\n    bench\n      {id}  reps 12, weight 60\n")
    );
    assert_eq!(
        session.say(&["get", "workout", "bench"]),
        "reps=12 weight=60\n"
    );
}

#[test]
fn a_set_is_saved_as_things_under_an_empty_written_one() {
    let mut session = Session::new();
    session.write(&[&["x", "reps=12"]]);

    let things: Vec<(String, bool)> = session
        .things
        .changes_since(0)
        .unwrap()
        .into_iter()
        .filter_map(|change| match change.version {
            Version::Thing(thing) => Some((thing.value, thing.written)),
            Version::Link(_) | Version::Tie(_) => None,
        })
        .collect();

    let saved = |value: &str, written| (value.to_string(), written);
    assert_eq!(
        things,
        [
            saved("x", false),
            saved("", true),
            saved("reps", false),
            saved("12", false),
        ]
    );
}

#[test]
fn a_detail_is_a_name_an_equals_sign_and_a_value() {
    let mut session = Session::new();

    for value in ["E = mc2", "https://a.b/?c=d", "2x=1", "=1"] {
        let said = session.say(&["notes", value]);
        let id = id_in(&said);
        assert!(
            said.starts_with(&format!("notes\n  {id}  {value}\n")),
            "{said}"
        );
    }
    let said = session.say(&["x", "a-b_2=c=d"]);
    let id = id_in(&said);
    assert_eq!(said, format!("x\n  {id}  a-b_2 c=d\nNew: x\n"));
}

#[test]
fn one_detail_at_the_top_is_enough() {
    let mut session = Session::new();

    let said = session.say(&["reps=12"]);
    let id = id_in(&said);
    assert_eq!(said, format!("{id}  reps 12\n"));
    assert_eq!(session.say(&["view"]), format!("{id}  reps 12\n"));
}

#[test]
fn plus_hangs_one_set_in_every_place() {
    let mut session = Session::new();

    let said = session.say(&["workout", "bench", "+", "log", "reps=12"]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!("workout > bench · log\n  {id}  reps 12\nNew: workout, bench, log\n")
    );
    assert_eq!(
        session.say(&["view", "log"]),
        format!("log\n  linked: workout > bench\n    {id}  reps 12\n")
    );
}

#[test]
fn details_go_last_or_nothing_is_written() {
    let mut session = Session::new();

    for words in [
        &["workout", "reps=12", "bench"][..],
        &["reps=12", "5"],
        &["a=1", "+", "log", "x"],
        &["a=1", "+", "b=2"],
    ] {
        assert_eq!(
            session.say(words),
            "error: details go last: tatl workout bench reps=12 weight=60\n"
        );
    }
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn a_detail_needs_a_value() {
    let mut session = Session::new();

    for word in ["reps=", "reps=   "] {
        assert_eq!(
            session.say(&["x", "weight=60", word]),
            "error: reps has no value\n"
        );
    }
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn a_name_twice_is_one_name_holding_both() {
    let mut session = Session::new();

    let said = session.say(&["x", "tag=a", "tag=b"]);
    let id = id_in(&said);
    assert_eq!(said, format!("x\n  {id}  tag a, tag b\nNew: x\n"));
    assert_eq!(
        session.say(&["view", "tag"]),
        format!("x > {id} > tag\n  a\n  b\n")
    );
    assert_eq!(session.say(&["get", "x"]), "tag=a tag=b\n");
}

#[test]
fn two_sets_alike_are_two_sets() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["reps=12"],
        &["reps=12"],
        &["x", "reps=12"],
        &["x", "reps=12"],
    ]);
    let [a, b, c, d] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["view"]),
        format!("{a}  reps 12\n{b}  reps 12\nx\n")
    );
    assert_eq!(
        session.say(&["view", "x"]),
        format!("x\n  {c}  reps 12\n  {d}  reps 12\n")
    );
}

#[test]
fn a_path_goes_through_a_set_as_through_any_left_out_step() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["workout", "monday", "bench", "reps=12"],
        &["workout", "friday", "bench", "reps=10"],
    ]);

    assert_eq!(session.say(&["get", "workout", "reps"]), "12\n10\n");
    assert_eq!(
        session.say(&["view", "monday", "reps"]),
        format!("workout > monday > bench > {} > reps\n  12\n", ids[0])
    );
}

#[test]
fn get_quotes_what_a_shell_would_take() {
    let mut session = Session::new();
    session.write(&[&[
        "bank",
        "shop=Corner Shop",
        "note=say \"hi\"",
        "mark=??",
        "pair=a&b",
        "path=a\\b c",
        "amount=-4.5",
    ]]);

    assert_eq!(
        session.say(&["get", "bank"]),
        concat!(
            r#"shop="Corner Shop" note="say \"hi\"" mark="??" pair="a&b" path="a\\b c" amount=-4.5"#,
            "\n"
        )
    );
}

#[test]
fn the_timeline_shows_a_set_once() {
    let mut session = Session::new();
    let ids = session.write(&[&["bank", "account", "shop=Tesco", "amount=40"]]);
    let shown = format!(
        "Tuesday, December 22, 2026\n  bank > account\n    {}  shop Tesco, amount 40\n",
        ids[0]
    );

    assert_eq!(session.say(&["timeline"]), shown);
    assert_eq!(session.say(&["timeline", "bank"]), shown);
    assert_eq!(session.say(&["timeline", "amount"]), shown);
}

#[test]
fn search_counts_a_hit_inside_a_set_as_the_set() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["bank", "shop=Tesco", "amount=40"],
        &["bank", "shop=Tesco", "amount=15", "note=amount owed"],
    ]);
    let [forty, fifteen] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["search", "tesco", "40"]),
        format!("bank\n  {forty}  shop Tesco, amount 40\n")
    );
    assert_eq!(
        session.say(&["search", "shop", "15"]),
        format!("bank\n  {fifteen}  shop Tesco, amount 15, note amount owed\n")
    );
    assert_eq!(
        session.say(&["search", "amount"]),
        format!(
            "bank\n  {fifteen}  shop Tesco, amount 15, note amount owed\n  {forty}  shop Tesco, amount 40\n"
        )
    );
}

#[test]
fn a_set_is_deleted_by_its_id_as_one_piece() {
    let mut session = Session::new();
    let ids = session.write(&[&["workout", "bench", "reps=12", "weight=60"]]);

    assert_eq!(
        session.say(&["delete", "workout", "bench", &ids[0]]),
        "Deleted from workout > bench\n  reps 12, weight 60\n"
    );
    assert_eq!(session.say(&["view", "workout"]), "workout\n  bench\n");
    assert_eq!(session.say(&["search", "reps"]), "Nothing found\n");
}

#[test]
fn a_set_counts_as_one_piece_in_a_section() {
    let mut session = Session::new();
    session.write(&[
        &["workout", "bench", "reps=12", "weight=60"],
        &["workout", "bench", "heavy"],
    ]);

    assert_eq!(
        session.say(&["delete", "workout", "bench"]),
        "error: bench has 2 pieces inside; to delete all of it, add -r\n"
    );
    assert_eq!(
        session.say(&["delete", "workout", "bench", "-r"]),
        "Deleted workout > bench and 2 pieces inside\n"
    );
}

#[test]
fn a_shared_set_is_taken_out_or_kept_by_its_text() {
    let mut session = Session::new();
    let ids = session.write(&[&["a", "+", "b", "+", "c", "reps=1"]]);

    assert_eq!(
        session.say(&["delete", "a", &ids[0]]),
        "Taken out of a\n  reps 1\nStill in: b, c\n"
    );
    assert_eq!(
        session.say(&["delete", "b", "-r"]),
        "Deleted b\nKept, since they are shared: reps 1\n"
    );
    assert_eq!(session.say(&["get", "c"]), "reps=1\n");
}

#[test]
fn a_set_is_moved_by_its_id_and_has_no_name_at_the_top() {
    let mut session = Session::new();
    let ids = session.write(&[&["reps=12"], &["a", "reps=12"]]);
    let [top, moved] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["move", "a", moved, "to", "top"]),
        format!("Moved to the top\n  {moved}  reps 12\n")
    );
    assert_eq!(
        session.say(&["view"]),
        format!("{top}  reps 12\na\n{moved}  reps 12\n")
    );
    assert_eq!(
        session.say(&["move", moved, "to", "top"]),
        "error: reps 12 is already there\n"
    );
    assert_eq!(
        session.say(&["move", moved, "to", "b"]),
        format!("Moved to b\n  {moved}  reps 12\nNew: b\n")
    );
}

#[test]
fn joining_two_sections_moves_their_sets_over() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["jobs", "rust", "reps=1"],
        &["programming", "rust", "reps=1"],
    ]);
    let [from, there] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["move", "jobs", "rust", "to", "programming"]),
        "Moved to programming\n  rust\nJoined with the rust already there\n"
    );
    assert_eq!(
        session.say(&["view", "programming"]),
        format!("programming\n  rust\n    {there}  reps 1\n    {from}  reps 1\n")
    );
}

// What Tab offers comes from these two.
#[test]
fn tab_never_offers_a_set_or_what_is_in_it() {
    let mut session = Session::new();
    session.write(&[&["reps=12"], &["bank", "reps=12"]]);
    let things = &session.things;

    assert_eq!(things.next_names(&[]).unwrap(), ["bank"]);
    assert!(things.next_names(&owned(&["bank"])).unwrap().is_empty());
    assert!(
        things
            .next_names(&owned(&["bank", "reps"]))
            .unwrap()
            .is_empty()
    );
    assert!(things.next_sections(&owned(&["bank"])).unwrap().is_empty());
}
