use crate::Id;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the notebook file could not be read or written: {0}")]
    Disk(#[from] redb::Error),
    #[error("a saved entry could not be turned into or out of bytes: {0}")]
    Bytes(#[from] postcard::Error),
    #[error("too many new ids in one millisecond")]
    Ids(#[from] ulid::MonotonicError),
    #[error("an index points at an entry that isn't there")]
    BrokenIndex,
    #[error("a name can't be empty")]
    EmptyName,
    #[error("a note can't be empty")]
    EmptyNote,
    #[error("there is no person with the id {0}")]
    UnknownPerson(Id),
    #[error("there is no tag with the id {0}")]
    UnknownTag(Id),
}

pub type Result<T> = std::result::Result<T, Error>;
