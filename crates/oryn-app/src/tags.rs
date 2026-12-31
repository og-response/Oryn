use std::path::PathBuf;

use oryn_core::plain_error::plain_error;
use oryn_core::tools::tag_defs::TagDefs;
use oryn_core::tools::tags::Tags;
use oryn_ui::Tag;
use oryn_ui::host::{KeepTags, Tagged};
use oryn_words::tr;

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

    /// Changes the tags, if there can be any.
    fn carry<T: Default>(&self, change: impl FnOnce(&mut Tags) -> T) -> Result<T, String> {
        let Some(file) = self.tags.as_deref() else {
            return Ok(T::default());
        };
        let changed = Tags::change(file, change);
        let (_, done) = changed.map_err(|error| plain_error(&error.to_string()))?;
        Ok(done)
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

    fn set(&self, files: &[PathBuf], tag: &str, on: bool) -> Result<oryn_ui::Tags, String> {
        let file = (self.tags.as_deref()).ok_or(tr!("There is no folder to keep them in"))?;
        let changed = Tags::change(file, |tags| tags.set(files, tag, on));
        let (tags, ()) = changed.map_err(|error| plain_error(&error.to_string()))?;
        Ok(self.shown(&tags))
    }

    fn go_along(&self, moves: &[(PathBuf, PathBuf)]) -> Result<Vec<Tagged>, String> {
        self.carry(|tags| one_by_one(tags, moves))
    }

    fn go_back(&self, moves: &[(PathBuf, PathBuf)], lost: &[Tagged]) -> Result<(), String> {
        self.carry(|tags| {
            one_by_one(tags, moves);
            tags.give_back(lost);
        })
    }
}

fn one_by_one(tags: &mut Tags, moves: &[(PathBuf, PathBuf)]) -> Vec<Tagged> {
    let moves = moves.iter().map(std::slice::from_ref);
    moves.flat_map(|one| tags.moved(one)).collect()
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
    fn the_tags_of_an_oryn_before_are_read_and_a_change_keeps_them() {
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

        let now = saved.set(&["/b".into()], "Red", true).expect("it is kept");
        assert_eq!(now, saved.read());
        let text = std::fs::read_to_string(room.0.join("tags.json")).expect("the file");
        let text: String = text.split_whitespace().collect();
        assert_eq!(text, r#"{"/a":["Mine","Lost"],"/b":["Red"]}"#);
        let now = saved.set(&["/b".into()], "Red", false);
        assert_eq!(now.expect("it is kept"), right);
    }

    #[test]
    fn the_tags_go_along_with_their_files_one_move_after_the_other() {
        let room = Room::new("moved-tags");
        let saved = saved(&room);
        for (file, tag) in [("/a", "Red"), ("/b", "Blue"), ("/c", "Green")] {
            saved.set(&[file.into()], tag, true).expect("it is kept");
        }
        let before = saved.read();
        let moves = [("/a", "/x"), ("/b", "/a"), ("/x", "/b"), ("/b", "/c")];
        let moves = moves.map(|(from, to)| (from.into(), to.into()));
        let lost = saved.go_along(&moves).expect("they are kept");
        assert_eq!(lost, [("/c".into(), vec!["Green".to_string()])]);
        let (blue, red) = (["Blue".to_string()], ["Red".to_string()]);
        let list = saved.read().list().to_vec();
        let right = oryn_ui::Tags::new(list, [("/a", &blue[..]), ("/c", &red[..])]);
        assert_eq!(saved.read(), right);

        let back = [("/c", "/b"), ("/b", "/x"), ("/a", "/b"), ("/x", "/a")];
        let back = back.map(|(from, to)| (from.into(), to.into()));
        saved.go_back(&back, &lost).expect("they are kept");
        assert_eq!(saved.read(), before);
    }

    #[test]
    fn tags_that_cannot_be_kept_are_told() {
        let room = Room::new("tags-in-a-file");
        std::fs::write(room.0.join("file"), "").expect("a file");
        let nowhere = SavedTags {
            tags: None,
            defs: None,
        };
        let in_file = SavedTags {
            tags: Some(room.0.join("file").join("tags.json")),
            defs: None,
        };
        std::fs::create_dir(room.0.join("tags.json")).expect("a folder");
        let moves = [("/a".into(), "/b".into())];
        assert!(saved(&room).go_along(&moves).is_err());
        assert!(saved(&room).go_back(&moves, &[]).is_err());
        assert_eq!(nowhere.go_along(&moves), Ok(Vec::new()), "there are none");
        for saved in [nowhere, in_file] {
            assert!(saved.set(&["/a".into()], "Red", true).is_err());
            assert_eq!(saved.read().list().len(), 7);
        }
    }
}
