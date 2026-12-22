use super::Notebook;
use super::notes::stage_note;
use crate::names::{clean, fold, handle};
use crate::record::{decode_value, encode_record, encode_value};
use crate::store::{Batch, Store};
use crate::{Error, Id, Kind, Note, Result, keys};

// Words the commands read as something else, so no kind may take them.
const RESERVED: [&str; 5] = ["tag", "tags", "kind", "kinds", "word"];

impl<S: Store> Notebook<S> {
    pub fn add_kind(&mut self, name: &str) -> Result<Kind> {
        let name = self.free_kind_name(name, None)?;
        let kind = Kind {
            id: self.new_id()?,
            name,
        };
        let mut batch = Batch::default();
        stage_kind_record(&mut batch, &kind)?;
        self.store.write(batch)?;
        Ok(kind)
    }

    pub fn kind(&self, id: Id) -> Result<Option<Kind>> {
        self.load(&keys::kind(id))
    }

    pub fn find_kind(&self, name: &str) -> Result<Option<Kind>> {
        match self.store.get(&keys::kind_name(name))? {
            Some(bytes) => self.kind(decode_value(&bytes)?),
            None => Ok(None),
        }
    }

    pub fn kinds(&self) -> Result<Vec<Kind>> {
        self.load_listed(keys::KINDS_BY_NAME, keys::kind)
    }

    pub fn rename_kind(&mut self, id: Id, new_name: &str) -> Result<Kind> {
        let mut kind = self.kind(id)?.ok_or(Error::UnknownKind(id))?;
        let new_name = self.free_kind_name(new_name, Some(id))?;

        let mut batch = Batch::default();
        batch.delete(keys::kind_name(&kind.name));
        kind.name = new_name;
        stage_kind_record(&mut batch, &kind)?;
        self.store.write(batch)?;
        Ok(kind)
    }

    pub fn delete_kind(&mut self, id: Id) -> Result<Kind> {
        let kind = self.kind(id)?.ok_or(Error::UnknownKind(id))?;
        let mut batch = Batch::default();
        for before in self.notes_of_kind(id)? {
            let mut after = before.clone();
            after.kind = None;
            stage_note(&mut batch, Some(&before), &after)?;
        }
        batch.delete(keys::kind(kind.id));
        batch.delete(keys::kind_name(&kind.name));
        self.store.write(batch)?;
        Ok(kind)
    }

    pub fn notes_of_kind(&self, kind: Id) -> Result<Vec<Note>> {
        let mut notes: Vec<Note> = self.load_listed(&keys::notes_of_kind(kind), keys::note)?;
        notes.sort_by_key(|note| fold(note.name()));
        Ok(notes)
    }

    fn free_kind_name(&self, name: &str, own: Option<Id>) -> Result<String> {
        let typed = clean(name).ok_or(Error::EmptyName)?;
        let name = handle(&typed);
        if name.is_empty() {
            return Err(Error::NoKindName);
        }
        if RESERVED.contains(&name.as_str()) {
            return Err(Error::ReservedName(typed));
        }
        if let Some(other) = self.find_kind(&name)?
            && Some(other.id) != own
        {
            return Err(Error::KindExists(other.name));
        }
        Ok(name)
    }
}

