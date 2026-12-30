//! Properties: what the selected files are, how large, where, and from when.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use organza::style::Display;
use organza::{El, KeyModifiers, NodeId, Role, Slot, Ui, div, text};
use organza_files::local_time;

use crate::dialog::{self, Bar, title};
use crate::folder::Open;
use crate::format;
use crate::kind::{Kind, kind};
use crate::kit::{Kit, at, show};
use crate::message::Message;
use crate::rights::{Change, Rights, RightsPart};
use crate::symbol::{Frame, Symbol};
use crate::work::{Selected, Work};

/// Files that the host should look at for Properties. It answers with
/// [`Window::examined`], again each time it knows more, until `stop` is set.
///
/// [`Window::examined`]: crate::Window::examined
#[derive(Clone, Debug)]
pub struct ExamineRequest {
    pub ticket: u32,
    pub files: Selected,
    pub stop: Arc<AtomicBool>,
}

/// What the host knows about the files so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    /// The bytes in all of them, with all that is in the folders.
    pub size: u64,
    /// How many files and folders are in the folders.
    pub files: u64,
    pub folders: u64,
    /// Whether some of the folders are still to be counted.
    pub counting: bool,
    /// Whether something in them could not be read.
    pub partial: bool,
    /// Whether other disks are in them, which are not counted.
    pub elsewhere: bool,
    /// When a single one was made, in seconds since 1970 in UTC.
    pub created: Option<i64>,
    /// What a single link leads to.
    pub link: Option<String>,
    /// What may be done with the files, but for the links among them.
    pub rights: Option<Rights>,
}

const WIDTH: f32 = 460.;
const SYMBOL: Frame = Frame {
    width: 40.,
    height: 44.,
    folder: 40.,
    radius: 6.,
};
const COUNTING: &str = "Counting…";

/// A line of facts, which is hidden while there is nothing to say.
#[derive(Default)]
struct Row {
    row: Slot,
    words: Slot,
}

impl Row {
    fn el(&self, kit: &Kit, label: &str) -> El {
        div()
            .slot(&self.row)
            .flex_row()
            .gap(10.)
            .child(
                text(label)
                    .w(84.)
                    .flex_shrink_0()
                    .text_color(kit.colors.dim),
            )
            .child(text("").slot(&self.words).flex_1().min_w_0())
            .hidden()
    }

    fn say(&self, ui: &mut Ui, words: &str) {
        ui.set_text(at(&self.words), words);
        show(ui, at(&self.row), Display::Flex, !words.is_empty());
    }
}

/// How many of the selected files are of each sort.
struct Chosen {
    files: usize,
    folders: usize,
    links: usize,
}

impl Chosen {
    fn new(open: &Open) -> Chosen {
        let mut chosen = Chosen {
            files: 0,
            folders: 0,
            links: 0,
        };
        for entry in open.selection.iter() {
            let entry = open.entries.get(entry as usize);
            *match (entry.link, entry.folder) {
                (true, _) => &mut chosen.links,
                (false, true) => &mut chosen.folders,
                (false, false) => &mut chosen.files,
            } += 1;
        }
        chosen
    }

    fn words(&self) -> String {
        count([
            (self.files, "file"),
            (self.folders, "folder"),
            (self.links, "link"),
        ])
    }
}

/// Counts of things, such as "3 files, 1 folder", without those that are none.
fn count<const N: usize>(things: [(usize, &str); N]) -> String {
    let there = things.into_iter().filter(|(count, _)| *count > 0);
    let words = there.map(|(count, thing)| {
        let ending = if count == 1 { "" } else { "s" };
        format!("{} {thing}{ending}", format::number(count))
    });
    words.collect::<Vec<_>>().join(", ")
}

/// A size as the window writes it, and in bytes.
fn size_words(bytes: u64) -> String {
    match count([(bytes as usize, "byte")]) {
        none if none.is_empty() => "0 bytes".into(),
        bytes_too => format!("{} ({bytes_too})", format::size(bytes)),
    }
}

