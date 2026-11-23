//! Browsing history — port of `BrowserWindow::record_history` /
//! `read_history` / `write_history`.

use serde::{Deserialize, Serialize};

/// Maximum number of retained entries, matching the C++ cap.
pub const MAX_HISTORY_ENTRIES: usize = 1000;

/// One history entry (most-recent-first storage order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    /// ISO-8601 UTC timestamp.
    pub visited: String,
}

/// A most-recent-first list of history entries.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
}

impl History {
    /// Records a visit: ignores non-http(s) URLs, skips a duplicate of the
    /// most-recent entry, prepends the new entry, and caps at
    /// [`MAX_HISTORY_ENTRIES`].
    pub fn record(&mut self, url: &str, title: &str, visited: &str) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        if self.entries.first().map(|entry| entry.url.as_str()) == Some(url) {
            return;
        }
        self.entries.insert(
            0,
            HistoryEntry {
                url: url.to_owned(),
                title: title.to_owned(),
                visited: visited.to_owned(),
            },
        );
        self.entries.truncate(MAX_HISTORY_ENTRIES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_prepends_entries() {
        let mut history = History::default();
        history.record("https://a.example/", "A", "t1");
        history.record("https://b.example/", "B", "t2");
        assert_eq!(history.entries[0].url, "https://b.example/");
        assert_eq!(history.entries[1].url, "https://a.example/");
    }

    #[test]
    fn ignores_non_http_and_duplicate_head() {
        let mut history = History::default();
        history.record("kitten://home", "Home", "t0");
        assert!(history.entries.is_empty());

        history.record("https://a.example/", "A", "t1");
        history.record("https://a.example/", "A again", "t2");
        assert_eq!(history.entries.len(), 1);
        assert_eq!(history.entries[0].title, "A");
    }

    #[test]
    fn caps_at_one_thousand() {
        let mut history = History::default();
        for index in 0..(MAX_HISTORY_ENTRIES + 50) {
            history.record(&format!("https://{index}.example/"), "", "t");
        }
        assert_eq!(history.entries.len(), MAX_HISTORY_ENTRIES);
        assert_eq!(
            history.entries[0].url,
            format!("https://{}.example/", MAX_HISTORY_ENTRIES + 49)
        );
    }
}
