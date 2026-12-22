use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "bombers")]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Write a note
    Add {
        text: String,
        #[arg(long)]
        title: Option<String>,
        /// Someone the note is about (repeat for more)
        #[arg(short, long = "person")]
        people: Vec<String>,
        /// A tag for the note (repeat for more)
        #[arg(short, long = "tag")]
        tags: Vec<String>,
    },
    /// Add someone to your notebook
    AddPerson { name: String },
    /// List everyone
    ListPeople,
    /// Show every note with a tag
    SearchTag { name: String },
    /// List every tag
    ListTags,
    /// Rename a tag, or merge it into one that already has the new name
    RenameTag { from: String, to: String },
    /// Find notes by words, people and tags
    SearchWord { words: Vec<String> },
    /// Write every note into an empty folder as a Markdown file
    Export { folder: PathBuf },
    /// Show a person's page: bombers Sam
    #[command(external_subcommand)]
    Person(Vec<String>),
}
