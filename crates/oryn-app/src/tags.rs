use std::path::PathBuf;

use oryn_core::tools::tag_defs::TagDefs;
use oryn_core::tools::tags::Tags;
use oryn_ui::Tag;
use oryn_ui::host::KeepTags;

/// A tag that files have although there is no colour for it any more.
const GRAY: u32 = 0x8e8e93;

/// The files that the tags are kept in, or none when there is no folder for them.
pub struct SavedTags {
    tags: Option<PathBuf>,
    defs: Option<PathBuf>,
}

impl SavedTags {
    pub fn here() -> SavedTags {
        SavedTags {
            tags: Tags::path(),
            defs: TagDefs::path(),
        }
    }

    fn shown(&self, tags: &Tags) -> oryn_ui::Tags {
        let defs = self.defs.as_deref().map(TagDefs::load_from);
        let tag = |name: &str, color| Tag {
            name: name.into(),
            color,
        };
        let defs = defs.unwrap_or_default().list.into_iter();
        let mut list: Vec<Tag> = defs.map(|def| tag(&def.name, def.color)).collect();
        for name in tags.files().flat_map(|(_, names)| names) {
            if !list.iter().any(|tag| tag.name == *name) {
                list.push(tag(name, GRAY));
            }
        }
        oryn_ui::Tags::new(list, tags.files())
    }
}

impl KeepTags for SavedTags {
    fn read(&self) -> oryn_ui::Tags {
        let tags = self.tags.as_deref().map(Tags::load_from);
        self.shown(&tags.unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::tests::Room;

    fn saved(room: &Room) -> SavedTags {
        SavedTags {
            tags: Some(room.0.join("tags.json")),
            defs: Some(room.0.join("tag_defs.json")),
        }
    }

    fn colors(tags: &oryn_ui::Tags) -> Vec<(&str, u32)> {
        let list = tags.list().iter();
        list.map(|tag| (&tag.name[..], tag.color)).collect()
    }

    #[test]
    fn without_a_file_there_are_the_usual_tags_and_no_file_has_one() {
        let room = Room::new("no-tags");
        let tags = saved(&room).read();
        assert_eq!(tags.list().len(), 7);
        assert_eq!(colors(&tags)[0], ("Red", 0xff453a));
        assert!(!room.0.join("tags.json").exists());
    }

    #[test]
    fn the_tags_of_an_oryn_before_are_read() {
        let room = Room::new("old-tags");
        let saved = saved(&room);
        let defs = r#"{"list":[{"name":"Mine","color":1193046},{"name":"Red","color":1}]}"#;
        std::fs::write(room.0.join("tag_defs.json"), defs).expect("a file");
        std::fs::write(room.0.join("tags.json"), r#"{"/a":["Mine","Lost"]}"#).expect("a file");
        let names = ["Mine", "Lost"].map(String::from);
        let list = saved.read().list().to_vec();
        let right = oryn_ui::Tags::new(list, [("/a", &names[..])]);
        assert_eq!(saved.read(), right);
        assert_eq!(
            colors(&right),
            [("Mine", 0x123456), ("Red", 1), ("Lost", GRAY)]
        );
    }

    #[test]
    fn without_a_folder_to_keep_them_in_there_are_the_usual_tags() {
        let nowhere = SavedTags {
            tags: None,
            defs: None,
        };
        assert_eq!(nowhere.read().list().len(), 7);
    }
}
