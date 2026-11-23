//! Address-bar input resolution (port of `BrowserTab::resolve_input`).

use crate::search::search_url;

/// Resolves an address-bar entry into a navigable URL.
///
/// Returns an empty string when the input is empty. Search-engine queries are
/// dispatched to the configured provider; bare hosts are upgraded to HTTPS.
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
    let looks_like_search = candidate.contains(' ')
        || (!candidate.contains("://")
            && !candidate.contains('.')
            && !candidate.eq_ignore_ascii_case("localhost"));
    if looks_like_search {
        return search_url(search_engine, candidate);
    }
    if !candidate.contains("://") {
        return format!("https://{candidate}");
    }
    candidate.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_yields_empty() {
        assert_eq!(resolve_input("   ", "duckduckgo"), "");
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
        assert_eq!(
            resolve_input("localhost", "duckduckgo"),
            "https://localhost"
        );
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
}
