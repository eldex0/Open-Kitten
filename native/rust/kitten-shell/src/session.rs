//! Session save/restore — port of `BrowserWindow::save_session` /
//! `restore_session`.

use serde::{Deserialize, Serialize};

/// Maximum number of tabs restored from a session (the C++ caps with
/// `urls.mid(0, 20)`).
pub const MAX_RESTORED_TABS: usize = 20;

/// One tab as captured by a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTab {
    pub url: String,
    pub pinned: bool,
    /// Tab group name (empty when ungrouped).
    pub group: String,
}

/// A persisted session: three parallel lists plus the active index.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub urls: Vec<String>,
    pub pinned: Vec<bool>,
    pub groups: Vec<String>,
    pub active: i32,
}

impl Session {
    /// Builds a session from the given tabs and active index.
    pub fn from_tabs(tabs: &[SessionTab], active: usize) -> Session {
        // An empty URL cannot be restored, so it is dropped before the parallel
        // lists are built (otherwise they would diverge from each other).
        let kept: Vec<&SessionTab> = tabs
            .iter()
            .filter(|tab| !tab.url.trim().is_empty())
            .collect();
        Session {
            urls: kept.iter().map(|tab| tab.url.clone()).collect(),
            pinned: kept.iter().map(|tab| tab.pinned).collect(),
            groups: kept.iter().map(|tab| tab.group.clone()).collect(),
            active: active as i32,
        }
    }

    /// Returns the tabs to restore, capped at [`MAX_RESTORED_TABS`]. Missing
    /// pinned/group entries default to unpinned and ungrouped.
    pub fn restored_tabs(&self) -> Vec<SessionTab> {
        let count = self.urls.len().min(MAX_RESTORED_TABS);
        (0..count)
            .map(|index| SessionTab {
                url: self.urls[index].clone(),
                pinned: self.pinned.get(index).copied().unwrap_or(false),
                group: self.groups.get(index).cloned().unwrap_or_default(),
            })
            .collect()
    }

    /// Clamps the stored active index to a valid tab index for `tab_count` tabs.
    pub fn active_index(&self, tab_count: usize) -> usize {
        if tab_count == 0 {
            return 0;
        }
        (self.active.max(0) as usize).min(tab_count - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(url: &str, pinned: bool, group: &str) -> SessionTab {
        SessionTab {
            url: url.to_owned(),
            pinned,
            group: group.to_owned(),
        }
    }

    #[test]
    fn round_trips_through_json() {
        let session = Session::from_tabs(
            &[
                tab("https://a.example/", true, ""),
                tab("https://b.example/", false, "work"),
            ],
            1,
        );
        let json = serde_json::to_string(&session).unwrap();
        let decoded: Session = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, session);
    }

    #[test]
    fn blank_urls_are_left_out_of_a_saved_session() {
        let session = Session::from_tabs(
            &[
                tab("https://a.example/", true, ""),
                tab("   ", false, ""),
                tab("https://b.example/", false, ""),
            ],
            0,
        );
        assert_eq!(
            session.urls,
            vec!["https://a.example/", "https://b.example/"]
        );
        assert_eq!(session.pinned, vec![true, false]);
    }

    #[test]
    fn restores_tabs_capped_at_twenty() {
        let tabs: Vec<SessionTab> = (0..25)
            .map(|i| tab(&format!("https://{i}.example/"), false, ""))
            .collect();
        let session = Session::from_tabs(&tabs, 0);
        assert_eq!(session.restored_tabs().len(), MAX_RESTORED_TABS);
        assert_eq!(session.restored_tabs()[0].url, "https://0.example/");
        assert_eq!(session.restored_tabs()[19].url, "https://19.example/");
    }

    #[test]
    fn active_index_is_clamped() {
        let session = Session {
            urls: vec![
                "https://a.example/".to_owned(),
                "https://b.example/".to_owned(),
            ],
            active: 5,
            ..Default::default()
        };
        assert_eq!(session.active_index(2), 1);
        assert_eq!(session.active_index(0), 0);

        let negative = Session {
            active: -3,
            ..Default::default()
        };
        assert_eq!(negative.active_index(3), 0);
    }

    #[test]
    fn missing_pinned_and_groups_default() {
        let session = Session {
            urls: vec!["https://a.example/".to_owned()],
            pinned: vec![],
            groups: vec![],
            active: 0,
        };
        let restored = session.restored_tabs();
        assert_eq!(restored.len(), 1);
        assert!(!restored[0].pinned);
        assert!(restored[0].group.is_empty());
    }
}
