use oryn_words::tr;

use crate::icons::Glyph;
use crate::kind::ending;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Folders,
    Pictures,
    Videos,
    Sound,
    Documents,
    Archives,
    Code,
}

const LONGEST: usize = 8;

const ENDINGS: &[(&str, Group)] = &[
    ("7z", Group::Archives),
    ("aac", Group::Sound),
    ("aiff", Group::Sound),
    ("arw", Group::Pictures),
    ("avi", Group::Videos),
    ("avif", Group::Pictures),
    ("bmp", Group::Pictures),
    ("bz2", Group::Archives),
    ("c", Group::Code),
    ("cpp", Group::Code),
    ("cr2", Group::Pictures),
    ("cs", Group::Code),
    ("css", Group::Code),
    ("csv", Group::Documents),
    ("dmg", Group::Archives),
    ("dng", Group::Pictures),
    ("doc", Group::Documents),
    ("docx", Group::Documents),
    ("epub", Group::Documents),
    ("flac", Group::Sound),
    ("flv", Group::Videos),
    ("gif", Group::Pictures),
    ("go", Group::Code),
    ("gz", Group::Archives),
    ("h", Group::Code),
    ("heic", Group::Pictures),
    ("heif", Group::Pictures),
    ("hpp", Group::Code),
    ("html", Group::Code),
    ("ico", Group::Pictures),
    ("iso", Group::Archives),
    ("java", Group::Code),
    ("jpeg", Group::Pictures),
    ("jpg", Group::Pictures),
    ("js", Group::Code),
    ("json", Group::Code),
    ("jsx", Group::Code),
    ("key", Group::Documents),
    ("kt", Group::Code),
    ("lua", Group::Code),
    ("m4a", Group::Sound),
    ("m4v", Group::Videos),
    ("md", Group::Documents),
    ("mkv", Group::Videos),
    ("mov", Group::Videos),
    ("mp3", Group::Sound),
    ("mp4", Group::Videos),
    ("mpeg", Group::Videos),
    ("mpg", Group::Videos),
    ("nef", Group::Pictures),
    ("numbers", Group::Documents),
    ("odp", Group::Documents),
    ("ods", Group::Documents),
    ("odt", Group::Documents),
    ("ogg", Group::Sound),
    ("opus", Group::Sound),
    ("pages", Group::Documents),
    ("pdf", Group::Documents),
    ("php", Group::Code),
    ("png", Group::Pictures),
    ("ppt", Group::Documents),
    ("pptx", Group::Documents),
    ("py", Group::Code),
    ("rar", Group::Archives),
    ("raw", Group::Pictures),
    ("rb", Group::Code),
    ("rs", Group::Code),
    ("rtf", Group::Documents),
    ("sh", Group::Code),
    ("sql", Group::Code),
    ("svg", Group::Pictures),
    ("swift", Group::Code),
    ("tar", Group::Archives),
    ("tbz", Group::Archives),
    ("tbz2", Group::Archives),
    ("tgz", Group::Archives),
    ("tif", Group::Pictures),
    ("tiff", Group::Pictures),
    ("toml", Group::Code),
    ("ts", Group::Code),
    ("tsx", Group::Code),
    ("txt", Group::Documents),
    ("txz", Group::Archives),
    ("tzst", Group::Archives),
    ("wav", Group::Sound),
    ("webm", Group::Videos),
    ("webp", Group::Pictures),
    ("wma", Group::Sound),
    ("wmv", Group::Videos),
    ("xls", Group::Documents),
    ("xlsx", Group::Documents),
    ("xz", Group::Archives),
    ("yaml", Group::Code),
    ("yml", Group::Code),
    ("zip", Group::Archives),
    ("zst", Group::Archives),
];

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Folders,
        Group::Pictures,
        Group::Videos,
        Group::Sound,
        Group::Documents,
        Group::Archives,
        Group::Code,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Folders => tr!("Folders"),
            Group::Pictures => tr!("Pictures"),
            Group::Videos => tr!("Videos"),
            Group::Sound => tr!("Sound"),
            Group::Documents => tr!("Documents"),
            Group::Archives => tr!("Archives"),
            Group::Code => tr!("Code", context = "files"),
        }
    }

    pub fn glyph(self) -> Glyph {
        match self {
            Group::Folders => Glyph::Folder,
            Group::Pictures => Glyph::Pictures,
            Group::Videos => Glyph::Play,
            Group::Sound => Glyph::Music,
            Group::Documents => Glyph::Lines,
            Group::Archives => Glyph::Archive,
            Group::Code => Glyph::Code,
        }
    }

    pub fn of(name: &str, folder: bool) -> Option<Group> {
        if folder {
            return Some(Group::Folders);
        }
        let ending = ending(name)?.as_bytes();
        let mut small = [0; LONGEST];
        let small = small.get_mut(..ending.len())?;
        small.copy_from_slice(ending);
        small.make_ascii_lowercase();
        let found = ENDINGS.binary_search_by(|(known, _)| known.as_bytes().cmp(small));
        found.ok().map(|at| ENDINGS[at].1)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Groups(u8);

impl Groups {
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn has(self, group: Group) -> bool {
        self.0 & (1 << group as u8) != 0
    }

    pub fn turned(self, group: Group) -> Groups {
        Groups(self.0 ^ (1 << group as u8))
    }

    pub fn fit(self, name: &str, folder: bool) -> bool {
        self.is_empty() || Group::of(name, folder).is_some_and(|group| self.has(group))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_endings_are_in_order_and_no_longer_than_what_is_looked_at() {
        assert!(ENDINGS.is_sorted_by(|a, b| a.0 < b.0));
        assert!(ENDINGS.iter().all(|(ending, _)| ending.len() <= LONGEST));
    }

    #[test]
    fn a_file_is_of_the_group_of_its_ending_and_a_folder_is_a_folder() {
        for (name, group) in [
            ("Отпуск.JPG", Some(Group::Pictures)),
            ("a.b.tar.GZ", Some(Group::Archives)),
            ("写真.Mp4", Some(Group::Videos)),
            ("Makefile", None),
            (".zip", None),
            ("a.документ", None),
            ("a.averylongending", None),
        ] {
            assert_eq!(Group::of(name, false), group, "{name}");
        }
        assert_eq!(Group::of("holiday.jpg", true), Some(Group::Folders));
    }

    #[test]
    fn no_group_lets_all_through_and_several_let_any_of_them() {
        let none = Groups::default();
        assert!(none.fit("Makefile", false));
        let both = none.turned(Group::Pictures).turned(Group::Folders);
        assert!(both.fit("a.png", false) && both.fit("a", true));
        assert!(!both.fit("a.pdf", false) && !both.fit("Makefile", false));
        assert_eq!(both.turned(Group::Folders).turned(Group::Pictures), none);
    }
}
