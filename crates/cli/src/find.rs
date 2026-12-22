use anyhow::{Context, Result, bail};
use termina_core::store::Store;
use termina_core::{Error, Kind, Note, Notebook, Tag, handle, short_id};

use crate::show::kind_name;

pub fn one_note<S: Store>(notebook: &Notebook<S>, name_or_id: &str) -> Result<Note> {
    let mut found = notebook.find_notes(name_or_id)?;
    match found.len() {
        0 => bail!("nothing called {} yet", hinted(name_or_id)),
        1 => Ok(found.remove(0)),
        count => {
            let mut ids = Vec::new();
            for note in &found {
                let mut id = short_id(note.id);
                if let Some(kind) = note.kind {
                    id.push_str(&format!(" ({})", kind_name(notebook, kind)?));
                }
                ids.push(id);
            }
            bail!(
                "{count} notes are called {}; use one of their ids instead: {}",
                hinted(name_or_id),
                ids.join(", ")
            )
        }
    }
}

pub fn one_tag<S: Store>(notebook: &Notebook<S>, name: &str) -> Result<Tag> {
    notebook
        .find_tag(name)?
        .with_context(|| format!("there is no tag called {}", hinted(name)))
}

pub fn one_kind<S: Store>(notebook: &Notebook<S>, name: &str) -> Result<Kind> {
    notebook.find_kind(name)?.with_context(|| {
        let handle = handle(name);
        if handle.is_empty() {
            format!("no kind called {name}; {}", Error::NoKindName)
        } else {
            format!("no kind called {handle} yet; make it with: bnb create kind \"{handle}\"")
        }
    })
}

// What was typed, as the handle it was looked up by.
fn hinted(typed: &str) -> String {
    let handle = handle(typed);
    if handle.is_empty() {
        typed.to_string()
    } else {
        handle
    }
}
