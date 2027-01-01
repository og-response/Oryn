use std::path::PathBuf;

use oryn_core::plain_error::plain_error;
use oryn_core::saved_searches::{SavedSearch as Kept, SavedSearches as List};
use oryn_core::tools::find::Finder;
use oryn_ui::host::KeepSearches;
use oryn_ui::{SavedSearch, Search};
use oryn_words::tr;

pub struct SavedSearches(Option<PathBuf>);

impl SavedSearches {
    pub fn here() -> SavedSearches {
        SavedSearches(List::path())
    }

    fn change<T>(
        &self,
        change: impl FnOnce(&mut List) -> Result<T, String>,
    ) -> Result<Vec<SavedSearch>, String> {
        let file = self.0.as_deref();
        let file = file.ok_or(tr!("There is no folder to keep them in"))?;
        let changed = List::change(file, change);
        let list = changed.map_err(|error| plain_error(&error.to_string()))??;
        Ok(shown(list))
    }
}

/// The folder to search, which only one on this computer can be.
pub fn root(search: &Search) -> Result<PathBuf, String> {
    let root = search.folder.local();
    root.ok_or(tr!("Folders on a server cannot be searched yet").into())
}

pub fn kept(name: &str, search: &Search) -> Result<Kept, String> {
    Ok(Kept {
        name: name.into(),
        root: root(search)?,
        name_query: search.name.clone(),
        content: search.text.clone(),
        size: search.size.clone(),
        modified: search.modified.clone(),
        case: search.case,
        regex: search.regex,
        hidden: search.hidden,
        here: search.here,
    })
}

fn shown(list: List) -> Vec<SavedSearch> {
    let shown = |kept: Kept| SavedSearch {
        name: kept.name,
        search: Search {
            folder: kept.root.into(),
            name: kept.name_query,
            text: kept.content,
            size: kept.size,
            modified: kept.modified,
            case: kept.case,
            regex: kept.regex,
            hidden: kept.hidden,
            here: kept.here,
            all: false,
        },
    };
    list.list.into_iter().map(shown).collect()
}

impl KeepSearches for SavedSearches {
    fn read(&self) -> Result<Vec<SavedSearch>, String> {
        let list = self.0.as_deref().map(List::load_from);
        Ok(shown(list.unwrap_or_default()))
    }

    fn put(&self, before: Option<&str>, search: &SavedSearch) -> Result<Vec<SavedSearch>, String> {
        let kept = kept(&search.name, &search.search)?;
        Finder::new(kept.query()?)?;
        self.change(|list| {
            let gone = |name| tr!("There is no saved search “{name}” any more", name = name);
            let index = match before {
                Some(name) => Some(list.position(name).ok_or_else(|| gone(name))?),
                None => None,
            };
            list.put(index, &search.name, &kept)
        })
    }

    fn remove(&self, name: &str) -> Result<Vec<SavedSearch>, String> {
        self.change(|list| {
            if let Some(index) = list.position(name) {
                list.remove(index);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::start::tests::Room;

    fn search(name: &str, words: &str) -> SavedSearch {
        let search = Search {
            folder: "/work/docs".into(),
            name: words.into(),
            size: ">1 MB".into(),
            hidden: true,
            ..Search::default()
        };
        SavedSearch {
            name: name.into(),
            search,
        }
    }

    #[test]
    fn the_searches_of_the_old_window_are_there_and_can_be_changed() {
        let room = Room::new("saved-searches");
        let file = room.0.join("saved_searches.json");
        let old = r#"{"list":[{"name":"PDFs","root":"/work/docs","name_query":".pdf","content":"",
            "size":">1 MB","modified":"","case":false,"regex":false,"hidden":true}]}"#;
        std::fs::write(&file, old).expect("a file");
        let kept = SavedSearches(Some(file));
        let pdfs = search("PDFs", ".pdf");
        assert_eq!(kept.read(), Ok(vec![pdfs.clone()]));
        let mut here = search("Here", "*.txt");
        here.search.here = true;
        assert_eq!(kept.put(None, &here), Ok(vec![pdfs.clone(), here.clone()]));
        assert_eq!(kept.read(), Ok(vec![pdfs.clone(), here.clone()]));
        let taken = kept.put(Some("Here"), &search("pdfs", "a"));
        assert!(taken.unwrap_err().contains("already exists"));
        let gone = kept.put(Some("Gone"), &pdfs);
        assert!(gone.unwrap_err().contains("“Gone”"));
        let papers = search("Papers", ".pdf");
        let right = vec![papers.clone(), here.clone()];
        assert_eq!(kept.put(Some("PDFs"), &papers), Ok(right));
        assert_eq!(kept.remove("Papers"), Ok(vec![here.clone()]));
        assert_eq!(kept.remove("Papers"), Ok(vec![here]), "it is gone already");
    }

    #[test]
    fn a_search_that_cannot_be_done_is_not_saved() {
        let room = Room::new("bad-searches");
        let file = room.0.join("saved_searches.json");
        let kept = SavedSearches(Some(file.clone()));
        let mut size = search("Size", "a");
        size.search.size = "big".into();
        assert!(kept.put(None, &size).unwrap_err().starts_with("Size: "));
        let mut regex = search("Regex", "(");
        regex.search.regex = true;
        assert!(kept.put(None, &regex).is_err());
        let mut far = search("Far", "a");
        far.search.folder = oryn_ui::Location::There {
            server: oryn_ui::Server {
                protocol: oryn_ui::Protocol::Sftp,
                user: "me".into(),
                host: "box".into(),
                port: 22,
            },
            path: "/work/docs".into(),
        };
        let why = kept.put(None, &far).unwrap_err();
        assert!(why.contains("on a server"), "{why}");
        assert!(!file.exists());
        assert_eq!(SavedSearches(None).read(), Ok(Vec::new()));
        assert!(SavedSearches(None).put(None, &search("A", "a")).is_err());
        std::fs::create_dir(&file).expect("a folder");
        assert!(kept.remove("a").is_err(), "it cannot be read");
    }
}
