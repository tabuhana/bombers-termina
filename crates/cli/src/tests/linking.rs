use super::{Session, id_in};

const SAVED: &str = "The last thing you type is what gets saved.";
const BRAIN: &str = "Termina is the brain, Bombers Notebook is the package around it.";
const INSIDE: &str = "Bombers Notebook will run Termina inside it.";

#[test]
fn two_linked_sections_show_each_other() {
    let mut session = Session::new();
    let ids = session.write(&[&["termina", SAVED], &["bombers", BRAIN]]);
    assert_eq!(
        session.say(&["termina", "+", "bombers"]),
        "Linked termina and bombers\n"
    );
    let said = session.say(&["termina", "+", "bombers", INSIDE]);
    let both = id_in(&said);
    assert_eq!(said, format!("termina · bombers\n  {both}  {INSIDE}\n"));
    let [saved, brain] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["view", "termina"]),
        format!("termina\n  {saved}  {SAVED}\n\n  linked: bombers\n    {both}  {INSIDE}\n")
    );
    assert_eq!(
        session.say(&["view", "bombers"]),
        format!("bombers\n  {brain}  {BRAIN}\n\n  linked: termina\n    {both}  {INSIDE}\n")
    );
    assert_eq!(
        session.say(&["bombers", "+", "termina"]),
        "bombers and termina are already linked\n"
    );
    assert_eq!(
        session.say(&["get", "termina"]),
        format!("{SAVED}\n{INSIDE}\n")
    );
}

#[test]
fn a_parent_shows_the_headings_inside_and_each_thing_once() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["projects", "termina", "one"],
        &["projects", "bombers", "two"],
    ]);
    assert_eq!(
        session.say(&["projects", "termina", "+", "projects", "bombers"]),
        "Linked projects > termina and projects > bombers\n"
    );
    let both = session.write(&[&["projects", "termina", "+", "projects", "bombers", "three"]]);
    let [one, two] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["view", "projects"]),
        format!(
            "projects\n  termina\n    {one}  one\n\n    linked: projects > bombers\n      {}  three\n  \
             bombers\n    {two}  two\n\n    linked: projects > termina\n",
            both[0]
        )
    );
}

#[test]
fn what_is_shared_deep_down_is_under_its_own_section() {
    let mut session = Session::new();
    let said = session.say(&["a", "rust", "logic", "+", "b", "rust", "logic", "Sun."]);
    let id = id_in(&said);

    assert_eq!(
        said,
        format!(
            "a > rust > logic · b > rust > logic\n  {id}  Sun.\nNew: a, rust, logic, b, rust, logic\n"
        )
    );
    assert_eq!(
        session.say(&["view", "a"]),
        format!("a\n  rust\n    logic\n      linked: b > rust > logic\n        {id}  Sun.\n")
    );
}

#[test]
fn three_paths_link_every_two() {
    let mut session = Session::new();
    let ids = session.write(&[&["a", "1"], &["b", "2"], &["c", "3"]]);

    assert_eq!(
        session.say(&["a", "+", "b", "+", "c"]),
        "Linked a, b and c\n"
    );

    assert_eq!(
        session.say(&["view", "a"]),
        format!("a\n  {}  1\n\n  linked: b\n\n  linked: c\n", ids[0])
    );
    assert_eq!(
        session.say(&["view", "c"]),
        format!("c\n  {}  3\n\n  linked: a\n\n  linked: b\n", ids[2])
    );
    assert_eq!(
        session.say(&["b", "+", "c"]),
        "b and c are already linked\n"
    );
}

#[test]
fn a_piece_in_three_places_is_under_one_heading() {
    let mut session = Session::new();
    let ids = session.write(&[&["a", "+", "b", "+", "c", "Sun."]]);
    let id = &ids[0];

    assert_eq!(
        session.say(&["view", "a"]),
        format!("a\n  linked: b, c\n    {id}  Sun.\n")
    );
    assert_eq!(
        session.say(&["view", "c"]),
        format!("c\n  linked: a, b\n    {id}  Sun.\n")
    );
}

