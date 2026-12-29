//! User preferences stored as one JSON document per profile.

use serde::{Deserialize, Serialize};

/// The full preference set. Missing fields fall back to [`Preferences::default`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    /// UI language code (defaults to French).
    pub language: String,
    /// Search engine id from `crate::search::ENGINES`.
    pub search_engine: String,
    /// Prefer Kitten Safe View over the Chromium engine.
    pub prefer_safe_view: bool,
    /// WebView2 password autosave.
    pub password_autosave: bool,
    /// Shields: block known tracking hosts, ads and refuse HTTPS downgrades.
    pub strict_tracking: bool,
    /// HTTPS-Only: plain HTTP navigations are upgraded to HTTPS first.
    pub https_only: bool,
    /// Restore every tab of the previous session on startup.
    pub restore_session: bool,
    /// Show the bookmarks bar under the toolbar.
    pub show_bookmarks_bar: bool,
    /// Vertical tabs: the chrome becomes a left sidebar.
    pub vertical_tabs: bool,
    /// Zoom applied to every new tab (1.0 is actual size).
    pub default_zoom: f64,
}

/// Zoom values offered in settings, smallest first.
pub const ZOOM_CHOICES: [f64; 5] = [0.8, 0.9, 1.0, 1.25, 1.5];

/// Clamps a stored zoom to the offered range.
pub fn normalized_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return 1.0;
    }
    zoom.clamp(0.5, 2.0)
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            language: "fr".to_owned(),
            search_engine: "kitten".to_owned(),
            prefer_safe_view: false,
            password_autosave: true,
            strict_tracking: true,
            https_only: true,
            restore_session: true,
            show_bookmarks_bar: true,
            vertical_tabs: false,
            default_zoom: 1.0,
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
        assert!(preferences.https_only, "HTTPS-Only is on by default");
        assert!(preferences.restore_session);
        assert!(preferences.show_bookmarks_bar);
        assert!(!preferences.vertical_tabs, "tabs stay on top by default");
        assert!(preferences.password_autosave);
        assert!(!preferences.prefer_safe_view);
        assert_eq!(preferences.default_zoom, 1.0);
    }

    #[test]
    fn zoom_is_clamped_to_a_sane_range() {
        assert_eq!(normalized_zoom(0.1), 0.5);
        assert_eq!(normalized_zoom(9.0), 2.0);
        assert_eq!(normalized_zoom(f64::NAN), 1.0);
        assert_eq!(normalized_zoom(1.25), 1.25);
        assert_eq!(ZOOM_CHOICES[0], 0.8);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let preferences: Preferences = serde_json::from_str(r#"{"strictTracking":false}"#).unwrap();
        assert!(!preferences.strict_tracking);
        assert!(preferences.https_only, "older profiles get HTTPS-Only");
        assert_eq!(preferences.search_engine, "kitten");
        assert_eq!(preferences.default_zoom, 1.0, "new fields default");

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
