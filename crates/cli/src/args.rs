use std::borrow::Cow;
use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use clap_complete::engine::ArgValueCompleter;
use termina_core::{Error, handle, is_reserved};

use crate::candidates;

#[derive(Parser)]
#[command(
    name = "bnb",
    version,
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true,
    arg_required_else_help = true,
    after_help = "Use \"bnb <command> --help\" for more about a command."
)]
pub struct Args {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[command(flatten)]
    pub note: Option<NoteArgs>,
}

impl Args {
    /// The command that was asked for; a note on its own is `create`.
    pub fn into_command(self) -> Result<Command> {
        if let Some(command) = self.command {
            return Ok(command);
        }
        let note = self.note.context("a note needs its text")?;
        if let Some(word) = &note.text
            && is_reserved(word)
        {
            bail!("{word} is a word bnb uses; to make a note of it: bnb create \"{word}\"");
        }
        Ok(Command::Create(Create { other: None, note }))
    }
}

/// The commands as `bnb` shows and reads them.
pub fn command() -> clap::Command {
    // clap's own help and version flags can't be renamed or put under a heading.
    let help = Arg::new("help")
        .short('h')
        .long("help")
        .action(ArgAction::Help)
        .global(true)
        .help("Print help");
    let version = Arg::new("version")
        .short('v')
        .long("version")
        .action(ArgAction::Version)
        .help("Print version");
    let mut command = Args::command()
        .override_usage("bnb <COMMAND>")
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(help)
        .arg(version);
    // The shorthand works but isn't advertised.
    for id in ["text", "title", "kind", "pages", "tags"] {
        command = command.mut_arg(id, |arg| arg.hide(true));
    }
    under_flags(command)
}

/// The commands as Tab completion reads them.
pub fn for_completion() -> clap::Command {
    // The kind after `list` or `search` is an external subcommand, which can't
    // be handed the typed word; an argument in its place can.
    command()
        .mut_subcommand("list", kind_slot)
        .mut_subcommand("search", kind_slot)
}

fn kind_slot(command: clap::Command) -> clap::Command {
    command.arg(Arg::new("of-kind").add(ArgValueCompleter::new(candidates::kinds)))
}

fn under_flags(command: clap::Command) -> clap::Command {
    command
        .mut_args(|arg| {
            if arg.is_positional() {
                arg
            } else {
                arg.help_heading("Flags")
            }
        })
        .mut_subcommands(under_flags)
}

pub fn parse<I>(words: I) -> Result<Args>
where
    I: IntoIterator,
    I::Item: Into<OsString>,
{
    let words: Vec<OsString> = words.into_iter().map(Into::into).collect();
    if let Some(message) = mistyped(&words) {
        bail!(message);
    }
    let matches = command().try_get_matches_from(words)?;
    Ok(Args::from_arg_matches(&matches)?)
}

// Left to clap, these are reported as a clash with the hidden note text.
fn mistyped(words: &[OsString]) -> Option<String> {
    let words: Vec<_> = words
        .get(1..)?
        .iter()
        .map(|word| word.to_string_lossy())
        .collect();
    let first = words.first()?;
    let mut commands = command();
    // `help` is only there once built.
    commands.build();
    if commands.find_subcommand(&**first).is_some() {
        return None;
    }
    let loose = loose_words(&words);
    if loose.len() < 2 {
        return None;
    }
    if first == "kind" {
        let name = handle(&loose[1..].join(" "));
        let then = if name.is_empty() {
            Error::NoKindName.to_string()
        } else {
            format!("to make a kind: bnb create kind \"{name}\"")
        };
        return Some(format!("no command called kind; {then}"));
    }
    let text = loose.join(" ");
    Some(format!("put a note with spaces in quotes: bnb \"{text}\""))
}

// The words that are neither a flag nor a flag's value.
fn loose_words<'a>(words: &'a [Cow<'_, str>]) -> Vec<&'a str> {
    let mut loose = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if !word.starts_with('-') {
            loose.push(&**word);
            continue;
        }
        let takes_next = match word.strip_prefix("--") {
            Some(long) => !long.is_empty() && !long.contains('='),
            None => word.len() == 2,
        };
        if takes_next {
            words.next();
        }
    }
    loose
}

#[derive(Subcommand)]
pub enum Command {
    /// Write a note, or make a kind
    Create(Create),
    /// Change a note, found by name or id
    Edit(Edit),
    /// Delete a note, a tag or a kind
    Delete(Delete),
    /// Rename a note, a tag or a kind
    Rename(Rename),
    /// Show a note and everything on its page
    View {
        #[arg(add = ArgValueCompleter::new(candidates::notes))]
        note: String,
    },
    /// What changed lately, or every version of one note
    History {
        #[arg(add = ArgValueCompleter::new(candidates::notes))]
        note: Option<String>,
    },
    /// List the whole notebook, or tags, kinds, or the notes of a kind
    List(ListArgs),
    /// Find notes by tag, by words, or within a kind
    #[command(subcommand, disable_help_subcommand = true)]
    Search(Search),
    /// Write every note into an empty folder as a Markdown file
    Export { folder: PathBuf },
    /// Set up Tab completion for your shell (once)
    Completion { shell: Shell },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
    Elvish,
}

