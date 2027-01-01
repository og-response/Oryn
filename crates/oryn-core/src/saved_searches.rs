use crate::json_store;
use chrono::{DateTime, Local};
use oryn_words::{later, tr, translated};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

use crate::file_turn;
use crate::tools::filter::{parse_modified_at, parse_size};
use crate::tools::find::FindQuery;

const RESULT_LIMIT: usize = 5000;

const BLANK: &str = later!("Type a name, some text, a size or a date to search for.");

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSearch {
    pub name: String,
    pub root: PathBuf,
    pub name_query: String,
    pub content: String,
    pub size: String,
    pub modified: String,
    pub case: bool,
    pub regex: bool,
    pub hidden: bool,
    pub here: bool,
}

impl SavedSearch {
    pub fn suggest_name(&self) -> String {
        [&self.name_query, &self.content, &self.modified, &self.size]
            .into_iter()
            .map(|text| text.trim())
            .find(|text| !text.is_empty())
            .unwrap_or("Search")
            .to_string()
    }

    pub fn query(&self) -> Result<FindQuery, String> {
        self.query_at(Local::now())
    }

    pub fn query_at(&self, now: DateTime<Local>) -> Result<FindQuery, String> {
        let size = parse_size(&self.size).map_err(|e| tr!("Size: {why}", why = e))?;
        let modified =
            parse_modified_at(&self.modified, now).map_err(|e| tr!("Modified: {why}", why = e))?;
        let query = FindQuery {
            root: self.root.clone(),
            name: self.name_query.trim().to_string(),
            content: self.content.clone(),
            case_sensitive: self.case,
            regex: self.regex,
            hidden: self.hidden,
            all: false,
            here: self.here,
            limit: RESULT_LIMIT,
            size,
            modified,
        };
        if query.name.is_empty() && query.content.is_empty() && size.is_none() && modified.is_none()
        {
            return Err(translated(BLANK).into());
        }
        Ok(query)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearches {
    pub list: Vec<SavedSearch>,
}

impl SavedSearches {
    pub fn path() -> Option<PathBuf> {
        crate::services::fs_config::data_dir()
            .ok()
            .map(|d| d.join("saved_searches.json"))
    }

    pub fn load_from(path: &Path) -> Self {
        json_store::load::<Self>(path, |_| true).unwrap_or_default()
    }

    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        json_store::save(path, self)
    }

    pub fn load() -> Self {
        Self::path()
            .map(|p| Self::load_from(&p))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = self.save_to(&p);
        }
    }

    pub fn change<T>(
        path: &Path,
        change: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> io::Result<Result<Self, String>> {
        let _turn = file_turn::wait(path)?;
        let mut searches = json_store::read::<Self>(path, |_| true)?.unwrap_or_default();
        let before = searches.clone();
        if let Err(why) = change(&mut searches) {
            return Ok(Err(why));
        }
        if searches != before {
            searches.save_to(path)?;
        }
        Ok(Ok(searches))
    }

    pub fn position(&self, name: &str) -> Option<usize> {
        self.list.iter().position(|search| search.name == name)
    }

    pub fn add(&mut self, name: &str, search: &SavedSearch) -> Result<usize, String> {
        self.put(None, name, search)
    }

    pub fn put(
        &mut self,
        index: Option<usize>,
        name: &str,
        search: &SavedSearch,
    ) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(tr!("Enter a name for the search.").into());
        }
        let key = name.to_lowercase();
        let mut others = self.list.iter().enumerate();
        if others.any(|(i, other)| Some(i) != index && other.name.to_lowercase() == key) {
            return Err(tr!("A search named “{name}” already exists.", name = name));
        }
        let search = SavedSearch {
            name: name.into(),
            ..search.clone()
        };
        match index {
            Some(index) => {
                let old = self.list.get_mut(index);
                *old.ok_or_else(|| tr!("That saved search is gone.").to_string())? = search;
                Ok(index)
            }
            None => {
                self.list.push(search);
                Ok(self.list.len() - 1)
            }
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.list.len() {
            self.list.remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::fs;

    fn pdfs() -> SavedSearch {
        SavedSearch {
            root: PathBuf::from("/work/docs"),
            name_query: ".pdf".into(),
            size: ">1 MB".into(),
            modified: "7d".into(),
            ..SavedSearch::default()
        }
    }

    fn at(day: u32) -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 12, day, 12, 0, 0).unwrap()
    }

    #[test]
    fn add_trims_the_name_keeps_the_filters_and_returns_the_index() {
        let mut saved = SavedSearches::default();
        assert_eq!(saved.add("  PDFs ", &pdfs()), Ok(0));
        assert_eq!(saved.add("Videos", &pdfs()), Ok(1));
        assert_eq!(saved.list[0].name, "PDFs");
        assert_eq!(saved.list[0].modified, "7d");
        assert_eq!(saved.list[0].root, PathBuf::from("/work/docs"));
    }

    #[test]
    fn add_rejects_an_empty_name() {
        let mut saved = SavedSearches::default();
        assert_eq!(
            saved.add("  ", &pdfs()),
            Err("Enter a name for the search.".into())
        );
        assert!(saved.list.is_empty());
    }

    #[test]
    fn names_are_unique_ignoring_case() {
        let mut saved = SavedSearches::default();
        saved.add("PDFs", &pdfs()).unwrap();
        assert_eq!(
            saved.add("pdfs", &pdfs()),
            Err("A search named “pdfs” already exists.".into())
        );
        assert_eq!(saved.list.len(), 1);
    }

