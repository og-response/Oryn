//! The part of Properties that changes the permissions of files, or their
//! attributes on Windows.

use organza::{NodeId, Role, Slot, Ui, div, text};
use oryn_words::tr;

use crate::dialog::{field, note, typed};
use crate::kit::{Kit, SMALL, Tick, Ticked, at};
use crate::message::Message;

/// Which rights files have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightsKind {
    /// The mode of a file on macOS and Linux.
    Permissions,
    /// [`READ_ONLY`] and [`HIDDEN`] on Windows.
    Attributes,
}

pub const READ_ONLY: u32 = 1;
pub const HIDDEN: u32 = 2;

/// Setuid, setgid and sticky, which are shown and stay.
const SPECIAL: [(u32, &str); 3] = [(0o4000, "setuid"), (0o2000, "setgid"), (0o1000, "sticky")];
/// Read, write and execute for the owner, the group and others.
const MODE: u32 = 0o777;

/// The rights that some files have now, without the links among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rights {
    pub kind: RightsKind,
    /// What every one of them has.
    pub all: u32,
    /// What at least one of them has.
    pub any: u32,
}

/// What to do with the rights of files. What is in neither of the two stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub give: u32,
    pub take: u32,
    /// Whether what is in a folder gets its permissions too. A file in it never
    /// gains execute.
    pub contents: bool,
}

impl Change {
    /// What a file with the rights `bits` has after it.
    pub fn of(&self, bits: u32) -> u32 {
        bits & !self.take | self.give
    }

    /// The change that gives every file the permissions `mode`, whatever it has by then.
    fn to(mode: u32, contents: bool) -> Change {
        Change {
            give: mode,
            take: !mode & MODE,
            contents,
        }
    }
}

impl Rights {
    /// Whether the files have a right after the change.
    fn has(&self, change: &Change, bit: u32) -> Ticked {
        match (
            change.of(self.all) & bit != 0,
            change.of(self.any) & bit != 0,
        ) {
            (true, _) => Ticked::Yes,
            (false, true) => Ticked::Partly,
            (false, false) => Ticked::No,
        }
    }

    /// The change after a press on a right: all files get it, then none has it.
    /// Where only some have it now, the third press leaves it as it is.
    fn press(&self, change: &mut Change, bit: u32) {
        let (now, had) = (self.has(change, bit), self.any & bit != 0);
        change.give &= !bit;
        change.take &= !bit;
        match (now, had) {
            (Ticked::Partly, _) | (Ticked::No, false) => change.give |= bit,
            (Ticked::Yes, true) => change.take |= bit,
            // It is as it was before.
            (Ticked::Yes, false) | (Ticked::No, true) => {}
        }
    }

    /// The change, or none when the files have all of it already.
    fn needed(&self, change: Change) -> Change {
        let same = change.of(self.all) == self.all && change.of(self.any) == self.any;
        if same && !change.contents {
            Change::default()
        } else {
            change
        }
    }

    /// The permissions in octal, unless they are not the same in all files.
    fn octal(&self, change: &Change) -> Option<String> {
        let (all, any) = (change.of(self.all) & MODE, change.of(self.any) & MODE);
        (all == any).then(|| format!("{all:03o}"))
    }

    /// The special bits that are set, if any.
    fn special(&self) -> Option<String> {
        let set = SPECIAL.iter().filter(|(bit, _)| self.any & bit != 0);
        let names = set.map(|(_, name)| *name).collect::<Vec<_>>().join(", ");
        (!names.is_empty()).then(|| tr!("Also set, and kept: {names}", names = names))
    }

    /// The rows of rights: a name, and each right in it with its words.
    fn rows(&self) -> Vec<(&'static str, Vec<(u32, &'static str)>)> {
        match self.kind {
            RightsKind::Attributes => {
                let both = vec![(READ_ONLY, tr!("Read-only")), (HIDDEN, tr!("Hidden"))];
                vec![(tr!("Attributes"), both)]
            }
            RightsKind::Permissions => {
                let who = [(tr!("Owner"), 6), (tr!("Group"), 3), (tr!("Others"), 0)];
                let rights = [(4_u32, tr!("Read")), (2, tr!("Write")), (1, tr!("Execute"))];
                let row = |(name, shift)| (name, rights.map(|(bit, w)| (bit << shift, w)).to_vec());
                who.map(row).to_vec()
            }
        }
    }
}

