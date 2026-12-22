use clap::error::ErrorKind;
use termina_core::Notebook;
use termina_core::store::MemoryStore;

use crate::args::{command, parse};
use crate::run::run;

struct Session {
    notebook: Notebook<MemoryStore>,
}

impl Session {
    fn new() -> Self {
        Self {
            notebook: Notebook::open(MemoryStore::default()).unwrap(),
        }
    }

    fn say(&mut self, words: &[&str]) -> String {
        let args = parse(std::iter::once("bnb").chain(words.iter().copied())).unwrap();
        let mut out = Vec::new();
        let done = args
            .into_command()
            .and_then(|command| run(command, &mut self.notebook, &mut out));
        match done {
            Ok(()) => masked(&String::from_utf8(out).unwrap()),
            Err(error) => format!("error: {error}\n"),
        }
    }

    fn person(&mut self, name: &str) -> String {
        last_word(&self.say(&["create", name, "-k", "person"]))
    }
}

fn masked(text: &str) -> String {
    let mut lines = String::new();
    for line in text.lines() {
        let parts = line
            .strip_prefix("  ")
            .and_then(|rest| rest.split_once(" · "));
        match parts {
            Some((date, rest)) if is_date(date) => {
                lines.push_str(&format!("  DATE · ID{}\n", &rest[6..]));
            }
            _ => lines.push_str(&format!("{line}\n")),
        }
    }
    lines
}

fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.chars().enumerate().all(|(i, c)| match i {
            4 | 7 => c == '-',
            _ => c.is_ascii_digit(),
        })
}

fn last_word(said: &str) -> String {
    said.lines()
        .next()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_string()
}

#[test]
fn the_commands_are_well_formed() {
    command().debug_assert();
}

#[test]
fn help_has_no_tagline() {
    assert_eq!(command().get_about(), None);
}

#[test]
fn one_word_without_create_is_not_a_note() {
    let mut bnb = Session::new();

    assert_eq!(
        bnb.say(&["serach"]),
        "error: no command called serach; to save a one-word note: bnb create serach\n"
    );
    assert_eq!(bnb.say(&["search", "word", "serach"]), "Nothing found\n");
    assert!(bnb.say(&["create", "Dune"]).starts_with("Saved "));
    assert_eq!(
        bnb.say(&["search", "word", "dune"]),
        "• Dune\n  DATE · ID\n"
    );
}

#[test]
fn text_with_a_space_is_short_for_create() {
    let mut bnb = Session::new();
    bnb.person("Sam Willson");

    let said = bnb.say(&["likes coffee", "-p", "sam-willson", "-t", "gift-ideas"]);
    assert!(
        said.starts_with("Saved ") && said.ends_with("\nNew tag: gift-ideas\n"),
        "{said}"
    );
    assert_eq!(
        bnb.say(&["view", "sam-willson"]),
        "Sam Willson\n(person)\n\ngift-ideas\n\
         • likes coffee\n  DATE · ID · Sam Willson · [gift-ideas]\n"
    );
}

#[test]
fn bnb_alone_prints_help() {
    let (kind, help) = shown(&["bnb"]);

    assert_eq!(kind, ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand);
    assert!(help.contains("\nFlags:\n"), "{help}");
}

fn shown(words: &[&str]) -> (ErrorKind, String) {
    let error = command().try_get_matches_from(words).unwrap_err();
    (error.kind(), error.to_string())
}

#[test]
fn help_lists_flags_and_ends_with_where_to_go_next() {
    let help = command().render_help().to_string();

    assert!(help.contains("\nFlags:\n"));
    assert!(help.contains("-v, --version"));
    assert!(help.contains("\nbnb \"some text\" is short for bnb create \"some text\".\n"));
    assert!(
        help.trim_end()
            .ends_with("Use \"bnb <command> --help\" for more about a command.")
    );
}

#[test]
fn every_commands_help_says_flags() {
    for words in [
        &["bnb", "--help"][..],
        &["bnb", "create", "-h"],
        &["bnb", "create", "kind", "--help"],
        &["bnb", "list", "tags", "--help"],
        &["bnb", "help", "edit"],
    ] {
        let (kind, help) = shown(words);

        assert_eq!(kind, ErrorKind::DisplayHelp, "{words:?}");
        assert!(help.contains("\nFlags:\n"), "{help}");
        assert!(!help.contains("Options:"), "{help}");
    }
}

#[test]
fn v_prints_the_version() {
    for flag in ["-v", "--version"] {
        let (kind, said) = shown(&["bnb", flag]);

        assert_eq!(kind, ErrorKind::DisplayVersion);
        assert_eq!(said, format!("bnb {}\n", env!("CARGO_PKG_VERSION")));
    }
    assert!(parse(["bnb", "-V"]).is_err());
}

