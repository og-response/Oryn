use oryn_words::{number, tr};

use crate::system::trash;

#[derive(Clone, Copy, Debug)]
pub enum Deed<'a> {
    Copy { to: &'a str },
    Move { to: &'a str },
    Extract { to: Option<&'a str> },
    Encrypt,
    Decrypt,
    Throw,
    Restore,
    Sync,
    Rewrite,
    Remake,
    Link,
    Date,
    Undo,
    Redo,
}

impl Deed<'_> {
    pub fn doing(self, count: usize) -> String {
        match self {
            Deed::Copy { to } => tr!(
                "Copying {count} item to {place}",
                "Copying {count} items to {place}",
                count = count,
                place = to,
            ),
            Deed::Move { to } => tr!(
                "Moving {count} item to {place}",
                "Moving {count} items to {place}",
                count = count,
                place = to,
            ),
            Deed::Extract { .. } => tr!(
                "Extracting {count} item",
                "Extracting {count} items",
                count = count,
            ),
            Deed::Encrypt => tr!(
                "Encrypting {count} item",
                "Encrypting {count} items",
                count = count,
            ),
            Deed::Decrypt => tr!(
                "Decrypting {count} file",
                "Decrypting {count} files",
                count = count,
            ),
            Deed::Throw => tr!(
                "Moving {count} item to the {trash}",
                "Moving {count} items to the {trash}",
                count = count,
                trash = trash(),
            ),
            Deed::Restore => tr!(
                "Restoring {count} item",
                "Restoring {count} items",
                count = count,
            ),
            Deed::Sync => tr!(
                "Syncing {count} item",
                "Syncing {count} items",
                count = count,
            ),
            Deed::Rewrite => tr!(
                "Replacing text in {count} file",
                "Replacing text in {count} files",
                count = count,
            ),
            Deed::Remake => tr!(
                "Making {count} picture",
                "Making {count} pictures",
                count = count,
            ),
            Deed::Link => tr!("Making {count} link", "Making {count} links", count = count),
            Deed::Date => tr!(
                "Changing the date of {count} item",
                "Changing the dates of {count} items",
                count = count
            ),
            Deed::Undo => tr!("Undoing").into(),
            Deed::Redo => tr!("Redoing").into(),
        }
    }

    pub fn done(self, done: usize, all: usize) -> String {
        match done {
            0 => self.nothing().into(),
            _ if done == all => self.whole(all),
            _ => self.part(done, all),
        }
    }

    pub fn nothing(self) -> &'static str {
        match self {
            Deed::Copy { .. } => tr!("Nothing copied"),
            Deed::Move { .. } | Deed::Throw => tr!("Nothing moved"),
            Deed::Extract { .. } => tr!("Nothing extracted"),
            Deed::Encrypt => tr!("Nothing encrypted"),
            Deed::Decrypt => tr!("Nothing decrypted"),
            Deed::Restore => tr!("Nothing restored"),
            Deed::Sync => tr!("Nothing synced"),
            Deed::Rewrite => tr!("Nothing replaced"),
            Deed::Remake => tr!("No picture was made"),
            Deed::Link => tr!("No link was made"),
            Deed::Date => tr!("No date was changed"),
            Deed::Undo => tr!("Nothing undone"),
            Deed::Redo => tr!("Nothing redone"),
        }
    }

    fn whole(self, count: usize) -> String {
        match self {
            Deed::Copy { to } => tr!(
                "Copied {count} item to {place}",
                "Copied {count} items to {place}",
                count = count,
                place = to,
            ),
            Deed::Move { to } => tr!(
                "Moved {count} item to {place}",
                "Moved {count} items to {place}",
                count = count,
                place = to,
            ),
            Deed::Extract { to: Some(to) } => tr!(
                "Extracted {count} item to {place}",
                "Extracted {count} items to {place}",
                count = count,
                place = to,
            ),
            Deed::Extract { to: None } => tr!(
                "Extracted {count} item",
                "Extracted {count} items",
                count = count,
            ),
            Deed::Encrypt => tr!(
                "Encrypted {count} item",
                "Encrypted {count} items",
                count = count,
            ),
            Deed::Decrypt => tr!(
                "Decrypted {count} file",
                "Decrypted {count} files",
                count = count,
            ),
            Deed::Throw => tr!(
                "Moved {count} item to the {trash}",
                "Moved {count} items to the {trash}",
                count = count,
                trash = trash(),
            ),
            Deed::Restore => tr!(
                "Restored {count} item",
                "Restored {count} items",
                count = count,
            ),
            Deed::Sync => tr!("Synced {count} item", "Synced {count} items", count = count),
            Deed::Rewrite => tr!(
                "Replaced text in {count} file",
                "Replaced text in {count} files",
                count = count,
            ),
            Deed::Remake => tr!(
                "Made {count} picture",
                "Made {count} pictures",
                count = count
            ),
            Deed::Link => tr!("Made {count} link", "Made {count} links", count = count),
            Deed::Date => tr!(
                "Changed the date of {count} item",
                "Changed the dates of {count} items",
                count = count
            ),
            Deed::Undo => tr!("Undone {count} item", "Undone {count} items", count = count),
            Deed::Redo => tr!("Redone {count} item", "Redone {count} items", count = count),
        }
    }

    fn part(self, done: usize, all: usize) -> String {
        let done = number(done);
        match self {
            Deed::Copy { to } => tr!(
                "Copied {done} of {count} item to {place}",
                "Copied {done} of {count} items to {place}",
                count = all,
                done = done,
                place = to,
            ),
            Deed::Move { to } => tr!(
                "Moved {done} of {count} item to {place}",
                "Moved {done} of {count} items to {place}",
                count = all,
                done = done,
                place = to,
            ),
            Deed::Extract { .. } => tr!(
                "Extracted {done} of {count} item",
                "Extracted {done} of {count} items",
                count = all,
                done = done,
            ),
            Deed::Encrypt => tr!(
                "Encrypted {done} of {count} item",
                "Encrypted {done} of {count} items",
                count = all,
                done = done,
            ),
            Deed::Decrypt => tr!(
                "Decrypted {done} of {count} file",
                "Decrypted {done} of {count} files",
                count = all,
                done = done,
            ),
            Deed::Throw => tr!(
                "Moved {done} of {count} item to the {trash}",
                "Moved {done} of {count} items to the {trash}",
                count = all,
                done = done,
                trash = trash(),
            ),
            Deed::Restore => tr!(
                "Restored {done} of {count} item",
                "Restored {done} of {count} items",
                count = all,
                done = done,
            ),
            Deed::Sync => tr!(
                "Synced {done} of {count} item",
                "Synced {done} of {count} items",
                count = all,
                done = done,
            ),
            Deed::Rewrite => tr!(
                "Replaced text in {done} of {count} file",
                "Replaced text in {done} of {count} files",
                count = all,
                done = done,
            ),
            Deed::Remake => tr!(
                "Made {done} of {count} picture",
                "Made {done} of {count} pictures",
                count = all,
                done = done,
            ),
            Deed::Link => tr!(
                "Made {done} of {count} link",
                "Made {done} of {count} links",
                count = all,
                done = done,
            ),
            Deed::Date => tr!(
                "Changed the date of {done} of {count} item",
                "Changed the dates of {done} of {count} items",
                count = all,
                done = done,
            ),
            Deed::Undo => tr!(
                "Undone {done} of {count} item",
                "Undone {done} of {count} items",
                count = all,
                done = done,
            ),
            Deed::Redo => tr!(
                "Redone {done} of {count} item",
                "Redone {done} of {count} items",
                count = all,
                done = done,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_deed_says_how_far_it_came() {
        let to = "Work";
        for (deed, doing, nothing, part, whole) in [
            (
                Deed::Link,
                "Making 3 links",
                "No link was made",
                "Made 1 of 3 links",
                "Made 3 links",
            ),
            (
                Deed::Date,
                "Changing the dates of 3 items",
                "No date was changed",
                "Changed the dates of 1 of 3 items",
                "Changed the dates of 3 items",
            ),
            (
                Deed::Copy { to },
                "Copying 3 items to Work",
                "Nothing copied",
                "Copied 1 of 3 items to Work",
                "Copied 3 items to Work",
            ),
            (
                Deed::Move { to },
                "Moving 3 items to Work",
                "Nothing moved",
                "Moved 1 of 3 items to Work",
                "Moved 3 items to Work",
            ),
            (
                Deed::Extract { to: None },
                "Extracting 3 items",
                "Nothing extracted",
                "Extracted 1 of 3 items",
                "Extracted 3 items",
            ),
            (
                Deed::Encrypt,
                "Encrypting 3 items",
                "Nothing encrypted",
                "Encrypted 1 of 3 items",
                "Encrypted 3 items",
            ),
            (
                Deed::Decrypt,
                "Decrypting 3 files",
                "Nothing decrypted",
                "Decrypted 1 of 3 files",
                "Decrypted 3 files",
            ),
            (
                Deed::Restore,
                "Restoring 3 items",
                "Nothing restored",
                "Restored 1 of 3 items",
                "Restored 3 items",
            ),
            (
                Deed::Sync,
                "Syncing 3 items",
                "Nothing synced",
                "Synced 1 of 3 items",
                "Synced 3 items",
            ),
            (
                Deed::Rewrite,
                "Replacing text in 3 files",
                "Nothing replaced",
                "Replaced text in 1 of 3 files",
                "Replaced text in 3 files",
            ),
            (
                Deed::Remake,
                "Making 3 pictures",
                "No picture was made",
                "Made 1 of 3 pictures",
                "Made 3 pictures",
            ),
            (
                Deed::Undo,
                "Undoing",
                "Nothing undone",
                "Undone 1 of 3 items",
                "Undone 3 items",
            ),
            (
                Deed::Redo,
                "Redoing",
                "Nothing redone",
                "Redone 1 of 3 items",
                "Redone 3 items",
            ),
        ] {
            assert_eq!(deed.doing(3), doing);
            assert_eq!(
                [0, 1, 3].map(|done| deed.done(done, 3)),
                [nothing, part, whole]
            );
        }
        let one = Deed::Extract { to: Some(to) };
        assert_eq!(one.done(1, 1), "Extracted 1 item to Work");
        let trash = trash();
        assert_eq!(
            Deed::Throw.doing(1),
            format!("Moving 1 item to the {trash}")
        );
        assert_eq!(
            [0, 1, 2].map(|done| Deed::Throw.done(done, 2)),
            [
                "Nothing moved".to_string(),
                format!("Moved 1 of 2 items to the {trash}"),
                format!("Moved 2 items to the {trash}"),
            ]
        );
    }
}
