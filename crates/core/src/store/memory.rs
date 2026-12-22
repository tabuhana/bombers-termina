use std::collections::BTreeMap;

use super::{Batch, Change, Store};
use crate::Result;

#[derive(Default)]
pub struct MemoryStore {
    entries: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Store for MemoryStore {
    fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.entries.get(key).cloned())
    }

    fn scan(&self, prefix: &[u8]) -> Result<Vec<Vec<u8>>> {
        Ok(self
            .entries
            .range(prefix.to_vec()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(_, value)| value.clone())
            .collect())
    }

    fn write(&mut self, batch: Batch) -> Result<()> {
        for change in batch.changes() {
            match change {
                Change::Put { key, value } => self.entries.insert(key, value),
                Change::Delete { key } => self.entries.remove(&key),
            };
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_store_contract() {
        super::super::contract::check(&mut MemoryStore::default());
    }
}
