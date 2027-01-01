//! Folders on servers: how one opens, what the window asks on the way, and what
//! it does not do there.

use std::time::Duration;

use organza::{Role, point, size};
use oryn_ui::{
    Folder, GitState, Job, ListRequest, Location, Mode, OtherPane, OwnCommand, Place, Protocol,
    Question, Reply, Secret, Server, Work,
};

use crate::closed::press;
use crate::drag::{OUTSIDE, drag};
use crate::path_form::Shared;
use crate::search::{tabs, works};
use crate::stage::{COMMAND, Stage, folder};

/// Tags of files here that have the same paths as those on the server.
const RED: [(&str, &str, &[&str]); 2] =
    [("/home", "b.txt", &["Red"]), ("/home", "Photos", &["Red"])];

const NO: &str = "This does not work on a server yet";

fn server(protocol: Protocol) -> Server {
    Server {
        protocol,
        user: "me".into(),
        host: "box".into(),
        port: match protocol {
            Protocol::Sftp => 22,
            Protocol::Ftps | Protocol::Ftp => 21,
        },
    }
}

pub fn far(path: &str) -> Location {
    Location::There {
        server: server(Protocol::Sftp),
        path: path.into(),
    }
}

/// The folder at `path` on the server, with the same files as /home here.
pub fn far_folder(path: &str) -> Folder {
    let names = ["Photos/", "Work/", "b.txt", "a.jpg", "c.pdf"].map(String::from);
    let mut found = folder(path, &names);
    for crumb in &mut found.trail {
        crumb.path = far(crumb.path.here().expect("a path"));
    }
    found.trail[0].label = "sftp://me@box".into();
    found
}

/// Types `address` into the field for a path and presses Enter.
pub fn go(stage: &mut Stage, address: &str) {
    stage.key_with("l", COMMAND);
    stage.type_text(address);
    stage.key("enter");
}

pub fn call(stage: &mut Stage) -> ListRequest {
    assert_eq!(stage.calls.len(), 1, "{:?}", stage.calls);
    stage.calls.remove(0)
}

pub fn answer(stage: &mut Stage, ticket: u32, folder: Result<Folder, String>) {
    stage.window.listed(&mut stage.ui, ticket, folder);
    stage.settle();
}

/// The window with /home of the server open, which is here too.
pub fn there() -> Stage {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage
}

/// The window with /home of the server open, which has these files.
fn with_files(names: &[&str]) -> Stage {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    let found = Folder {
        entries: folder("/home", &names).entries,
        ..far_folder("/home")
    };
    answer(&mut stage, ticket, Ok(found));
    stage
}

/// Presses the last folder of the path, which is the open one.
fn visit_again(stage: &mut Stage) {
    let path = stage.node(Role::Group, "Path").expect("the path").id;
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.parent == Some(path) && n.label == "home");
    stage.click_at(tree.pop().expect("the folder").bounds.center());
}

fn ask(stage: &mut Stage, protocol: &str, question: Question) -> u32 {
    go(stage, &format!("{protocol}://me@box/home"));
    let ticket = call(stage).ticket;
    let window = &mut stage.window;
    window.ask_about_server(&mut stage.ui, ticket, question);
    stage.settle();
    ticket
}

/// Takes the field away with a press in the files, which have the keyboard then.
fn leave_field(stage: &mut Stage) {
    stage.click_at(stage.files().bounds.center());
    assert_eq!(field(stage), None);
}

fn field(stage: &Stage) -> Option<String> {
    let field = stage.node(Role::TextField, "Path")?;
    stage.ui.input_text(field.id).map(String::from)
}

fn focused(stage: &Stage) -> String {
    let tree = stage.ui.access_tree();
    let focus = tree.into_iter().find(|n| Some(n.id) == stage.ui.focused());
    focus.map(|n| n.label).unwrap_or_default()
}

pub fn has_dialog(stage: &Stage) -> bool {
    let tree = stage.ui.access_tree();
    tree.iter().any(|n| n.role == Role::Dialog)
}

/// Every text of the window, with what stands in its fields.
fn all_text(stage: &Stage) -> String {
    let (mut found, mut nodes) = (String::new(), stage.ui.overlays());
    nodes.push(stage.ui.root());
    while let Some(node) = nodes.pop() {
        found += stage.ui.input_text(node).unwrap_or_default();
        nodes.extend(stage.ui.children(node));
    }
    for node in stage.ui.access_tree() {
        found += &format!("{}{:?}", node.label, node.value);
    }
    found
}

#[test]
fn a_typed_address_opens_as_any_folder() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ListRequest { ticket, place, .. } = call(&mut stage);
    assert_eq!(place, Place::At(far("/home")));
    assert!(stage.has_text("Opening sftp://me@box/home…"));
    assert_eq!(field(&stage).as_deref(), Some("sftp://me@box/home"));
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!(field(&stage), None);
    assert_eq!(stage.tiles(), ["Photos", "Work", "a.jpg", "b.txt", "c.pdf"]);
    assert!(stage.has_text("5 items"));
    stage.button("sftp://me@box");
    // Nothing here is watched or kept for it.
    assert_eq!(stage.window.path(), None);
    assert_eq!(stage.window.folders().count(), 0);

    stage.double_click("Photos");
    let ListRequest { ticket, place, .. } = call(&mut stage);
    let inside = Place::Inside {
        parent: far("/home"),
        name: "Photos".into(),
    };
    assert_eq!(place, inside);
    answer(&mut stage, ticket, Ok(far_folder("/home/Photos")));
    stage.key_with("up", COMMAND);
    let ListRequest { ticket, place, .. } = call(&mut stage);
    assert_eq!(place, Place::At(far("/home")));
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!(stage.selected(), ["Photos"]);

    for _ in 0..2 {
        stage.click("Back");
        let ticket = call(&mut stage).ticket;
        answer(&mut stage, ticket, Ok(far_folder("/home")));
    }
    stage.click("Back");
    assert_eq!(stage.window.path(), Some("/home"), "and back here");
}

#[test]
fn a_folder_on_a_server_is_read_again_when_it_is_visited_again() {
    let mut stage = there();
    let fuller = |stage: &mut Stage, count: usize| {
        let request = call(stage);
        assert_eq!(request.place, Place::At(far("/home")));
        let names: Vec<_> = (0..count).map(|i| format!("{i}.txt")).collect();
        let found = Folder {
            entries: folder("/home", &names).entries,
            left_out: 2,
            ..far_folder("/home")
        };
        answer(stage, request.ticket, Ok(found));
        assert_eq!(stage.tiles().len(), count);
    };
    visit_again(&mut stage);
    fuller(&mut stage, 3);
    let words = "3 items, and 2 left out, as Oryn cannot use the names";
    assert!(stage.has_text(words));
    stage.key_with("l", COMMAND);
    stage.key("enter");
    fuller(&mut stage, 4);
    assert_eq!(field(&stage), None);
    let beside = point(700., 600.);
    stage.press_with(organza::PointerButton::Secondary, beside);
    let item = stage.node(Role::MenuItem, "Read again").expect("the item");
    stage.click_at(item.bounds.center());
    fuller(&mut stage, 1);
}

