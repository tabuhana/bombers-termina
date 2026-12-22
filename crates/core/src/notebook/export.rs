use super::Notebook;
use crate::store::Store;
use crate::{Error, Note, Result};

#[derive(Debug, PartialEq, Eq)]
pub struct NoteFile {
    pub name: String,
    pub text: String,
}

impl<S: Store> Notebook<S> {
    pub fn export(&self) -> Result<Vec<NoteFile>> {
        let mut notes = self.all_notes()?;
        notes.reverse();
        notes.iter().map(|note| self.note_file(note)).collect()
    }

    fn note_file(&self, note: &Note) -> Result<NoteFile> {
        let mut pages = Vec::new();
        for &id in &note.pages {
            pages.push(self.note(id)?.ok_or(Error::BrokenIndex)?.name().to_string());
        }
        let mut tags = Vec::new();
        for &id in &note.tags {
            tags.push(self.tag(id)?.ok_or(Error::BrokenIndex)?.name);
        }

        let mut text = format!("---\nid: {}\n", note.id);
        if let Some(id) = note.kind {
            let kind = self.kind(id)?.ok_or(Error::BrokenIndex)?;
            text.push_str(&format!("kind: {}\n", quoted(&kind.name)));
        }
        text.push_str(&format!(
            "pages: {}\ntags: {}\n---\n\n",
            list(&pages),
            list(&tags)
        ));
        if let Some(title) = &note.title {
            text.push_str(&format!("# {title}\n\n"));
        }
        if !note.body.is_empty() {
            text.push_str(&note.body);
            text.push('\n');
        }

        Ok(NoteFile {
            name: format!("{}{}.md", slug(note.name()), note.id),
            text,
        })
    }
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

fn list(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| quoted(name)).collect();
    format!("[{}]", quoted.join(", "))
}

fn slug(words: &str) -> String {
    words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(6)
        .map(|word| format!("{}-", word.to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::NewNote;
    use crate::notebook::empty;

    #[test]
    fn writes_each_note_as_markdown() {
        let mut notebook = empty();
        let person = notebook.find_kind("person").unwrap().unwrap();
        let sam = notebook
            .add_note(NewNote {
                body: "Sam".into(),
                kind: Some(person.id),
                ..NewNote::default()
            })
            .unwrap();
        let candles = notebook
            .add_note(NewNote {
                body: "Loves lavender candles, the ones from the market".into(),
                pages: vec![sam.id],
                tags: vec!["gift ideas".into()],
                ..NewNote::default()
            })
            .unwrap();
        let trip = notebook
            .add_note(NewNote {
                title: Some("Trip to the coast".into()),
                body: "It rained.".into(),
                ..NewNote::default()
            })
            .unwrap();

        let files = notebook.export().unwrap();

        assert_eq!(files.len(), 3);
        assert_eq!(files[0].name, format!("sam-{}.md", sam.id));
        assert_eq!(
            files[0].text,
            format!(
                "---\nid: {}\nkind: \"person\"\npages: []\ntags: []\n---\n\nSam\n",
                sam.id
            )
        );
        assert_eq!(
            files[1].name,
            format!("loves-lavender-candles-the-ones-from-{}.md", candles.id)
        );
        assert_eq!(
            files[1].text,
            format!(
                "---\nid: {}\npages: [\"Sam\"]\ntags: [\"gift ideas\"]\n---\n\n\
                 Loves lavender candles, the ones from the market\n",
                candles.id
            )
        );
        assert_eq!(files[2].name, format!("trip-to-the-coast-{}.md", trip.id));
        assert_eq!(
            files[2].text,
            format!(
                "---\nid: {}\npages: []\ntags: []\n---\n\n# Trip to the coast\n\nIt rained.\n",
                trip.id
            )
        );
    }

    #[test]
    fn quotes_names_safely() {
        assert_eq!(super::list(&["say \"hi\"".into()]), "[\"say \\\"hi\\\"\"]");
    }
}
