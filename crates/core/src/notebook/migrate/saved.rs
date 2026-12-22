use super::super::Notebook;
use super::super::kinds::stage_kind_record;
use super::super::notes::stage_note;
use super::super::tags::stage_tag_record;
use super::{FORMAT_4, format_3_kind_name, format_3_tag_name, keep, merge, moved, same};
use crate::names::{handle, short_id};
use crate::record::decode_record;
use crate::store::{Batch, Store};
use crate::{Error, Id, Kind, Note, Result, Tag, keys};

impl<S: Store> Notebook<S> {
    // From 4 a tag or kind is saved under its handle, not as written. Whatever
    // changes or is merged away is kept under format-3/ first.
    pub(super) fn upgrade_format_3(&mut self) -> Result<()> {
        let notes = self.old_entries(keys::NOTES, decode_record::<Note>)?;
        let tags = self.old_entries(keys::TAGS, decode_record::<Tag>)?;
        let kinds = self.old_entries(keys::KINDS, decode_record::<Kind>)?;

        let mut batch = Batch::default();
        // Only a name with no handle was keyed by its text.
        for (tag, _) in tags.iter().filter(|(t, _)| handle(&t.name).is_empty()) {
            batch.delete(format_3_tag_name(&tag.name));
        }
        for (kind, _) in kinds.iter().filter(|(k, _)| handle(&k.name).is_empty()) {
            batch.delete(format_3_kind_name(&kind.name));
        }

        let (tags, old_tags) = merge(tags, |tag| (tag.id, saved_name(&tag.name, tag.id)));
        let (kinds, old_kinds) = merge(kinds, |kind| (kind.id, saved_name(&kind.name, kind.id)));
        for old in &old_tags {
            keep(&mut batch, keys::FORMAT_3, keys::tag(old.id), &old.bytes);
            batch.delete(keys::tag(old.id));
        }
        for old in &old_kinds {
            keep(&mut batch, keys::FORMAT_3, keys::kind(old.id), &old.bytes);
            batch.delete(keys::kind(old.id));
        }

        let mut saved_tags = Vec::new();
        for (mut tag, bytes) in tags {
            let name = saved_name(&tag.name, tag.id);
            if name != tag.name {
                keep(&mut batch, keys::FORMAT_3, keys::tag(tag.id), &bytes);
                tag.name = name;
                stage_tag_record(&mut batch, &tag)?;
            }
            saved_tags.push(tag);
        }
        let mut saved_kinds = Vec::new();
        for (mut kind, bytes) in kinds {
            let name = saved_name(&kind.name, kind.id);
            if name != kind.name {
                keep(&mut batch, keys::FORMAT_3, keys::kind(kind.id), &bytes);
                kind.name = name;
                stage_kind_record(&mut batch, &kind)?;
            }
            saved_kinds.push(kind);
        }

        let mut changed = Vec::new();
        for (before, bytes) in &notes {
            let after = moved(before, &old_kinds, &old_tags);
            if after != *before {
                keep(&mut batch, keys::FORMAT_3, keys::note(before.id), bytes);
                stage_note(&mut batch, Some(before), &after)?;
                changed.push(after);
            }
        }
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT_4]);
        self.store.write(batch)?;

        for note in &changed {
            same(self.note(note.id)?, note)?;
        }
        for tag in &saved_tags {
            same(self.find_tag(&tag.name)?, tag)?;
        }
        for kind in &saved_kinds {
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

fn saved_name(name: &str, id: Id) -> String {
    let handle = handle(name);
    if handle.is_empty() {
        format!("untitled-{}", short_id(id))
    } else {
        handle
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::record::{Record, encode_record, encode_value};
    use crate::store::MemoryStore;

    fn id(n: u64) -> Id {
        Id::from_parts(n, n.into())
    }

    fn bytes(record: &impl Record) -> Vec<u8> {
        encode_record(record).unwrap()
    }

    fn pointer(id: Id) -> Vec<u8> {
        encode_value(&id).unwrap()
    }

    fn tag(n: u64, name: &str) -> Tag {
        Tag {
            id: id(n),
            name: name.into(),
        }
    }

    fn note(n: u64, body: &str, kind: Option<Id>, tags: &[Id]) -> Note {
        Note {
            id: id(n),
            title: None,
            body: body.into(),
            kind,
            pages: BTreeSet::new(),
            tags: tags.iter().copied().collect(),
        }
    }

    // As format 3 wrote it: names as written, keyed by handle, or by their
    // text when they had none.
    fn format_3(kinds: &[&Kind], tags: &[&Tag], notes: &[&Note]) -> MemoryStore {
        let mut batch = Batch::default();
        for &kind in kinds {
            batch.put(keys::kind(kind.id), bytes(kind));
            batch.put(format_3_kind_name(&kind.name), pointer(kind.id));
        }
        for &tag in tags {
            batch.put(keys::tag(tag.id), bytes(tag));
            batch.put(format_3_tag_name(&tag.name), pointer(tag.id));
        }
        for &note in notes {
            stage_note(&mut batch, None, note).unwrap();
        }
        batch.put(keys::FORMAT.to_vec(), vec![3]);
        let mut store = MemoryStore::default();
        store.write(batch).unwrap();
        store
    }

    fn entry(notebook: &Notebook<MemoryStore>, key: &[u8]) -> Option<Vec<u8>> {
        notebook.store().get(key).unwrap()
    }

    fn archived(notebook: &Notebook<MemoryStore>, key: Vec<u8>) -> Option<Vec<u8>> {
        let mut copy = keys::FORMAT_3.as_bytes().to_vec();
        copy.extend(key);
        entry(notebook, &copy)
    }

    #[test]
    fn saves_tag_and_kind_names_as_handles() {
        let sci_fi = Kind {
            id: id(1),
            name: "Sci Fi".into(),
        };
        let gifts = tag(2, "gift ideas");
        let present = tag(3, "\u{1F381}");
        let work = tag(4, "work");
        let dune = note(5, "Dune", Some(sci_fi.id), &[gifts.id, present.id, work.id]);
        let store = format_3(&[&sci_fi], &[&gifts, &present, &work], &[&dune]);

        let notebook = Notebook::open(store).unwrap();

        assert_eq!(entry(&notebook, keys::FORMAT), Some(vec![5]));
        let untitled = format!("untitled-{}", short_id(present.id));
        for (old, name) in [(&gifts, "gift-ideas"), (&present, untitled.as_str())] {
            let found = notebook.find_tag(name).unwrap().unwrap();
            assert_eq!((found.id, found.name.as_str()), (old.id, name));
            assert_eq!(archived(&notebook, keys::tag(old.id)), Some(bytes(old)));
            assert_eq!(notebook.notes_tagged(old.id).unwrap(), vec![dune.clone()]);
        }
        assert_eq!(entry(&notebook, &format_3_tag_name(&present.name)), None);
        let kind = notebook.find_kind("sci-fi").unwrap().unwrap();
        assert_eq!((kind.id, kind.name.as_str()), (sci_fi.id, "sci-fi"));
        assert_eq!(
            archived(&notebook, keys::kind(sci_fi.id)),
            Some(bytes(&sci_fi))
        );
        assert_eq!(
            notebook.notes_of_kind(sci_fi.id).unwrap(),
            vec![dune.clone()]
        );
        assert_eq!(archived(&notebook, keys::tag(work.id)), None);
        assert_eq!(archived(&notebook, keys::note(dune.id)), None);
    }

    #[test]
    fn a_new_name_that_is_taken_merges_into_the_oldest() {
        let present = tag(1, "\u{1F381}");
        let taken = tag(2, &format!("untitled-{}", short_id(present.id)));
        let candles = note(3, "Loves lavender candles", None, &[taken.id]);
        let store = format_3(&[], &[&present, &taken], &[&candles]);

        let notebook = Notebook::open(store).unwrap();

        let kept = Tag {
            id: present.id,
            name: taken.name.clone(),
        };
        let moved_candles = Note {
            tags: BTreeSet::from([present.id]),
            ..candles.clone()
        };
        assert_eq!(notebook.tags().unwrap(), vec![kept]);
        assert_eq!(
            notebook.notes_tagged(present.id).unwrap(),
            vec![moved_candles]
        );
        assert!(notebook.notes_tagged(taken.id).unwrap().is_empty());
        assert_eq!(
            archived(&notebook, keys::tag(taken.id)),
            Some(bytes(&taken))
        );
        assert_eq!(
            archived(&notebook, keys::note(candles.id)),
            Some(bytes(&candles))
        );
    }
}
