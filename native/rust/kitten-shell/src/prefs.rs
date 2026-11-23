//! User preferences stored as one JSON document per profile.

use serde::{Deserialize, Serialize};

/// The full preference set. Missing fields fall back to [`Preferences::default`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    /// UI language code (defaults to French).
    pub language: String,
    /// Search engine id: `kitten`, `brave`, `qwant` or `duckduckgo`.
    pub search_engine: String,
    /// Prefer Kitten Safe View over the Chromium engine.
    pub prefer_safe_view: bool,
    /// WebView2 password autosave.
    pub password_autosave: bool,
    /// Shields: block known tracking hosts and refuse HTTPS downgrades.
    pub strict_tracking: bool,
    /// Restore every tab of the previous session on startup.
    pub restore_session: bool,
    /// Show the bookmarks bar under the toolbar.
    pub show_bookmarks_bar: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            language: "fr".to_owned(),
            search_engine: "kitten".to_owned(),
            prefer_safe_view: false,
            password_autosave: true,
            strict_tracking: true,
            restore_session: true,
            show_bookmarks_bar: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_ship_the_private_configuration() {
        let preferences = Preferences::default();
        assert_eq!(preferences.language, "fr");
        assert_eq!(preferences.search_engine, "kitten");
        assert!(preferences.strict_tracking);
        assert!(preferences.restore_session);
        assert!(preferences.show_bookmarks_bar);
        assert!(preferences.password_autosave);
        assert!(!preferences.prefer_safe_view);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let preferences: Preferences = serde_json::from_str(r#"{"strictTracking":false}"#).unwrap();
        assert!(!preferences.strict_tracking);
        assert_eq!(preferences.search_engine, "kitten");

        let blank: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(blank, Preferences::default());
    }

    #[test]
    fn round_trips_through_json() {
        let mut preferences = Preferences::default();
        preferences.search_engine = "qwant".to_owned();
        preferences.show_bookmarks_bar = false;
        preferences.language = "en".to_owned();
        let encoded = serde_json::to_string(&preferences).unwrap();
        let decoded: Preferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, preferences);
    }
}
