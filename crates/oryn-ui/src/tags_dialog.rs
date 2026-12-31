use organza::{El, FONT_SEMIBOLD, NodeId, Role, Slot, Ui, div, rgb, text};
use oryn_words::{later, tr, translated};

use crate::dialog::{self, Bar, field, labelled, title, typed};
use crate::icons::Glyph;
use crate::kit::{Kit, SMALL, at, line};
use crate::message::Message;
use crate::tags::{Tag, Tags, dot};
use crate::work::Work;

const ROWS: f32 = 330.;

const COLOURS: [(&str, u32); 12] = [
    (later!("Red"), 0xff453a),
    (later!("Orange"), 0xff9f0a),
    (later!("Yellow"), 0xffd60a),
    (later!("Green"), 0x34c759),
    (later!("Blue"), 0x0a84ff),
    (later!("Purple"), 0xbf5af2),
    (later!("Grey"), 0x8e8e93),
    (later!("Pink"), 0xff375f),
    (later!("Light blue"), 0x64d2ff),
    (later!("Indigo"), 0x5e5ce6),
    (later!("Brown"), 0xac8e68),
    (later!("Mint"), 0x63e6be),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TagEdit {
    List,
    New,
    Change(String),
    Remove(String),
    Colour(u32),
}

struct Form {
    before: Option<String>,
    name: Slot,
    colour: u32,
    swatches: [Slot; COLOURS.len()],
    waits: bool,
}

enum Page {
    List,
    Form(Form),
    Doomed { name: String, waits: bool },
}

pub(crate) struct TagsDialog {
    kit: Kit,
    pub node: NodeId,
    bar: Bar,
    body: Slot,
    add: Slot,
    tags: Tags,
    page: Page,
    once: bool,
}

impl TagsDialog {
    pub fn open(ui: &mut Ui, kit: &Kit, tags: Tags, once: bool) -> TagsDialog {
        let (body, bar) = (Slot::default(), Bar::default());
        let content = div().flex_col().px(22.).pt(20.).pb(16.).child(
            kit.widgets
                .scroll_area(div().slot(&body).flex_col().gap(14.))
                .max_h(ROWS + 80.)
                .min_h_0(),
        );
        let node = dialog::open(ui, kit, tr!("Edit tags"), (460., None), content, &bar);
        let mut dialog = TagsDialog {
            kit: kit.clone(),
            node,
            bar,
            body,
            add: Slot::default(),
            tags,
            page: Page::List,
            once,
        };
        dialog.show_list(ui);
        dialog
    }

    fn show_list(&mut self, ui: &mut Ui) {
        self.page = Page::List;
        let (kit, body) = (&self.kit, at(&self.body));
        ui.clear_children(body);
        self.add = Slot::default();
        let list = self.tags.list();
        let rows = list
            .iter()
            .map(|tag| row(kit, tag, self.tags.count(&tag.name)));
        let none = text(tr!("There are no tags.")).text_color(kit.colors.muted);
        let rows = div()
            .flex_col()
            .children(rows)
            .when(list.is_empty(), |el| el.child(none));
        let add = dialog::button(kit, tr!("Add a tag"), Message::EditTags(TagEdit::New));
        ui.append(body, title(tr!("Tags")));
        ui.append(body, rows);
        ui.append(body, div().flex_row().child(add.slot(&self.add)));
        self.bar.calm(ui, kit);
        self.bar.show(ui, kit, tr!("Done"), true, "", false);
        self.bar.offer_cancel(ui, false);
        ui.focus(at(&self.add));
    }

    fn show_form(&mut self, ui: &mut Ui, before: Option<&Tag>) {
        let (kit, body) = (&self.kit, at(&self.body));
        let form = Form {
            before: before.map(|tag| tag.name.clone()),
            name: Slot::default(),
            colour: before.map_or_else(|| self.free_colour(), |tag| tag.color),
            swatches: Default::default(),
            waits: false,
        };
        let swatches = COLOURS.iter().zip(&form.swatches);
        let swatches = swatches.map(|(&(name, colour), slot)| {
            let message = Message::EditTags(TagEdit::Colour(colour));
            kit.swatch(translated(name), rgb(colour), message)
                .slot(slot)
        });
        let swatches = div()
            .role(Role::Group)
            .access_label(tr!("Colour"))
            .flex_row()
            .flex_wrap()
            .gap(6.)
            .children(swatches);
        let head = match before {
            Some(_) => tr!("Change the tag"),
            None => tr!("New tag"),
        };
        let name = before.map_or("", |tag| &tag.name);
        let name = field(kit, tr!("Name"), name, &form.name);
        ui.clear_children(body);
        ui.append(body, title(head));
        ui.append(body, labelled(kit, tr!("Name"), name));
        ui.append(body, labelled(kit, tr!("Colour"), swatches));
        ui.focus(at(&form.name));
        self.page = Page::Form(form);
        self.bar.calm(ui, &self.kit);
        self.bar.offer_cancel(ui, true);
        self.show_colour(ui);
        self.retype(ui);
    }

    fn free_colour(&self) -> u32 {
        let mut colours = COLOURS.iter().map(|&(_, colour)| colour);
        let taken = |colour: &u32| self.tags.list().iter().any(|tag| tag.color == *colour);
        let free = colours.find(|colour| !taken(colour));
        free.unwrap_or(COLOURS[0].1)
    }

    fn show_colour(&self, ui: &mut Ui) {
        if let Page::Form(form) = &self.page {
            for ((_, colour), swatch) in COLOURS.iter().zip(&form.swatches) {
                (self.kit).choose_swatch(ui, at(swatch), *colour == form.colour);
            }
        }
    }

    fn ask(&mut self, ui: &mut Ui, name: String, count: usize) {
        let (kit, body) = (&self.kit, at(&self.body));
        let words = tr!(
            "{count} file loses it. The file itself stays.",
            "{count} files lose it. The files themselves stay.",
            count = count
        );
        ui.clear_children(body);
        ui.append(body, title(&tr!("Delete the tag “{name}”?", name = name)));
        ui.append(body, text(words).text_color(kit.colors.muted));
        self.bar.warn(ui);
        self.bar.show(ui, kit, tr!("Delete"), true, "", false);
        self.bar.offer_cancel(ui, true);
        self.bar.focus(ui);
        self.page = Page::Doomed { name, waits: false };
    }

    pub fn retype(&mut self, ui: &mut Ui) {
        if let Page::Form(form) = &mut self.page {
            form.waits = false;
            let named = !typed(ui, &form.name).trim().is_empty();
            self.bar.show(ui, &self.kit, tr!("Save"), named, "", false);
        }
    }

    pub fn edit(&mut self, ui: &mut Ui, edit: TagEdit) -> Option<Work> {
        match edit {
            TagEdit::List => {}
            TagEdit::New => self.show_form(ui, None),
            TagEdit::Change(name) => {
                let tag = self.tags.list().iter().find(|tag| tag.name == name)?;
                self.show_form(ui, Some(&tag.clone()));
            }
            TagEdit::Remove(name) => match self.tags.count(&name) {
                0 => return Some(Work::DropTag(name)),
                count => self.ask(ui, name, count),
            },
            TagEdit::Colour(colour) => {
                if let Page::Form(form) = &mut self.page {
                    form.colour = colour;
                }
                self.show_colour(ui);
                self.retype(ui);
            }
        }
        None
    }

    pub fn goes_back(&mut self, ui: &mut Ui) -> bool {
        let back = !self.once && !matches!(self.page, Page::List);
        if back {
            self.show_list(ui);
        }
        back
    }

    pub fn work(&mut self, ui: &Ui) -> Result<Option<Work>, ()> {
        match &mut self.page {
            Page::List => Ok(None),
            Page::Form(form) => {
                let name = typed(ui, &form.name).trim().to_string();
                if name.is_empty() || std::mem::replace(&mut form.waits, true) {
                    return Err(());
                }
                Ok(Some(Work::PutTag {
                    before: form.before.clone(),
                    tag: Tag {
                        name,
                        color: form.colour,
                    },
                }))
            }
            Page::Doomed { name, waits } => match std::mem::replace(waits, true) {
                true => Err(()),
                false => Ok(Some(Work::DropTag(name.clone()))),
            },
        }
    }

    pub fn show(&mut self, ui: &mut Ui, tags: &Tags) {
        self.tags = tags.clone();
        if matches!(self.page, Page::List) {
            self.show_list(ui);
        }
    }

    pub fn kept(&mut self, ui: &mut Ui, trouble: Option<&str>) -> bool {
        let waited = match &mut self.page {
            Page::List => false,
            Page::Form(Form { waits, .. }) | Page::Doomed { waits, .. } => std::mem::take(waits),
        };
        match trouble {
            Some(why) => {
                let word = match self.page {
                    Page::List => tr!("Done"),
                    Page::Form(_) => tr!("Save"),
                    Page::Doomed { .. } => tr!("Delete"),
                };
                self.bar.show(ui, &self.kit, word, true, why, true);
                false
            }
            None if self.once => waited,
            None => {
                if waited {
                    self.show_list(ui);
                }
                false
            }
        }
    }
}

fn row(kit: &Kit, tag: &Tag, count: usize) -> El {
    let name = &tag.name;
    let files = match count {
        0 => tr!("No files").to_string(),
        count => tr!("{count} file", "{count} files", count = count),
    };
    let edit = |glyph, label: &str, edit| kit.icon_button(glyph, 16., label, edit);
    div()
        .role(Role::Group)
        .access_label(name)
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .gap(6.)
        .py(4.)
        .border_b(1.)
        .border_color(kit.colors.line)
        .child(dot(tag.color))
        .child(
            line(name)
                .flex_1()
                .min_w_0()
                .pl(4.)
                .font_weight(FONT_SEMIBOLD),
        )
        .child(
            text(files)
                .text_size(SMALL)
                .text_color(kit.colors.muted)
                .whitespace_nowrap(),
        )
        .child(edit(
            Glyph::Pencil,
            &tr!("Change {name}", name = name),
            Message::EditTags(TagEdit::Change(name.clone())),
        ))
        .child(edit(
            Glyph::Trash,
            &tr!("Remove {name}", name = name),
            Message::EditTags(TagEdit::Remove(name.clone())),
        ))
}
