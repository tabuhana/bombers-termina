use clap::error::ErrorKind;

use super::{Session, stopped};

fn worked(session: &mut Session, path: &[&str]) -> Vec<String> {
    ["--sum", "--avg", "--min", "--max"]
        .iter()
        .map(|flag| {
            let mut words = vec!["get"];
            words.extend(path);
            words.push(flag);
            session.say(&words)
        })
        .collect()
}

#[test]
fn a_detail_of_many_sets_is_added_up() {
    let mut session = Session::new();
    session.write(&[
        &["spending", "shop=market", "amount=42.50", "@dec3"],
        &["spending", "shop=books", "amount=120", "@dec15"],
    ]);

    assert_eq!(
        worked(&mut session, &["spending", "amount"]),
        ["162.50\n", "81.25\n", "42.50\n", "120\n"]
    );
}

#[test]
fn pieces_are_added_up_exactly() {
    let mut session = Session::new();
    session.write(&[&["log", "0.1"], &["log", "0.2"], &["log", "-1"]]);

    assert_eq!(
        worked(&mut session, &["log"]),
        ["-0.7\n", "-0.23\n", "-1\n", "0.2\n"]
    );
}

#[test]
fn a_section_called_a_number_is_not_one() {
    let mut session = Session::new();
    session.write(&[&["trips", "2026", "5"], &["trips", "3"]]);

    assert_eq!(session.say(&["get", "trips"]), "2026\n3\n");
    assert_eq!(session.say(&["get", "trips", "--sum"]), "3\n");
    assert_eq!(session.say(&["get", "trips", "--all", "--sum"]), "8\n");
}

#[test]
fn one_number_in_two_places_counts_once() {
    let mut session = Session::new();
    session.write(&[&["week", "lunch", "+", "week", "dinner", "12"]]);

    assert_eq!(session.say(&["get", "week", "--all", "--sum"]), "12\n");
}

#[test]
fn text_is_left_out_and_text_alone_is_refused() {
    let mut session = Session::new();
    session.write(&[&["weight", "80.2"], &["weight", "80 kg"], &["log", "calm"]]);
    session.write(&[&["spending", "amount=5"]]);

    assert_eq!(session.say(&["get", "weight", "--sum"]), "80.2\n");
    for place in ["log", "spending"] {
        assert_eq!(
            session.say(&["get", place, "--sum"]),
            format!(
                "error: nothing in {place} is a number; \
                 a detail is named last: tatl get workout bench weight --sum\n"
            )
        );
    }
    assert_eq!(
        session.say(&["get", "nowhere", "--sum"]),
        "error: nothing at nowhere\n"
    );
}

#[test]
fn a_whole_path_is_the_only_match() {
    let mut session = Session::new();
    session.write(&[
        &["weight", "81.4"],
        &["weight", "80.2"],
        &["workout", "bench", "reps=12", "weight=60"],
        &["workout", "squat", "reps=8", "weight=90"],
    ]);

    assert_eq!(session.say(&["get", "weight"]), "81.4\n80.2\n");
    assert_eq!(session.say(&["get", "weight", "--min"]), "80.2\n");
    // No whole path, so steps may be left out.
    assert_eq!(session.say(&["get", "workout", "weight"]), "60\n90\n");
    assert_eq!(
        session.say(&["get", "workout", "squat", "weight", "--max"]),
        "90\n"
    );
    assert_eq!(session.say(&["get", "reps", "--sum"]), "20\n");
}

#[test]
fn a_piece_of_the_name_is_no_place_to_look_in() {
    let mut session = Session::new();
    session.write(&[&["weight"], &["workout", "bench", "weight=60"]]);

    assert_eq!(session.say(&["get", "weight"]), "60\n");
}

#[test]
fn one_flag_at_a_time() {
    assert_eq!(
        stopped(&["tatl", "get", "log", "--sum", "--avg"]),
        ErrorKind::ArgumentConflict
    );
}
