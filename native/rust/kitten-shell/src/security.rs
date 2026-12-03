//! Privacy protection backed by `kitten-security-core`.
//!
//! The C++ shell loaded a Rust DLL dynamically and had to account for a missing
//! or invalid library. Now that the whole shell is Rust, the security core is
//! linked directly, so it is always available.

pub use kitten_security_core::{is_tracking_host, strip_tracking_parameters};

/// Cleans tracking parameters from `url`.
pub fn clean_url(url: &str) -> String {
    strip_tracking_parameters(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_hosts_without_substring_false_positives() {
        assert!(is_tracking_host("stats.doubleclick.net"));
        assert!(!is_tracking_host("doubleclick.net.example.org"));
    }

    #[test]
    fn cleans_tracking_parameters() {
        assert_eq!(
            clean_url("https://example.org/p?utm_source=x&id=4#part"),
            "https://example.org/p?id=4#part"
        );
    }
}
