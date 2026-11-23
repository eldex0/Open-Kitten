//! Navigation and resource policy (port of the C++ policy lambdas in
//! `browser_tab.cpp`).

use kitten_engine::is_safe_web_url;

use crate::security::is_tracking_host;

/// Outcome of evaluating a top-level navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationDecision {
    /// Allow the navigation.
    Allow,
    /// Block the navigation.
    Block,
    /// A `kitten://` internal page; navigate the tab with the given target.
    Internal(String),
}

/// Evaluates a top-level navigation target.
pub fn evaluate_navigation(
    target: &str,
    current_url: &str,
    redirected: bool,
    protection_enabled: bool,
) -> NavigationDecision {
    if target
        .get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("kitten://"))
    {
        return NavigationDecision::Internal(target.to_owned());
    }
    if !is_safe_web_url(target) {
        return NavigationDecision::Block;
    }
    let Ok(parsed) = url::Url::parse(target) else {
        return NavigationDecision::Block;
    };
    let host = parsed.host_str().unwrap_or("");
    if protection_enabled && is_tracking_host(host) {
        return NavigationDecision::Block;
    }
    if protection_enabled && redirected {
        if let Ok(current) = url::Url::parse(current_url) {
            if current.scheme() == "https" && parsed.scheme() == "http" {
                return NavigationDecision::Block;
            }
        }
    }
    NavigationDecision::Allow
}

/// Evaluates a sub-resource load. Returns `true` to allow the load.
pub fn evaluate_resource(target: &str, protection_enabled: bool) -> bool {
    let Ok(parsed) = url::Url::parse(target) else {
        // Non-parseable (e.g. non-http) resources are allowed.
        return true;
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return true;
    }
    if !protection_enabled {
        return true;
    }
    !is_tracking_host(parsed.host_str().unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kitten_scheme_is_internal() {
        assert_eq!(
            evaluate_navigation("kitten://home", "", false, true),
            NavigationDecision::Internal("kitten://home".to_owned())
        );
    }

    #[test]
    fn tracking_hosts_are_blocked() {
        assert_eq!(
            evaluate_navigation("https://stats.doubleclick.net/x", "", false, true),
            NavigationDecision::Block
        );
        assert_eq!(
            evaluate_navigation("https://stats.doubleclick.net/x", "", false, false),
            NavigationDecision::Allow
        );
    }

    #[test]
    fn insecure_redirect_is_blocked() {
        assert_eq!(
            evaluate_navigation("http://example.org/", "https://secure.example/", true, true),
            NavigationDecision::Block
        );
        assert_eq!(
            evaluate_navigation(
                "http://example.org/",
                "https://secure.example/",
                false,
                true
            ),
            NavigationDecision::Allow
        );
    }

    #[test]
    fn resources_are_filtered_by_host() {
        assert!(!evaluate_resource(
            "https://google-analytics.com/a.js",
            true
        ));
        assert!(evaluate_resource("https://example.org/a.js", true));
        assert!(evaluate_resource(
            "https://google-analytics.com/a.js",
            false
        ));
        assert!(evaluate_resource("data:text/plain,hi", true));
    }
}
