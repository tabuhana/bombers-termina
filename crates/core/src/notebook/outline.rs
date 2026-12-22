use std::collections::{BTreeMap, BTreeSet};

use super::{Notebook, Page};
use crate::names::fold;
use crate::store::Store;
use crate::{Error, Id, Note, Result};

/// The whole notebook: the notes on no page, then a page per heading.
#[derive(Debug, PartialEq, Eq)]
pub struct Outline {
    pub loose: Vec<Note>,
    pub pages: Vec<Page>,
}

impl<S: Store> Notebook<S> {
    pub fn outline(&self) -> Result<Outline> {
        let notes = self.notes()?;
        let with_notes: BTreeSet<Id> = notes
            .iter()
            .flat_map(|note| note.pages.iter().copied())
            .collect();
        let kinds: BTreeMap<Id, String> = self
            .kinds()?
            .into_iter()
            .map(|kind| (kind.id, kind.name))
            .collect();

        let mut loose = Vec::new();
        let mut headings = Vec::new();
        for note in notes {
            let kind = match note.kind {
                Some(id) => Some(kinds.get(&id).ok_or(Error::BrokenIndex)?.as_str()),
                None => None,
            };
            if kind.is_some() || with_notes.contains(&note.id) {
                // People, then the other kinds, then plain notes.
                let rank = match kind {
                    Some("person") => 0,
                    Some(_) => 1,
                    None => 2,
                };
                let kind = kind.unwrap_or_default().to_string();
                headings.push(((rank, kind, fold(note.name())), note.id));
            } else if note.pages.is_empty() {
                loose.push(note);
            }
        }
        headings.sort_by(|a, b| a.0.cmp(&b.0));

        let pages = headings
            .into_iter()
            .map(|(_, id)| self.page(id))
            .collect::<Result<_>>()?;
        Ok(Outline { loose, pages })
    }
}

#[cfg(test)]
mod tests {
    use crate::notebook::empty;
    use crate::{Id, NewNote, Note};

    fn new(body: &str, kind: Option<Id>, pages: &[Id]) -> NewNote {
        NewNote {
            body: body.into(),
            kind,
            pages: pages.to_vec(),
            ..NewNote::default()
        }
    }

    fn bodies(notes: &[Note]) -> Vec<&str> {
        notes.iter().map(|note| note.body.as_str()).collect()
    }

    #[test]
    fn an_empty_notebook_has_an_empty_outline() {
        let outline = empty().outline().unwrap();

        assert!(outline.loose.is_empty());
        assert!(outline.pages.is_empty());
    }

    #[test]
    fn people_then_other_kinds_then_plain_pages() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap().id;
        let book = notebook.add_kind("book").unwrap().id;
        let album = notebook.add_kind("album").unwrap().id;
        let trip = notebook.add_note(new("Trip", None, &[])).unwrap().id;
        let attic = notebook.add_note(new("attic", None, &[])).unwrap().id;
        for (body, kind) in [
            ("Ulysses", book),
            ("Zoe", person),
            ("dune", book),
            ("Blue", album),
            ("alex", person),
        ] {
            notebook.add_note(new(body, Some(kind), &[])).unwrap();
        }
        notebook.add_note(new("Pack socks", None, &[trip])).unwrap();
        notebook.add_note(new("Old lamp", None, &[attic])).unwrap();

        let outline = notebook.outline().unwrap();
        let headings: Vec<_> = outline
            .pages
            .iter()
            .map(|page| page.note.body.as_str())
            .collect();

        assert_eq!(
            headings,
            ["alex", "Zoe", "Blue", "dune", "Ulysses", "attic", "Trip"]
        );
        assert!(outline.loose.is_empty());
    }

    #[test]
    fn loose_notes_are_on_no_page_and_newest_first() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap().id;
        notebook.add_note(new("older", None, &[])).unwrap();
        let sam = notebook.add_note(new("Sam", Some(person), &[])).unwrap().id;
        let trip = notebook.add_note(new("Trip", None, &[])).unwrap().id;
        notebook.add_note(new("Pack socks", None, &[trip])).unwrap();
        notebook.add_note(new("newer", None, &[])).unwrap();

        let outline = notebook.outline().unwrap();

        assert_eq!(bodies(&outline.loose), ["newer", "older"]);
        let headings: Vec<Id> = outline.pages.iter().map(|page| page.note.id).collect();
        assert_eq!(headings, [sam, trip]);
    }

    #[test]
    fn a_note_on_two_pages_shows_under_each() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap().id;
        let alex = notebook.add_note(new("Alex", Some(person), &[])).unwrap();
        let sam = notebook.add_note(new("Sam", Some(person), &[])).unwrap();
        let both = notebook
            .add_note(new("Met in May", None, &[alex.id, sam.id]))
            .unwrap();

        let outline = notebook.outline().unwrap();

        assert!(outline.loose.is_empty());
        assert_eq!(outline.pages.len(), 2);
        for page in outline.pages {
            assert_eq!(page.sections.len(), 1);
            assert_eq!(page.sections[0].notes, std::slice::from_ref(&both));
        }
    }
}
