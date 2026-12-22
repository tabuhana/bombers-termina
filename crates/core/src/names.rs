pub fn clean(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

pub fn fold(name: &str) -> String {
    clean(name).unwrap_or_default().to_lowercase()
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
}
