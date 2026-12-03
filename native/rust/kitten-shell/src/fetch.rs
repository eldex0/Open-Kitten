//! Safe View fetch policy — port of the decision logic in
//! `BrowserTab::start_request` / `finish_navigation`.
//!
//! The actual HTTP transport is layered on top of these pure functions.

use kitten_engine::is_safe_web_url;
use url::Url;

use crate::security::is_tracking_host;

/// Maximum accepted page size (5 MiB), matching `kMaximumPageBytes`.
pub const MAX_PAGE_BYTES: usize = 5 * 1024 * 1024;
/// Maximum redirect depth, matching `kMaximumRedirects`.
pub const MAX_REDIRECTS: usize = 10;

/// Whether a `Content-Type` header is acceptable for Safe View rendering.
pub fn is_supported_content_type(content_type: &str) -> bool {
    let content_type = content_type.to_ascii_lowercase();
    content_type.is_empty()
        || content_type.contains("text/html")
        || content_type.contains("application/xhtml")
        || content_type.contains("text/plain")
}

/// Whether a fetched body exceeds the size limit.
pub fn page_too_large(body_len: usize) -> bool {
    body_len > MAX_PAGE_BYTES
}

/// Outcome of evaluating a redirect from `from_url` to `to_url`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectDecision {
    Follow,
    Block,
    TooMany,
}

/// Evaluates a single redirect hop.
pub fn evaluate_redirect(
    from_url: &str,
    to_url: &str,
    redirect_count: usize,
    protection_enabled: bool,
) -> RedirectDecision {
    if redirect_count >= MAX_REDIRECTS {
        return RedirectDecision::TooMany;
    }
    if protection_enabled {
        if let (Ok(from), Ok(to)) = (Url::parse(from_url), Url::parse(to_url)) {
            if from.scheme() == "https" && to.scheme() == "http" {
                return RedirectDecision::Block;
            }
        }
    }
    RedirectDecision::Follow
}

/// Why a fetched page was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    Network,
    TooLarge,
    TrackingHost,
    UnsupportedContentType,
    InvalidUrl,
}

/// Validates a finished Safe View fetch, mirroring the `ok` / `tracking_host` /
/// `too_large` checks in `finish_navigation`.
pub fn validate_page(
    final_url: &str,
    body_len: usize,
    content_type: &str,
    network_ok: bool,
    protection_enabled: bool,
) -> Result<(), FetchError> {
    if !network_ok {
        return Err(FetchError::Network);
    }
    if body_len > MAX_PAGE_BYTES {
        return Err(FetchError::TooLarge);
    }
    if !is_supported_content_type(content_type) {
        return Err(FetchError::UnsupportedContentType);
    }
    if !is_safe_web_url(final_url) {
        return Err(FetchError::InvalidUrl);
    }
    let host = Url::parse(final_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    if protection_enabled && is_tracking_host(&host) {
        return Err(FetchError::TrackingHost);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_type_is_optional_or_html_like() {
        assert!(is_supported_content_type(""));
        assert!(is_supported_content_type("text/html; charset=utf-8"));
        assert!(is_supported_content_type("Application/XHTML+xml"));
        assert!(is_supported_content_type("text/plain"));
        assert!(!is_supported_content_type("image/png"));
    }

    #[test]
    fn size_limit_is_five_mebibytes() {
        assert!(!page_too_large(5 * 1024 * 1024));
        assert!(page_too_large(5 * 1024 * 1024 + 1));
    }

    #[test]
    fn redirects_are_bounded_and_https_downgrades_blocked() {
        assert_eq!(
            evaluate_redirect("https://a/", "http://b/", 0, true),
            RedirectDecision::Block
        );
        assert_eq!(
            evaluate_redirect("https://a/", "http://b/", 0, false),
            RedirectDecision::Follow
        );
        assert_eq!(
            evaluate_redirect("https://a/", "https://b/", 9, true),
            RedirectDecision::Follow
        );
        assert_eq!(
            evaluate_redirect("https://a/", "https://b/", 10, true),
            RedirectDecision::TooMany
        );
    }

    #[test]
    fn page_validation_covers_each_rejection() {
        let ok = validate_page("https://example.org/", 100, "text/html", true, true);
        assert!(ok.is_ok());

        assert_eq!(
            validate_page("https://example.org/", 100, "text/html", false, true),
            Err(FetchError::Network)
        );
        assert_eq!(
            validate_page(
                "https://example.org/",
                MAX_PAGE_BYTES + 1,
                "text/html",
                true,
                true
            ),
            Err(FetchError::TooLarge)
        );
        assert_eq!(
            validate_page("https://example.org/", 100, "image/png", true, true),
            Err(FetchError::UnsupportedContentType)
        );
        assert_eq!(
            validate_page("javascript:x", 100, "text/html", true, true),
            Err(FetchError::InvalidUrl)
        );
        assert_eq!(
            validate_page(
                "https://google-analytics.com/x",
                100,
                "text/html",
                true,
                true
            ),
            Err(FetchError::TrackingHost)
        );
        assert!(validate_page(
            "https://google-analytics.com/x",
            100,
            "text/html",
            true,
            false
        )
        .is_ok());
    }
}