    #[test]
    fn a_changed_search_keeps_its_place_and_takes_no_other_name() {
        let mut saved = SavedSearches::default();
        saved.add("PDFs", &pdfs()).unwrap();
        saved.add("Videos", &pdfs()).unwrap();
        let here = SavedSearch {
            here: true,
            ..pdfs()
        };
        assert_eq!(saved.put(Some(0), "pdfs", &here), Ok(0));
        assert_eq!(saved.position("pdfs"), Some(0));
        assert!(saved.list[0].here && saved.list[0].query().unwrap().here);
        assert!(saved.put(Some(1), "PDFS", &here).is_err());
        assert!(saved.put(Some(1), " ", &here).is_err());
        assert_eq!(saved.list[1].name, "Videos");
        assert_eq!(
            saved.put(Some(7), "Gone", &here),
            Err("That saved search is gone.".into())
        );
    }

    #[test]
    fn a_change_starts_from_what_another_window_has_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("nested/saved_searches.json");
        let add = |name: &'static str| {
            SavedSearches::change(&file, move |saved| saved.add(name, &pdfs())).unwrap()
        };
        add("A").unwrap();
        let mut other = SavedSearches::load_from(&file);
        other.add("B", &pdfs()).unwrap();
        other.save_to(&file).unwrap();
        assert_eq!(add("C").unwrap().list.len(), 3);
        assert!(add("b").is_err());
        assert_eq!(SavedSearches::load_from(&file).list.len(), 3);
    }

    #[test]
    fn a_file_of_the_old_window_is_read_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("saved_searches.json");
        let old = r#"{"list":[{"name":"PDFs","root":"/work/docs","name_query":".pdf","content":"",
            "size":">1 MB","modified":"7d","case":false,"regex":false,"hidden":true}]}"#;
        fs::write(&file, old).unwrap();
        let right = SavedSearch {
            name: "PDFs".into(),
            hidden: true,
            ..pdfs()
        };
        assert_eq!(SavedSearches::load_from(&file).list, [right]);
    }

    #[test]
    fn remove_drops_by_index_and_ignores_a_bad_index() {
        let mut saved = SavedSearches::default();
        saved.add("A", &pdfs()).unwrap();
        saved.add("B", &pdfs()).unwrap();
        saved.remove(0);
        assert_eq!(saved.list[0].name, "B");
        saved.remove(4);
        assert_eq!(saved.list.len(), 1);
    }

    #[test]
    fn saves_and_loads_through_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("nested/saved_searches.json");
        let mut saved = SavedSearches::load_from(&file);
        assert!(saved.list.is_empty());
        saved.add("PDFs", &pdfs()).unwrap();
        saved.save_to(&file).unwrap();
        assert_eq!(SavedSearches::load_from(&file), saved);
    }

    #[test]
    fn a_broken_file_is_set_aside_and_loads_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("saved_searches.json");
        fs::write(&file, "{ not json").unwrap();
        assert!(SavedSearches::load_from(&file).list.is_empty());
        assert!(!file.exists());
        assert!(tmp.path().join("saved_searches.json.bad").exists());
    }

    #[test]
    fn a_root_path_is_refused_when_saving_the_list() {
        assert!(SavedSearches::default().save_to(Path::new("/")).is_err());
    }

    #[test]
    fn a_relative_date_is_measured_from_the_moment_of_the_run() {
        let search = pdfs();
        let early = search.query_at(at(10)).unwrap().modified.unwrap();
        let late = search.query_at(at(20)).unwrap().modified.unwrap();
        let edge = at(10).timestamp() - 7 * 86_400;
        assert!(early.contains(edge) && !early.contains(edge - 1));
        assert!(!late.contains(edge) && late.contains(edge + 10 * 86_400));
    }

    #[test]
    fn query_at_carries_every_field() {
        let search = SavedSearch {
            content: "todo".into(),
            case: true,
            regex: true,
            hidden: true,
            ..pdfs()
        };
        let q = search.query_at(at(10)).unwrap();
        assert_eq!(q.root, PathBuf::from("/work/docs"));
        assert_eq!(q.name, ".pdf");
        assert_eq!(q.content, "todo");
        assert!(q.case_sensitive && q.regex && q.hidden);
        assert_eq!(q.limit, RESULT_LIMIT);
        assert!(q.size.is_some());
    }

    #[test]
    fn query_at_names_the_bad_filter() {
        let bad_size = SavedSearch {
            size: ">10 XB".into(),
            ..pdfs()
        };
        assert!(bad_size.query_at(at(1)).unwrap_err().starts_with("Size: "));
        let bad_date = SavedSearch {
            modified: "7x".into(),
            ..pdfs()
        };
        assert!(bad_date
            .query_at(at(1))
            .unwrap_err()
            .starts_with("Modified: "));
    }

    #[test]
    fn a_search_with_nothing_to_look_for_is_refused() {
        let blank = SavedSearch {
            root: PathBuf::from("/work"),
            name_query: "  ".into(),
            ..SavedSearch::default()
        };
        assert_eq!(blank.query_at(at(1)).unwrap_err(), BLANK);
    }

    #[test]
    fn the_suggested_name_comes_from_the_first_filled_field() {
        let mut search = pdfs();
        assert_eq!(search.suggest_name(), ".pdf");
        search.name_query = " ".into();
        search.content = "todo".into();
        assert_eq!(search.suggest_name(), "todo");
        search.content.clear();
        assert_eq!(search.suggest_name(), "7d");
        search.modified.clear();
        assert_eq!(search.suggest_name(), ">1 MB");
        search.size.clear();
        assert_eq!(search.suggest_name(), "Search");
    }
}
