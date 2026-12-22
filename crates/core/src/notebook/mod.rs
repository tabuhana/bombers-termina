mod export;
mod history;
mod kinds;
mod migrate;
mod notes;
mod outline;
mod page;
mod search;
mod tags;

pub use export::NoteFile;
pub use outline::Outline;
pub use page::{Page, Section};

use ulid::Generator;

use crate::record::{Record, decode_record, decode_value};
use crate::store::Store;
use crate::{Error, Id, Result};

pub struct Notebook<S> {
    store: S,
    ids: Generator,
}

impl<S: Store> Notebook<S> {
    pub fn open(store: S) -> Result<Self> {
        let mut notebook = Self {
            store,
            ids: Generator::new(),
        };
        notebook.migrate()?;
        Ok(notebook)
    }

    fn new_id(&mut self) -> Result<Id> {
        Ok(self.ids.generate()?)
    }

    fn load<T: Record>(&self, key: &[u8]) -> Result<Option<T>> {
        self.store
            .get(key)?
            .map(|bytes| decode_record(&bytes))
            .transpose()
    }

    fn load_all<T: Record>(&self, prefix: &str) -> Result<Vec<T>> {
        self.store
            .scan(prefix.as_bytes())?
            .iter()
            .map(|bytes| decode_record(bytes))
            .collect()
    }

    fn ids(&self, index: &str) -> Result<Vec<Id>> {
        self.store
            .scan(index.as_bytes())?
            .iter()
            .map(|bytes| decode_value(bytes))
            .collect()
    }

    fn load_listed<T: Record>(&self, index: &str, entry: fn(Id) -> Vec<u8>) -> Result<Vec<T>> {
        self.ids(index)?
            .into_iter()
            .map(|id| self.load(&entry(id))?.ok_or(Error::BrokenIndex))
            .collect()
    }

    fn ids_by_short(&self, short: &str, index: fn(&str) -> String) -> Result<Vec<Id>> {
        if short.len() < 4 || !short.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Ok(Vec::new());
        }
        self.ids(&index(short))
    }
}

#[cfg(test)]
impl<S> Notebook<S> {
    pub(crate) fn store(&self) -> &S {
        &self.store
    }
}

#[cfg(test)]
pub(crate) fn empty() -> Notebook<crate::store::MemoryStore> {
    Notebook::open(crate::store::MemoryStore::default()).unwrap()
}
