mod export;
mod notes;
mod page;
mod people;
mod search;
mod tags;

pub use export::NoteFile;
pub use page::{Page, Section};

use serde::Serialize;
use serde::de::DeserializeOwned;
use ulid::Generator;

use crate::store::Store;
use crate::{Error, Id, Result};

pub struct Notebook<S> {
    store: S,
    ids: Generator,
}

impl<S: Store> Notebook<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            ids: Generator::new(),
        }
    }

    fn new_id(&mut self) -> Result<Id> {
        Ok(self.ids.generate()?)
    }

    fn load<T: DeserializeOwned>(&self, key: &[u8]) -> Result<Option<T>> {
        self.store.get(key)?.map(|bytes| decode(&bytes)).transpose()
    }

    fn load_all<T: DeserializeOwned>(&self, prefix: &str) -> Result<Vec<T>> {
        self.store
            .scan(prefix.as_bytes())?
            .iter()
            .map(|bytes| decode(bytes))
            .collect()
    }

    fn load_listed<T: DeserializeOwned>(
        &self,
        index: &str,
        entry: fn(Id) -> Vec<u8>,
    ) -> Result<Vec<T>> {
        self.load_all::<Id>(index)?
            .into_iter()
            .map(|id| self.load(&entry(id))?.ok_or(Error::BrokenIndex))
            .collect()
    }
}

fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>> {
    Ok(postcard::to_allocvec(value)?)
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    Ok(postcard::from_bytes(bytes)?)
}

#[cfg(test)]
pub(crate) fn empty() -> Notebook<crate::store::MemoryStore> {
    Notebook::new(crate::store::MemoryStore::default())
}
