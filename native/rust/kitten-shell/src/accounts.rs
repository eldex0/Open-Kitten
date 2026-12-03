//! Local accounts: every account owns an independent browser profile.
//!
//! There is no server and no password: an account is a folder under the data
//! root holding its own preferences, history, bookmarks, session and search
//! index. `accounts.json` at the root records the names and which one is
//! active; switching an account restarts the browser on the other profile.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// File listing accounts, stored at the data root (outside every profile).
pub const ACCOUNTS_FILE: &str = "accounts.json";
/// Profile directory of the first account. It is the profile that existed
/// before accounts, so an existing installation keeps all its data.
pub const FIRST_DIR: &str = "Default";
/// How many accounts one installation may hold.
pub const MAX_ACCOUNTS: usize = 8;

fn valid_account_directory(name: &str) -> bool {
    name == FIRST_DIR || (2..=MAX_ACCOUNTS + 1).any(|index| name == format!("compte-{index}"))
}

/// Resolves an application-owned directory without accepting path aliases
/// or Windows junctions as account folders.
pub fn checked_profile_dir(root: &Path, name: &str) -> io::Result<PathBuf> {
    if !valid_account_directory(name) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid profile directory name"));
    }
    let path = root.join(name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & 0x400 != 0 {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "profile is a reparse point"));
                }
            }
            if !metadata.is_dir() || path.canonicalize()?.parent() != Some(root.canonicalize()?.as_path()) {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "profile directory is outside its root"));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    Ok(path)
}

/// One local account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Stable identifier, equal to the profile directory name.
    pub id: String,
    /// Display name chosen by the user.
    pub name: String,
    /// Profile directory, relative to the data root.
    #[serde(default)]
    pub dir: String,
}

/// The account list and the active account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accounts {
    pub active: String,
    #[serde(default)]
    pub accounts: Vec<Account>,
}

impl Default for Accounts {
    fn default() -> Self {
        Accounts {
            active: "default".to_owned(),
            accounts: vec![Account {
                id: "default".to_owned(),
                name: "Principal".to_owned(),
                dir: FIRST_DIR.to_owned(),
            }],
        }
    }
}

impl Accounts {
    /// Loads the account list, creating the default account on first run.
    pub fn load(root: &Path) -> Accounts {
        let accounts = Self::load_read_only(root);
        if !root.join(ACCOUNTS_FILE).exists() {
            let _ = accounts.save(root);
        }
        accounts
    }

    pub fn load_read_only(root: &Path) -> Accounts {
        fs::read(root.join(ACCOUNTS_FILE)).ok()
            .and_then(|bytes| serde_json::from_slice::<Accounts>(&bytes).ok())
            .filter(Accounts::is_consistent)
            .unwrap_or_default()
    }

