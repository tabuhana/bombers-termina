use super::Notebook;
use crate::record::{
    SavedChange, SavedRecord, decode_record, decode_value, encode_record, encode_value,
};
use crate::store::{self, Batch, Store};
use crate::{Change, Error, Id, Result, Version, What, keys};

type Wrap = fn(Vec<u8>) -> SavedRecord;

// The last thing a batch does to one record; no bytes means it is deleted.
struct Staged {
    key: Vec<u8>,
    wrap: Wrap,
    after: Option<Vec<u8>>,
}

impl<S: Store> Notebook<S> {
    /// Which notebook this is: every change made in it carries this.
    pub fn device(&self) -> Result<Id> {
        let bytes = self.store.get(keys::DEVICE)?.ok_or(Error::BrokenIndex)?;
        decode_value(&bytes)
    }

    /// Every change after the one with this number, in order.
    pub fn changes_since(&self, number: u64) -> Result<Vec<Change>> {
        (number.saturating_add(1)..=self.last_change()?)
            .map(|number| self.change(number))
            .collect()
    }

    /// Every change to one note, tag or kind, oldest first, deleted or not.
    pub fn history_of(&self, id: Id) -> Result<Vec<Change>> {
        self.store
            .scan(keys::changes_of(id).as_bytes())?
            .iter()
            .map(|bytes| self.change(decode_value(bytes)?))
            .collect()
    }

    /// The newest changes, newest first.
    pub fn recent_changes(&self, count: usize) -> Result<Vec<Change>> {
        (1..=self.last_change()?)
            .rev()
            .take(count)
            .map(|number| self.change(number))
            .collect()
    }

    /// The id of every note there has been with this short id, deleted or not.
    pub fn past_notes(&self, short: &str) -> Result<Vec<Id>> {
        self.ids_by_short(short, keys::change_shorts_starting)
    }

    // The one way a notebook is written, so no change goes unrecorded.
    pub(super) fn commit(&mut self, mut batch: Batch) -> Result<()> {
        let device = self.device()?;
        let last = self.last_change()?;
        self.log(&mut batch, device, last)?;
        self.store.write(batch)
    }

    // Adds to the batch an entry for each record it really changes.
    pub(super) fn log(&mut self, batch: &mut Batch, device: Id, mut last: u64) -> Result<()> {
        for Staged { key, wrap, after } in staged_records(batch) {
            let (what, bytes) = match (self.store.get(&key)?, after) {
                (None, Some(new)) => (What::Made, new),
                (Some(old), Some(new)) if old != new => (What::Changed, new),
                (Some(old), None) => (What::Deleted, old),
                _ => continue,
            };
            last += 1;
            let change = SavedChange {
                number: last,
                id: self.new_id()?,
                device,
                what,
                record: wrap(bytes),
            };
            stage_change(batch, &change)?;
        }
        batch.put(keys::LAST_CHANGE.to_vec(), encode_value(&last)?);
        Ok(())
    }

    fn last_change(&self) -> Result<u64> {
        let bytes = self
            .store
            .get(keys::LAST_CHANGE)?
            .ok_or(Error::BrokenIndex)?;
        decode_value(&bytes)
    }

    fn change(&self, number: u64) -> Result<Change> {
        let saved: SavedChange = self
            .load(&keys::change(number))?
            .ok_or(Error::BrokenIndex)?;
        Ok(Change {
            number: saved.number,
            id: saved.id,
            device: saved.device,
            what: saved.what,
            version: version(&saved.record)?,
        })
    }
}

pub(super) fn stage_change(batch: &mut Batch, change: &SavedChange) -> Result<()> {
    let version = version(&change.record)?;
    let of = version.id();
    batch.put(keys::change(change.number), encode_record(change)?);
    batch.put(
        keys::change_of(of, change.number),
        encode_value(&change.number)?,
    );
    // A deleted note leaves `short/`, so the history keeps its own.
    if matches!(version, Version::Note(_)) && matches!(change.what, What::Start | What::Made) {
        batch.put(keys::change_short(of), encode_value(&of)?);
    }
    Ok(())
}

fn version(record: &SavedRecord) -> Result<Version> {
    Ok(match record {
        SavedRecord::Note(bytes) => Version::Note(decode_record(bytes)?),
        SavedRecord::Tag(bytes) => Version::Tag(decode_record(bytes)?),
        SavedRecord::Kind(bytes) => Version::Kind(decode_record(bytes)?),
    })
}

