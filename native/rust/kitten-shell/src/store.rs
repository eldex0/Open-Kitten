//! On-disk persistence — replaces `QSettings` and the JSON history store of the
//! C++ shell. Everything lives as JSON files inside a per-profile directory.

use std::fs;
use std::path::{Path, PathBuf};

use crate::downloads::SavedDownload;
use crate::history::History;
use crate::local_search::{Document, Index, Origin};
use crate::permissions::Permissions;
use crate::prefs::Preferences;
use crate::session::Session;
use crate::shields::ShieldSettings;

/// File names inside a profile directory.
const PREFS_FILE: &str = "prefs.json";
const HISTORY_FILE: &str = "history.json";
const BOOKMARKS_FILE: &str = "bookmarks.json";
const SESSION_FILE: &str = "session.json";
const SEARCH_INDEX_FILE: &str = "search-index.json";
const PERMISSIONS_FILE: &str = "permissions.json";
const SHIELDS_FILE: &str = "shields.json";
const SAVED_DOWNLOADS_FILE: &str = "downloads.json";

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

    /// The profile folder this store writes to (shown in settings).
    pub fn directory(&self) -> &Path {
        &self.dir
    }

    fn read<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        // The previous copy is kept as `.bak`, so a half-written or corrupt
        // file degrades into one lost update instead of an empty profile.
        for candidate in [self.path(name), self.path(&format!("{name}.bak"))] {
            if let Ok(data) = fs::read(candidate) {
                if let Ok(value) = serde_json::from_slice(&data) {
                    return Some(value);
                }
            }
        }
        None
    }

    fn write<T: serde::Serialize>(&self, name: &str, value: &T) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let data = serde_json::to_vec_pretty(value).expect("serialization cannot fail");
        let target = self.path(name);
        let temporary = self.path(&format!("{name}.tmp"));
        let backup = self.path(&format!("{name}.bak"));
        fs::write(&temporary, data)?;
        if target.exists() {
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(&target, &backup);
        }
        fs::rename(&temporary, &target)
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
        #[derive(serde::Serialize)]
        struct SavedIndex<'a> {
            documents: Vec<&'a Document>,
        }
        let documents = index.documents().iter().filter(|document| {
            document.origin != Origin::Bundled || document.visits > 0 || !document.body.is_empty()
        }).collect();
        self.write(SEARCH_INDEX_FILE, &SavedIndex { documents })
    }

    /// Commits the cleared data and discards backups that still contain visits.
    pub fn save_history_clear(&self, history: &History, index: &Index) -> std::io::Result<()> {
        self.save_history(history)?;
        self.save_search_index(index)?;
        for name in [HISTORY_FILE, SEARCH_INDEX_FILE] {
            match fs::remove_file(self.path(&format!("{name}.bak"))) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /// Remembered per-site permission decisions.
    pub fn load_permissions(&self) -> Permissions {
        self.read(PERMISSIONS_FILE).unwrap_or_default()
    }

    pub fn save_permissions(&self, permissions: &Permissions) -> std::io::Result<()> {
        self.write(PERMISSIONS_FILE, permissions)
    }

    /// Per-site shield overrides.
    pub fn load_shields(&self) -> ShieldSettings {
        self.read(SHIELDS_FILE).unwrap_or_default()
    }

    pub fn save_shields(&self, shields: &ShieldSettings) -> std::io::Result<()> {
        self.write(SHIELDS_FILE, shields)
    }

    /// Downloads kept across sessions (newest first).
    pub fn load_saved_downloads(&self) -> Vec<SavedDownload> {
        self.read(SAVED_DOWNLOADS_FILE).unwrap_or_default()
    }

    pub fn save_saved_downloads(&self, downloads: &[SavedDownload]) -> std::io::Result<()> {
        self.write(SAVED_DOWNLOADS_FILE, &downloads)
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
    fn a_corrupt_file_falls_back_to_the_previous_copy() {
        let dir = temp_dir("recovery");
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::open(&dir);
        store
            .save_bookmarks(&["https://a.example/".to_owned()])
            .unwrap();
        store
            .save_bookmarks(&["https://b.example/".to_owned()])
            .unwrap();
        assert_eq!(store.load_bookmarks(), vec!["https://b.example/"]);
        std::fs::write(store.path(BOOKMARKS_FILE), b"{not json").unwrap();
        assert_eq!(
            store.load_bookmarks(),
            vec!["https://a.example/"],
            "the previous copy is still readable"
        );
        assert!(!store.path("bookmarks.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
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
    #[test]
    fn per_site_shields_round_trip_through_the_profile() {
        let dir = temp_dir("shields");
        let store = Store::open(&dir);
        assert!(store.load_shields().is_enabled("example.org"));

        let mut shields = ShieldSettings::default();
        shields.toggle("example.org");
        shields.toggle_scripts("other.example");
        store.save_shields(&shields).unwrap();

        let loaded = store.load_shields();
        assert_eq!(loaded, shields);
        assert!(!loaded.is_enabled("example.org"));
        assert!(loaded.scripts_blocked("other.example"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_domains_stay_out_of_profile_files() {
        let directory = temp_dir("catalogue-profile");
        let store = Store::open(&directory);
        let mut index = Index::bundled();
        let domain = "https://kas.de/";
        assert!(index.record_page(domain, "Visited page", "Personal page text"));
        store.save_search_index(&index).unwrap();
        let saved = store.load_search_index();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved.documents()[0].body, "Personal page text");
        let restored = saved.merged_with_bundled();
        assert_eq!(restored.len(), index.len());
        assert_eq!(restored.search("site:kas.de", 1)[0].title, "Visited page");
        let _ = fs::remove_dir_all(&directory);
    }
}
