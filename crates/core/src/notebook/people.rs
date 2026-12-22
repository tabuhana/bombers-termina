use super::{Notebook, encode};
use crate::names::{clean, fold};
use crate::store::{Batch, Store};
use crate::{Error, Id, Person, Result, keys};

impl<S: Store> Notebook<S> {
    pub fn add_person(&mut self, name: &str) -> Result<Person> {
        let person = Person {
            id: self.new_id()?,
            name: clean(name).ok_or(Error::EmptyName)?,
        };
        let mut batch = Batch::default();
        batch.put(keys::person(person.id), encode(&person)?);
        batch.put(
            keys::person_name(&person.name, person.id),
            encode(&person.id)?,
        );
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
}

#[cfg(test)]
mod tests {
    use crate::notebook::empty;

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
}
