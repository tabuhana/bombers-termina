mod args;
mod complete;
mod data;
mod date;
mod file;
mod import;
mod run;
mod show;
#[cfg(test)]
mod tests;

use std::time::SystemTime;

use clap_complete::CompleteEnv;
use jiff::tz::TimeZone;
use terminal_size::{Width, terminal_size};

fn main() -> anyhow::Result<()> {
    let index = std::env::var("_CLAP_COMPLETE_INDEX")
        .ok()
        .and_then(|index| index.parse().ok());
    let before = complete::words_before(std::env::args_os(), index);
    // Answers a Tab press and exits, so it has to come before anything prints.
    CompleteEnv::with_factory(move || complete::command(complete::completer(before.clone())))
        .complete();

    // Help, version and usage errors print and exit here, before the file opens.
    let command = args::parse(std::env::args_os()).unwrap_or_else(|error| error.exit());
    let env = run::Env {
        width: terminal_size().map(|(Width(width), _)| usize::from(width)),
        zone: TimeZone::system(),
        now: SystemTime::now(),
    };
    let mut things = file::open()?;
    run::run(command, &mut things, &env, &mut std::io::stdout().lock())
}
