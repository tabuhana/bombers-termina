//! The real `tatl` stopped in the middle of a save, and given a damaged file.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Instant, SystemTime};

use termina_core::{Error, Things};

const DETAILS: usize = 1_500;
const ROUNDS: u32 = 12;

fn tatl(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tatl"));
    command
        .env("TATL_HOME", home)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

#[test]
fn a_tatl_that_is_killed_saves_all_of_it_or_nothing() {
    // One set, so long that saving it takes a while.
    let mut long = owned(&["big"]);
    long.extend((0..DETAILS).map(|n| format!("detail{n}={n}")));
    let dir = tempfile::tempdir().unwrap();
    let started = Instant::now();
    assert!(tatl(dir.path()).args(&long).status().unwrap().success());
    let takes = started.elapsed();

    let mut nothing = 0;
    for round in 0..ROUNDS {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("termina.db");
        let mut things = Things::open(&file).unwrap();
        things
            .write(&owned(&["log", "before"]), SystemTime::now())
            .unwrap();
        let before = things.last_change().unwrap();
        drop(things);

        let mut child = tatl(dir.path()).args(&long).spawn().unwrap();
        thread::sleep(takes * round / ROUNDS);
        let _ = child.kill();
        let finished = child.wait().unwrap().success();

        // The next one can save at once.
        let next = tatl(dir.path()).args(["log", "after"]).status().unwrap();
        assert!(next.success());
        let things = Things::open(&file).unwrap();
        assert_eq!(
            things.get_under(&owned(&["log"])).unwrap(),
            ["before", "after"]
        );
        let changes = things.last_change().unwrap() - before;
        match things.get_under(&owned(&["big"])) {
            Ok(sets) => {
                assert_eq!(sets, [long[1..].join(" ")]);
            }
            Err(Error::Nothing(_)) => {
                assert!(!finished, "it said it was saved");
                // Only the thing and the link of `after`.
                assert_eq!(changes, 2);
                nothing += 1;
            }
            Err(error) => panic!("{error}"),
        }
    }
    println!("nothing was saved in {nothing} of {ROUNDS}");
    assert!(nothing > 0);
}

#[test]
fn a_damaged_file_is_told_in_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("termina.db");
    let text = "not a database\n".repeat(1_000);
    fs::write(&file, &text).unwrap();

    for words in [&["view"][..], &["log", "x"], &["undo"]] {
        let out = tatl(dir.path())
            .args(words)
            .stderr(Stdio::piped())
            .output()
            .unwrap();

        assert!(!out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "Error: the file is damaged, or isn't a file of tatl\n"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }
}