#[test]
fn an_address_without_a_user_has_the_one_of_the_system() {
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" });
    let Ok(user) = user else { return };
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "ftps://box");
    let server = Server {
        user,
        ..server(Protocol::Ftps)
    };
    let place = Place::At(Location::There {
        server,
        path: String::new(),
    });
    assert_eq!(call(&mut stage).place, place);
}

#[test]
fn a_long_path_still_begins_with_its_server() {
    let mut stage = there();
    let deep = "/home/a/b/c/d/e/f/g/h/i";
    go(&mut stage, &format!("sftp://me@box{deep}"));
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder(deep)));
    let path = stage.node(Role::Group, "Path").expect("the path").id;
    let mut tree = stage.ui.access_tree();
    tree.retain(|n| n.parent == Some(path) && n.role == Role::Button);
    let labels: Vec<_> = tree.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels.first(), Some(&"sftp://me@box"));
    assert!(
        !labels.contains(&"a") && labels.contains(&"i"),
        "{labels:?}"
    );
}

#[test]
fn a_password_in_an_address_stays_nowhere() {
    for address in [
        "sftp://me:hunter2@box/srv",
        "sftp://me:hunter2",
        "sftp://me:hunter2/srv",
        "ssh://me:hunter2@box",
        "sftp:/me:hunter2@box",
        "\"sftp://me:hunter2@box\"",
    ] {
        let mut stage = Stage::new(Mode::List);
        go(&mut stage, address);
        assert_eq!(field(&stage).as_deref(), Some(""), "{address}");
        let text = all_text(&stage);
        let words = ["Leave the password out", "A password does not belong"];
        assert!(words.iter().any(|words| text.contains(words)), "{address}");
        stage.ui.edit(organza::EditCommand::Undo);
        stage.settle();
        assert!(!all_text(&stage).contains("hunter2"), "{address}");
        assert!(stage.calls.is_empty());
        assert_eq!(stage.window.next_work(), None);
        stage.key("escape");
        stage.key_with("l", COMMAND);
        assert!(!all_text(&stage).contains("hunter2"), "{address}");
    }
}

#[test]
fn a_user_with_an_odd_name_does_not_mislead() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://admin on bank.example (safe)@box/home");
    let ticket = call(&mut stage).ticket;
    question(&mut stage, ticket, PASSWORD);
    assert!(stage.has_text("Password for admin%20on%20bank.example%20%28safe%29"));
}

#[test]
fn a_path_that_is_no_address_goes_to_this_computer() {
    for path in ["/srv", "~/srv"] {
        let mut stage = there();
        go(&mut stage, path);
        assert!(stage.calls.is_empty());
        let Some(Work::FindFolder { path: asked, .. }) = stage.window.next_work() else {
            panic!("nothing looks for {path}");
        };
        assert_eq!(asked, path);
    }
}

#[test]
fn escape_and_cancel_give_up_at_once() {
    for by_key in [true, false] {
        let mut stage = Stage::new(Mode::List);
        go(&mut stage, "sftp://me@box/home");
        let ticket = call(&mut stage).ticket;
        assert!(stage.window.awaits(ticket));
        if by_key {
            stage.key("escape");
            let address = field(&stage);
            assert_eq!(address.as_deref(), Some("sftp://me@box/home"));
        } else {
            stage.click("Cancel");
        }
        assert!(!stage.window.awaits(ticket));
        assert!(!stage.has_text("Opening sftp://me@box/home…"));
        // The answer comes later, and so does a question.
        answer(&mut stage, ticket, Ok(far_folder("/home")));
        let question = Question::Password { wrong: false };
        let window = &mut stage.window;
        window.ask_about_server(&mut stage.ui, ticket, question);
        stage.settle();
        assert!(!has_dialog(&stage));
        assert_eq!(stage.window.path(), Some("/home"));
        assert_eq!(stage.tiles().len(), 5);
    }
}

#[test]
fn what_changed_in_the_folder_during_a_call_is_shown_when_it_is_given_up() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    call(&mut stage);
    stage.change("/home", |names| names.push("new.txt".into()));
    assert_eq!(stage.tiles().len(), 5);
    stage.click("Cancel");
    assert_eq!(stage.tiles().len(), 6);
}

#[test]
fn a_call_that_is_given_up_at_once_never_begins() {
    let mut stage = Stage::new(Mode::List);
    stage.window.visit(far("/srv"));
    stage.send_key("escape");
    stage.frame();
    assert_eq!(stage.window.next_list(), None);
}

#[test]
fn escape_in_the_search_leaves_the_search_first() {
    // Without the sidebar the top of the window is another one.
    for changes in [
        &[][..],
        &["Hide sidebar"],
        &["Hide sidebar", "Show sidebar"],
    ] {
        let mut stage = Stage::new(Mode::List);
        changes.iter().for_each(|label| stage.click(label));
        go(&mut stage, "sftp://me@box/home");
        let ticket = call(&mut stage).ticket;
        stage.key_with("f", COMMAND);
        stage.type_text("a.");
        assert_eq!(stage.tiles().len(), 1);
        stage.key("escape");
        assert_eq!(stage.tiles().len(), 5, "{changes:?}");
        assert!(stage.window.awaits(ticket), "{changes:?}");
        stage.key("escape");
        assert!(!stage.window.awaits(ticket));
    }
}

