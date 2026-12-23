use super::Session;

fn video() -> (Session, Vec<String>) {
    let mut session = Session::new();
    let ids = session.write(&[
        &[
            "video editing",
            "projects",
            "Cut the intro down to 10 seconds.",
        ],
        &[
            "video editing",
            "projects",
            "wedding",
            "Send Sam the first draft.",
        ],
        &["video editing", "projects", "wedding", "Pick the music."],
    ]);
    (session, ids)
}

fn looped() -> (Session, String) {
    let mut session = Session::new();
    let ids = session.write(&[
        &["programming", "video editing", "x"],
        &["programming", "video editing", "+", "programming"],
    ]);
    (session, ids[0].clone())
}

#[test]
fn a_piece_is_deleted_by_its_id_in_any_case() {
    let (mut session, ids) = video();
    let typed = ids[0].to_uppercase();

    assert_eq!(
        session.say(&["delete", "video-editing", "projects", &typed]),
        "Deleted from video editing > projects\n  Cut the intro down to 10 seconds.\n"
    );
    assert_eq!(
        session.say(&["view", "projects"]),
        format!(
            "video editing > projects\n  wedding\n    {}  Send Sam the first draft.\n    {}  Pick the music.\n",
            ids[1], ids[2]
        )
    );
    assert_eq!(session.say(&["search", "intro"]), "Nothing found\n");
}

#[test]
fn a_piece_at_the_top_is_deleted_from_the_top() {
    let mut session = Session::new();
    let ids = session.write(&[&["biology"]]);

    assert_eq!(
        session.say(&["delete", &ids[0]]),
        "Deleted from the top\n  biology\n"
    );
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn a_section_that_holds_something_needs_r() {
    let (mut session, _) = video();
    let before = session.say(&["view", "video editing"]);

    assert_eq!(
        session.say(&["delete", "video-editing", "projects"]),
        "error: projects has 3 pieces inside; to delete all of it, add -r\n"
    );
    assert_eq!(session.say(&["view", "video editing"]), before);
    assert_eq!(
        session.say(&["delete", "video-editing", "projects", "wedding", "-r"]),
        "Deleted video editing > projects > wedding and 2 pieces inside\n"
    );
    assert_eq!(
        session.say(&["delete", "video-editing", "projects", "--recursive"]),
        "Deleted video editing > projects and 1 piece inside\n"
    );
    assert_eq!(session.say(&["view"]), "video editing\n");
}

#[test]
fn a_delete_path_is_exact_and_an_id_is_only_looked_for_there() {
    let (mut session, ids) = video();
    session.write(&[&["workout", "reps", "12"]]);
    let here = ["delete", "video-editing", "projects"];
    let has_no = "error: nothing in video editing > projects has the id";

    for id in ["zzzzzz", &ids[1], &ids[0][1..]] {
        let words = [here[0], here[1], here[2], id];
        assert_eq!(session.say(&words), format!("{has_no} {id}\n"));
    }
    assert_eq!(
        session.say(&["delete", "projects", &ids[0]]),
        "error: nothing at projects\n"
    );
    assert_eq!(
        session.say(&["delete", "video-editing", "projcts", "-r"]),
        "error: nothing at video editing > projcts\n"
    );
    assert_eq!(
        session.say(&["delete", "zzzzzz"]),
        "error: nothing in the top has the id zzzzzz\n"
    );
    assert_eq!(
        session.say(&["delete", "workout", "reps", "12", "-r"]),
        "error: 12 is a piece, not a section; delete it by its id\n"
    );
    assert_eq!(session.say(&["get", "reps"]), "12\n");
}

#[test]
fn an_empty_section_is_deleted_by_name() {
    let mut session = Session::new();
    let ids = session.write(&[&["a", "b", "c"]]);

    assert_eq!(
        session.say(&["delete", "a", "b", &ids[0]]),
        "Deleted from a > b\n  c\n"
    );
    assert_eq!(session.say(&["view", "a"]), "a\n  b\n");
    assert_eq!(session.say(&["delete", "a", "b"]), "Deleted a > b\n");
    assert_eq!(session.say(&["delete", "a", "-r"]), "Deleted a\n");
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn a_shared_section_is_only_taken_out() {
    let mut session = Session::new();
    session.write(&[
        &["programming", "rust", "a"],
        &["programming", "rust", "b"],
        &["programming", "rust", "c"],
        &["jobs", "+", "programming"],
    ]);

    assert_eq!(
        session.say(&["delete", "jobs", "programming"]),
        "error: programming has 3 pieces inside; to take it out of jobs, add -r (it stays in: the top)\n"
    );
    assert_eq!(
        session.say(&["delete", "programming"]),
        "error: programming has 3 pieces inside; to take it out of the top, add -r (it stays in: jobs)\n"
    );
    session.write(&[&["video editing", "+", "programming"]]);
    assert_eq!(
        session.say(&["delete", "jobs", "programming", "-r"]),
        "Taken out of jobs\n  programming\nStill in: the top, video editing\n"
    );
    assert_eq!(session.say(&["view", "jobs"]), "jobs\n");
    assert_eq!(
        session.say(&["get", "video editing", "programming"]),
        "rust\n"
    );
}

#[test]
fn a_shared_piece_is_gone_only_from_its_last_place() {
    let mut session = Session::new();
    let ids = session.write(&[&["biology", "+", "gardening", "Sun."]]);

    assert_eq!(
        session.say(&["delete", "biology", &ids[0]]),
        "Taken out of biology\n  Sun.\nStill in: gardening\n"
    );
    assert_eq!(
        session.say(&["delete", "gardening", &ids[0]]),
        "Deleted from gardening\n  Sun.\n"
    );
    assert_eq!(session.say(&["search", "sun"]), "Nothing found\n");
}

#[test]
fn what_is_shared_inside_a_deleted_section_is_kept_and_named() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["video editing", "projects", "a"],
        &["video editing", "projects", "b"],
        &["video editing", "projects", "c"],
        &["learning", "rust", "book"],
        &["video editing", "projects", "+", "learning", "rust"],
        &["video editing", "projects", "+", "learning", "scripts"],
    ]);

    assert_eq!(
        session.say(&["delete", "video-editing", "projects", "-r"]),
        "Deleted video editing > projects and 3 pieces inside\nKept, since they are shared: rust, scripts\n"
    );
    assert_eq!(
        session.say(&["view", "learning"]),
        format!(
            "learning\n  rust\n    {}  book\n  {}  scripts\n",
            ids[3], ids[5]
        )
    );
}

