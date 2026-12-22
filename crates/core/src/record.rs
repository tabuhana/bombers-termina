use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{Error, Note, Person, Result, Tag};

pub trait Record: Serialize + DeserializeOwned {
    const VERSION: u8;

    fn upgrade(version: u8, _bytes: &[u8]) -> Result<Self> {
        Err(Error::UnknownVersion(version))
    }
}

impl Record for Note {
    const VERSION: u8 = 1;
}

impl Record for Person {
    const VERSION: u8 = 1;
}

impl Record for Tag {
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
    use crate::Id;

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
