mod data;
mod dates;
mod delete;
mod details;
mod editing;
mod import;
mod linking;
mod moving;
mod numbers;
mod undo;

use std::time::{Duration, SystemTime};

use clap::error::ErrorKind;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use termina_core::Things;

use crate::args::{command, parse};
use crate::file;
use crate::run::{Env, run};

const DAY: Duration = Duration::from_secs(86_400);

struct Session {
    things: Things,
    env: Env,
}

impl Session {
    fn new() -> Self {
        Self::on(Things::in_memory().unwrap())
    }

    // Noon on Tuesday the 22nd of December 2026.
    fn on(things: Things) -> Self {
        let noon: Timestamp = "2026-12-22T12:00:00Z".parse().unwrap();
        Self {
            things,
            env: Env {
                width: None,
                zone: TimeZone::UTC,
                now: SystemTime::from(noon),
            },
        }
    }

    fn say(&mut self, words: &[&str]) -> String {
        let command = parse(std::iter::once("tatl").chain(words.iter().copied()))
            .unwrap_or_else(|error| panic!("{error}"));
        let mut out = Vec::new();
        match run(command, &mut self.things, &self.env, &mut out) {
            Ok(()) => String::from_utf8(out).unwrap(),
            Err(error) => format!("error: {error}\n"),
        }
    }

    // Gives the id each line printed, empty where it printed none.
    fn write(&mut self, lines: &[&[&str]]) -> Vec<String> {
        lines
            .iter()
            .map(|words| {
                let said = self.say(words);
                assert!(!said.starts_with("error"), "{said}");
                id_in(&said)
            })
            .collect()
    }
}

// `programming > video editing > programming`, with x in it. No command hangs a
// section, so this is one in two places that then joins the one it is inside.
fn looped() -> (Session, String) {
    let mut session = Session::new();
    let ids = session.write(&[
        &["programming", "video editing", "x"],
        &["again"],
        &["programming", "video editing", "+", "again"],
        &["again", "y"],
        &["edit", "again", "programming"],
    ]);
    session.write(&[&["delete", "programming", &ids[3]]]);
    (session, ids[0].clone())
}

// The id printed before a value: what comes before the first two spaces.
fn id_in(said: &str) -> String {
    let id = said
        .lines()
        .find_map(|line| line.trim_start().split_once("  "))
        .map_or("", |(id, _)| id);
    assert!(id.is_empty() || id.len() == 6, "{said}");
    id.to_string()
}

fn workout() -> Session {
    let mut session = Session::new();
    session.write(&[
        &["workout", "monday", "bench", "reps", "12"],
        &["workout", "monday", "bench", "reps", "14"],
    ]);
    session
}

#[test]
fn writing_shows_the_path_the_value_and_the_new_steps() {
    let mut session = Session::new();
    session.write(&[&["workout", "monday", "x"]]);

    let said = session.say(&["Workout", "Monday", "bench", "reps", "12"]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!("workout > monday > bench > reps\n  {id}  12\nNew: bench, reps\n")
    );
    let said = session.say(&["workout", "monday", "bench", "reps", "12"]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!("workout > monday > bench > reps\n  {id}  12\n")
    );
    let said = session.say(&["biology"]);
    assert_eq!(said, format!("{}  biology\n", id_in(&said)));
}

#[test]
fn names_match_without_capitals_spaces_or_punctuation() {
    let mut session = Session::new();
    let candles = session.write(&[&["Gift Ideas", "candles"]]);

    let said = session.say(&["gift-ideas!", "socks"]);
    let socks = id_in(&said);
    assert_eq!(said, format!("Gift Ideas\n  {socks}  socks\n"));
    assert_eq!(
        session.say(&["view", "GIFT ideas"]),
        format!("Gift Ideas\n  {}  candles\n  {socks}  socks\n", candles[0])
    );
}

#[test]
fn a_step_is_only_looked_for_under_the_one_before() {
    let mut session = workout();

    let said = session.say(&["bench", "10"]);
    assert_eq!(said, format!("bench\n  {}  10\nNew: bench\n", id_in(&said)));
}

#[test]
fn a_value_that_holds_things_names_that_place() {
    let mut session = Session::new();
    session.write(&[&["programming", "rust", "book"]]);

    assert_eq!(
        session.say(&["programming", "Rust"]),
        "programming > rust is already there; to look at it: tatl view programming rust\n"
    );
    assert_eq!(session.say(&["get", "programming"]), "rust\n");
}

