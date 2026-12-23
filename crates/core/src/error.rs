use rusqlite::ErrorCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the file could not be read or written: {0}")]
    Disk(#[source] rusqlite::Error),
    #[error("another program has been saving for too long; nothing was saved")]
    Busy,
    #[error("the file could not be watched: {0}")]
    Watch(#[from] notify::Error),
    #[error("too many new ids in one millisecond")]
    Ids(#[from] ulid::MonotonicError),
    #[error("this file was saved by a newer bnb; update this one")]
    NewerFile,
    #[error("an empty word can't be written")]
    Empty,
    #[error("+ goes between two places: bnb biology + gardening \"...\"")]
    Plus,
    #[error("details go last: bnb workout bench reps=12 weight=60")]
    DetailsLast,
    #[error("{0} has no value")]
    NoValue(String),
    #[error("{first} and {second} each have their own {name}")]
    TwoPlaces {
        first: String,
        second: String,
        name: String,
    },
    #[error("nothing at {0}")]
    Nothing(String),
    #[error("nothing in {place} has the id {id}")]
    NoId { place: String, id: String },
    #[error("more than one piece has that id here; use the longer one:{0}")]
    Alike(String),
    #[error("{0} is a piece, not a section; delete it by its id")]
    Piece(String),
    #[error("{name} has {} inside; to delete all of it, add -r", counted(*.pieces))]
    Holds { name: String, pieces: usize },
    #[error(
        "{name} has {} inside; to take it out of {from}, add -r (it stays in: {still})",
        counted(*.pieces)
    )]
    HoldsShared {
        name: String,
        pieces: usize,
        from: String,
        still: String,
    },
    #[error("say what to move and where: bnb move jobs rust to programming")]
    Move,
    #[error("can't move {0} inside itself")]
    Inside(String),
    #[error("{0} is already there")]
    There(String),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy) => Error::Busy,
            _ => Error::Disk(error),
        }
    }
}

pub fn counted(pieces: usize) -> String {
    match pieces {
        1 => "1 piece".to_string(),
        _ => format!("{pieces} pieces"),
    }
}

pub type Result<T> = std::result::Result<T, Error>;