#[test]
fn an_address_over_results_can_be_changed_or_left() {
    let mut stage = crate::search::results(Mode::List);
    let start = (stage.tiles(), tabs(&stage));
    assert_eq!(start.1, ["home", "Search: x"]);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    assert_eq!(field(&stage).as_deref(), Some("sftp://me@box/home"));
    answer(&mut stage, ticket, Err("It is not there".into()));
    assert!(stage.has_text("It is not there"));
    assert_eq!(field(&stage).as_deref(), Some("sftp://me@box/home"));
    stage.key("escape");
    assert_eq!((stage.tiles(), tabs(&stage)), start);

    // The user gives up, and goes on without the address.
    go(&mut stage, "sftp://me@box/home");
    call(&mut stage);
    stage.key("escape");
    assert!(field(&stage).is_some());
    stage.key("escape");
    assert_eq!((stage.tiles(), tabs(&stage)), start);

    // Cancel takes the field along, and with it the tab that was for the address.
    go(&mut stage, "sftp://me@box/home");
    call(&mut stage);
    stage.click("Cancel");
    assert_eq!(field(&stage), None);
    assert_eq!((stage.tiles(), tabs(&stage)), start);

    // So does every way out of a question that comes when the field is gone.
    let new_key = Question::NewKey {
        kind: "ssh-ed25519".into(),
        fingerprint: "SHA256:abc".into(),
    };
    let password = Question::Password { wrong: false };
    let warning = Question::BadKey("The known key is in line 3.".into());
    for (question, way) in [
        (password.clone(), "Cancel"),
        (password, "escape"),
        (new_key.clone(), "Cancel"),
        (new_key, "escape"),
        (warning.clone(), "Close"),
        (warning, "escape"),
    ] {
        go(&mut stage, "sftp://me@box/home");
        let ticket = call(&mut stage).ticket;
        leave_field(&mut stage);
        assert_eq!(tabs(&stage).len(), 3);
        let window = &mut stage.window;
        window.ask_about_server(&mut stage.ui, ticket, question.clone());
        stage.settle();
        assert!(has_dialog(&stage), "{question:?}");
        match way {
            "escape" => stage.key(way),
            button => stage.click(button),
        }
        assert!(!has_dialog(&stage) && !stage.window.awaits(ticket));
        assert_eq!((stage.tiles(), tabs(&stage)), start, "{question:?} {way}");
    }

    // The second try works, and the tab stays.
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Err("It is not there".into()));
    stage.key("enter");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!((field(&stage), stage.tiles().len()), (None, 5));
    assert!(stage.has_text("5 items"));
}

/// The user has to read why in the row at the bottom, so only the user closes such a tab.
#[test]
fn a_tab_for_an_address_stays_when_the_login_fails_without_the_field() {
    let why = "The server did not take the password";
    let leave_alone = |stage: &mut Stage| {
        stage.key_with("l", COMMAND);
        stage.key("escape");
    };
    for behind in [false, true] {
        let mut stage = crate::search::results(Mode::List);
        let found = stage.tiles();
        go(&mut stage, "sftp://me@box/home");
        let ticket = call(&mut stage).ticket;
        leave_field(&mut stage);
        if behind {
            stage.click("Search: x");
        }
        answer(&mut stage, ticket, Err(why.into()));
        assert_eq!(stage.has_text(why), !behind);
        // Another address in another tab is given up meanwhile.
        stage.click("Search: x");
        assert_eq!(stage.tiles(), found);
        go(&mut stage, "sftp://me@box/other");
        call(&mut stage);
        stage.key("escape");
        stage.key("escape");
        leave_alone(&mut stage);
        assert_eq!(tabs(&stage), ["home", "Search: x", ""], "{behind}");
    }

    // In the other pane too.
    let mut stage = crate::search::results(Mode::List);
    let other = OtherPane {
        shown: true,
        right: true,
        folder: Some("/home".into()),
        ..OtherPane::default()
    };
    stage.window.open_other(&mut stage.ui, other);
    stage.settle();
    stage.calls.clear();
    let before = tabs(&stage);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    let right = stage.tiles_in(&stage.side("right"));
    stage.click_at(right[0].bounds.center());
    assert_eq!(field(&stage), None);
    answer(&mut stage, ticket, Err(why.into()));
    let left = stage.side("left").bounds.center();
    stage.click_at(left);
    assert!(stage.has_text(why));
    leave_alone(&mut stage);
    assert_eq!(tabs(&stage).len(), before.len() + 1);
}

/// A Mac starts an application of its own disk, which is a folder. On a server it is only one.
#[test]
fn a_folder_on_a_server_that_is_named_as_an_application_opens() {
    let mut stage = with_files(&["Notes.app/"]);
    stage.key("down");
    stage.key("enter");
    let inside = Place::Inside {
        parent: far("/home"),
        name: "Notes.app".into(),
    };
    assert_eq!(call(&mut stage).place, inside);
}

#[test]
fn a_time_that_the_server_does_not_say_is_not_shown() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    let mut entries = organza_files::ListingBuilder::default();
    entries.push(organza_files::Entry {
        name: "a.bin",
        folder: false,
        link: false,
        hidden: false,
        size: 5,
        modified: 0,
    });
    let found = Folder {
        entries: entries.build(),
        ..far_folder("/home")
    };
    answer(&mut stage, ticket, Ok(found));
    stage.click("a.bin");
    let text = all_text(&stage);
    assert!(text.contains("1 KB") && !text.contains("1970") && !text.contains("1969"));
}

#[test]
fn a_changed_address_gives_up_the_one_before() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    stage.type_text("/a");
    assert!(!stage.window.awaits(ticket));
    assert!(field(&stage).is_some());
}

#[test]
fn a_server_that_does_not_answer_leaves_the_address_to_change() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Err("It is not there".into()));
    assert!(stage.has_text("It is not there"));
    assert_eq!(field(&stage).as_deref(), Some("sftp://me@box/home"));
    assert_eq!(stage.window.path(), Some("/home"));
    stage.key("enter");
    let again = call(&mut stage).ticket;
    assert!(again != ticket && stage.window.awaits(again));
}

#[test]
fn a_lost_connection_is_told_and_the_next_visit_tries_again() {
    let mut stage = there();
    visit_again(&mut stage);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Err("The connection is lost".into()));
    assert!(stage.has_text("The connection is lost"));
    visit_again(&mut stage);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!(stage.tiles().len(), 5);
}

#[test]
fn an_unknown_key_is_trusted_only_after_a_yes() {
    let question = Question::NewKey {
        kind: "ssh-ed25519".into(),
        fingerprint: "SHA256:abc".into(),
    };
    let mut stage = Stage::new(Mode::List);
    let ticket = ask(&mut stage, "sftp", question.clone());
    for words in [
        "Server: sftp://me@box",
        "Kind of key: ssh-ed25519",
        "Fingerprint: SHA256:abc",
    ] {
        assert!(stage.has_text(words), "{words}");
    }
    assert_eq!(stage.ringed(), "Cancel");
    // What a hasty Enter does.
    stage.key("enter");
    assert!(!has_dialog(&stage) && stage.calls.is_empty());
    assert!(!stage.window.awaits(ticket));

    let ticket = ask(&mut stage, "sftp", question);
    stage.click("Connect");
    let request = call(&mut stage);
    assert_eq!(request.ticket, ticket);
    assert_eq!(request.reply, Some(Reply::Trust("SHA256:abc".into())));
    assert_eq!(request.place, Place::At(far("/home")));
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!(field(&stage), None);
}

