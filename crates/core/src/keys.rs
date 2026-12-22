use crate::Id;
use crate::names::{handle, short_id};

pub const FORMAT: &[u8] = b"meta/format";
pub const DEVICE: &[u8] = b"meta/device";
pub const LAST_CHANGE: &[u8] = b"meta/last-change";
pub const NOTES: &str = "note/";
pub const TAGS: &str = "tag/";
pub const KINDS: &str = "kind/";
pub const NOTES_BY_NAME: &str = "name/";
pub const TAGS_BY_NAME: &str = "tag-name/";
pub const KINDS_BY_NAME: &str = "kind-name/";
pub const WORDS: &str = "word/";
pub const FIRST_FORMAT: &str = "first-format/";
pub const FORMAT_1: &str = "format-1/";
pub const FORMAT_2: &str = "format-2/";
pub const FORMAT_3: &str = "format-3/";

pub fn note(id: Id) -> Vec<u8> {
    format!("{NOTES}{id}").into_bytes()
}

pub fn tag(id: Id) -> Vec<u8> {
    format!("{TAGS}{id}").into_bytes()
}

pub fn kind(id: Id) -> Vec<u8> {
    format!("{KINDS}{id}").into_bytes()
}

pub fn name(name: &str, id: Id) -> Vec<u8> {
    format!("{}{id}", notes_named(name)).into_bytes()
}

pub fn notes_named(name: &str) -> String {
    format!("{NOTES_BY_NAME}{}/", handle(name))
}

pub fn tag_name(name: &str) -> Vec<u8> {
    tags_starting(name).into_bytes()
}

pub fn tags_starting(name: &str) -> String {
    format!("{TAGS_BY_NAME}{}", handle(name))
}

pub fn kind_name(name: &str) -> Vec<u8> {
    format!("{KINDS_BY_NAME}{}", handle(name)).into_bytes()
}

pub fn kind_note(kind: Id, note: Id) -> Vec<u8> {
    format!("{}{note}", notes_of_kind(kind)).into_bytes()
}

pub fn notes_of_kind(kind: Id) -> String {
    format!("kind-note/{kind}/")
}

pub fn page_note(page: Id, note: Id) -> Vec<u8> {
    format!("{}{note}", notes_on(page)).into_bytes()
}

pub fn notes_on(page: Id) -> String {
    format!("page-note/{page}/")
}

pub fn tag_note(tag: Id, note: Id) -> Vec<u8> {
    format!("{}{note}", notes_tagged(tag)).into_bytes()
}

pub fn notes_tagged(tag: Id) -> String {
    format!("tag-note/{tag}/")
}

pub fn word(word: &str) -> Vec<u8> {
    format!("{WORDS}{word}").into_bytes()
}

pub fn word_note(word: &str, note: Id) -> Vec<u8> {
    format!("{}{note}", notes_with_word(word)).into_bytes()
}

pub fn notes_with_word(word: &str) -> String {
    format!("word-note/{word}/")
}

pub fn short(id: Id) -> Vec<u8> {
    format!("{}/{id}", shorts_starting(&short_id(id))).into_bytes()
}

pub fn shorts_starting(start: &str) -> String {
    format!("short/{}", start.to_lowercase())
}

// Numbers are padded so that they sort as numbers.
pub fn change(number: u64) -> Vec<u8> {
    format!("change/{number:020}").into_bytes()
}

pub fn change_of(record: Id, number: u64) -> Vec<u8> {
    format!("{}{number:020}", changes_of(record)).into_bytes()
}

pub fn changes_of(record: Id) -> String {
    format!("change-of/{record}/")
}

pub fn change_short(note: Id) -> Vec<u8> {
    format!("{}/{note}", change_shorts_starting(&short_id(note))).into_bytes()
}

pub fn change_shorts_starting(start: &str) -> String {
    format!("change-short/{}", start.to_lowercase())
}
