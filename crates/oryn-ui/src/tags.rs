//! Coloured tags: which there are, which files have them, their dots, and the
//! panel that gives them to files.

use std::collections::{HashMap, HashSet};

use organza::style::{Display, LengthPercentageAuto};
use organza::{El, NodeId, Overlay, Point, Role, Slot, Ui, div, rgb, text};
use oryn_words::tr;

use crate::folder::Place;
use crate::icons::Glyph;
use crate::kit::{Kit, Tick, Ticked, at, show};
use crate::message::Message;
use crate::tags_dialog::TagEdit;

/// A tag that files can have. The colour has a byte for red, green and blue each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub color: u32,
}

/// The tags there are, and those of each file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    list: Vec<Tag>,
    /// The places in `list` of the tags of a file, by its path.
    files: HashMap<String, Vec<usize>>,
}

impl Tags {
    /// The tags of `list`. Each of `files` is a path with the names of its tags,
    /// of which those that are not in the list are left out.
    pub fn new<'a>(
        list: Vec<Tag>,
        files: impl IntoIterator<Item = (&'a str, &'a [String])>,
    ) -> Tags {
        let find = |name: &String| list.iter().position(|tag| tag.name == *name);
        let files = files.into_iter().map(|(path, names)| {
            let mut tags = Vec::new();
            for tag in names.iter().filter_map(find) {
                if !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
            (path.to_string(), tags)
        });
        let files = files.filter(|(_, tags)| !tags.is_empty()).collect();
        Tags { list, files }
    }

    pub fn list(&self) -> &[Tag] {
        &self.list
    }

    /// The tags that some file has.
    pub(crate) fn used(&self) -> Vec<Tag> {
        let used: HashSet<usize> = self.files.values().flatten().copied().collect();
        let list = self.list.iter().enumerate();
        let list = list.filter(|(i, _)| used.contains(i));
        list.map(|(_, tag)| tag.clone()).collect()
    }

    /// The tags of the file at this place, in the order in which it got them.
    pub(crate) fn of(&self, file: &Place) -> Vec<&Tag> {
        let tags = self.places_of(file).iter();
        tags.map(|&tag| &self.list[tag]).collect()
    }

    fn places_of(&self, file: &Place) -> &[usize] {
        if self.files.is_empty() {
            return &[];
        }
        // A file on a server has none, whatever file has the same path here.
        let tags = file.location().here().and_then(|path| self.files.get(path));
        tags.map_or(&[], Vec::as_slice)
    }

    pub(crate) fn count(&self, name: &str) -> usize {
        self.files_with(name).count()
    }

    /// The paths of the files with this tag.
    pub(crate) fn files_with(&self, name: &str) -> impl Iterator<Item = &str> {
        let tag = self.list.iter().position(|tag| tag.name == name);
        let files = self.files.iter();
        let files = files.filter(move |(_, tags)| tag.is_some_and(|tag| tags.contains(&tag)));
        files.map(|(path, _)| &path[..])
    }

    /// Whether all of these files have each tag of the list, or some, or none.
    pub(crate) fn ticked(&self, files: impl Iterator<Item = Place>) -> Vec<Ticked> {
        let (mut all, mut counts) = (0, vec![0; self.list.len()]);
        for file in files {
            all += 1;
            self.places_of(&file)
                .iter()
                .for_each(|&tag| counts[tag] += 1);
        }
        let ticked = counts.into_iter().map(|count| match count {
            0 => Ticked::No,
            count if count == all => Ticked::Yes,
            _ => Ticked::Partly,
        });
        ticked.collect()
    }
}

const DOT: f32 = 8.;

/// How far the dots are below the middle of the line of the name, which is above the
/// middle of its small letters.
const LOWER: f32 = 2.;

/// A dot in the colour of a tag.
pub(crate) fn dot(color: u32) -> El {
    div()
        .size(DOT)
        .flex_shrink_0()
        .rounded_full()
        .bg(rgb(color))
}

/// The dots of the tags of a file. It makes a node only for a dot that no file
/// before had there.
#[derive(Default)]
pub(crate) struct Dots {
    row: Slot,
}

impl Dots {
    pub fn el(&self) -> El {
        div()
            .slot(&self.row)
            .flex_row()
            .flex_shrink_0()
            .gap(3.)
            .relative()
            .top(LOWER)
            .hidden()
    }

    pub fn show(&self, ui: &mut Ui, tags: &[&Tag]) {
        let row = at(&self.row);
        show(ui, row, Display::Flex, !tags.is_empty());
        let dots = ui.children(row);
        for (i, tag) in tags.iter().enumerate() {
            match dots.get(i) {
                Some(&node) => {
                    ui.set_bg(node, rgb(tag.color));
                    show(ui, node, Display::Block, true);
                }
                None => {
                    ui.append(row, dot(tag.color));
                }
            }
        }
        for &node in dots.iter().skip(tags.len()) {
            show(ui, node, Display::None, false);
        }
    }
}

/// The least space between the panel and the edges of the window.
const MARGIN: f32 = 8.;

