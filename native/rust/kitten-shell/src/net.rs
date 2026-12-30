//! Safe View HTTP transport — replaces `QNetworkAccessManager` in the C++
//! shell with a blocking `ureq` client (OS TLS via schannel, no C compiler).
//!
//! Redirects are followed manually so HTTPS→HTTP downgrades and the redirect
//! budget can be enforced by [`crate::fetch`].

use std::io::Read;
use std::time::Duration;

use url::Url;

use crate::fetch::{
    evaluate_redirect, validate_page, FetchError, RedirectDecision, MAX_PAGE_BYTES,
};
use crate::safe_view::SafeViewPage;
use crate::security::clean_url;

const USER_AGENT: &str = concat!(
    "Open-Kitten/",
    env!("CARGO_PKG_VERSION"),
    " Kitten-Engine/",
    env!("CARGO_PKG_VERSION")
);
const ACCEPT: &str = "text/html,application/xhtml+xml,text/plain;q=0.9,*/*;q=0.1";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .redirects(0)
        .user_agent(USER_AGENT)
        .build()
}

/// Resolves a `Location` header against `base` (absolute, relative, or
/// protocol-relative).
pub fn resolve_redirect_target(base: &str, location: &str) -> Option<String> {
    Url::parse(base)
        .ok()?
        .join(location)
        .ok()
        .map(|url| url.to_string())
}

/// Fetches and parses a page for Kitten Safe View.
pub fn fetch_safe_view(
    initial_url: &str,
    protection_enabled: bool,
) -> Result<SafeViewPage, FetchError> {
    let mut url = if protection_enabled {
        clean_url(initial_url)
    } else {
        initial_url.to_owned()
    };
    let mut redirect_count = 0usize;

    loop {
        let response = agent()
            .get(&url)
            .set("Accept", ACCEPT)
            .call()
            .map_err(|_| FetchError::Network)?;

        let status = response.status();
        if (300..400).contains(&status) {
            let location = response.header("Location").unwrap_or_default();
            let target = resolve_redirect_target(&url, location).unwrap_or_default();
            if target.is_empty() {
                return Err(FetchError::Network);
            }
            match evaluate_redirect(&url, &target, redirect_count, protection_enabled) {
                RedirectDecision::Follow => {
                    url = target;
                    redirect_count += 1;
                    continue;
                }
                RedirectDecision::Block => return Err(FetchError::Network),
                RedirectDecision::TooMany => return Err(FetchError::Network),
            }
        }

        let content_type = response
            .header("Content-Type")
            .unwrap_or_default()
            .to_owned();
        let final_url = response.get_url().to_owned();

        let mut body = Vec::new();
        let mut reader = response.into_reader();
        let mut limited = reader.by_ref().take(MAX_PAGE_BYTES as u64 + 1);
        let length = limited
            .read_to_end(&mut body)
            .map_err(|_| FetchError::Network)?;
        // Detect overflow beyond the cap.
        if length > MAX_PAGE_BYTES {
            return Err(FetchError::TooLarge);
        }

        validate_page(&final_url, length, &content_type, true, protection_enabled)?;

        let text = String::from_utf8_lossy(&body).into_owned();
        return Ok(SafeViewPage::from_html(&text, &final_url));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_absolute_relative_and_protocol_relative() {
        assert_eq!(
            resolve_redirect_target("https://a.example/x/y", "https://b.example/z"),
            Some("https://b.example/z".to_owned())
        );
        assert_eq!(
            resolve_redirect_target("https://a.example/x/y", "/root"),
            Some("https://a.example/root".to_owned())
        );
        assert_eq!(
            resolve_redirect_target("https://a.example/x/y", "//c.example/p"),
            Some("https://c.example/p".to_owned())
        );
        assert_eq!(resolve_redirect_target("not a url", "/x"), None);
    }
}
