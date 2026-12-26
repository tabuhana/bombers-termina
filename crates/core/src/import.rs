// Taking a file apart, for `tatl import` and for programs. Nothing is saved here.

use std::iter::once;
use std::mem::take;

use crate::{Error, Result};

/// The rows of a CSV, each cell with its column's name. Cells are as they are
/// written; no number or date is read. The columns can be parted by `,`, `;` or
/// tabs.
pub fn rows(text: &str) -> Result<Vec<Vec<(String, String)>>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = cells(text, parted_by(text))?.into_iter();
    let names = rows.next().unwrap_or_default();
    rows.enumerate()
        .map(|(index, row)| {
            if row.len() != names.len() {
                return Err(Error::Row {
                    row: index + 2,
                    cells: row.len(),
                    columns: names.len(),
                });
            }
            let names = names.iter().map(|name| name.trim().to_string());
            Ok(names.zip(row).collect())
        })
        .collect()
}

// Lines with nothing on them are not rows.
fn cells(text: &str, sign: char) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut begun = false;
    let mut quoted = false;
    // The last row ends too when the file does not end with a line.
    let mut letters = text.chars().chain(once('\n')).peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted => {
                // Two of them stand for one.
                quoted = letters.next_if_eq(&'"').is_some();
                if quoted {
                    cell.push('"');
                }
            }
            _ if quoted => cell.push(letter),
            '\r' | '\n' => {
                if begun {
                    row.push(take(&mut cell));
                    rows.push(take(&mut row));
                }
                begun = false;
                continue;
            }
            '"' if cell.is_empty() => quoted = true,
            _ if letter == sign => row.push(take(&mut cell)),
            _ => cell.push(letter),
        }
        begun = true;
    }
    if quoted {
        return Err(Error::Quote(rows.len() + 1));
    }
    Ok(rows)
}

// What the first line has most of, outside quotes.
fn parted_by(text: &str) -> char {
    let mut quoted = false;
    let mut counts = [(',', 0), (';', 0), ('\t', 0)];
    for letter in text.trim_start().chars() {
        match letter {
            '"' => quoted = !quoted,
            '\r' | '\n' if !quoted => break,
            _ if quoted => {}
            _ => {
                for (sign, count) in &mut counts {
                    *count += usize::from(letter == *sign);
                }
            }
        }
    }
    // The first of them, when none is there more.
    let (sign, _) = counts
        .into_iter()
        .rev()
        .max_by_key(|(_, count)| *count)
        .unwrap_or_default();
    sign
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Item,
    Table,
    Quote,
    /// Until this many of this letter end it.
    Code(char, usize),
}

fn is_item(line: &str) -> bool {
    let line = line.trim_start();
    if ["- ", "* ", "+ "].iter().any(|sign| line.starts_with(sign)) {
        return true;
    }
    let rest = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
    rest.len() < line.len() && (rest.starts_with(". ") || rest.starts_with(") "))
}

fn is_heading(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    (1..=6).contains(&(line.len() - rest.len())) && rest.starts_with(' ')
}

fn fence(line: &str) -> Option<(char, usize)> {
    let line = line.trim_start();
    let sign = line
        .chars()
        .next()
        .filter(|sign| ['`', '~'].contains(sign))?;
    let long = line.chars().take_while(|letter| *letter == sign).count();
    (long >= 3).then_some((sign, long))
}

