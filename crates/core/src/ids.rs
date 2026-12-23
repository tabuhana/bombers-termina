use crate::{Id, Result, Things};

// The fewest letters an id is shown or typed with.
const SHORT: usize = 6;

impl Things {
    /// The id a piece is shown with; a section has none.
    pub(crate) fn shown(&self, id: Id) -> Result<Option<String>> {
        Ok(self.is_piece(id)?.then(|| short_id(id)))
    }
}

pub(crate) fn short_id(id: Id) -> String {
    end(id, SHORT)
}

pub(crate) fn typed_as(id: Id, typed: &str) -> bool {
    typed.len() >= SHORT && text(id).ends_with(&typed.to_ascii_lowercase())
}

/// Ids that end alike, each long enough to tell it from the others.
pub(crate) fn told_apart(ids: &[Id]) -> Vec<String> {
    let full = text(Id::nil()).len();
    let length = (SHORT..full)
        .find(|&length| {
            let mut ends: Vec<String> = ids.iter().map(|&id| end(id, length)).collect();
            ends.sort();
            ends.windows(2).all(|pair| pair[0] != pair[1])
        })
        .unwrap_or(full);
    ids.iter().map(|&id| end(id, length)).collect()
}

fn text(id: Id) -> String {
    id.to_string().to_ascii_lowercase()
}

fn end(id: Id, length: usize) -> String {
    let text = text(id);
    text[text.len() - length..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_that_end_alike_are_told_apart_by_more_letters() {
        let one = Id::from((1u128 << 40) | 5);
        let other = Id::from((2u128 << 40) | 5);

        assert_eq!(end(one, SHORT), "000005");
        assert_eq!(told_apart(&[one, other]), ["100000005", "200000005"]);
        assert!(typed_as(one, "000005") && typed_as(other, "000005"));
        assert!(typed_as(one, "100000005") && !typed_as(other, "100000005"));
        assert!(!typed_as(one, "00005"));
    }
}
