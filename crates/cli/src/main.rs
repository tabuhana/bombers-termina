mod args;
mod find;
mod run;
mod show;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use anyhow::Context;
use clap::Parser;
use termina_core::Notebook;
use termina_core::store::DiskStore;

fn main() -> anyhow::Result<()> {
    let args = args::Args::parse();
    let mut notebook = Notebook::open(DiskStore::open(&notebook_path()?)?)?;
    run::run(args.command, &mut notebook, &mut std::io::stdout().lock())
}

fn notebook_path() -> anyhow::Result<PathBuf> {
    let folder = match std::env::var_os("BOMBERS_HOME") {
        Some(folder) => PathBuf::from(folder),
        None => dirs::data_dir()
            .context("this machine has no data folder")?
            .join("termina"),
    };
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("could not make {}", folder.display()))?;
    Ok(folder.join("notebook.redb"))
}
