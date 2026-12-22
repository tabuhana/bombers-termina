use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub type Id = ulid::Ulid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kind {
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
    pub kind: Option<Id>,
    pub pages: BTreeSet<Id>,
    pub tags: BTreeSet<Id>,
}

impl Note {
    pub fn name(&self) -> &str {
        self.title.as_deref().unwrap_or_else(|| {
            self.body
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .unwrap_or("")
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct NewNote {
    pub title: Option<String>,
    pub body: String,
    pub kind: Option<Id>,
    pub pages: Vec<Id>,
    pub tags: Vec<String>,
}
