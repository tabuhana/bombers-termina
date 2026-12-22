use std::path::Path;

use redb::{Database, ReadableDatabase, TableDefinition};

use super::{Batch, Change, Store};
use crate::{Error, Result};

const ENTRIES: TableDefinition<&[u8], &[u8]> = TableDefinition::new("entries");

pub struct DiskStore {
    db: Database,
}

impl DiskStore {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Database::create(path).map_err(disk)?;
        let tx = db.begin_write().map_err(disk)?;
        tx.open_table(ENTRIES).map_err(disk)?;
        tx.commit().map_err(disk)?;
        Ok(Self { db })
    }
}

impl Store for DiskStore {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let tx = self.db.begin_read().map_err(disk)?;
        let table = tx.open_table(ENTRIES).map_err(disk)?;
        let value = table.get(key).map_err(disk)?;
        Ok(value.map(|value| value.value().to_vec()))
    }

    fn scan(&self, prefix: &[u8]) -> Result<Vec<Vec<u8>>> {
        let tx = self.db.begin_read().map_err(disk)?;
        let table = tx.open_table(ENTRIES).map_err(disk)?;
        let mut values = Vec::new();
        for entry in table.range(prefix..).map_err(disk)? {
            let (key, value) = entry.map_err(disk)?;
            if !key.value().starts_with(prefix) {
                break;
            }
            values.push(value.value().to_vec());
        }
        Ok(values)
    }

    fn write(&mut self, batch: Batch) -> Result<()> {
        let tx = self.db.begin_write().map_err(disk)?;
        {
            let mut table = tx.open_table(ENTRIES).map_err(disk)?;
            for change in batch.changes() {
                match change {
                    Change::Put { key, value } => {
                        table
                            .insert(key.as_slice(), value.as_slice())
                            .map_err(disk)?;
                    }
                    Change::Delete { key } => {
                        table.remove(key.as_slice()).map_err(disk)?;
                    }
                }
            }
        }
        tx.commit().map_err(disk)
    }
}

fn disk(error: impl Into<redb::Error>) -> Error {
    Error::Disk(error.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_store_contract() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = DiskStore::open(&dir.path().join("test.redb")).unwrap();
        super::super::contract::check(&mut store);
    }

    #[test]
    fn survives_closing_and_opening() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.redb");

        let mut store = DiskStore::open(&path).unwrap();
        let mut batch = Batch::default();
        batch.put(b"kept".to_vec(), b"yes".to_vec());
        store.write(batch).unwrap();
        drop(store);

        let store = DiskStore::open(&path).unwrap();
        assert_eq!(store.get(b"kept").unwrap(), Some(b"yes".to_vec()));
    }
}
