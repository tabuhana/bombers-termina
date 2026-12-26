// Writing what is in a file: a CSV, a JSON or a text.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow, bail};
use jiff::civil::Date;
use serde_json::{Map, Value};
use termina_core::{Order, Said, Spot, Things, blocks, handle, read_date, rows};

/// What a file came to.
#[derive(Default)]
pub struct Imported {
    pub pieces: usize,
    /// Drawings are only named in a JSON, never in it.
    pub drawings: usize,
}

struct Item {
    /// Where in a message: a row or an item of the file.
    at: String,
    /// The sections it is in, below the path typed.
    place: Vec<String>,
    /// None for a section with nothing in it.
    said: Option<Said>,
    date: Option<Date>,
}

/// Saves all of it as one turn, or nothing when anything in it can't be read.
pub fn import(
    things: &mut Things,
    path: &[String],
    file: &Path,
    at: SystemTime,
) -> Result<Imported> {
    let name = file.display();
    let bytes = fs::read(file).with_context(|| format!("can't open {name}"))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| anyhow!("{name} is not UTF-8 text; save it as UTF-8 first"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let ending = file.extension().unwrap_or_default().to_ascii_lowercase();
    let mut imported = Imported::default();
    let items = match ending.to_str() {
        Some("csv" | "tsv") => table(text)?,
        Some("json") => {
            let json = serde_json::from_str(text).with_context(|| format!("can't read {name}"))?;
            let mut items = Vec::new();
            let mut read = Json {
                items: &mut items,
                drawings: &mut imported.drawings,
            };
            read.list(json, &[])?;
            items
        }
        Some("txt" | "md" | "markdown" | "") => blocks(text)
            .into_iter()
            .map(|block| Item {
                at: String::new(),
                place: Vec::new(),
                said: Some(Said::Text(block)),
                date: None,
            })
            .collect(),
        _ => bail!("only a csv, json, txt or md file can be imported"),
    };
    if items.is_empty() {
        bail!("nothing in {name} to import");
    }

    things.change(at, |turn| {
        let mut last = None;
        for item in &items {
            let mut section = path.to_vec();
            section.extend_from_slice(&item.place);
            let above = match last.take() {
                Some((place, id)) if place == section => id,
                _ => turn.section(&section).map_err(|error| told(item, error))?,
            };
            if let Some(said) = &item.said {
                let spot = Spot {
                    above: Some(above),
                    order: Order::Last,
                };
                turn.add(spot, said, item.date)
                    .map_err(|error| told(item, error))?;
                imported.pieces += 1;
            }
            last = Some((section, above));
        }
        Ok::<_, anyhow::Error>(())
    })?;
    Ok(imported)
}

fn told(item: &Item, error: termina_core::Error) -> anyhow::Error {
    match item.at.as_str() {
        "" => error.into(),
        at => anyhow!("{at}: {error}"),
    }
}

fn table(text: &str) -> Result<Vec<Item>> {
    let mut items = Vec::new();
    for (index, row) in rows(text)?.into_iter().enumerate() {
        // As a spreadsheet counts them, the names of the columns first.
        let at = format!("row {}", index + 2);
        let cells = row
            .into_iter()
            .map(|(name, cell)| (name, vec![cell.trim().to_string()]))
            .filter(|(_, cell)| !cell[0].is_empty());
        items.extend(item(at, cells.collect(), &[])?);
    }
    Ok(items)
}

// A row or an object with a name for each value. None when it holds nothing.
fn item(at: String, cells: Vec<(String, Vec<String>)>, place: &[String]) -> Result<Option<Item>> {
    let mut date = None;
    let mut details = Vec::new();
    for (name, values) in cells {
        if handle(&name) != "date" {
            details.push((detail_name(&at, name)?, values));
            continue;
        }
        let [day] = &values[..] else {
            bail!("{at}: one date is enough");
        };
        if date.is_some() {
            bail!("{at}: one date is enough");
        }
        date = Some(read_day(&at, day)?);
    }
    let said = match &mut details[..] {
        [] if date.is_none() => return Ok(None),
        [] => bail!("{at} has only a date"),
        [(name, values)] if name == "text" && values.len() == 1 => Said::Text(values.remove(0)),
        _ => Said::Details(details),
    };
    Ok(Some(Item {
        at,
        place: place.to_vec(),
        said: Some(said),
        date,
    }))
}

// `Transaction Date` as `transaction-date`, since a detail's name has no spaces.
fn detail_name(at: &str, name: String) -> Result<String> {
    let fits = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    if !name.is_empty() && name.chars().all(fits) {
        return Ok(name);
    }
    match handle(&name) {
        typed if typed.is_empty() => bail!("{at}: \"{name}\" can't be the name of a detail"),
        typed => Ok(typed),
    }
}

fn read_day(at: &str, day: &str) -> Result<Date> {
    read_date(day).map_err(|_| anyhow!("{at}: {day} is not a date; write it like 2026-12-14"))
}

struct Json<'a> {
    items: &'a mut Vec<Item>,
    drawings: &'a mut usize,
}