    /// Writes the account list.
    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        fs::create_dir_all(root)?;
        let bytes = serde_json::to_vec_pretty(self).expect("accounts serialise");
        fs::write(root.join(ACCOUNTS_FILE), bytes)
    }

    fn is_consistent(&self) -> bool {
        !self.accounts.is_empty()
            && self.accounts.len() <= MAX_ACCOUNTS
            && self
                .accounts
                .iter()
                .enumerate()
                .all(|(index, account)| {
                    valid_account_directory(&account.dir)
                        && account.id == if account.dir == FIRST_DIR { "default" } else { &account.dir }
                        && self.accounts[..index].iter().all(|other| other.dir != account.dir)
                })
            && self
                .accounts
                .iter()
                .any(|account| account.id == self.active)
    }

    /// The account currently in use.
    pub fn active_account(&self) -> &Account {
        self.accounts
            .iter()
            .find(|account| account.id == self.active)
            .unwrap_or(&self.accounts[0])
    }

    /// Profile directory of the active account.
    pub fn profile_dir(&self, root: &Path) -> PathBuf {
        root.join(&self.active_account().dir)
    }

    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    /// Makes `id` the active account.
    pub fn switch(&mut self, id: &str) -> bool {
        if self.account(id).is_none() {
            return false;
        }
        self.active = id.to_owned();
        true
    }

    /// Adds an account; returns `None` when the limit is reached.
    pub fn create(&mut self, name: &str) -> Option<Account> {
        if self.accounts.len() >= MAX_ACCOUNTS {
            return None;
        }
        let dir = self.next_dir();
        let name = name.trim();
        let name: String = name.chars().take(40).collect();
        let account = Account {
            id: dir.clone(),
            name: if name.is_empty() {
                format!("Compte {}", self.accounts.len() + 1)
            } else {
                name
            },
            dir,
        };
        self.accounts.push(account.clone());
        Some(account)
    }

    fn next_dir(&self) -> String {
        for index in 2..=(MAX_ACCOUNTS + 1) {
            let candidate = format!("compte-{index}");
            if !self.accounts.iter().any(|account| account.dir == candidate) {
                return candidate;
            }
        }
        format!("compte-{}", self.accounts.len() + 1)
    }

    /// Removes an account (never the last one) and returns it so its folder can
    /// be deleted.
    pub fn remove(&mut self, id: &str) -> Option<Account> {
        if self.accounts.len() <= 1 {
            return None;
        }
        let position = self.accounts.iter().position(|account| account.id == id)?;
        let removed = self.accounts.remove(position);
        if self.active == removed.id {
            self.active = self.accounts[0].id.clone();
        }
        Some(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-accounts")
            .join(format!("{name}-{}", std::process::id()))
    }

    #[test]
    fn loaded_account_paths_must_be_unique_managed_folders() {
        let mut accounts = Accounts::default();
        accounts.accounts[0].dir = "unmanaged".to_owned();
        assert!(!accounts.is_consistent());
        assert!(checked_profile_dir(Path::new("profiles"), "unmanaged").is_err());
        let mut accounts = Accounts::default();
        accounts.accounts.push(accounts.accounts[0].clone());
        assert!(!accounts.is_consistent());
    }

    #[test]
    fn the_first_run_creates_and_persists_a_default_account() {
        let root = root("first");
        let _ = fs::remove_dir_all(&root);
        let accounts = Accounts::load(&root);
        assert_eq!(accounts.accounts.len(), 1);
        assert_eq!(accounts.active_account().dir, FIRST_DIR);
        assert!(root.join(ACCOUNTS_FILE).is_file(), "accounts.json written");
        assert_eq!(accounts.profile_dir(&root), root.join(FIRST_DIR));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn accounts_are_created_switched_and_removed() {
        let mut accounts = Accounts::default();
        let second = accounts.create("Travail").unwrap();
        assert_eq!(second.name, "Travail");
        assert_ne!(second.dir, FIRST_DIR);
        assert!(accounts.switch(&second.id));
        assert_eq!(accounts.active_account().name, "Travail");
        assert!(!accounts.switch("inconnu"));
        let removed = accounts.remove(&second.id).unwrap();
        assert_eq!(removed.id, second.id);
        assert_eq!(accounts.active, "default", "active falls back");
    }

    #[test]
    fn unnamed_and_too_long_accounts_are_normalised() {
        let mut accounts = Accounts::default();
        assert_eq!(accounts.create("   ").unwrap().name, "Compte 2");
        let long = "x".repeat(80);
        assert_eq!(accounts.create(&long).unwrap().name.chars().count(), 40);
    }

    #[test]
    fn the_last_account_cannot_be_removed() {
        let mut accounts = Accounts::default();
        assert!(accounts.remove("default").is_none());
        assert_eq!(accounts.accounts.len(), 1);
    }

    #[test]
    fn the_account_limit_is_enforced() {
        let mut accounts = Accounts::default();
        for index in 0..(MAX_ACCOUNTS + 3) {
            accounts.create(&format!("Compte {index}"));
        }
        assert_eq!(accounts.accounts.len(), MAX_ACCOUNTS);
    }

    #[test]
    fn a_corrupt_list_falls_back_to_the_default_account() {
        let root = root("corrupt");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(ACCOUNTS_FILE), b"{ not json").unwrap();
        let accounts = Accounts::load(&root);
        assert_eq!(accounts.accounts.len(), 1);
        assert_eq!(accounts.active, "default");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_list_round_trips_through_json() {
        let mut accounts = Accounts::default();
        accounts.create("Perso");
        let id = accounts.accounts[1].id.clone();
        accounts.switch(&id);
        let json = serde_json::to_string(&accounts).unwrap();
        let decoded: Accounts = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, accounts);
    }
}
