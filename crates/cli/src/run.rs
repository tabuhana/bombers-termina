use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use termina_core::store::Store;
use termina_core::{NewNote, Note, Notebook, handle, short_id};

use crate::args::{
    Command, Create, CreateOther, Delete, DeleteOther, Edit, List, ListArgs, Rename, RenameOther,
    Search, Shell,
};
use crate::find::{one_kind, one_note, one_note_ever, one_tag};
use crate::show;

const RECENT: usize = 20;

pub fn run<S: Store>(
    command: Command,
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
) -> Result<()> {
    match command {
        Command::Create(args) => create(notebook, out, args)?,
        Command::Edit(args) => edit(notebook, out, args)?,
        Command::Delete(args) => delete(notebook, out, args)?,
        Command::Rename(args) => rename(notebook, out, args)?,
        Command::View { note } => {
            let note = one_note(notebook, &note)?;
            show::page(notebook, out, &notebook.page(note.id)?)?;
        }
        Command::History { note } => history(notebook, out, note.as_deref())?,
        Command::List(args) => list(notebook, out, args)?,
        Command::Search(args) => search(notebook, out, args)?,
        Command::Export { folder } => export(notebook, out, &folder)?,
        Command::Completion { shell } => completion(out, shell)?,
    }
    Ok(())
}

fn create<S: Store>(
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
    create: Create,
) -> Result<()> {
    if let Some(CreateOther::Kind { name }) = create.other {
        let kind = notebook.add_kind(&name)?;
        writeln!(out, "Added the kind {}", kind.name)?;
        return Ok(());
    }

    let new = create.note;
    let kind = match &new.kind {
        Some(name) => Some(one_kind(notebook, name)?.id),
        None => None,
    };
    let mut pages = Vec::new();
    for name in &new.pages {
        pages.push(one_note(notebook, name)?.id);
    }
    let fresh = new_tags(notebook, &new.tags)?;
    let note = notebook.add_note(NewNote {
        title: new.title,
        body: new.text.context("a note needs its text")?,
        kind,
        pages,
        tags: new.tags,
    })?;
    // The name shows at once when a mistyped command became a note.
    writeln!(out, "Saved \"{}\"  {}", note.name(), short_id(note.id))?;
    say_new_tags(out, &fresh)
}

fn edit<S: Store>(notebook: &mut Notebook<S>, out: &mut impl Write, edit: Edit) -> Result<()> {
    let note = one_note(notebook, &edit.note)?;

    let kind = if edit.no_kind {
        None
    } else {
        match &edit.kind {
            Some(name) => Some(one_kind(notebook, name)?.id),
            None => note.kind,
        }
    };

    let mut pages = note.pages.clone();
    for name in &edit.pages {
        pages.insert(one_note(notebook, name)?.id);
    }
    for name in &edit.drop_pages {
        pages.remove(&one_note(notebook, name)?.id);
    }

    let mut tag_ids = note.tags.clone();
    for name in &edit.drop_tags {
        tag_ids.remove(&one_tag(notebook, name)?.id);
    }
    let mut tags = Vec::new();
    for id in tag_ids {
        let tag = notebook
            .tag(id)?
            .context("a note has a tag that isn't there")?;
        tags.push(tag.name);
    }
    let fresh = new_tags(notebook, &edit.tags)?;
    tags.extend(edit.tags);

    let title = if edit.no_title {
        None
    } else {
        edit.title.or(note.title)
    };
    let note = notebook.edit_note(
        note.id,
        NewNote {
            title,
            body: edit.text.unwrap_or(note.body),
            kind,
            pages: pages.into_iter().collect(),
            tags,
        },
    )?;
    writeln!(out, "Saved {}", short_id(note.id))?;
    say_new_tags(out, &fresh)
}

fn delete<S: Store>(
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
    delete: Delete,
) -> Result<()> {
    match delete.other {
        Some(DeleteOther::Tag { name }) => {
            let tag = one_tag(notebook, &name)?;
            notebook.delete_tag(tag.id)?;
            writeln!(out, "Deleted the tag {}; its notes stay", tag.name)?;
        }
        Some(DeleteOther::Kind { name }) => {
            let kind = one_kind(notebook, &name)?;
            notebook.delete_kind(kind.id)?;
            writeln!(out, "Deleted the kind {}; its notes stay", kind.name)?;
        }
        None => {
            let note = one_note(notebook, &delete.note.context("which note?")?)?;
            notebook.delete_note(note.id)?;
            writeln!(out, "Deleted: {}", note.name())?;
        }
    }
    Ok(())
}

