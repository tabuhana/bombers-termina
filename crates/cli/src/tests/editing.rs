use clap::error::ErrorKind;

use super::{Session, id_in, stopped};

#[test]
fn a_section_is_renamed_and_keeps_what_it_holds() {
    let mut session = Session::new();
    let ids = session.write(&[&["anna", "favorites", "color", "blue"]]);

    assert_eq!(
        session.say(&["edit", "anna", "favorites", "color", "colors"]),
        "anna > favorites\n  colors\n"
    );
    assert_eq!(
        session.say(&["view", "anna"]),
        format!("anna\n  favorites\n    colors\n      {}  blue\n", ids[0])
    );
    assert_eq!(
        session.say(&["edit", "anna", "favorites", "colors", "Colors"]),
        "anna > favorites\n  Colors\n"
    );
    assert_eq!(
        session.say(&["edit", "anna", "favorites", "colors", "Colors"]),
        "It is already Colors\n"
    );
}

#[test]
fn a_renamed_section_is_found_by_its_new_name() {
    let mut session = Session::new();
    session.write(&[&["anna", "color", "blue"]]);

    session.write(&[&["edit", "anna", "color", "shade"]]);

    assert_eq!(session.say(&["get", "anna", "shade"]), "blue\n");
    assert_eq!(session.say(&["get", "color"]), "error: nothing at color\n");
    assert_eq!(session.say(&["search", "shade"]), "anna\n  shade\n");
    assert_eq!(session.say(&["search", "color"]), "Nothing found\n");
}

#[test]
fn a_piece_is_reworded_by_its_id() {
    let mut session = Session::new();
    let ids = session.write(&[&["anna", "favorites", "iced coffee"], &["biology"]]);
    let [coffee, biology] = &ids[..] else {
        panic!("{ids:?}");
    };
    let words = ["edit", "anna", "favorites", coffee, "iced latte"];

    assert_eq!(
        session.say(&words),
        format!("anna > favorites\n  {coffee}  iced latte\n")
    );
    assert_eq!(session.say(&words), "It is already iced latte\n");
    assert_eq!(
        session.say(&["edit", biology, "botany"]),
        format!("{biology}  botany\n")
    );
    assert_eq!(session.say(&["search", "coffee"]), "Nothing found\n");
}

#[test]
fn a_thing_in_two_places_is_reworded_in_both() {
    let mut session = Session::new();
    let ids = session.write(&[&["biology", "+", "gardening", "Sun."]]);
    let id = &ids[0];

    assert_eq!(
        session.say(&["edit", "biology", id, "Rain."]),
        format!("biology · gardening\n  {id}  Rain.\n")
    );
    assert_eq!(
        session.say(&["view", "gardening"]),
        format!("gardening\n  linked: biology\n    {id}  Rain.\n")
    );
}

#[test]
fn new_text_may_start_with_a_dash() {
    let mut session = Session::new();
    let ids = session.write(&[&["list", "milk"]]);
    let id = &ids[0];

    for text in ["- buy bread", "-5", "-h", "--help"] {
        assert_eq!(
            session.say(&["edit", "list", id, text]),
            format!("list\n  {id}  {text}\n")
        );
    }
    assert_eq!(stopped(&["tatl", "edit", "--help"]), ErrorKind::DisplayHelp);
}

#[test]
fn a_set_is_edited_a_detail_at_a_time() {
    let mut session = Session::new();
    let ids = session.write(&[&["workout", "monday", "bench", "reps=12", "weight=60"]]);
    let id = &ids[0];
    let mut edit = |details: &[&str]| {
        let mut words = vec!["edit", "workout", "monday", "bench", id];
        words.extend(details);
        session.say(&words)
    };
    let now = |text: &str| format!("workout > monday > bench\n  {id}  {text}\n");

    assert_eq!(edit(&["weight=65"]), now("reps 12, weight 65"));
    assert_eq!(edit(&["note=easy"]), now("reps 12, weight 65, note easy"));
    assert_eq!(
        edit(&["reps=10", "weight=70"]),
        now("reps 10, weight 70, note easy")
    );
    assert_eq!(
        edit(&["Reps=10"]),
        "It is already reps 10, weight 70, note easy\n"
    );
    assert_eq!(
        edit(&["note=a", "note=b"]),
        now("reps 10, weight 70, note a, note b")
    );
    assert_eq!(edit(&["note=c"]), now("reps 10, weight 70, note c"));
    assert_eq!(
        edit(&["65"]),
        "error: to change a set, name the detail: weight=65\n"
    );
    assert_eq!(edit(&["reps=1", "weight="]), "error: weight has no value\n");
    assert_eq!(session.say(&["get", "bench"]), "reps=10 weight=70 note=c\n");
    assert_eq!(session.say(&["search", "easy"]), "Nothing found\n");
}

