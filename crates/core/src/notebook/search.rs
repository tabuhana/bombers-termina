use std::collections::HashMap;

use super::Notebook;
use crate::store::Store;
use crate::{Id, Note, Result};

impl<S: Store> Notebook<S> {
    pub fn search(&self, query: &str) -> Result<Vec<Note>> {
        let wanted = words(query);
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let people: HashMap<Id, String> = self
            .people()?
            .into_iter()
            .map(|person| (person.id, person.name))
            .collect();
        let tags: HashMap<Id, String> = self
            .tags()?
            .into_iter()
            .map(|tag| (tag.id, tag.name))
            .collect();

        let mut found = Vec::new();
        for note in self.all_notes()? {
            let mut text = format!("{} {}", note.title.as_deref().unwrap_or(""), note.body);
            for id in note.people.iter().chain(&note.tags) {
                let name = people.get(id).or_else(|| tags.get(id));
                text.push(' ');
                text.push_str(name.map_or("", String::as_str));
            }
            let have = words(&text);
            if wanted.iter().all(|w| have.iter().any(|h| close(w, h))) {
                found.push(note);
            }
        }
        Ok(found)
    }
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn close(wanted: &str, word: &str) -> bool {
    let typos = match wanted.chars().count() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    let start: String = word.chars().take(wanted.chars().count()).collect();
    distance(wanted, word) <= typos || distance(wanted, &start) <= typos
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut before = vec![0; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let swap = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + swap);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewNote;
    use crate::notebook::empty;

    #[test]
    fn counts_typos() {
        assert_eq!(distance("candle", "candle"), 0);
        assert_eq!(distance("candel", "candle"), 1);
        assert_eq!(distance("cndle", "candle"), 1);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn forgives_typos_in_longer_words_only() {
        assert!(close("lavendr", "lavender"));
        assert!(close("candels", "candles"));
        assert!(close("lav", "lavender"));
        assert!(!close("sam", "pam"));
    }

    #[test]
    fn finds_notes_by_words_people_and_tags() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let candles = notebook
            .add_note(NewNote {
                body: "Loves lavender candles, the ones from the market".into(),
                people: vec![sam.id],
                tags: vec!["gift ideas".into()],
                ..NewNote::default()
            })
            .unwrap();
        notebook
            .add_note(NewNote {
                body: "Bread from the market".into(),
                ..NewNote::default()
            })
            .unwrap();

        assert_eq!(notebook.search("lavendr").unwrap(), vec![candles.clone()]);
        assert_eq!(notebook.search("sam gift").unwrap(), vec![candles]);
        assert_eq!(notebook.search("market").unwrap().len(), 2);
        assert!(notebook.search("piano").unwrap().is_empty());
    }
}
