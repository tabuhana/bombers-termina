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
        let mut people = Vec::new();
        for &id in &note.people {
            people.push(self.person(id)?.ok_or(Error::BrokenIndex)?.name);
        }
        let mut tags = Vec::new();
        for &id in &note.tags {
            tags.push(self.tag(id)?.ok_or(Error::BrokenIndex)?.name);
        }

        let mut text = format!(
            "---\nid: {}\npeople: {}\ntags: {}\n---\n\n",
            note.id,
            list(&people),
            list(&tags)
        );
        if let Some(title) = &note.title {
            text.push_str(&format!("# {title}\n\n"));
        }
        if !note.body.is_empty() {
            text.push_str(&note.body);
            text.push('\n');
        }

        let words = note.title.as_deref().unwrap_or(&note.body);
        Ok(NoteFile {
            name: format!("{}{}.md", slug(words), note.id),
            text,
        })
    }
}

fn list(names: &[String]) -> String {
    let quoted: Vec<String> = names
        .iter()
        .map(|name| format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect();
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
        let sam = notebook.add_person("Sam").unwrap();
        let candles = notebook
            .add_note(NewNote {
                body: "Loves lavender candles, the ones from the market".into(),
                people: vec![sam.id],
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

        assert_eq!(files.len(), 2);
        assert_eq!(
            files[0].name,
            format!("loves-lavender-candles-the-ones-from-{}.md", candles.id)
        );
        assert_eq!(
            files[0].text,
            format!(
                "---\nid: {}\npeople: [\"Sam\"]\ntags: [\"gift ideas\"]\n---\n\n\
                 Loves lavender candles, the ones from the market\n",
                candles.id
            )
        );
        assert_eq!(files[1].name, format!("trip-to-the-coast-{}.md", trip.id));
        assert_eq!(
            files[1].text,
            format!(
                "---\nid: {}\npeople: []\ntags: []\n---\n\n# Trip to the coast\n\nIt rained.\n",
                trip.id
            )
        );
    }

    #[test]
    fn quotes_names_safely() {
        assert_eq!(super::list(&["say \"hi\"".into()]), "[\"say \\\"hi\\\"\"]");
    }
}
