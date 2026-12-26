use std::ffi::{OsStr, OsString};

use clap::{Arg, ValueEnum};
use clap_complete::engine::{
    ArgValueCompleter, CompletionCandidate, PathCompleter, ValueCompleter,
};
use termina_core::{Things, handle};

use crate::args::Shell;
use crate::file;

const COMMANDS: [&str; 11] = [
    "view",
    "get",
    "import",
    "search",
    "timeline",
    "delete",
    "move",
    "edit",
    "undo",
    "redo",
    "completion",
];

/// The words typed before the one Tab was pressed on. Every shell passes the
/// whole line after `--`, `tatl` first; some name the current word's place in
/// the environment, for the others it is the last.
pub fn words_before(args: impl Iterator<Item = OsString>, index: Option<usize>) -> Vec<String> {
    let line: Vec<String> = args
        .skip_while(|arg| arg != "--")
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let end = index
        .unwrap_or(line.len().saturating_sub(1))
        .min(line.len());
    line.get(1..end).unwrap_or_default().to_vec()
}

/// One list of words for Tab, so a command word only counts when it is first.
pub fn command(completer: ArgValueCompleter) -> clap::Command {
    clap::Command::new("tatl")
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(Arg::new("words").num_args(1..).add(completer))
}

// A Tab press has nowhere to show an error, so it offers nothing instead.
pub fn completer(before: Vec<String>) -> ArgValueCompleter {
    ArgValueCompleter::new(move |typed: &OsStr| {
        let mut words: Vec<CompletionCandidate> = file::open()
            .ok()
            .and_then(|things| offered(&things, &before, &typed.to_string_lossy()).ok())
            .unwrap_or_default()
            .into_iter()
            .map(CompletionCandidate::new)
            .collect();
        if takes_file(&before) {
            words.extend(PathCompleter::file().complete(typed));
        }
        words
    })
}

// The last word of an import is a file.
fn takes_file(before: &[String]) -> bool {
    before.len() > 1 && before[0] == "import"
}

fn offered(things: &Things, before: &[String], typed: &str) -> termina_core::Result<Vec<String>> {
    let mut words: Vec<String> = Vec::new();
    let path = match before.first().map(String::as_str) {
        None => {
            words.extend(COMMANDS.map(String::from));
            Some(Vec::new())
        }
        Some("view" | "import") => Some(before[1..].to_vec()),
        Some("get" | "timeline") => Some(
            before[1..]
                .iter()
                .filter(|word| !word.starts_with("--"))
                .cloned()
                .collect(),
        ),
        Some("completion") => {
            if before.len() == 1 {
                words.extend(shells());
            }
            None
        }
        Some("search") => None,
        // A `+` starts again from the top.
        Some("delete") => {
            let path: Vec<String> = before[1..]
                .split(|word| word == "+")
                .next_back()
                .unwrap_or_default()
                .iter()
                .filter(|word| *word != "-r" && *word != "--recursive")
                .cloned()
                .collect();
            words.extend(handles(&things.next_sections(&path)?));
            None
        }
        Some("edit") => {
            words.extend(handles(&things.next_sections(&before[1..])?));
            None
        }
        // After `to` the path starts again from the top.
        Some("move") => {
            let path = before[1..].split(|word| word == "to").next_back();
            words.extend(handles(&things.next_sections(path.unwrap_or_default())?));
            None
        }
        // Writing: a `+` starts again from the top.
        Some(_) => before
            .split(|word| word == "+")
            .next_back()
            .map(<[String]>::to_vec),
    };
    if let Some(path) = path {
        words.extend(handles(&things.next_names(&path)?));
    }

    let start = start(typed);
    // A word of only symbols, like `+`, is left alone.
    if start.is_empty() && !typed.is_empty() {
        return Ok(Vec::new());
    }
    let mut offered: Vec<String> = Vec::new();
    for word in words {
        if !word.is_empty() && word.starts_with(&start) && !offered.contains(&word) {
            offered.push(word);
        }
    }
    Ok(offered)
}

fn handles(names: &[String]) -> impl Iterator<Item = String> {
    names.iter().map(|name| handle(name))
}

fn shells() -> impl Iterator<Item = String> {
    Shell::value_variants()
        .iter()
        .filter_map(Shell::to_possible_value)
        .map(|value| value.get_name().to_string())
}

