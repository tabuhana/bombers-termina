use std::time::SystemTime;

use jiff::civil::Date;

pub type Id = ulid::Ulid;
/// SHA-256.
pub type Hash = [u8; 32];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub id: Id,
    pub value: String,
    /// False for a step made on the way to what was written.
    pub written: bool,
    /// When it happened, if that was said.
    pub date: Option<Date>,
    /// The bytes it is, when it is a drawing; then its value is empty.
    pub drawing: Option<Hash>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: Id,
    /// None is the top.
    pub above: Option<Id>,
    pub below: Id,
    pub order: Id,
}

/// Two sections linked as equals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tie {
    pub id: Id,
    /// The smaller id of the two.
    pub one: Id,
    pub other: Id,
}

/// One entry of the history: a record as a change left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// This file's running count, from 1.
    pub number: u64,
    /// The number of the first change made by the same command.
    pub turn: u64,
    pub at: SystemTime,
    /// The file that made it.
    pub device: Id,
    pub what: What,
    /// A deleted record's last version.
    pub version: Version,
}

/// What a command that changed something did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Write,
    Delete,
    Move,
    Edit,
    Undo,
    Link,
    Unlink,
    Redo,
    /// What a program did as one turn.
    Several,
    /// What undo doesn't go past, so no step ever says it.
    Stays,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Made,
    Changed,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Version {
    Thing(Thing),
    Link(Link),
    Tie(Tie),
}

impl Version {
    pub fn id(&self) -> Id {
        match self {
            Version::Thing(thing) => thing.id,
            Version::Link(link) => link.id,
            Version::Tie(tie) => tie.id,
        }
    }
}
