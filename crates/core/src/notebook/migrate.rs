use serde::de::DeserializeOwned;

use super::Notebook;
use super::notes::stage_note;
use super::people::stage_person;
use super::tags::stage_tag_record;
use crate::record::exact;
use crate::store::{Batch, Store};
use crate::{Error, Note, Person, Result, Tag, keys};

const FORMAT: u8 = 1;

impl<S: Store> Notebook<S> {
    pub(super) fn migrate(&mut self) -> Result<()> {
        match self.store.get(keys::FORMAT)? {
            None => self.upgrade_first_format(),
            Some(format) if format == [FORMAT] => Ok(()),
            Some(_) => Err(Error::NewerNotebook),
        }
    }

    // The first format, from 2026-12-21, saved entries with no version byte
    // and kept no word or short-id index. Its bytes are kept under
    // first-format/ for good, so an upgrade can never lose them.
    fn upgrade_first_format(&mut self) -> Result<()> {
        let people: Vec<(Person, Vec<u8>)> = self.first_format(keys::PEOPLE)?;
        let tags: Vec<(Tag, Vec<u8>)> = self.first_format(keys::TAGS)?;
        let notes: Vec<(Note, Vec<u8>)> = self.first_format(keys::NOTES)?;

        let mut batch = Batch::default();
        for (person, old) in &people {
            keep(&mut batch, keys::person(person.id), old);
            stage_person(&mut batch, None, person)?;
        }
        for (tag, old) in &tags {
            keep(&mut batch, keys::tag(tag.id), old);
            stage_tag_record(&mut batch, tag)?;
        }
        for (note, old) in &notes {
            keep(&mut batch, keys::note(note.id), old);
            stage_note(&mut batch, None, note)?;
        }
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT]);
        self.store.write(batch)?;

        for (person, _) in &people {
            same(self.person(person.id)?, person)?;
        }
        for (tag, _) in &tags {
            same(self.tag(tag.id)?, tag)?;
        }
        for (note, _) in &notes {
            same(self.note(note.id)?, note)?;
        }
        Ok(())
    }

    fn first_format<T: DeserializeOwned>(&self, prefix: &str) -> Result<Vec<(T, Vec<u8>)>> {
        self.store
            .scan(prefix.as_bytes())?
            .into_iter()
            .map(|bytes| Ok((exact(&bytes)?, bytes)))
            .collect()
    }
}

fn keep(batch: &mut Batch, key: Vec<u8>, old: &[u8]) {
    let mut copy = keys::FIRST_FORMAT.as_bytes().to_vec();
    copy.extend(key);
    batch.put(copy, old.to_vec());
}

fn same<T: PartialEq>(read_back: Option<T>, expected: &T) -> Result<()> {
    match read_back {
        Some(value) if &value == expected => Ok(()),
        _ => Err(Error::UpgradeMismatch),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::store::{DiskStore, MemoryStore};
    use crate::{Id, short_id};

    fn raw<T: serde::Serialize>(value: &T) -> Vec<u8> {
        postcard::to_allocvec(value).unwrap()
    }

    fn first_format_notebook() -> (MemoryStore, Person, Note) {
        let sam = Person {
            id: Id::new(),
            name: "Sam".into(),
        };
        let note = Note {
            id: Id::new(),
            title: None,
            body: "Loves lavender candles".into(),
            people: BTreeSet::from([sam.id]),
            tags: BTreeSet::new(),
        };
        let mut store = MemoryStore::default();
        let mut batch = Batch::default();
        batch.put(keys::person(sam.id), raw(&sam));
        batch.put(keys::person_name(&sam.name, sam.id), raw(&sam.id));
        batch.put(keys::note(note.id), raw(&note));
        batch.put(keys::person_note(sam.id, note.id), raw(&note.id));
        store.write(batch).unwrap();
        (store, sam, note)
    }

    #[test]
    fn upgrades_a_first_format_notebook() {
        let (store, sam, note) = first_format_notebook();

        let notebook = Notebook::open(store).unwrap();

        assert_eq!(notebook.notes_about(sam.id).unwrap(), vec![note.clone()]);
        assert_eq!(notebook.search("lavendr").unwrap(), vec![note]);
        assert_eq!(notebook.find_people(&short_id(sam.id)).unwrap(), vec![sam]);
    }

    #[test]
    fn keeps_the_old_bytes_after_upgrading() {
        let (store, sam, note) = first_format_notebook();

        let notebook = Notebook::open(store).unwrap();

        let old = |key: Vec<u8>| {
            let mut copy = keys::FIRST_FORMAT.as_bytes().to_vec();
            copy.extend(key);
            notebook.store().get(&copy).unwrap()
        };
        assert_eq!(old(keys::person(sam.id)), Some(raw(&sam)));
        assert_eq!(old(keys::note(note.id)), Some(raw(&note)));
    }

    #[test]
    fn refuses_bytes_it_does_not_understand_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.redb");
        let note = Note {
            id: Id::new(),
            title: None,
            body: "Loves lavender candles".into(),
            people: BTreeSet::new(),
            tags: BTreeSet::new(),
        };
        let mut odd = raw(&note);
        odd.push(42);
        let mut store = DiskStore::open(&path).unwrap();
        let mut batch = Batch::default();
        batch.put(keys::note(note.id), odd.clone());
        store.write(batch).unwrap();

        assert!(matches!(Notebook::open(store), Err(Error::ExtraBytes)));

        let store = DiskStore::open(&path).unwrap();
        assert_eq!(store.get(&keys::note(note.id)).unwrap(), Some(odd));
        assert_eq!(store.get(keys::FORMAT).unwrap(), None);
    }

    #[test]
    fn refuses_a_newer_notebook() {
        let mut store = MemoryStore::default();
        let mut batch = Batch::default();
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT + 1]);
        store.write(batch).unwrap();

        assert!(matches!(Notebook::open(store), Err(Error::NewerNotebook)));
    }
}
