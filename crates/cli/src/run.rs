use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use termina_core::store::Store;
use termina_core::{NewNote, Notebook, Person};

use crate::args::Command;
use crate::show;

pub fn run<S: Store>(
    command: Command,
    notebook: &mut Notebook<S>,
    out: &mut impl Write,
) -> Result<()> {
    match command {
        Command::Add {
            text,
            title,
            people,
            tags,
        } => {
            let mut new = NewNote {
                title,
                body: text,
                tags,
                ..NewNote::default()
            };
            for name in &people {
                new.people.push(one_person(notebook, name)?.id);
            }
            let mut fresh = Vec::new();
            for name in &new.tags {
                if notebook.find_tag(name)?.is_none() {
                    fresh.push(name.clone());
                }
            }
            notebook.add_note(new)?;
            writeln!(out, "Saved")?;
            for name in fresh {
                writeln!(out, "New tag: {name}")?;
            }
        }
        Command::AddPerson { name } => {
            if !notebook.people_named(&name)?.is_empty() {
                bail!("someone called {name} is already in your notebook");
            }
            let person = notebook.add_person(&name)?;
            writeln!(out, "Added {}", person.name)?;
        }
        Command::Person(words) => {
            let person = one_person(notebook, &words.join(" "))?;
            show::page(notebook, out, &notebook.person_page(person.id)?)?;
        }
        Command::ListPeople => {
            for person in notebook.people()? {
                writeln!(out, "{}", person.name)?;
            }
        }
        Command::SearchTag { name } => {
            let tag = notebook
                .find_tag(&name)?
                .with_context(|| format!("there is no tag called {name}"))?;
            writeln!(out, "{}", tag.name)?;
            show::notes(notebook, out, &notebook.notes_tagged(tag.id)?)?;
        }
        Command::ListTags => {
            for tag in notebook.tags()? {
                writeln!(out, "{}", tag.name)?;
            }
        }
        Command::RenameTag { from, to } => {
            let tag = notebook
                .find_tag(&from)?
                .with_context(|| format!("there is no tag called {from}"))?;
            let kept = notebook.rename_tag(tag.id, &to)?;
            let done = if kept.id == tag.id {
                "Renamed"
            } else {
                "Merged"
            };
            writeln!(out, "{done} {} into {}", tag.name, kept.name)?;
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

fn one_person<S: Store>(notebook: &Notebook<S>, name: &str) -> Result<Person> {
    let mut found = notebook.people_named(name)?;
    match found.len() {
        0 => bail!("no one called {name} yet; add them with: bombers add-person \"{name}\""),
        1 => Ok(found.remove(0)),
        count => bail!("{count} people are called {name}"),
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use termina_core::Notebook;
    use termina_core::store::MemoryStore;

    use super::run;
    use crate::args::Args;

    fn session(commands: &[&[&str]]) -> Vec<String> {
        let mut notebook = Notebook::new(MemoryStore::default());
        commands
            .iter()
            .map(|words| {
                let args =
                    Args::try_parse_from(std::iter::once("bombers").chain(words.iter().copied()))
                        .unwrap();
                let mut out = Vec::new();
                match run(args.command, &mut notebook, &mut out) {
                    Ok(()) => String::from_utf8(out).unwrap(),
                    Err(error) => format!("error: {error}"),
                }
            })
            .collect()
    }

    #[test]
    fn writes_about_someone_and_reads_their_page() {
        let said = session(&[
            &["add-person", "Sam"],
            &[
                "add",
                "Loves lavender candles",
                "-p",
                "Sam",
                "-t",
                "gift ideas",
            ],
            &["add", "Moved in April", "--person", "sam"],
            &["Sam"],
        ]);

        assert_eq!(said[0], "Added Sam\n");
        assert_eq!(said[1], "Saved\nNew tag: gift ideas\n");
        assert_eq!(said[2], "Saved\n");
        assert_eq!(
            said[3],
            "Sam\n\
             \n\
             gift ideas\n\
             • Loves lavender candles\n  Sam · [gift ideas]\n\
             \n\
             Other\n\
             • Moved in April\n  Sam\n"
        );
    }

    #[test]
    fn a_name_alone_opens_that_page() {
        let said = session(&[
            &["add-person", "Sam Lee"],
            &["add", "Moved in April", "-p", "Sam Lee"],
            &["Sam", "Lee"],
            &["sam lee"],
        ]);

        assert_eq!(said[2], "Sam Lee\n\nOther\n• Moved in April\n  Sam Lee\n");
        assert_eq!(said[3], said[2]);
    }

    #[test]
    fn someone_named_like_a_list_still_has_a_page() {
        let said = session(&[&["add-person", "Tags"], &["tags"], &["list-people"]]);

        assert_eq!(said[1], "Tags\n");
        assert_eq!(said[2], "Tags\n");
    }

    #[test]
    fn help_has_no_tagline() {
        use clap::CommandFactory;
        assert_eq!(Args::command().get_about(), None);
    }

    #[test]
    fn a_titled_note_shows_its_title_first() {
        let said = session(&[
            &[
                "add",
                "We left at six.\nIt rained.",
                "--title",
                "Trip",
                "-t",
                "holiday",
            ],
            &["search-tag", "holiday"],
        ]);

        assert_eq!(
            said[1],
            "holiday\n• Trip\n  We left at six.\n  It rained.\n  [holiday]\n"
        );
    }

    #[test]
    fn names_only_people_who_are_there() {
        let said = session(&[&["add", "hello", "-p", "Zed"]]);

        assert_eq!(
            said[0],
            "error: no one called Zed yet; add them with: bombers add-person \"Zed\""
        );
    }

    #[test]
    fn renaming_onto_a_tag_merges() {
        let said = session(&[
            &["add", "Loves lavender candles", "-t", "gifts"],
            &["add", "Wants a cookbook", "-t", "gift ideas"],
            &["rename-tag", "gifts", "gift ideas"],
            &["list-tags"],
        ]);

        assert_eq!(said[2], "Merged gifts into gift ideas\n");
        assert_eq!(said[3], "gift ideas\n");
    }

    #[test]
    fn exports_into_an_empty_folder_only() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("notes");
        let folder = folder.to_str().unwrap();

        let said = session(&[
            &["add", "Loves lavender candles"],
            &["add", "Moved in April"],
            &["export", folder],
            &["export", folder],
        ]);

        assert_eq!(said[2], format!("Exported 2 notes to {folder}\n"));
        assert!(said[3].starts_with("error: "));
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 2);
    }

    #[test]
    fn search_forgives_a_typo() {
        let said = session(&[
            &["add", "Loves lavender candles"],
            &["search-word", "lavendr"],
            &["search-word", "piano"],
        ]);

        assert_eq!(said[1], "• Loves lavender candles\n");
        assert_eq!(said[2], "Nothing found\n");
    }
}
