use std::collections::BTreeSet;

use super::Notebook;
use crate::names::{clean, handle, words};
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

    pub fn rename_note(&mut self, id: Id, name: &str) -> Result<Note> {
        let before = self.note(id)?.ok_or(Error::UnknownNote(id))?;
        let name = clean(name).ok_or(Error::EmptyName)?;
        let mut after = before.clone();
        if after.title.is_some() {
            after.title = Some(name);
        } else {
            // A saved body is trimmed, so its first line is the name.
            let first = before.body.lines().next().unwrap_or_default();
            after.body = format!("{name}{}", &before.body[first.len()..]);
        }
        let mut batch = Batch::default();
        stage_note(&mut batch, Some(&before), &after)?;
        self.commit(batch)?;
        Ok(after)
    }

    pub fn delete_note(&mut self, id: Id) -> Result<Note> {
        let note = self.note(id)?.ok_or(Error::UnknownNote(id))?;
        let mut batch = Batch::default();
        for before in self.notes_on(id)? {
            let mut after = before.clone();
            after.pages.remove(&id);
            stage_note(&mut batch, Some(&before), &after)?;
        }
        unstage_note(&mut batch, &note);
        self.commit(batch)?;
        Ok(note)
    }

    fn write_note(&mut self, before: Option<&Note>, id: Id, new: NewNote) -> Result<Note> {
        let title = new.title.as_deref().and_then(clean);
        let body = new.body.trim().to_string();
        if title.is_none() && body.is_empty() {
            return Err(Error::EmptyNote);
        }
        if let Some(kind) = new.kind {
            self.kind(kind)?.ok_or(Error::UnknownKind(kind))?;
        }
        for &page in &new.pages {
            if page == id {
                return Err(Error::OwnPage);
            }
            self.note(page)?.ok_or(Error::UnknownNote(page))?;
        }

        let mut batch = Batch::default();
        let note = Note {
            id,
            title,
            body,
            kind: new.kind,
            pages: new.pages.into_iter().collect(),
            tags: self.stage_tags(&mut batch, &new.tags)?,
        };
        stage_note(&mut batch, before, &note)?;
        self.commit(batch)?;
        Ok(note)
    }

    pub fn note(&self, id: Id) -> Result<Option<Note>> {
        self.load(&keys::note(id))
    }

    pub fn notes_named(&self, name: &str) -> Result<Vec<Note>> {
        if handle(name).is_empty() {
            return Ok(Vec::new());
        }
        self.load_listed(&keys::notes_named(name), keys::note)
    }

    /// The name and id of every note with a kind or a title: the ones offered
    /// by name. The rest are mostly loose lines of text.
    pub fn names(&self) -> Result<Vec<(String, Id)>> {
        let notes: Vec<Note> = self.load_listed(keys::NOTES_BY_NAME, keys::note)?;
        Ok(notes
            .into_iter()
            .filter(|note| note.kind.is_some() || note.title.is_some())
            .map(|note| (clean(note.name()).unwrap_or_default(), note.id))
            .collect())
    }

    pub fn find_notes(&self, name_or_short_id: &str) -> Result<Vec<Note>> {
        let named = self.notes_named(name_or_short_id)?;
        if !named.is_empty() {
            return Ok(named);
        }
        let mut found = Vec::new();
        for id in self.ids_by_short(name_or_short_id, keys::shorts_starting)? {
            found.extend(self.note(id)?);
        }
        Ok(found)
    }

    pub fn notes_on(&self, page: Id) -> Result<Vec<Note>> {
        newest_first(self.load_listed(&keys::notes_on(page), keys::note))
    }

    pub fn notes_tagged(&self, tag: Id) -> Result<Vec<Note>> {
        newest_first(self.load_listed(&keys::notes_tagged(tag), keys::note))
    }

    /// Every note, newest first.
    pub fn notes(&self) -> Result<Vec<Note>> {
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
    let kind = note.kind.map(|k| keys::kind_note(k, note.id));
    let pages = note.pages.iter().map(|&p| keys::page_note(p, note.id));
    let tags = note.tags.iter().map(|&t| keys::tag_note(t, note.id));
    let words = note_words(note)
        .into_iter()
        .map(|w| keys::word_note(&w, note.id));
    kind.into_iter()
        .chain(pages)
        .chain(tags)
        .chain(words)
        .chain([keys::name(note.name(), note.id), keys::short(note.id)])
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
    fn a_note_is_named_by_its_title_else_its_first_line() {
        let mut notebook = empty();
        let untitled = notebook
            .add_note(small("\n\n  Sam Willson  \nBorn in May"))
            .unwrap();
        let titled = notebook
            .add_note(NewNote {
                title: Some("Trip".into()),
                ..small("We left at six.")
            })
            .unwrap();

        assert_eq!(untitled.name(), "Sam Willson");
        assert_eq!(titled.name(), "Trip");
        for typed in ["sam  willson", "sam-willson", "Sam Willson"] {
            assert_eq!(notebook.notes_named(typed).unwrap(), vec![untitled.clone()]);
        }
        assert_eq!(notebook.notes_named("TRIP").unwrap(), vec![titled]);
        assert!(notebook.notes_named("We left at six.").unwrap().is_empty());
    }

    #[test]
    fn lists_the_names_of_notes_with_a_kind_or_a_title() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap();
        let zoe = notebook
            .add_note(NewNote {
                title: Some("Zoe".into()),
                ..small("")
            })
            .unwrap();
        let sam = notebook
            .add_note(NewNote {
                kind: Some(person.id),
                ..small("Sam   Willson\nBorn in May")
            })
            .unwrap();
        notebook.add_note(small("Loose thought")).unwrap();

        assert_eq!(
            notebook.names().unwrap(),
            [
                ("Sam Willson".to_string(), sam.id),
                ("Zoe".to_string(), zoe.id)
            ]
        );
    }

    #[test]
    fn a_name_with_no_handle_is_only_found_by_id() {
        let mut notebook = empty();
        let note = notebook.add_note(small("!!!")).unwrap();

        assert!(notebook.find_notes("!!!").unwrap().is_empty());
        assert!(notebook.find_notes("???").unwrap().is_empty());
        assert_eq!(notebook.find_notes(&short_id(note.id)).unwrap(), vec![note]);
    }

    #[test]
    fn a_name_is_not_a_prefix_match() {
        let mut notebook = empty();
        notebook.add_note(small("Samantha")).unwrap();
        notebook.add_note(small("Sam/Alex")).unwrap();

        assert!(notebook.notes_named("Sam").unwrap().is_empty());
    }

    #[test]
    fn renaming_a_titled_note_changes_its_title() {
        let mut notebook = empty();
        let note = notebook
            .add_note(NewNote {
                title: Some("Trip".into()),
                ..small("We left at six.")
            })
            .unwrap();

        let renamed = notebook.rename_note(note.id, " The  coast ").unwrap();

        assert_eq!(renamed.title.as_deref(), Some("The coast"));
        assert_eq!(renamed.body, "We left at six.");
        assert!(notebook.notes_named("Trip").unwrap().is_empty());
        assert_eq!(notebook.notes_named("the coast").unwrap(), vec![renamed]);
    }

    #[test]
    fn renaming_an_untitled_note_changes_its_first_line() {
        let mut notebook = empty();
        let note = notebook.add_note(small("Sam\nBorn in May")).unwrap();

        let renamed = notebook.rename_note(note.id, "Samantha").unwrap();

        assert_eq!(renamed.title, None);
        assert_eq!(renamed.body, "Samantha\nBorn in May");
        assert!(notebook.notes_named("Sam").unwrap().is_empty());
        assert_eq!(notebook.search("samantha").unwrap(), vec![renamed]);
        assert!(matches!(
            notebook.rename_note(note.id, "  "),
            Err(Error::EmptyName)
        ));
    }

    #[test]
    fn refuses_an_empty_note() {
        assert!(matches!(
            empty().add_note(small("  ")),
            Err(Error::EmptyNote)
        ));
    }

    #[test]
    fn finds_notes_on_a_page_newest_first() {
        let mut notebook = empty();
        let sam = notebook.add_note(small("Sam")).unwrap();
        let alex = notebook.add_note(small("Alex")).unwrap();
        let on = |body: &str, page| NewNote {
            pages: vec![page],
            ..small(body)
        };

        let first = notebook.add_note(on("first", sam.id)).unwrap();
        notebook.add_note(on("not Sam", alex.id)).unwrap();
        let second = notebook.add_note(on("second", sam.id)).unwrap();

        assert_eq!(notebook.notes_on(sam.id).unwrap(), vec![second, first]);
    }

    #[test]
    fn lists_every_note_newest_first() {
        let mut notebook = empty();
        assert!(notebook.notes().unwrap().is_empty());

        let person = notebook.find_kind("person").unwrap().unwrap();
        let sam = notebook
            .add_note(NewNote {
                kind: Some(person.id),
                ..small("Sam")
            })
            .unwrap();
        let loose = notebook.add_note(small("Loose thought")).unwrap();

        assert_eq!(notebook.notes().unwrap(), vec![loose, sam]);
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
        assert_eq!(tags[0].name, "gift-ideas");
        assert_eq!(note.tags.into_iter().collect::<Vec<_>>(), vec![tags[0].id]);
    }

    #[test]
    fn refuses_a_page_that_isnt_there() {
        let mut notebook = empty();
        let stranger = crate::Id::new();
        let result = notebook.add_note(NewNote {
            pages: vec![stranger],
            ..small("hello")
        });

        assert!(matches!(result, Err(Error::UnknownNote(id)) if id == stranger));
    }

    #[test]
    fn refuses_a_kind_that_isnt_there() {
        let mut notebook = empty();
        let stranger = crate::Id::new();
        let result = notebook.add_note(NewNote {
            kind: Some(stranger),
            ..small("hello")
        });

        assert!(matches!(result, Err(Error::UnknownKind(id)) if id == stranger));
    }

    #[test]
    fn refuses_a_note_on_its_own_page() {
        let mut notebook = empty();
        let note = notebook.add_note(small("Sam")).unwrap();
        let result = notebook.edit_note(
            note.id,
            NewNote {
                pages: vec![note.id],
                ..small("Sam")
            },
        );

        assert!(matches!(result, Err(Error::OwnPage)));
        assert_eq!(notebook.note(note.id).unwrap(), Some(note));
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
    fn two_notes_with_one_name_are_told_apart_by_id() {
        let mut notebook = empty();
        let first = notebook.add_note(small("Sam")).unwrap();
        let second = notebook.add_note(small("Sam")).unwrap();

        assert_eq!(notebook.find_notes("sam").unwrap().len(), 2);
        assert_eq!(
            notebook.find_notes(&short_id(second.id)).unwrap(),
            vec![second]
        );
        assert_eq!(
            notebook.find_notes(&short_id(first.id)).unwrap(),
            vec![first]
        );
    }

    #[test]
    fn an_edit_moves_the_note_between_pages_kinds_and_tags() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap();
        let idea = notebook.add_kind("idea").unwrap();
        let sam = notebook.add_note(small("Sam")).unwrap();
        let alex = notebook.add_note(small("Alex")).unwrap();
        let note = notebook
            .add_note(NewNote {
                kind: Some(person.id),
                pages: vec![sam.id],
                tags: vec!["gifts".into()],
                ..small("Loves lavender candles")
            })
            .unwrap();

        let edited = notebook
            .edit_note(
                note.id,
                NewNote {
                    kind: Some(idea.id),
                    pages: vec![alex.id],
                    tags: vec!["food".into()],
                    ..small("Loves lemon cake")
                },
            )
            .unwrap();

        assert_eq!(edited.id, note.id);
        assert!(notebook.notes_of_kind(person.id).unwrap().is_empty());
        assert_eq!(
            notebook.notes_of_kind(idea.id).unwrap(),
            vec![edited.clone()]
        );
        assert!(notebook.notes_on(sam.id).unwrap().is_empty());
        assert_eq!(notebook.notes_on(alex.id).unwrap(), vec![edited.clone()]);
        let gifts = notebook.find_tag("gifts").unwrap().unwrap();
        assert!(notebook.notes_tagged(gifts.id).unwrap().is_empty());
        assert!(
            notebook
                .notes_named("Loves lavender candles")
                .unwrap()
                .is_empty()
        );
        assert!(notebook.search("lavender").unwrap().is_empty());
        assert_eq!(notebook.search("lemon").unwrap(), vec![edited]);
    }

    #[test]
    fn a_deleted_note_is_gone_everywhere() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap();
        let sam = notebook.add_note(small("Sam")).unwrap();
        let note = notebook
            .add_note(NewNote {
                kind: Some(person.id),
                pages: vec![sam.id],
                tags: vec!["gifts".into()],
                ..small("Loves lavender candles")
            })
            .unwrap();

        notebook.delete_note(note.id).unwrap();

        assert_eq!(notebook.note(note.id).unwrap(), None);
        assert!(notebook.notes_of_kind(person.id).unwrap().is_empty());
        assert!(notebook.notes_on(sam.id).unwrap().is_empty());
        assert!(notebook.search("lavender").unwrap().is_empty());
        assert!(notebook.find_notes(&short_id(note.id)).unwrap().is_empty());
        assert!(
            notebook
                .notes_named("Loves lavender candles")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn deleting_a_page_keeps_its_notes() {
        let mut notebook = empty();
        let sam = notebook.add_note(small("Sam")).unwrap();
        let note = notebook
            .add_note(NewNote {
                pages: vec![sam.id],
                ..small("Moved in April")
            })
            .unwrap();

        notebook.delete_note(sam.id).unwrap();

        assert_eq!(notebook.note(sam.id).unwrap(), None);
        assert!(notebook.notes_on(sam.id).unwrap().is_empty());
        let kept = notebook.note(note.id).unwrap().unwrap();
        assert!(kept.pages.is_empty());
        assert_eq!(kept.body, "Moved in April");
    }
}
