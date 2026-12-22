use std::io::Write;

use anyhow::{Context, Result};
use termina_core::store::Store;
use termina_core::{Note, Notebook, Page};

pub fn page<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, page: &Page) -> Result<()> {
    writeln!(out, "{}", page.person.name)?;
    for section in &page.sections {
        let heading = section.tag.as_ref().map_or("Other", |tag| &tag.name);
        writeln!(out, "\n{heading}")?;
        notes(notebook, out, &section.notes)?;
    }
    Ok(())
}

pub fn notes<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, notes: &[Note]) -> Result<()> {
    for note in notes {
        let mut lines = note.title.as_deref().into_iter().chain(note.body.lines());
        if let Some(first) = lines.next() {
            writeln!(out, "• {first}")?;
        }
        for line in lines {
            writeln!(out, "  {line}")?;
        }
        let about = about(notebook, note)?;
        if !about.is_empty() {
            writeln!(out, "  {about}")?;
        }
    }
    Ok(())
}

fn about<S: Store>(notebook: &Notebook<S>, note: &Note) -> Result<String> {
    let mut parts = Vec::new();
    for &id in &note.people {
        let person = notebook
            .person(id)?
            .context("a note names someone who isn't there")?;
        parts.push(person.name);
    }
    for &id in &note.tags {
        let tag = notebook
            .tag(id)?
            .context("a note has a tag that isn't there")?;
        parts.push(format!("[{}]", tag.name));
    }
    Ok(parts.join(" · "))
}
