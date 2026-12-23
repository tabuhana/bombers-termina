// `@dec12`, short for a date of this year, and words for the days around today.
// Core only knows `date=2026-12-12`.

use anyhow::{Result, bail};
use jiff::civil::{Date, Weekday};

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("mon", Weekday::Monday),
    ("tue", Weekday::Tuesday),
    ("wed", Weekday::Wednesday),
    ("thu", Weekday::Thursday),
    ("fri", Weekday::Friday),
    ("sat", Weekday::Saturday),
    ("sun", Weekday::Sunday),
];

/// The words of a write or an edit, each shorthand written out. A mistyped one
/// is refused, so that it never becomes text.
pub fn spelled(words: &[String], today: Date) -> Result<Vec<String>> {
    words
        .iter()
        .map(|word| {
            // With a space in it, it is a sentence.
            if !word.starts_with('@') || word.contains(char::is_whitespace) {
                return Ok(word.clone());
            }
            match read(word, today) {
                Some(date) => Ok(format!("date={date}")),
                None => bail!("{word} is not a date; write it like @dec12 or date=2026-12-14"),
            }
        })
        .collect()
}

/// What a search looks for: a shorthand on its own is its date.
pub fn sought(words: &[String], today: Date) -> String {
    if let [word] = words
        && let Some(date) = read(word, today)
    {
        return date.to_string();
    }
    words.join(" ")
}

fn read(word: &str, today: Date) -> Option<Date> {
    let word = word.strip_prefix('@')?.to_ascii_lowercase();
    // The next one or the last one, a week away when it is that day today.
    let (name, nth) = match word.strip_prefix("last") {
        Some(name) => (name, -1),
        None => (word.as_str(), 1),
    };
    if let Some((_, day)) = WEEKDAYS.iter().find(|(day, _)| *day == name) {
        return today.nth_weekday(nth, *day).ok();
    }
    match word.as_str() {
        "now" | "today" => Some(today),
        "yesterday" => today.yesterday().ok(),
        "tomorrow" => today.tomorrow().ok(),
        _ => month_and_day(&word, today.year()),
    }
}

fn month_and_day(word: &str, year: i16) -> Option<Date> {
    let (month, day) = word.split_at_checked(3)?;
    let month = (1..).zip(MONTHS).find(|(_, name)| *name == month)?;
    if day.len() > 2 || !day.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Date::new(year, month.0, day.parse().ok()?).ok()
}
