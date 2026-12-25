use std::io::Write;
use std::time::SystemTime;

use anyhow::Result;
use jiff::tz::TimeZone;
use termina_core::{Things, counted};

use crate::args::{Command, Shell};
use crate::{date, show};

const DAYS: usize = 7;

/// What the commands take from around them.
pub struct Env {
    /// None when not printing to a terminal.
    pub width: Option<usize>,
    pub zone: TimeZone,
    pub now: SystemTime,
}

pub fn run(command: Command, things: &mut Things, env: &Env, out: &mut impl Write) -> Result<()> {
    let today = show::day(env.now, &env.zone);
    let year = today.year();
    match command {
        Command::Write(words) => {
            let words = date::spelled(&words, today)?;
            show::written(out, &things.write(&words, env.now)?, year)?;
        }
        Command::View { path } if path.is_empty() => {
            show::top(out, env.width, &things.top()?, year)?;
        }
        Command::View { path } => show::trees(out, env.width, &things.view(&path)?, year)?,
        Command::Get { path, all, numbers } => match numbers.math() {
            Some(math) => {
                let worked = things.work_out(&path, all, math)?;
                writeln!(out, "{}", worked.value)?;
                left_out(worked.left_out);
            }
            None if all => show::cascade(out, &things.get_all(&path)?)?,
            None => {
                for value in things.get_under(&path)? {
                    writeln!(out, "{value}")?;
                }
            }
        },
        Command::Search { words } => {
            let query = date::sought(&words, today);
            show::found(out, env.width, &things.search(&query)?, year)?;
        }
        Command::Timeline { path, all } => timeline(things, env, out, &path, all)?,
        Command::Delete { path, recursive } => {
            show::deleted(out, &things.delete(&path, recursive, env.now)?)?;
        }
        Command::Move { words } => {
            show::moved(out, &things.move_thing(&words, env.now)?, year)?;
        }
        Command::Edit { words } => {
            let words = date::spelled(&words, today)?;
            show::edited(out, &things.edit(&words, env.now)?, year)?;
        }
        Command::Undo => show::undone(out, things.undo(env.now)?.as_ref(), year)?,
        Command::Redo => show::redone(out, things.redo(env.now)?.as_ref(), year)?,
        Command::Completion { shell } => completion(out, shell)?,
    }
    Ok(())
}

// Beside what is printed, so that a program reading the number gets only that.
fn left_out(pieces: usize) {
    if pieces > 0 {
        let not = if pieces == 1 {
            "isn't a number"
        } else {
            "aren't numbers"
        };
        eprintln!("Left out {} that {not}", counted(pieces));
    }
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
    let day_of = |at| show::day(at, &env.zone);
    let timeline = things.timeline(path, day_of, |day| {
        if last != Some(day) {
            last = Some(day);
            days += 1;
        }
        all || days <= DAYS
    })?;
    show::days(out, env.width, &timeline.entries)?;
    if timeline.older {
        show::older(out, path)?;
    }
    Ok(())
}

fn completion(out: &mut impl Write, shell: Shell) -> Result<()> {
    let (file, line) = match shell {
        Shell::Bash => ("~/.bashrc", "source <(COMPLETE=bash tatl)"),
        Shell::Zsh => ("~/.zshrc", "source <(COMPLETE=zsh tatl)"),
        Shell::Fish => ("~/.config/fish/config.fish", "COMPLETE=fish tatl | source"),
        Shell::Powershell => (
            "$PROFILE",
            r#"$env:COMPLETE = "powershell"; tatl | Out-String | Invoke-Expression; Remove-Item Env:\COMPLETE"#,
        ),
        Shell::Elvish => ("~/.elvish/rc.elv", "eval (E:COMPLETE=elvish tatl | slurp)"),
    };
    writeln!(
        out,
        "Add this line to {file}, then open a new terminal:\n{line}"
    )?;
    Ok(())
}
