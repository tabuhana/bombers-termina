use rusqlite::ErrorCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // Not a source: it is in the message, and would be printed twice.
    #[error("the file could not be read or written: {0}")]
    Disk(rusqlite::Error),
    #[error("the disk is full; nothing was saved")]
    Full,
    #[error("the file is damaged, or isn't a file of tatl")]
    Damaged,
    #[error("another program has been saving for too long; nothing was saved")]
    Busy,
    #[error("the file could not be watched: {0}")]
    Watch(#[from] notify::Error),
    #[error("too many new ids in one millisecond")]
    Ids(#[from] ulid::MonotonicError),
    #[error("this file was saved by a newer tatl; update this one")]
    NewerFile,
    #[error("an empty word can't be written")]
    Empty,
    #[error("+ goes between two places: tatl biology + gardening \"...\"")]
    Plus,
    #[error("details go last: tatl workout bench reps=12 weight=60")]
    DetailsLast,
    #[error("{0} has no value")]
    NoValue(String),
    #[error("{0} is not a date; write it like date=2026-12-14")]
    NoDate(String),
    #[error("date= has no date; write it like date=2026-12-14")]
    EmptyDate,
    #[error("one date is enough")]
    OneDate,
    #[error(
        "a date goes with something new; for a piece that is there: \
         tatl edit weight <id> date=2026-12-14"
    )]
    DateNew,
    #[error("{0} is a section, and only a piece has a date")]
    DateSection(String),
    #[error("can't link {0} to itself")]
    Itself(String),
    #[error("{name} is already in {place}")]
    AlreadyIn { name: String, place: String },
    #[error("{name} is a section in {place}; to link it: tatl {command}")]
    LinkIt {
        name: String,
        place: String,
        command: String,
    },
    #[error("{0} aren't linked")]
    NotLinked(String),
    #[error("{names} are linked by the {} they share", counted(*.pieces))]
    SharedOnly { names: String, pieces: usize },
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
    #[error("say what to move and where: tatl move jobs rust to programming")]
    Move,
    #[error("can't move {0} inside itself")]
    Inside(String),
    #[error("{0} is already there")]
    There(String),
    #[error("say what to change and its new text: tatl edit anna favorites color colors")]
    Edit,
    #[error("to change a set, name the detail: weight=65")]
    SetText,
    #[error("only a set takes more than one detail; for plain text, put it in quotes")]
    Details,
    #[error("a section can't be called {0}: a path couldn't name it")]
    NoName(String),
    #[error(
        "nothing in {0} is a number; a detail is named last: tatl get workout bench weight --sum"
    )]
    NoNumbers(String),
    #[error("those numbers are too big to work with")]
    TooBig,
    #[error("that is no longer there")]
    Gone,
    #[error("{0} is a section, not a piece")]
    Section(String),
    #[error("nothing can be put in {0}")]
    HoldsNothing(String),
    #[error("a detail can't be called {0}")]
    NoDetail(String),
    #[error("a drawing can't be changed here")]
    Drawing,
    #[error(
        "row {row} has {cells} {}, not {columns}",
        if *.cells == 1 { "cell" } else { "cells" }
    )]
    Row {
        row: usize,
        cells: usize,
        columns: usize,
    },
    #[error("row {0} has a \" that never ends")]
    Quote(usize),
    #[error("an error ended this change early; nothing was saved")]
    Dropped,
    #[error("Nothing to undo")]
    NothingToUndo,
    #[error("Nothing to redo")]
    NothingToRedo,
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy) => Error::Busy,
            Some(ErrorCode::DiskFull) => Error::Full,
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Error::Damaged,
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

/// `a, b and c`.
pub fn listed(names: &[String]) -> String {
    match names {
        [before @ .., last] if !before.is_empty() => format!("{} and {last}", before.join(", ")),
        _ => names.concat(),
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
