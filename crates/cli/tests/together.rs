//! Several programs with one file at once, the real `tatl` among them.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use jiff::civil::Date;
use termina_core::{Change, Things, What, watch};

const LIMIT: Duration = Duration::from_secs(60);

fn start(home: &Path, words: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_tatl"))
        .args(words)
        .env("TATL_HOME", home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn finish(child: Child) {
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
}

fn tatl(home: &Path, words: &[&str]) {
    finish(start(home, words));
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

fn get(things: &Things, path: &[&str]) -> Vec<String> {
    things.get_under(&owned(path)).unwrap()
}

#[test]
fn many_at_once_on_a_new_file_make_each_section_once() {
    let dir = tempfile::tempdir().unwrap();
    let values: Vec<String> = (10..34).map(|n| format!("book {n}")).collect();

    let children: Vec<Child> = values
        .iter()
        .map(|value| start(dir.path(), &["programming", "rust", value]))
        .collect();
    children.into_iter().for_each(finish);

    let things = Things::open(&dir.path().join("termina.db")).unwrap();
    assert_eq!(things.top().unwrap().len(), 1);
    assert_eq!(get(&things, &["programming"]), ["rust"]);
    let mut written = get(&things, &["programming", "rust"]);
    written.sort();
    assert_eq!(written, values);
}

#[test]
fn an_open_things_reads_what_another_program_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let mut things = Things::open(&dir.path().join("termina.db")).unwrap();
    things
        .write(&owned(&["log", "mine"]), SystemTime::now())
        .unwrap();
    assert_eq!(get(&things, &["log"]), ["mine"]);

    tatl(dir.path(), &["log", "theirs"]);

    assert_eq!(get(&things, &["log"]), ["mine", "theirs"]);
}

#[test]
fn a_read_in_progress_keeps_its_moment() {
    let dir = tempfile::tempdir().unwrap();
    let mut things = Things::open(&dir.path().join("termina.db")).unwrap();
    for words in [["log", "older"], ["log", "newer"]] {
        things.write(&owned(&words), SystemTime::now()).unwrap();
    }

    let mut deleted = false;
    let during = things
        .timeline(
            &[],
            |_| Date::ZERO,
            |_| {
                if !deleted {
                    tatl(dir.path(), &["delete", "log", "-r"]);
                    deleted = true;
                }
                true
            },
        )
        .unwrap();

    let values: Vec<&str> = during.entries.iter().map(|e| e.value.as_str()).collect();
    assert_eq!(values, ["newer", "older"]);
    assert!(things.top().unwrap().is_empty());
}

#[test]
fn undo_takes_back_what_another_program_did_and_a_watch_hears_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("termina.db");
    let mut things = Things::open(&file).unwrap();
    things
        .write(&owned(&["log", "mine"]), SystemTime::now())
        .unwrap();
    tatl(dir.path(), &["log", "theirs"]);
    let since = things.last_change().unwrap();
    let (heard, hear) = mpsc::channel();
    let _watching = watch(&file, since, move |changes| heard.send(changes).unwrap()).unwrap();

    tatl(dir.path(), &["undo"]);

    // The value and its link, both gone again.
    let mut got: Vec<Change> = Vec::new();
    while got.len() < 2 {
        got.extend(hear.recv_timeout(LIMIT).expect("the undo went unheard"));
    }
    assert_eq!(got, things.changes_since(since).unwrap());
    assert!(got.iter().all(|change| change.what == What::Deleted));
    assert_eq!(get(&things, &["log"]), ["mine"]);
}

#[test]
fn one_program_undoes_and_another_redoes() {
    let dir = tempfile::tempdir().unwrap();
    let mut things = Things::open(&dir.path().join("termina.db")).unwrap();
    things
        .write(&owned(&["log", "mine"]), SystemTime::now())
        .unwrap();

    tatl(dir.path(), &["undo"]);
    assert!(things.top().unwrap().is_empty());
    assert!(things.redo(SystemTime::now()).unwrap().is_some());
    assert_eq!(get(&things, &["log"]), ["mine"]);

    assert!(things.undo(SystemTime::now()).unwrap().is_some());
    tatl(dir.path(), &["redo"]);
    assert_eq!(get(&things, &["log"]), ["mine"]);
}

#[test]
fn a_watch_hears_each_change_once_and_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("termina.db");
    let mut things = Things::open(&file).unwrap();
    things
        .write(&owned(&["before", "x"]), SystemTime::now())
        .unwrap();
    let since = things.last_change().unwrap();

    let (heard, hear) = mpsc::channel();
    let watching = watch(&file, since, move |changes| heard.send(changes).unwrap()).unwrap();
    let mut got: Vec<Change> = Vec::new();
    let mut hear_up_to = |last: u64| {
        while got.last().map_or(since, |change| change.number) < last {
            got.extend(hear.recv_timeout(LIMIT).expect("a change went unheard"));
        }
        got.clone()
    };

    // A program that stays open, then ones that write and leave.
    things
        .write(&owned(&["held", "open"]), SystemTime::now())
        .unwrap();
    hear_up_to(things.last_change().unwrap());
    let commands: [&[&str]; 3] = [
        &["garden", "roses", "red"],
        &["move", "garden", "roses", "to", "kitchen"],
        &["delete", "kitchen", "-r"],
    ];
    for words in commands {
        tatl(dir.path(), words);
        hear_up_to(things.last_change().unwrap());
    }

    let got = hear_up_to(things.last_change().unwrap());
    assert_eq!(got, things.changes_since(since).unwrap());
    drop(watching);
    assert!(hear.try_recv().is_err());
}
