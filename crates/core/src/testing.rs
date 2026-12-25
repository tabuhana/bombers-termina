// What the tests of more than one file use.

use std::time::SystemTime;

use crate::{Id, Things};

pub fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

pub fn filled(lines: &[&[&str]]) -> Things {
    let mut things = Things::in_memory().unwrap();
    for words in lines {
        things.write(&owned(words), SystemTime::now()).unwrap();
    }
    things
}

pub fn named(things: &Things, name: &str) -> Id {
    things
        .ids("SELECT id FROM things WHERE name = ?1", [name])
        .unwrap()[0]
}

// Every row of things, links, ties and words.
pub fn saved(things: &Things) -> Vec<String> {
    [
        "SELECT quote(id) || quote(value) || name || written || quote(date) || quote(drawing)
         FROM things ORDER BY id",
        "SELECT quote(id) || quote(above) || quote(below) || name || quote(place)
         FROM links ORDER BY id",
        "SELECT quote(id) || quote(one) || quote(other) FROM ties ORDER BY id",
        "SELECT word || quote(thing) FROM words ORDER BY word, thing",
    ]
    .iter()
    .flat_map(|sql| {
        let mut statement = things.db.prepare(sql).unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<String>>>()
            .unwrap()
    })
    .collect()
}
