use crate::Id;

pub fn clean(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

pub fn fold(name: &str) -> String {
    clean(name).unwrap_or_default().to_lowercase()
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