// In the order the batch first touches each record.
fn staged_records(batch: &Batch) -> Vec<Staged> {
    let mut records: Vec<Staged> = Vec::new();
    for change in batch.staged() {
        let (key, after) = match change {
            store::Change::Put { key, value } => (key, Some(value)),
            store::Change::Delete { key } => (key, None),
        };
        let Some(wrap) = record_wrap(key) else {
            continue;
        };
        let after = after.cloned();
        match records.iter_mut().find(|record| record.key == *key) {
            Some(record) => record.after = after,
            None => records.push(Staged {
                key: key.clone(),
                wrap,
                after,
            }),
        }
    }
    records
}

// None for the keys that only index or archive records.
fn record_wrap(key: &[u8]) -> Option<Wrap> {
    let records: [(&str, Wrap); 3] = [
        (keys::NOTES, SavedRecord::Note),
        (keys::TAGS, SavedRecord::Tag),
        (keys::KINDS, SavedRecord::Kind),
    ];
    records
        .into_iter()
        .find(|(prefix, _)| key.starts_with(prefix.as_bytes()))
        .map(|(_, wrap)| wrap)
}

#[cfg(test)]
mod tests {
    use crate::notebook::{Notebook, empty};
    use crate::store::MemoryStore;
    use crate::{Change, NewNote, Note, Version, What, short_id};

    fn small(body: &str) -> NewNote {
        NewNote {
            body: body.into(),
            ..NewNote::default()
        }
    }

    fn label(change: &Change) -> (What, String) {
        let name = match &change.version {
            Version::Note(note) => note.name().to_string(),
            Version::Tag(tag) => format!("tag {}", tag.name),
            Version::Kind(kind) => format!("kind {}", kind.name),
        };
        (change.what, name)
    }

    fn last(notebook: &Notebook<MemoryStore>) -> u64 {
        notebook.changes_since(0).unwrap().len() as u64
    }

    fn since(notebook: &Notebook<MemoryStore>, number: u64) -> Vec<(What, String)> {
        notebook
            .changes_since(number)
            .unwrap()
            .iter()
            .map(label)
            .collect()
    }

    fn said(entries: &[(What, &str)]) -> Vec<(What, String)> {
        entries
            .iter()
            .map(|&(what, name)| (what, name.to_string()))
            .collect()
    }