#[test]
fn text_that_looks_like_a_detail_is_taken_literally() {
    let mut session = Session::new();
    let ids = session.write(&[&["science", "energy"]]);
    let id = &ids[0];

    assert_eq!(
        session.say(&["edit", "science", id, "E=mc2"]),
        format!("science\n  {id}  E=mc2\n")
    );
    assert_eq!(
        session.say(&["edit", "science", id, "a=1", "b=2"]),
        "error: only a set takes more than one detail; for plain text, put it in quotes\n"
    );
    assert_eq!(session.say(&["get", "science"]), "E=mc2\n");
}

#[test]
fn a_rename_to_a_name_that_is_there_makes_the_two_one() {
    let mut session = Session::new();
    let ids = session.write(&[&["anna", "color", "red"], &["anna", "colors", "blue"]]);
    let [red, blue] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["edit", "anna", "color", "colors"]),
        "anna\n  colors\nJoined with the colors already there\n"
    );
    assert_eq!(
        session.say(&["view", "anna"]),
        format!("anna\n  colors\n    {blue}  blue\n    {red}  red\n")
    );
}

#[test]
fn a_rename_joins_in_every_place_it_hangs() {
    let mut session = Session::new();
    let color = session.write(&[&["a", "color"]]);
    session.write(&[
        &["b", "+", "a", &color[0]],
        &["a", "color", "x"],
        &["a", "colors", "y"],
        &["b", "colors", "z"],
    ]);

    assert_eq!(
        session.say(&["edit", "a", "color", "colors"]),
        "a · b\n  colors\nJoined with the colors already there\n"
    );
    assert_eq!(session.say(&["get", "a", "colors"]), "z\ny\nx\n");
    assert_eq!(session.say(&["get", "b", "colors"]), "z\ny\nx\n");
}

#[test]
fn at_the_top_a_renamed_section_joins_and_a_piece_is_refused() {
    let mut session = Session::new();
    let ids = session.write(&[&["rust"], &["crab", "apply"], &["jobs", "x"]]);
    let rust = &ids[0];

    assert_eq!(
        session.say(&["edit", rust, "Jobs"]),
        "error: Jobs is already there\n"
    );
    assert_eq!(
        session.say(&["view"]),
        format!("{rust}  rust\ncrab\njobs\n")
    );
    assert_eq!(
        session.say(&["edit", "crab", "rust"]),
        "rust\nJoined with the rust already there\n"
    );
    assert_eq!(session.say(&["view"]), "rust\njobs\n");
    assert_eq!(session.say(&["get", "rust"]), "apply\n");
}

#[test]
fn edit_refuses_and_saves_nothing() {
    let mut session = Session::new();
    session.write(&[&["anna", "color", "blue"]]);
    let before = session.things.last_change().unwrap();
    let usage =
        "error: say what to change and its new text: tatl edit anna favorites color colors\n";

    for words in [&["edit"][..], &["edit", "anna"], &["edit", "a=1", "b=2"]] {
        assert_eq!(session.say(words), usage);
    }
    assert_eq!(
        session.say(&["edit", "anna", "color", " "]),
        "error: an empty word can't be written\n"
    );
    assert_eq!(
        session.say(&["edit", "nobody", "color", "x"]),
        "error: nothing at nobody\n"
    );
    assert_eq!(
        session.say(&["edit", "anna", "zzzzzz", "x"]),
        "error: nothing in anna has the id zzzzzz\n"
    );
    for name in ["a=b", "+"] {
        assert_eq!(
            session.say(&["edit", "anna", "color", name]),
            format!("error: a section can't be called {name}: a path couldn't name it\n")
        );
    }
    assert_eq!(session.things.last_change().unwrap(), before);
}

#[test]
fn edit_only_counts_first() {
    let mut session = Session::new();

    let said = session.say(&["video", "edit"]);

    assert_eq!(
        said,
        format!("video\n  {}  edit\nNew: video\n", id_in(&said))
    );
}
