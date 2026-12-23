const KEY_LENGTH: usize = 64;

/// How a name is typed: "Sam Willson" is `sam-willson`. Empty when the name
/// holds no letter or number.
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

/// A path as it can be typed back.
pub fn typed(path: &[String]) -> String {
    let words: Vec<String> = path
        .iter()
        .map(|name| {
            let handle = handle(name);
            if handle.is_empty() {
                format!("\"{name}\"")
            } else {
                handle
            }
        })
        .collect();
    words.join(" ")
}

pub fn fold(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What two names share when they are the same name.
pub fn key(name: &str) -> String {
    let mut key = handle(name);
    if key.is_empty() {
        key = fold(name);
    }
    if key.chars().count() <= KEY_LENGTH {
        return key;
    }
    let start: String = key.chars().take(KEY_LENGTH).collect();
    format!("{start}#{:016x}", hash(&key))
}

// FNV-1a: saved names hold it, so it can never change.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_is_lowercase_with_hyphens() {
        assert_eq!(handle("Sam Willson"), "sam-willson");
        assert_eq!(handle("  Gift--Ideas! "), "gift-ideas");
        assert_eq!(handle("José's 2nd"), "josé-s-2nd");
        assert_eq!(handle(&handle("İzmir")), handle("İzmir"));
        assert_eq!(handle("!!!"), "");
    }

    #[test]
    fn a_name_of_only_symbols_keeps_its_folded_text_as_key() {
        assert_eq!(key(" ?!  ? "), "?! ?");
        assert_eq!(key("Gift Ideas"), "gift-ideas");
    }

    #[test]
    fn a_long_name_has_a_short_key_that_tells_it_apart() {
        let one = "a".repeat(100);
        let other = format!("{one}b");

        assert_eq!(key(&one).chars().count(), KEY_LENGTH + 17);
        assert_ne!(key(&one), key(&other));
        assert_eq!(key(&one), key(&one.to_uppercase()));
    }

    #[test]
    fn the_hash_never_changes() {
        assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn words_are_lowercase_and_split_on_punctuation() {
        assert_eq!(
            words("Loves lavender, the ones!"),
            ["loves", "lavender", "the", "ones"]
        );
    }
}
