use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use termina_core::Things;

pub fn open() -> Result<Things> {
    let folder = match std::env::var_os("TATL_HOME") {
        Some(folder) => PathBuf::from(folder),
        None => dirs::data_dir()
            .context("this machine has no data folder")?
            .join("termina"),
    };
    open_in(&folder)
}

pub fn open_in(folder: &Path) -> Result<Things> {
    std::fs::create_dir_all(folder)
        .with_context(|| format!("could not make {}", folder.display()))?;
    Ok(Things::open(&folder.join("termina.db"))?)
}