impl Json<'_> {
    // One object alone is a list of one.
    fn list(&mut self, json: Value, place: &[String]) -> Result<()> {
        let list = match json {
            Value::Array(list) => list,
            one => vec![one],
        };
        for (index, value) in list.into_iter().enumerate() {
            let mut at = format!("item {}", index + 1);
            if !place.is_empty() {
                at = format!("{at} in {}", place.join(" > "));
            }
            match value {
                Value::Object(object) => self.object(at, object, place)?,
                value => {
                    let text = scalar(&at, value)?.filter(|text| !text.trim().is_empty());
                    let cells = text.map(|text| ("text".to_string(), vec![text]));
                    self.items
                        .extend(item(at, cells.into_iter().collect(), place)?);
                }
            }
        }
        Ok(())
    }

    fn object(
        &mut self,
        at: String,
        mut object: Map<String, Value>,
        place: &[String],
    ) -> Result<()> {
        let has = |object: &Map<String, Value>, names: &[&str]| {
            object.keys().all(|name| names.contains(&name.as_str()))
        };
        // The forms `get --json` gives; everything else is a set of details.
        if has(&object, &["name", "inside"])
            && let Some(Value::String(name)) = object.get("name")
        {
            let mut place = place.to_vec();
            place.push(name.clone());
            return match object.remove("inside") {
                Some(inside) if inside != Value::Array(Vec::new()) => self.list(inside, &place),
                _ => {
                    self.items.push(Item {
                        at,
                        place,
                        said: None,
                        date: None,
                    });
                    Ok(())
                }
            };
        }
        if has(&object, &["id", "date", "drawing"]) && object.contains_key("drawing") {
            *self.drawings += 1;
            return Ok(());
        }
        if has(&object, &["id", "date", "text"]) && object.contains_key("text") {
            object.shift_remove("id");
        }
        if has(&object, &["id", "date", "details"])
            && let Some(Value::Object(details)) = object.get_mut("details")
        {
            let mut details = std::mem::take(details);
            if let Some(date) = object.remove("date") {
                details.insert("date".to_string(), date);
            }
            object = details;
        }

        let mut cells = Vec::new();
        for (name, value) in object {
            let inside = format!("{at}, {name}");
            let values = match value {
                Value::Array(values) => values,
                value => vec![value],
            };
            let mut texts = Vec::new();
            for value in values {
                texts.extend(scalar(&inside, value)?.filter(|text| !text.trim().is_empty()));
            }
            if !texts.is_empty() {
                cells.push((name, texts));
            }
        }
        self.items.extend(item(at, cells, place)?);
        Ok(())
    }
}

fn scalar(at: &str, value: Value) -> Result<Option<String>> {
    match value {
        Value::Null => Ok(None),
        Value::Bool(yes) => Ok(Some(yes.to_string())),
        Value::Number(number) => Ok(Some(number.to_string())),
        Value::String(text) => Ok(Some(text)),
        Value::Array(_) | Value::Object(_) => {
            bail!("{at} has more levels in it than can be imported")
        }
    }
}
