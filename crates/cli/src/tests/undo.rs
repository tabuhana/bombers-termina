use clap::error::ErrorKind;

use super::{Session, stopped};

#[test]
fn an_undone_write_says_where_it_was() {
    let mut session = Session::new();
    let ids = session.write(&[&["anna", "favorites", "color", "blue"]]);

    assert_eq!(
        session.say(&["undo"]),
        format!(
            "Undid the write\nanna > favorites > color\n  {}  blue\n",
            ids[0]
        )
    );
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
    assert_eq!(session.say(&["undo"]), "Nothing to undo\n");
}

#[test]
fn an_undone_write_of_each_shape() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["biology"],
        &["bank", "shop=Tesco"],
        &["science", "+", "gardening", "Sun."],
        &["learning", "rust"],
        &["jobs", "+", "learning"],
    ]);

    assert_eq!(session.say(&["undo"]), "Undid the link\nlearning\n");
    session.say(&["undo"]);
    assert_eq!(
        session.say(&["undo"]),
        format!("Undid the write\nscience · gardening\n  {}  Sun.\n", ids[2])
    );
    assert_eq!(
        session.say(&["undo"]),
        format!("Undid the write\nbank\n  {}  shop Tesco\n", ids[1])
    );
    assert_eq!(
        session.say(&["undo"]),
        format!("Undid the write\n{}  biology\n", ids[0])
    );
}

#[test]
fn an_undone_delete_says_where_it_is_again() {
    let mut session = Session::new();
    let ids = session.write(&[&["anna", "favorites", "iced coffee"]]);
    let id = &ids[0];

    session.write(&[&["delete", "anna", "favorites", id]]);
    assert_eq!(
        session.say(&["undo"]),
        format!("Undid the delete\nanna > favorites\n  {id}  iced coffee\n")
    );
    session.write(&[&["delete", "anna", "favorites", "-r"]]);
    assert_eq!(
        session.say(&["undo"]),
        "Undid the delete\nanna\n  favorites\n"
    );
    assert_eq!(session.say(&["get", "favorites"]), "iced coffee\n");
}

#[test]
fn an_undone_move_and_edit_say_where_it_is_again() {
    let mut session = Session::new();
    let ids = session.write(&[&["jobs", "rust", "x"]]);
    let id = &ids[0];
    let before = format!("jobs\n  rust\n    {id}  x\n");

    session.write(&[&["move", "jobs", "rust", "to", "programming"]]);
    assert_eq!(session.say(&["undo"]), "Undid the move\njobs\n  rust\n");
    assert_eq!(session.say(&["view"]), "jobs\n");
    session.write(&[&["edit", "jobs", "rust", "crab"]]);
    assert_eq!(session.say(&["undo"]), "Undid the edit\njobs\n  rust\n");
    assert_eq!(session.say(&["view", "jobs"]), before);
}

#[test]
fn a_redone_write_delete_and_edit_say_where_it_is() {
    let mut session = Session::new();
    let ids = session.write(&[&["anna", "favorites", "iced coffee"]]);
    let id = &ids[0];
    let placed = format!("anna > favorites\n  {id}  iced coffee\n");

    session.say(&["undo"]);
    assert_eq!(session.say(&["redo"]), format!("Redid the write\n{placed}"));
    session.write(&[&["delete", "anna", "favorites", id]]);
    session.say(&["undo"]);
    assert_eq!(
        session.say(&["redo"]),
        format!("Redid the delete\n{placed}")
    );
    assert_eq!(session.say(&["get", "favorites"]), "");
    session.write(&[&["edit", "anna", "favorites", "likes"]]);
    session.say(&["undo"]);
    assert_eq!(session.say(&["redo"]), "Redid the edit\nanna\n  likes\n");
}

#[test]
fn a_redone_edit_or_move_that_joins_says_so() {
    let joined = "Joined with the section already there\n";
    let mut session = Session::new();
    session.write(&[
        &["anna", "color", "blue"],
        &["anna", "colors", "red"],
        &["edit", "anna", "color", "colors"],
        &["undo"],
    ]);
    assert_eq!(
        session.say(&["redo"]),
        format!("Redid the edit\nanna\n  color\n{joined}")
    );
    assert_eq!(session.say(&["undo"]), "Undid the edit\nanna\n  color\n");

    session.write(&[
        &["bob", "color", "green"],
        &["move", "bob", "color", "to", "anna"],
        &["undo"],
    ]);
    assert_eq!(
        session.say(&["redo"]),
        format!("Redid the move\nbob\n  color\n{joined}")
    );
}

#[test]
fn a_redone_link_says_what_was_linked() {
    let mut session = Session::new();
    session.write(&[&["learning", "rust"], &["jobs", "+", "learning"]]);

    session.say(&["undo"]);
    assert_eq!(session.say(&["redo"]), "Redid the link\nlearning\n");
}

#[test]
fn redo_with_nothing_undone_says_so() {
    let mut session = Session::new();
    assert_eq!(session.say(&["redo"]), "Nothing to redo\n");

    session.write(&[&["biology"]]);

    assert_eq!(session.say(&["redo"]), "Nothing to redo\n");
}

#[test]
fn redo_takes_no_words_and_only_counts_first() {
    assert_eq!(
        stopped(&["tatl", "redo", "that"]),
        ErrorKind::UnknownArgument
    );
    let mut session = Session::new();
    session.write(&[&["vim", "redo"]]);
    assert_eq!(session.say(&["get", "vim"]), "redo\n");
}

#[test]
fn undo_takes_no_words_and_only_counts_first() {
    assert_eq!(
        stopped(&["tatl", "undo", "that"]),
        ErrorKind::UnknownArgument
    );
    let mut session = Session::new();
    session.write(&[&["vim", "undo"]]);
    assert_eq!(session.say(&["get", "vim"]), "undo\n");
}