fn rename<S: Store>(
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
    rename: Rename,
) -> Result<()> {
    match rename.other {
        Some(RenameOther::Tag { from, to }) => {
            let tag = one_tag(notebook, &from)?;
            let kept = notebook.rename_tag(tag.id, &to)?;
            let done = if kept.id == tag.id {
                "Renamed"
            } else {
                "Merged"
            };
            writeln!(out, "{done} {} into {}", tag.name, kept.name)?;
        }
        Some(RenameOther::Kind { from, to }) => {
            let before = one_kind(notebook, &from)?;
            let after = notebook.rename_kind(before.id, &to)?;
            writeln!(out, "Renamed the kind {} to {}", before.name, after.name)?;
        }
        None => {
            let before = one_note(notebook, &rename.note.context("which note?")?)?;
            let name = rename.name.context("what should it be called?")?;
            let after = notebook.rename_note(before.id, &name)?;
            writeln!(out, "Renamed {} to {}", before.name(), after.name())?;
        }
    }
    Ok(())
}

fn history<S: Store>(
    notebook: &Notebook<S>,
    out: &mut impl Write,
    note: Option<&str>,
) -> Result<()> {
    match note {
        Some(typed) => {
            let id = one_note_ever(notebook, typed)?;
            show::versions(notebook, out, &notebook.history_of(id)?)
        }
        None => show::changes(out, &notebook.recent_changes(RECENT)?),
    }
}

fn list<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, list: ListArgs) -> Result<()> {
    let Some(what) = list.what else {
        return show::outline(notebook, out, &notebook.outline()?);
    };
    match what {
        List::Tags => {
            for tag in notebook.tags()? {
                writeln!(out, "{}", tag.name)?;
            }
        }
        List::Kinds => {
            for kind in notebook.kinds()? {
                writeln!(out, "{}", kind.name)?;
            }
        }
        List::Kind(words) => {
            let kind = one_kind(notebook, &words.join(" "))?;
            show::names(out, &notebook.notes_of_kind(kind.id)?)?;
        }
    }
    Ok(())
}

fn search<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, search: Search) -> Result<()> {
    match search {
        Search::Tag { name } => {
            let tag = one_tag(notebook, &name)?;
            writeln!(out, "{}", tag.name)?;
            found(notebook, out, &notebook.notes_tagged(tag.id)?)?;
        }
        Search::Word { words } => {
            found(notebook, out, &notebook.search(&words.join(" "))?)?;
        }
        Search::Kind(words) => {
            let (kind, words) = words.split_first().context("which kind?")?;
            let kind = one_kind(notebook, kind)?;
            found(
                notebook,
                out,
                &notebook.search_kind(kind.id, &words.join(" "))?,
            )?;
        }
    }
    Ok(())
}

fn found<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, notes: &[Note]) -> Result<()> {
    if notes.is_empty() {
        writeln!(out, "Nothing found")?;
    }
    show::notes(notebook, out, notes)
}

fn new_tags<S: Store>(notebook: &Notebook<S>, names: &[String]) -> Result<Vec<String>> {
    let mut fresh: Vec<String> = Vec::new();
    for name in names {
        let name = handle(name);
        if !fresh.contains(&name) && notebook.find_tag(&name)?.is_none() {
            fresh.push(name);
        }
    }
    Ok(fresh)
}

fn say_new_tags(out: &mut impl Write, fresh: &[String]) -> Result<()> {
    for name in fresh {
        writeln!(out, "New tag: {name}")?;
    }
    Ok(())
}

fn export<S: Store>(notebook: &Notebook<S>, out: &mut impl Write, folder: &Path) -> Result<()> {
    if folder.exists() && folder.read_dir()?.next().is_some() {
        bail!(
            "{} already has things in it; export only writes into an empty folder",
            folder.display()
        );
    }
    std::fs::create_dir_all(folder)?;
    let files = notebook.export()?;
    for file in &files {
        std::fs::write(folder.join(&file.name), &file.text)?;
    }
    writeln!(
        out,
        "Exported {} notes to {}",
        files.len(),
        folder.display()
    )?;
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
