#![forbid(unsafe_code)]

mod error;
mod keys;
mod model;
mod names;
mod notebook;
pub mod store;

pub use error::{Error, Result};
pub use model::{Id, NewNote, Note, Person, Tag};
pub use notebook::{NoteFile, Notebook, Page, Section};
