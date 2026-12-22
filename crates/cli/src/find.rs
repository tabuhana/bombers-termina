use anyhow::{Context, Result, bail};
use termina_core::store::Store;
use termina_core::{Note, Notebook, Person, Tag, short_id};

pub fn one_person<S: Store>(notebook: &Notebook<S>, name: &str) -> Result<Person> {
    let mut found = notebook.find_people(name)?;
    match found.len() {
        0 => bail!("no one called {name} yet; add them with: bombers add-person \"{name}\""),
        1 => Ok(found.remove(0)),
        count => {
            let ids: Vec<String> = found.iter().map(|p| short_id(p.id)).collect();
            bail!(
                "{count} people are called {name}; use one of their ids instead: {}",
                ids.join(", ")
            )
        }
    }
}

pub fn one_note<S: Store>(notebook: &Notebook<S>, id: &str) -> Result<Note> {
    let mut found = notebook.find_notes(id)?;
    match found.len() {
        0 => bail!("no note has the id {id}"),
        1 => Ok(found.remove(0)),
        _ => bail!("more than one note's id starts with {id}; type more of it"),
    }
}

pub fn one_tag<S: Store>(notebook: &Notebook<S>, name: &str) -> Result<Tag> {
    notebook
        .find_tag(name)?
        .with_context(|| format!("there is no tag called {name}"))
}
