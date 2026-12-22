use clap::{CommandFactory, Parser};
use termina_core::Notebook;
use termina_core::store::MemoryStore;

use crate::args::Args;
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
        let args =
            Args::try_parse_from(std::iter::once("bombers").chain(words.iter().copied())).unwrap();
        let mut out = Vec::new();
        match run(args.command, &mut self.notebook, &mut out) {
            Ok(()) => masked(&String::from_utf8(out).unwrap()),
            Err(error) => format!("error: {error}\n"),
        }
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
fn writes_about_someone_and_reads_their_page() {
    let mut bombers = Session::new();

    assert!(
        bombers
            .say(&["add-person", "Sam"])
            .starts_with("Added Sam  ")
    );
    let said = bombers.say(&[
        "add-note",
        "Loves lavender candles",
        "-p",
        "Sam",
        "-t",
        "gift ideas",
    ]);
    assert!(said.starts_with("Saved ") && said.ends_with("\nNew tag: gift ideas\n"));
    bombers.say(&["add-note", "Moved in April", "--person", "sam"]);

    assert_eq!(
        bombers.say(&["Sam"]),
        "Sam\n\
         \n\
         gift ideas\n\
         • Loves lavender candles\n  DATE · ID · Sam · [gift ideas]\n\
         \n\
         Other\n\
         • Moved in April\n  DATE · ID · Sam\n"
    );
}

#[test]
fn a_name_alone_opens_that_page() {
    let mut bombers = Session::new();
    bombers.say(&["add-person", "Sam Lee"]);
    bombers.say(&["add-note", "Moved in April", "-p", "Sam Lee"]);

    let page = bombers.say(&["Sam", "Lee"]);
    assert_eq!(
        page,
        "Sam Lee\n\nOther\n• Moved in April\n  DATE · ID · Sam Lee\n"
    );
    assert_eq!(bombers.say(&["sam lee"]), page);
}

#[test]
fn someone_named_like_a_list_still_has_a_page() {
    let mut bombers = Session::new();
    bombers.say(&["add-person", "Tags"]);

    assert_eq!(bombers.say(&["tags"]), "Tags\n");
}

#[test]
fn help_has_no_tagline() {
    assert_eq!(Args::command().get_about(), None);
}

#[test]
fn a_titled_note_shows_its_title_first() {
    let mut bombers = Session::new();
    bombers.say(&[
        "add-note",
        "We left at six.\nIt rained.",
        "--title",
        "Trip",
        "-t",
        "holiday",
    ]);

    assert_eq!(
        bombers.say(&["search-tag", "holiday"]),
        "holiday\n• Trip\n  We left at six.\n  It rained.\n  DATE · ID · [holiday]\n"
    );
}

#[test]
fn names_only_people_who_are_there() {
    assert_eq!(
        Session::new().say(&["add-note", "hello", "-p", "Zed"]),
        "error: no one called Zed yet; add them with: bombers add-person \"Zed\"\n"
    );
}

#[test]
fn two_people_with_one_name_are_told_apart_by_id() {
    let mut bombers = Session::new();
    let first = last_word(&bombers.say(&["add-person", "Sam"]));
    let said = bombers.say(&["add-person", "Sam"]);
    let second = last_word(&said);

    assert!(
        said.ends_with("There are now 2 people called Sam; use their ids to tell them apart\n")
    );
    assert_eq!(
        bombers.say(&["add-note", "hello", "-p", "Sam"]),
        format!(
            "error: 2 people are called Sam; use one of their ids instead: {first}, {second}\n"
        )
    );
    assert!(
        bombers
            .say(&["add-note", "hello", "-p", &second])
            .starts_with("Saved")
    );
    assert_eq!(
        bombers.say(&[&second]),
        "Sam\n\nOther\n• hello\n  DATE · ID · Sam\n"
    );
}

