// What can happen to the file: the machine stops, the disk fills up, a part of it
// is damaged.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::ids::short_id;
use crate::testing::{named, owned, saved};
use crate::{Error, Result, Things};

fn file_in(folder: &Path) -> PathBuf {
    folder.join("termina.db")
}

fn wal_in(folder: &Path) -> PathBuf {
    folder.join("termina.db-wal")
}

fn integrity(things: &Things) -> String {
    things
        .db
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .unwrap()
}

type Command = fn(&mut Things, SystemTime) -> Result<()>;

const COMMANDS: [Command; 9] = [
    |things, at| {
        things
            .write(&owned(&["jobs", "rust", "apply"]), at)
            .map(drop)
    },
    |things, at| {
        things
            .write(&owned(&["learning", "rust", "book"]), at)
            .map(drop)
    },
    |things, at| {
        things
            .write(&owned(&["bank", "shop=corner", "amount=4"]), at)
            .map(drop)
    },
    |things, at| things.write(&owned(&["jobs", "+", "bank"]), at).map(drop),
    |things, at| {
        let id = short_id(named(things, "apply"));
        let words = owned(&["jobs", "rust", &id, "apply today"]);
        things.edit(&words, at).map(drop)
    },
    // Joins the two called rust.
    |things, at| {
        let words = owned(&["jobs", "rust", "to", "learning"]);
        things.move_thing(&words, at).map(drop)
    },
    |things, at| things.delete(&owned(&["learning"]), true, at).map(drop),
    |things, at| things.undo(at).map(drop),
    |things, at| things.redo(at).map(drop),
];

// Every save is first added to the end of `-wal`, so a machine that stops leaves
// the start of it, with or without rubbish after.
#[test]
fn a_save_that_is_cut_off_is_whole_or_not_there() {
    let dir = tempfile::tempdir().unwrap();
    let mut things = Things::open(&file_in(dir.path())).unwrap();
    let length = || fs::metadata(wal_in(dir.path())).unwrap().len() as usize;
    // How long `-wal` was after each save, and every row then.
    let mut saves = vec![(0, Vec::new())];
    for command in COMMANDS {
        command(&mut things, SystemTime::now()).unwrap();
        saves.push((length(), saved(&things)));
    }
    let file = fs::read(file_in(dir.path())).unwrap();
    let wal = fs::read(wal_in(dir.path())).unwrap();
    assert_eq!(wal.len(), length());

    let mut cuts: Vec<usize> = (0..=40).map(|part| wal.len() * part / 40).collect();
    for (end, _) in &saves[1..] {
        cuts.extend([end - 1, *end, end + 1]);
    }
    cuts.retain(|&cut| cut <= wal.len());
    for cut in cuts {
        for rubbish in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut left = wal[..cut].to_vec();
            if rubbish {
                left.resize(wal.len(), 0xaa);
            }
            fs::write(file_in(dir.path()), &file).unwrap();
            fs::write(wal_in(dir.path()), left).unwrap();

            let mut things = Things::open(&file_in(dir.path())).unwrap();

            let (_, rows) = saves.iter().rfind(|(end, _)| *end <= cut).unwrap();
            assert!(saved(&things) == *rows, "cut at {cut} of {}", wal.len());
            assert_eq!(integrity(&things), "ok");
            things
                .write(&owned(&["after", "x"]), SystemTime::now())
                .unwrap();
        }
    }
}

#[test]
fn a_full_disk_saves_nothing_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut things = Things::open(&file_in(dir.path())).unwrap();
    let now = SystemTime::now();
    things.write(&owned(&["log", "before"]), now).unwrap();
    let before = saved(&things);
    let changes = things.last_change().unwrap();
    let limit = |things: &Things, pages: i64| {
        things
            .db
            .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    // The least it can be is what the file has now.
    limit(&things, 1);
    let long = "a long text ".repeat(10_000);

    let error = things.write(&owned(&["log", &long]), now).unwrap_err();

    assert_eq!(error.to_string(), "the disk is full; nothing was saved");
    assert!(saved(&things) == before);
    assert_eq!(things.last_change().unwrap(), changes);
    limit(&things, 1_000_000);
    things.write(&owned(&["log", &long]), now).unwrap();
    assert_eq!(things.get_under(&owned(&["log"])).unwrap().len(), 2);
    assert_eq!(integrity(&things), "ok");
}

#[test]
fn a_file_that_is_something_else_is_refused_and_left_as_it_is() {
    for text in ["hello", &"not a database\n".repeat(1_000)] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(file_in(dir.path()), text).unwrap();

        let opened = Things::open(&file_in(dir.path()));

        assert!(matches!(opened, Err(Error::Damaged)));
        drop(opened);
        assert_eq!(fs::read(file_in(dir.path())).unwrap(), text.as_bytes());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

// Reads all there is and writes once. Any error will do, but no panic.
fn use_it(file: &Path) -> Result<()> {
    let mut things = Things::open(file)?;
    things.top()?;
    for name in ["place 0", "place 1"] {
        things.view(&owned(&[name]))?;
        things.get_under(&owned(&[name]))?;
    }
    things.search("thought")?;
    things.search("thuoght")?;
    things.timeline(&[], |_| Default::default(), |_| true)?;
    things.changes_since(0)?;
    things.write(&owned(&["place 0", "one more"]), SystemTime::now())?;
    things.undo(SystemTime::now())?;
    Ok(())
}

#[test]
fn a_damaged_part_is_told_and_never_a_crash() {
    const PAGE: usize = 4096;
    let dir = tempfile::tempdir().unwrap();
    let mut things = Things::open(&file_in(dir.path())).unwrap();
    for n in 0..60 {
        let words = [format!("place {}", n % 2), format!("a thought, number {n}")];
        things.write(&words, SystemTime::now()).unwrap();
    }
    // Closing brings all of it into the one file.
    drop(things);
    let file = fs::read(file_in(dir.path())).unwrap();
    let pages = file.len() / PAGE;
    assert!(pages > 10);

    let mut told = 0;
    for page in 0..pages {
        let dir = tempfile::tempdir().unwrap();
        let mut damaged = file.clone();
        damaged[page * PAGE..][..PAGE].fill(0xaa);
        fs::write(file_in(dir.path()), damaged).unwrap();

        match use_it(&file_in(dir.path())) {
            Err(Error::Damaged) => told += 1,
            // An index or a page that nothing here needs.
            Ok(()) => {}
            Err(error) => panic!("page {page}: {error}"),
        }
    }
    assert!(told > pages / 2, "told of {told} of {pages}");
}
