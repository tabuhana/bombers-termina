mod handles;
mod history;
mod saved;

use std::collections::{BTreeMap, BTreeSet};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::Notebook;
use super::kinds::stage_kind_record;
use super::notes::stage_note;
use crate::names::{fold, handle};
use crate::record::{OldNote, decode_record, encode_record, encode_value, exact};
use crate::store::{Batch, Store};
use crate::{Error, Id, Kind, Note, Result, Tag, keys};

const FORMAT: u8 = 5;
const FORMAT_4: u8 = 4;
const FORMAT_3: u8 = 3;
const FORMAT_2: u8 = 2;

const OLD_PEOPLE: &str = "person/";

#[derive(Serialize, Deserialize)]
struct OldPerson {
    id: Id,
    name: String,
}

type Decode<T> = fn(&[u8]) -> Result<T>;

struct Retired {
    id: Id,
    into: Id,
    bytes: Vec<u8>,
}

type Merged<T> = (Vec<(T, Vec<u8>)>, Vec<Retired>);

impl<S: Store> Notebook<S> {
    pub(super) fn migrate(&mut self) -> Result<()> {
        match self.store.get(keys::FORMAT)? {
            None if self.store.scan(b"")?.is_empty() => return self.start_fresh(),
            None => self.upgrade_first_format()?,
            Some(format) if format == [1] => self.upgrade_format_1()?,
            Some(format) if format == [FORMAT_2] => {}
            Some(format) if format == [FORMAT_3] => {
                self.upgrade_format_3()?;
                return self.upgrade_format_4();
            }
            Some(format) if format == [FORMAT_4] => return self.upgrade_format_4(),
            Some(format) if format == [FORMAT] => return Ok(()),
            Some(_) => return Err(Error::NewerNotebook),
        }
        self.upgrade_format_2()?;
        self.upgrade_format_3()?;
        self.upgrade_format_4()
    }

    fn start_fresh(&mut self) -> Result<()> {
        let mut batch = Batch::default();
        self.stage_person_kind(&mut batch)?;
        let device = self.new_id()?;
        batch.put(keys::DEVICE.to_vec(), encode_value(&device)?);
        self.log(&mut batch, device, 0)?;
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT]);
        self.store.write(batch)
    }

    // The first format, from 2026-12-21, saved entries with no version byte
    // and kept no word or short-id index. Its bytes are kept under
    // first-format/ for good, so an upgrade can never lose them.
    fn upgrade_first_format(&mut self) -> Result<()> {
        let people = self.old_entries(OLD_PEOPLE, exact::<OldPerson>)?;
        let notes = self.old_entries(keys::NOTES, exact::<OldNote>)?;
        let tags = self.old_entries(keys::TAGS, exact::<Tag>)?;

        let mut batch = Batch::default();
        for (person, old) in &people {
            keep(&mut batch, keys::FIRST_FORMAT, old_person(person.id), old);
        }
        for (note, old) in &notes {
            keep(&mut batch, keys::FIRST_FORMAT, keys::note(note.id), old);
        }
        for (tag, old) in &tags {
            keep(&mut batch, keys::FIRST_FORMAT, keys::tag(tag.id), old);
        }
        self.convert(batch, records(people), records(notes), records(tags))
    }

    // Format 1 kept people apart from notes. Its person and note bytes are
    // kept under format-1/ for good.
    fn upgrade_format_1(&mut self) -> Result<()> {
        let people = self.old_entries(OLD_PEOPLE, version_1::<OldPerson>)?;
        let notes = self.old_entries(keys::NOTES, version_1::<OldNote>)?;
        let tags = self.old_entries(keys::TAGS, decode_record::<Tag>)?;

        let mut batch = Batch::default();
        for (person, old) in &people {
            keep(&mut batch, keys::FORMAT_1, old_person(person.id), old);
        }
        for (note, old) in &notes {
            keep(&mut batch, keys::FORMAT_1, keys::note(note.id), old);
        }
        self.convert(batch, records(people), records(notes), records(tags))
    }

    // Each person becomes a note of the kind "person" under the same id, so
    // the notes that were about them are now on their page.
    fn convert(
        &mut self,
        mut batch: Batch,
        people: Vec<OldPerson>,
        notes: Vec<OldNote>,
        tags: Vec<Tag>,
    ) -> Result<()> {
        let kind = self.stage_person_kind(&mut batch)?;

        for person in &people {
            batch.delete(old_person(person.id));
            batch.delete(old_person_name(&person.name, person.id));
        }
        for note in &notes {
            for &person in &note.people {
                batch.delete(old_person_note(person, note.id));
            }
        }

        let converted: Vec<Note> = people
            .into_iter()
            .map(|person| Note {
                id: person.id,
                title: None,
                body: person.name,
                kind: Some(kind),
                pages: BTreeSet::new(),
                tags: BTreeSet::new(),
            })
            .chain(notes.into_iter().map(Note::from))
            .collect();
        for note in &converted {
            stage_note(&mut batch, None, note)?;
        }
        for tag in &tags {
            batch.put(keys::tag(tag.id), encode_record(tag)?);
            batch.put(format_3_tag_name(&tag.name), encode_value(&tag.id)?);
        }
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT_2]);
        self.store.write(batch)?;

        for note in &converted {
            same(self.note(note.id)?, note)?;
        }
        for tag in &tags {
            same(self.tag(tag.id)?, tag)?;
        }
        Ok(())
    }

    fn stage_person_kind(&mut self, batch: &mut Batch) -> Result<Id> {
        if let Some(kind) = self.find_kind("person")? {
            return Ok(kind.id);
        }
        let kind = Kind {
            id: self.new_id()?,
            name: "person".into(),
        };
        stage_kind_record(batch, &kind)?;
        Ok(kind.id)
    }

    fn old_entries<T>(&self, prefix: &str, decode: Decode<T>) -> Result<Vec<(T, Vec<u8>)>> {
        self.store
            .scan(prefix.as_bytes())?
            .into_iter()
            .map(|bytes| Ok((decode(&bytes)?, bytes)))
            .collect()
    }
}