/// The permissions that are typed as three digits from 0 to 7.
fn octal(typed: &str) -> Option<u32> {
    let typed = typed.trim();
    let digits = typed.len() == 3 && typed.bytes().all(|digit| (b'0'..=b'7').contains(&digit));
    digits.then(|| u32::from_str_radix(typed, 8).ok()).flatten()
}

/// What there is to know before the change.
fn notes(kind: RightsKind, folders: bool, links: bool) -> impl Iterator<Item = &'static str> {
    let inside = match kind {
        RightsKind::Permissions => {
            tr!(
                "Folders in it get the same permissions. Files in it never gain execute, and links in it stay as they are."
            )
        }
        RightsKind::Attributes => tr!("Read-only does not protect what is in a folder."),
    };
    let links = links.then_some(tr!("The selected links stay as they are."));
    folders.then_some(inside).into_iter().chain(links)
}

/// The part of the dialog, with what the user has changed in it.
pub(crate) struct RightsPart {
    kit: Kit,
    rights: Rights,
    change: Change,
    ticks: Vec<(u32, Tick)>,
    octal: Option<Slot>,
    contents: Option<Tick>,
    /// Whether what is typed is no permissions.
    bad: bool,
}

impl RightsPart {
    /// Adds the part to the end of the dialog. `folders` says whether there are
    /// folders among the files, and `links` whether there are links.
    pub fn new(
        ui: &mut Ui,
        kit: &Kit,
        dialog: NodeId,
        rights: Rights,
        folders: bool,
        links: bool,
    ) -> RightsPart {
        let mut ticks = Vec::new();
        let permissions = rights.kind == RightsKind::Permissions;
        let label = |words: &str| {
            text(words)
                .w(84.)
                .flex_shrink_0()
                .text_color(kit.colors.dim)
        };
        let mut part = div()
            .flex_col()
            .gap(9.)
            .pt(16.)
            .border_t(1.)
            .border_color(kit.colors.line);
        for (name, bits) in rights.rows() {
            let mut row = div()
                .role(Role::Group)
                .access_label(name)
                .flex_row()
                .items_center()
                .gap(10.)
                .child(label(name).access_hidden());
            for (bit, words) in bits {
                let tick = Tick::default();
                let el = tick.el(kit, words, Message::Right(bit));
                row = row.child(div().w(94.).flex_row().child(el));
                ticks.push((bit, tick));
            }
            part = part.child(row);
        }
        let octal = permissions.then(Slot::default);
        if let Some(slot) = &octal {
            let special = rights.special().unwrap_or_default();
            part = part.child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(10.)
                    .child(label(tr!("Octal")).access_hidden())
                    .child(div().w(84.).child(field(kit, tr!("Octal"), "", slot)))
                    .child(note(kit, &special).flex_1()),
            );
        }
        let contents = (permissions && folders).then(Tick::default);
        if let Some(tick) = &contents {
            let el = tick.el(kit, tr!("Apply to the contents"), Message::RightsInside);
            part = part.child(div().flex_row().child(el));
        }
        for words in notes(rights.kind, folders, links) {
            part = part.child(text(words).text_size(SMALL).text_color(kit.colors.dim));
        }
        ui.append(dialog, part);
        if let Some(slot) = &octal {
            ui.set_placeholder(at(slot), tr!("Mixed"));
        }
        let part = RightsPart {
            kit: kit.clone(),
            rights,
            change: Change::default(),
            ticks,
            octal,
            contents,
            bad: false,
        };
        part.show(ui);
        part.show_octal(ui);
        part
    }

    pub fn press(&mut self, ui: &mut Ui, bit: u32) {
        self.rights.press(&mut self.change, bit);
        self.bad = false;
        self.show(ui);
        self.show_octal(ui);
    }

    pub fn press_contents(&mut self, ui: &mut Ui) {
        self.change.contents = !self.change.contents;
        self.show(ui);
    }

    /// Takes over what is typed as the octal value.
    pub fn retype(&mut self, ui: &mut Ui) {
        let Some(slot) = &self.octal else { return };
        let typed = octal(&typed(ui, slot));
        self.bad = typed.is_none();
        if let Some(mode) = typed {
            self.change = Change::to(mode, self.change.contents);
        }
        self.show(ui);
    }

    /// What is to be changed: nothing, or None when it cannot be done.
    pub fn change(&self) -> Option<Change> {
        (!self.bad).then(|| self.rights.needed(self.change))
    }

    fn show(&self, ui: &mut Ui) {
        for (bit, tick) in &self.ticks {
            tick.show(ui, &self.kit, self.rights.has(&self.change, *bit));
        }
        if let Some(tick) = &self.contents {
            let on = if self.change.contents {
                Ticked::Yes
            } else {
                Ticked::No
            };
            tick.show(ui, &self.kit, on);
        }
    }

    fn show_octal(&self, ui: &mut Ui) {
        if let Some(slot) = &self.octal {
            let value = self.rights.octal(&self.change).unwrap_or_default();
            ui.set_input_text(at(slot), &value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn permissions(all: u32, any: u32) -> Rights {
        let kind = RightsKind::Permissions;
        Rights { kind, all, any }
    }

    #[test]
    fn a_press_goes_round_and_ends_where_it_began() {
        let give = |give| Change {
            give,
            ..Change::default()
        };
        let take = |take| Change {
            take,
            ..Change::default()
        };
        let none = Change::default();
        for (all, any, right) in [
            (0o4, 0o4, vec![take(0o4), none, take(0o4)]),
            (0, 0, vec![give(0o4), none, give(0o4)]),
            (0, 0o4, vec![give(0o4), take(0o4), none, give(0o4)]),
        ] {
            let (rights, mut change) = (permissions(all, any), none);
            for right in right {
                rights.press(&mut change, 0o4);
                assert_eq!(change, right, "{all:o} {any:o}");
            }
        }
    }

    #[test]
    fn a_change_leaves_each_file_what_the_user_has_not_touched() {
        // One file is 640 with setuid, and the other one is 755.
        let (one, other) = (0o4640, 0o755);
        let rights = permissions(one & other, one | other);
        let mut change = Change::default();
        assert_eq!(rights.octal(&change), None);
        rights.press(&mut change, 0o002);
        assert_eq!((change.of(one), change.of(other)), (0o4642, 0o757));
        let change = Change::to(0o600, false);
        assert_eq!((change.of(one), change.of(other)), (0o4600, 0o600));
        assert_eq!(rights.octal(&change).as_deref(), Some("600"));
        assert_eq!(rights.needed(change), change);
    }

    #[test]
    fn what_is_typed_is_what_a_file_gets_even_if_another_program_changed_it() {
        let rights = permissions(0o644, 0o644);
        let change = rights.needed(Change::to(0o600, false));
        assert_eq!(change.of(0o1755), 0o1600);
        let same = Change::to(0o644, false);
        assert_eq!(rights.needed(same), Change::default());
        let inside = Change::to(0o644, true);
        assert_eq!(rights.needed(inside), inside, "it is for the contents");
    }

    #[test]
    fn only_three_digits_from_0_to_7_are_permissions() {
        for (typed, right) in [
            ("644", Some(0o644)),
            (" 007 ", Some(7)),
            ("000", Some(0)),
            ("", None),
            ("64", None),
            ("0644", None),
            ("648", None),
            ("+64", None),
            ("٦٤٤", None),
        ] {
            assert_eq!(octal(typed), right, "{typed:?}");
        }
    }

    #[test]
    fn the_special_bits_are_named() {
        let named = |any| permissions(0, any).special();
        assert_eq!(named(0o777), None);
        assert_eq!(named(0o1777).as_deref(), Some("Also set, and kept: sticky"));
        let both = "Also set, and kept: setuid, setgid";
        assert_eq!(named(0o6755).as_deref(), Some(both));
    }
}