#[test]
fn add_is_now_create() {
    assert!(parse(["bnb", "add", "hello"]).is_err());
}

#[test]
fn says_the_line_that_sets_up_completion() {
    let mut bnb = Session::new();

    for (shell, file, line) in [
        ("bash", "~/.bashrc", "source <(COMPLETE=bash bnb)"),
        ("zsh", "~/.zshrc", "source <(COMPLETE=zsh bnb)"),
        (
            "fish",
            "~/.config/fish/config.fish",
            "COMPLETE=fish bnb | source",
        ),
    ] {
        assert_eq!(
            bnb.say(&["completion", shell]),
            format!("Add this line to {file}, then open a new terminal:\n{line}\n")
        );
    }
    assert!(
        bnb.say(&["completion", "powershell"])
            .starts_with("Add this line to $PROFILE, ")
    );
}

#[test]
fn writes_about_someone_and_reads_their_page() {
    let mut bnb = Session::new();

    assert!(
        bnb.say(&["create", "Sam", "-k", "person"])
            .starts_with("Saved ")
    );
    let said = bnb.say(&[
        "create",
        "Loves lavender candles",
        "-p",
        "Sam",
        "-t",
        "gift ideas",
    ]);
    assert!(said.starts_with("Saved ") && said.ends_with("\nNew tag: gift ideas\n"));
    bnb.say(&["create", "Moved in April", "--page", "sam"]);

    assert_eq!(
        bnb.say(&["view", "Sam"]),
        "Sam\n\
         (person)\n\
         \n\
         gift ideas\n\
         • Loves lavender candles\n  DATE · ID · Sam · [gift ideas]\n\
         \n\
         Other\n\
         • Moved in April\n  DATE · ID · Sam\n"
    );
}

#[test]
fn names_are_typed_as_handles_and_shown_as_written() {
    let mut bnb = Session::new();
    bnb.person("Sam Willson");

    let first = bnb.say(&[
        "create",
        "Loves lavender candles",
        "-p",
        "sam-willson",
        "-t",
        "gift ideas",
    ]);
    assert!(first.ends_with("\nNew tag: gift ideas\n"), "{first}");
    let second = bnb.say(&[
        "create",
        "Wants a cookbook",
        "-p",
        "Sam Willson",
        "-t",
        "gift-ideas",
    ]);
    assert!(second.starts_with("Saved "), "{second}");
    assert!(!second.contains("New tag"), "{second}");

    let notes = "• Wants a cookbook\n  DATE · ID · Sam Willson · [gift ideas]\n\
                 • Loves lavender candles\n  DATE · ID · Sam Willson · [gift ideas]\n";
    let page = format!("Sam Willson\n(person)\n\ngift ideas\n{notes}");
    for typed in ["sam-willson", "Sam Willson", "sam willson"] {
        assert_eq!(bnb.say(&["view", typed]), page);
    }
    assert_eq!(
        bnb.say(&["search", "tag", "gift-ideas"]),
        format!("gift ideas\n{notes}")
    );
    assert_eq!(bnb.say(&["list", "tags"]), "gift ideas\n");
}

#[test]
fn hints_show_the_handle_that_was_looked_up() {
    let mut bnb = Session::new();
    let first = bnb.person("Sam Willson");
    let second = bnb.person("sam-willson");

    assert_eq!(
        bnb.say(&["view", "Sam Willson"]),
        format!(
            "error: 2 notes are called sam-willson; use one of their ids instead: \
             {first} (person), {second} (person)\n"
        )
    );
    assert_eq!(
        bnb.say(&["view", "Sam Wilson"]),
        "error: nothing called sam-wilson yet\n"
    );
    assert_eq!(
        bnb.say(&["search", "tag", "Gift Idea"]),
        "error: there is no tag called gift-idea\n"
    );
}

#[test]
fn a_page_shows_the_notes_own_text() {
    let mut bnb = Session::new();
    bnb.say(&["create", "Sam\n\nBorn in May", "-k", "person"]);
    bnb.say(&["create", "Rained all day", "--title", "Trip"]);

    assert_eq!(bnb.say(&["view", "sam"]), "Sam\n(person)\n  Born in May\n");
    assert_eq!(bnb.say(&["view", "Trip"]), "Trip\n  Rained all day\n");
}

