//! Per-site shield settings, following the Brave model: the shield button acts
//! on the current site, each site remembers its own state, and scripts can be
//! blocked for one site while the other protections stay on.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Shields state remembered for one site host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SiteShield {
    /// Shields active for this site (default: on).
    pub enabled: bool,
    /// JavaScript blocked for this site (default: allowed).
    pub block_scripts: bool,
}

impl Default for SiteShield {
    fn default() -> Self {
        SiteShield {
            enabled: true,
            block_scripts: false,
        }
    }
}

/// The host of a web page, or `None` for internal pages and malformed input.
pub fn host_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    parsed.host_str().map(|host| host.trim_end_matches('.').to_ascii_lowercase())
}

/// Per-site overrides, persisted as `shields.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ShieldSettings {
    sites: BTreeMap<String, SiteShield>,
}

impl ShieldSettings {
    /// State for `host`; unknown sites use the defaults.
    pub fn state(&self, host: &str) -> SiteShield {
        self.sites
            .get(&host.to_ascii_lowercase())
            .copied()
            .unwrap_or_default()
    }

    /// `true` when shields are on for `host`.
    pub fn is_enabled(&self, host: &str) -> bool {
        self.state(host).enabled
    }

    /// `true` when JavaScript must be blocked for `host`. A site with shields
    /// off never blocks scripts, so the two switches cannot disagree.
    pub fn scripts_blocked(&self, host: &str) -> bool {
        let state = self.state(host);
        state.enabled && state.block_scripts
    }

    /// `true` when shields are on for a whole URL (internal pages count as on).
    pub fn enabled_for(&self, url: &str) -> bool {
        host_of(url).is_none_or(|host| self.is_enabled(&host))
    }

    /// `true` when scripts are blocked for a whole URL.
    pub fn scripts_blocked_for(&self, url: &str) -> bool {
        host_of(url).is_some_and(|host| self.scripts_blocked(&host))
    }

    /// Flips shields for `host` and returns the new state.
    pub fn toggle(&mut self, host: &str) -> bool {
        let key = host.to_ascii_lowercase();
        let state = self.sites.entry(key.clone()).or_default();
        state.enabled = !state.enabled;
        let enabled = state.enabled;
        self.prune(&key);
        enabled
    }

    /// Flips the script switch for `host` and returns the new state.
    pub fn toggle_scripts(&mut self, host: &str) -> bool {
        let key = host.to_ascii_lowercase();
        let state = self.sites.entry(key.clone()).or_default();
        state.block_scripts = !state.block_scripts;
        let blocked = state.block_scripts;
        self.prune(&key);
        blocked
    }

    /// Forgets the override for `host` (back to defaults).
    pub fn reset(&mut self, host: &str) {
        self.sites.remove(&host.to_ascii_lowercase());
    }

    /// Every site with a non-default state, for the shields page.
    pub fn sites(&self) -> impl Iterator<Item = (&str, SiteShield)> {
        self.sites.iter().map(|(host, state)| (host.as_str(), *state))
    }

    /// Drops an entry that equals the defaults so the file stays small.
    fn prune(&mut self, host: &str) {
        if self.sites.get(host) == Some(&SiteShield::default()) {
            self.sites.remove(host);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_sites_use_defaults() {
        let settings = ShieldSettings::default();
        assert!(settings.is_enabled("example.org"));
        assert!(!settings.scripts_blocked("example.org"));
        assert!(settings.enabled_for("https://example.org/page"));
        assert!(settings.enabled_for("kitten://settings"));
        assert_eq!(host_of("https://Example.ORG./x"), Some("example.org".to_owned()));
        assert_eq!(host_of("kitten://home"), None);
    }

    #[test]
    fn shields_toggle_per_site_and_scripts_follow_shields() {
        let mut settings = ShieldSettings::default();
        assert!(!settings.toggle("a.example"));
        assert!(!settings.is_enabled("a.example"));
        assert!(settings.is_enabled("b.example"), "other sites keep shields");

        // Script blocking on a site with shields on takes effect.
        assert!(settings.toggle_scripts("b.example"));
        assert!(settings.scripts_blocked("b.example"));

        // Disabling shields on that site also lifts script blocking.
        assert!(!settings.toggle("b.example"));
        assert!(!settings.scripts_blocked("b.example"));

        // Turning shields back on restores the site's script switch.
        assert!(settings.toggle("b.example"));
        assert!(settings.scripts_blocked("b.example"));
    }

    #[test]
    fn defaults_are_pruned_and_round_trip_through_json() {
        let mut settings = ShieldSettings::default();
        settings.toggle("a.example");
        settings.toggle("a.example");
        assert_eq!(settings.sites().count(), 0, "back to defaults leaves no entry");

        settings.toggle("a.example");
        settings.toggle_scripts("b.example");
        let encoded = serde_json::to_string(&settings).unwrap();
        let decoded: ShieldSettings = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, settings);
        assert_eq!(decoded.sites().count(), 2);

        settings.reset("a.example");
        assert!(settings.is_enabled("a.example"));
    }
}