#[test]
fn a_piece_is_hung_by_its_id_from_the_last_place() {
    let mut session = Session::new();
    let ids = session.write(&[&["bombers", "Sun."], &["termina", "x"]]);
    let [sun, x] = &ids[..] else {
        panic!("{ids:?}");
    };
    let words = ["termina", "+", "bombers", &sun.to_uppercase()];

    assert_eq!(
        session.say(&words),
        format!("termina · bombers\n  {sun}  Sun.\n")
    );
    assert_eq!(
        session.say(&words),
        "Sun. is already there; to look at it: tatl view sun\n"
    );
    assert_eq!(
        session.say(&["view", "termina"]),
        format!("termina\n  {x}  x\n\n  linked: bombers\n    {sun}  Sun.\n")
    );
    assert_eq!(session.say(&["get", "bombers"]), "Sun.\n");
}

#[test]
fn a_piece_at_the_top_is_hung_by_its_name() {
    let mut session = Session::new();
    let ids = session.write(&[&["hello"]]);

    assert_eq!(
        session.say(&["termina", "+", "hello"]),
        format!("termina\n  {}  hello\nNew: termina\n", ids[0])
    );
}

#[test]
fn a_linked_section_stays_a_section_with_nothing_in_it() {
    let mut session = Session::new();
    session.write(&[&["hello"], &["bombers", "x"]]);

    assert_eq!(
        session.say(&["hello", "+", "bombers"]),
        "Linked hello and bombers\n"
    );
    assert_eq!(session.say(&["view"]), "hello\nbombers\n");
    assert_eq!(
        session.say(&["delete", "hello", "+", "bombers"]),
        "Unlinked hello and bombers\n"
    );
}

#[test]
fn a_link_that_can_not_be_is_refused_and_nothing_is_written() {
    let mut session = Session::new();
    session.write(&[
        &["biology", "plants", "leaf"],
        &["programming", "rust", "book"],
        &["hello"],
    ]);
    let before = session.things.last_change().unwrap();

    for (words, why) in [
        (
            &["biology", "+", "gardening", "plants"][..],
            "plants is a section in biology; to link it: tatl gardening + biology plants",
        ),
        (&["biology", "+", "plants"], "plants is already in biology"),
        (&["biology", "+", "biology"], "can't link biology to itself"),
        (&["hello", "+", "hello"], "can't link hello to itself"),
        (
            &["programming", "+", "programming", "rust"],
            "rust is already in programming",
        ),
        (
            &["programming", "rust", "+", "programming"],
            "rust is already in programming",
        ),
    ] {
        assert_eq!(session.say(words), format!("error: {why}\n"));
    }
    assert_eq!(session.things.last_change().unwrap(), before);
}

#[test]
fn a_link_is_taken_away_and_what_is_shared_stays() {
    let mut session = Session::new();
    session.write(&[&["a", "1"], &["b", "2"]]);
    assert_eq!(
        session.say(&["delete", "a", "+", "b"]),
        "error: a and b aren't linked\n"
    );
    session.write(&[&["a", "+", "b", "both"]]);
    assert_eq!(
        session.say(&["delete", "a", "+", "b"]),
        "error: a and b are linked by the 1 piece they share\n"
    );
    session.write(&[&["a", "+", "b"]]);

    assert_eq!(
        session.say(&["delete", "a", "+", "b", "-r"]),
        "Unlinked a and b\nThey still share 1 piece\n"
    );
    assert_eq!(session.say(&["get", "b"]), "2\nboth\n");
    assert_eq!(
        session.say(&["delete", "a", "+"]),
        "error: + goes between two places: tatl biology + gardening \"...\"\n"
    );
    assert_eq!(
        session.say(&["delete", "a", "+", "nowhere"]),
        "error: nothing at nowhere\n"
    );
}

#[test]
fn a_deleted_section_is_no_longer_linked() {
    let mut session = Session::new();
    let ids = session.write(&[&["a", "1"], &["b", "2"]]);
    session.write(&[&["a", "+", "b"], &["delete", "b", "-r"]]);

    assert_eq!(session.say(&["view", "a"]), format!("a\n  {}  1\n", ids[0]));
}