#[test]
fn two_people_with_one_name_are_told_apart_by_id() {
    let mut bnb = Session::new();
    let first = bnb.person("Sam");
    let second = bnb.person("Sam");

    assert_eq!(
        bnb.say(&["create", "hello", "-p", "Sam"]),
        format!(
            "error: 2 notes are called sam; use one of their ids instead: \
             {first} (person), {second} (person)\n"
        )
    );
    assert!(
        bnb.say(&["create", "hello", "-p", &second])
            .starts_with("Saved")
    );
    assert_eq!(
        bnb.say(&["view", &second]),
        "Sam\n(person)\n\nOther\n• hello\n  DATE · ID · Sam\n"
    );
    assert_eq!(bnb.say(&["view", &first]), "Sam\n(person)\n");
}

#[test]
fn edits_a_note_by_its_id() {
    let mut bnb = Session::new();
    bnb.person("Sam");
    bnb.person("Alex");
    bnb.say(&["create", "kind", "recipe"]);
    let note = last_word(&bnb.say(&[
        "create",
        "Loves lavender candles",
        "-p",
        "Sam",
        "-t",
        "gifts",
    ]));

    let said = bnb.say(&[
        "edit",
        &note,
        "Loves lemon cake",
        "--title",
        "Cake",
        "-k",
        "recipe",
        "-p",
        "Alex",
        "--drop-page",
        "Sam",
        "-t",
        "food",
        "--drop-tag",
        "gifts",
    ]);

    assert_eq!(said, format!("Saved {note}\nNew tag: food\n"));
    assert_eq!(bnb.say(&["view", "Sam"]), "Sam\n(person)\n");
    assert_eq!(
        bnb.say(&["view", "Alex"]),
        "Alex\n(person)\n\nfood\n• Cake\n  Loves lemon cake\n  \
         DATE · ID · (recipe) · Alex · [food]\n"
    );

    bnb.say(&["edit", &note, "--no-title", "--no-kind"]);
    assert_eq!(
        bnb.say(&["search", "word", "lemon"]),
        "• Loves lemon cake\n  DATE · ID · Alex · [food]\n"
    );
}

#[test]
fn deletes_a_note_by_id_or_name() {
    let mut bnb = Session::new();
    let note = last_word(&bnb.say(&["create", "Loves lavender candles"]));
    bnb.say(&["create", "Bread"]);

    assert_eq!(
        bnb.say(&["delete", &note]),
        "Deleted: Loves lavender candles\n"
    );
    assert_eq!(bnb.say(&["search", "word", "lavender"]), "Nothing found\n");
    assert_eq!(
        bnb.say(&["delete", &note]),
        format!("error: nothing called {note} yet\n")
    );
    assert_eq!(bnb.say(&["delete", "bread"]), "Deleted: Bread\n");
}

#[test]
fn deleting_a_person_keeps_their_notes() {
    let mut bnb = Session::new();
    bnb.person("Sam");
    bnb.say(&["create", "Moved in April", "-p", "Sam"]);

    assert_eq!(bnb.say(&["delete", "Sam"]), "Deleted: Sam\n");
    assert_eq!(bnb.say(&["list", "person"]), "");
    assert_eq!(
        bnb.say(&["search", "word", "april"]),
        "• Moved in April\n  DATE · ID\n"
    );
}

#[test]
fn renames_a_person() {
    let mut bnb = Session::new();
    bnb.person("Sam");
    bnb.say(&["create", "Moved in April", "-p", "Sam"]);

    assert_eq!(
        bnb.say(&["rename", "Sam", "Samantha"]),
        "Renamed Sam to Samantha\n"
    );
    assert_eq!(
        bnb.say(&["view", "Samantha"]),
        "Samantha\n(person)\n\nOther\n• Moved in April\n  DATE · ID · Samantha\n"
    );
    assert_eq!(bnb.say(&["view", "Sam"]), "error: nothing called sam yet\n");
}

#[test]
fn creates_lists_renames_and_deletes_kinds() {
    let mut bnb = Session::new();
    assert_eq!(bnb.say(&["list", "kinds"]), "person\n");

    assert_eq!(
        bnb.say(&["create", "kind", "book"]),
        "Added the kind book\n"
    );
    assert_eq!(bnb.say(&["list", "kinds"]), "book\nperson\n");
    assert_eq!(
        bnb.say(&["create", "kind", "Book"]),
        "error: there is already a kind called book\n"
    );

    let dune = last_word(&bnb.say(&["create", "Dune", "--kind", "book"]));
    assert_eq!(
        bnb.say(&["rename", "kind", "book", "novel"]),
        "Renamed the kind book to novel\n"
    );
    assert_eq!(bnb.say(&["list", "novel"]), format!("Dune  {dune}\n"));
    assert_eq!(
        bnb.say(&["delete", "kind", "novel"]),
        "Deleted the kind novel; its notes stay\n"
    );
    assert_eq!(bnb.say(&["list", "kinds"]), "person\n");
    assert_eq!(bnb.say(&["view", "Dune"]), "Dune\n");
}

