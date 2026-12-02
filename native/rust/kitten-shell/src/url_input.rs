//! Address-bar input resolution (port of `BrowserTab::resolve_input`).

use crate::search::search_url;

/// Returns the scheme of `candidate` when it starts with `scheme:` and is not
/// just a `host:port` pair (`localhost:3000` has no scheme).
fn scheme_of(candidate: &str) -> Option<&str> {
    let (head, rest) = candidate.split_once(':')?;
    if rest.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    let mut characters = head.chars();
    if !characters.next()?.is_ascii_alphabetic() {
        return None;
    }
    if characters
        .all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.'))
    {
        Some(head)
    } else {
        None
    }
}

/// `true` for schemes a browser must never navigate to from the address bar:
/// they run script, read local files or hand the URL to another application.
fn is_forbidden_scheme(scheme: &str) -> bool {
    !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "kitten"
    )
}

/// `true` when the target is the local machine (plain HTTP is expected there).
fn is_loopback(candidate: &str) -> bool {
    let authority = candidate.split(['/', '?', '#']).next().unwrap_or(candidate);
    let host = authority
        .rsplit_once('@')
        .map(|(_, host)| host)
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or(authority);
    host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "[::1]"
}

/// Resolves an address-bar entry into a navigable URL.
///
/// Returns an empty string when the input is empty or uses a scheme the browser
/// refuses to open (so `javascript:` cannot be typed in). Search-engine queries
/// are dispatched to the configured provider; bare hosts are upgraded to HTTPS,
/// except loopback hosts which keep plain HTTP.
pub fn resolve_input(input: &str, search_engine: &str) -> String {
    let candidate = input.trim();
    if candidate.is_empty() {
        return String::new();
    }
    if candidate
        .get(..9)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("kitten://"))
    {
        return candidate.to_owned();
    }
    if let Some(scheme) = scheme_of(candidate) {
        if is_forbidden_scheme(scheme) {
            return String::new();
        }
    }
    let looks_like_search = candidate.contains(' ')
        || (!candidate.contains("://")
            && !candidate.contains('.')
            && !candidate.contains(':')
            && !candidate.eq_ignore_ascii_case("localhost"));
    if looks_like_search {
        return search_url(search_engine, candidate);
    }
    if !candidate.contains("://") {
        return if is_loopback(candidate) {
            format!("http://{candidate}")
        } else {
            format!("https://{candidate}")
        };
    }
    candidate.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_yields_empty() {
        assert_eq!(resolve_input("   ", "duckduckgo"), "");
        assert_eq!(resolve_input("\n\t ", "duckduckgo"), "");
    }

    #[test]
    fn kitten_scheme_passes_through_case_insensitively() {
        assert_eq!(
            resolve_input("kitten://home", "duckduckgo"),
            "kitten://home"
        );
        assert_eq!(
            resolve_input("KITTEN://privacy", "duckduckgo"),
            "KITTEN://privacy"
        );
    }

    #[test]
    fn bare_words_are_searches() {
        assert_eq!(
            resolve_input("kitten browser", "duckduckgo"),
            "https://duckduckgo.com/?q=kitten%20browser"
        );
        assert_eq!(resolve_input("localhost", "duckduckgo"), "http://localhost");
    }

    #[test]
    fn dotted_hosts_are_upgraded_to_https() {
        assert_eq!(
            resolve_input("example.org", "duckduckgo"),
            "https://example.org"
        );
    }

    #[test]
    fn full_urls_are_left_untouched() {
        assert_eq!(
            resolve_input("http://example.org/x", "duckduckgo"),
            "http://example.org/x"
        );
    }

    #[test]
    fn executable_and_local_schemes_are_refused() {
        for input in [
            "javascript:alert(1)",
            "JavaScript:alert(document.cookie)",
            "data:text/html,<script>alert(1)</script>",
            "file:///C:/Windows/System32/",
            "mailto:someone@example.org",
            "vbscript:msgbox(1)",
            "about:blank",
        ] {
            assert_eq!(
                resolve_input(input, "kitten"),
                "",
                "{input} must be refused"
            );
        }
    }

    #[test]
    fn loopback_hosts_keep_plain_http_and_ports() {
        assert_eq!(
            resolve_input("localhost:3000", "kitten"),
            "http://localhost:3000"
        );
        assert_eq!(
            resolve_input("127.0.0.1:8080/admin", "kitten"),
            "http://127.0.0.1:8080/admin"
        );
        assert_eq!(
            resolve_input("example.org:8443", "kitten"),
            "https://example.org:8443"
        );
    }

    #[test]
    fn scheme_detection_ignores_host_ports() {
        assert_eq!(scheme_of("localhost:3000"), None);
        assert_eq!(scheme_of("http://example.org"), Some("http"));
        assert_eq!(scheme_of("example.org"), None);
    }
}
