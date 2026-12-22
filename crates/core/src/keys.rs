use crate::Id;
use crate::names::{fold, short_id};

pub const FORMAT: &[u8] = b"meta/format";
pub const NOTES: &str = "note/";
pub const PEOPLE: &str = "person/";
pub const TAGS: &str = "tag/";
pub const PEOPLE_BY_NAME: &str = "person-name/";
pub const TAGS_BY_NAME: &str = "tag-name/";
pub const WORDS: &str = "word/";
pub const FIRST_FORMAT: &str = "first-format/";

pub fn note(id: Id) -> Vec<u8> {
    format!("{NOTES}{id}").into_bytes()
}

pub fn person(id: Id) -> Vec<u8> {
    format!("{PEOPLE}{id}").into_bytes()
}

pub fn tag(id: Id) -> Vec<u8> {
    format!("{TAGS}{id}").into_bytes()
}

pub fn person_name(name: &str, id: Id) -> Vec<u8> {
    format!("{}{id}", people_named(name)).into_bytes()
}

pub fn people_named(name: &str) -> String {
    format!("{PEOPLE_BY_NAME}{}/", fold(name))
}

pub fn tag_name(name: &str) -> Vec<u8> {
    tags_starting(name).into_bytes()
}

pub fn tags_starting(name: &str) -> String {
    format!("{TAGS_BY_NAME}{}", fold(name))
}

pub fn person_note(person: Id, note: Id) -> Vec<u8> {
    format!("{}{note}", notes_about(person)).into_bytes()
}

pub fn notes_about(person: Id) -> String {
    format!("person-note/{person}/")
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
