use super::super::Notebook;
use super::super::history::stage_change;
use super::FORMAT;
use crate::record::{SavedChange, SavedRecord, decode_record, encode_value};
use crate::store::{Batch, Store};
use crate::{Id, Kind, Note, Result, Tag, What, keys};

impl<S: Store> Notebook<S> {
    // From 5 every change is recorded. What is already there starts the
    // history as it is; nothing is rewritten, so nothing needs archiving.
    pub(super) fn upgrade_format_4(&mut self) -> Result<()> {
        let notes = self.old_entries(keys::NOTES, decode_record::<Note>)?;
        let tags = self.old_entries(keys::TAGS, decode_record::<Tag>)?;
        let kinds = self.old_entries(keys::KINDS, decode_record::<Kind>)?;

        let mut records: Vec<(Id, SavedRecord)> = notes
            .into_iter()
            .map(|(note, bytes)| (note.id, SavedRecord::Note(bytes)))
            .chain(
                tags.into_iter()
                    .map(|(tag, bytes)| (tag.id, SavedRecord::Tag(bytes))),
            )
            .chain(
                kinds
                    .into_iter()
                    .map(|(kind, bytes)| (kind.id, SavedRecord::Kind(bytes))),
            )
            .collect();
        records.sort_by_key(|&(id, _)| id);

        let mut batch = Batch::default();
        let device = self.new_id()?;
        let last = records.len() as u64;
        for (number, (_, record)) in (1..).zip(records) {
            let change = SavedChange {
                number,
                id: self.new_id()?,
                device,
                what: What::Start,
                record,
            };
            stage_change(&mut batch, &change)?;
        }
        batch.put(keys::DEVICE.to_vec(), encode_value(&device)?);
        batch.put(keys::LAST_CHANGE.to_vec(), encode_value(&last)?);
        batch.put(keys::FORMAT.to_vec(), vec![FORMAT]);
        self.store.write(batch)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::notebook::kinds::stage_kind_record;
    use crate::notebook::notes::stage_note;
    use crate::notebook::tags::stage_tag_record;
    use crate::record::{decode_value, encode_record};
    use crate::store::{Change, DiskStore};

    fn id(n: u64) -> Id {
        Id::from_parts(n, n.into())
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

    #[test]
    fn a_format_4_notebook_starts_its_history_and_keeps_every_byte() {
        let kind = Kind {
            id: id(1),
            name: "person".into(),
        };
        let sam = note(2, "Sam", Some(kind.id), &[]);
        let tag = Tag {
            id: id(3),
            name: "gifts".into(),
        };
        let candles = note(4, "Candles", None, &[tag.id]);

        let mut batch = Batch::default();
        stage_kind_record(&mut batch, &kind).unwrap();
        stage_note(&mut batch, None, &sam).unwrap();
        stage_tag_record(&mut batch, &tag).unwrap();
        stage_note(&mut batch, None, &candles).unwrap();
        let old: Vec<(Vec<u8>, Vec<u8>)> = batch
            .staged()
            .iter()
            .filter_map(|change| match change {
                Change::Put { key, value } => Some((key.clone(), value.clone())),
                Change::Delete { .. } => None,
            })
            .collect();
        batch.put(keys::FORMAT.to_vec(), vec![4]);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.redb");
        let mut store = DiskStore::open(&path).unwrap();
        store.write(batch).unwrap();

        let notebook = Notebook::open(store).unwrap();

        for (key, value) in &old {
            assert_eq!(notebook.store().get(key).unwrap().as_ref(), Some(value));
        }
        assert_eq!(notebook.store().get(keys::FORMAT).unwrap(), Some(vec![5]));
        let last = notebook.store().get(keys::LAST_CHANGE).unwrap().unwrap();
        assert_eq!(decode_value::<u64>(&last).unwrap(), 4);
        let expected = [
            SavedRecord::Kind(encode_record(&kind).unwrap()),
            SavedRecord::Note(encode_record(&sam).unwrap()),
            SavedRecord::Tag(encode_record(&tag).unwrap()),
            SavedRecord::Note(encode_record(&candles).unwrap()),
        ];
        let device = notebook.device().unwrap();
        for (number, record) in (1..).zip(expected) {
            let bytes = notebook.store().get(&keys::change(number)).unwrap();
            let change: SavedChange = decode_record(&bytes.unwrap()).unwrap();
            assert_eq!(
                (change.number, change.device, change.what),
                (number, device, What::Start)
            );
            assert!(change.record == record);
        }
        assert_eq!(notebook.history_of(candles.id).unwrap().len(), 1);
        assert_eq!(
            notebook.past_notes(&crate::short_id(sam.id)).unwrap(),
            [sam.id]
        );
        let changes = notebook.changes_since(0).unwrap();
        drop(notebook);

        let again = Notebook::open(DiskStore::open(&path).unwrap()).unwrap();

        assert_eq!(again.changes_since(0).unwrap(), changes);
        assert_eq!(again.device().unwrap(), device);
    }
}