/// The pieces of a longer text, in order: a heading, a paragraph, a line of a list, a table, a
/// quote or some code. No line is lost but for the empty ones between them.
pub fn blocks(text: &str) -> Vec<String> {
    let mut blocks: Vec<(Kind, String)> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let last = blocks.last_mut().filter(|_| open);
        if let Some((Kind::Code(sign, long), code)) = last {
            code.push('\n');
            code.push_str(line);
            let is_end = fence(line).is_some_and(|(one, many)| one == *sign && many >= *long)
                && line.trim().chars().all(|letter| letter == *sign);
            open = !is_end;
            continue;
        }
        if line.trim().is_empty() {
            open = false;
            continue;
        }
        let kind = if let Some((sign, long)) = fence(line) {
            Kind::Code(sign, long)
        } else if is_item(line) {
            Kind::Item
        } else if line.trim_start().starts_with('|') {
            Kind::Table
        } else if line.trim_start().starts_with('>') {
            Kind::Quote
        } else {
            Kind::Text
        };
        let last = blocks.last_mut().filter(|_| open);
        match last {
            Some((before, block))
                if kind != Kind::Item
                    && !is_heading(line)
                    && (*before == kind || (*before == Kind::Item && kind == Kind::Text)) =>
            {
                block.push('\n');
                block.push_str(line);
            }
            _ => blocks.push((kind, line.into())),
        }
        // A heading is only its own line.
        open = !is_heading(line);
    }
    blocks.into_iter().map(|(_, block)| block).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Vec<(String, String)>> {
        rows(text).unwrap()
    }

    fn row(cells: &[(&str, &str)]) -> Vec<(String, String)> {
        cells
            .iter()
            .map(|(name, cell)| (name.to_string(), cell.to_string()))
            .collect()
    }

    #[test]
    fn a_row_has_its_columns_whatever_parts_them() {
        let right = [
            row(&[("day", "12/24/2026"), ("amount", "1.234,56")]),
            row(&[("day", ""), ("amount", " -5 ")]),
        ];
        assert_eq!(read("day; amount\n12/24/2026;1.234,56\n; -5 \n"), right);
        assert_eq!(read("day\tamount\r\n12/24/2026\t1.234,56\r\n\t -5 "), right);
        assert_eq!(
            read("\u{feff}\"day\",\"amount\"\n12/24/2026,\"1.234,56\"\n\n, -5 "),
            right
        );
    }

    #[test]
    fn a_cell_can_have_quotes_and_lines_in_it() {
        assert_eq!(
            read("\"a;b;c\",said\n1,\"she said \"\"hi, you\"\"\nand left\""),
            [row(&[
                ("a;b;c", "1"),
                ("said", "she said \"hi, you\"\nand left")
            ])]
        );
        assert_eq!(read("one\nx\ny").len(), 2);
        assert_eq!(read("one\rx\r\"\"\r").len(), 2);
        assert_eq!(read("one,two"), [[]; 0]);
        assert_eq!(read(""), [[]; 0]);
    }

    #[test]
    fn a_row_that_does_not_fit_is_named() {
        let error = rows("a,b\n1,2\n3\n").unwrap_err();
        assert_eq!(error.to_string(), "row 3 has 1 cell, not 2");
        let error = rows("a\n1,2\n").unwrap_err();
        assert_eq!(error.to_string(), "row 2 has 2 cells, not 1");
        let error = rows("a,b\n1,2\n3,\"4\n5,6\n").unwrap_err();
        assert_eq!(error.to_string(), "row 3 has a \" that never ends");
    }

    const NOTE: &str = "# Title\nright under it\nand on\n\n- one\n  more of one\n- [ ] two\n    - in two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n> said\n> so\n\n```rust\nfn main() {\n\n    # not a heading\n}\n```\n1. first\n2) second\n#tag is text\n---\nlast";

    #[test]
    fn a_note_is_cut_where_its_pieces_end() {
        let right = [
            "# Title",
            "right under it\nand on",
            "- one\n  more of one",
            "- [ ] two",
            "    - in two",
            "| a | b |\n|---|---|\n| 1 | 2 |",
            "> said\n> so",
            "```rust\nfn main() {\n\n    # not a heading\n}\n```",
            "1. first",
            "2) second\n#tag is text\n---\nlast",
        ];
        assert_eq!(blocks(NOTE), right);
    }

    #[test]
    fn no_line_is_lost() {
        let lines = |text: &str| {
            let lines = text.lines().filter(|line| !line.trim().is_empty());
            lines.map(str::to_owned).collect::<Vec<_>>()
        };
        for note in [NOTE, "```\nnever closed\n\nstill in it", "", "\n\n", "one"] {
            assert_eq!(lines(&blocks(note).join("\n")), lines(note));
        }
    }
}
