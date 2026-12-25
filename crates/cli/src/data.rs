// What `get` gives to other programs: JSON, which keeps the levels, and CSV,
// which is one table.

use std::collections::HashSet;
use std::io::Write;

use anyhow::Result;
use termina_core::{Data, Row, Said, handle};

pub fn json(out: &mut impl Write, rows: &[Row]) -> Result<()> {
    list(out, rows, 0)?;
    writeln!(out)?;
    Ok(())
}

// The rows of one level, each with the deeper ones that follow it.
fn list(out: &mut impl Write, rows: &[Row], indent: usize) -> Result<()> {
    let Some(first) = rows.first() else {
        write!(out, "[]")?;
        return Ok(());
    };
    let pad = "  ".repeat(indent);
    write!(out, "[")?;
    for (index, rows) in rows
        .chunk_by(|_, next| next.depth > first.depth)
        .enumerate()
    {
        let comma = if index > 0 { "," } else { "" };
        write!(out, "{comma}\n{pad}  ")?;
        object(out, &rows[0].data, &rows[1..], indent + 1)?;
    }
    write!(out, "\n{pad}]")?;
    Ok(())
}

fn object(out: &mut impl Write, data: &Data, inside: &[Row], indent: usize) -> Result<()> {
    match data {
        Data::Section(name) => {
            write!(out, "{{ \"name\": {}", text(name)?)?;
            if !inside.is_empty() {
                write!(out, ", \"inside\": ")?;
                list(out, inside, indent)?;
            }
            write!(out, " }}")?;
        }
        Data::Piece { id, day, said } => {
            write!(out, "{{ \"id\": {}, \"date\": \"{day}\", ", text(id)?)?;
            match said {
                Said::Text(value) => write!(out, "\"text\": {} }}", text(value)?)?,
                Said::Details(details) => {
                    let details = details
                        .iter()
                        .map(|(name, values)| {
                            Ok(format!("{}: {}", text(name)?, one_or_all(values)?))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    write!(out, "\"details\": {{ {} }} }}", details.join(", "))?;
                }
            }
        }
        Data::Drawing { id, day, bytes } => write!(
            out,
            "{{ \"id\": {}, \"date\": \"{day}\", \"drawing\": {bytes} }}",
            text(id)?
        )?,
    }
    Ok(())
}

fn one_or_all(values: &[String]) -> Result<String> {
    if let [value] = values {
        return text(value);
    }
    let values = values
        .iter()
        .map(|value| text(value))
        .collect::<Result<Vec<_>>>()?;
    Ok(format!("[{}]", values.join(", ")))
}

fn text(value: &str) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

/// Gives how many sections were left out: a table has no place for them.
pub fn csv(out: &mut impl Write, rows: &[Row]) -> Result<usize> {
    let mut seen = HashSet::new();
    let mut sections = 0;
    let drawing = Said::Text("a drawing".to_string());
    let mut pieces = Vec::new();
    for row in rows {
        // In a table, one thing in two places would count as two.
        if !seen.insert(row.thing) {
            continue;
        }
        match &row.data {
            Data::Section(_) => sections += 1,
            Data::Piece { day, said, .. } => pieces.push((day, said)),
            Data::Drawing { day, .. } => pieces.push((day, &drawing)),
        }
    }

    let columns = columns(pieces.iter().map(|(_, said)| *said));
    let names = columns.iter().map(String::as_str);
    line(out, std::iter::once("date").chain(names))?;
    for (day, said) in pieces {
        let mut cells = vec![String::new(); columns.len() + 1];
        cells[0] = day.to_string();
        match said {
            Said::Text(value) => cells[1].clone_from(value),
            Said::Details(details) => {
                for (name, values) in details {
                    if let Some(column) = column(&columns, name) {
                        cells[column + 1] = values.join(", ");
                    }
                }
            }
        }
        line(out, cells.iter().map(String::as_str))?;
    }
    Ok(sections)
}

// Text comes first, then each detail as first typed.
fn columns<'a>(said: impl Iterator<Item = &'a Said> + Clone) -> Vec<String> {
    let mut columns = Vec::new();
    let only_details = |said: &Said| matches!(said, Said::Details(_));
    if said.clone().next().is_none() || !said.clone().all(only_details) {
        columns.push("text".to_string());
    }
    for said in said {
        if let Said::Details(details) = said {
            for (name, _) in details {
                if column(&columns, name).is_none() {
                    columns.push(name.clone());
                }
            }
        }
    }
    columns
}

fn column(columns: &[String], name: &str) -> Option<usize> {
    let name = handle(name);
    columns.iter().position(|column| handle(column) == name)
}

fn line<'a>(out: &mut impl Write, cells: impl Iterator<Item = &'a str>) -> Result<()> {
    let cells: Vec<String> = cells.map(cell).collect();
    writeln!(out, "{}", cells.join(","))?;
    Ok(())
}

fn cell(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}
