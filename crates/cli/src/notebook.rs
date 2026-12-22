use std::path::PathBuf;

use anyhow::{Context, Result};
use termina_core::Notebook;
use termina_core::store::DiskStore;

pub fn open() -> Result<Notebook<DiskStore>> {
    Ok(Notebook::open(DiskStore::open(&path()?)?)?)
}

fn path() -> Result<PathBuf> {
    let folder = match std::env::var_os("BNB_HOME") {
        Some(folder) => PathBuf::from(folder),
        None => dirs::data_dir()
            .context("this machine has no data folder")?
            .join("termina"),
    };
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("could not make {}", folder.display()))?;
    Ok(folder.join("notebook.redb"))
}