    fn versions(changes: Vec<Change>) -> Vec<(What, Note)> {
        changes
            .into_iter()
            .map(|change| match change.version {
                Version::Note(note) => (change.what, note),
                other => panic!("not a note: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_fresh_notebook_has_made_the_kind_person() {
        let notebook = empty();

        assert_eq!(since(&notebook, 0), said(&[(What::Made, "kind person")]));
    }

    #[test]
    fn making_editing_and_renaming_a_note_are_logged() {
        let mut notebook = empty();
        let start = last(&notebook);
        let tagged = |body: &str| NewNote {
            tags: vec!["gifts".into()],
            ..small(body)
        };

        let note = notebook.add_note(tagged("Candles")).unwrap();
        assert_eq!(
            since(&notebook, start),
            said(&[(What::Made, "tag gifts"), (What::Made, "Candles")])
        );

        let start = last(&notebook);
        notebook.edit_note(note.id, tagged("Lemon cake")).unwrap();
        assert_eq!(
            since(&notebook, start),
            said(&[(What::Changed, "Lemon cake")])
        );

        let start = last(&notebook);
        notebook.rename_note(note.id, "Bread").unwrap();
        assert_eq!(since(&notebook, start), said(&[(What::Changed, "Bread")]));
    }

    #[test]
    fn what_changes_nothing_logs_nothing() {
        let mut notebook = empty();
        let book = notebook.add_kind("book").unwrap();
        let same = NewNote {
            kind: Some(book.id),
            tags: vec!["gifts".into()],
            ..small("Dune")
        };
        let note = notebook.add_note(same.clone()).unwrap();
        let tag = notebook.find_tag("gifts").unwrap().unwrap();
        let start = last(&notebook);

        notebook.edit_note(note.id, same).unwrap();
        notebook.rename_note(note.id, "Dune").unwrap();
        notebook.add_tag("Gifts").unwrap();
        notebook.rename_tag(tag.id, "gifts").unwrap();
        notebook.rename_kind(book.id, "Book").unwrap();

        assert_eq!(since(&notebook, start), said(&[]));
    }

    #[test]
    fn deleting_a_page_logs_the_notes_that_were_on_it() {
        let mut notebook = empty();
        let sam = notebook.add_note(small("Sam")).unwrap();
        notebook
            .add_note(NewNote {
                pages: vec![sam.id],
                ..small("Moved in April")
            })
            .unwrap();
        let start = last(&notebook);

        notebook.delete_note(sam.id).unwrap();

        assert_eq!(
            since(&notebook, start),
            said(&[(What::Changed, "Moved in April"), (What::Deleted, "Sam")])
        );
    }

    #[test]
    fn renaming_merging_and_deleting_tags_are_logged() {
        let mut notebook = empty();
        notebook
            .add_note(NewNote {
                tags: vec!["gift".into()],
                ..small("Candles")
            })
            .unwrap();
        let tag = notebook.find_tag("gift").unwrap().unwrap();
        let start = last(&notebook);

        notebook.rename_tag(tag.id, "gifts").unwrap();
        assert_eq!(
            since(&notebook, start),
            said(&[(What::Changed, "tag gifts")])
        );

        let start = last(&notebook);
        let ideas = notebook.add_tag("ideas").unwrap();
        assert_eq!(since(&notebook, start), said(&[(What::Made, "tag ideas")]));

        let start = last(&notebook);
        notebook.rename_tag(tag.id, "ideas").unwrap();
        assert_eq!(
            since(&notebook, start),
            said(&[(What::Changed, "Candles"), (What::Deleted, "tag gifts")])
        );

        let start = last(&notebook);
        notebook.delete_tag(ideas.id).unwrap();
        assert_eq!(
            since(&notebook, start),
            said(&[(What::Changed, "Candles"), (What::Deleted, "tag ideas")])
        );
    }

    #[test]
    fn making_renaming_and_deleting_a_kind_are_logged() {
        let mut notebook = empty();
        let start = last(&notebook);

        let book = notebook.add_kind("book").unwrap();
        notebook
            .add_note(NewNote {
                kind: Some(book.id),
                ..small("Dune")
            })
            .unwrap();
        notebook.rename_kind(book.id, "novel").unwrap();
        notebook.delete_kind(book.id).unwrap();

        assert_eq!(
            since(&notebook, start),
            said(&[
                (What::Made, "kind book"),
                (What::Made, "Dune"),
                (What::Changed, "kind novel"),
                (What::Changed, "Dune"),
                (What::Deleted, "kind novel"),
            ])
        );
    }

    #[test]
    fn changes_are_numbered_without_gaps_and_carry_the_device() {
        let mut notebook = empty();
        let note = notebook
            .add_note(NewNote {
                tags: vec!["gifts".into()],
                ..small("Candles")
            })
            .unwrap();
        notebook.delete_note(note.id).unwrap();

        let changes = notebook.changes_since(0).unwrap();

        let numbers: Vec<u64> = changes.iter().map(|change| change.number).collect();
        assert_eq!(numbers, [1, 2, 3, 4]);
        let device = notebook.device().unwrap();
        assert!(changes.iter().all(|change| change.device == device));
        assert!(changes.windows(2).all(|pair| pair[0].id < pair[1].id));
        assert_eq!(notebook.changes_since(2).unwrap(), &changes[2..]);
        assert!(notebook.changes_since(4).unwrap().is_empty());
        assert!(notebook.changes_since(u64::MAX).unwrap().is_empty());
        assert_eq!(
            notebook.recent_changes(2).unwrap(),
            [changes[3].clone(), changes[2].clone()]
        );
        assert_eq!(notebook.recent_changes(20).unwrap().len(), 4);
    }

    #[test]
    fn a_deleted_note_can_still_be_read() {
        let mut notebook = empty();
        let made = notebook.add_note(small("Candles")).unwrap();
        notebook.add_note(small("Bread")).unwrap();
        let edited = notebook.edit_note(made.id, small("Lemon cake")).unwrap();
        notebook.delete_note(made.id).unwrap();

        assert_eq!(
            versions(notebook.history_of(made.id).unwrap()),
            [
                (What::Made, made.clone()),
                (What::Changed, edited.clone()),
                (What::Deleted, edited),
            ]
        );
        let short = short_id(made.id);
        assert!(notebook.find_notes(&short).unwrap().is_empty());
        assert_eq!(notebook.past_notes(&short).unwrap(), [made.id]);
        assert!(notebook.past_notes(&short[..3]).unwrap().is_empty());
    }
}
