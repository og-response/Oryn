use std::path::PathBuf;

use oryn_core::copy_contents::{Plan, plan};
use oryn_ui::host::Texts;
use oryn_words::tr;

pub fn read(files: &[PathBuf]) -> Result<Texts, String> {
    match plan(files) {
        Plan::Text { text, lines } => Ok(Texts { text, lines }),
        Plan::Image { .. } => Err(tr!("Only text can be copied out of files").into()),
        Plan::Refuse(why) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::tests::Room;

    #[test]
    fn only_text_is_read_out_of_files() {
        let room = Room::new("texts");
        let file = |name: &str, holds: &str| {
            let path = room.0.join(name);
            std::fs::write(&path, holds).expect("a file");
            path
        };
        let texts = Texts {
            text: "one\ntwo\n".into(),
            lines: 2,
        };
        assert_eq!(read(&[file("a.txt", "one\ntwo\n")]), Ok(texts));
        let told = read(&[file("a.png", "")]);
        assert_eq!(told, Err("Only text can be copied out of files".into()));
        let told = read(&[file("a.txt", "\0")]);
        assert_eq!(told, Err("a.txt is not a text".into()));
    }
}
