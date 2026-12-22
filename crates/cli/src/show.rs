use std::collections::BTreeSet;
use std::io::Write;
use std::time::SystemTime;

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use termina_core::store::Store;
use termina_core::{Change, Id, Note, Notebook, Outline, Page, Version, What, handle, short_id};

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

pub fn outline<S: Store>(
    notebook: &Notebook<S>,
    out: &mut impl Write,
    outline: &Outline,
) -> Result<()> {
    if outline.loose.is_empty() && outline.pages.is_empty() {
        writeln!(out, "No notes yet")?;
        return Ok(());
    }
    let mut gap = "";
    if !outline.loose.is_empty() {
        writeln!(out, "Not on any page")?;
        for note in &outline.loose {
            writeln!(out, "• {}", note.name())?;
        }
        gap = "\n";
    }
    let mut seen = BTreeSet::new();
    let shared: BTreeSet<String> = outline
        .pages
        .iter()
        .map(|page| handle(page.note.name()))
        .filter(|name| !seen.insert(name.clone()))
        .collect();
    for page in &outline.pages {
        write!(out, "{gap}{}", page.note.name())?;
        if let Some(kind) = page.note.kind {
            write!(out, "  ({})", kind_name(notebook, kind)?)?;
        }
        if shared.contains(&handle(page.note.name())) {
            write!(out, "  {}", short_id(page.note.id))?;
        }
        writeln!(out)?;
        for section in &page.sections {
            let tag = section.tag.as_ref().map_or("Other", |tag| &tag.name);
            writeln!(out, "  {tag}")?;
            for note in &section.notes {
                writeln!(out, "  • {}", note.name())?;
            }
        }
        gap = "\n";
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

/// One line for each change.
pub fn changes(out: &mut impl Write, changes: &[Change]) -> Result<()> {
    for change in changes {
        let of = match &change.version {
            Version::Note(note) => format!("{}  {}", note.name(), short_id(note.id)),
            Version::Tag(tag) => format!("tag {}", tag.name),
            Version::Kind(kind) => format!("kind {}", kind.name),
        };
        let at = time(change.at())?;
        writeln!(out, "{at}  {}  {of}", what(change.what))?;
    }
    Ok(())
}

/// A note as each of its changes left it.
pub fn versions<S: Store>(
    notebook: &Notebook<S>,
    out: &mut impl Write,
    changes: &[Change],
) -> Result<()> {
    let mut gap = "";
    for change in changes {
        let Version::Note(note) = &change.version else {
            continue;
        };
        let at = time(change.at())?;
        writeln!(out, "{gap}{at}  {}", what(change.what))?;
        for line in note.title.as_deref().into_iter().chain(note.body.lines()) {
            if line.is_empty() {
                writeln!(out)?;
            } else {
                writeln!(out, "  {line}")?;
            }
        }
        links(notebook, out, note)?;
        gap = "\n";
    }
    Ok(())
}

// What an old version pointed at may be gone by now.
fn links<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, note: &Note) -> Result<()> {
    let gone = || "(deleted)".to_string();
    if let Some(id) = note.kind {
        let kind = notebook.kind(id)?.map_or_else(gone, |kind| kind.name);
        writeln!(out, "  kind: {kind}")?;
    }
    let mut pages = Vec::new();
    for &id in &note.pages {
        let page = notebook.note(id)?;
        pages.push(page.map_or_else(gone, |page| page.name().to_string()));
    }
    if !pages.is_empty() {
        writeln!(out, "  pages: {}", pages.join(", "))?;
    }
    let mut tags = Vec::new();
    for &id in &note.tags {
        tags.push(notebook.tag(id)?.map_or_else(gone, |tag| tag.name));
    }
    if !tags.is_empty() {
        writeln!(out, "  tags: {}", tags.join(", "))?;
    }
    Ok(())
}

fn what(what: What) -> &'static str {
    match what {
        What::Start => "start",
        What::Made => "made",
        What::Changed => "changed",
        What::Deleted => "deleted",
    }
}

fn time(at: SystemTime) -> Result<String> {
    let at = Timestamp::try_from(at)?.to_zoned(TimeZone::system());
    Ok(at.strftime("%Y-%m-%d %H:%M").to_string())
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
