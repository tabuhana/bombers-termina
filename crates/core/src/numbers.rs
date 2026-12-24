// Adding up what `get` finds.

use std::collections::HashSet;

use rust_decimal::{Decimal, RoundingStrategy};

use crate::path::called;
use crate::{Error, Id, Result, Things};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Math {
    Sum,
    Avg,
    Min,
    Max,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Worked {
    pub value: String,
    /// How many pieces there aren't numbers.
    pub left_out: usize,
}

impl Things {
    /// One number out of those under each match, all the way down with `all`.
    pub fn work_out(&self, path: &[String], all: bool, math: Math) -> Result<Worked> {
        self.read(|| {
            // One in two places is still one number.
            let mut seen = HashSet::new();
            let mut numbers = Vec::new();
            let mut left_out = 0;
            for (_, id) in self.reached(path, all)? {
                if !seen.insert(id) || !self.is_value(id)? {
                    continue;
                }
                match number(&self.value(id)?) {
                    Some(number) => numbers.push(number),
                    None => left_out += 1,
                }
            }
            if numbers.is_empty() {
                return Err(Error::NoNumbers(called(path)));
            }
            Ok(Worked {
                value: worked(&numbers, math).ok_or(Error::TooBig)?.to_string(),
                left_out,
            })
        })
    }

    // A section can be called 2026, and that is no number to add.
    fn is_value(&self, id: Id) -> Result<bool> {
        Ok(self.is_piece(id)? || self.whole(id)? != id)
    }
}

// Only a whole value that is a number: never a part of `80 kg` or `42,50`.
fn number(value: &str) -> Option<Decimal> {
    let value = value.trim();
    let digits = value.strip_prefix(['-', '+']).unwrap_or(value);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let all_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if part.is_empty() || !all_digits(whole) || !all_digits(part) || digits.is_empty() {
        return None;
    }
    Decimal::from_str_exact(value.trim_start_matches('+')).ok()
}

// None when it is too big to hold.
fn worked(numbers: &[Decimal], math: Math) -> Option<Decimal> {
    match math {
        Math::Min => numbers.iter().min().copied(),
        Math::Max => numbers.iter().max().copied(),
        Math::Sum => sum(numbers),
        Math::Avg => {
            let average = sum(numbers)?.checked_div(Decimal::from(numbers.len()))?;
            // As many decimals as were typed, and up to two when it doesn't come out even.
            let typed = numbers.iter().map(Decimal::scale).max()?;
            let mut average = average
                .round_dp_with_strategy(typed.max(2), RoundingStrategy::MidpointAwayFromZero)
                .normalize();
            if average.scale() < typed {
                average.rescale(typed);
            }
            Some(average)
        }
    }
}

fn sum(numbers: &[Decimal]) -> Option<Decimal> {
    numbers
        .iter()
        .try_fold(Decimal::ZERO, |sum, &number| sum.checked_add(number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_value_is_a_number() {
        for (typed, read) in [
            ("12", "12"),
            ("42.50", "42.50"),
            (" -5 ", "-5"),
            ("+5", "5"),
            (".5", "0.5"),
            ("007", "7"),
        ] {
            assert_eq!(number(typed).unwrap().to_string(), read, "{typed}");
        }
        for typed in [
            "", "-", ".", "5.", "42,50", "1,200", "1_000", "80 kg", "$5", "1e5", "1.2.3", "--5",
            "+-5", "12:30",
        ] {
            assert_eq!(number(typed), None, "{typed}");
        }
        assert_eq!(number(&"9".repeat(60)), None);
    }

    #[test]
    fn an_average_is_rounded_as_people_do() {
        let average = |typed: &[&str]| {
            let numbers: Vec<Decimal> = typed.iter().filter_map(|typed| number(typed)).collect();
            worked(&numbers, Math::Avg).unwrap().to_string()
        };
        assert_eq!(average(&["12", "13", "13"]), "12.67");
        assert_eq!(average(&["1", "2"]), "1.5");
        assert_eq!(average(&["12", "14"]), "13");
        assert_eq!(average(&["42.50", "42.50"]), "42.50");
        assert_eq!(average(&["0.01", "0.02"]), "0.02");
        assert_eq!(average(&["1.234", "1.235"]), "1.235");
    }

    #[test]
    fn what_is_too_big_is_told_and_never_a_crash() {
        let most = [Decimal::MAX, Decimal::MAX];
        assert_eq!(worked(&most, Math::Sum), None);
        assert_eq!(worked(&most, Math::Avg), None);
        assert_eq!(worked(&most, Math::Max), Some(Decimal::MAX));
    }
}
