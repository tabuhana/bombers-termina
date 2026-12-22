use std::collections::BTreeMap;

use super::Notebook;
use crate::names::fold;
use crate::store::Store;
use crate::{Error, Id, Note, Result, Tag};

#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub note: Note,
    pub sections: Vec<Section>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Section {
    pub tag: Option<Tag>,
    pub notes: Vec<Note>,
}

impl<S: Store> Notebook<S> {
    pub fn page(&self, id: Id) -> Result<Page> {
        let note = self.note(id)?.ok_or(Error::UnknownNote(id))?;

        let mut tagged: BTreeMap<Id, Vec<Note>> = BTreeMap::new();
        let mut other = Vec::new();
        for note in self.notes_on(id)? {
            if note.tags.is_empty() {
                other.push(note);
                continue;
            }
            for &tag in &note.tags {
                tagged.entry(tag).or_default().push(note.clone());
            }
        }

        let mut sections = Vec::new();
        for (tag, notes) in tagged {
            let tag = self.tag(tag)?.ok_or(Error::BrokenIndex)?;
            sections.push(Section {
                tag: Some(tag),
                notes,
            });
        }
        sections.sort_by_key(|section| section.tag.as_ref().map(|tag| fold(&tag.name)));
        if !other.is_empty() {
            sections.push(Section {
                tag: None,
                notes: other,
            });
        }

        Ok(Page { note, sections })
    }
}

#[cfg(test)]
mod tests {
    use crate::NewNote;
    use crate::notebook::empty;

    #[test]
    fn a_section_per_tag_then_other() {
        let mut notebook = empty();
        let sam = notebook
            .add_note(NewNote {
                body: "Sam".into(),
                ..NewNote::default()
            })
            .unwrap();
        let note = |body: &str, tags: &[&str]| NewNote {
            body: body.into(),
            pages: vec![sam.id],
            tags: tags.iter().map(|&tag| tag.into()).collect(),
            ..NewNote::default()
        };

        notebook
            .add_note(note("Loves lavender candles", &["gift ideas"]))
            .unwrap();
        notebook
            .add_note(note("Hates coriander", &["food"]))
            .unwrap();
        notebook
            .add_note(note("Wants a cookbook", &["gift ideas", "food"]))
            .unwrap();
        notebook.add_note(note("Moved in April", &[])).unwrap();

        let page = notebook.page(sam.id).unwrap();
        assert_eq!(page.note, sam);
        let shape: Vec<String> = page
            .sections
            .into_iter()
            .map(|section| {
                let name = section.tag.map_or("Other".into(), |tag| tag.name);
                let bodies: Vec<_> = section.notes.into_iter().map(|n| n.body).collect();
                format!("{name}: {}", bodies.join(" | "))
            })
            .collect();

        assert_eq!(
            shape,
            [
                "food: Wants a cookbook | Hates coriander",
                "gift-ideas: Wants a cookbook | Loves lavender candles",
                "Other: Moved in April",
            ]
        );
    }
}
