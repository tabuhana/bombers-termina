#![forbid(unsafe_code)]

mod error;
mod keys;
mod model;
mod names;
mod notebook;
mod record;
pub mod store;

pub use error::{Error, Result};
pub use model::{Change, Id, Kind, NewNote, Note, Tag, Version, What};
pub use names::{handle, is_reserved, short_id};
pub use notebook::{NoteFile, Notebook, Outline, Page, Section};
