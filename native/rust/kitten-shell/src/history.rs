//! Browsing history — port of `BrowserWindow::record_history` /
//! `read_history` / `write_history`.

use serde::{Deserialize, Serialize};

/// Maximum number of retained entries, matching the C++ cap.
pub const MAX_HISTORY_ENTRIES: usize = 1000;

/// Longest page title kept in an entry (a broken page can report kilobytes).
const MAX_TITLE_CHARS: usize = 300;

/// One history entry (most-recent-first storage order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    /// ISO-8601 UTC timestamp.
    pub visited: String,
}

/// Converts Unix epoch seconds to a UTC `YYYY-MM-DD` day, used by the history
/// page. Returns an empty string when the timestamp is not a number.
pub fn format_day(visited: &str) -> String {
    let Ok(seconds) = visited.trim().parse::<i64>() else {
        return String::new();
    };
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to a date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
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
        let title: String = title.chars().take(MAX_TITLE_CHARS).collect();
        self.entries.insert(
            0,
            HistoryEntry {
                url: url.to_owned(),
                title,
                visited: visited.to_owned(),
            },
        );
        self.entries.truncate(MAX_HISTORY_ENTRIES);
    }

    /// Number of retained entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// `true` when no visit has been recorded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Removes every entry pointing at `url`; `true` when something was removed.
    pub fn remove(&mut self, url: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.url != url);
        self.entries.len() != before
    }

    /// Updates the title of the most recent entry for `url`, once the page
    /// reports it. Returns `true` when something changed.
    pub fn retitle(&mut self, url: &str, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty() {
            return false;
        }
        let title: String = title.chars().take(MAX_TITLE_CHARS).collect();
        for entry in self.entries.iter_mut() {
            if entry.url == url {
                if entry.title == title {
                    return false;
                }
                entry.title = title;
                return true;
            }
        }
        false
    }

    /// Forgets the whole history.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Case-insensitive title/URL filter, most recent first.
    pub fn search(&self, query: &str) -> Vec<&HistoryEntry> {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|entry| {
                entry.title.to_lowercase().contains(&needle)
                    || entry.url.to_lowercase().contains(&needle)
            })
            .collect()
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
    fn entries_can_be_removed_and_cleared() {
        let mut history = History::default();
        history.record("https://a.example/", "A", "t1");
        history.record("https://b.example/", "B", "t2");
        assert_eq!(history.len(), 2);
        assert!(!history.is_empty());
        assert!(history.remove("https://a.example/"));
        assert!(!history.remove("https://a.example/"));
        assert_eq!(history.len(), 1);
        history.clear();
        assert!(history.is_empty());
    }

    #[test]
    fn search_matches_title_and_url_case_insensitively() {
        let mut history = History::default();
        history.record("https://kitten.example/docs", "Documentation", "t1");
        history.record("https://other.example/", "Autre", "t2");
        assert_eq!(history.search("DOC").len(), 1);
        assert_eq!(history.search("other.example")[0].title, "Autre");
        assert_eq!(history.search("   ").len(), 2);
        assert!(history.search("absent").is_empty());
    }

    #[test]
    fn timestamps_become_readable_utc_days() {
        assert_eq!(format_day("0"), "1970-01-01");
        assert_eq!(format_day("86400"), "1970-01-02");
        assert_eq!(format_day("1700000000"), "2023-11-14");
        assert_eq!(format_day("not-a-number"), "");
    }

    #[test]
    fn a_late_title_updates_the_matching_entry() {
        let mut history = History::default();
        history.record("https://a.example/", "", "t1");
        history.record("https://b.example/", "B", "t2");
        assert!(history.retitle("https://a.example/", "Titre final"));
        assert_eq!(history.entries[1].title, "Titre final");
        assert!(!history.retitle("https://a.example/", "Titre final"));
        assert!(!history.retitle("https://absent.example/", "X"));
        assert!(!history.retitle("https://a.example/", "   "));
    }

    #[test]
    fn long_titles_are_truncated() {
        let mut history = History::default();
        let long = "x".repeat(MAX_TITLE_CHARS + 200);
        history.record("https://a.example/", &long, "t");
        assert_eq!(history.entries[0].title.chars().count(), MAX_TITLE_CHARS);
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
