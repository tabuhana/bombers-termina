// `@dec12`, short for a date of this year. Core only knows `date=2026-12-12`.

use anyhow::{Result, bail};
use jiff::civil::Date;

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// The words of a write or an edit, each shorthand written out. A mistyped one
/// is refused, so that it never becomes text.
pub fn spelled(words: &[String], year: i16) -> Result<Vec<String>> {
    words
        .iter()
        .map(|word| {
            // With a space in it, it is a sentence.
            if !word.starts_with('@') || word.contains(char::is_whitespace) {
                return Ok(word.clone());
            }
            match read(word, year) {
                Some(date) => Ok(format!("date={date}")),
                None => bail!("{word} is not a date; write it like @dec12 or date=2026-12-14"),
            }
        })
        .collect()
}

/// What a search looks for: a shorthand on its own is its date.
pub fn sought(words: &[String], year: i16) -> String {
    if let [word] = words
        && let Some(date) = read(word, year)
    {
        return date.to_string();
    }
    words.join(" ")
}

fn read(word: &str, year: i16) -> Option<Date> {
    let (month, day) = word.strip_prefix('@')?.split_at_checked(3)?;
    let month = (1..)
        .zip(MONTHS)
        .find(|(_, name)| name.eq_ignore_ascii_case(month))?;
    if day.len() > 2 || !day.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Date::new(year, month.0, day.parse().ok()?).ok()
}
