use std::ffi::OsString;

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use termina_core::Math;

// Written out, so that each way to use a command has a line. The marks are bold
// and underlined, as clap's own headings are.
const HELP: &str = "\
\x1b[1;4mUsage:\x1b[0m
  tatl <PATH> <VALUE>              Write something
  tatl <PATH> <VALUE> <DATE>       Write it on a day
  tatl <PATH> + <PATH> <VALUE>     Write it in both places
  tatl <PATH> + <PATH>             Link two sections

\x1b[1;4mCommands:\x1b[0m
  tatl view [PATH]                 Look at what is in a section
  tatl get <PATH>                  Just the text in it
  tatl get <PATH> --all            And all that is under it
  tatl get <PATH> --sum            Add up its numbers; also --avg, --min, --max
  tatl get <PATH> --json           As JSON, for other programs
  tatl get <PATH> --csv            As CSV, for a spreadsheet
  tatl import <PATH> <FILE>        Write what is in a CSV, JSON or text file
  tatl search <WORDS>              Find something by its words
  tatl timeline [PATH]             What you wrote, newest first
  tatl edit <PATH> <ID> <VALUE>    Reword something
  tatl edit <PATH> <ID> <DATE>     Set the day it happened
  tatl edit <PATH> <NAME>          Rename a section
  tatl move <PATH> [ID] to <PATH>  Move something
  tatl delete <PATH> <ID>          Delete something
  tatl delete <PATH> -r            Delete a section and all in it
  tatl delete <PATH> + <PATH>      Unlink two sections
  tatl undo                        Take back the last change
  tatl redo                        Do again what undo took back
  tatl completion <SHELL>          Set up Tab completion

\x1b[1;4mDates:\x1b[0m
  @dec12                           A day of this year
  @now, @today                     Today
  @yesterday, @tomorrow            The day before or after
  @mon to @sun                     The next one, never today
  @lastmon to @lastsun             The last one, never today
  date=2026-12-12                  Any day

\x1b[1;4mFlags:\x1b[0m
  -h, --help                       Print help, also after a command
  -v, --version                    Print version
";

#[derive(Parser)]
#[command(
    name = "tatl",
    version,
    arg_required_else_help = true,
    disable_help_subcommand = true,
    override_help = HELP
)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Look at what is in a section, or at everything at the top
    #[command(override_usage = "tatl view [PATH]")]
    View {
        #[arg(hide = true)]
        path: Vec<String>,
    },
    /// Just the text in a section
    #[command(override_usage = "tatl get <PATH> [--all] [--sum|--avg|--min|--max|--json|--csv]")]
    Get {
        #[arg(required = true, hide = true)]
        path: Vec<String>,
        /// All that is under it, not only the first level
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        form: Form,
    },
    /// Write what is in a CSV, JSON or text file, all of it or nothing
    #[command(override_usage = "tatl import <PATH> <FILE>")]
    Import {
        // The file is the last of them.
        #[arg(required = true, num_args = 2.., value_names = ["PATH", "FILE"], hide = true)]
        path: Vec<String>,
    },
    /// Find something by its words, and see where it is
    #[command(override_usage = "tatl search <WORDS>")]
    Search {
        #[arg(required = true, hide = true)]
        words: Vec<String>,
    },
    /// What you wrote, newest first
    #[command(override_usage = "tatl timeline [PATH] [--all]")]
    Timeline {
        #[arg(hide = true)]
        path: Vec<String>,
        /// Every day, not only the latest 7
        #[arg(long)]
        all: bool,
    },
    /// Delete something, or unlink two sections
    #[command(
        override_usage = "tatl delete <PATH> <ID>\n       tatl delete <PATH> -r\n       tatl delete <PATH> + <PATH>"
    )]
    Delete {
        #[arg(required = true, hide = true)]
        path: Vec<String>,
        /// A section and all in it
        #[arg(short, long)]
        recursive: bool,
    },
    /// Move something to another place; `to top` puts it at the top
    #[command(override_usage = "tatl move <PATH> [ID] to <PATH>")]
    Move {
        #[arg(hide = true)]
        words: Vec<String>,
    },
    /// Reword something, or rename a section
    #[command(
        override_usage = "tatl edit <PATH> <ID> <VALUE>\n       tatl edit <PATH> <ID> <DATE>\n       tatl edit <PATH> <NAME>"
    )]
    Edit {
        // The new text may start with a dash.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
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

#[derive(clap::Args)]
#[group(multiple = false)]
pub struct Form {
    /// Its numbers added up
    #[arg(long)]
    sum: bool,
    /// The average of its numbers
    #[arg(long)]
    avg: bool,
    /// The lowest of its numbers
    #[arg(long)]
    min: bool,
    /// The highest of its numbers
    #[arg(long)]
    max: bool,
    /// As JSON, for other programs
    #[arg(long)]
    json: bool,
    /// As CSV, for a spreadsheet: a column for each detail
    #[arg(long)]
    csv: bool,
}

/// What `get` gives instead of plain text.
#[derive(Clone, Copy)]
pub enum As {
    Number(Math),
    Json,
    Csv,
}

impl Form {
    pub fn typed(&self) -> Option<As> {
        [
            (self.sum, As::Number(Math::Sum)),
            (self.avg, As::Number(Math::Avg)),
            (self.min, As::Number(Math::Min)),
            (self.max, As::Number(Math::Max)),
            (self.json, As::Json),
            (self.csv, As::Csv),
        ]
        .into_iter()
        .find_map(|(typed, form)| typed.then_some(form))
    }
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
    Elvish,
}

/// The commands as `tatl` shows and reads them.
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
        .override_usage("tatl <PATH>... <VALUE>\n       tatl <COMMAND>")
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