#[test]
fn the_top_has_one_thing_per_name() {
    let mut session = Session::new();
    let ids = session.write(&[&["biology"]]);

    assert_eq!(
        session.say(&["Biology"]),
        "biology is already there; to look at it: tatl view biology\n"
    );
    assert_eq!(session.say(&["view"]), format!("{}  biology\n", ids[0]));
}

#[test]
fn a_step_prefers_the_thing_that_holds_things() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["log", "calm"],
        &["log", "calm"],
        &["log", "calm", "why", "rain"],
        &["log", "calm", "when", "night"],
    ]);
    let [_, calm, rain, night] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["view", "log"]),
        format!(
            "log\n  calm\n    why\n      {rain}  rain\n    when\n      {night}  night\n  {calm}  calm\n"
        )
    );
}

#[test]
fn plus_writes_one_thing_in_two_places() {
    let mut session = Session::new();

    let said = session.say(&["science", "biology", "+", "hobbies", "gardening", "x"]);
    let x = id_in(&said);
    assert_eq!(
        said,
        format!(
            "science > biology · hobbies > gardening\n  {x}  x\nNew: science, biology, hobbies, gardening\n"
        )
    );
    assert_eq!(
        session.say(&["view", "biology"]),
        format!("science > biology\n  linked: hobbies > gardening\n    {x}  x\n")
    );
    assert_eq!(session.say(&["timeline"]).matches("  x\n").count(), 1);
}

#[test]
fn plus_never_hangs_a_section_and_says_how_to_link_it() {
    let mut session = Session::new();
    session.write(&[&["learning", "programming", "rust"]]);

    assert_eq!(
        session.say(&["learning", "+", "jobs", "programming"]),
        "error: programming is a section in learning; to link it: tatl jobs + learning programming\n"
    );
    assert_eq!(session.say(&["view"]), "learning\n");
    assert_eq!(
        session.say(&["jobs", "+", "learning", "programming"]),
        "Linked jobs and learning > programming\nNew: jobs\n"
    );
}

#[test]
fn plus_links_a_section_at_the_top() {
    let mut session = Session::new();
    session.write(&[&["programming", "rust", "Owns its data."]]);

    assert_eq!(
        session.say(&["jobs", "+", "programming"]),
        "Linked jobs and programming\nNew: jobs\n"
    );
    assert_eq!(
        session.say(&["view", "jobs"]),
        "jobs\n  linked: programming\n"
    );
    assert_eq!(session.say(&["view"]), "programming\njobs\n");
}

#[test]
fn plus_links_three_places_when_the_last_is_a_section() {
    let mut session = Session::new();
    session.write(&[
        &["programming", "projects", "a"],
        &["design", "projects", "b"],
    ]);

    assert_eq!(
        session.say(&["programming", "+", "new", "+", "design", "projects"]),
        "Linked programming, new and design > projects\nNew: new\n"
    );
    assert_eq!(session.say(&["view"]), "programming\ndesign\nnew\n");
}

#[test]
fn plus_says_when_it_already_hangs_everywhere() {
    let mut session = Session::new();
    let ids = session.write(&[&["learning", "+", "jobs", "programming"]]);

    assert_eq!(
        session.say(&["learning", "+", "jobs", &ids[0]]),
        "programming is already there; to look at it: tatl view programming\n"
    );
}

#[test]
fn plus_goes_between_two_places() {
    let mut session = Session::new();
    let wrong = "error: + goes between two places: tatl biology + gardening \"...\"\n";

    for words in [
        &["+", "biology", "x"][..],
        &["biology", "x", "+"],
        &["biology", "+", "+", "x"],
    ] {
        assert_eq!(session.say(words), wrong);
    }
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn an_empty_word_is_refused() {
    let mut session = Session::new();

    for words in [&["biology", "   "][..], &["", "x"]] {
        assert_eq!(
            session.say(words),
            "error: an empty word can't be written\n"
        );
    }
    assert_eq!(session.say(&["view"]), "Nothing yet\n");
}

#[test]
fn values_keep_dashes_and_line_breaks() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["list", "- buy milk"],
        &["list", "-5"],
        &["list", "--help"],
    ]);

    let said = session.say(&["list", "one\ntwo"]);
    let one = id_in(&said);
    assert_eq!(said, format!("list\n  {one}  one…\n"));
    assert_eq!(
        session.say(&["get", "list"]),
        "- buy milk\n-5\n--help\none\ntwo\n"
    );
    assert_eq!(
        session.say(&["view", "list"]),
        format!(
            "list\n  {}  - buy milk\n  {}  -5\n  {}  --help\n  {one}  one\n          two\n",
            ids[0], ids[1], ids[2]
        )
    );
}

