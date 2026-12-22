use super::Notebook;
use super::notes::stage_note;
use crate::names::{clean, fold};
use crate::record::{encode_record, encode_value};
use crate::store::{Batch, Store};
use crate::{Error, Id, Person, Result, keys};

impl<S: Store> Notebook<S> {
    pub fn add_person(&mut self, name: &str) -> Result<Person> {
        let person = Person {
            id: self.new_id()?,
            name: clean(name).ok_or(Error::EmptyName)?,
        };
        let mut batch = Batch::default();
        stage_person(&mut batch, None, &person)?;
        self.store.write(batch)?;
        Ok(person)
    }

    pub fn rename_person(&mut self, id: Id, name: &str) -> Result<Person> {
        let before = self.person(id)?.ok_or(Error::UnknownPerson(id))?;
        let after = Person {
            name: clean(name).ok_or(Error::EmptyName)?,
            ..before.clone()
        };
        let mut batch = Batch::default();
        stage_person(&mut batch, Some(&before), &after)?;
        self.store.write(batch)?;
        Ok(after)
    }

    pub fn delete_person(&mut self, id: Id) -> Result<Person> {
        let person = self.person(id)?.ok_or(Error::UnknownPerson(id))?;
        let mut batch = Batch::default();
        for before in self.notes_about(id)? {
            let mut after = before.clone();
            after.people.remove(&id);
            stage_note(&mut batch, Some(&before), &after)?;
        }
        unstage_person(&mut batch, &person);
        self.store.write(batch)?;
        Ok(person)
    }

    pub fn person(&self, id: Id) -> Result<Option<Person>> {
        self.load(&keys::person(id))
    }

    pub fn people(&self) -> Result<Vec<Person>> {
        self.load_listed(keys::PEOPLE_BY_NAME, keys::person)
    }

    pub fn people_named(&self, name: &str) -> Result<Vec<Person>> {
        let people: Vec<Person> = self.load_listed(&keys::people_named(name), keys::person)?;
        Ok(people
            .into_iter()
            .filter(|person| fold(&person.name) == fold(name))
            .collect())
    }

    pub fn find_people(&self, name_or_short_id: &str) -> Result<Vec<Person>> {
        let named = self.people_named(name_or_short_id)?;
        if !named.is_empty() {
            return Ok(named);
        }
        let mut found = Vec::new();
        for id in self.ids_by_short(name_or_short_id)? {
            found.extend(self.person(id)?);
        }
        Ok(found)
    }
}

pub(super) fn stage_person(
    batch: &mut Batch,
    before: Option<&Person>,
    after: &Person,
) -> Result<()> {
    if let Some(before) = before {
        unstage_person(batch, before);
    }
    batch.put(keys::person(after.id), encode_record(after)?);
    batch.put(
        keys::person_name(&after.name, after.id),
        encode_value(&after.id)?,
    );
    batch.put(keys::short(after.id), encode_value(&after.id)?);
    Ok(())
}

fn unstage_person(batch: &mut Batch, person: &Person) {
    batch.delete(keys::person(person.id));
    batch.delete(keys::person_name(&person.name, person.id));
    batch.delete(keys::short(person.id));
}

#[cfg(test)]
mod tests {
    use crate::notebook::empty;
    use crate::{NewNote, short_id};

    #[test]
    fn adds_and_finds_a_person() {
        let mut notebook = empty();
        let sam = notebook.add_person("  Sam ").unwrap();

        assert_eq!(sam.name, "Sam");
        assert_eq!(notebook.person(sam.id).unwrap(), Some(sam.clone()));
        assert_eq!(notebook.people_named("sam").unwrap(), vec![sam]);
    }

    #[test]
    fn lists_people_by_name() {
        let mut notebook = empty();
        notebook.add_person("Zoe").unwrap();
        notebook.add_person("alex").unwrap();
        notebook.add_person("Sam").unwrap();

        let names: Vec<_> = notebook
            .people()
            .unwrap()
            .into_iter()
            .map(|person| person.name)
            .collect();
        assert_eq!(names, ["alex", "Sam", "Zoe"]);
    }

    #[test]
    fn a_name_is_not_a_prefix_match() {
        let mut notebook = empty();
        notebook.add_person("Samantha").unwrap();

        assert!(notebook.people_named("Sam").unwrap().is_empty());
    }

    #[test]
    fn refuses_an_empty_name() {
        assert!(empty().add_person("   ").is_err());
    }

    #[test]
    fn two_people_with_one_name_are_told_apart_by_id() {
        let mut notebook = empty();
        let first = notebook.add_person("Sam").unwrap();
        let second = notebook.add_person("Sam").unwrap();

        assert_eq!(notebook.find_people("Sam").unwrap().len(), 2);
        assert_eq!(
            notebook.find_people(&short_id(second.id)).unwrap(),
            vec![second]
        );
        assert_eq!(
            notebook.find_people(&short_id(first.id)).unwrap(),
            vec![first]
        );
    }

    #[test]
    fn a_rename_keeps_their_notes() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let note = notebook
            .add_note(NewNote {
                body: "Moved in April".into(),
                people: vec![sam.id],
                ..NewNote::default()
            })
            .unwrap();

        notebook.rename_person(sam.id, "Samantha").unwrap();

        assert!(notebook.people_named("Sam").unwrap().is_empty());
        assert_eq!(notebook.people_named("samantha").unwrap()[0].id, sam.id);
        assert_eq!(notebook.notes_about(sam.id).unwrap(), vec![note]);
    }

    #[test]
    fn deleting_someone_keeps_the_notes() {
        let mut notebook = empty();
        let sam = notebook.add_person("Sam").unwrap();
        let note = notebook
            .add_note(NewNote {
                body: "Moved in April".into(),
                people: vec![sam.id],
                ..NewNote::default()
            })
            .unwrap();

        notebook.delete_person(sam.id).unwrap();

        assert_eq!(notebook.person(sam.id).unwrap(), None);
        assert!(notebook.people().unwrap().is_empty());
        let kept = notebook.note(note.id).unwrap().unwrap();
        assert!(kept.people.is_empty());
        assert_eq!(kept.body, "Moved in April");
    }
}
