use std::collections::HashMap;
use std::ffi::OsStr;

use anyhow::Result;
use clap_complete::engine::CompletionCandidate;
use termina_core::store::Store;
use termina_core::{Notebook, handle, short_id};

use crate::notebook;

pub fn notes(typed: &OsStr) -> Vec<CompletionCandidate> {
    from(notebook::open(), typed, note_candidates)
}

pub fn tags(typed: &OsStr) -> Vec<CompletionCandidate> {
    from(notebook::open(), typed, tag_candidates)
}

pub fn kinds(typed: &OsStr) -> Vec<CompletionCandidate> {
    from(notebook::open(), typed, kind_candidates)
}

type List<S> = fn(&Notebook<S>, &str) -> termina_core::Result<Vec<CompletionCandidate>>;

// A Tab press has nowhere to show an error, so it offers nothing instead.
fn from<S: Store>(
    notebook: Result<Notebook<S>>,
    typed: &OsStr,
    list: List<S>,
) -> Vec<CompletionCandidate> {
    let start = start(&typed.to_string_lossy());
    notebook
        .ok()
        .and_then(|notebook| list(&notebook, &start).ok())
        .unwrap_or_default()
}

// The handle of what is typed so far, keeping a hyphen the next word goes after.
fn start(typed: &str) -> String {
    let mut start = handle(typed);
    if !start.is_empty() && typed.ends_with(|c: char| !c.is_alphanumeric()) {
        start.push('-');
    }
    start
}

fn note_candidates<S: Store>(
    notebook: &Notebook<S>,
    start: &str,
) -> termina_core::Result<Vec<CompletionCandidate>> {
    let mut notes: Vec<_> = notebook
        .names()?
        .into_iter()
        .map(|(name, id)| (handle(&name), id, name))
        .collect();
    notes.sort();
    let mut uses: HashMap<String, usize> = HashMap::new();
    for (key, ..) in &notes {
        *uses.entry(key.clone()).or_default() += 1;
    }
    Ok(notes
        .into_iter()
        .filter_map(|(key, id, name)| {
            if !key.is_empty() && uses[&key] == 1 {
                return key
                    .starts_with(start)
                    .then(|| CompletionCandidate::new(key));
            }
            let short = short_id(id);
            (key.starts_with(start) || short.starts_with(start))
                .then(|| CompletionCandidate::new(short).help(Some(name.into())))
        })
        .collect())
}

fn tag_candidates<S: Store>(
    notebook: &Notebook<S>,
    start: &str,
) -> termina_core::Result<Vec<CompletionCandidate>> {
    let tags = notebook.tags()?;
    Ok(handles(tags.into_iter().map(|tag| tag.name), start))
}

fn kind_candidates<S: Store>(
    notebook: &Notebook<S>,
    start: &str,
) -> termina_core::Result<Vec<CompletionCandidate>> {
    let kinds = notebook.kinds()?;
    Ok(handles(kinds.into_iter().map(|kind| kind.name), start))
}

fn handles(names: impl Iterator<Item = String>, start: &str) -> Vec<CompletionCandidate> {
    names
        .filter(|name| name.starts_with(start))
        .map(CompletionCandidate::new)
        .collect()
}

#[cfg(test)]
mod tests {
    use anyhow::anyhow;
    use clap::Command;
    use clap_complete::engine::{ArgValueCompleter, complete};
    use termina_core::store::MemoryStore;
    use termina_core::{NewNote, Note};

    use super::*;
    use crate::args::for_completion;

    fn empty() -> Notebook<MemoryStore> {
        Notebook::open(MemoryStore::default()).unwrap()
    }

    fn values(candidates: &[CompletionCandidate]) -> Vec<String> {
        candidates
            .iter()
            .map(|c| c.get_value().to_string_lossy().into_owned())
            .collect()
    }

    fn person(notebook: &mut Notebook<MemoryStore>, name: &str) -> Note {
        let kind = notebook.find_kind("person").unwrap().unwrap();
        notebook
            .add_note(NewNote {
                body: name.into(),
                kind: Some(kind.id),
                ..NewNote::default()
            })
            .unwrap()
    }

    fn titled(notebook: &mut Notebook<MemoryStore>, title: &str) -> Note {
        notebook
            .add_note(NewNote {
                title: Some(title.into()),
                ..NewNote::default()
            })
            .unwrap()
    }

    fn offered(
        notebook: &Notebook<MemoryStore>,
        list: List<MemoryStore>,
        typed: &str,
    ) -> Vec<String> {
        values(&list(notebook, &start(typed)).unwrap())
    }

    #[test]
    fn offers_the_handles_of_notes_with_a_kind_or_a_title() {
        let mut notebook = empty();
        person(&mut notebook, "Sam Willson");
        titled(&mut notebook, "Trip to the coast");
        notebook
            .add_note(NewNote {
                body: "Loose thought".into(),
                ..NewNote::default()
            })
            .unwrap();

        assert_eq!(
            offered(&notebook, note_candidates, ""),
            ["sam-willson", "trip-to-the-coast"]
        );
        assert!(offered(&notebook, note_candidates, "loose").is_empty());
    }