#[test]
fn get_all_goes_all_the_way_down() {
    let mut session = Session::new();
    session.write(&[
        &["anna", "favorites", "food", "butter chicken"],
        &["anna", "favorites", "movies", "harry potter"],
        &["anna", "favorites", "movies", "one\ntwo"],
        &["anna", "favorites", "games", "played", "hours=9", "score=8"],
    ]);

    assert_eq!(
        session.say(&["get", "anna", "favorites"]),
        "food\nmovies\ngames\n"
    );
    let all = "food\n  butter chicken\nmovies\n  harry potter\n  one\n  two\n\
               games\n  played\n    hours=9 score=8\n";
    for words in [
        &["get", "anna", "favorites", "--all"][..],
        &["get", "--all", "favorites"],
    ] {
        assert_eq!(session.say(words), all);
    }
    assert_eq!(
        session.say(&["get", "nowhere", "--all"]),
        "error: nothing at nowhere\n"
    );
}

#[test]
fn get_all_gives_what_is_shared_in_each_place() {
    let mut session = Session::new();
    session.write(&[&["week", "lunch", "+", "week", "dinner", "pasta"]]);

    assert_eq!(
        session.say(&["get", "week", "--all"]),
        "lunch\n  pasta\ndinner\n  pasta\n"
    );
}

#[test]
fn get_all_ends_in_a_loop() {
    let (mut session, _) = looped();

    let said = session.say(&["get", "programming", "--all"]);
    assert_eq!(said.matches("  x\n").count(), 1, "{said}");
    assert!(said.starts_with("video editing\n  x\n"), "{said}");
}

#[test]
fn a_long_value_is_cut_when_written() {
    let mut session = Session::new();
    let long = "a".repeat(70);

    let said = session.say(&["notes", &long]);
    let id = id_in(&said);
    assert_eq!(
        said,
        format!("notes\n  {id}  {}…\nNew: notes\n", "a".repeat(60))
    );
}

#[test]
fn command_words_only_count_first() {
    let mut session = Session::new();

    let said = session.say(&["design", "view", "x"]);
    let x = id_in(&said);
    assert_eq!(
        said,
        format!("design > view\n  {x}  x\nNew: design, view\n")
    );
    let said = session.say(&["help"]);
    assert_eq!(said, format!("{}  help\n", id_in(&said)));
}

#[test]
fn view_is_a_ladder() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["workout", "monday", "bench", "reps", "12"],
        &["workout", "monday", "bench", "reps", "14"],
    ]);

    assert_eq!(
        session.say(&["view", "workout"]),
        format!(
            "workout\n  monday\n    bench\n      reps\n        {}  12\n        {}  14\n",
            ids[0], ids[1]
        )
    );
}

#[test]
fn view_keeps_a_piece_of_the_same_name_in_its_place() {
    let mut session = Session::new();
    let ids = session.write(&[&["jobs", "rust", "jobs"], &["ideas", "jobs"]]);

    assert_eq!(
        session.say(&["view", "jobs"]),
        format!("jobs\n  rust\n    {}  jobs\n\nideas > jobs\n", ids[0])
    );
}

#[test]
fn view_shows_each_match_with_its_full_path() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["programming", "projects", "a"],
        &["design", "projects", "b"],
    ]);

    assert_eq!(
        session.say(&["view", "projects"]),
        format!(
            "programming > projects\n  {}  a\n\ndesign > projects\n  {}  b\n",
            ids[0], ids[1]
        )
    );
    assert_eq!(
        session.say(&["view", "design", "projects"]),
        format!("design > projects\n  {}  b\n", ids[1])
    );
}

#[test]
fn view_says_where_else_a_thing_hangs() {
    let mut session = Session::new();
    let ids = session.write(&[&[
        "biology",
        "+",
        "gardening",
        "Plants make sugar out of sunlight.",
    ]]);

    assert_eq!(
        session.say(&["view", "biology"]),
        format!(
            "biology\n  linked: gardening\n    {}  Plants make sugar out of sunlight.\n",
            ids[0]
        )
    );
    assert_eq!(
        session.say(&["view", "gardening", "plants make sugar out of sunlight"]),
        "gardening > Plants make sugar out of sunlight.\n"
    );
}

