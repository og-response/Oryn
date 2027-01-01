use std::time::Duration;

use oryn_ui::Mode;

use crate::stage::Stage;

fn stage(names: &[&str]) -> Stage {
    let mut stage = Stage::new(Mode::List);
    let names = names.iter().map(|name| String::from(*name)).collect();
    stage.disk.push(("/names", names));
    stage.window.visit("/names");
    stage.settle();
    stage
}

impl Stage {
    fn types(&mut self, word: &str) -> Vec<String> {
        for letter in word.chars() {
            match letter {
                ' ' => self.key("space"),
                letter => self.key(&letter.to_string()),
            };
            self.settle();
        }
        self.selected()
    }

    fn rest(&mut self) {
        self.time += Duration::from_secs(2);
        self.frame();
        self.frame();
    }
}

#[test]
fn typed_letters_go_to_the_first_name_that_starts_with_them() {
    let mut stage = stage(&["alpha.txt", "my file.txt", "my photo.jpg", "zoo.txt"]);
    assert_eq!(stage.types("z"), ["zoo.txt"]);
    stage.rest();
    assert_eq!(stage.types("MY p"), ["my photo.jpg"]);
    stage.rest();
    assert_eq!(stage.types("a"), ["alpha.txt"]);
}

#[test]
fn one_letter_goes_on_to_the_next_name_and_round() {
    let mut stage = stage(&["b1.txt", "b2.txt", "c.txt", "b3.txt"]);
    let right = ["b1.txt", "b2.txt", "b3.txt", "b1.txt"];
    for name in right {
        assert_eq!(stage.types("b"), [name]);
    }
    stage.rest();
    assert_eq!(stage.types("b"), ["b2.txt"]);
}

#[test]
fn names_of_other_scripts_are_found_however_they_are_written() {
    let mut stage = stage(&[
        "E\u{301}lan.txt",
        "Договор.pdf",
        "Е\u{308}лка.txt",
        "写真.jpg",
    ]);
    for (word, name) in [
        ("дог", "Договор.pdf"),
        ("ёл", "Е\u{308}лка.txt"),
        ("el", "E\u{301}lan.txt"),
        ("写", "写真.jpg"),
    ] {
        assert_eq!(stage.types(word), [name], "{word}");
        stage.rest();
    }
}

#[test]
fn a_word_that_no_name_has_is_told_and_the_selection_stays() {
    let mut stage = stage(&["alpha.txt", "beta.txt"]);
    assert_eq!(stage.types("b"), ["beta.txt"]);
    assert_eq!(stage.types("x"), ["beta.txt"]);
    assert!(stage.has_text("No name starts with “bx”"));
}

#[test]
fn space_alone_still_selects_and_a_field_keeps_its_letters() {
    let mut stage = stage(&["alpha.txt", "beta.txt"]);
    stage.types(" ");
    assert_eq!(stage.selected(), ["alpha.txt"]);
    stage.send_key("cmd-f");
    stage.key("b");
    stage.settle();
    assert_eq!(stage.selected(), ["alpha.txt"]);
}

#[test]
fn a_folder_with_very_many_files_is_searched_whole() {
    let mut stage = Stage::new(Mode::List);
    let names = (0..100_000).map(|i| format!("file {i}.txt"));
    let names = names.chain(["zebra.txt".into()]).collect();
    stage.disk.push(("/huge", names));
    stage.window.visit("/huge");
    stage.settle();
    stage.key("z");
    stage.settle();
    assert_eq!(stage.selected(), ["zebra.txt"]);
}
