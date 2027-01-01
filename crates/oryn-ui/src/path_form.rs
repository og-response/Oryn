use std::path::{Path, PathBuf};

use oryn_words::tr;

use crate::location::Location;
use crate::names::split;
use crate::system::WINDOWS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathForm {
    Whole,
    Name,
    Stem,
    Folder,
    Quoted,
    Url,
    Slashes,
    FromOther,
}

impl PathForm {
    pub(crate) fn is_offered(self) -> bool {
        self != PathForm::Slashes || WINDOWS
    }

    pub(crate) fn all(self, files: &[(Location, bool)], other: Option<&Location>) -> String {
        let texts = files.iter().map(|(file, folder)| {
            let (whole, name) = (file.to_string(), file.name());
            let path = file.here().map(Path::new);
            match self {
                PathForm::Whole => whole,
                PathForm::Name => name,
                PathForm::Stem => split(&name, *folder).0.into(),
                PathForm::Folder => file.above().unwrap_or(file.clone()).to_string(),
                PathForm::Quoted => quoted(&whole, WINDOWS),
                // The path of a server is an address with slashes already.
                PathForm::Url | PathForm::Slashes if path.is_none() => whole.replace(' ', "%20"),
                PathForm::Url => url(&whole, WINDOWS),
                PathForm::Slashes => slashes(&whole, WINDOWS),
                PathForm::FromOther => other
                    .and_then(|other| from(Path::new(other.here()?), path?))
                    .map_or(whole, |path| path.to_string_lossy().into()),
            }
        });
        let mut texts: Vec<String> = texts.collect();
        if self == PathForm::Folder {
            texts.dedup();
        }
        texts.join("\n")
    }

    pub(crate) fn words(self, count: usize) -> String {
        match self {
            PathForm::Name | PathForm::Stem => {
                tr!("{count} name copied", "{count} names copied", count = count)
            }
            _ => tr!("{count} path copied", "{count} paths copied", count = count),
        }
    }
}

fn quoted(path: &str, windows: bool) -> String {
    if windows {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

fn slashes(path: &str, windows: bool) -> String {
    if windows {
        path.replace('\\', "/")
    } else {
        path.into()
    }
}

fn url(path: &str, windows: bool) -> String {
    let path = slashes(path, windows);
    let (start, rest) = match path.strip_prefix("//").filter(|_| windows) {
        Some(server) => ("file://", server),
        None if windows => ("file:///", &path[..]),
        None => ("file://", &path[..]),
    };
    let mut url = String::from(start);
    for (at, byte) in rest.bytes().enumerate() {
        let of_drive = windows && byte == b':' && at == 1 && start.len() == 8;
        if of_drive || byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            url.push(byte.into());
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

fn from(other: &Path, file: &Path) -> Option<PathBuf> {
    let both = file.components().zip(other.components());
    let shared = both.take_while(|(a, b)| a == b).count();
    if shared == 0 {
        return None;
    }
    let up = other.components().skip(shared).map(|_| "..".as_ref());
    let down = file.components().skip(shared).map(|part| part.as_os_str());
    let path: PathBuf = up.chain(down).collect();
    Some(match path.as_os_str().is_empty() {
        true => ".".into(),
        false => path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::location::tests::far;

    #[test]
    fn a_quoted_path_is_one_word_that_runs_nothing() {
        assert_eq!(quoted("/a/it's $(x) `y`", false), r"'/a/it'\''s $(x) `y`'");
        assert_eq!(quoted(r"C:\a b\it's.txt", true), "\"C:\\a b\\it's.txt\"");
    }

    #[test]
    fn a_url_has_only_letters_that_are_allowed_there() {
        for (path, windows, right) in [
            ("/a b/ё#1%.txt", false, "file:///a%20b/%D1%91%231%25.txt"),
            ("/", false, "file:///"),
            (r"/a\b:c", false, "file:///a%5Cb%3Ac"),
            (r"C:\a b\c.txt", true, "file:///C:/a%20b/c.txt"),
            (r"\\nas\Work\a b", true, "file://nas/Work/a%20b"),
        ] {
            assert_eq!(url(path, windows), right);
        }
        assert_eq!(slashes(r"C:\a\b", true), "C:/a/b");
        assert_eq!(slashes(r"/a\b", false), r"/a\b");
    }

    #[test]
    fn a_path_from_another_folder_goes_up_and_down() {
        let from = |other: &str, file: &str| from(other.as_ref(), file.as_ref());
        for (other, file, right) in [
            ("/a/d/e", "/a/b/c.txt", "../../b/c.txt"),
            ("/a/b", "/a/b/c.txt", "c.txt"),
            ("/a/b/c", "/a/b", ".."),
            ("/a/b", "/a/b", "."),
            ("/a/b", "/a/B", "../B"),
        ] {
            assert_eq!(from(other, file), Some(right.into()));
        }
        assert_eq!(from("a", "/b"), None);
    }

    #[test]
    fn each_file_has_a_line_and_a_folder_is_named_once() {
        let files = [("/a/x.tar.gz", false), ("/a/v1.2", true), ("/", true)];
        let files = files.map(|(path, folder)| (path.into(), folder));
        for (form, right) in [
            (PathForm::Whole, "/a/x.tar.gz\n/a/v1.2\n/"),
            (PathForm::Name, "x.tar.gz\nv1.2\n/"),
            (PathForm::Stem, "x.tar\nv1.2\n/"),
            (PathForm::Folder, "/a\n/"),
        ] {
            assert_eq!(form.all(&files, None), right, "{form:?}");
        }
        let one = &files[..1];
        assert_eq!(
            PathForm::FromOther.all(one, Some(&"/b".into())),
            "../a/x.tar.gz".replace('/', std::path::MAIN_SEPARATOR_STR)
        );
        assert_eq!(PathForm::FromOther.all(one, None), "/a/x.tar.gz");
    }

    #[test]
    fn what_is_on_a_server_is_copied_as_its_address() {
        let files = [(far("/srv/a b.txt"), false)];
        for (form, right) in [
            (PathForm::Whole, "sftp://me@box/srv/a b.txt"),
            (PathForm::Name, "a b.txt"),
            (PathForm::Stem, "a b"),
            (PathForm::Folder, "sftp://me@box/srv"),
            (PathForm::Url, "sftp://me@box/srv/a%20b.txt"),
            (PathForm::FromOther, "sftp://me@box/srv/a b.txt"),
        ] {
            assert_eq!(form.all(&files, Some(&"/srv".into())), right, "{form:?}");
        }
        let here = [("/srv/a".into(), false)];
        assert_eq!(PathForm::FromOther.all(&here, Some(&far("/srv"))), "/srv/a");
    }
}