pub(crate) struct PropertiesDialog {
    kit: Kit,
    pub node: NodeId,
    ticket: u32,
    stop: Arc<AtomicBool>,
    /// The time on the clock of the user.
    now: i64,
    chosen: Chosen,
    size: Row,
    inside: Row,
    link: Row,
    created: Row,
    /// The files that can be changed, which are all but the links.
    files: Selected,
    body: Slot,
    rights: Option<RightsPart>,
    bar: Bar,
}

impl Drop for PropertiesDialog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl PropertiesDialog {
    /// Shows what the listing knows of `files`, which are the ones that are
    /// selected in `open`. The rest comes with the answer to the request.
    pub fn open(
        ui: &mut Ui,
        kit: &Kit,
        open: &Open,
        files: Selected,
        ticket: u32,
    ) -> (PropertiesDialog, ExamineRequest) {
        let chosen = Chosen::new(open);
        let name = match &files.names[..] {
            [name] => name.clone(),
            names => format::items(names.len()),
        };
        let single = open.selection.single();
        let single = single.map(|entry| open.entries.get(entry as usize));
        let what = match single {
            Some(file) if file.link => None,
            Some(file) => Some(kind(file.name, file.folder)),
            None => None,
        };
        let words = match &what {
            Some(Kind::Folder) => "Folder".into(),
            Some(Kind::Document { words, .. }) => words.clone(),
            None if single.is_some() => "Link".into(),
            None => chosen.words(),
        };
        let [size, inside, place, link, created, modified] = <[Row; 6]>::default();
        let (symbol, body, bar) = (Symbol::default(), Slot::default(), Bar::default());
        let head = div()
            .flex_row()
            .items_center()
            .gap(14.)
            .child(symbol.el(kit, SYMBOL).when(what.is_none(), El::hidden))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap(2.)
                    .child(title(&name))
                    .child(text(words).text_color(kit.colors.muted)),
            );
        let facts = div()
            .flex_col()
            .gap(7.)
            .child(size.el(kit, "Size"))
            .child(inside.el(kit, "Contains"))
            .child(place.el(kit, "Where"))
            .child(link.el(kit, "Leads to"))
            .child(created.el(kit, "Created"))
            .child(modified.el(kit, "Modified"));
        let (label, inbox) = (format!("Properties of {name}"), kit.inbox.clone());
        let content = div()
            .slot(&body)
            .role(Role::Group)
            .access_label(&label)
            .focusable()
            .tab_index(-1)
            // The Enter of Alt+Enter may still be held, so it is on no control.
            .on_key(move |ui, body, key| {
                let plain = key.modifiers() == KeyModifiers::default();
                let confirms = plain && key.name == "enter" && ui.focused() == Some(body);
                if confirms {
                    inbox.send(ui, Message::Confirm);
                }
                confirms
            })
            .overflow_y_scroll()
            .flex_col()
            .gap(18.)
            .p(22.)
            .child(head)
            .child(facts);
        let node = dialog::open(ui, kit, &label, (WIDTH, None), content, &bar);
        bar.show(ui, kit, "Close", true, "", false);
        bar.offer_cancel(ui, false);
        ui.focus(at(&body));
        if let Some(kind) = &what {
            symbol.show(ui, kind, None);
        }
        if chosen.folders > 0 {
            size.say(ui, COUNTING);
            inside.say(ui, COUNTING);
        } else if chosen.files > 0 {
            size.say(ui, &size_words(open.selection.size()));
        }
        place.say(ui, open.path());
        if let Some(file) = single {
            modified.say(ui, &format::date(local_time(file.modified), open.now));
        }
        let mut plain = files.clone();
        if chosen.links > 0 {
            let all = open.selection.iter();
            let all = all.map(|entry| open.entries.get(entry as usize));
            let links: HashSet<_> = all.filter(|e| e.link).map(|e| e.name).collect();
            plain.names.retain(|name| !links.contains(&name[..]));
        }
        let stop = Arc::<AtomicBool>::default();
        let request = ExamineRequest {
            ticket,
            files,
            stop: stop.clone(),
        };
        let dialog = PropertiesDialog {
            kit: kit.clone(),
            node,
            ticket,
            stop,
            now: open.now,
            chosen,
            size,
            inside,
            link,
            created,
            files: plain,
            body,
            rights: None,
            bar,
        };
        (dialog, request)
    }

    /// Shows what the host has found, if it is about these files.
    pub fn show(&mut self, ui: &mut Ui, ticket: u32, found: Result<Traits, String>) {
        if ticket != self.ticket {
            return;
        }
        let traits = match found {
            Ok(traits) => traits,
            Err(why) => {
                self.size.say(ui, "");
                self.inside.say(ui, "");
                return self.bar.show(ui, &self.kit, "Close", true, &why, true);
            }
        };
        let created = traits.created.map(local_time);
        let created = created.map(|at| format::date(at, self.now));
        self.created.say(ui, &created.unwrap_or_default());
        self.link
            .say(ui, traits.link.as_deref().unwrap_or_default());
        if self.chosen.files + self.chosen.folders == 0 {
            return;
        }
        let size = size_words(traits.size);
        let size = match (traits.size, traits.partial) {
            (0, _) if traits.counting => COUNTING.into(),
            (_, _) if traits.counting => format!("{size} so far"),
            (0, true) => String::new(),
            (_, true) => format!("At least {size}"),
            (_, false) => size,
        };
        let left_out = [
            (traits.partial, "Not all of it can be read"),
            (traits.elsewhere, "Other disks in it are not counted"),
        ];
        let left_out = left_out.iter().filter(|(is, _)| *is && !traits.counting);
        let words = left_out.map(|(_, words)| *words);
        let words = Some(&size[..])
            .filter(|size| !size.is_empty())
            .into_iter()
            .chain(words);
        self.size.say(ui, &words.collect::<Vec<_>>().join(". "));
        let inside = count([
            (traits.files as usize, "file"),
            (traits.folders as usize, "folder"),
        ]);
        let inside = match (self.chosen.folders, &inside[..]) {
            (0, _) => "",
            (_, _) if traits.counting => COUNTING,
            (_, "") if traits.partial || traits.elsewhere => "",
            (_, "") => "Nothing",
            (_, inside) => inside,
        };
        self.inside.say(ui, inside);
        // What the user changes meanwhile must not go with the next answer.
        if let (None, Some(rights)) = (&self.rights, traits.rights) {
            let (folders, links) = (self.chosen.folders > 0, self.chosen.links > 0);
            let body = at(&self.body);
            let part = RightsPart::new(ui, &self.kit, body, rights, folders, links);
            self.rights = Some(part);
        }
    }

    /// Changes something about the rights, and what the buttons do.
    pub fn change(&mut self, ui: &mut Ui, how: impl FnOnce(&mut RightsPart, &mut Ui)) {
        let Some(rights) = &mut self.rights else {
            return;
        };
        how(rights, ui);
        let (works, changes) = match rights.change() {
            None => (false, true),
            Some(change) => (true, change != Change::default()),
        };
        let word = if changes { "Change" } else { "Close" };
        let note = if works {
            ""
        } else {
            "Type three digits from 0 to 7"
        };
        self.bar.show(ui, &self.kit, word, works, note, !works);
        self.bar.offer_cancel(ui, changes);
    }

    /// What to do when the dialog closes, unless what is typed is no permissions.
    pub fn work(&self) -> Result<Option<Work>, ()> {
        let Some(rights) = &self.rights else {
            return Ok(None);
        };
        let change = rights.change().ok_or(())?;
        let files = self.files.clone();
        Ok((change != Change::default()).then_some(Work::Permit { files, change }))
    }
}
