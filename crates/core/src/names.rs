use crate::Id;

pub fn clean(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

pub fn fold(name: &str) -> String {
    clean(name).unwrap_or_default().to_lowercase()
}

/// How a name is typed and indexed: "Sam Willson" is `sam-willson`. Empty
/// when the name holds no letter or number.
pub fn handle(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|run| !run.is_empty())
        .map(|run| {
            // Lowercasing can add marks, which would split the handle on a second pass.
            run.chars()
                .flat_map(char::to_lowercase)
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// What tells two tag or kind names apart: the handle. Names with none, like
/// "🎁", have no id to be typed by either, so they stay apart by their text.
pub fn name_key(name: &str) -> String {
    let handle = handle(name);
    if handle.is_empty() {
        fold(name)
    } else {
        handle
    }
}

pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub fn short_id(id: Id) -> String {
    let id = id.to_string().to_lowercase();
    id[id.len() - 6..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_squeezes_spaces() {
        assert_eq!(clean("  gift   ideas "), Some("gift ideas".to_string()));
        assert_eq!(clean("   "), None);
    }

    #[test]
    fn fold_ignores_case_and_spacing() {
        assert_eq!(fold(" Gift  Ideas"), fold("gift ideas"));
    }

    #[test]
    fn a_handle_is_lowercase_with_hyphens() {
        assert_eq!(handle("Sam Willson"), "sam-willson");
        assert_eq!(handle("sam-willson"), "sam-willson");
        assert_eq!(handle("gift ideas"), "gift-ideas");
        assert_eq!(handle("  Gift--Ideas! "), "gift-ideas");
        assert_eq!(handle("José's 2nd"), "josé-s-2nd");
        assert_eq!(handle(&handle("İzmir")), handle("İzmir"));
    }

    #[test]
    fn a_name_with_no_letter_or_number_has_no_handle() {
        assert_eq!(handle("!!!"), "");
        assert_eq!(handle(" 🎁 - 🎄 "), "");
        assert_eq!(handle(""), "");
    }

    #[test]
    fn names_without_a_handle_stay_apart() {
        assert_eq!(name_key("Gift Ideas"), name_key("gift-ideas"));
        assert_ne!(name_key("🎁"), name_key("🎄"));
    }

    #[test]
    fn words_are_lowercase_and_split_on_punctuation() {
        assert_eq!(
            words("Loves lavender, the ones!"),
            ["loves", "lavender", "the", "ones"]
        );
    }

    #[test]
    fn a_short_id_is_the_end_of_the_id() {
        let id = Id::new();
        assert_eq!(short_id(id).len(), 6);
        assert!(id.to_string().to_lowercase().ends_with(&short_id(id)));
    }
}
