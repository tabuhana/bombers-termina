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
    #[error("a saved entry has version {0}, which this bnb doesn't know")]
    UnknownVersion(u8),
    #[error("a saved entry holds more than this bnb understands, so it won't touch it")]
    ExtraBytes,
    #[error("an upgraded entry did not read back the same; the old copy is kept")]
    UpgradeMismatch,
    #[error("this notebook was saved by a newer bnb; update this one")]
    NewerNotebook,
    #[error("a name can't be empty")]
    EmptyName,
    #[error("a tag needs at least one letter or number")]
    NoTagName,
    #[error("a kind needs at least one letter or number")]
    NoKindName,
    #[error("a note can't be empty")]
    EmptyNote,
    #[error("there is no note with the id {0}")]
    UnknownNote(Id),
    #[error("there is no tag with the id {0}")]
    UnknownTag(Id),
    #[error("there is no kind with the id {0}")]
    UnknownKind(Id),
    #[error("there is already a kind called {0}")]
    KindExists(String),
    #[error("{0} is a word the commands use, so a kind can't be called that")]
    ReservedName(String),
    #[error("a note can't be on its own page")]
    OwnPage,
}

pub type Result<T> = std::result::Result<T, Error>;
