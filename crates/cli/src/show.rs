use std::io::Write;

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use termina_core::store::Store;
use termina_core::{Id, Note, Notebook, Page, Person, short_id};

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
        writeln!(out, "  {}", about(notebook, note)?.join(" · "))?;
    }
    Ok(())
}

pub fn people(out: &mut impl Write, people: &[Person]) -> Result<()> {
    for person in people {
        writeln!(out, "{}  {}", person.name, short_id(person.id))?;
    }
    Ok(())
}

pub fn first_line(note: &Note) -> &str {
    note.title
        .as_deref()
        .or_else(|| note.body.lines().next())
        .unwrap_or("")
}

fn about<S: Store>(notebook: &Notebook<S>, note: &Note) -> Result<Vec<String>> {
    let mut parts = vec![date(note.id)?, short_id(note.id)];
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
    Ok(parts)
}

fn date(id: Id) -> Result<String> {
    let made = Timestamp::from_millisecond(i64::try_from(id.timestamp_ms())?)?;
    Ok(made.to_zoned(TimeZone::system()).date().to_string())
}
