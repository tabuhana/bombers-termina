use std::collections::BTreeSet;
use std::time::SystemTime;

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

/// One entry of the history: a record as a change left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// This notebook's running count, from 1.
    pub number: u64,
    pub id: Id,
    /// The notebook that made it.
    pub device: Id,
    pub what: What,
    /// A deleted record's last version.
    pub version: Version,
}

impl Change {
    /// When it happened, which its id holds.
    pub fn at(&self) -> SystemTime {
        self.id.datetime()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// It was already there when the history began.
    Start,
    Made,
    Changed,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Version {
    Note(Note),
    Tag(Tag),
    Kind(Kind),
}

impl Version {
    pub fn id(&self) -> Id {
        match self {
            Version::Note(note) => note.id,
            Version::Tag(tag) => tag.id,
            Version::Kind(kind) => kind.id,
        }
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
