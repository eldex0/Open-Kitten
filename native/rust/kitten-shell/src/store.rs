//! On-disk persistence — replaces `QSettings` and the JSON history store of the
//! C++ shell. Everything lives as JSON files inside a per-profile directory.

use std::fs;
use std::path::{Path, PathBuf};

use crate::history::History;
use crate::local_search::Index;
use crate::prefs::Preferences;
use crate::session::Session;

/// File names inside a profile directory.
const PREFS_FILE: &str = "prefs.json";
const HISTORY_FILE: &str = "history.json";
const BOOKMARKS_FILE: &str = "bookmarks.json";
const SESSION_FILE: &str = "session.json";
const SEARCH_INDEX_FILE: &str = "search-index.json";

/// A per-profile persistence store.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Opens (creating if needed) a store rooted at `profile_dir`.
    pub fn open(profile_dir: &Path) -> Store {
        Store {
            dir: profile_dir.to_path_buf(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn read<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        let data = fs::read(self.path(name)).ok()?;
        serde_json::from_slice(&data).ok()
    }

    fn write<T: serde::Serialize>(&self, name: &str, value: &T) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let data = serde_json::to_vec_pretty(value).expect("serialization cannot fail");
        fs::write(self.path(name), data)
    }

    pub fn load_prefs(&self) -> Preferences {
        self.read(PREFS_FILE).unwrap_or_default()
    }

    pub fn save_prefs(&self, prefs: &Preferences) -> std::io::Result<()> {
        self.write(PREFS_FILE, prefs)
    }

    pub fn load_history(&self) -> History {
        self.read(HISTORY_FILE).unwrap_or_default()
    }

    pub fn save_history(&self, history: &History) -> std::io::Result<()> {
        self.write(HISTORY_FILE, history)
    }

    pub fn load_bookmarks(&self) -> Vec<String> {
        self.read(BOOKMARKS_FILE).unwrap_or_default()
    }

    pub fn save_bookmarks(&self, bookmarks: &[String]) -> std::io::Result<()> {
        self.write(BOOKMARKS_FILE, &bookmarks)
    }

    pub fn load_session(&self) -> Session {
        self.read(SESSION_FILE).unwrap_or_default()
    }

    pub fn save_session(&self, session: &Session) -> std::io::Result<()> {
        self.write(SESSION_FILE, session)
    }

    /// The local search index; an empty one means "seed it from the catalogue".
    /// The inverted index is derived from the documents, so it is rebuilt here.
    pub fn load_search_index(&self) -> Index {
        let mut index: Index = self.read(SEARCH_INDEX_FILE).unwrap_or_default();
        index.rebuild();
        index
    }

    pub fn save_search_index(&self, index: &Index) -> std::io::Result<()> {
        self.write(SEARCH_INDEX_FILE, index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-store")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn prefs_round_trip_with_defaults_for_missing() {
        let dir = temp_dir("prefs");
        let store = Store::open(&dir);
        assert_eq!(store.load_prefs(), Preferences::default());

        let mut prefs = Preferences::default();
        prefs.strict_tracking = true;
        prefs.language = "en".to_owned();
        store.save_prefs(&prefs).unwrap();

        assert_eq!(store.load_prefs(), prefs);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_bookmarks_and_session_round_trip() {
        let dir = temp_dir("data");
        let store = Store::open(&dir);

        let mut history = History::default();
        history.record("https://a.example/", "A", "t");
        store.save_history(&history).unwrap();
        assert_eq!(store.load_history(), history);

        let bookmarks = vec!["https://b.example/".to_owned()];
        store.save_bookmarks(&bookmarks).unwrap();
        assert_eq!(store.load_bookmarks(), bookmarks);

        let session = Session::from_tabs(
            &[crate::session::SessionTab {
                url: "https://c.example/".to_owned(),
                pinned: true,
                group: String::new(),
            }],
            0,
        );
        store.save_session(&session).unwrap();
        assert_eq!(store.load_session(), session);

        let _ = fs::remove_dir_all(&dir);
    }
}
