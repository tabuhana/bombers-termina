use std::io::{Result, Write};
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use termina_core::{
    Deleted, Did, Edited, Entry, Line, Moved, Step, Tree, Written, counted, listed, typed,
};

// Where a value is cut when it is only being named.
const CUT: usize = 60;

pub fn written(out: &mut impl Write, written: &Written) -> Result<()> {
    match written {
        Written::Added {
            paths,
            id,
            value,
            new,
        } => {
            placed(out, paths, id, value)?;
            made(out, new)?;
        }
        Written::Already(path) => {
            writeln!(
                out,
                "{} is already there; to look at it: bnb view {}",
                route(path),
                typed(path)
            )?;
        }
        Written::Linked { paths, new } => {
            writeln!(out, "Linked {}", listed(&routes(paths)))?;
            made(out, new)?;
        }
        Written::AlreadyLinked(paths) => {
            writeln!(out, "{} are already linked", listed(&routes(paths)))?;
        }
    }
    Ok(())
}

pub fn deleted(out: &mut impl Write, deleted: &Deleted) -> Result<()> {
    match deleted {
        Deleted::Piece { place, value } => {
            writeln!(out, "Deleted from {}\n  {}", place_of(place), short(value))?;
        }
        Deleted::Section { path, pieces, kept } => {
            let inside = match *pieces {
                0 => String::new(),
                pieces => format!(" and {} inside", counted(pieces)),
            };
            writeln!(out, "Deleted {}{inside}", route(path))?;
            if !kept.is_empty() {
                writeln!(out, "Kept, since they are shared: {}", names(kept))?;
            }
        }
        Deleted::Taken {
            place,
            value,
            still,
        } => {
            let still: Vec<String> = still.iter().map(|path| place_of(path)).collect();
            writeln!(out, "Taken out of {}\n  {}", place_of(place), short(value))?;
            writeln!(out, "Still in: {}", still.join(", "))?;
        }
        Deleted::Unlinked { paths, shared } => {
            writeln!(out, "Unlinked {}", listed(&routes(paths)))?;
            if *shared > 0 {
                writeln!(out, "They still share {}", counted(*shared))?;
            }
        }
    }
    Ok(())
}

pub fn moved(out: &mut impl Write, moved: &Moved) -> Result<()> {
    writeln!(out, "Moved to {}", place_of(&moved.path))?;
    writeln!(out, "  {}{}", lead(&moved.id), short(&moved.value))?;
    joined_with(out, &moved.joined)?;
    made(out, &moved.new)
}

pub fn edited(out: &mut impl Write, edited: &Edited) -> Result<()> {
    match edited {
        Edited::Changed { now, joined } => {
            placed(out, &now.paths, &now.id, &now.value)?;
            joined_with(out, joined)
        }
        Edited::Already(value) => writeln!(out, "It is already {}", short(value)),
    }
}

pub fn undone(out: &mut impl Write, step: Option<&Step>) -> Result<()> {
    match step {
        Some(step) => stepped(out, "Undid", step),
        None => writeln!(out, "Nothing to undo"),
    }
}

pub fn redone(out: &mut impl Write, step: Option<&Step>) -> Result<()> {
    match step {
        Some(step) => stepped(out, "Redid", step),
        None => writeln!(out, "Nothing to redo"),
    }
}

fn stepped(out: &mut impl Write, verb: &str, step: &Step) -> Result<()> {
    let did = match step.did {
        Did::Write => "write",
        Did::Delete => "delete",
        Did::Move => "move",
        Did::Edit => "edit",
        Did::Undo => "undo",
        Did::Link => "link",
        Did::Unlink => "unlink",
        Did::Redo => "redo",
    };
    writeln!(out, "{verb} the {did}")?;
    placed(out, &step.thing.paths, &step.thing.id, &step.thing.value)?;
    if step.joined {
        writeln!(out, "Joined with the section already there")?;
    }
    Ok(())
}

// A value under the places it is in, on its own when it is only at the top.
fn placed(
    out: &mut impl Write,
    paths: &[Vec<String>],
    id: &Option<String>,
    value: &str,
) -> Result<()> {
    let places = places(paths);
    let value = format!("{}{}", lead(id), short(value));
    if places.is_empty() {
        writeln!(out, "{value}")
    } else {
        writeln!(out, "{places}\n  {value}")
    }
}

fn joined_with(out: &mut impl Write, joined: &Option<String>) -> Result<()> {
    if let Some(joined) = joined {
        writeln!(out, "Joined with the {} already there", short(joined))?;
    }
    Ok(())
}

pub fn top(out: &mut impl Write, width: Option<usize>, lines: &[Line]) -> Result<()> {
    if lines.is_empty() {
        writeln!(out, "Nothing yet")?;
    }
    ladder(out, width, lines)
}

pub fn trees(out: &mut impl Write, width: Option<usize>, trees: &[Tree]) -> Result<()> {
    for (index, tree) in trees.iter().enumerate() {
        if index > 0 {
            writeln!(out)?;
        }
        text(out, width, 0, "", &route(&tree.path))?;
        ladder(out, width, &tree.under)?;
    }
    Ok(())
}

