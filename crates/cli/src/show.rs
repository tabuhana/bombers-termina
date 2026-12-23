use std::io::{Result, Write};
use std::time::SystemTime;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use termina_core::{Deleted, Entry, Line, Moved, Tree, Written, counted, handle};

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
            let places = places(paths);
            let value = format!("{}{}", lead(id), short(value));
            if places.is_empty() {
                writeln!(out, "{value}")?;
            } else {
                writeln!(out, "{places}\n  {value}")?;
            }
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
    }
    Ok(())
}

pub fn moved(out: &mut impl Write, moved: &Moved) -> Result<()> {
    writeln!(out, "Moved to {}", place_of(&moved.path))?;
    writeln!(out, "  {}{}", lead(&moved.id), short(&moved.value))?;
    if let Some(joined) = &moved.joined {
        writeln!(out, "Joined with the {} already there", short(joined))?;
    }
    made(out, &moved.new)
}

pub fn top(out: &mut impl Write, width: Option<usize>, lines: &[Line]) -> Result<()> {
    if lines.is_empty() {
        writeln!(out, "Nothing yet")?;
    }
    for line in lines {
        text(out, width, 0, &lead(&line.id), &line.value)?;
    }
    Ok(())
}

pub fn trees(out: &mut impl Write, width: Option<usize>, trees: &[Tree]) -> Result<()> {
    for (index, tree) in trees.iter().enumerate() {
        if index > 0 {
            writeln!(out)?;
        }
        text(
            out,
            width,
            0,
            "",
            &with_also(&route(&tree.path), &tree.also),
        )?;
        for line in &tree.under {
            let shown = if line.again {
                format!("{} …", short(&line.value))
            } else {
                with_also(&line.value, &line.also)
            };
            text(out, width, line.depth * 2, &lead(&line.id), &shown)?;
        }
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

fn places(paths: &[Vec<String>]) -> String {
    let routes: Vec<String> = paths
        .iter()
        .filter(|path| !path.is_empty())
        .map(|path| route(path))
        .collect();
    routes.join(" · ")
}

fn with_also(value: &str, also: &[Vec<String>]) -> String {
    let mut shown = value.trim_end().to_string();
    for (index, path) in also.iter().enumerate() {
        let gap = if index == 0 { "  " } else { " " };
        shown.push_str(&format!("{gap}+ {}", route(path)));
    }
    shown
}

// A path as it can be typed back.
fn typed(path: &[String]) -> String {
    let words: Vec<String> = path
        .iter()
        .map(|name| {
            let handle = handle(name);
            if handle.is_empty() {
                format!("\"{name}\"")
            } else {
                handle
            }
        })
        .collect();
    words.join(" ")
}
