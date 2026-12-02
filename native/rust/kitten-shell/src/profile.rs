//! Portable profile export/import — port of `BrowserWindow::export_profile` /
//! `import_profile`.

use serde::{Deserialize, Serialize};

use crate::history::HistoryEntry;

/// The `format` marker written to exported profiles.
pub const PROFILE_FORMAT: &str = "open-kitten-profile";
/// The exported profile version.
pub const PROFILE_VERSION: i32 = 1;

/// The preferences subset that travels in an exported profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ExportedPreferences {
    pub language: String,
    pub search_engine: String,
    pub restore_session: bool,
    pub show_bookmarks_bar: bool,
    pub strict_tracking: bool,
    pub prefer_safe_view: bool,
}

impl Default for ExportedPreferences {
    fn default() -> Self {
        ExportedPreferences {
            language: "fr".to_owned(),
            search_engine: "duckduckgo".to_owned(),
            restore_session: true,
            show_bookmarks_bar: true,
            strict_tracking: false,
            prefer_safe_view: false,
        }
    }
}

/// A portable, non-secret profile document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportedProfile {
    pub format: String,
    pub version: i32,
    pub profile: String,
    pub preferences: ExportedPreferences,
    #[serde(default)]
    pub bookmarks: Vec<String>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
}

impl ExportedProfile {
    /// Whether the document is a compatible Open Kitten profile.
    pub fn is_valid(&self) -> bool {
        self.format == PROFILE_FORMAT && self.version == PROFILE_VERSION
    }
}

/// Appends `incoming` to `existing`, preserving order and dropping URLs that
/// are already bookmarked. Returns how many bookmarks were added.
pub fn merge_bookmarks(existing: &mut Vec<String>, incoming: Vec<String>) -> usize {
    let mut added = 0;
    for url in incoming {
        if !existing.iter().any(|known| known == &url) {
            existing.push(url);
            added += 1;
        }
    }
    added
}

/// Filters and deduplicates imported bookmark URLs, mirroring `import_profile`.
pub fn import_bookmarks(urls: &[String]) -> Vec<String> {
    let mut bookmarks: Vec<String> = Vec::new();
    for url in urls {
        if (url.starts_with("http://") || url.starts_with("https://")) && !bookmarks.contains(url) {
            bookmarks.push(url.clone());
        }
    }
    bookmarks
}

/// Extracts unique http(s) URLs from free-form text (plain lists or HTML).
pub fn extract_urls(text: &str) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut offset = 0usize;
    while offset < text.len() {
        let http = lower[offset..].find("http://");
        let https = lower[offset..].find("https://");
        let rel = match (http, https) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = offset + rel;
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
            .map_or(text.len(), |e| start + e);
        let url = text[start..end]
            .trim_end_matches(|c| matches!(c, ')' | ']' | ',' | ';' | '.' | '!'))
            .to_owned();
        if !url.is_empty() && !urls.contains(&url) {
            urls.push(url);
        }
        offset = end;
    }
    urls
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ExportedProfile {
        ExportedProfile {
            format: PROFILE_FORMAT.to_owned(),
            version: PROFILE_VERSION,
            profile: "Default".to_owned(),
            preferences: ExportedPreferences::default(),
            bookmarks: vec!["https://example.org/".to_owned()],
            history: vec![HistoryEntry {
                url: "https://example.org/".to_owned(),
                title: "Example".to_owned(),
                visited: "2026-01-01T00:00:00Z".to_owned(),
            }],
        }
    }

    #[test]
    fn round_trips_through_json() {
        let json = serde_json::to_string_pretty(&sample()).unwrap();
        let decoded: ExportedProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, sample());
        assert!(decoded.is_valid());
    }

    #[test]
    fn rejects_wrong_format_or_version() {
        let mut profile = sample();
        profile.format = "other".to_owned();
        assert!(!profile.is_valid());

        let mut profile = sample();
        profile.version = 2;
        assert!(!profile.is_valid());
    }

    #[test]
    fn merging_bookmarks_never_duplicates_an_existing_one() {
        let mut existing = vec!["https://a.example/".to_owned()];
        let added = merge_bookmarks(
            &mut existing,
            vec![
                "https://a.example/".to_owned(),
                "https://b.example/".to_owned(),
                "https://b.example/".to_owned(),
            ],
        );
        assert_eq!(added, 1);
        assert_eq!(existing, vec!["https://a.example/", "https://b.example/"]);
        assert_eq!(merge_bookmarks(&mut existing, Vec::new()), 0);
    }

    #[test]
    fn imports_only_unique_http_urls() {
        let bookmarks = import_bookmarks(&[
            "https://a.example/".to_owned(),
            "https://a.example/".to_owned(),
            "kitten://home".to_owned(),
            "ftp://b.example/".to_owned(),
            "https://c.example/".to_owned(),
        ]);
        assert_eq!(
            bookmarks,
            vec![
                "https://a.example/".to_owned(),
                "https://c.example/".to_owned()
            ]
        );
    }

    #[test]
    fn extracts_urls_from_plain_text_and_html() {
        let plain = extract_urls("site https://a.example/ and http://b.example/page?q=1.");
        assert_eq!(
            plain,
            vec![
                "https://a.example/".to_owned(),
                "http://b.example/page?q=1".to_owned()
            ]
        );

        let html = extract_urls(
            "<DT><A HREF=\"https://c.example/\">C</A><A HREF='https://d.example/'>D</A>",
        );
        assert_eq!(
            html,
            vec![
                "https://c.example/".to_owned(),
                "https://d.example/".to_owned()
            ]
        );
    }
}