#[test]
fn a_loop_is_not_opened_again() {
    let (mut session, x) = looped();

    assert_eq!(
        session.say(&["view", "programming"]),
        format!("programming\n  video editing\n    {x}  x\n    programming …\n")
    );
    assert_eq!(
        session.say(&["view", "video", "x"]),
        "error: nothing at video > x\n"
    );
    assert_eq!(
        session.say(&["get", "video editing", "programming"]),
        "video editing\n"
    );
    assert_eq!(
        session.say(&["get", "programming", "video editing"]),
        "x\nprogramming\n"
    );
    // Climbing never goes back into the thing it started from.
    assert_eq!(
        session.say(&["view", "programming", "video editing", "programming"]),
        "error: nothing at programming > video editing > programming\n"
    );
    assert_eq!(
        session.say(&["timeline", "programming"]),
        format!("Tuesday, December 22, 2026\n  programming > video editing\n    {x}  x\n")
    );
    assert_eq!(
        session.say(&["search", "x"]),
        format!("programming > video editing\n  {x}  x\n")
    );
}

#[test]
fn text_is_wrapped_to_the_terminal_and_keeps_its_indent() {
    let mut session = Session::new();
    let ids = session.write(&[&["notes", "plants make sugar out of sunlight\nand air"]]);
    // The id and its two spaces take eight of these.
    session.env.width = Some(28);

    let under = " ".repeat(10);
    assert_eq!(
        session.say(&["view", "notes"]),
        format!(
            "notes\n  {}  plants make sugar\n{under}out of sunlight\n{under}and air\n",
            ids[0]
        )
    );
    assert_eq!(
        session.say(&["get", "notes"]),
        "plants make sugar out of sunlight\nand air\n"
    );
}

#[test]
fn view_alone_names_the_top() {
    let mut session = Session::new();
    assert_eq!(session.say(&["view"]), "Nothing yet\n");

    let ids = session.write(&[&["workout", "reps", "12"], &["biology"]]);

    assert_eq!(
        session.say(&["view"]),
        format!("workout\n{}  biology\n", ids[1])
    );
}

#[test]
fn any_step_of_a_path_may_be_left_out() {
    let mut session = workout();
    session.write(&[&["workout", "friday", "bench", "reps", "10"]]);

    for path in [
        &["workout", "bench", "reps"][..],
        &["bench", "reps"],
        &["workout", "reps"],
        &["reps"],
    ] {
        let words: Vec<&str> = ["get"].iter().chain(path).copied().collect();
        assert_eq!(session.say(&words), "12\n14\n10\n");
    }
    assert_eq!(session.say(&["get", "friday", "reps"]), "10\n");
    assert_eq!(
        session.say(&["get", "reps", "workout"]),
        "error: nothing at reps > workout\n"
    );
    assert_eq!(
        session.say(&["view", "workout", "bench", "repz"]),
        "error: nothing at workout > bench > repz\n"
    );
}

#[test]
fn get_of_a_thing_with_nothing_under_prints_nothing() {
    assert_eq!(workout().say(&["get", "reps", "12"]), "");
}

#[test]
fn names_of_only_symbols_match_by_their_text() {
    let mut session = Session::new();
    session.write(&[&["?!", "what"], &["/", "root"], &["//", "comment"]]);

    assert_eq!(session.say(&["get", "?!"]), "what\n");
    assert_eq!(session.say(&["get", "/"]), "root\n");
    assert_eq!(
        session.say(&["?!"]),
        "?! is already there; to look at it: tatl view \"?!\"\n"
    );
}

#[test]
fn the_timeline_is_what_was_written_newest_first_by_place() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["workout", "monday", "bench", "reps", "12"],
        &["workout", "monday", "bench", "reps", "14"],
        &[
            "biology",
            "+",
            "gardening",
            "Plants make sugar out of sunlight.",
        ],
    ]);
    let [first, second, plants] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["timeline"]),
        format!(
            "Tuesday, December 22, 2026\n  biology · gardening\n    {plants}  Plants make sugar out of sunlight.\n  workout > monday > bench > reps\n    {second}  14\n    {first}  12\n"
        )
    );
    assert_eq!(
        session.say(&["timeline", "gardening"]),
        format!(
            "Tuesday, December 22, 2026\n  biology · gardening\n    {plants}  Plants make sugar out of sunlight.\n"
        )
    );
}

