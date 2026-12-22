#![forbid(unsafe_code)]

mod error;
mod keys;
mod model;
mod names;
mod notebook;
mod record;
pub mod store;

pub use error::{Error, Result};
pub use model::{Id, NewNote, Note, Person, Tag};
pub use names::short_id;
pub use notebook::{NoteFile, Notebook, Page, Section};
