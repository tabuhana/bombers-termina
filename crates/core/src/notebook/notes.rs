use super::{Notebook, encode};
use crate::names::clean;
use crate::store::{Batch, Store};
use crate::{Error, Id, NewNote, Note, Result, keys};

impl<S: Store> Notebook<S> {
    pub fn add_note(&mut self, new: NewNote) -> Result<Note> {
        let title = new.title.as_deref().and_then(clean);
        let body = new.body.trim().to_string();
        if title.is_none() && body.is_empty() {
            return Err(Error::EmptyNote);
        }
        for &person in &new.people {
            self.person(person)?.ok_or(Error::UnknownPerson(person))?;
        }

        let mut batch = Batch::default();
        let tags = self.stage_tags(&mut batch, &new.tags)?;
        let note = Note {
            id: self.new_id()?,
            title,
            body,
            people: new.people.into_iter().collect(),
            tags,
        };
        stage_note(&mut batch, None, &note)?;
        self.store.write(batch)?;
        Ok(note)
    }

    pub fn note(&self, id: Id) -> Result<Option<Note>> {
        self.load(&keys::note(id))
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
        for key in index_keys(before) {
            batch.delete(key);
        }
    }
    batch.put(keys::note(after.id), encode(after)?);
    for key in index_keys(after) {
        batch.put(key, encode(&after.id)?);
    }
    Ok(())
}

fn index_keys(note: &Note) -> Vec<Vec<u8>> {
    let people = note.people.iter().map(|&p| keys::person_note(p, note.id));
    let tags = note.tags.iter().map(|&t| keys::tag_note(t, note.id));
    people.chain(tags).collect()
}

fn newest_first(notes: Result<Vec<Note>>) -> Result<Vec<Note>> {
    let mut notes = notes?;
    notes.reverse();
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use crate::notebook::empty;
    use crate::{Error, NewNote};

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
}