/// The panel with all tags, where those that the selected files have are ticked.
pub(crate) struct TagsPanel {
    kit: Kit,
    pub node: NodeId,
    /// The tags with a row, in their order.
    list: Vec<Tag>,
    rows: Vec<Tick>,
}

impl TagsPanel {
    /// Opens the panel with its corner at `at`, or as near as it fits.
    pub fn open(ui: &mut Ui, kit: &Kit, at: Point, tags: &Tags, ticked: &[Ticked]) -> TagsPanel {
        let room = ui.viewport();
        let el = kit
            .panel(tr!("Tags"), 12.)
            .role(Role::Dialog)
            .absolute()
            .min_w(200.)
            .max_w(360.)
            .max_h(room.h - 2. * MARGIN)
            .overflow_y_scroll()
            .p(5.)
            .flex_col()
            .focusable()
            .tab_index(-1)
            .on_key(|ui, _, key| {
                match &key.name[..] {
                    "down" => ui.focus_next(),
                    "up" => ui.focus_previous(),
                    _ => return false,
                }
                true
            });
        let overlay = Overlay {
            modal: true,
            on_dismiss: Some(Box::new(kit.inbox.sends(Message::CloseTags))),
            ..Default::default()
        };
        let node = ui.open_overlay(el, overlay);
        let mut panel = TagsPanel {
            kit: kit.clone(),
            node,
            list: Vec::new(),
            rows: Vec::new(),
        };
        panel.show(ui, tags, ticked);
        ui.layout();
        let size = ui.layout_size(node).unwrap_or_default();
        let near = |at: f32, size: f32, room: f32| at.min(room - size - MARGIN).max(MARGIN);
        ui.set_style(node, |s| {
            s.inset.left = LengthPercentageAuto::Length(near(at.x, size.w, room.w));
            s.inset.top = LengthPercentageAuto::Length(near(at.y, size.h, room.h));
        });
        ui.focus(node);
        ui.dismiss_on_resize(node);
        panel
    }

    fn edit_row(&self) -> El {
        let message = Message::EditTags(TagEdit::List);
        self.kit
            .control(tr!("Edit tags…"), message)
            .h(28.)
            .px(8.)
            .gap(8.)
            .child(self.kit.icon(Glyph::Pencil, 14.))
            .child(text(tr!("Edit tags…")).whitespace_nowrap())
    }

    /// Shows the tags there are now, each `ticked` as it says for its place.
    pub fn show(&mut self, ui: &mut Ui, tags: &Tags, ticked: &[Ticked]) {
        if self.list != tags.list {
            ui.children(self.node)
                .into_iter()
                .for_each(|row| ui.remove(row));
            self.list.clone_from(&tags.list);
            self.rows.clear();
            for tag in &self.list {
                let row = Tick::default();
                let el = row
                    .el(&self.kit, &tag.name, Message::ToggleTag(tag.name.clone()))
                    .h(28.)
                    .px(8.)
                    .hover_bg(self.kit.colors.hover)
                    .child(div().flex_1())
                    .child(dot(tag.color));
                ui.append(self.node, el);
                self.rows.push(row);
            }
            ui.append(self.node, self.edit_row());
        }
        for (row, &ticked) in self.rows.iter().zip(ticked) {
            row.show(ui, &self.kit, ticked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::location::tests::far;

    #[test]
    fn a_file_has_its_tags_in_their_order_without_those_that_are_not_known() {
        let tag = |name: &str| Tag {
            name: name.into(),
            color: 0,
        };
        let path = Place::Inside {
            parent: "/home".into(),
            name: "a".into(),
        };
        let key = path.location().to_string();
        let names = ["Blue", "Gone", "Red", "Blue"].map(String::from);
        let files = [(&key[..], &names[..]), ("/home/b", &names[1..2])];
        let tags = Tags::new(vec![tag("Red"), tag("Blue")], files);
        assert_eq!(tags.of(&path), [&tag("Blue"), &tag("Red")]);
        assert_eq!(tags.of(&Place::At("/home/b".into())), Vec::<&Tag>::new());
        assert_eq!(tags.files.len(), 1);
        let there = Place::Inside {
            parent: far("/home"),
            name: "a".into(),
        };
        assert_eq!(tags.of(&there), Vec::<&Tag>::new());
        assert_eq!(tags.ticked([there].into_iter()), [Ticked::No, Ticked::No]);
    }

    #[test]
    fn a_tag_is_ticked_for_all_files_for_some_or_for_none() {
        let list = ["Red", "Blue", "Gray"].map(|name| Tag {
            name: name.into(),
            color: 0,
        });
        let names = ["Red", "Blue"].map(String::from);
        let tags = Tags::new(list.into(), [("/a", &names[..]), ("/b", &names[..1])]);
        let ticked = |paths: &[&str]| {
            let files = paths.iter().map(|&path| Place::At(path.into()));
            tags.ticked(files)
        };
        use Ticked::{No, Partly, Yes};
        assert_eq!(ticked(&["/a", "/b"]), [Yes, Partly, No]);
        assert_eq!(ticked(&["/a"]), [Yes, Yes, No]);
        assert_eq!(ticked(&["/a", "/b", "/c"]), [Partly, Partly, No]);
        assert_eq!(ticked(&[]), [No, No, No]);
    }
}
