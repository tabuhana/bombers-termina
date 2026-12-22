use std::collections::{BTreeMap, BTreeSet};

use super::notes::stage_note;
use super::{Notebook, encode};
use crate::names::{clean, fold};
use crate::store::{Batch, Store};
use crate::{Error, Id, Result, Tag, keys};

impl<S: Store> Notebook<S> {
    pub fn add_tag(&mut self, name: &str) -> Result<Tag> {
        let mut batch = Batch::default();
        let tag = self.stage_tag(&mut batch, name)?;
        self.store.write(batch)?;
        Ok(tag)
    }

    pub(super) fn stage_tags(
        &mut self,
        batch: &mut Batch,
        names: &[String],
    ) -> Result<BTreeSet<Id>> {
        let mut unique = BTreeMap::new();
        for name in names {
            unique.entry(fold(name)).or_insert(name);
        }
        unique
            .into_values()
            .map(|name| Ok(self.stage_tag(batch, name)?.id))
            .collect()
    }

    fn stage_tag(&mut self, batch: &mut Batch, name: &str) -> Result<Tag> {
        if let Some(tag) = self.find_tag(name)? {
            return Ok(tag);
        }
        let tag = Tag {
            id: self.new_id()?,
            name: clean(name).ok_or(Error::EmptyName)?,
        };
        batch.put(keys::tag(tag.id), encode(&tag)?);
        batch.put(keys::tag_name(&tag.name), encode(&tag.id)?);
        Ok(tag)
    }

    pub fn tag(&self, id: Id) -> Result<Option<Tag>> {
        self.load(&keys::tag(id))
    }

    pub fn find_tag(&self, name: &str) -> Result<Option<Tag>> {
        match self.load::<Id>(&keys::tag_name(name))? {
            Some(id) => self.tag(id),
            None => Ok(None),
        }
    }

    pub fn tags(&self) -> Result<Vec<Tag>> {
        self.tags_starting("")
    }

    pub fn tags_starting(&self, start: &str) -> Result<Vec<Tag>> {
        self.load_listed(&keys::tags_starting(start), keys::tag)
    }

    pub fn rename_tag(&mut self, id: Id, new_name: &str) -> Result<Tag> {
        let mut tag = self.tag(id)?.ok_or(Error::UnknownTag(id))?;
        let new_name = clean(new_name).ok_or(Error::EmptyName)?;
        if let Some(other) = self.find_tag(&new_name)?
            && other.id != tag.id
        {
            return self.merge_tag(tag, other);
        }

        let mut batch = Batch::default();
        batch.delete(keys::tag_name(&tag.name));
        tag.name = new_name;
        batch.put(keys::tag(tag.id), encode(&tag)?);
        batch.put(keys::tag_name(&tag.name), encode(&tag.id)?);
        self.store.write(batch)?;
        Ok(tag)
    }

    fn merge_tag(&mut self, from: Tag, into: Tag) -> Result<Tag> {
        let mut batch = Batch::default();
        for before in self.notes_tagged(from.id)? {
            let mut after = before.clone();
            after.tags.remove(&from.id);
            after.tags.insert(into.id);
            stage_note(&mut batch, Some(&before), &after)?;
        }
        batch.delete(keys::tag(from.id));
        batch.delete(keys::tag_name(&from.name));
        self.store.write(batch)?;
        Ok(into)
    }
}

#[cfg(test)]
mod tests {
    use crate::NewNote;
    use crate::notebook::empty;

    #[test]
    fn the_same_tag_whatever_the_case() {
        let mut notebook = empty();
        let first = notebook.add_tag("Gift Ideas").unwrap();
        let again = notebook.add_tag(" gift  ideas").unwrap();

        assert_eq!(first, again);
        assert_eq!(notebook.tags().unwrap(), vec![first]);
    }

    #[test]
    fn offers_tags_that_start_with_what_was_typed() {
        let mut notebook = empty();
        notebook.add_tag("gift ideas").unwrap();
        notebook.add_tag("gifts").unwrap();
        notebook.add_tag("work").unwrap();

        let offered: Vec<_> = notebook
            .tags_starting("gi")
            .unwrap()
            .into_iter()
            .map(|tag| tag.name)
            .collect();
        assert_eq!(offered, ["gift ideas", "gifts"]);
    }

    #[test]
    fn rename_keeps_the_notes() {
        let mut notebook = empty();
        let note = notebook
            .add_note(NewNote {
                body: "Loves lavender candles".into(),
                tags: vec!["gift".into()],
                ..NewNote::default()
            })
            .unwrap();

        let tag = notebook.find_tag("gift").unwrap().unwrap();
        notebook.rename_tag(tag.id, "gift ideas").unwrap();

        assert_eq!(notebook.find_tag("gift").unwrap(), None);
        let renamed = notebook.find_tag("gift ideas").unwrap().unwrap();
        assert_eq!(renamed.id, tag.id);
        assert_eq!(notebook.notes_tagged(tag.id).unwrap(), vec![note]);
    }

    #[test]
    fn renaming_onto_another_tag_merges_them() {
        let mut notebook = empty();
        let gifts = notebook.add_tag("gifts").unwrap();
        let gift_ideas = notebook.add_tag("gift ideas").unwrap();
        let note = notebook
            .add_note(NewNote {
                body: "Loves lavender candles".into(),
                tags: vec!["gifts".into()],
                ..NewNote::default()
            })
            .unwrap();

        let kept = notebook.rename_tag(gifts.id, "Gift Ideas").unwrap();

        assert_eq!(kept, gift_ideas);
        assert_eq!(notebook.tags().unwrap(), vec![gift_ideas.clone()]);
        assert!(notebook.notes_tagged(gifts.id).unwrap().is_empty());
        let moved = notebook.notes_tagged(gift_ideas.id).unwrap();
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].id, note.id);
        assert!(moved[0].tags.contains(&gift_ideas.id));
    }
}
