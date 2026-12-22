use std::io::Write;

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use termina_core::store::Store;
use termina_core::{Id, Note, Notebook, Page, short_id};

pub fn page<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, page: &Page) -> Result<()> {
    let note = &page.note;
    writeln!(out, "{}", note.name())?;
    if let Some(kind) = note.kind {
        writeln!(out, "({})", kind_name(notebook, kind)?)?;
    }
    // Without a title the first line is the name, already printed.
    let named_by_text = usize::from(note.title.is_none());
    let text = note
        .body
        .lines()
        .skip(named_by_text)
        .skip_while(|line| line.trim().is_empty());
    for line in text {
        if line.is_empty() {
            writeln!(out)?;
        } else {
            writeln!(out, "  {line}")?;
        }
    }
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

pub fn names(out: &mut impl Write, notes: &[Note]) -> Result<()> {
    for note in notes {
        writeln!(out, "{}  {}", note.name(), short_id(note.id))?;
    }
    Ok(())
}

pub fn kind_name<S: Store>(notebook: &Notebook<S>, id: Id) -> Result<String> {
    let kind = notebook
        .kind(id)?
        .context("a note has a kind that isn't there")?;
    Ok(kind.name)
}

fn about<S: Store>(notebook: &Notebook<S>, note: &Note) -> Result<Vec<String>> {
    let mut parts = vec![date(note.id)?, short_id(note.id)];
    if let Some(kind) = note.kind {
        parts.push(format!("({})", kind_name(notebook, kind)?));
    }
    for &id in &note.pages {
        let page = notebook
            .note(id)?
            .context("a note is on a page that isn't there")?;
        parts.push(page.name().to_string());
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
