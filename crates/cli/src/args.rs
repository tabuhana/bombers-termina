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
    AddNote(AddNote),
    /// Change a note, found by its id
    EditNote(EditNote),
    /// Delete a note, found by its id
    DeleteNote { note: String },
    /// Add someone to your notebook
    AddPerson { name: String },
    /// Rename someone, found by name or id
    RenamePerson { person: String, name: String },
    /// Delete someone, found by name or id; their notes stay
    DeletePerson { person: String },
    /// List everyone
    ListPeople,
    /// List every tag
    ListTags,
    /// Rename a tag, or merge it into one that already has the new name
    RenameTag { from: String, to: String },
    /// Delete a tag; its notes stay
    DeleteTag { name: String },
    /// Show every note with a tag
    SearchTag { name: String },
    /// Find notes by words, people and tags
    SearchWord { words: Vec<String> },
    /// Write every note into an empty folder as a Markdown file
    Export { folder: PathBuf },
    /// Show a person's page: bombers Sam
    #[command(external_subcommand)]
    Person(Vec<String>),
}

#[derive(clap::Args)]
pub struct AddNote {
    pub text: String,
    #[arg(long)]
    pub title: Option<String>,
    /// Someone the note is about, by name or id (repeat for more)
    #[arg(short, long = "person")]
    pub people: Vec<String>,
    /// A tag for the note (repeat for more)
    #[arg(short, long = "tag")]
    pub tags: Vec<String>,
}

#[derive(clap::Args)]
pub struct EditNote {
    pub note: String,
    /// The note's new text
    pub text: Option<String>,
    #[arg(long)]
    pub title: Option<String>,
    /// Take the title off
    #[arg(long, conflicts_with = "title")]
    pub no_title: bool,
    /// Add someone, by name or id
    #[arg(short, long = "person")]
    pub people: Vec<String>,
    /// Take someone off, by name or id
    #[arg(long = "drop-person")]
    pub drop_people: Vec<String>,
    /// Add a tag
    #[arg(short, long = "tag")]
    pub tags: Vec<String>,
    /// Take a tag off
    #[arg(long = "drop-tag")]
    pub drop_tags: Vec<String>,
}
