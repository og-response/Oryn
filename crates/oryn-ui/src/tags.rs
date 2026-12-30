//! Coloured tags: which there are, which files have them, and their dots.

use std::collections::HashMap;

use organza::style::Display;
use organza::{El, Slot, Ui, div, rgb};

use crate::folder::Place;
use crate::kit::{at, show};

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
            let tags: Vec<usize> = names.iter().filter_map(find).collect();
            (path.to_string(), tags)
        });
        let files = files.filter(|(_, tags)| !tags.is_empty()).collect();
        Tags { list, files }
    }

    pub fn list(&self) -> &[Tag] {
        &self.list
    }

    /// The tags of the file at this place, in the order in which it got them.
    pub(crate) fn of(&self, file: &Place) -> Vec<&Tag> {
        if self.files.is_empty() {
            return Vec::new();
        }
        let tags = self.files.get(&*file.path().to_string_lossy());
        let tags = tags.into_iter().flatten();
        tags.map(|&tag| &self.list[tag]).collect()
    }
}

const DOT: f32 = 8.;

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

#[cfg(test)]
mod tests {
    use super::*;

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
        let key = path.path().to_string_lossy().into_owned();
        let names = ["Blue", "Gone", "Red"].map(String::from);
        let files = [(&key[..], &names[..]), ("/home/b", &names[1..2])];
        let tags = Tags::new(vec![tag("Red"), tag("Blue")], files);
        assert_eq!(tags.of(&path), [&tag("Blue"), &tag("Red")]);
        assert_eq!(tags.of(&Place::At("/home/b".into())), Vec::<&Tag>::new());
        assert_eq!(tags.files.len(), 1);
    }
}