    #[test]
    fn a_shared_handle_is_offered_as_short_ids() {
        let mut notebook = empty();
        person(&mut notebook, "Sam Willson");
        let first = person(&mut notebook, "Alex");
        let second = titled(&mut notebook, "alex");
        let ids = [short_id(first.id), short_id(second.id)];

        let candidates = note_candidates(&notebook, "al").unwrap();

        assert_eq!(values(&candidates), ids);
        assert_eq!(candidates[0].get_help().unwrap().to_string(), "Alex");
        assert_eq!(candidates[1].get_help().unwrap().to_string(), "alex");
    }

    #[test]
    fn capitals_and_spaces_in_what_is_typed_are_ignored() {
        let mut notebook = empty();
        person(&mut notebook, "Sam Willson");
        person(&mut notebook, "Samantha");

        for typed in ["Sam", "SAM"] {
            assert_eq!(
                offered(&notebook, note_candidates, typed),
                ["sam-willson", "samantha"]
            );
        }
        for typed in ["sam-", "Sam W", "sam-will"] {
            assert_eq!(offered(&notebook, note_candidates, typed), ["sam-willson"]);
        }
        assert_eq!(
            values(&from(Ok(notebook), OsStr::new("SAMA"), note_candidates)),
            ["samantha"]
        );
    }

    #[test]
    fn offers_the_handles_of_tags_and_kinds() {
        let mut notebook = empty();
        notebook.add_tag("work").unwrap();
        notebook.add_tag("Gift ideas").unwrap();
        notebook.add_kind("My Books").unwrap();

        assert_eq!(
            offered(&notebook, tag_candidates, ""),
            ["gift-ideas", "work"]
        );
        assert_eq!(offered(&notebook, tag_candidates, "GIFT"), ["gift-ideas"]);
        assert_eq!(
            offered(&notebook, kind_candidates, ""),
            ["my-books", "person"]
        );
        assert_eq!(offered(&notebook, kind_candidates, "My"), ["my-books"]);
    }

    #[test]
    fn offers_nothing_when_the_notebook_wont_open() {
        let closed: Result<Notebook<MemoryStore>> = Err(anyhow!("locked"));

        assert!(from(closed, OsStr::new(""), note_candidates).is_empty());
    }

    fn wired(command: &Command, path: &str, found: &mut Vec<String>) {
        for arg in command.get_arguments() {
            if arg.get::<ArgValueCompleter>().is_some() {
                found.push(format!("{path} {}", arg.get_id()));
            }
        }
        for sub in command.get_subcommands() {
            let path = format!("{path} {}", sub.get_name());
            wired(sub, path.trim_start(), found);
        }
    }

    #[test]
    fn tab_completes_a_page_after_the_shorthand() {
        let mut notebook = empty();
        person(&mut notebook, "Sam Willson");
        let notes: Vec<String> = values(&note_candidates(&notebook, "sa").unwrap());
        // The real completer opens the notebook on disk.
        let mut command = for_completion().mut_arg("pages", |arg| {
            arg.add(ArgValueCompleter::new(move |_: &OsStr| {
                notes
                    .iter()
                    .map(clap_complete::CompletionCandidate::new)
                    .collect()
            }))
        });
        let words = ["bnb", "likes coffee", "-p", "sa"].map(Into::into).to_vec();

        let offered = complete(&mut command, words, 3, None).unwrap();

        assert_eq!(values(&offered), ["sam-willson"]);
    }

    #[test]
    fn tab_completes_a_flag_after_the_shorthand() {
        let words = ["bnb", "likes coffee", "--pa"].map(Into::into).to_vec();

        let offered = complete(&mut for_completion(), words, 2, None).unwrap();

        assert_eq!(values(&offered), ["--page"]);
    }

    #[test]
    fn tab_after_list_offers_tags_kinds_and_kind_names() {
        // The real completer opens the notebook on disk.
        let mut command = for_completion().mut_subcommand("list", |list| {
            list.mut_arg("of-kind", |arg| {
                arg.add(ArgValueCompleter::new(|_: &OsStr| {
                    vec![CompletionCandidate::new("person")]
                }))
            })
        });
        let words = ["bnb", "list", ""].map(Into::into).to_vec();

        let offered = values(&complete(&mut command, words, 2, None).unwrap());

        for wanted in ["tags", "kinds", "person"] {
            assert!(offered.contains(&wanted.to_string()), "{offered:?}");
        }
    }

    #[test]
    fn every_name_slot_offers_candidates() {
        for_completion().debug_assert();
        let mut found = Vec::new();
        wired(&for_completion(), "", &mut found);
        found.sort();

        assert_eq!(
            found,
            [
                " kind",
                " pages",
                " tags",
                "create kind",
                "create pages",
                "create tags",
                "delete kind name",
                "delete note",
                "delete tag name",
                "edit drop_pages",
                "edit drop_tags",
                "edit kind",
                "edit note",
                "edit pages",
                "edit tags",
                "history note",
                "list of-kind",
                "rename kind from",
                "rename note",
                "rename tag from",
                "search of-kind",
                "search tag name",
                "view note",
            ]
        );
    }
}
