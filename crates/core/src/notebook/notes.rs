use std::collections::BTreeSet;

use super::Notebook;
use crate::names::{clean, words};
use crate::record::{encode_record, encode_value};
use crate::store::{Batch, Store};
use crate::{Error, Id, NewNote, Note, Result, keys};

impl<S: Store> Notebook<S> {
    pub fn add_note(&mut self, new: NewNote) -> Result<Note> {
        let id = self.new_id()?;
        self.write_note(None, id, new)
    }

    pub fn edit_note(&mut self, id: Id, new: NewNote) -> Result<Note> {
        let before = self.note(id)?.ok_or(Error::UnknownNote(id))?;
        self.write_note(Some(&before), id, new)
    }

    pub fn delete_note(&mut self, id: Id) -> Result<Note> {
        let note = self.note(id)?.ok_or(Error::UnknownNote(id))?;
        let mut batch = Batch::default();
        unstage_note(&mut batch, &note);
        self.store.write(batch)?;
        Ok(note)
    }

    fn write_note(&mut self, before: Option<&Note>, id: Id, new: NewNote) -> Result<Note> {
        let title = new.title.as_deref().and_then(clean);
        let body = new.body.trim().to_string();
        if title.is_none() && body.is_empty() {
            return Err(Error::EmptyNote);
        }
        for &person in &new.people {
            self.person(person)?.ok_or(Error::UnknownPerson(person))?;
        }

        let mut batch = Batch::default();
        let note = Note {
            id,
            title,
            body,
            people: new.people.into_iter().collect(),
            tags: self.stage_tags(&mut batch, &new.tags)?,
        };
        stage_note(&mut batch, before, &note)?;
        self.store.write(batch)?;
        Ok(note)
    }

    pub fn note(&self, id: Id) -> Result<Option<Note>> {
        self.load(&keys::note(id))
    }

    pub fn find_notes(&self, short: &str) -> Result<Vec<Note>> {
        let mut found = Vec::new();
        for id in self.ids_by_short(short)? {
            found.extend(self.note(id)?);
        }
        Ok(found)
    }

    pub fn notes_about(&self, person: Id) -> Result<Vec<Note>> {
        newest_first(self.load_listed(&keys::notes_about(person), keys::note))
    }

    pub fn notes_tagged(&self, tag: Id) -> Result<Vec<Note>> {
        newest_first(self.load_listed(&keys::notes_tagged(tag), keys::note))
    }

    pub(super) fn all_notes(&self) -> Result<Vec<Note>> {
        newest_first(self.load_all(keys::NOTES))
    }
}

pub(super) fn stage_note(batch: &mut Batch, before: Option<&Note>, after: &Note) -> Result<()> {
    if let Some(before) = before {
        unstage_note(batch, before);
    }
    batch.put(keys::note(after.id), encode_record(after)?);
    for key in index_keys(after) {
        batch.put(key, encode_value(&after.id)?);
    }
    for word in note_words(after) {
        batch.put(keys::word(&word), encode_value(&word)?);
    }
    Ok(())
}

fn unstage_note(batch: &mut Batch, note: &Note) {
    batch.delete(keys::note(note.id));
    for key in index_keys(note) {
        batch.delete(key);
    }
}

fn index_keys(note: &Note) -> Vec<Vec<u8>> {
    let people = note.people.iter().map(|&p| keys::person_note(p, note.id));
    let tags = note.tags.iter().map(|&t| keys::tag_note(t, note.id));
    let words = note_words(note)
        .into_iter()
        .map(|w| keys::word_note(&w, note.id));
    people
        .chain(tags)
        .chain(words)
        .chain([keys::short(note.id)])
        .collect()
}

fn note_words(note: &Note) -> BTreeSet<String> {
    let title = note.title.as_deref().unwrap_or("");
    words(title).into_iter().chain(words(&note.body)).collect()
}