#[test]
fn a_loop_cut_off_from_the_top_is_deleted_whole() {
    let (mut session, _) = looped();

    assert_eq!(
        session.say(&["delete", "programming"]),
        "error: programming has 1 piece inside; to delete all of it, add -r\n"
    );
    assert_eq!(
        session.say(&["delete", "programming", "-r"]),
        "Deleted programming and 1 piece inside\n"
    );
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
    assert_eq!(session.say(&["search", "x"]), "Nothing found\n");
}

#[test]
fn a_link_back_around_a_loop_can_be_taken_out() {
    let (mut session, x) = looped();

    assert_eq!(
        session.say(&[
            "delete",
            "programming",
            "video-editing",
            "programming",
            "-r"
        ]),
        "Taken out of programming > video editing\n  programming\nStill in: the top\n"
    );
    assert_eq!(
        session.say(&["view", "programming"]),
        format!("programming\n  video editing\n    {x}  x\n")
    );
}

#[test]
fn what_a_loop_leads_back_to_is_kept() {
    let (mut session, _) = looped();

    assert_eq!(
        session.say(&["delete", "programming", "video-editing", "-r"]),
        "Deleted programming > video editing and 1 piece inside\nKept, since they are shared: programming\n"
    );
    assert_eq!(session.say(&["view"]), "programming\n");
    assert_eq!(session.say(&["view", "programming"]), "programming\n");
}

#[test]
fn a_write_names_an_emptied_section_and_makes_no_second_one() {
    let mut session = Session::new();
    let ids = session.write(&[&["workout", "monday", "12"]]);
    session.say(&["delete", "workout", "monday", &ids[0]]);

    let said = session.say(&["workout", "monday"]);
    assert!(said.contains("already there"), "{said}");
    assert_eq!(session.say(&["view", "workout"]), "workout\n  monday\n");
}
