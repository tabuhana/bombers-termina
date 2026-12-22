use std::collections::BTreeSet;

use super::Notebook;
use crate::names::words;
use crate::record::decode_value;
use crate::store::Store;
use crate::{Error, Id, Note, Result, keys};

impl<S: Store> Notebook<S> {
    pub fn search(&self, query: &str) -> Result<Vec<Note>> {
        let wanted = words(query);
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let known: Vec<String> = self
            .store
            .scan(keys::WORDS.as_bytes())?
            .iter()
            .map(|bytes| decode_value(bytes))
            .collect::<Result<_>>()?;
        let people = self.people()?;
        let tags = self.tags()?;

        let mut found: Option<BTreeSet<Id>> = None;
        for want in &wanted {
            let mut hits = BTreeSet::new();
            for word in known.iter().filter(|word| close(want, word)) {
                hits.extend(self.ids(&keys::notes_with_word(word))?);
            }
            for person in people.iter().filter(|p| named(want, &p.name)) {
                hits.extend(self.ids(&keys::notes_about(person.id))?);
            }
            for tag in tags.iter().filter(|t| named(want, &t.name)) {
                hits.extend(self.ids(&keys::notes_tagged(tag.id))?);
            }
            found = Some(match found {
                Some(found) => found.intersection(&hits).copied().collect(),
                None => hits,
            });
        }

        found
            .unwrap_or_default()
            .into_iter()
            .rev()
            .map(|id| self.note(id)?.ok_or(Error::BrokenIndex))
            .collect()
    }
}

fn named(want: &str, name: &str) -> bool {
    words(name).iter().any(|word| close(want, word))
}

fn close(want: &str, word: &str) -> bool {
    let typos = match want.chars().count() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    let start: String = word.chars().take(want.chars().count()).collect();
    distance(want, word) <= typos || distance(want, &start) <= typos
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
        let bread = notebook
            .add_note(NewNote {
                body: "Bread from the market".into(),
                ..NewNote::default()
            })
            .unwrap();

        assert_eq!(notebook.search("lavendr").unwrap(), vec![candles.clone()]);
        assert_eq!(notebook.search("sam gift").unwrap(), vec![candles.clone()]);
        assert_eq!(notebook.search("market").unwrap(), vec![bread, candles]);
        assert!(notebook.search("piano").unwrap().is_empty());
    }

    #[test]
    fn a_renamed_person_is_found_by_the_new_name() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let note = notebook
            .add_note(NewNote {
                body: "Moved in April".into(),
                people: vec![sam.id],
                ..NewNote::default()
            })
            .unwrap();

        notebook.rename_person(sam.id, "Samantha").unwrap();

        assert_eq!(notebook.search("samantha").unwrap(), vec![note]);
    }
}
