use super::{DAY, Session, looped};
use crate::file;

#[test]
fn a_piece_is_moved_by_its_id_and_new_steps_are_named() {
    let mut session = Session::new();
    let ids = session.write(&[&["jobs", "rust"]]);
    let id = &ids[0];

    assert_eq!(
        session.say(&["move", "jobs", id, "to", "programming"]),
        format!("Moved to programming\n  {id}  rust\nNew: programming\n")
    );
    assert_eq!(session.say(&["view"]), "jobs\nprogramming\n");
    assert_eq!(session.say(&["get", "programming"]), "rust\n");
    assert_eq!(session.say(&["get", "jobs"]), "");
    assert_eq!(
        session.say(&["move", "programming", id, "to", "top"]),
        format!("Moved to the top\n  {id}  rust\n")
    );
}

#[test]
fn a_section_is_moved_by_its_name() {
    let mut session = Session::new();
    let ids = session.write(&[&["design", "projects", "logo"]]);

    assert_eq!(
        session.say(&["move", "design", "projects", "to", "programming"]),
        "Moved to programming\n  projects\nNew: programming\n"
    );
    assert_eq!(
        session.say(&["view", "projects"]),
        format!("programming > projects\n  {}  logo\n", ids[0])
    );
}

#[test]
fn what_is_moved_goes_to_the_bottom_and_keeps_when_it_was_written() {
    let mut session = Session::new();
    let ids = session.write(&[&["a", "x"], &["b", "y"]]);
    let [x, y] = &ids[..] else {
        panic!("{ids:?}");
    };
    session.env.now += DAY;

    session.write(&[&["move", "a", x, "to", "b"]]);

    assert_eq!(
        session.say(&["view", "b"]),
        format!("b\n  {y}  y\n  {x}  x\n")
    );
    assert_eq!(
        session.say(&["timeline"]),
        format!("Tuesday, December 22, 2026\n  b\n    {y}  y\n    {x}  x\n")
    );
}

#[test]
fn move_needs_what_and_where_with_one_to_between() {
    let mut session = Session::new();
    session.write(&[&["jobs", "rust"]]);

    for words in [
        &["move"][..],
        &["move", "jobs", "rust"],
        &["move", "to", "top"],
        &["move", "jobs", "to"],
        &["move", "jobs", "to", "a", "to", "b"],
        &["move", "jobs", "to", "a", "+", "b"],
    ] {
        assert_eq!(
            session.say(words),
            "error: say what to move and where: bnb move jobs rust to programming\n"
        );
    }
    assert_eq!(session.say(&["view"]), "jobs\n");
}

#[test]
fn nothing_is_moved_inside_itself() {
    let mut session = Session::new();
    session.write(&[&["programming", "rust", "book"]]);
    let before = session.say(&["view", "programming"]);

    for to in [
        &["programming"][..],
        &["programming", "rust"],
        &["programming", "new"],
    ] {
        let words: Vec<&str> = ["move", "programming", "to"]
            .iter()
            .chain(to)
            .copied()
            .collect();
        assert_eq!(
            session.say(&words),
            "error: can't move programming inside itself\n"
        );
    }
    assert_eq!(session.say(&["view", "programming"]), before);
}

#[test]
fn moving_in_a_loop_never_cuts_it_off() {
    let (mut session, x) = looped();

    assert_eq!(
        session.say(&["move", "programming", "to", "programming", "video-editing"]),
        "error: can't move programming inside itself\n"
    );
    assert_eq!(
        session.say(&[
            "move",
            "programming",
            "video-editing",
            "programming",
            "to",
            "top"
        ]),
        "Moved to the top\n  programming\n"
    );
    assert_eq!(
        session.say(&["view", "programming"]),
        format!("programming\n  video editing\n    {x}  x\n")
    );
}

#[test]
fn moving_to_where_it_is_is_refused() {
    let mut session = Session::new();
    session.write(&[&["jobs", "rust", "x"]]);

    assert_eq!(
        session.say(&["move", "jobs", "rust", "to", "jobs"]),
        "error: rust is already there\n"
    );
    assert_eq!(
        session.say(&["move", "jobs", "to", "top"]),
        "error: jobs is already there\n"
    );
}

