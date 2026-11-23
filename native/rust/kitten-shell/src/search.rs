//! Search-engine selection and query URL building.
//!
//! Kitten Search is the project engine and the default. Other engines stay
//! selectable, and none of them receives anything except the query itself.

/// The project search engine endpoint.
pub const KITTEN_SEARCH_ENDPOINT: &str = "https://kitten-search.aichramale.chatgpt.site/";

/// Every selectable engine, project engine first.
pub const ENGINES: [&str; 4] = ["kitten", "brave", "qwant", "duckduckgo"];

/// Normalizes a stored search-engine id, defaulting to Kitten Search.
pub fn normalized_search_engine(engine: &str) -> String {
    let engine = engine.trim().to_lowercase();
    if ENGINES.contains(&engine.as_str()) {
        engine
    } else {
        "kitten".to_owned()
    }
}

/// Human-readable name for a search-engine id.
pub fn search_engine_name(engine: &str) -> &'static str {
    match engine {
        "kitten" => "Kitten Search",
        "brave" => "Brave Search",
        "qwant" => "Qwant",
        _ => "DuckDuckGo",
    }
}

/// Base endpoint for a search-engine id.
pub fn search_endpoint(engine: &str) -> &'static str {
    match engine {
        "kitten" => KITTEN_SEARCH_ENDPOINT,
        "brave" => "https://search.brave.com/search",
        "qwant" => "https://www.qwant.com/",
        _ => "https://duckduckgo.com/",
    }
}

/// Percent-encodes input over the unreserved set (`A-Z a-z 0-9 - . _ ~`).
pub fn percent_encode(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if unreserved {
            output.push(byte as char);
        } else {
            output.push('%');
            output.push_str(&format!("{byte:02X}"));
        }
    }
    output
}

/// Builds a search URL for `query` using `engine`.
pub fn search_url(engine: &str, query: &str) -> String {
    format!("{}?q={}", search_endpoint(engine), percent_encode(query))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_the_project_engine() {
        assert_eq!(normalized_search_engine(""), "kitten");
        assert_eq!(normalized_search_engine("unknown"), "kitten");
        assert_eq!(normalized_search_engine(" Brave "), "brave");
        assert_eq!(normalized_search_engine("qwant"), "qwant");
        assert_eq!(normalized_search_engine("kitten"), "kitten");
    }

    #[test]
    fn engine_order_starts_with_kitten() {
        assert_eq!(ENGINES[0], "kitten");
        assert_eq!(search_engine_name(ENGINES[0]), "Kitten Search");
    }

    #[test]
    fn names_and_endpoints_match() {
        assert_eq!(search_engine_name("kitten"), "Kitten Search");
        assert_eq!(search_engine_name("brave"), "Brave Search");
        assert_eq!(search_engine_name("qwant"), "Qwant");
        assert_eq!(search_engine_name("other"), "DuckDuckGo");
        assert_eq!(search_endpoint("kitten"), KITTEN_SEARCH_ENDPOINT);
        assert_eq!(search_endpoint("duckduckgo"), "https://duckduckgo.com/");
    }

    #[test]
    fn percent_encoding_matches_unreserved_set() {
        assert_eq!(percent_encode("hello world"), "hello%20world");
        assert_eq!(percent_encode("a+b=c"), "a%2Bb%3Dc");
        assert_eq!(percent_encode("é"), "%C3%A9");
        assert_eq!(percent_encode("AZaz09-._~"), "AZaz09-._~");
    }

    #[test]
    fn search_url_uses_the_selected_engine() {
        assert_eq!(
            search_url("kitten", "navigateur privé"),
            "https://kitten-search.aichramale.chatgpt.site/?q=navigateur%20priv%C3%A9"
        );
        assert_eq!(
            search_url("duckduckgo", "kitten browser"),
            "https://duckduckgo.com/?q=kitten%20browser"
        );
    }
}
