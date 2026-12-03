//! Per-site permission memory.
//!
//! A permission dialog is only useful if it can be answered once. Decisions are
//! stored per origin and per permission in the profile (`permissions.json`) and
//! can be revoked on `kitten://permissions`; nothing leaves the machine.

use std::path::Path;

use serde::{Deserialize, Serialize};
use crate::localization::{ui_text, UiLanguage};

fn permission_text(key: &str) -> Option<(&'static str, &'static str)> {
    Some(match key {
        "microphone" => ("le microphone", "the microphone"),
        "camera" => ("la caméra", "the camera"),
        "geolocation" => ("votre position", "your location"),
        "notifications" => ("les notifications", "notifications"),
        "clipboard-read" => ("le presse-papiers", "the clipboard"),
        "multiple-downloads" => ("plusieurs téléchargements automatiques", "multiple automatic downloads"),
        "file-read-write" => ("vos fichiers", "your files"),
        _ => return None,
    })
}

pub fn permission_label(key: &str, language: UiLanguage) -> String {
    let (french, english) = permission_text(key).unwrap_or(("Permission inconnue", "Unknown permission"));
    ui_text(language, french, english)
}

/// One remembered decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionEntry {
    /// Full serialized HTTP(S) origin.
    pub origin: String,
    /// Stable, language-independent permission identifier.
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
        let mut permissions = crate::store::Store::open(profile_dir).load_permissions();
        // A host-only legacy grant cannot be assigned to an origin safely.
        permissions.entries.retain(|entry| {
            Self::normalize_origin(&entry.origin).as_deref() == Some(&entry.origin)
                && permission_text(&entry.permission).is_some()
        });
        permissions
    }

    /// Persists the decisions.
    pub fn save(&self, profile_dir: &Path) -> std::io::Result<()> {
        crate::store::Store::open(profile_dir).save_permissions(self)
    }

    /// The origin key used for a web page. Opaque origins cannot hold grants.
    pub fn normalize_origin(uri: &str) -> Option<String> {
        let parsed = url::Url::parse(uri).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        Some(parsed.origin().ascii_serialization())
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
    fn origins_include_scheme_and_non_default_port() {
        assert_eq!(
            Permissions::normalize_origin("https://Meet.Example.ORG/room/1"),
            Some("https://meet.example.org".into())
        );
        assert_eq!(Permissions::normalize_origin("http://meet.example.org:8080/"), Some("http://meet.example.org:8080".into()));
        assert_eq!(Permissions::normalize_origin("kitten://home"), None);
        assert_eq!(Permissions::normalize_origin("  "), None);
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
