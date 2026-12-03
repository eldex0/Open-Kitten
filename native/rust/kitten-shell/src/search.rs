//! Search-engine selection and query URL building.
//!
//! Kitten Search is the project engine and the default, and it is local: a
//! query becomes a `kitten://search` page answered from the bundled index, so
//! nothing leaves the machine. The other engines stay selectable, and none of
//! them receives anything except the query itself.

/// The project search engine endpoint (an internal, local page).
pub const KITTEN_SEARCH_ENDPOINT: &str = "kitten://search";

/// Every selectable engine, project engine first.
pub const ENGINES: [&str; 8] = [
    "kitten", "brave", "qwant", "duckduckgo", "google", "bing", "ecosia", "startpage",
];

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
        "google" => "Google",
        "bing" => "Bing",
        "ecosia" => "Ecosia",
        "startpage" => "Startpage",
        _ => "DuckDuckGo",
    }
}

/// Base endpoint for a search-engine id.
pub fn search_endpoint(engine: &str) -> &'static str {
    match engine {
        "kitten" => KITTEN_SEARCH_ENDPOINT,
        "brave" => "https://search.brave.com/search",
        "qwant" => "https://www.qwant.com/",
        "google" => "https://www.google.com/search",
        "bing" => "https://www.bing.com/search",
        "ecosia" => "https://www.ecosia.org/search",
        "startpage" => "https://www.startpage.com/sp/search",
        _ => "https://duckduckgo.com/",
    }
}

pub(crate) fn search_parameter(engine: &str) -> &'static str {
    if engine == "startpage" { "query" } else { "q" }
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

/// Decodes a percent-encoded query (`%20`, `%C3%A9`, `+`).
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%'
            && index + 2 < bytes.len()
            && bytes[index + 1].is_ascii_hexdigit()
            && bytes[index + 2].is_ascii_hexdigit()
        {
            let high = (bytes[index + 1] as char).to_digit(16).unwrap_or(0) as u8;
            let low = (bytes[index + 2] as char).to_digit(16).unwrap_or(0) as u8;
            output.push(high * 16 + low);
            index += 3;
        } else if byte == b'+' {
            output.push(b' ');
            index += 1;
        } else {
            output.push(byte);
            index += 1;
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

/// Builds a search URL for `query` using `engine`.
pub fn search_url(engine: &str, query: &str) -> String {
    format!("{}?{}={}", search_endpoint(engine), search_parameter(engine), percent_encode(query))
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
    fn the_project_engine_is_local() {
        assert_eq!(search_endpoint("kitten"), "kitten://search");
        assert!(KITTEN_SEARCH_ENDPOINT.starts_with("kitten://"));
        assert_eq!(
            search_url("kitten", "navigateur privé"),
            "kitten://search?q=navigateur%20priv%C3%A9"
        );
    }

    #[test]
    fn queries_round_trip_through_percent_encoding() {
        for query in ["kitten browser", "météo paris", "a+b=c", "100% rust", ""] {
            assert_eq!(percent_decode(&percent_encode(query)), query);
        }
        assert_eq!(percent_decode("kitten+browser"), "kitten browser");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn search_url_uses_the_selected_engine() {
        assert_eq!(
            search_url("duckduckgo", "kitten browser"),
            "https://duckduckgo.com/?q=kitten%20browser"
        );
        assert_eq!(
            search_url("startpage", "chat & chien"),
            "https://www.startpage.com/sp/search?query=chat%20%26%20chien"
        );
    }
}