#[test]
fn edits_a_note_by_its_id() {
    let mut bombers = Session::new();
    bombers.say(&["add-person", "Sam"]);
    bombers.say(&["add-person", "Alex"]);
    let note = last_word(&bombers.say(&[
        "add-note",
        "Loves lavender candles",
        "-p",
        "Sam",
        "-t",
        "gifts",
    ]));

    let said = bombers.say(&[
        "edit-note",
        &note,
        "Loves lemon cake",
        "--title",
        "Cake",
        "-p",
        "Alex",
        "--drop-person",
        "Sam",
        "-t",
        "food",
        "--drop-tag",
        "gifts",
    ]);

    assert_eq!(said, format!("Saved {note}\nNew tag: food\n"));
    assert_eq!(bombers.say(&["Sam"]), "Sam\n");
    assert_eq!(
        bombers.say(&["Alex"]),
        "Alex\n\nfood\n• Cake\n  Loves lemon cake\n  DATE · ID · Alex · [food]\n"
    );

    bombers.say(&["edit-note", &note, "--no-title"]);
    assert_eq!(
        bombers.say(&["search-word", "lemon"]),
        "• Loves lemon cake\n  DATE · ID · Alex · [food]\n"
    );
}

#[test]
fn deletes_a_note_by_its_id() {
    let mut bombers = Session::new();
    let note = last_word(&bombers.say(&["add-note", "Loves lavender candles"]));

    assert_eq!(
        bombers.say(&["delete-note", &note]),
        "Deleted: Loves lavender candles\n"
    );
    assert_eq!(bombers.say(&["search-word", "lavender"]), "Nothing found\n");
    assert!(
        bombers
            .say(&["delete-note", &note])
            .starts_with("error: no note")
    );
}

#[test]
fn renames_and_deletes_people_keeping_notes() {
    let mut bombers = Session::new();
    bombers.say(&["add-person", "Sam"]);
    bombers.say(&["add-note", "Moved in April", "-p", "Sam"]);

    assert_eq!(
        bombers.say(&["rename-person", "Sam", "Samantha"]),
        "Renamed Sam to Samantha\n"
    );
    assert!(bombers.say(&["Samantha"]).contains("Moved in April"));
    assert_eq!(
        bombers.say(&["delete-person", "Samantha"]),
        "Deleted Samantha; their notes stay\n"
    );
    assert_eq!(bombers.say(&["list-people"]), "");
    assert_eq!(
        bombers.say(&["search-word", "april"]),
        "• Moved in April\n  DATE · ID\n"
    );
}

#[test]
fn renaming_onto_a_tag_merges_and_deleting_keeps_notes() {
    let mut bombers = Session::new();
    bombers.say(&["add-note", "Loves lavender candles", "-t", "gifts"]);
    bombers.say(&["add-note", "Wants a cookbook", "-t", "gift ideas"]);

    assert_eq!(
        bombers.say(&["rename-tag", "gifts", "gift ideas"]),
        "Merged gifts into gift ideas\n"
    );
    assert_eq!(bombers.say(&["list-tags"]), "gift ideas\n");
    assert_eq!(
        bombers.say(&["delete-tag", "gift ideas"]),
        "Deleted the tag gift ideas; its notes stay\n"
    );
    assert_eq!(bombers.say(&["list-tags"]), "");
    assert!(
        bombers
            .say(&["search-word", "cookbook"])
            .contains("Wants a cookbook")
    );
}

#[test]
fn exports_into_an_empty_folder_only() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("notes");
    let folder = folder.to_str().unwrap();
    let mut bombers = Session::new();
    bombers.say(&["add-note", "Loves lavender candles"]);
    bombers.say(&["add-note", "Moved in April"]);

    assert_eq!(
        bombers.say(&["export", folder]),
        format!("Exported 2 notes to {folder}\n")
    );
    assert!(bombers.say(&["export", folder]).starts_with("error: "));
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 2);
}

#[test]
fn search_forgives_a_typo() {
    let mut bombers = Session::new();
    bombers.say(&["add-note", "Loves lavender candles"]);

    assert_eq!(
        bombers.say(&["search-word", "lavendr"]),
        "• Loves lavender candles\n  DATE · ID\n"
    );
    assert_eq!(bombers.say(&["search-word", "piano"]), "Nothing found\n");
}
