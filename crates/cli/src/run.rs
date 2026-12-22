use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use termina_core::store::Store;
use termina_core::{Id, NewNote, Notebook, short_id};

use crate::args::{AddNote, Command, EditNote};
use crate::find::{one_note, one_person, one_tag};
use crate::show;

pub fn run<S: Store>(
    command: Command,
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
) -> Result<()> {
    match command {
        Command::AddNote(add) => add_note(notebook, out, add)?,
        Command::EditNote(edit) => edit_note(notebook, out, edit)?,
        Command::DeleteNote { note } => {
            let note = one_note(notebook, &note)?;
            notebook.delete_note(note.id)?;
            writeln!(out, "Deleted: {}", show::first_line(&note))?;
        }
        Command::AddPerson { name } => {
            let twins = notebook.people_named(&name)?.len();
            let person = notebook.add_person(&name)?;
            writeln!(out, "Added {}  {}", person.name, short_id(person.id))?;
            if twins > 0 {
                writeln!(
                    out,
                    "There are now {} people called {}; use their ids to tell them apart",
                    twins + 1,
                    person.name
                )?;
            }
        }
        Command::RenamePerson { person, name } => {
            let before = one_person(notebook, &person)?;
            let after = notebook.rename_person(before.id, &name)?;
            writeln!(out, "Renamed {} to {}", before.name, after.name)?;
        }
        Command::DeletePerson { person } => {
            let person = one_person(notebook, &person)?;
            notebook.delete_person(person.id)?;
            writeln!(out, "Deleted {}; their notes stay", person.name)?;
        }
        Command::Person(words) => {
            let person = one_person(notebook, &words.join(" "))?;
            show::page(notebook, out, &notebook.person_page(person.id)?)?;
        }
        Command::ListPeople => show::people(out, &notebook.people()?)?,
        Command::ListTags => {
            for tag in notebook.tags()? {
                writeln!(out, "{}", tag.name)?;
            }
        }
        Command::RenameTag { from, to } => {
            let tag = one_tag(notebook, &from)?;
            let kept = notebook.rename_tag(tag.id, &to)?;
            let done = if kept.id == tag.id {
                "Renamed"
            } else {
                "Merged"
            };
            writeln!(out, "{done} {} into {}", tag.name, kept.name)?;
        }
        Command::DeleteTag { name } => {
            let tag = one_tag(notebook, &name)?;
            notebook.delete_tag(tag.id)?;
            writeln!(out, "Deleted the tag {}; its notes stay", tag.name)?;
        }
        Command::SearchTag { name } => {
            let tag = one_tag(notebook, &name)?;
            writeln!(out, "{}", tag.name)?;
            show::notes(notebook, out, &notebook.notes_tagged(tag.id)?)?;
        }
        Command::SearchWord { words } => {
            let found = notebook.search(&words.join(" "))?;
            if found.is_empty() {
                writeln!(out, "Nothing found")?;
            }
            show::notes(notebook, out, &found)?;
        }
        Command::Export { folder } => export(notebook, out, &folder)?,
    }
    Ok(())
}

fn add_note<S: Store>(
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
    add: AddNote,
) -> Result<()> {
    let mut people = Vec::new();
    for name in &add.people {
        people.push(one_person(notebook, name)?.id);
    }
    let fresh = new_tags(notebook, &add.tags)?;
    let note = notebook.add_note(NewNote {
        title: add.title,
        body: add.text,
        people,
        tags: add.tags,
    })?;
    saved(out, note.id, &fresh)
}

fn edit_note<S: Store>(
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
    edit: EditNote,
) -> Result<()> {
    let note = one_note(notebook, &edit.note)?;

    let mut people = note.people.clone();
    for name in &edit.people {
        people.insert(one_person(notebook, name)?.id);
    }
    for name in &edit.drop_people {
        people.remove(&one_person(notebook, name)?.id);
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
            people: people.into_iter().collect(),
            tags,
        },
    )?;
    saved(out, note.id, &fresh)
}

fn new_tags<S: Store>(notebook: &Notebook<S>, names: &[String]) -> Result<Vec<String>> {
    let mut fresh: Vec<String> = Vec::new();
    for name in names {
        let seen = fresh
            .iter()
            .any(|f| f.to_lowercase() == name.to_lowercase());
        if !seen && notebook.find_tag(name)?.is_none() {
            fresh.push(name.clone());
        }
    }
    Ok(fresh)
}

fn saved(out: &mut impl Write, id: Id, fresh: &[String]) -> Result<()> {
    writeln!(out, "Saved {}", short_id(id))?;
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
