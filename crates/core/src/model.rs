use std::time::SystemTime;

pub type Id = ulid::Ulid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub id: Id,
    pub value: String,
    /// False for a step made on the way to what was written.
    pub written: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: Id,
    /// None is the top.
    pub above: Option<Id>,
    pub below: Id,
    pub order: Id,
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
}

impl Version {
    pub fn id(&self) -> Id {
        match self {
            Version::Thing(thing) => thing.id,
            Version::Link(link) => link.id,
        }
    }
}