fn version_1<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    match bytes.split_first() {
        Some((&1, rest)) => exact(rest),
        Some((&version, _)) => Err(Error::UnknownVersion(version)),
        None => Err(Error::BrokenIndex),
    }
}

fn records<T>(entries: Vec<(T, Vec<u8>)>) -> Vec<T> {
    entries.into_iter().map(|(record, _)| record).collect()
}

fn old_person(id: Id) -> Vec<u8> {
    format!("{OLD_PEOPLE}{id}").into_bytes()
}

fn old_person_name(name: &str, id: Id) -> Vec<u8> {
    format!("person-name/{}/{id}", fold(name)).into_bytes()
}

fn old_person_note(person: Id, note: Id) -> Vec<u8> {
    format!("person-note/{person}/{note}").into_bytes()
}

// What told tag and kind names apart up to format 3: the handle, or the text
// of a name that had none.
fn format_3_key(name: &str) -> String {
    let handle = handle(name);
    if handle.is_empty() {
        fold(name)
    } else {
        handle
    }
}

fn format_3_tag_name(name: &str) -> Vec<u8> {
    format!("{}{}", keys::TAGS_BY_NAME, format_3_key(name)).into_bytes()
}

fn format_3_kind_name(name: &str) -> Vec<u8> {
    format!("{}{}", keys::KINDS_BY_NAME, format_3_key(name)).into_bytes()
}

// Entries come in id order, so the first with a name is the oldest: it stays.
fn merge<T>(entries: Vec<(T, Vec<u8>)>, id_and_key: impl Fn(&T) -> (Id, String)) -> Merged<T> {
    let mut oldest: BTreeMap<String, Id> = BTreeMap::new();
    let mut kept = Vec::new();
    let mut retired = Vec::new();
    for (entry, bytes) in entries {
        let (id, key) = id_and_key(&entry);
        let into = *oldest.entry(key).or_insert(id);
        if into == id {
            kept.push((entry, bytes));
        } else {
            retired.push(Retired { id, into, bytes });
        }
    }
    (kept, retired)
}

// A note as it is once merged-away tags and kinds are swapped for the kept ones.
fn moved(note: &Note, kinds: &[Retired], tags: &[Retired]) -> Note {
    let to = |retired: &[Retired], id: Id| {
        retired
            .iter()
            .find(|old| old.id == id)
            .map_or(id, |old| old.into)
    };
    let mut after = note.clone();
    after.kind = note.kind.map(|kind| to(kinds, kind));
    after.tags = note.tags.iter().map(|&tag| to(tags, tag)).collect();
    after
}

