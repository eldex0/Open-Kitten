//! URL safety and resolution for the Kitten Safe View renderer.

fn starts_with_ascii_case_insensitive(value: &str, prefix: &str) -> bool {
    value.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn valid_port(port: &str) -> bool {
    if port.is_empty() || port.len() > 5 {
        return false;
    }
    let mut value: u32 = 0;
    for byte in port.bytes() {
        if !byte.is_ascii_digit() {
            return false;
        }
        value = value * 10 + u32::from(byte - b'0');
    }
    value > 0 && value <= 65535
}

fn without_fragment(url: &str) -> String {
    match url.find('#') {
        Some(pos) => url[..pos].to_owned(),
        None => url.to_owned(),
    }
}

fn origin_of(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return String::new();
    };
    let start = scheme_end + 3;
    let path = url[start..]
        .find(|c| matches!(c, '/' | '?' | '#'))
        .map_or(url.len(), |offset| start + offset);
    url[..path].to_owned()
}

fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if part == ".." {
            parts.pop();
        } else if !part.is_empty() && part != "." {
            parts.push(part);
        }
    }
    let mut result = String::from("/");
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            result.push('/');
        }
        result.push_str(part);
    }
    if path.ends_with('/') && !result.ends_with('/') {
        result.push('/');
    }
    result
}

fn has_ascii_ws(url: &str) -> bool {
    url.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t' | b' '))
}

/// Returns true when `url` is a syntactically plausible http(s) URL.
pub fn is_safe_web_url(url: &str) -> bool {
    if url.is_empty() || url.len() > 8192 || has_ascii_ws(url) {
        return false;
    }
    if !starts_with_ascii_case_insensitive(url, "https://")
        && !starts_with_ascii_case_insensitive(url, "http://")
    {
        return false;
    }
    let separator = url.find("://").expect("prefix matched above");
    let host_start = separator + 3;
    let host_end = url[host_start..]
        .find(|c| matches!(c, '/' | '?' | '#'))
        .map_or(url.len(), |offset| host_start + offset);
    let authority = &url[host_start..host_end];
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host: &str;
    if authority.starts_with('[') {
        let Some(closing) = authority.find(']') else {
            return false;
        };
        host = &authority[..=closing];
        let remainder = &authority[closing + 1..];
        if !remainder.is_empty() && (!remainder.starts_with(':') || !valid_port(&remainder[1..])) {
            return false;
        }
    } else {
        match authority.find(':') {
            Some(colon) => {
                host = &authority[..colon];
                if !valid_port(&authority[colon + 1..]) {
                    return false;
                }
            }
            None => host = authority,
        }
    }
    if host.is_empty() || host == "[]" || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    if host.contains("..") {
        return false;
    }
    host.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'[' | b']' | b':')
    })
}

/// Resolves `relative` against `base` and returns an empty string on failure.
pub fn resolve_url(base: &str, relative: &str) -> String {
    if is_safe_web_url(relative) {
        return relative.to_owned();
    }
    if !is_safe_web_url(base) || relative.is_empty() || has_ascii_ws(relative) {
        return String::new();
    }
    let scheme_end = base.find("://").expect("base is safe");
    let scheme = &base[..scheme_end];
    if relative.starts_with("//") {
        let result = format!("{scheme}:{relative}");
        return if is_safe_web_url(&result) {
            result
        } else {
            String::new()
        };
    }
    if relative.starts_with('#') {
        return format!("{}{relative}", without_fragment(base));
    }
    if relative.starts_with('?') {
        let mut clean = without_fragment(base);
        if let Some(query) = clean.find('?') {
            clean.truncate(query);
        }
        return format!("{clean}{relative}");
    }
    let origin = origin_of(base);
    let mut relative_text = relative.to_owned();
    let mut suffix = String::new();
    if let Some(suffix_start) = relative_text.find(|c| matches!(c, '?' | '#')) {
        suffix = relative_text[suffix_start..].to_owned();
        relative_text.truncate(suffix_start);
    }
    let path: String;
    if relative_text.starts_with('/') {
        path = relative_text;
    } else {
        let base_path_start = base[scheme_end + 3..]
            .find('/')
            .map_or(base.len(), |offset| scheme_end + 3 + offset);
        let mut base_path = if base_path_start == base.len() {
            "/".to_owned()
        } else {
            base[base_path_start..].to_owned()
        };
        if let Some(query) = base_path.find(|c| matches!(c, '?' | '#')) {
            base_path.truncate(query);
        }
        let slash = base_path.rfind('/').unwrap_or(0);
        path = format!("{}{relative_text}", &base_path[..slash + 1]);
    }
    let result = format!("{origin}{}{suffix}", normalize_path(&path));
    if is_safe_web_url(&result) {
        result
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_and_rejects_urls() {
        assert!(!is_safe_web_url("une étiquette"));
        assert!(is_safe_web_url("https://example.org/path"));
        assert!(is_safe_web_url("HTTPS://example.org:443/path"));
        assert!(is_safe_web_url("http://[::1]:8080/"));
        assert!(!is_safe_web_url("javascript:alert(1)"));
        assert!(!is_safe_web_url("https://user@example.org/"));
        assert!(!is_safe_web_url("https://example.org:bad/"));
        assert!(!is_safe_web_url("https://example.org:70000/"));
        assert!(!is_safe_web_url("https://example..org/"));
        assert!(!is_safe_web_url("http://[::1]trailing/"));
    }

    #[test]
    fn resolves_relative_urls() {
        assert_eq!(
            resolve_url("https://example.org/a/index.html", "/next"),
            "https://example.org/next"
        );
        assert_eq!(
            resolve_url("https://example.org/a/b/index.html", "../next?q=1#x"),
            "https://example.org/a/next?q=1#x"
        );
        assert_eq!(
            resolve_url("https://example.org/a?old=1", "?new=2"),
            "https://example.org/a?new=2"
        );
    }
}