#[test]
fn moving_to_a_place_it_already_hangs_in_only_drops_the_old_one() {
    let mut session = Session::new();
    let rust = session.write(&[&["jobs", "rust"]]);
    let ids = session.write(&[&["learning", "+", "jobs", &rust[0]], &["jobs", "rust", "x"]]);

    assert_eq!(
        session.say(&["move", "jobs", "rust", "to", "learning"]),
        "Moved to learning\n  rust\n"
    );
    assert_eq!(session.say(&["view", "jobs"]), "jobs\n");
    assert_eq!(
        session.say(&["view", "rust"]),
        format!("learning > rust\n  {}  x\n", ids[1])
    );
}

#[test]
fn a_piece_is_not_a_second_of_its_name_at_the_top() {
    let mut session = Session::new();
    let ids = session.write(&[&["a"], &["jobs", "a"]]);

    assert_eq!(
        session.say(&["move", "jobs", &ids[1], "to", "top"]),
        "error: a is already there\n"
    );
    assert_eq!(session.say(&["get", "jobs"]), "a\n");
}

#[test]
fn sections_of_one_name_become_one_all_the_way_down() {
    let mut session = Session::new();
    let rust = session.write(&[&["jobs", "rust"]]);
    session.write(&[&["learning", "+", "jobs", &rust[0]]]);
    let ids = session.write(&[
        &["jobs", "rust", "apply"],
        &["jobs", "rust", "tools", "cargo"],
        &["programming", "rust", "book"],
        &["programming", "rust", "tools", "clippy"],
    ]);
    let [apply, cargo, book, clippy] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["move", "jobs", "rust", "to", "programming"]),
        "Moved to programming\n  rust\nJoined with the rust already there\n"
    );
    let inside = format!(
        "      {book}  book\n      tools\n        {clippy}  clippy\n        {cargo}  cargo\n      {apply}  apply\n"
    );
    assert_eq!(
        session.say(&["view", "programming"]),
        format!("programming\n  linked: learning\n    rust\n{inside}")
    );
    assert_eq!(
        session.say(&["view", "learning"]),
        format!("learning\n  linked: programming\n    rust\n{inside}")
    );
    assert_eq!(session.say(&["view", "jobs"]), "jobs\n");
}

#[test]
fn a_shared_section_inside_is_joined_in_every_place_it_hangs() {
    let mut session = Session::new();
    let tools = session.write(&[&["jobs", "rust", "tools"]]);
    session.write(&[&["kit", "+", "jobs", "rust", &tools[0]]]);
    let ids = session.write(&[
        &["jobs", "rust", "tools", "cargo"],
        &["programming", "rust", "tools", "clippy"],
    ]);

    session.write(&[&["move", "jobs", "rust", "to", "programming"]]);

    assert_eq!(
        session.say(&["view", "kit"]),
        format!(
            "kit\n  linked: programming > rust\n    tools\n      {}  clippy\n      {}  cargo\n",
            ids[1], ids[0]
        )
    );
}

#[test]
fn at_the_top_a_section_joins_a_piece_of_its_name() {
    let mut session = Session::new();
    let ids = session.write(&[&["rust"], &["jobs", "rust", "apply"]]);

    assert_eq!(
        session.say(&["move", "jobs", "rust", "to", "top"]),
        "Moved to the top\n  rust\nJoined with the rust already there\n"
    );
    assert_eq!(session.say(&["view"]), "rust\njobs\n");
    assert_eq!(
        session.say(&["view", "rust"]),
        format!("rust\n  {}  apply\n", ids[1])
    );
}

#[test]
fn a_section_can_join_the_one_it_is_in() {
    let mut session = Session::new();
    let ids = session.write(&[&["projects", "projects", "x"]]);

    assert_eq!(
        session.say(&["move", "projects", "projects", "to", "top"]),
        "Moved to the top\n  projects\nJoined with the projects already there\n"
    );
    assert_eq!(
        session.say(&["view", "projects"]),
        format!("projects\n  {}  x\n", ids[0])
    );
}

#[test]
fn deletes_and_moves_are_there_after_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::on(file::open_in(dir.path()).unwrap());
    let ids = session.write(&[&["a", "x"], &["a", "y"]]);
    let [x, y] = &ids[..] else {
        panic!("{ids:?}");
    };
    session.write(&[&["move", "a", x, "to", "b"], &["delete", "a", y]]);
    drop(session);

    let mut session = Session::on(file::open_in(dir.path()).unwrap());

    assert_eq!(session.say(&["view"]), "a\nb\n");
    assert_eq!(session.say(&["view", "b"]), format!("b\n  {x}  x\n"));
    assert_eq!(session.say(&["search", "y"]), "Nothing found\n");
}
