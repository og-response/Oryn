use std::collections::HashSet;

use super::parts_of;

#[derive(Clone, Debug)]
pub struct Picks {
    folder: Vec<String>,
    names: HashSet<String>,
}

impl Picks {
    pub fn new(folder: &str, names: impl IntoIterator<Item = String>) -> Picks {
        Picks {
            folder: parts_of(folder).into_iter().map(String::from).collect(),
            names: names.into_iter().collect(),
        }
    }

    pub(super) fn depth_of(&self, parts: &[&str]) -> Option<usize> {
        let depth = self.folder.len();
        let (above, below) = parts.split_at_checked(depth)?;
        let picked = above == self.folder && self.names.contains(*below.first()?);
        picked.then_some(depth)
    }
}