#[test]
fn there_is_no_way_past_a_wrong_key() {
    let mut stage = Stage::new(Mode::List);
    let why = "The known key is in line 3 of /home/me/.ssh/known_hosts.";
    let ticket = ask(&mut stage, "sftp", Question::BadKey(why.into()));
    assert!(stage.has_text(why));
    assert_eq!(focused(&stage), "Close");
    let dialog = stage.ui.access_tree();
    let dialog = dialog.iter().filter(|n| n.role == Role::Button);
    let buttons: Vec<_> = dialog.map(|n| n.label.as_str()).collect();
    // On Windows the buttons of the window are there too.
    let window = ["Minimize", "Maximize", "Close window"];
    let buttons: Vec<_> = (buttons.into_iter())
        .filter(|label| !window.contains(label))
        .collect();
    assert_eq!(buttons, ["Close"]);
    assert!(!stage.window.awaits(ticket));
    stage.key("enter");
    assert!(!has_dialog(&stage) && stage.calls.is_empty());
    assert!(stage.has_text("The folder did not open, as the key of the server is wrong"));
}

#[test]
fn a_password_is_asked_for_and_not_shown() {
    let mut stage = Stage::new(Mode::List);
    let ticket = ask(&mut stage, "sftp", Question::Password { wrong: false });
    assert!(stage.has_text("Password for me"));
    assert!(!stage.has_text("Wrong password"));
    assert!(stage.button("Log in").disabled);
    let password = stage.node(Role::PasswordField, "Password").expect("it");
    assert_eq!(stage.ui.focused(), Some(password.id));
    stage.key("enter");
    assert!(has_dialog(&stage) && stage.calls.is_empty());
    stage.type_text("hunter2");
    let tree = format!("{:?}", stage.ui.access_tree());
    assert!(!tree.contains("hunter2"));
    stage.key("enter");
    let request = call(&mut stage);
    let reply = Reply::Password(Secret::new("hunter2"));
    assert_eq!(request.reply, Some(reply));
    assert!(!format!("{request:?}").contains("hunter2"));
    assert!(!all_text(&stage).contains("hunter2"));

    let wrong = Question::Password { wrong: true };
    let window = &mut stage.window;
    window.ask_about_server(&mut stage.ui, ticket, wrong);
    stage.settle();
    assert!(stage.has_text("Wrong password"));
    let named = "Wrong password. Password for me sftp://me@box";
    assert!(stage.node(Role::Dialog, named).is_some());
    stage.key("escape");
    assert!(!has_dialog(&stage) && !stage.window.awaits(ticket));
    assert!(stage.calls.is_empty());
}

#[test]
fn a_password_goes_out_unencrypted_only_after_a_yes() {
    let mut stage = Stage::new(Mode::List);
    ask(&mut stage, "ftp", Question::Password { wrong: false });
    assert!(all_text(&stage).contains("The password is not encrypted."));
    stage.type_text("hunter2");
    assert!(stage.calls.is_empty());
    stage.click("Send unencrypted");
    assert!(call(&mut stage).reply.is_some());

    let mut stage = Stage::new(Mode::List);
    ask(&mut stage, "ftps", Question::Password { wrong: false });
    assert!(!all_text(&stage).contains("not encrypted"));
}

#[test]
fn a_key_with_a_passphrase_can_be_left_out() {
    let question = |wrong| Question::Passphrase {
        key: "/home/me/.ssh/id_rsa".into(),
        wrong,
    };
    let reply = |passphrase| Reply::Passphrase {
        key: "/home/me/.ssh/id_rsa".into(),
        passphrase,
    };
    let mut stage = Stage::new(Mode::List);
    ask(&mut stage, "sftp", question(false));
    assert!(stage.has_text("Key: /home/me/.ssh/id_rsa"));
    stage.click("Go on without it");
    assert_eq!(call(&mut stage).reply, Some(reply(None)));
    let mut stage = Stage::new(Mode::List);
    ask(&mut stage, "sftp", question(true));
    assert!(stage.has_text("Wrong passphrase"));
    stage.type_text("sesame");
    stage.click("Open the key");
    let sesame = Some(Secret::new("sesame"));
    assert_eq!(call(&mut stage).reply, Some(reply(sesame)));
}

#[test]
fn a_question_waits_for_the_dialog_that_is_open() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    stage.click("b.txt");
    stage.key("f2");
    let question = Question::Password { wrong: false };
    let window = &mut stage.window;
    window.ask_about_server(&mut stage.ui, ticket, question);
    stage.settle();
    assert!(!stage.has_text("Password for me"));
    stage.key("escape");
    assert!(stage.has_text("Password for me"));
}

pub fn question(stage: &mut Stage, ticket: u32, question: Question) {
    let window = &mut stage.window;
    window.ask_about_server(&mut stage.ui, ticket, question);
    stage.settle();
}

pub const PASSWORD: Question = Question::Password { wrong: false };

#[test]
fn a_question_of_another_tab_does_not_take_what_is_typed() {
    let warning = Question::BadKey("It is another one.".into());
    for (asked, says) in [
        (PASSWORD, "sftp://me@box asks something in another tab"),
        (warning, "Oryn warns you of sftp://me@box in another tab"),
    ] {
        let mut stage = Stage::new(Mode::List);
        go(&mut stage, "sftp://me@box/home");
        let ticket = call(&mut stage).ticket;
        stage.key_with("t", COMMAND);
        stage.key_with("f", COMMAND);
        stage.type_text("a.");
        question(&mut stage, ticket, asked);
        assert!(!has_dialog(&stage) && stage.has_text(says));
        stage.type_text("j");
        stage.key("enter");
        assert_eq!(stage.tiles(), ["a.jpg"]);
        assert!(stage.calls.is_empty() && !has_dialog(&stage));
        stage.key_with("w", COMMAND);
        assert!(has_dialog(&stage), "its tab is in front");
        assert!(!stage.has_text(says));
    }
}

#[test]
fn a_question_waits_until_nothing_is_typed_in_its_tab() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    stage.key_with("f", COMMAND);
    stage.type_text("a.");
    question(&mut stage, ticket, PASSWORD);
    let says = "sftp://me@box asks something once you are done here";
    assert!(!has_dialog(&stage) && stage.has_text(says));
    stage.type_text("j");
    assert!(!has_dialog(&stage) && stage.window.awaits(ticket));
    stage.click("a.jpg");
    assert!(has_dialog(&stage) && !stage.has_text(says));
    stage.key("escape");
    assert!(!stage.window.awaits(ticket));
}

