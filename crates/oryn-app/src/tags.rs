use std::io;
use std::path::{Path, PathBuf};

use oryn_core::plain_error::plain_error;
use oryn_core::tools::tag_defs::{TagDef, TagDefs};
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
        let (_, done) = changed.map_err(plain)?;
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

impl SavedTags {
    fn files(&self) -> Result<(&Path, &Path), String> {
        let files = self.tags.as_deref().zip(self.defs.as_deref());
        files.ok_or(tr!("There is no folder to keep them in").into())
    }

    fn change_both(
        &self,
        define: impl FnOnce(&mut TagDefs, &Tags) -> Result<(), String>,
        carry: impl FnOnce(&mut Tags),
    ) -> Result<oryn_ui::Tags, String> {
        let (file, defs) = self.files()?;
        let mut before = None;
        let changed = Tags::change(file, |tags| {
            let defined = TagDefs::change(defs, |defs| {
                let old = defs.clone();
                define(defs, tags)?;
                Ok(old)
            });
            before = Some(defined.map_err(plain)??);
            carry(tags);
            Ok::<(), String>(())
        });
        match changed {
            Ok((tags, done)) => done.map(|()| self.shown(&tags)),
            Err(error) => {
                if let Some(before) = before {
                    let back = TagDefs::change(defs, |defs| {
                        *defs = before;
                        Ok(())
                    });
                    back.map_err(plain)??;
                }
                Err(plain(error))
            }
        }
    }
}

fn plain(error: io::Error) -> String {
    plain_error(&error.to_string())
}

fn define_lost(defs: &mut TagDefs, tags: &Tags, name: &str) {
    let mut names = tags.files().flat_map(|(_, names)| names);
    if defs.color(name).is_none() && names.any(|other| other == name) {
        defs.list.push(TagDef {
            name: name.into(),
            color: GRAY,
        });
    }
}

impl KeepTags for SavedTags {
    fn read(&self) -> oryn_ui::Tags {
        let tags = self.tags.as_deref().map(Tags::load_from);
        self.shown(&tags.unwrap_or_default())
    }

    fn set(&self, files: &[PathBuf], tag: &str, on: bool) -> Result<oryn_ui::Tags, String> {
        let file = (self.tags.as_deref()).ok_or(tr!("There is no folder to keep them in"))?;
        let changed = Tags::change(file, |tags| {
            let there = !on || self.shown(tags).list().iter().any(|t| t.name == tag);
            if there {
                tags.set(files, tag, on);
            }
            there
        });
        match changed.map_err(plain)? {
            (tags, true) => Ok(self.shown(&tags)),
            _ => Err(tr!("No tag named \u{201c}{name}\u{201d}.", name = tag)),
        }
    }

    fn put(&self, before: Option<&str>, tag: &Tag) -> Result<oryn_ui::Tags, String> {
        let define = |defs: &mut TagDefs, tags: &Tags| {
            let Some(old) = before else {
                return defs.add(&tag.name, tag.color);
            };
            define_lost(defs, tags, old);
            defs.recolor(old, tag.color)?;
            defs.rename(old, &tag.name)
        };
        self.change_both(define, |tags| {
            if let Some(old) = before {
                tags.rename_tag(old, tag.name.trim());
            }
        })
    }

    fn remove(&self, name: &str) -> Result<oryn_ui::Tags, String> {
        let define = |defs: &mut TagDefs, _: &Tags| {
            defs.list.retain(|def| def.name != name);
            Ok(())
        };
        self.change_both(define, |tags| tags.remove_tag(name))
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

    fn tag(name: &str, color: u32) -> Tag {
        Tag {
            name: name.into(),
            color,
        }
    }

    fn text(room: &Room, file: &str) -> String {
        let text = std::fs::read_to_string(room.0.join(file)).expect("the file");
        text.split_whitespace().collect()
    }

    #[test]
    fn a_tag_that_is_changed_or_deleted_takes_its_files_along() {
        let room = Room::new("edit-tags");
        let (one, other) = (saved(&room), saved(&room));
        one.put(None, &tag("Mine", 1)).expect("it is kept");
        other.put(None, &tag("Theirs", 2)).expect("it is kept");
        one.set(&["/a".into()], "Mine", true).expect("it is kept");
        one.set(&["/a".into()], "Red", true).expect("it is kept");
        let now = one.put(Some("Mine"), &tag("Ours", 3)).expect("it is kept");
        assert_eq!(colors(&now)[7..], [("Ours", 3), ("Theirs", 2)]);
        assert_eq!(text(&room, "tags.json"), r#"{"/a":["Ours","Red"]}"#);

        let clash = one.put(Some("Ours"), &tag("theirs", 3));
        assert!(clash.is_err_and(|why| why.contains("already exists")));
        assert!(other.put(Some("Mine"), &tag("New", 3)).is_err());
        let stale = other.set(&["/b".into()], "Mine", true);
        assert_eq!(stale, Err("No tag named “Mine”.".into()));
        assert_eq!(text(&room, "tags.json"), r#"{"/a":["Ours","Red"]}"#);

        let now = other.remove("Ours").expect("it is kept");
        assert_eq!(colors(&now)[7..], [("Theirs", 2)]);
        assert_eq!(text(&room, "tags.json"), r#"{"/a":["Red"]}"#);
    }

    #[test]
    fn a_tag_without_a_colour_can_be_given_one() {
        let room = Room::new("lost-tag");
        let saved = saved(&room);
        std::fs::write(room.0.join("tags.json"), r#"{"/a":["Lost"]}"#).expect("a file");
        let now = saved.put(Some("Lost"), &tag("Lost", 5));
        assert_eq!(colors(&now.expect("it is kept")).last(), Some(&("Lost", 5)));
        std::fs::write(room.0.join("tag_defs.json"), r#"{"list":[]}"#).expect("a file");
        let now = saved.remove("Lost").expect("it is kept");
        assert_eq!(colors(&now), []);
    }

    #[cfg(unix)]
    #[test]
    fn a_change_that_the_files_cannot_take_leaves_the_tag_as_it_was() {
        let room = Room::new("half-tag");
        let saved = SavedTags {
            tags: Some(room.0.join("tags").join("tags.json")),
            defs: Some(room.0.join("tag_defs.json")),
        };
        saved.set(&["/a".into()], "Red", true).expect("it is kept");
        let before = saved.read();
        let folder = room.0.join("tags");
        let held = |name: &str| {
            saved.change_both(
                |defs, _| defs.rename("Red", name),
                |tags| {
                    tags.rename_tag("Red", name);
                    std::fs::rename(&folder, room.0.join("away")).expect("it goes");
                    std::fs::write(&folder, "").expect("a file");
                },
            )
        };
        assert!(held("Hot").is_err());
        std::fs::remove_file(&folder).expect("it goes");
        std::fs::rename(room.0.join("away"), &folder).expect("it comes back");
        assert_eq!(saved.read(), before);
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
            assert!(saved.put(None, &tag("Mine", 1)).is_err());
            assert!(saved.remove("Red").is_err());
            assert_eq!(saved.read().list().len(), 7);
        }
    }
}
