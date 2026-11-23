//! Per-tab back/forward navigation history — port of the `history_` /
//! `history_index_` logic in `browser_tab.cpp`.

/// A per-tab navigation stack. Recording a new URL drops any forward entries,
/// matching `BrowserTab::navigate`.
#[derive(Debug, Clone, Default)]
pub struct NavigationHistory {
    entries: Vec<String>,
    index: i32,
}

impl NavigationHistory {
    /// Records a navigation target, truncating forward history first.
    pub fn record(&mut self, url: &str) {
        while (self.entries.len() as i32) > self.index + 1 {
            self.entries.pop();
        }
        if self.entries.is_empty() || self.entries.last().map(String::as_str) != Some(url) {
            self.entries.push(url.to_owned());
        }
        self.index = self.entries.len() as i32 - 1;
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.index >= 0 && (self.index + 1) < self.entries.len() as i32
    }

    /// Moves back one entry and returns it.
    pub fn back(&mut self) -> Option<&str> {
        if !self.can_go_back() {
            return None;
        }
        self.index -= 1;
        Some(&self.entries[self.index as usize])
    }

    /// Moves forward one entry and returns it.
    pub fn forward(&mut self) -> Option<&str> {
        if !self.can_go_forward() {
            return None;
        }
        self.index += 1;
        Some(&self.entries[self.index as usize])
    }

    /// The current entry, if any.
    pub fn current(&self) -> Option<&str> {
        if self.index >= 0 {
            Some(&self.entries[self.index as usize])
        } else {
            None
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_in_order() {
        let mut history = NavigationHistory::default();
        history.record("https://a.example/");
        history.record("https://b.example/");
        history.record("https://c.example/");
        assert_eq!(history.len(), 3);
        assert_eq!(history.current(), Some("https://c.example/"));
        assert!(history.can_go_back());
        assert!(!history.can_go_forward());
    }

    #[test]
    fn back_and_forward_move_the_index() {
        let mut history = NavigationHistory::default();
        history.record("a");
        history.record("b");
        history.record("c");
        assert_eq!(history.back(), Some("b"));
        assert_eq!(history.back(), Some("a"));
        assert!(!history.can_go_back());
        assert_eq!(history.forward(), Some("b"));
        assert_eq!(history.forward(), Some("c"));
        assert!(!history.can_go_forward());
    }

    #[test]
    fn recording_drops_forward_entries() {
        let mut history = NavigationHistory::default();
        history.record("a");
        history.record("b");
        history.record("c");
        history.back(); // at "b"
        history.back(); // at "a"
        history.record("x");
        assert_eq!(history.len(), 2);
        assert_eq!(history.current(), Some("x"));
        assert!(!history.can_go_forward());
        assert_eq!(history.back(), Some("a"));
    }

    #[test]
    fn duplicate_tail_is_not_repeated() {
        let mut history = NavigationHistory::default();
        history.record("a");
        history.record("a");
        assert_eq!(history.len(), 1);
    }
}