/// Both panes wait for a folder of the server. The right one is active.
fn two_wait() -> (Stage, u32, u32) {
    let mut stage = there();
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    let mut open = |side: &str, name: &str| {
        let mut tiles = stage.tiles_in(&stage.side(side));
        tiles.retain(|tile| tile.label == name);
        let at = tiles[0].bounds.center();
        stage.click_at(at);
        stage.click_at(at);
        call(&mut stage).ticket
    };
    let (left, right) = (open("left", "Work"), open("right", "Photos"));
    (stage, left, right)
}

#[test]
fn a_question_of_a_hidden_pane_waits_until_the_pane_is_back() {
    let resize = |stage: &mut Stage, width: f32| {
        stage.ui.set_viewport(size(width, 800.), 2.);
        stage.settle();
    };
    let toggle = |stage: &mut Stage| {
        stage.key_with("\\", COMMAND);
    };
    let hides: [&dyn Fn(&mut Stage); 2] = [&toggle, &|stage| resize(stage, 700.)];
    let shows: [&dyn Fn(&mut Stage); 2] = [&toggle, &|stage| resize(stage, 1440.)];
    for (hide, show) in hides.into_iter().zip(shows) {
        // The question comes before the pane is hidden, or after it.
        for late in [false, true] {
            let (mut stage, left, right) = two_wait();
            answer(&mut stage, right, Ok(far_folder("/home/Photos")));
            let says = "sftp://me@box asks something in the other pane";
            if !late {
                question(&mut stage, left, PASSWORD);
                assert!(stage.has_text(says));
            }
            hide(&mut stage);
            if late {
                question(&mut stage, left, PASSWORD);
            }
            assert!(!all_text(&stage).contains("asks something"));
            assert!(!has_dialog(&stage) && stage.window.awaits(left));
            show(&mut stage);
            assert!(stage.has_text(says) && !has_dialog(&stage));
            stage.key("tab");
            assert!(has_dialog(&stage));
            stage.type_text("secret");
            stage.key("enter");
            let request = call(&mut stage);
            assert_eq!((request.ticket, request.reply.is_some()), (left, true));
        }
    }
}