// The handle of what is typed so far, keeping a hyphen the next word goes after.
fn start(typed: &str) -> String {
    let mut start = handle(typed);
    if !start.is_empty() && typed.ends_with(|c: char| !c.is_alphanumeric()) {
        start.push('-');
    }
    start
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use clap_complete::engine::complete;

    use super::*;

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    fn filled() -> Things {
        let mut things = Things::in_memory().unwrap();
        for words in [
            &["workout", "Monday", "bench", "12"][..],
            &["workout", "morning run", "5"],
            &["workout", "A long sentence about it."],
            &["biology"],
        ] {
            things.write(&owned(words), SystemTime::now()).unwrap();
        }
        things
    }

    fn offers(before: &[&str], typed: &str) -> Vec<String> {
        offered(&filled(), &owned(before), typed).unwrap()
    }

    #[test]
    fn the_first_word_offers_commands_and_everything_at_the_top() {
        assert_eq!(
            offers(&[], ""),
            [
                "view",
                "get",
                "import",
                "search",
                "timeline",
                "delete",
                "move",
                "edit",
                "undo",
                "redo",
                "completion",
                "workout",
                "biology"
            ]
        );
    }

    #[test]
    fn under_a_path_only_what_holds_something_is_offered() {
        assert_eq!(offers(&["workout"], ""), ["monday", "morning-run"]);
        assert_eq!(offers(&["workout"], "Mo"), ["monday", "morning-run"]);
        assert_eq!(offers(&["workout"], "morning "), ["morning-run"]);
        assert_eq!(offers(&["workout", "monday"], ""), ["bench"]);
        assert!(offers(&["workout", "monday", "bench"], "").is_empty());
        assert!(offers(&["nowhere"], "").is_empty());
        assert!(offers(&["workout"], "+").is_empty());
    }

    #[test]
    fn a_plus_starts_again_from_the_top() {
        assert_eq!(offers(&["biology", "+"], ""), ["workout", "biology"]);
        assert_eq!(offers(&["biology", "+", "workout"], "mon"), ["monday"]);
    }

    #[test]
    fn after_a_command_the_paths_are_offered() {
        for command in ["view", "get", "timeline", "import"] {
            assert_eq!(offers(&[command], ""), ["workout", "biology"]);
            assert_eq!(offers(&[command, "workout"], "mon"), ["monday"]);
        }
        for command in ["get", "timeline"] {
            assert_eq!(offers(&[command, "--all", "workout"], "mon"), ["monday"]);
        }
        assert_eq!(offers(&["get", "--sum", "workout"], "mon"), ["monday"]);
        assert!(offers(&["search"], "").is_empty());
        assert_eq!(offers(&["completion"], "p"), ["powershell"]);
    }

    #[test]
    fn delete_and_move_offer_only_sections() {
        for command in ["delete", "move"] {
            assert_eq!(offers(&[command], ""), ["workout"]);
            assert_eq!(offers(&[command, "workout"], ""), ["monday", "morning-run"]);
        }
        assert_eq!(offers(&["delete", "-r", "workout"], "mon"), ["monday"]);
        assert_eq!(offers(&["move", "biology", "to"], ""), ["workout"]);
        assert_eq!(offers(&["move", "x", "to", "workout"], "mon"), ["monday"]);
        assert!(offers(&["delete", "nowhere"], "").is_empty());
        assert_eq!(offers(&["delete", "workout", "+"], ""), ["workout"]);
        assert_eq!(offers(&["delete", "x", "+", "workout"], "mon"), ["monday"]);
    }

    #[test]
    fn edit_offers_what_move_does() {
        assert_eq!(offers(&["edit"], ""), offers(&["move"], ""));
        assert_eq!(offers(&["edit", "workout"], "mon"), ["monday"]);
        assert!(offers(&["edit", "nowhere"], "").is_empty());
    }

    #[test]
    fn only_an_import_with_a_path_takes_a_file() {
        assert!(takes_file(&owned(&["import", "bank"])));
        assert!(!takes_file(&owned(&["import"])));
        assert!(!takes_file(&owned(&["view", "bank"])));
    }

    fn line(words: &[&str]) -> impl Iterator<Item = OsString> {
        words
            .iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn reads_the_words_before_the_current_one() {
        let bash = ["/bin/tatl", "--", "tatl", "workout", "mo", "later"];
        assert_eq!(words_before(line(&bash), Some(2)), ["workout"]);
        let fish = ["tatl", "--", "tatl", "workout", ""];
        assert_eq!(words_before(line(&fish), None), ["workout"]);
        let zsh = ["tatl", "--", "tatl", "workout"];
        assert_eq!(words_before(line(&zsh), Some(2)), ["workout"]);
        assert!(words_before(line(&["tatl", "view"]), None).is_empty());
    }

    #[test]
    fn clap_asks_for_every_word() {
        let lines: [&[&str]; 4] = [
            &["tatl", ""],
            &["tatl", "workout", "monday", ""],
            &["tatl", "design", "view", ""],
            &["tatl", "reps", "-5", "+", ""],
        ];
        for words in lines {
            let mut command = command(ArgValueCompleter::new(|_: &OsStr| {
                vec![CompletionCandidate::new("asked")]
            }));
            let index = words.len() - 1;
            let words = words.iter().map(OsString::from).collect();

            let offered = complete(&mut command, words, index, None).unwrap();

            let values: Vec<_> = offered.iter().map(|c| c.get_value()).collect();
            assert_eq!(values, ["asked"]);
        }
    }
}
