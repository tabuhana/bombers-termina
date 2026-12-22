use std::collections::BTreeSet;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Error, Id, Kind, Note, Result, Tag, What};

pub trait Record: Serialize + DeserializeOwned {
    const VERSION: u8;

    fn upgrade(version: u8, _bytes: &[u8]) -> Result<Self> {
        Err(Error::UnknownVersion(version))
    }
}

// The shape of a note from before people became notes.
#[derive(Serialize, Deserialize)]
pub(crate) struct OldNote {
    pub id: Id,
    pub title: Option<String>,
    pub body: String,
    pub people: BTreeSet<Id>,
    pub tags: BTreeSet<Id>,
}

impl From<OldNote> for Note {
    fn from(old: OldNote) -> Self {
        Note {
            id: old.id,
            title: old.title,
            body: old.body,
            kind: None,
            pages: old.people,
            tags: old.tags,
        }
    }
}

impl Record for Note {
    const VERSION: u8 = 2;

    fn upgrade(version: u8, bytes: &[u8]) -> Result<Self> {
        match version {
            1 => Ok(exact::<OldNote>(bytes)?.into()),
            _ => Err(Error::UnknownVersion(version)),
        }
    }
}

impl Record for Kind {
    const VERSION: u8 = 1;
}

impl Record for Tag {
    const VERSION: u8 = 1;
}

// A history entry as stored. The record in it keeps its own bytes and version,
// so it still reads after that record's shape changes.
#[derive(Serialize, Deserialize)]
pub(crate) struct SavedChange {
    pub number: u64,
    pub id: Id,
    pub device: Id,
    pub what: What,
    pub record: SavedRecord,
}

#[derive(PartialEq, Serialize, Deserialize)]
pub(crate) enum SavedRecord {
    Note(Vec<u8>),
    Tag(Vec<u8>),
    Kind(Vec<u8>),
}

impl Record for SavedChange {
    const VERSION: u8 = 1;
}

pub fn encode_record<T: Record>(record: &T) -> Result<Vec<u8>> {
    let mut bytes = vec![T::VERSION];
    bytes.extend(postcard::to_allocvec(record)?);
    Ok(bytes)
}

pub fn decode_record<T: Record>(bytes: &[u8]) -> Result<T> {
    match bytes.split_first() {
        Some((&version, rest)) if version == T::VERSION => exact(rest),
        Some((&version, rest)) => T::upgrade(version, rest),
        None => Err(Error::BrokenIndex),
    }
}

pub fn encode_value<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    Ok(postcard::to_allocvec(value)?)
}

pub fn decode_value<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    exact(bytes)
}

pub fn exact<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    let (value, rest) = postcard::take_from_bytes(bytes)?;
    if !rest.is_empty() {
        return Err(Error::ExtraBytes);
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_starts_with_its_version() {
        let tag = Tag {
            id: Id::new(),
            name: "gifts".into(),
        };
        let bytes = encode_record(&tag).unwrap();

        assert_eq!(bytes[0], Tag::VERSION);
        assert_eq!(decode_record::<Tag>(&bytes).unwrap(), tag);
    }

    #[test]
    fn a_version_1_note_is_upgraded() {
        let page = Id::new();
        let tag = Id::new();
        let old = OldNote {
            id: Id::new(),
            title: Some("Trip".into()),
            body: "It rained.".into(),
            people: BTreeSet::from([page]),
            tags: BTreeSet::from([tag]),
        };
        let mut bytes = vec![1];
        bytes.extend(postcard::to_allocvec(&old).unwrap());

        assert_eq!(
            decode_record::<Note>(&bytes).unwrap(),
            Note {
                id: old.id,
                title: Some("Trip".into()),
                body: "It rained.".into(),
                kind: None,
                pages: BTreeSet::from([page]),
                tags: BTreeSet::from([tag]),
            }
        );
    }

    #[test]
    fn bytes_it_does_not_understand_are_refused() {
        let mut bytes = encode_record(&Tag {
            id: Id::new(),
            name: "gifts".into(),
        })
        .unwrap();
        bytes.push(7);

        assert!(matches!(
            decode_record::<Tag>(&bytes),
            Err(Error::ExtraBytes)
        ));
    }

    #[test]
    fn an_unknown_version_is_refused() {
        let mut bytes = encode_record(&Tag {
            id: Id::new(),
            name: "gifts".into(),
        })
        .unwrap();
        bytes[0] = 9;

        assert!(matches!(
            decode_record::<Tag>(&bytes),
            Err(Error::UnknownVersion(9))
        ));
    }
}