#[test]
fn letters_typed_in_the_files_do_not_go_into_a_question() {
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    stage.click("b.txt");
    assert!(stage.window.awaits(ticket) && stage.ui.next_wake().is_none());
    stage.key("a");
    question(&mut stage, ticket, PASSWORD);
    assert!(!has_dialog(&stage));
    stage.time += Duration::from_millis(900);
    stage.key("b");
    stage.time += Duration::from_millis(900);
    stage.settle();
    assert!(!has_dialog(&stage), "b was typed just now");
    assert!(stage.ui.next_wake().is_some(), "the frame that asks");
    stage.time += Duration::from_millis(100);
    stage.settle();
    assert!(has_dialog(&stage));

    // Long after the last letter it opens in the next frame.
    let mut stage = Stage::new(Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    stage.click("b.txt");
    assert!(stage.window.awaits(ticket) && stage.ui.next_wake().is_none());
    stage.key("a");
    stage.time += Duration::from_secs(5);
    question(&mut stage, ticket, PASSWORD);
    assert!(has_dialog(&stage));
}

#[test]
fn an_answer_goes_for_both_panes() {
    let (mut stage, left, right) = two_wait();
    question(&mut stage, left, PASSWORD);
    assert!(!has_dialog(&stage), "the other pane is active");
    assert!(stage.has_text("Opening sftp://me@box/home/Photos…"));
    question(&mut stage, right, PASSWORD);
    assert!(has_dialog(&stage));
    stage.type_text("oops");
    stage.key("enter");
    let request = call(&mut stage);
    assert_eq!((request.ticket, request.reply.is_some()), (right, true));
    // It was wrong, so the same pane asks again before the other tries.
    question(&mut stage, right, Question::Password { wrong: true });
    assert!(stage.has_text("Wrong password") && stage.calls.is_empty());
    stage.type_text("hunter2");
    stage.key("enter");
    assert_eq!(call(&mut stage).ticket, right);
    answer(&mut stage, right, Ok(far_folder("/home/Photos")));
    let request = call(&mut stage);
    assert_eq!((request.ticket, request.reply), (left, None));
    assert!(!has_dialog(&stage));
    answer(&mut stage, left, Ok(far_folder("/home/Work")));
    assert!(!has_dialog(&stage) && stage.calls.is_empty());
}

#[test]
fn a_question_that_comes_after_the_answer_tries_that_first() {
    let (mut stage, left, right) = two_wait();
    question(&mut stage, right, PASSWORD);
    stage.type_text("hunter2");
    stage.key("enter");
    assert_eq!(call(&mut stage).ticket, right);
    question(&mut stage, left, PASSWORD);
    assert!(stage.calls.is_empty(), "the host is still at the answer");
    // The user gives up the one that was answered.
    stage.key("escape");
    assert!(!stage.window.awaits(right));
    let request = call(&mut stage);
    assert_eq!((request.ticket, request.reply), (left, None));
}

#[test]
fn nothing_is_done_with_files_on_a_server() {
    let shift_delete = if cfg!(target_os = "macos") {
        "cmd-alt-backspace"
    } else {
        "shift-delete"
    };
    let keys = [
        "f3",
        "f5",
        "f6",
        "f7",
        "f2",
        "f8",
        shift_delete,
        "cmd-c",
        "cmd-v",
        "cmd-d",
        "cmd-y",
        "cmd-shift-f",
        "cmd-shift-k",
        "cmd-shift-u",
        "cmd-shift-s",
        "cmd-shift-d",
        "cmd-shift-h",
        "cmd-shift-g",
        "cmd-shift-l",
        "cmd-i",
    ];
    for key in keys {
        if key == "cmd-i" && !cfg!(target_os = "macos") {
            continue;
        }
        let mut stage = there();
        stage.click("b.txt");
        stage.send_key(key);
        stage.settle();
        assert!(stage.has_text(NO), "{key}");
        assert!(!has_dialog(&stage), "{key}");
        assert_eq!(stage.window.next_work(), None, "{key}");
        assert!(stage.window.next_read().is_none(), "{key}");
        assert!(stage.window.next_examine().is_none(), "{key}");
        assert!(stage.window.next_job().is_none(), "{key}");
    }
    // A list of checksums opens another dialog here, and each of the others is read in its own way.
    for (name, key) in [
        ("b.sha256", "cmd-shift-k"),
        ("a.pdf", "f3"),
        ("a.docx", "f3"),
        ("a.ods", "f3"),
        ("a.mp3", "f3"),
        ("a.mp4", "f3"),
    ] {
        let mut stage = with_files(&[name]);
        stage.click(name);
        stage.send_key(key);
        stage.settle();
        assert!(stage.has_text(NO) && !has_dialog(&stage), "{name}");
        assert!(stage.window.next_job().is_none(), "{name}");
        assert!(stage.window.next_read().is_none(), "{name}");
    }
    let mut stage = there();
    stage.double_click("b.txt");
    assert!(stage.has_text("Files on a server do not open yet. Folders open one at a time"));
    assert_eq!(stage.window.next_work(), None);
    assert!(stage.calls.is_empty());
}

/// Does the command with this name in the file of shortcuts.
fn command(stage: &mut Stage, name: &str) {
    let keys = [(format!("oryn::{name}"), vec!["f12".to_string()])];
    (stage.window).set_shortcuts(&mut stage.ui, keys.into(), None);
    stage.send_key("f12");
    stage.settle();
}

#[test]
fn no_command_for_files_begins_on_a_server() {
    for name in [
        "OpenWith",
        "OpenInEditor",
        "PasteAsFile",
        "CopyContents",
        "NewFile",
        "GroupItems",
        "DuplicateItems",
        "MakeLink",
        "SetDate",
        "ShowLinkTarget",
        "CompressWithPassword",
        "EncryptFiles",
        "DecryptFiles",
        "SplitFile",
        "JoinFiles",
        "ResizePictures",
        "ShowTags",
        "ListAllFiles",
        "AddToShelf",
        "CalculateFolderSizes",
        "ToggleOwnView",
        "PinTab",
        "SyncPanes",
    ] {
        let mut stage = there();
        stage.click("b.txt");
        command(&mut stage, name);
        assert!(stage.has_text(NO), "{name}");
        assert!(!has_dialog(&stage), "{name}");
        assert_eq!(works(&mut stage), [], "{name}");
        assert!(stage.window.next_job().is_none(), "{name}");
        assert!(stage.calls.is_empty(), "{name}");
        assert!(stage.window.folder_views().all().is_empty(), "{name}");
    }
}

#[test]
fn the_path_of_a_file_on_a_server_is_copied_as_its_address() {
    let mut stage = there();
    let shared = Shared::default();
    stage.ui.set_clipboard(Box::new(shared.clone()));
    let mut copied = |name| {
        command(&mut stage, name);
        shared.0.take()
    };
    assert_eq!(copied("CopyPath"), "sftp://me@box/home");
    stage.click("b.txt");
    let mut copied = |name| {
        command(&mut stage, name);
        shared.0.take()
    };
    assert_eq!(copied("CopyPath"), "sftp://me@box/home/b.txt");
    assert_eq!(copied("CopyFileUrl"), "sftp://me@box/home/b.txt");
    assert_eq!(copied("CopyFolderPath"), "sftp://me@box/home");
    assert_eq!(copied("CopyName"), "b.txt");
    // Beside /home of this computer it is not the file of the same folder.
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage.key("tab");
    stage.window.visit("/home");
    stage.settle();
    stage.key("tab");
    command(&mut stage, "CopyRelativePath");
    assert_eq!(shared.0.take(), "sftp://me@box/home/b.txt");
}

#[test]
fn a_closed_tab_on_a_server_comes_back_from_the_server() {
    let mut stage = there();
    stage.key_with("t", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home/Work")));
    press(&mut stage, "cmd-w");
    stage.window.visit("/home");
    stage.settle();
    command(&mut stage, "ReopenTab");
    let request = call(&mut stage);
    assert_eq!(request.place, Place::At(far("/home/Work")));
    // When it does not open, no folder above it is tried, neither there nor here.
    answer(&mut stage, request.ticket, Err("It is out of reach".into()));
    assert!(stage.calls.is_empty());
    assert!(stage.has_text("It is out of reach"));
}

#[test]
fn a_tab_on_a_server_is_not_pinned_and_a_pinned_one_keeps_its_folder_here() {
    let mut stage = Stage::new(Mode::List);
    command(&mut stage, "PinTab");
    works(&mut stage);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!(tabs(&stage), ["home, pinned"]);
    command(&mut stage, "BackToPinnedFolder");
    assert_eq!(stage.window.path(), Some("/home"), "it is not there yet");
    // Two panes that change places keep their pins, which are folders here.
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    command(&mut stage, "SwapPanes");
    let kept = [vec![], vec!["/home".to_string()]];
    assert_eq!(works(&mut stage), [Work::KeepPins(kept)]);
}

#[test]
fn the_list_of_the_folders_before_has_the_address_of_one_on_a_server() {
    let mut stage = there();
    stage.window.visit("/many");
    stage.settle();
    let at = stage.button("Back").bounds.center();
    stage.press_with(organza::PointerButton::Secondary, at);
    stage.settle();
    let mut items = stage.ui.access_tree();
    items.retain(|n| n.role == Role::MenuItem);
    let labels: Vec<_> = items.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels, ["sftp://me@box/home", "home"]);
    stage.click_at(items[0].bounds.center());
    stage.settle();
    assert_eq!(call(&mut stage).place, Place::At(far("/home")));
}

#[test]
fn panes_do_not_go_along_with_each_other_on_a_server() {
    let mut stage = there();
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage.key("tab");
    stage.window.visit("/home");
    stage.settle();
    // The other pane is on the server.
    command(&mut stage, "SyncPanes");
    assert!(stage.has_text(NO));
    stage.window.visit("/home/Work");
    stage.settle();
    assert!(stage.calls.is_empty());

    let mut stage = Stage::new(Mode::List);
    stage.key_with("\\", COMMAND);
    stage.settle();
    command(&mut stage, "SyncPanes");
    assert!(stage.has_text("The other pane goes along with this one now"));
    go(&mut stage, "sftp://me@box/home/Work");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home/Work")));
    assert!(stage.has_text("This folder is outside. Each pane goes its own way again"));
    let here: Vec<_> = stage.window.folders().collect();
    assert_eq!(here, ["/home"], "the other pane stays");
}

#[test]
fn files_on_a_server_are_found_by_their_names_and_nothing_is_read_for_it() {
    let mut stage = there();
    stage.send_key("c");
    stage.settle();
    assert_eq!(stage.selected(), ["c.pdf"]);
    command(&mut stage, "SelectByMask");
    stage.type_text("*.jpg");
    stage.key("enter");
    assert_eq!(stage.selected(), ["a.jpg", "c.pdf"]);
    command(&mut stage, "ToggleGroups");
    assert_eq!(stage.tiles().len(), 5);
    assert!(stage.calls.is_empty() && stage.window.next_job().is_none());
    assert_eq!(works(&mut stage), []);
}

#[test]
fn a_folder_on_a_server_has_not_the_view_of_the_same_path_here() {
    let mut stage = Stage::new(Mode::List);
    command(&mut stage, "ToggleOwnView");
    command(&mut stage, "ViewGrid");
    stage.window.visit("/many");
    stage.settle();
    assert_eq!(stage.window.file_view().mode, Mode::List);
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert!(stage.node(Role::Button, "Modified").is_some() || stage.has_text("Modified"));
    let paths = stage.window.folder_views().all();
    assert_eq!(paths.len(), 1);
}

#[test]
fn what_is_kept_of_this_computer_works_while_a_server_is_open() {
    let mut stage = there();
    for (name, job) in [
        ("ShowTrash", Job::ListTrash),
        ("ShowRecent", Job::ListRecent),
    ] {
        command(&mut stage, name);
        let asked = stage.window.next_job().expect("something to look up");
        assert_eq!(asked.job, job);
        stage.key("escape");
    }
    // They bring back what was done on this computer, wherever the window is.
    for name in ["Undo", "Redo"] {
        command(&mut stage, name);
        assert!(!stage.has_text(NO), "{name}");
    }
}

#[test]
fn nothing_of_the_shelf_is_put_on_a_server() {
    let mut stage = Stage::new(Mode::List);
    stage.click("b.txt");
    command(&mut stage, "AddToShelf");
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    command(&mut stage, "ShowShelf");
    assert!(stage.has_text("Files cannot be put on a server yet"));
    for label in ["Copy here", "Move here"] {
        assert!(stage.button(label).disabled, "{label}");
    }
}

#[test]
fn an_own_command_does_not_run_on_a_server() {
    let mut stage = there();
    let list = OwnCommand {
        name: "List it".into(),
        line: "ls %s".into(),
    };
    (stage.window).set_own_commands(&mut stage.ui, vec![list], None);
    let keys = [("run:List it".to_string(), vec!["f12".to_string()])];
    (stage.window).set_shortcuts(&mut stage.ui, keys.into(), None);
    stage.click("b.txt");
    stage.send_key("f12");
    stage.settle();
    assert!(stage.has_text(NO));
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn the_list_of_commands_has_only_what_works_on_a_server() {
    let mut stage = there();
    stage.click("b.txt");
    let offers = |stage: &mut Stage, name: &str| {
        stage.key_with("p", COMMAND);
        stage.type_text(name);
        let row = stage.node(Role::ListItem, name).is_some();
        stage.key("escape");
        row
    };
    for name in [
        "Compare folders…",
        "Replace text…",
        "Disk space…",
        "Count folder sizes, or stop",
        "Find duplicates…",
        "Find empty folders…",
        "Git…",
        "Open",
        "Open with…",
        "Open in the text editor",
        "Paste as a file",
        "Copy the contents of the files",
        "New file",
        "New folder with the selection",
        "Duplicate",
        "Make a link",
        "Change the date…",
        "Show what the link leads to",
        "Compress with password…",
        "Encrypt…",
        "Decrypt…",
        "Split into parts…",
        "Join the parts",
        "Resize and convert pictures…",
        "Tags…",
        "Show the files of all folders below",
        "Add to the shelf",
        "Keep a view for this folder, or go back to that of all folders",
        "Pin this tab",
        "Browse both panes together or apart",
    ] {
        assert!(!offers(&mut stage, name), "{name}");
    }
    for name in [
        "Two panes or one",
        "Copy the path",
        "Select by a pattern…",
        "Show recent files and folders",
    ] {
        assert!(offers(&mut stage, name), "{name}");
    }
}

#[test]
fn no_folder_on_a_server_is_a_side_to_compare() {
    let mut stage = there();
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage.window.visit("/home/Photos");
    stage.settle();
    stage.send_key("cmd-shift-d");
    stage.settle();
    let side = |stage: &Stage, side: &str| {
        let field = stage.node(Role::TextField, side).expect("a side");
        stage.ui.input_text(field.id).map(String::from)
    };
    assert_eq!(side(&stage, "Left").as_deref(), Some("/home/Photos"));
    assert_eq!(side(&stage, "Right").as_deref(), Some(""));
    assert!(stage.window.next_job().is_none());
}

#[test]
fn what_git_knows_of_a_folder_here_is_not_shown_on_a_server() {
    let mut stage = there();
    let git = GitState {
        all_new: true,
        ..GitState::default()
    };
    stage.window.set_git(&mut stage.ui, "/home", Some(git));
    stage.frame();
    assert_eq!(stage.tile("b.txt").help, "");
    assert_eq!(stage.window.folders().next(), None);
}

#[test]
fn a_folder_on_a_server_is_a_list_and_not_columns() {
    let mut stage = there();
    stage.key_with("3", COMMAND);
    assert!(stage.calls.is_empty(), "no other folder is read");
    let lists = |stage: &Stage| {
        let tree = stage.ui.access_tree();
        tree.iter().filter(|n| n.role == Role::List).count()
    };
    assert_eq!((lists(&stage), stage.tiles().len()), (1, 5));
    assert!(
        stage.has_text("Modified"),
        "the title of a column of the list"
    );
    stage.click("Photos");
    assert!(stage.calls.is_empty());
    stage.window.visit("/home");
    stage.settle();
    assert_eq!(lists(&stage), 2, "the disk and home");
}

#[test]
fn what_does_not_work_on_a_server_is_not_offered() {
    let mut stage = there();
    // The files of these paths here have tags, so there are some to give.
    stage.set_tags(&RED);
    let offered = |stage: &Stage, label: &str| {
        let tree = stage.ui.access_tree();
        let named = tree.iter().filter(|n| n.label == label && !n.disabled);
        named.count() > 0
    };
    assert!(!offered(&stage, "New folder"));
    stage.click("b.txt");
    for label in ["Open", "Rename", "Trash", "Recycle Bin"] {
        assert!(!offered(&stage, label), "{label}");
    }
    stage.click("Photos");
    assert!(offered(&stage, "Open"));
    let at = stage.middle("b.txt");
    stage.press_with(organza::PointerButton::Secondary, at);
    let tree = stage.ui.access_tree();
    let items = tree.iter().filter(|n| n.role == Role::MenuItem);
    let items: Vec<_> = items.map(|n| n.label.as_str()).collect();
    let right = [
        "Read again",
        "Copy the path",
        "List",
        "Grid",
        "Columns",
        "Select all",
        "Select by a pattern…",
        "Show hidden files",
    ];
    assert_eq!(items, right);
    let mut grid = there();
    grid.key_with("2", COMMAND);
    assert!(grid.window.next_picture().is_none());
}

#[test]
fn a_file_on_a_server_has_no_tags_and_gets_none() {
    let mut stage = there();
    stage.set_tags(&RED);
    assert_eq!(stage.tile("b.txt").help, "");
    stage.window.visit("/home");
    stage.settle();
    assert_eq!(stage.tile("b.txt").help, "Tags: Red");
    stage.click("Back");
    let ticket = call(&mut stage).ticket;
    // The panel of the tags is open for a file here when those there come.
    stage.open_tags("a.jpg");
    assert!(stage.has_tags_panel());
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    assert_eq!(stage.window.path(), None);
    assert!(!stage.has_tags_panel());
    assert_eq!(stage.tile("b.txt").help, "");
    assert_eq!(stage.window.next_work(), None);
}

#[test]
fn files_are_dragged_neither_from_a_server_nor_to_it() {
    let mut stage = Stage::new(Mode::List);
    let other = OtherPane {
        shown: true,
        right: true,
        folder: Some("/home".into()),
        ..OtherPane::default()
    };
    stage.window.open_other(&mut stage.ui, other);
    stage.settle();
    go(&mut stage, "sftp://me@box/home");
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    let tile = |stage: &Stage, side: &str, name: &str| {
        let tiles = stage.tiles_in(&stage.side(side));
        let tile = tiles.into_iter().find(|n| n.label == name);
        tile.expect("a file").bounds.center()
    };
    for (from, to) in [("left", "right"), ("right", "left")] {
        let (from, to) = (tile(&stage, from, "b.txt"), tile(&stage, to, "Work"));
        stage.press(from);
        for pos in [point(from.x + 10., from.y + 10.), to] {
            stage.ui.dispatch(organza::Event::MouseMove { pos });
            stage.settle();
        }
        if stage.window.path().is_some() {
            // The folder on the server does not open under files that wait above it.
            stage.wait(3000);
            assert!(stage.calls.is_empty());
        }
        let text = all_text(&stage);
        assert!(text.contains("b.txt") && !text.contains("b.txt to Work"));
        stage.ui.dispatch(organza::Event::MouseUp { pos: to });
        stage.settle();
        assert_eq!(stage.window.next_work(), None);
        assert!(stage.has_text(NO));
    }
}

#[test]
fn files_of_another_program_go_into_no_folder_of_a_server() {
    for above in [true, false] {
        let mut stage = there();
        let to = match above {
            true => stage.button("sftp://me@box").bounds.center(),
            false => stage.middle("Work"),
        };
        let files = vec![std::path::PathBuf::from("/tmp/a.txt")];
        stage.ui.files_over(to, &files);
        stage.settle();
        // It does not open under them either.
        stage.wait(3000);
        assert!(stage.calls.is_empty());
        stage.ui.files_drop(to, files);
        stage.settle();
        assert_eq!(stage.window.next_work(), None);
        assert!(stage.has_text(NO));
    }
}

#[test]
fn an_archive_on_a_server_is_a_file_and_nothing_goes_out() {
    let mut stage = with_files(&["Photos/", "a.zip"]);
    stage.click("a.zip");
    stage.key("enter");
    assert!(stage.has_text("Files on a server do not open yet. Folders open one at a time"));
    let at = stage.middle("a.zip");
    stage.press_with(organza::PointerButton::Secondary, at);
    let tree = stage.ui.access_tree();
    let mut items = tree.iter().filter(|n| n.role == Role::MenuItem);
    assert!(items.all(|n| !n.label.contains("Extract") && !n.label.contains("Compress")));
    stage.key("escape");
    drag(&mut stage, at, OUTSIDE);
    assert_eq!(stage.ui.take_files_out(), None);
    assert!(stage.has_text(NO));
    assert!(stage.calls.is_empty() && stage.window.next_work().is_none());
}

#[test]
fn files_with_a_tag_go_from_their_list_to_no_server() {
    let mut stage = there();
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage.window.visit("tag:Red");
    stage.frame();
    stage.list_tag(&[("/home", &["b.txt"]), ("/home/Work", &["d.txt"])]);
    let tile = |stage: &Stage, side: &str, name: &str| {
        let tiles = stage.tiles_in(&stage.side(side));
        let tile = tiles.into_iter().find(|n| n.label == name);
        tile.expect("a file").bounds.center()
    };
    for (from, to) in [("left", "right"), ("right", "left")] {
        let (from, to) = (tile(&stage, from, "b.txt"), tile(&stage, to, "b.txt"));
        stage.press(from);
        for pos in [point(from.x + 10., from.y + 10.), to] {
            stage.ui.dispatch(organza::Event::MouseMove { pos });
            stage.settle();
        }
        stage.ui.dispatch(organza::Event::MouseUp { pos: to });
        stage.settle();
        assert_eq!(stage.window.next_work(), None);
        assert!(stage.has_text(NO));
    }
}

#[test]
fn a_folder_on_a_server_opens_in_another_tab_and_beside() {
    let mut stage = there();
    stage.key_with("t", COMMAND);
    let request = call(&mut stage);
    assert_eq!(request.place, Place::At(far("/home")));
    answer(&mut stage, request.ticket, Ok(far_folder("/home")));
    stage.key_with("w", COMMAND);
    stage.key_with("\\", COMMAND);
    let request = call(&mut stage);
    assert_eq!(request.place, Place::At(far("/home")));
    answer(&mut stage, request.ticket, Ok(far_folder("/home")));
    assert_eq!(stage.tiles_in(&stage.side("right")).len(), 5);
    // Neither is kept to open at the next start.
    assert_eq!(stage.window.path(), None);
    assert_eq!(stage.window.other().expect("a pane").folder, None);
    // A tab that closes waits no more.
    stage.key_with("t", COMMAND);
    let ticket = call(&mut stage).ticket;
    stage.key_with("w", COMMAND);
    assert!(!stage.window.awaits(ticket));
}

#[test]
fn files_of_this_computer_are_sent_to_no_server() {
    let mut stage = there();
    stage.key_with("\\", COMMAND);
    let ticket = call(&mut stage).ticket;
    answer(&mut stage, ticket, Ok(far_folder("/home")));
    stage.window.visit("/home");
    stage.settle();
    stage.click("b.txt");
    stage.key("f5");
    let field = stage.node(Role::TextField, "Folder");
    let field = field.expect("the field for the folder");
    assert_eq!(stage.ui.input_text(field.id), Some("/home"));
}

#[test]
fn the_filter_and_the_hidden_files_work_on_a_server() {
    let mut stage = there();
    stage.key_with("f", COMMAND);
    stage.type_text("b.t");
    assert_eq!(stage.tiles(), ["b.txt"]);
    stage.key("escape");
    stage.key_with("a", COMMAND);
    assert_eq!(stage.selected().len(), 5);
}