#[derive(clap::Args)]
#[command(
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true,
    disable_help_subcommand = true
)]
pub struct Create {
    #[command(subcommand)]
    pub other: Option<CreateOther>,
    #[command(flatten)]
    pub note: NoteArgs,
}

#[derive(clap::Args)]
pub struct NoteArgs {
    /// The note's text
    #[arg(required = true)]
    pub text: Option<String>,
    #[arg(long)]
    pub title: Option<String>,
    /// What kind of note it is
    #[arg(short, long, add = ArgValueCompleter::new(candidates::kinds))]
    pub kind: Option<String>,
    /// A note whose page this goes on, by name or id (repeat for more)
    #[arg(short, long = "page", add = ArgValueCompleter::new(candidates::notes))]
    pub pages: Vec<String>,
    /// A tag for the note (repeat for more)
    #[arg(short, long = "tag", add = ArgValueCompleter::new(candidates::tags))]
    pub tags: Vec<String>,
}

#[derive(Subcommand)]
pub enum CreateOther {
    /// Make a new kind of note
    Kind { name: String },
}

#[derive(clap::Args)]
pub struct Edit {
    /// The note, by name or id
    #[arg(add = ArgValueCompleter::new(candidates::notes))]
    pub note: String,
    /// The note's new text
    pub text: Option<String>,
    #[arg(long)]
    pub title: Option<String>,
    /// Take the title off
    #[arg(long, conflicts_with = "title")]
    pub no_title: bool,
    /// Set what kind of note it is
    #[arg(short, long, add = ArgValueCompleter::new(candidates::kinds))]
    pub kind: Option<String>,
    /// Take the kind off
    #[arg(long, conflicts_with = "kind")]
    pub no_kind: bool,
    /// Put it on a page, by name or id
    #[arg(short, long = "page", add = ArgValueCompleter::new(candidates::notes))]
    pub pages: Vec<String>,
    /// Take it off a page, by name or id
    #[arg(long = "drop-page", add = ArgValueCompleter::new(candidates::notes))]
    pub drop_pages: Vec<String>,
    /// Add a tag
    #[arg(short, long = "tag", add = ArgValueCompleter::new(candidates::tags))]
    pub tags: Vec<String>,
    /// Take a tag off
    #[arg(long = "drop-tag", add = ArgValueCompleter::new(candidates::tags))]
    pub drop_tags: Vec<String>,
}

#[derive(clap::Args)]
#[command(
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true,
    disable_help_subcommand = true
)]
pub struct Delete {
    #[command(subcommand)]
    pub other: Option<DeleteOther>,
    /// The note, by name or id
    #[arg(required = true, add = ArgValueCompleter::new(candidates::notes))]
    pub note: Option<String>,
}

#[derive(Subcommand)]
pub enum DeleteOther {
    /// Delete a tag; its notes stay
    Tag {
        #[arg(add = ArgValueCompleter::new(candidates::tags))]
        name: String,
    },
    /// Delete a kind; its notes stay
    Kind {
        #[arg(add = ArgValueCompleter::new(candidates::kinds))]
        name: String,
    },
}

#[derive(clap::Args)]
#[command(
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true,
    disable_help_subcommand = true
)]
pub struct Rename {
    #[command(subcommand)]
    pub other: Option<RenameOther>,
    /// The note, by name or id
    #[arg(required = true, add = ArgValueCompleter::new(candidates::notes))]
    pub note: Option<String>,
    /// Its new name
    #[arg(required = true)]
    pub name: Option<String>,
}

#[derive(Subcommand)]
pub enum RenameOther {
    /// Rename a tag, or merge it into one that already has the new name
    Tag {
        #[arg(add = ArgValueCompleter::new(candidates::tags))]
        from: String,
        to: String,
    },
    /// Rename a kind
    Kind {
        #[arg(add = ArgValueCompleter::new(candidates::kinds))]
        from: String,
        to: String,
    },
}

#[derive(clap::Args)]
#[command(disable_help_subcommand = true)]
pub struct ListArgs {
    #[command(subcommand)]
    pub what: Option<List>,
}

#[derive(Subcommand)]
pub enum List {
    /// Every tag
    Tags,
    /// Every kind
    Kinds,
    /// The notes of a kind: bnb list person
    #[command(external_subcommand)]
    Kind(Vec<String>),
}

#[derive(Subcommand)]
pub enum Search {
    /// Every note with a tag
    Tag {
        #[arg(add = ArgValueCompleter::new(candidates::tags))]
        name: String,
    },
    /// Notes found by their words, pages and tags
    Word { words: Vec<String> },
    /// Notes of one kind: bnb search person sam
    #[command(external_subcommand)]
    Kind(Vec<String>),
}
