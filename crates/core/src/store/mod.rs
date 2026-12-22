mod disk;
mod memory;

pub use disk::DiskStore;
pub use memory::MemoryStore;

use crate::Result;

pub trait Store {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>>;

    fn scan(&self, prefix: &[u8]) -> Result<Vec<Vec<u8>>>;

    fn write(&mut self, batch: Batch) -> Result<()>;
}

pub enum Change {
    Put { key: Vec<u8>, value: Vec<u8> },
    Delete { key: Vec<u8> },
}

#[derive(Default)]
pub struct Batch {
    changes: Vec<Change>,
}

impl Batch {
    pub fn put(&mut self, key: Vec<u8>, value: Vec<u8>) {
        self.changes.push(Change::Put { key, value });
    }

    pub fn delete(&mut self, key: Vec<u8>) {
        self.changes.push(Change::Delete { key });
    }

    pub fn staged(&self) -> &[Change] {
        &self.changes
    }

    pub fn changes(self) -> Vec<Change> {
        self.changes
    }
}

#[cfg(test)]
pub(crate) mod contract {
    use super::*;

    pub fn check(store: &mut impl Store) {
        let mut batch = Batch::default();
        batch.put(b"a/1".to_vec(), b"one".to_vec());
        batch.put(b"a/2".to_vec(), b"two".to_vec());
        batch.put(b"b/1".to_vec(), b"other".to_vec());
        store.write(batch).unwrap();

        assert_eq!(store.get(b"a/1").unwrap(), Some(b"one".to_vec()));
        assert_eq!(store.get(b"a/3").unwrap(), None);
        assert_eq!(
            store.scan(b"a/").unwrap(),
            vec![b"one".to_vec(), b"two".to_vec()]
        );

        let mut batch = Batch::default();
        batch.delete(b"a/1".to_vec());
        batch.put(b"a/1".to_vec(), b"again".to_vec());
        batch.delete(b"a/2".to_vec());
        store.write(batch).unwrap();

        assert_eq!(store.scan(b"a/").unwrap(), vec![b"again".to_vec()]);
    }
}
