use clap::error::ErrorKind;
use termina_core::store::MemoryStore;
use termina_core::{Notebook, is_reserved};

use crate::args::{Args, command, parse};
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
        let mut out = Vec::new();
        let done = parse(std::iter::once("bnb").chain(words.iter().copied()))
            .and_then(Args::into_command)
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
        if let Some(rest) = after_time(line) {
            lines.push_str(&format!("TIME{rest}\n"));
            continue;
        }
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

// What follows the date and time a history line starts with.
fn after_time(line: &str) -> Option<&str> {
    let (date, clock) = line.get(..16)?.split_once(' ')?;
    let clock_is_a_time = clock.len() == 5
        && clock.chars().enumerate().all(|(i, c)| match i {
            2 => c == ':',
            _ => c.is_ascii_digit(),
        });
    (is_date(date) && clock_is_a_time).then(|| &line[16..])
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
fn one_word_is_short_for_create() {
    let mut bnb = Session::new();
    bnb.person("Karolane");

    let said = bnb.say(&["baby", "-p", "karolane", "-t", "nicknames"]);
    let id = last_word(&said);
    assert_eq!(said, format!("Saved \"baby\"  {id}\nNew tag: nicknames\n"));
    assert_eq!(
        bnb.say(&["view", "karolane"]),
        "Karolane\n(person)\n\nnicknames\n\
         • baby\n  DATE · ID · Karolane · [nicknames]\n"
    );
}

#[test]
fn a_command_word_runs_the_command_unless_created() {
    let mut bnb = Session::new();

    assert_eq!(bnb.say(&["search", "word", "x"]), "Nothing found\n");

    for word in ["search", "tags"] {
        let said = bnb.say(&["create", word]);
        let id = last_word(&said);
        assert_eq!(said, format!("Saved \"{word}\"  {id}\n"));
        assert_eq!(bnb.say(&["view", word]), format!("{word}\n"));
    }
}

#[test]
fn the_shorthand_refuses_a_reserved_word() {
    let mut bnb = Session::new();
    bnb.person("Sam");

    for (words, word) in [
        (&["tags", "-p", "sam"][..], "tags"),
        (&["Kinds"], "Kinds"),
        (&["kind"], "kind"),
        (&["word"], "word"),
        (&["-p", "sam", "search"], "search"),
    ] {
        assert_eq!(
            bnb.say(words),
            format!(
                "error: {word} is a word bnb uses; \
                 to make a note of it: bnb create \"{word}\"\n"
            )
        );
    }
    assert_eq!(bnb.say(&["view", "Sam"]), "Sam\n(person)\n");
}

fn assert_reserved(commands: &clap::Command) {
    for sub in commands.get_subcommands() {
        assert!(is_reserved(sub.get_name()), "{}", sub.get_name());
        assert_reserved(sub);
    }
}

#[test]
fn every_command_word_is_reserved() {
    let mut commands = command();
    commands.build();

    assert_reserved(&commands);
}

#[test]
fn loose_words_are_asked_to_be_quoted() {
    let mut bnb = Session::new();
    let hint = "error: put a note with spaces in quotes: bnb \"likes coffee\"\n";

    for words in [
        &["likes", "coffee"][..],
        &["likes", "coffee", "-p", "sam"],
        &["likes", "-t", "gifts", "coffee"],
        &["-p", "sam", "likes", "coffee"],
    ] {
        assert_eq!(bnb.say(words), hint, "{words:?}");
    }
    assert_eq!(bnb.say(&["list"]), "No notes yet\n");
}

#[test]
fn the_shorthand_never_makes_a_kind() {
    let mut bnb = Session::new();

    assert_eq!(
        bnb.say(&["kind", "book"]),
        "error: no command called kind; to make a kind: bnb create kind \"book\"\n"
    );
    assert_eq!(
        bnb.say(&["kind", "science", "fiction"]),
        "error: no command called kind; to make a kind: bnb create kind \"science-fiction\"\n"
    );
    assert!(bnb.say(&["kind book"]).starts_with("Saved \"kind book\"  "));
    assert_eq!(bnb.say(&["list", "kinds"]), "person\n");
    assert!(
        bnb.say(&["Sam Willson", "-k", "person"])
            .starts_with("Saved ")
    );
}

#[test]
fn text_with_a_space_is_short_for_create() {
    let mut bnb = Session::new();
    bnb.person("Sam Willson");

    let said = bnb.say(&["likes coffee", "-p", "sam-willson", "-t", "gift-ideas"]);
    assert!(
        said.starts_with("Saved \"likes coffee\"  ") && said.ends_with("\nNew tag: gift-ideas\n"),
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
fn root_help_is_the_same_however_asked_and_leaves_out_the_shorthand() {
    let (_, help) = shown(&["bnb", "--help"]);
    for words in [&["bnb", "-h"][..], &["bnb", "help"]] {
        assert_eq!(shown(words).1, help, "{words:?}");
    }

    assert_eq!(help.matches("Usage:").count(), 1, "{help}");
    assert!(help.contains("Usage: bnb <COMMAND>\n\n"), "{help}");
    for absent in ["Arguments:", "--title", "--kind", "--page", "--tag"] {
        assert!(!help.contains(absent), "{absent}: {help}");
    }
    assert!(help.contains("-v, --version"), "{help}");
    assert!(
        help.trim_end()
            .ends_with("Use \"bnb <command> --help\" for more about a command."),
        "{help}"
    );
}

#[test]
fn create_help_still_lists_its_flags() {
    let (_, help) = shown(&["bnb", "create", "--help"]);

    assert!(help.contains("--page"), "{help}");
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
    assert!(said.starts_with("Saved ") && said.ends_with("\nNew tag: gift-ideas\n"));
    bnb.say(&["create", "Moved in April", "--page", "sam"]);

    assert_eq!(
        bnb.say(&["view", "Sam"]),
        "Sam\n\
         (person)\n\
         \n\
         gift-ideas\n\
         • Loves lavender candles\n  DATE · ID · Sam · [gift-ideas]\n\
         \n\
         Other\n\
         • Moved in April\n  DATE · ID · Sam\n"
    );
}

#[test]
fn notes_keep_their_names_while_tags_are_handles() {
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
    assert!(first.ends_with("\nNew tag: gift-ideas\n"), "{first}");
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

    let notes = "• Wants a cookbook\n  DATE · ID · Sam Willson · [gift-ideas]\n\
                 • Loves lavender candles\n  DATE · ID · Sam Willson · [gift-ideas]\n";
    let page = format!("Sam Willson\n(person)\n\ngift-ideas\n{notes}");
    for typed in ["sam-willson", "Sam Willson", "sam willson"] {
        assert_eq!(bnb.say(&["view", typed]), page);
    }
    assert_eq!(
        bnb.say(&["search", "tag", "gift-ideas"]),
        format!("gift-ideas\n{notes}")
    );
    assert_eq!(bnb.say(&["list", "tags"]), "gift-ideas\n");
}

#[test]
fn tags_and_kinds_are_saved_as_handles() {
    let mut bnb = Session::new();

    let said = bnb.say(&["create", "x", "-t", "Gift Ideas"]);
    assert!(
        said.starts_with("Saved ") && said.ends_with("\nNew tag: gift-ideas\n"),
        "{said}"
    );
    assert_eq!(
        bnb.say(&["search", "tag", "gift-ideas"]),
        "gift-ideas\n• x\n  DATE · ID · [gift-ideas]\n"
    );
    assert_eq!(
        bnb.say(&["create", "kind", "Science Fiction"]),
        "Added the kind science-fiction\n"
    );
    assert_eq!(bnb.say(&["list", "kinds"]), "person\nscience-fiction\n");
}

#[test]
fn a_tag_or_kind_needs_a_letter_or_number() {
    let mut bnb = Session::new();

    assert_eq!(
        bnb.say(&["create", "x", "-t", "🎁"]),
        "error: a tag needs at least one letter or number\n"
    );
    assert_eq!(
        bnb.say(&["create", "kind", "!!!"]),
        "error: a kind needs at least one letter or number\n"
    );
    assert_eq!(bnb.say(&["list", "tags"]), "");
    assert_eq!(bnb.say(&["list", "kinds"]), "person\n");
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
    let hint = "error: no kind called book yet; make it with: bnb create kind \"book\"\n";

    assert_eq!(bnb.say(&["create", "Dune", "-k", "book"]), hint);
    assert_eq!(bnb.say(&["list", "book"]), hint);
    assert_eq!(bnb.say(&["search", "book", "dune"]), hint);
    assert_eq!(
        bnb.say(&["create", "Dune", "-k", "science fiction"]),
        "error: no kind called science-fiction yet; \
         make it with: bnb create kind \"science-fiction\"\n"
    );
}

#[test]
fn refuses_a_reserved_kind_name() {
    for name in ["Tags", "view"] {
        assert_eq!(
            Session::new().say(&["create", "kind", name]),
            format!("error: {name} is a word the commands use, so a kind can't be called that\n")
        );
    }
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
fn list_on_its_own_prints_the_notebook_as_an_outline() {
    let mut bnb = Session::new();
    bnb.say(&["create", "kind", "book"]);
    bnb.say(&["create", "Dune", "-k", "book"]);
    bnb.person("Sam Willson");
    bnb.person("Karolane");
    for words in [
        &["create", "Loves lavender candles"][..],
        &["create", "mom"],
        &["create", "search", "-p", "karolane"],
        &["create", "baby", "-p", "karolane", "-t", "nicknames"],
        &["create", "Bakes bread", "-p", "sam-willson"],
        &[
            "create",
            "likes coffee",
            "-p",
            "sam-willson",
            "-t",
            "gift-ideas",
        ],
        &["create", "Sam lent me this", "-p", "dune"],
    ] {
        let said = bnb.say(words);
        assert!(said.starts_with("Saved "), "{said}");
    }

    assert_eq!(
        bnb.say(&["list"]),
        "Not on any page\n\
         • mom\n\
         • Loves lavender candles\n\
         \n\
         Karolane  (person)\n  \
         nicknames\n  \
         • baby\n  \
         Other\n  \
         • search\n\
         \n\
         Sam Willson  (person)\n  \
         gift-ideas\n  \
         • likes coffee\n  \
         Other\n  \
         • Bakes bread\n\
         \n\
         Dune  (book)\n  \
         Other\n  \
         • Sam lent me this\n"
    );
}

#[test]
fn a_heading_with_nothing_on_its_page_is_one_line() {
    let mut bnb = Session::new();
    bnb.person("Zoe");
    bnb.person("alex");

    assert_eq!(bnb.say(&["list"]), "alex  (person)\n\nZoe  (person)\n");
}

#[test]
fn headings_with_one_handle_show_their_ids() {
    let mut bnb = Session::new();
    bnb.say(&["create", "kind", "book"]);
    bnb.say(&["create", "Dune", "-k", "book"]);
    let first = bnb.person("Sam");
    let second = bnb.person("Sam");

    let said = bnb.say(&["list"]);

    // Ids made in the same millisecond sort either way.
    let either = [(&first, &second), (&second, &first)].map(|(one, other)| {
        format!("Sam  (person)  {one}\n\nSam  (person)  {other}\n\nDune  (book)\n")
    });
    assert!(either.contains(&said), "{said}");
}

#[test]
fn an_empty_notebook_says_so() {
    assert_eq!(Session::new().say(&["list"]), "No notes yet\n");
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
        "Merged gifts into gift-ideas\n"
    );
    assert_eq!(bnb.say(&["list", "tags"]), "gift-ideas\n");
    assert_eq!(
        bnb.say(&["rename", "tag", "gift ideas", "presents"]),
        "Renamed gift-ideas into presents\n"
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

#[test]
fn history_lists_the_changes_newest_first() {
    let mut bnb = Session::new();
    let sam = bnb.person("Sam Willson");
    let note = last_word(&bnb.say(&[
        "create",
        "Loves lavender candles",
        "-p",
        "sam-willson",
        "-t",
        "gift ideas",
    ]));
    bnb.say(&["edit", &note, "Loves lemon cake"]);

    assert_eq!(
        bnb.say(&["history"]),
        format!(
            "TIME  changed  Loves lemon cake  {note}\n\
             TIME  made  Loves lavender candles  {note}\n\
             TIME  made  tag gift-ideas\n\
             TIME  made  Sam Willson  {sam}\n\
             TIME  made  kind person\n"
        )
    );
    assert_eq!(
        bnb.say(&["history", &note]),
        "TIME  made\n  Loves lavender candles\n  pages: Sam Willson\n  tags: gift-ideas\n\
         \n\
         TIME  changed\n  Loves lemon cake\n  pages: Sam Willson\n  tags: gift-ideas\n"
    );
}

#[test]
fn a_version_shows_its_title_text_and_kind() {
    let mut bnb = Session::new();
    bnb.say(&[
        "create",
        "We left at six.\n\nIt rained.",
        "--title",
        "Trip",
        "-k",
        "person",
    ]);

    assert_eq!(
        bnb.say(&["history", "trip"]),
        "TIME  made\n  Trip\n  We left at six.\n\n  It rained.\n  kind: person\n"
    );
}

#[test]
fn a_deleted_note_has_its_history_under_its_id() {
    let mut bnb = Session::new();
    bnb.person("Sam");
    let note = last_word(&bnb.say(&[
        "create",
        "Loves lavender candles",
        "-p",
        "Sam",
        "-t",
        "gifts",
    ]));
    bnb.say(&["delete", &note]);
    bnb.say(&["delete", "Sam"]);
    bnb.say(&["delete", "tag", "gifts"]);

    let version = "  Loves lavender candles\n  pages: (deleted)\n  tags: (deleted)\n";
    assert_eq!(
        bnb.say(&["history", &note]),
        format!("TIME  made\n{version}\nTIME  deleted\n{version}")
    );
    assert_eq!(
        bnb.say(&["history", "loves-lavender-candles"]),
        "error: nothing called loves-lavender-candles yet\n"
    );
}

#[test]
fn history_stops_at_twenty_changes() {
    let mut bnb = Session::new();
    for number in 0..25 {
        bnb.say(&["create", &format!("note {number}")]);
    }

    let said = bnb.say(&["history"]);

    assert_eq!(said.lines().count(), 20);
    assert!(said.starts_with("TIME  made  note 24  "), "{said}");
}
