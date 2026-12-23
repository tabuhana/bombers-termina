use std::collections::BTreeSet;

use crate::date::read_date;
use crate::names::words;
use crate::{Entry, Id, Result, Things};

impl Things {
    /// The things that have every word, newest first; a set has its details' words.
    /// A query that is a date also finds what has that date.
    pub fn search(&self, query: &str) -> Result<Vec<Entry>> {
        self.read(|| self.with_every_word(query))
    }

    fn with_every_word(&self, query: &str) -> Result<Vec<Entry>> {
        let mut hits: Vec<BTreeSet<Id>> = words(query)
            .iter()
            .map(|want| self.with_word(want))
            .collect::<Result<_>>()?;
        // From the rarest word, so that a common one costs little.
        hits.sort_by_key(BTreeSet::len);
        let mut found = BTreeSet::new();
        if let Some((rarest, others)) = hits.split_first() {
            for &id in rarest {
                let whole = self.whole(id)?;
                let parts = self.parts(whole)?;
                let has = |hits: &BTreeSet<Id>| parts.iter().any(|part| hits.contains(part));
                if others.iter().all(has) {
                    found.insert(whole);
                }
            }
        }
        if let Ok(date) = read_date(query) {
            let sql = "SELECT id FROM things WHERE date = ?1";
            found.extend(self.ids(sql, [date.to_string()])?);
        }
        found
            .into_iter()
            .rev()
            .map(|id| self.entry(id, None))
            .collect()
    }

    // Typos are forgiven only when no word is or starts as typed.
    fn with_word(&self, want: &str) -> Result<BTreeSet<Id>> {
        // No word holds U+10FFFF, so this is every word that starts so.
        let mut hits: BTreeSet<Id> = self
            .ids(
                "SELECT thing FROM words WHERE word >= ?1 AND word < ?1 || char(1114111)",
                [want],
            )?
            .into_iter()
            .collect();
        if hits.is_empty() {
            for word in self.known_words()? {
                if close(want, &word) {
                    hits.extend(self.ids("SELECT thing FROM words WHERE word = ?1", [word])?);
                }
            }
        }
        Ok(hits)
    }

    // Each word once, stepping through the index from one to the next.
    fn known_words(&self) -> Result<Vec<String>> {
        let mut statement = self.db.prepare_cached(
            "WITH RECURSIVE known(word) AS (
                 SELECT min(word) FROM words
                 UNION ALL
                 SELECT (SELECT min(word) FROM words WHERE word > known.word)
                 FROM known WHERE word IS NOT NULL
             )
             SELECT word FROM known WHERE word IS NOT NULL",
        )?;
        let words = statement
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(words)
    }
}

fn close(want: &str, word: &str) -> bool {
    let typos = match want.chars().count() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    let start: String = word.chars().take(want.chars().count()).collect();
    distance(want, word) <= typos || distance(want, &start) <= typos
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut before = vec![0; b.len() + 1];
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let swap = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + swap);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut last, row);
    }
    last[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_found_whole_and_never_by_its_parts() {
        let things = crate::testing::filled(&[&["log", "x", "date=2026-12-14"]]);

        assert!(things.search("12").unwrap().is_empty());
        assert!(things.search("2026").unwrap().is_empty());
        assert_eq!(things.search("2026-12-14").unwrap().len(), 1);
    }

    #[test]
    fn counts_typos() {
        assert_eq!(distance("candle", "candle"), 0);
        assert_eq!(distance("candel", "candle"), 1);
        assert_eq!(distance("cndle", "candle"), 1);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn forgives_typos_in_longer_words_only() {
        assert!(close("lavendr", "lavender"));
        assert!(close("candels", "candles"));
        assert!(!close("sam", "pam"));
    }
}