pub(super) fn stage_kind_record(batch: &mut Batch, kind: &Kind) -> Result<()> {
    batch.put(keys::kind(kind.id), encode_record(kind)?);
    batch.put(keys::kind_name(&kind.name), encode_value(&kind.id)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::notebook::empty;
    use crate::{Error, NewNote};

    fn names(kinds: Vec<crate::Kind>) -> Vec<String> {
        kinds.into_iter().map(|kind| kind.name).collect()
    }

    #[test]
    fn adds_and_finds_a_kind_whatever_the_case() {
        let mut notebook = empty();
        let book = notebook.add_kind("  Book ").unwrap();

        assert_eq!(book.name, "book");
        assert_eq!(notebook.kind(book.id).unwrap(), Some(book.clone()));
        assert_eq!(notebook.find_kind("book").unwrap(), Some(book));
        assert_eq!(notebook.find_kind("boo").unwrap(), None);
    }

    #[test]
    fn one_kind_per_handle() {
        let mut notebook = empty();
        let books = notebook.add_kind("My Books").unwrap();

        assert_eq!(books.name, "my-books");
        assert_eq!(notebook.find_kind("my-books").unwrap(), Some(books));
        assert!(matches!(
            notebook.add_kind("My books"),
            Err(Error::KindExists(name)) if name == "my-books"
        ));
    }

    #[test]
    fn lists_kinds_by_name() {
        let mut notebook = empty();
        notebook.add_kind("Zoo").unwrap();
        notebook.add_kind("book").unwrap();

        assert_eq!(names(notebook.kinds().unwrap()), ["book", "person", "zoo"]);
    }

    #[test]
    fn refuses_an_empty_reserved_or_taken_name() {
        let mut notebook = empty();

        assert!(matches!(notebook.add_kind("  "), Err(Error::EmptyName)));
        assert!(matches!(notebook.add_kind("🎁"), Err(Error::NoKindName)));
        for name in ["tag", "Tags", "KIND", "kinds", " word ", "-Tags!"] {
            assert!(matches!(
                notebook.add_kind(name),
                Err(Error::ReservedName(_))
            ));
        }
        assert!(matches!(
            notebook.add_kind("Person"),
            Err(Error::KindExists(name)) if name == "person"
        ));
        assert_eq!(names(notebook.kinds().unwrap()), ["person"]);
    }

    #[test]
    fn renames_a_kind_with_the_same_refusals() {
        let mut notebook = empty();
        let book = notebook.add_kind("book").unwrap();

        assert_eq!(notebook.rename_kind(book.id, "Book").unwrap().name, "book");
        assert!(matches!(
            notebook.rename_kind(book.id, "!!!"),
            Err(Error::NoKindName)
        ));
        assert!(matches!(
            notebook.rename_kind(book.id, "person"),
            Err(Error::KindExists(_))
        ));
        assert!(matches!(
            notebook.rename_kind(book.id, "word"),
            Err(Error::ReservedName(_))
        ));
        assert!(matches!(
            notebook.rename_kind(book.id, " "),
            Err(Error::EmptyName)
        ));
        notebook.rename_kind(book.id, "novel").unwrap();

        assert_eq!(notebook.find_kind("book").unwrap(), None);
        assert_eq!(notebook.find_kind("novel").unwrap().unwrap().id, book.id);
        assert_eq!(names(notebook.kinds().unwrap()), ["novel", "person"]);
    }

    #[test]
    fn lists_the_notes_of_a_kind_by_name() {
        let mut notebook = empty();
        let book = notebook.add_kind("book").unwrap();
        let of_kind = |body: &str| NewNote {
            body: body.into(),
            kind: Some(book.id),
            ..NewNote::default()
        };
        let ulysses = notebook.add_note(of_kind("Ulysses")).unwrap();
        let dune = notebook.add_note(of_kind("dune")).unwrap();
        notebook
            .add_note(NewNote {
                body: "not a book".into(),
                ..NewNote::default()
            })
            .unwrap();

        assert_eq!(
            notebook.notes_of_kind(book.id).unwrap(),
            vec![dune, ulysses]
        );
    }

    #[test]
    fn deleting_a_kind_keeps_the_notes() {
        let mut notebook = empty();
        let book = notebook.add_kind("book").unwrap();
        let note = notebook
            .add_note(NewNote {
                body: "Dune".into(),
                kind: Some(book.id),
                ..NewNote::default()
            })
            .unwrap();

        notebook.delete_kind(book.id).unwrap();

        assert_eq!(notebook.kind(book.id).unwrap(), None);
        assert_eq!(notebook.find_kind("book").unwrap(), None);
        assert!(notebook.notes_of_kind(book.id).unwrap().is_empty());
        let kept = notebook.note(note.id).unwrap().unwrap();
        assert_eq!(kept.kind, None);
        assert_eq!(kept.body, "Dune");
    }
}