fn newest_first(notes: Result<Vec<Note>>) -> Result<Vec<Note>> {
    let mut notes = notes?;
    notes.reverse();
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use crate::notebook::empty;
    use crate::{Error, NewNote, short_id};

    fn small(body: &str) -> NewNote {
        NewNote {
            body: body.into(),
            ..NewNote::default()
        }
    }

    #[test]
    fn a_small_note_needs_only_text() {
        let mut notebook = empty();
        let note = notebook
            .add_note(small(" Loves lavender candles "))
            .unwrap();

        assert_eq!(note.body, "Loves lavender candles");
        assert_eq!(note.title, None);
        assert_eq!(notebook.note(note.id).unwrap(), Some(note));
    }

    #[test]
    fn a_proper_note_has_a_title() {
        let mut notebook = empty();
        let note = notebook
            .add_note(NewNote {
                title: Some("Trip to the coast".into()),
                body: "We left at six.\nIt rained.".into(),
                ..NewNote::default()
            })
            .unwrap();

        assert_eq!(note.title.as_deref(), Some("Trip to the coast"));
        assert_eq!(note.body, "We left at six.\nIt rained.");
    }

    #[test]
    fn refuses_an_empty_note() {
        assert!(matches!(
            empty().add_note(small("  ")),
            Err(Error::EmptyNote)
        ));
    }

    #[test]
    fn finds_notes_by_person_newest_first() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let alex = notebook.add_person("Alex").unwrap();
        let about = |body: &str, person| NewNote {
            people: vec![person],
            ..small(body)
        };

        let first = notebook.add_note(about("first", sam.id)).unwrap();
        notebook.add_note(about("not Sam", alex.id)).unwrap();
        let second = notebook.add_note(about("second", sam.id)).unwrap();

        assert_eq!(notebook.notes_about(sam.id).unwrap(), vec![second, first]);
    }

    #[test]
    fn finds_notes_by_tag() {
        let mut notebook = empty();
        let tagged = notebook
            .add_note(NewNote {
                tags: vec!["gift ideas".into()],
                ..small("Loves lavender candles")
            })
            .unwrap();
        notebook.add_note(small("untagged")).unwrap();

        let gift = notebook.find_tag("gift ideas").unwrap().unwrap();
        assert_eq!(notebook.notes_tagged(gift.id).unwrap(), vec![tagged]);
    }

    #[test]
    fn a_new_tag_is_made_once() {
        let mut notebook = empty();
        let note = notebook
            .add_note(NewNote {
                tags: vec!["Gift ideas".into(), "gift  ideas".into()],
                ..small("Loves lavender candles")
            })
            .unwrap();

        let tags = notebook.tags().unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].name, "Gift ideas");
        assert_eq!(note.tags.into_iter().collect::<Vec<_>>(), vec![tags[0].id]);
    }

    #[test]
    fn refuses_someone_who_isnt_there() {
        let mut notebook = empty();
        let stranger = crate::Id::new();
        let result = notebook.add_note(NewNote {
            people: vec![stranger],
            ..small("hello")
        });

        assert!(matches!(result, Err(Error::UnknownPerson(id)) if id == stranger));
    }

    #[test]
    fn finds_a_note_by_its_short_id() {
        let mut notebook = empty();
        let note = notebook.add_note(small("Loves lavender candles")).unwrap();
        let short = short_id(note.id);

        assert_eq!(notebook.find_notes(&short).unwrap(), vec![note.clone()]);
        assert_eq!(notebook.find_notes(&short[..4]).unwrap(), vec![note]);
        assert!(notebook.find_notes(&short[..3]).unwrap().is_empty());
    }

    #[test]
    fn an_edit_moves_the_note_between_people_and_tags() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let alex = notebook.add_person("Alex").unwrap();
        let note = notebook
            .add_note(NewNote {
                people: vec![sam.id],
                tags: vec!["gifts".into()],
                ..small("Loves lavender candles")
            })
            .unwrap();

        let edited = notebook
            .edit_note(
                note.id,
                NewNote {
                    people: vec![alex.id],
                    tags: vec!["food".into()],
                    ..small("Loves lemon cake")
                },
            )
            .unwrap();

        assert_eq!(edited.id, note.id);
        assert!(notebook.notes_about(sam.id).unwrap().is_empty());
        assert_eq!(notebook.notes_about(alex.id).unwrap(), vec![edited.clone()]);
        let gifts = notebook.find_tag("gifts").unwrap().unwrap();
        assert!(notebook.notes_tagged(gifts.id).unwrap().is_empty());
        assert!(notebook.search("lavender").unwrap().is_empty());
        assert_eq!(notebook.search("lemon").unwrap(), vec![edited]);
    }

    #[test]
    fn a_deleted_note_is_gone_everywhere() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let note = notebook
            .add_note(NewNote {
                people: vec![sam.id],
                tags: vec!["gifts".into()],
                ..small("Loves lavender candles")
            })
            .unwrap();

        notebook.delete_note(note.id).unwrap();

        assert_eq!(notebook.note(note.id).unwrap(), None);
        assert!(notebook.notes_about(sam.id).unwrap().is_empty());
        assert!(notebook.search("lavender").unwrap().is_empty());
        assert!(notebook.find_notes(&short_id(note.id)).unwrap().is_empty());
    }
}
