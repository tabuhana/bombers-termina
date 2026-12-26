use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

use anyhow::Result;
use jiff::tz::TimeZone;
use termina_core::{Things, counted};

use crate::args::{As, Command, Shell};
use crate::import::import;
use crate::{data, date, show};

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
        Command::Get { path, all, form } => get(things, env, out, &path, all, form.typed())?,
        Command::Import { mut path } => {
            let file = path.pop().unwrap_or_default();
            let imported = import(things, &path, Path::new(&file), env.now)?;
            show::imported(out, &path, &imported)?;
        }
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

// What is left out is told beside what is printed, so that a program reading that
// gets only the data.
fn get(
    things: &Things,
    env: &Env,
    out: &mut impl Write,
    path: &[String],
    all: bool,
    form: Option<As>,
) -> Result<()> {
    let rows = || things.data(path, all, |at| show::day(at, &env.zone));
    match form {
        Some(As::Number(math)) => {
            let worked = things.work_out(path, all, math)?;
            writeln!(out, "{}", worked.value)?;
            match worked.left_out {
                0 => {}
                1 => eprintln!("Left out 1 piece that isn't a number"),
                pieces => eprintln!("Left out {} that aren't numbers", counted(pieces)),
            }
        }
        Some(As::Json) => data::json(out, &rows()?)?,
        Some(As::Csv) => match data::csv(out, &rows()?)? {
            0 => {}
            1 => eprintln!("Left out 1 section"),
            sections => eprintln!("Left out {sections} sections"),
        },
        None if all => show::cascade(out, &things.get_all(path)?)?,
        None => {
            for value in things.get_under(path)? {
                writeln!(out, "{value}")?;
            }
        }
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