fn ladder(out: &mut impl Write, width: Option<usize>, lines: &[Line]) -> Result<()> {
    let mut before = None;
    for line in lines {
        before = Some(match line {
            Line::Thing {
                depth,
                id,
                value,
                again,
            } => {
                let shown = if *again {
                    format!("{} …", short(value))
                } else {
                    value.trim_end().to_string()
                };
                text(out, width, depth * 2, &lead(id), &shown)?;
                *depth
            }
            Line::Linked { depth, places } => {
                // No empty line when the heading is the first under its section.
                if before.is_some_and(|before| before >= *depth) {
                    writeln!(out)?;
                }
                let heading = format!("linked: {}", routes(places).join(", "));
                text(out, width, depth * 2, "", &heading)?;
                *depth
            }
        });
    }
    Ok(())
}

pub fn found(out: &mut impl Write, width: Option<usize>, entries: &[Entry]) -> Result<()> {
    if entries.is_empty() {
        writeln!(out, "Nothing found")?;
    }
    by_place(out, width, 0, entries)
}

pub fn day(at: SystemTime, zone: &TimeZone) -> Date {
    Timestamp::try_from(at)
        .unwrap_or_default()
        .to_zoned(zone.clone())
        .date()
}

pub fn days(
    out: &mut impl Write,
    width: Option<usize>,
    zone: &TimeZone,
    entries: &[Entry],
) -> Result<()> {
    if entries.is_empty() {
        writeln!(out, "Nothing yet")?;
    }
    let same_day = |a: &Entry, b: &Entry| day(a.at, zone) == day(b.at, zone);
    for (index, entries) in entries.chunk_by(same_day).enumerate() {
        if index > 0 {
            writeln!(out)?;
        }
        let day = day(entries[0].at, zone);
        writeln!(out, "{}", day.strftime("%A, %B %-d, %Y"))?;
        by_place(out, width, 2, entries)?;
    }
    Ok(())
}

pub fn older(out: &mut impl Write, path: &[String]) -> Result<()> {
    let mut words = typed(path);
    if !words.is_empty() {
        words.push(' ');
    }
    writeln!(out, "Older: bnb timeline {words}--all")
}

// Neighbours in the same place share one heading.
fn by_place(
    out: &mut impl Write,
    width: Option<usize>,
    indent: usize,
    entries: &[Entry],
) -> Result<()> {
    let mut last = None;
    for entry in entries {
        // A thing that is only at the top is its own place line.
        if entry.places.is_empty() {
            text(out, width, indent, &lead(&entry.id), &entry.value)?;
            last = None;
            continue;
        }
        if last != Some(&entry.above) {
            text(out, width, indent, "", &places(&entry.places))?;
            last = Some(&entry.above);
        }
        text(out, width, indent + 2, &lead(&entry.id), &entry.value)?;
    }
    Ok(())
}

// Line breaks are kept, and every line lines up after the indent and the lead.
fn text(
    out: &mut impl Write,
    width: Option<usize>,
    indent: usize,
    lead: &str,
    text: &str,
) -> Result<()> {
    let mut pad = format!("{}{lead}", " ".repeat(indent));
    let rest = " ".repeat(indent + lead.len());
    for line in text.lines() {
        if line.trim().is_empty() {
            writeln!(out)?;
            continue;
        }
        let parts = match width {
            Some(width) => textwrap::wrap(line, width.saturating_sub(rest.len()).max(1)),
            None => vec![line.into()],
        };
        for part in parts {
            writeln!(out, "{pad}{part}")?;
            pad.clone_from(&rest);
        }
    }
    Ok(())
}

// What goes before a value: its id, when it has one.
fn lead(id: &Option<String>) -> String {
    id.as_ref().map_or_else(String::new, |id| format!("{id}  "))
}

fn made(out: &mut impl Write, new: &[String]) -> Result<()> {
    if !new.is_empty() {
        writeln!(out, "New: {}", names(new))?;
    }
    Ok(())
}

fn names(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| short(name)).collect();
    names.join(", ")
}

// The first line of a value, cut if long.
fn short(value: &str) -> String {
    let mut lines = value.trim().lines();
    let first = lines.next().unwrap_or_default().trim_end();
    let cut: String = first.chars().take(CUT).collect();
    if cut.len() < first.len() || lines.next().is_some() {
        format!("{cut}…")
    } else {
        cut
    }
}

fn place_of(path: &[String]) -> String {
    if path.is_empty() {
        "the top".to_string()
    } else {
        route(path)
    }
}

fn route(path: &[String]) -> String {
    let names: Vec<String> = path.iter().map(|name| short(name)).collect();
    names.join(" > ")
}

fn routes(paths: &[Vec<String>]) -> Vec<String> {
    paths.iter().map(|path| route(path)).collect()
}

fn places(paths: &[Vec<String>]) -> String {
    let routes: Vec<String> = paths
        .iter()
        .filter(|path| !path.is_empty())
        .map(|path| route(path))
        .collect();
    routes.join(" · ")
}
