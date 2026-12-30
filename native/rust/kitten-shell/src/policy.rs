//! Navigation and resource policy (port of the C++ policy lambdas in
//! `browser_tab.cpp`).
//!
//! Two layers: the URL policy (internal pages, safe schemes, HTTPS downgrade)
//! and the shield filter engine from `kitten_security_core`, which decides
//! which requests the bundled list blocks and which elements it hides.

use kitten_engine::is_safe_web_url;
use kitten_security_core::{bundled_shields, ResourceKind, ShieldEngine};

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

/// Evaluates a top-level navigation target with the bundled shield list.
pub fn evaluate_navigation(
    target: &str,
    current_url: &str,
    redirected: bool,
    protection_enabled: bool,
) -> NavigationDecision {
    evaluate_navigation_with(
        bundled_shields(),
        target,
        current_url,
        redirected,
        protection_enabled,
    )
}

/// Evaluates a top-level navigation target against one filter engine.
pub fn evaluate_navigation_with(
    engine: &ShieldEngine,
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
    if protection_enabled && engine.blocks(target, "", ResourceKind::Document) {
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

/// The HTTPS address to use instead of this plain HTTP one, or `None` when the
/// URL is already secure or not HTTP.
pub fn upgrade_to_https(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    scheme
        .eq_ignore_ascii_case("http")
        .then(|| format!("https://{rest}"))
}

/// Guesses the resource type from the URL path, since WebView2 does not expose
/// the fetch destination to the resource filter.
pub fn resource_kind(target: &str) -> ResourceKind {
    let path = target
        .split(['?', '#'])
        .next()
        .unwrap_or(target)
        .to_ascii_lowercase();
    let extension = path.rsplit_once('.').map(|(_, extension)| extension);
    match extension {
        Some("js" | "mjs" | "cjs") => ResourceKind::Script,
        Some("css") => ResourceKind::Stylesheet,
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" | "avif") => {
            ResourceKind::Image
        }
        Some("woff" | "woff2" | "ttf" | "otf" | "eot") => ResourceKind::Font,
        Some("mp4" | "webm" | "mp3" | "ogg" | "wav" | "m4a" | "m4v" | "mov") => {
            ResourceKind::Media
        }
        _ => ResourceKind::Other,
    }
}

/// Evaluates a sub-resource load. Returns `true` to allow the load.
pub fn evaluate_resource(target: &str, protection_enabled: bool) -> bool {
    evaluate_resource_with(bundled_shields(), target, "", protection_enabled)
}

/// Evaluates a sub-resource load for a page, with one filter engine.
pub fn evaluate_resource_with(
    engine: &ShieldEngine,
    target: &str,
    page_url: &str,
    protection_enabled: bool,
) -> bool {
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
    !engine.blocks(target, page_url, resource_kind(target))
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

    #[test]
    fn a_page_rule_uses_the_page_host_and_resource_type() {
        let engine = ShieldEngine::parse(
            "||cdn.example^$third-party,script\n||cdn.example^$domain=ok.example\n",
        );
        // Third-party script from the CDN: blocked.
        assert!(!evaluate_resource_with(
            &engine,
            "https://cdn.example/app.js",
            "https://site.example/",
            true
        ));
        // The same file on the CDN's own page is first-party: allowed.
        assert!(evaluate_resource_with(
            &engine,
            "https://cdn.example/app.js",
            "https://cdn.example/",
            true
        ));
        // An image from the same host is not a script: allowed.
        assert!(evaluate_resource_with(
            &engine,
            "https://cdn.example/logo.png",
            "https://site.example/",
            true
        ));
        // `$domain=` restricts the rule to one page host.
        assert!(!evaluate_resource_with(
            &engine,
            "https://cdn.example/logo.png",
            "https://ok.example/",
            true
        ));
        assert!(evaluate_resource_with(
            &engine,
            "https://cdn.example/logo.png",
            "https://other.example/",
            true
        ));
    }

    #[test]
    fn plain_http_is_upgraded_and_secure_urls_are_left_alone() {
        assert_eq!(
            upgrade_to_https("http://example.org/a?b=1"),
            Some("https://example.org/a?b=1".to_owned())
        );
        assert_eq!(upgrade_to_https("https://example.org/"), None);
        assert_eq!(upgrade_to_https("kitten://home"), None);
        assert_eq!(upgrade_to_https("http://"), Some("https://".to_owned()));
        assert_eq!(
            upgrade_to_https("HTTP://Example.org/"),
            Some("https://Example.org/".to_owned())
        );
    }

    #[test]
    fn resource_kinds_come_from_the_extension() {
        assert_eq!(resource_kind("https://a.test/x/app.js?v=2"), ResourceKind::Script);
        assert_eq!(resource_kind("https://a.test/style.CSS"), ResourceKind::Stylesheet);
        assert_eq!(resource_kind("https://a.test/pic.webp"), ResourceKind::Image);
        assert_eq!(resource_kind("https://a.test/f.woff2"), ResourceKind::Font);
        assert_eq!(resource_kind("https://a.test/v.mp4"), ResourceKind::Media);
        assert_eq!(resource_kind("https://a.test/api/data"), ResourceKind::Other);
    }
}