#[test]
fn an_unknown_kind_says_how_to_make_it() {
    let mut bnb = Session::new();
    let hint = "error: no kind called book yet; make it with: bnb create kind book\n";

    assert_eq!(bnb.say(&["create", "Dune", "-k", "book"]), hint);
    assert_eq!(bnb.say(&["list", "book"]), hint);
    assert_eq!(bnb.say(&["search", "book", "dune"]), hint);
}

#[test]
fn refuses_a_reserved_kind_name() {
    assert_eq!(
        Session::new().say(&["create", "kind", "Tags"]),
        "error: Tags is a word the commands use, so a kind can't be called that\n"
    );
}

#[test]
fn names_only_pages_that_are_there() {
    assert_eq!(
        Session::new().say(&["create", "hello", "-p", "Zed"]),
        "error: nothing called zed yet\n"
    );
}

#[test]
fn a_word_search_and_a_person_search_differ() {
    let mut bnb = Session::new();
    bnb.person("Sam Willson");
    bnb.say(&["create", "Sam likes tea"]);
    bnb.say(&["create", "Moved in April", "-p", "Sam Willson"]);

    let only_the_person = "• Sam Willson\n  DATE · ID · (person)\n";
    assert_eq!(bnb.say(&["search", "person", "sam"]), only_the_person);
    assert_eq!(bnb.say(&["search", "person"]), only_the_person);
    assert_eq!(bnb.say(&["search", "person", "piano"]), "Nothing found\n");
    assert_eq!(
        bnb.say(&["search", "word", "sam"]),
        "• Moved in April\n  DATE · ID · Sam Willson\n\
         • Sam likes tea\n  DATE · ID\n\
         • Sam Willson\n  DATE · ID · (person)\n"
    );
}

#[test]
fn lists_people_by_name() {
    let mut bnb = Session::new();
    let zoe = bnb.person("Zoe");
    let alex = bnb.person("alex");

    assert_eq!(
        bnb.say(&["list", "person"]),
        format!("alex  {alex}\nZoe  {zoe}\n")
    );
}

#[test]
fn a_titled_note_shows_its_title_first() {
    let mut bnb = Session::new();
    bnb.say(&[
        "create",
        "We left at six.\nIt rained.",
        "--title",
        "Trip",
        "-t",
        "holiday",
    ]);

    assert_eq!(
        bnb.say(&["search", "tag", "holiday"]),
        "holiday\n• Trip\n  We left at six.\n  It rained.\n  DATE · ID · [holiday]\n"
    );
}

#[test]
fn renaming_onto_a_tag_merges_and_deleting_keeps_notes() {
    let mut bnb = Session::new();
    bnb.say(&["create", "Loves lavender candles", "-t", "gifts"]);
    bnb.say(&["create", "Wants a cookbook", "-t", "gift ideas"]);

    assert_eq!(
        bnb.say(&["rename", "tag", "gifts", "gift ideas"]),
        "Merged gifts into gift ideas\n"
    );
    assert_eq!(bnb.say(&["list", "tags"]), "gift ideas\n");
    assert_eq!(
        bnb.say(&["rename", "tag", "gift ideas", "presents"]),
        "Renamed gift ideas into presents\n"
    );
    assert_eq!(
        bnb.say(&["delete", "tag", "presents"]),
        "Deleted the tag presents; its notes stay\n"
    );
    assert_eq!(bnb.say(&["list", "tags"]), "");
    assert!(
        bnb.say(&["search", "word", "cookbook"])
            .contains("Wants a cookbook")
    );
}

#[test]
fn exports_into_an_empty_folder_only() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("notes");
    let folder = folder.to_str().unwrap();
    let mut bnb = Session::new();
    bnb.say(&["create", "Loves lavender candles"]);
    bnb.say(&["create", "Moved in April"]);

    assert_eq!(
        bnb.say(&["export", folder]),
        format!("Exported 2 notes to {folder}\n")
    );
    assert!(bnb.say(&["export", folder]).starts_with("error: "));
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 2);
}

#[test]
fn search_forgives_a_typo() {
    let mut bnb = Session::new();
    bnb.say(&["create", "Loves lavender candles"]);

    assert_eq!(
        bnb.say(&["search", "word", "lavendr"]),
        "• Loves lavender candles\n  DATE · ID\n"
    );
    assert_eq!(bnb.say(&["search", "word", "piano"]), "Nothing found\n");
}
