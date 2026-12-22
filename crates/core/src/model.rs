use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub type Id = ulid::Ulid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub title: Option<String>,
    pub body: String,
    pub people: BTreeSet<Id>,
    pub tags: BTreeSet<Id>,
}

#[derive(Clone, Debug, Default)]
pub struct NewNote {
    pub title: Option<String>,
    pub body: String,
    pub people: Vec<Id>,
    pub tags: Vec<String>,
}