#[test]
fn the_timeline_shows_the_latest_seven_days() {
    let mut session = Session::new();
    let mut ids = Vec::new();
    for day in 1..=8 {
        ids.extend(session.write(&[&["log", &format!("day {day}")]]));
        session.env.now += DAY;
    }
    let day = |day: usize| format!("    {}  day {day}\n", ids[day - 1]);

    let latest = session.say(&["timeline"]);
    assert!(latest.starts_with(&format!(
        "Tuesday, December 29, 2026\n  log\n{}\nMonday, December 28, 2026\n  log\n{}",
        day(8),
        day(7)
    )));
    assert!(latest.ends_with(&format!("{}Older: tatl timeline --all\n", day(2))));
    assert!(
        session
            .say(&["timeline", "log"])
            .ends_with(&format!("{}Older: tatl timeline log --all\n", day(2)))
    );
    assert!(
        session
            .say(&["timeline", "--all"])
            .ends_with(&format!("Tuesday, December 22, 2026\n  log\n{}", day(1)))
    );
    assert!(
        session
            .say(&["timeline", "log", "--all"])
            .ends_with(&day(1))
    );
}

#[test]
fn search_needs_every_word_whole_or_as_a_start() {
    let mut session = Session::new();
    let ids = session.write(&[
        &["sam", "Loves lavender candles"],
        &["sam", "Bought candles"],
        &["lavender"],
    ]);
    let loves = format!("sam\n  {}  Loves lavender candles\n", ids[0]);

    assert_eq!(session.say(&["search", "cand", "lavender"]), loves);
    assert_eq!(
        session.say(&["search", "lav"]),
        format!("{}  lavender\n{loves}", ids[2])
    );
    assert_eq!(session.say(&["search", "piano"]), "Nothing found\n");
    assert_eq!(session.say(&["search", "!!"]), "Nothing found\n");
}

#[test]
fn search_forgives_typos_only_when_nothing_matches() {
    let mut session = Session::new();
    let ids = session.write(&[&["notes", "a cart"], &["notes", "a card"]]);
    let [cart, card] = &ids[..] else {
        panic!("{ids:?}");
    };

    assert_eq!(
        session.say(&["search", "card"]),
        format!("notes\n  {card}  a card\n")
    );
    assert_eq!(
        session.say(&["search", "carf"]),
        format!("notes\n  {card}  a card\n  {cart}  a cart\n")
    );
}

#[test]
fn everything_is_there_after_reopening_and_the_notebook_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let notebook = dir.path().join("notebook.redb");
    std::fs::write(&notebook, b"the old notebook").unwrap();
    let mut session = Session::on(file::open_in(dir.path()).unwrap());
    session.write(&[&["workout", "reps", "12"]]);
    drop(session);

    let mut session = Session::on(file::open_in(dir.path()).unwrap());

    assert_eq!(session.say(&["get", "reps"]), "12\n");
    assert!(dir.path().join("termina.db").exists());
    assert_eq!(std::fs::read(&notebook).unwrap(), b"the old notebook");
}

#[test]
fn the_commands_are_well_formed() {
    command().debug_assert();
}

fn stopped(words: &[&str]) -> ErrorKind {
    command().try_get_matches_from(words).unwrap_err().kind()
}

#[test]
fn tatl_alone_and_its_flags_print() {
    assert_eq!(
        stopped(&["tatl"]),
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    );
    for flag in ["-h", "--help"] {
        assert_eq!(stopped(&["tatl", flag]), ErrorKind::DisplayHelp);
    }
    for flag in ["-v", "--version"] {
        assert_eq!(stopped(&["tatl", flag]), ErrorKind::DisplayVersion);
    }
}

#[test]
fn the_help_is_a_line_for_each_way_to_use_it() {
    let help = command().render_help().to_string();

    assert!(
        help.starts_with("Usage:\n  tatl <PATH> <VALUE>  "),
        "{help}"
    );
    for line in help.lines() {
        assert!(line.chars().count() < 80, "{line}");
    }
    for known in command().get_subcommands() {
        let start = format!("  tatl {}", known.get_name());
        assert!(help.lines().any(|line| line.starts_with(&start)), "{start}");
    }
}

#[test]
fn completion_prints_the_line_to_add() {
    assert_eq!(
        Session::new().say(&["completion", "bash"]),
        "Add this line to ~/.bashrc, then open a new terminal:\nsource <(COMPLETE=bash tatl)\n"
    );
}
