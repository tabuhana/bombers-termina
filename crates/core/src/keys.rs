use crate::Id;
use crate::names::fold;

pub const NOTES: &str = "note/";
pub const PEOPLE_BY_NAME: &str = "person-name/";
pub const TAGS_BY_NAME: &str = "tag-name/";

pub fn note(id: Id) -> Vec<u8> {
    format!("{NOTES}{id}").into_bytes()
}

pub fn person(id: Id) -> Vec<u8> {
    format!("person/{id}").into_bytes()
}

pub fn tag(id: Id) -> Vec<u8> {
    format!("tag/{id}").into_bytes()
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
