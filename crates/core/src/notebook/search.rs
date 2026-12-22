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
        let known = self.known_words()?;
        let pages: Vec<Note> = self.load_listed(keys::NOTES_BY_NAME, keys::note)?;
        let tags = self.tags()?;

        let mut found: Option<BTreeSet<Id>> = None;
        for want in &wanted {
            let mut hits = self.with_word_close_to(want, &known)?;
            for page in pages.iter().filter(|p| named(want, p.name())) {
                hits.extend(self.ids(&keys::notes_on(page.id))?);
            }
            for tag in tags.iter().filter(|t| named(want, &t.name)) {
                hits.extend(self.ids(&keys::notes_tagged(tag.id))?);
            }
            found = Some(match found {
                Some(found) => found.intersection(&hits).copied().collect(),
                None => hits,
            });
        }

        self.newest(found.unwrap_or_default())
    }

    pub fn search_kind(&self, kind: Id, query: &str) -> Result<Vec<Note>> {
        if query.trim().is_empty() {
            return self.notes_of_kind(kind);
        }
        let wanted = words(query);
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let known = self.known_words()?;

        let mut found: BTreeSet<Id> = self.ids(&keys::notes_of_kind(kind))?.into_iter().collect();
        for want in &wanted {
            let hits = self.with_word_close_to(want, &known)?;
            found.retain(|id| hits.contains(id));
        }

        self.newest(found)
    }

    fn known_words(&self) -> Result<Vec<String>> {
        self.store
            .scan(keys::WORDS.as_bytes())?
            .iter()
            .map(|bytes| decode_value(bytes))
            .collect()
    }

    fn with_word_close_to(&self, want: &str, known: &[String]) -> Result<BTreeSet<Id>> {
        let mut hits = BTreeSet::new();
        for word in known.iter().filter(|word| close(want, word)) {
            hits.extend(self.ids(&keys::notes_with_word(word))?);
        }
        Ok(hits)
    }

    fn newest(&self, ids: BTreeSet<Id>) -> Result<Vec<Note>> {
        ids.into_iter()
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

    fn small(body: &str) -> NewNote {
        NewNote {
            body: body.into(),
            ..NewNote::default()
        }
    }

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
    fn finds_notes_by_words_pages_and_tags() {
        let mut notebook = empty();
        let sam = notebook.add_note(small("Sam")).unwrap();
        let candles = notebook
            .add_note(NewNote {
                pages: vec![sam.id],
                tags: vec!["gift ideas".into()],
                ..small("Loves lavender candles, the ones from the market")
            })
            .unwrap();
        let bread = notebook.add_note(small("Bread from the market")).unwrap();

        assert_eq!(notebook.search("lavendr").unwrap(), vec![candles.clone()]);
        assert_eq!(notebook.search("sam gift").unwrap(), vec![candles.clone()]);
        assert_eq!(notebook.search("market").unwrap(), vec![bread, candles]);
        assert!(notebook.search("piano").unwrap().is_empty());
    }

    #[test]
    fn a_regular_search_finds_notes_on_a_matching_page() {
        let mut notebook = empty();
        let sam = notebook.add_note(small("Sam Willson")).unwrap();
        let moved = notebook
            .add_note(NewNote {
                pages: vec![sam.id],
                ..small("Moved in April")
            })
            .unwrap();

        assert_eq!(notebook.search("willson").unwrap(), vec![moved, sam]);
    }

    #[test]
    fn a_renamed_page_is_found_by_the_new_name() {
        let mut notebook = empty();
        let sam = notebook.add_note(small("Sam")).unwrap();
        let note = notebook
            .add_note(NewNote {
                pages: vec![sam.id],
                ..small("Moved in April")
            })
            .unwrap();

        let renamed = notebook.rename_note(sam.id, "Samantha").unwrap();

        assert_eq!(notebook.search("samantha").unwrap(), vec![note, renamed]);
    }

    #[test]
    fn a_kind_search_shows_only_that_kind() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap();
        let sam = notebook
            .add_note(NewNote {
                kind: Some(person.id),
                ..small("Sam Lee")
            })
            .unwrap();
        notebook
            .add_note(NewNote {
                pages: vec![sam.id],
                ..small("Sam said hi")
            })
            .unwrap();

        assert_eq!(
            notebook.search_kind(person.id, "sam").unwrap(),
            vec![sam.clone()]
        );
        assert_eq!(
            notebook.search_kind(person.id, "").unwrap(),
            vec![sam.clone()]
        );
        assert!(notebook.search_kind(person.id, "said").unwrap().is_empty());
        assert!(notebook.search_kind(person.id, "piano").unwrap().is_empty());
    }
}
