use std::collections::BTreeMap;

use super::super::Notebook;
use super::super::notes::stage_note;
use super::{FORMAT, keep, same};
use crate::names::{fold, name_key};
use crate::record::{decode_record, encode_value};
use crate::store::{Batch, Store};
use crate::{Error, Id, Kind, Note, Result, Tag, keys};

struct Retired {
    id: Id,
    into: Id,
    bytes: Vec<u8>,
}

impl<S: Store> Notebook<S> {
    // Format 2 indexed names as written. From 3 they are indexed by handle,
    // and two tags or kinds with one handle are one. Whatever changes or is
    // merged away is kept under format-2/ first.
    pub(super) fn upgrade_format_2(&mut self) -> Result<()> {
        let notes = self.old_entries(keys::NOTES, decode_record::<Note>)?;
        let tags = self.old_entries(keys::TAGS, decode_record::<Tag>)?;
        let kinds = self.old_entries(keys::KINDS, decode_record::<Kind>)?;

        let mut batch = Batch::default();
        // Every old name key goes before any new one is put: one name's old
        // key can be another's new one.
        for (tag, _) in &tags {
            batch.delete(folded_tag_name(&tag.name));
        }
        for (kind, _) in &kinds {
            batch.delete(folded_kind_name(&kind.name));
        }

        let (tags, old_tags) = merge(tags, |tag| (tag.id, &tag.name));
        let (kinds, old_kinds) = merge(kinds, |kind| (kind.id, &kind.name));
        for tag in &tags {
            batch.put(keys::tag_name(&tag.name), encode_value(&tag.id)?);
        }
        for kind in &kinds {
            batch.put(keys::kind_name(&kind.name), encode_value(&kind.id)?);
        }
        for old in &old_tags {
            keep(&mut batch, keys::FORMAT_2, keys::tag(old.id), &old.bytes);
            batch.delete(keys::tag(old.id));
        }
        for old in &old_kinds {
            keep(&mut batch, keys::FORMAT_2, keys::kind(old.id), &old.bytes);
            batch.delete(keys::kind(old.id));
        }

        let tag_moves: BTreeMap<Id, Id> = old_tags.iter().map(|t| (t.id, t.into)).collect();
        let kind_moves: BTreeMap<Id, Id> = old_kinds.iter().map(|k| (k.id, k.into)).collect();
        let moved = |moves: &BTreeMap<Id, Id>, id: Id| moves.get(&id).copied().unwrap_or(id);
        let mut changed = Vec::new();
        for (before, bytes) in &notes {
            batch.delete(folded_note_name(before.name(), before.id));
            let mut after = before.clone();
            after.kind = before.kind.map(|kind| moved(&kind_moves, kind));
            after.tags = before
                .tags
                .iter()
                .map(|&tag| moved(&tag_moves, tag))
                .collect();
            if after == *before {
                batch.put(
                    keys::name(before.name(), before.id),
                    encode_value(&before.id)?,
                );
            } else {
                keep(&mut batch, keys::FORMAT_2, keys::note(before.id), bytes);
                stage_note(&mut batch, Some(before), &after)?;
                changed.push(after);
            }
        }
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT]);
        self.store.write(batch)?;

        for note in &changed {
            same(self.note(note.id)?, note)?;
        }
        for tag in &tags {
            same(self.find_tag(&tag.name)?, tag)?;
        }
        for kind in &kinds {
            same(self.find_kind(&kind.name)?, kind)?;
        }
        for old in &old_tags {
            if self.tag(old.id)?.is_some() {
                return Err(Error::UpgradeMismatch);
            }
        }
        for old in &old_kinds {
            if self.kind(old.id)?.is_some() {
                return Err(Error::UpgradeMismatch);
            }
        }
        Ok(())
    }
}

// Entries come in id order, so the first with a name is the oldest: it stays.
fn merge<T>(
    entries: Vec<(T, Vec<u8>)>,
    id_and_name: fn(&T) -> (Id, &str),
) -> (Vec<T>, Vec<Retired>) {
    let mut oldest: BTreeMap<String, Id> = BTreeMap::new();
    let mut kept = Vec::new();
    let mut retired = Vec::new();
    for (entry, bytes) in entries {
        let (id, name) = id_and_name(&entry);
        let into = *oldest.entry(name_key(name)).or_insert(id);
        if into == id {
            kept.push(entry);
        } else {
            retired.push(Retired { id, into, bytes });
        }
    }
    (kept, retired)
}

fn folded_note_name(name: &str, id: Id) -> Vec<u8> {
    format!("{}{}/{id}", keys::NOTES_BY_NAME, fold(name)).into_bytes()
}

fn folded_tag_name(name: &str) -> Vec<u8> {
    format!("{}{}", keys::TAGS_BY_NAME, fold(name)).into_bytes()
}

