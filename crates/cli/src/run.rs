use std::io::Write;
use std::time::SystemTime;

use anyhow::Result;
use jiff::tz::TimeZone;
use termina_core::Things;

use crate::args::{Command, Shell};
use crate::show;

const DAYS: usize = 7;

/// What the commands take from around them.
pub struct Env {
    /// None when not printing to a terminal.
    pub width: Option<usize>,
    pub zone: TimeZone,
    pub now: SystemTime,
}

pub fn run(command: Command, things: &mut Things, env: &Env, out: &mut impl Write) -> Result<()> {
    match command {
        Command::Write(words) => show::written(out, &things.write(&words, env.now)?)?,
        Command::View { path } if path.is_empty() => show::top(out, env.width, &things.top()?)?,
        Command::View { path } => show::trees(out, env.width, &things.view(&path)?)?,
        Command::Get { path } => {
            for value in things.get_under(&path)? {
                writeln!(out, "{value}")?;
            }
        }
        Command::Search { words } => {
            show::found(out, env.width, &things.search(&words.join(" "))?)?;
        }
        Command::Timeline { path, all } => timeline(things, env, out, &path, all)?,
        Command::Delete { path, recursive } => {
            show::deleted(out, &things.delete(&path, recursive, env.now)?)?;
        }
        Command::Move { words } => show::moved(out, &things.move_thing(&words, env.now)?)?,
        Command::Edit { words } => show::edited(out, &things.edit(&words, env.now)?)?,
        Command::Undo => show::undone(out, things.undo(env.now)?.as_ref())?,
        Command::Redo => show::redone(out, things.redo(env.now)?.as_ref())?,
        Command::Completion { shell } => completion(out, shell)?,
    }
    Ok(())
}

fn timeline(
    things: &Things,
    env: &Env,
    out: &mut impl Write,
    path: &[String],
    all: bool,
) -> Result<()> {
    let mut days = 0;
    let mut last = None;
    let timeline = things.timeline(path, |at| {
        let day = show::day(at, &env.zone);
        if last != Some(day) {
            last = Some(day);
            days += 1;
        }
        all || days <= DAYS
    })?;
    show::days(out, env.width, &env.zone, &timeline.entries)?;
    if timeline.older {
        show::older(out, path)?;
    }
    Ok(())
}

fn completion(out: &mut impl Write, shell: Shell) -> Result<()> {
    let (file, line) = match shell {
        Shell::Bash => ("~/.bashrc", "source <(COMPLETE=bash bnb)"),
        Shell::Zsh => ("~/.zshrc", "source <(COMPLETE=zsh bnb)"),
        Shell::Fish => ("~/.config/fish/config.fish", "COMPLETE=fish bnb | source"),
        Shell::Powershell => (
            "$PROFILE",
            r#"$env:COMPLETE = "powershell"; bnb | Out-String | Invoke-Expression; Remove-Item Env:\COMPLETE"#,
        ),
        Shell::Elvish => ("~/.elvish/rc.elv", "eval (E:COMPLETE=elvish bnb | slurp)"),
    };
    writeln!(
        out,
        "Add this line to {file}, then open a new terminal:\n{line}"
    )?;
    Ok(())
}
