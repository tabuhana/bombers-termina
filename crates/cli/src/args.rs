use std::ffi::OsString;

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "bnb",
    version,
    arg_required_else_help = true,
    disable_help_subcommand = true,
    after_help = "A + between paths writes in both, or links two sections: bnb biology + gardening\n\n\
                  Use \"bnb <command> --help\" for more about a command."
)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Look at what is under a path
    View { path: Vec<String> },
    /// Just the data directly under a path
    Get {
        #[arg(required = true)]
        path: Vec<String>,
    },
    /// Find by a word, and see where it lives
    Search {
        #[arg(required = true)]
        words: Vec<String>,
    },
    /// What you wrote, in the order it came in
    Timeline {
        path: Vec<String>,
        /// Every day, not only the latest 7
        #[arg(long)]
        all: bool,
    },
    /// Take a thing out of a place, or a link away: bnb delete biology + gardening
    Delete {
        #[arg(required = true)]
        path: Vec<String>,
        /// A section and everything in it
        #[arg(short, long)]
        recursive: bool,
    },
    /// Move a thing: what, then "to", then where
    Move { words: Vec<String> },
    /// Reword or rename: what, then the new text
    Edit {
        // The new text may start with a dash.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        words: Vec<String>,
    },
    /// Take back the last change
    Undo,
    /// Do again what undo took back
    Redo,
    /// Set up Tab completion for your shell (once)
    Completion { shell: Shell },
    #[command(external_subcommand)]
    Write(Vec<String>),
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
    Elvish,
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
    let command = Args::command()
        .override_usage("bnb <PATH>... <VALUE>\n       bnb <COMMAND>")
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(help)
        .arg(version);
    under_flags(command)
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

pub fn parse<I>(words: I) -> Result<Command, clap::Error>
where
    I: IntoIterator,
    I::Item: Into<OsString> + Clone,
{
    let matches = command().try_get_matches_from(words)?;
    Ok(Args::from_arg_matches(&matches)?.command)
}