fn folded_kind_name(name: &str) -> Vec<u8> {
    format!("{}{}", keys::KINDS_BY_NAME, fold(name)).into_bytes()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::record::{Record, encode_record};
    use crate::store::MemoryStore;

    struct Format2 {
        store: MemoryStore,
        person: Kind,
        books: Kind,
        books_again: Kind,
        gifts: Tag,
        gifts_again: Tag,
        sam: Note,
        candles: Note,
        dune: Note,
    }

    fn id(n: u64) -> Id {
        Id::from_parts(n, n.into())
    }

    fn bytes(record: &impl Record) -> Vec<u8> {
        encode_record(record).unwrap()
    }

    fn pointer(id: Id) -> Vec<u8> {
        encode_value(&id).unwrap()
    }

    fn note(n: u64, body: &str) -> Note {
        Note {
            id: id(n),
            title: None,
            body: body.into(),
            kind: None,
            pages: BTreeSet::new(),
            tags: BTreeSet::new(),
        }
    }

    // As format 2 wrote it: names in keys lowercase, with their spaces.
    fn format_2() -> Format2 {
        let kind = |n, name: &str| Kind {
            id: id(n),
            name: name.into(),
        };
        let tag = |n, name: &str| Tag {
            id: id(n),
            name: name.into(),
        };
        let person = kind(1, "person");
        let books = kind(2, "My Books");
        let books_again = kind(3, "my-books");
        let gifts = tag(4, "gift ideas");
        let gifts_again = tag(5, "gift-ideas");
        let sam = Note {
            kind: Some(person.id),
            ..note(6, "Sam Willson")
        };
        let candles = Note {
            pages: BTreeSet::from([sam.id]),
            tags: BTreeSet::from([gifts_again.id]),
            ..note(7, "Loves lavender candles")
        };
        let dune = Note {
            kind: Some(books_again.id),
            tags: BTreeSet::from([gifts.id]),
            ..note(8, "Dune")
        };

        let mut batch = Batch::default();
        for kind in [&person, &books, &books_again] {
            batch.put(keys::kind(kind.id), bytes(kind));
            batch.put(folded_kind_name(&kind.name), pointer(kind.id));
        }
        for tag in [&gifts, &gifts_again] {
            batch.put(keys::tag(tag.id), bytes(tag));
            batch.put(folded_tag_name(&tag.name), pointer(tag.id));
        }
        for note in [&sam, &candles, &dune] {
            batch.put(keys::note(note.id), bytes(note));
            batch.put(folded_note_name(note.name(), note.id), pointer(note.id));
            batch.put(keys::short(note.id), pointer(note.id));
            if let Some(kind) = note.kind {
                batch.put(keys::kind_note(kind, note.id), pointer(note.id));
            }
            for &page in &note.pages {
                batch.put(keys::page_note(page, note.id), pointer(note.id));
            }
            for &tag in &note.tags {
                batch.put(keys::tag_note(tag, note.id), pointer(note.id));
            }
        }
        batch.put(keys::FORMAT.to_vec(), vec![2]);
        let mut store = MemoryStore::default();
        store.write(batch).unwrap();

        Format2 {
            store,
            person,
            books,
            books_again,
            gifts,
            gifts_again,
            sam,
            candles,
            dune,
        }
    }

    fn entry(notebook: &Notebook<MemoryStore>, key: &[u8]) -> Option<Vec<u8>> {
        notebook.store().get(key).unwrap()
    }

    fn archived(notebook: &Notebook<MemoryStore>, key: Vec<u8>) -> Option<Vec<u8>> {
        let mut copy = keys::FORMAT_2.as_bytes().to_vec();
        copy.extend(key);
        entry(notebook, &copy)
    }

    #[test]
    fn names_are_found_by_handle_and_stored_as_written() {
        let Format2 {
            store, books, sam, ..
        } = format_2();

        let notebook = Notebook::open(store).unwrap();

        assert_eq!(entry(&notebook, keys::FORMAT), Some(vec![3]));
        assert_eq!(
            notebook.find_notes("sam-willson").unwrap(),
            vec![sam.clone()]
        );
        assert_eq!(notebook.find_kind("my-books").unwrap(), Some(books.clone()));
        assert_eq!(
            entry(&notebook, &folded_note_name("Sam Willson", sam.id)),
            None
        );
        assert_eq!(entry(&notebook, &folded_tag_name("gift ideas")), None);
        assert_eq!(entry(&notebook, &folded_kind_name(&books.name)), None);
    }

    #[test]
    fn tags_and_kinds_sharing_a_handle_merge_into_the_oldest() {
        let Format2 {
            store,
            person,
            books,
            books_again,
            gifts,
            gifts_again,
            sam,
            candles,
            dune,
        } = format_2();

        let notebook = Notebook::open(store).unwrap();

        let moved_candles = Note {
            tags: BTreeSet::from([gifts.id]),
            ..candles.clone()
        };
        let moved_dune = Note {
            kind: Some(books.id),
            ..dune.clone()
        };
        assert_eq!(notebook.tags().unwrap(), vec![gifts.clone()]);
        assert_eq!(
            notebook.kinds().unwrap(),
            vec![books.clone(), person.clone()]
        );
        assert_eq!(
            notebook.notes_tagged(gifts.id).unwrap(),
            vec![moved_dune.clone(), moved_candles.clone()]
        );
        assert_eq!(notebook.notes_of_kind(books.id).unwrap(), vec![moved_dune]);
        assert_eq!(notebook.notes_on(sam.id).unwrap(), vec![moved_candles]);
        assert!(notebook.notes_tagged(gifts_again.id).unwrap().is_empty());
        assert!(notebook.notes_of_kind(books_again.id).unwrap().is_empty());
    }

    #[test]
    fn keeps_what_it_changed_or_merged_away() {
        let Format2 {
            store,
            books_again,
            gifts_again,
            sam,
            candles,
            dune,
            ..
        } = format_2();

        let notebook = Notebook::open(store).unwrap();

        let old = |key| archived(&notebook, key);
        assert_eq!(old(keys::tag(gifts_again.id)), Some(bytes(&gifts_again)));
        assert_eq!(old(keys::kind(books_again.id)), Some(bytes(&books_again)));
        assert_eq!(old(keys::note(candles.id)), Some(bytes(&candles)));
        assert_eq!(old(keys::note(dune.id)), Some(bytes(&dune)));
        assert_eq!(old(keys::note(sam.id)), None);
    }
}
