//! Per-site permission memory.
//!
//! A permission dialog is only useful if it can be answered once. Decisions are
//! stored per origin and per permission in the profile (`permissions.json`) and
//! can be revoked on `kitten://permissions`; nothing leaves the machine.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// One remembered decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionEntry {
    /// Lower-case host, or the raw URI when it has no host.
    pub origin: String,
    /// Localized permission label shown in the dialog.
    pub permission: String,
    pub allowed: bool,
}

/// Every remembered decision for one profile.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub entries: Vec<PermissionEntry>,
}

impl Permissions {
    /// Loads the profile's decisions.
    pub fn load(profile_dir: &Path) -> Permissions {
        crate::store::Store::open(profile_dir).load_permissions()
    }

    /// Persists the decisions.
    pub fn save(&self, profile_dir: &Path) -> std::io::Result<()> {
        crate::store::Store::open(profile_dir).save_permissions(self)
    }

    /// The origin key used for a page URI: its lower-case host, or the URI when
    /// no host can be parsed.
    pub fn normalize_origin(uri: &str) -> String {
        url::Url::parse(uri)
            .ok()
            .and_then(|parsed| parsed.host_str().map(|host| host.to_ascii_lowercase()))
            .unwrap_or_else(|| uri.trim().to_ascii_lowercase())
    }

    /// The remembered answer for one origin and permission.
    pub fn get(&self, origin: &str, permission: &str) -> Option<bool> {
        self.entries
            .iter()
            .find(|entry| {
                entry.origin.eq_ignore_ascii_case(origin) && entry.permission == permission
            })
            .map(|entry| entry.allowed)
    }

    /// Stores an answer, replacing a previous one. Returns `true` on change.
    pub fn remember(&mut self, origin: &str, permission: &str, allowed: bool) -> bool {
        if origin.trim().is_empty() || permission.trim().is_empty() {
            return false;
        }
        match self.entries.iter_mut().find(|entry| {
            entry.origin.eq_ignore_ascii_case(origin) && entry.permission == permission
        }) {
            Some(entry) => {
                if entry.allowed == allowed {
                    return false;
                }
                entry.allowed = allowed;
                true
            }
            None => {
                self.entries.push(PermissionEntry {
                    origin: origin.to_owned(),
                    permission: permission.to_owned(),
                    allowed,
                });
                true
            }
        }
    }

    /// Drops one decision by position. Returns `true` when it existed.
    pub fn forget(&mut self, index: usize) -> bool {
        if index >= self.entries.len() {
            return false;
        }
        self.entries.remove(index);
        true
    }

    /// Removes every decision for one origin.
    pub fn forget_origin(&mut self, origin: &str) -> usize {
        let before = self.entries.len();
        self.entries
            .retain(|entry| !entry.origin.eq_ignore_ascii_case(origin));
        before - self.entries.len()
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
    fn origins_are_lower_case_hosts() {
        assert_eq!(
            Permissions::normalize_origin("https://Meet.Example.ORG/room/1"),
            "meet.example.org"
        );
        assert_eq!(Permissions::normalize_origin("kitten://home"), "home");
        assert_eq!(Permissions::normalize_origin("  "), "");
    }

    #[test]
    fn decisions_are_remembered_and_replaced() {
        let mut permissions = Permissions::default();
        assert_eq!(permissions.get("a.example", "la caméra"), None);
        assert!(permissions.remember("a.example", "la caméra", true));
        assert_eq!(permissions.get("A.EXAMPLE", "la caméra"), Some(true));
        assert!(permissions.remember("a.example", "la caméra", false));
        assert_eq!(permissions.get("a.example", "la caméra"), Some(false));
        assert!(!permissions.remember("a.example", "la caméra", false));
        assert_eq!(permissions.len(), 1);
        assert!(!permissions.remember("", "la caméra", true));
    }

    #[test]
    fn decisions_can_be_revoked() {
        let mut permissions = Permissions::default();
        permissions.remember("a.example", "le micro", true);
        permissions.remember("a.example", "la caméra", true);
        permissions.remember("b.example", "le micro", false);
        assert_eq!(permissions.forget_origin("a.example"), 2);
        assert_eq!(permissions.len(), 1);
        assert_eq!(permissions.forget(0), true);
        assert_eq!(permissions.forget(0), false);
        assert!(permissions.is_empty());
    }
}