fn keep(batch: &mut Batch, archive: &str, key: Vec<u8>, old: &[u8]) {
    let mut copy = archive.as_bytes().to_vec();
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
    use super::*;
    use crate::short_id;
    use crate::store::{DiskStore, MemoryStore};

    fn raw<T: Serialize>(value: &T) -> Vec<u8> {
        postcard::to_allocvec(value).unwrap()
    }

    fn versioned<T: Serialize>(value: &T) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend(raw(value));
        bytes
    }

    struct Old {
        store: MemoryStore,
        sam: OldPerson,
        note: OldNote,
        tag: Tag,
    }

    fn old_records() -> (OldPerson, OldNote, Tag) {
        let sam = OldPerson {
            id: Id::new(),
            name: "Sam".into(),
        };
        let tag = Tag {
            id: Id::new(),
            name: "gifts".into(),
        };
        let note = OldNote {
            id: Id::new(),
            title: None,
            body: "Loves lavender candles".into(),
            people: BTreeSet::from([sam.id]),
            tags: BTreeSet::from([tag.id]),
        };
        (sam, note, tag)
    }

    fn first_format_notebook() -> Old {
        let (sam, note, tag) = old_records();
        let mut batch = Batch::default();
        batch.put(old_person(sam.id), raw(&sam));
        batch.put(old_person_name(&sam.name, sam.id), raw(&sam.id));
        batch.put(keys::note(note.id), raw(&note));
        batch.put(old_person_note(sam.id, note.id), raw(&note.id));
        batch.put(keys::tag(tag.id), raw(&tag));
        batch.put(keys::tag_name(&tag.name), raw(&tag.id));
        batch.put(keys::tag_note(tag.id, note.id), raw(&note.id));
        let mut store = MemoryStore::default();
        store.write(batch).unwrap();
        Old {
            store,
            sam,
            note,
            tag,
        }
    }

    fn format_1_notebook() -> Old {
        let (sam, note, tag) = old_records();
        let mut batch = Batch::default();
        batch.put(old_person(sam.id), versioned(&sam));
        batch.put(old_person_name(&sam.name, sam.id), raw(&sam.id));
        batch.put(keys::short(sam.id), raw(&sam.id));
        batch.put(keys::note(note.id), versioned(&note));
        batch.put(old_person_note(sam.id, note.id), raw(&note.id));
        batch.put(keys::short(note.id), raw(&note.id));
        for word in ["loves", "lavender", "candles"] {
            batch.put(keys::word(word), raw(&word.to_string()));
            batch.put(keys::word_note(word, note.id), raw(&note.id));
        }
        batch.put(keys::tag(tag.id), versioned(&tag));
        batch.put(keys::tag_name(&tag.name), raw(&tag.id));
        batch.put(keys::tag_note(tag.id, note.id), raw(&note.id));
        batch.put(keys::FORMAT.to_vec(), vec![1]);
        let mut store = MemoryStore::default();
        store.write(batch).unwrap();
        Old {
            store,
            sam,
            note,
            tag,
        }
    }

    fn check_upgraded(
        notebook: &Notebook<MemoryStore>,
        sam: &OldPerson,
        note: &OldNote,
        tag: &Tag,
    ) {
        let person = notebook.find_kind("person").unwrap().unwrap();
        let sam_note = Note {
            id: sam.id,
            title: None,
            body: "Sam".into(),
            kind: Some(person.id),
            pages: BTreeSet::new(),
            tags: BTreeSet::new(),
        };
        let candles = Note {
            id: note.id,
            title: None,
            body: note.body.clone(),
            kind: None,
            pages: BTreeSet::from([sam.id]),
            tags: BTreeSet::from([tag.id]),
        };

        assert_eq!(
            notebook.store().get(keys::FORMAT).unwrap(),
            Some(vec![FORMAT])
        );
        assert_eq!(
            notebook.notes_of_kind(person.id).unwrap(),
            vec![sam_note.clone()]
        );
        assert_eq!(notebook.notes_on(sam.id).unwrap(), vec![candles.clone()]);
        assert_eq!(
            notebook.notes_tagged(tag.id).unwrap(),
            vec![candles.clone()]
        );
        assert_eq!(notebook.search("lavendr").unwrap(), vec![candles]);
        assert_eq!(
            notebook.find_notes(&short_id(sam.id)).unwrap(),
            vec![sam_note]
        );
    }

    fn check_old_keys_gone(notebook: &Notebook<MemoryStore>, sam: &OldPerson, note: &OldNote) {
        for key in [
            old_person(sam.id),
            old_person_name(&sam.name, sam.id),
            old_person_note(sam.id, note.id),
        ] {
            assert_eq!(notebook.store().get(&key).unwrap(), None);
        }
    }

    fn archived(notebook: &Notebook<MemoryStore>, archive: &str, key: Vec<u8>) -> Option<Vec<u8>> {
        let mut copy = archive.as_bytes().to_vec();
        copy.extend(key);
        notebook.store().get(&copy).unwrap()
    }

    #[test]
    fn a_fresh_notebook_has_the_kind_person() {
        let notebook = Notebook::open(MemoryStore::default()).unwrap();

        let kinds = notebook.kinds().unwrap();
        assert_eq!(kinds.len(), 1);
        assert_eq!(kinds[0].name, "person");
        assert_eq!(notebook.store().get(keys::FORMAT).unwrap(), Some(vec![5]));
    }

    #[test]
    fn upgrades_a_first_format_notebook() {
        let Old {
            store,
            sam,
            note,
            tag,
        } = first_format_notebook();

        let notebook = Notebook::open(store).unwrap();

        check_upgraded(&notebook, &sam, &note, &tag);
        check_old_keys_gone(&notebook, &sam, &note);
    }

    #[test]
    fn keeps_the_first_format_bytes() {
        let Old {
            store,
            sam,
            note,
            tag,
        } = first_format_notebook();

        let notebook = Notebook::open(store).unwrap();

        let old = |key| archived(&notebook, keys::FIRST_FORMAT, key);
        assert_eq!(old(old_person(sam.id)), Some(raw(&sam)));
        assert_eq!(old(keys::note(note.id)), Some(raw(&note)));
        assert_eq!(old(keys::tag(tag.id)), Some(raw(&tag)));
    }

    #[test]
    fn upgrades_a_format_1_notebook() {
        let Old {
            store,
            sam,
            note,
            tag,
        } = format_1_notebook();

        let notebook = Notebook::open(store).unwrap();

        check_upgraded(&notebook, &sam, &note, &tag);
        check_old_keys_gone(&notebook, &sam, &note);
    }

    #[test]
    fn keeps_the_format_1_bytes() {
        let Old {
            store, sam, note, ..
        } = format_1_notebook();

        let notebook = Notebook::open(store).unwrap();

        let old = |key| archived(&notebook, keys::FORMAT_1, key);
        assert_eq!(old(old_person(sam.id)), Some(versioned(&sam)));
        assert_eq!(old(keys::note(note.id)), Some(versioned(&note)));
    }

    #[test]
    fn merges_tags_from_an_old_notebook_that_share_a_handle() {
        let older = Tag {
            id: Id::from_parts(1, 1),
            name: "gift ideas".into(),
        };
        let younger = Tag {
            id: Id::from_parts(2, 2),
            name: "gift-ideas".into(),
        };
        let note = OldNote {
            id: Id::from_parts(3, 3),
            title: None,
            body: "Loves lavender candles".into(),
            people: BTreeSet::new(),
            tags: BTreeSet::from([younger.id]),
        };
        let mut batch = Batch::default();
        for tag in [&older, &younger] {
            batch.put(keys::tag(tag.id), versioned(tag));
        }
        batch.put(keys::note(note.id), versioned(&note));
        batch.put(keys::tag_note(younger.id, note.id), raw(&note.id));
        batch.put(keys::FORMAT.to_vec(), vec![1]);
        let mut store = MemoryStore::default();
        store.write(batch).unwrap();

        let notebook = Notebook::open(store).unwrap();

        let renamed = Tag {
            name: "gift-ideas".into(),
            ..older.clone()
        };
        assert_eq!(notebook.tags().unwrap(), vec![renamed]);
        let tagged = notebook.notes_tagged(older.id).unwrap();
        assert_eq!(tagged.len(), 1);
        assert_eq!(tagged[0].id, note.id);
        assert_eq!(
            archived(&notebook, keys::FORMAT_2, keys::tag(younger.id)),
            Some(versioned(&younger))
        );
    }

    #[test]
    fn refuses_bytes_it_does_not_understand_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.redb");
        let note = OldNote {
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
        assert_eq!(store.scan(b"").unwrap().len(), 1);
    }

    #[test]
    fn refuses_a_newer_notebook() {
        let mut store = MemoryStore::default();
        let mut batch = Batch::default();
        batch.put(keys::FORMAT.to_vec(), vec![6]);
        store.write(batch).unwrap();

        assert!(matches!(Notebook::open(store), Err(Error::NewerNotebook)));
    }
}
