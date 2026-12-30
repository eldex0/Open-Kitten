//! Brave-style shield filter engine.
//!
//! Parses the common subset of the Adblock Plus syntax so a bundled list can
//! block ads and trackers and hide page elements:
//!
//! - network rules: `||host^`, `|prefix`, `*` wildcards, `^` separators,
//!   trailing `|`, `@@` exceptions, `$third-party` / `$~third-party`,
//!   `$domain=a|b` (with `~a` exclusions) and resource-type options
//!   (`$script`, `$image`, `$stylesheet`, `$xhr`, `$media`, `$font`,
//!   `$subdocument`, `$document`, `$other`);
//! - element hiding: `##selector`, `domain##selector`, `domain#@#selector`.
//!
//! A rule with an option the engine does not understand is dropped, never
//! widened. Two directions are not supported and are ignored: regular
//! expression rules (`/.../`) and procedural selectors (`#?#`).

use std::collections::BTreeSet;
use std::sync::OnceLock;

/// The bundled list shipped in the executable.
pub const BUNDLED_SHIELD_LIST: &str = include_str!("shields_list.txt");

/// Longest element-hiding stylesheet handed to one page.
const MAX_COSMETIC_BYTES: usize = 60_000;

/// The resource type shown to the filter engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Document,
    Script,
    Image,
    Stylesheet,
    Xhr,
    Media,
    Font,
    Other,
}

impl ResourceKind {
    fn from_option(name: &str) -> Option<Self> {
        match name {
            "document" | "doc" => Some(Self::Document),
            "script" => Some(Self::Script),
            "image" | "img" => Some(Self::Image),
            "stylesheet" | "css" => Some(Self::Stylesheet),
            "xmlhttprequest" | "xhr" => Some(Self::Xhr),
            "media" => Some(Self::Media),
            "font" => Some(Self::Font),
            "other" | "subdocument" | "frame" => Some(Self::Other),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Any,
    Sep,
    Char(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NetworkRule {
    tokens: Vec<Token>,
    host_anchor: bool,
    start_anchor: bool,
    end_anchor: bool,
    /// `Some(true)` matches third-party requests only, `Some(false)` first-party.
    third_party: Option<bool>,
    /// Empty means every resource type.
    kinds: Vec<ResourceKind>,
    /// Page hosts the rule applies to; empty means every host.
    domains: Vec<String>,
    excluded_domains: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CosmeticRule {
    selector: String,
    domains: Vec<String>,
    excluded_domains: Vec<String>,
    exception: bool,
}

/// A compiled shield list.
#[derive(Debug, Clone, Default)]
pub struct ShieldEngine {
    blocking: Vec<NetworkRule>,
    exceptions: Vec<NetworkRule>,
    cosmetic: Vec<CosmeticRule>,
}

/// The host of a web URL, lowercased, without port, userinfo or trailing dot.
/// Empty for schemes other than http and https.
pub fn host_of(url: &str) -> String {
    let rest = match url.split_once("://") {
        Some((scheme, rest))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            rest
        }
        Some(_) => return String::new(),
        None if url
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|head| head.contains(':')) =>
        {
            return String::new();
        }
        None => url,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or(rest)
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    host.trim_end_matches('.').to_ascii_lowercase()
}

fn is_separator(ch: char) -> bool {
    !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.' | '%'))
}

fn domain_matches(host: &str, domain: &str) -> bool {
    !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
}

fn domains_allow(domains: &[String], excluded: &[String], host: &str) -> bool {
    if excluded.iter().any(|domain| domain_matches(host, domain)) {
        return false;
    }
    domains.is_empty() || domains.iter().any(|domain| domain_matches(host, domain))
}

/// Walks the pattern against `text` starting at index 0. The pattern may stop
/// inside the text unless `end_anchor` is set.
fn walk(tokens: &[Token], chars: &[char], index: usize, end_anchor: bool) -> bool {
    match tokens.first() {
        None => !end_anchor || index == chars.len(),
        Some(Token::Any) => (index..=chars.len()).any(|next| walk(&tokens[1..], chars, next, end_anchor)),
        Some(Token::Sep) => {
            if index == chars.len() {
                walk(&tokens[1..], chars, index, end_anchor)
            } else if is_separator(chars[index]) {
                walk(&tokens[1..], chars, index + 1, end_anchor)
            } else {
                false
            }
        }
        Some(Token::Char(expected)) => {
            index < chars.len()
                && chars[index] == *expected
                && walk(&tokens[1..], chars, index + 1, end_anchor)
        }
    }
}

fn match_from(tokens: &[Token], text: &str, end_anchor: bool) -> bool {
    let chars: Vec<char> = text.chars().collect();
    walk(tokens, &chars, 0, end_anchor)
}

/// Byte offset of the host inside a lowercased URL with a scheme.
fn host_offset(url: &str) -> Option<usize> {
    let scheme_end = url.find("://")? + 3;
    let authority_end = url[scheme_end..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |offset| scheme_end + offset);
    let authority = &url[scheme_end..authority_end];
    let userinfo = authority.rfind('@').map_or(0, |at| at + 1);
    Some(scheme_end + userinfo)
}

impl NetworkRule {
    fn matches(&self, url: &str, host: &str, page_host: &str, kind: ResourceKind) -> bool {
        if !self.kinds.is_empty() && !self.kinds.contains(&kind) {
            return false;
        }
        if let Some(third_party_only) = self.third_party {
            let third_party = !page_host.is_empty()
                && !domain_matches(host, page_host)
                && !domain_matches(page_host, host);
            if third_party != third_party_only {
                return false;
            }
        }
        if !domains_allow(&self.domains, &self.excluded_domains, page_host) {
            return false;
        }
        if self.host_anchor {
            let Some(offset) = host_offset(url) else {
                return false;
            };
            let mut positions = vec![offset];
            for (index, byte) in url.bytes().enumerate().skip(offset) {
                if byte == b'.' {
                    positions.push(index + 1);
                }
            }
            positions
                .into_iter()
                .any(|start| match_from(&self.tokens, &url[start..], self.end_anchor))
        } else if self.start_anchor {
            match_from(&self.tokens, url, self.end_anchor)
        } else {
            (0..=url.len())
                .filter(|index| url.is_char_boundary(*index))
                .any(|index| match_from(&self.tokens, &url[index..], self.end_anchor))
        }
    }
}

impl CosmeticRule {
    fn applies_to(&self, host: &str) -> bool {
        domains_allow(&self.domains, &self.excluded_domains, host)
    }
}

fn parse_domains(part: &str) -> (Vec<String>, Vec<String>) {
    let mut domains = Vec::new();
    let mut excluded = Vec::new();
    for entry in part.split([',', '|']) {
        let entry = entry.trim().trim_start_matches('.').to_ascii_lowercase();
        if entry.is_empty() {
            continue;
        }
        if let Some(rest) = entry.strip_prefix('~') {
            if !rest.is_empty() {
                excluded.push(rest.to_owned());
            }
        } else {
            domains.push(entry);
        }
    }
    (domains, excluded)
}

fn parse_cosmetic(line: &str) -> Option<CosmeticRule> {
    // `#?#` procedural selectors are not supported; skip the whole line.
    if line.contains("#?#") || line.contains("#$#") || line.contains("#+#") {
        return None;
    }
    let (domains_part, selector, exception) = if let Some((domains, selector)) = line.split_once("#@#")
    {
        (domains, selector, true)
    } else if let Some((domains, selector)) = line.split_once("##") {
        (domains, selector, false)
    } else {
        return None;
    };
    let selector = selector.trim();
    if selector.is_empty()
        || selector.len() > 200
        || selector
            .chars()
            .any(|ch| matches!(ch, '{' | '}' | '<' | '>' | '`' | '\\' | '\n' | '\r'))
    {
        return None;
    }
    let (domains, excluded_domains) = parse_domains(domains_part);
    Some(CosmeticRule {
        selector: selector.to_owned(),
        domains,
        excluded_domains,
        exception,
    })
}

fn parse_network(line: &str) -> Option<(NetworkRule, bool)> {
    // Regular expression rules are outside the supported subset.
    if line.len() > 2 && line.starts_with('/') && line.ends_with('/') {
        return None;
    }
    let (exception, body) = match line.strip_prefix("@@") {
        Some(rest) => (true, rest),
        None => (false, line),
    };
    let (mut pattern, options) = match body.rsplit_once('$') {
        Some((pattern, options)) => (pattern, Some(options)),
        None => (body, None),
    };
    let mut rule = NetworkRule {
        tokens: Vec::new(),
        host_anchor: false,
        start_anchor: false,
        end_anchor: false,
        third_party: None,
        kinds: Vec::new(),
        domains: Vec::new(),
        excluded_domains: Vec::new(),
    };
    if let Some(options) = options {
        for option in options.split(',') {
            let option = option.trim();
            match option {
                "" | "important" => {}
                "third-party" | "3p" => rule.third_party = Some(true),
                "~third-party" | "first-party" | "1p" => rule.third_party = Some(false),
                _ => {
                    if let Some(domains) = option.strip_prefix("domain=") {
                        let (included, excluded) = parse_domains(domains);
                        rule.domains.extend(included);
                        rule.excluded_domains.extend(excluded);
                    } else if let Some(kind) = ResourceKind::from_option(option) {
                        rule.kinds.push(kind);
                    } else {
                        // An unknown option could widen the rule: drop it.
                        return None;
                    }
                }
            }
        }
    }
    if let Some(rest) = pattern.strip_prefix("||") {
        rule.host_anchor = true;
        pattern = rest;
    } else if let Some(rest) = pattern.strip_prefix('|') {
        rule.start_anchor = true;
        pattern = rest;
    }
    if let Some(rest) = pattern.strip_suffix('|') {
        rule.end_anchor = true;
        pattern = rest;
    }
    if pattern.is_empty() {
        return None;
    }
    let mut wildcards = 0;
    for ch in pattern.chars() {
        match ch {
            '*' => {
                wildcards += 1;
                if wildcards > 4 {
                    return None;
                }
                rule.tokens.push(Token::Any);
            }
            '^' => rule.tokens.push(Token::Sep),
            other => rule.tokens.push(Token::Char(other.to_ascii_lowercase())),
        }
    }
    if rule.tokens.iter().all(|token| matches!(token, Token::Any)) {
        return None;
    }
    Some((rule, exception))
}

impl ShieldEngine {
    /// Compiles a filter list. Invalid or unsupported lines are skipped.
    pub fn parse(list: &str) -> Self {
        let mut engine = Self::default();
        for raw in list.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
                continue;
            }
            if let Some(rule) = parse_cosmetic(line) {
                engine.cosmetic.push(rule);
                continue;
            }
            if let Some((rule, exception)) = parse_network(line) {
                if exception {
                    engine.exceptions.push(rule);
                } else {
                    engine.blocking.push(rule);
                }
            }
        }
        engine
    }

    /// `true` when `url` must be blocked on a page from `page_url`.
    /// An empty `page_url` means a top-level navigation (first-party).
    pub fn blocks(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool {
        let lower = url.to_ascii_lowercase();
        if !lower.starts_with("http://") && !lower.starts_with("https://") {
            return false;
        }
        let host = host_of(&lower);
        if host.is_empty() {
            return false;
        }
        let page_host = host_of(&page_url.to_ascii_lowercase());
        if self
            .exceptions
            .iter()
            .any(|rule| rule.matches(&lower, &host, &page_host, kind))
        {
            return false;
        }
        self.blocking
            .iter()
            .any(|rule| rule.matches(&lower, &host, &page_host, kind))
    }

    /// The element-hiding stylesheet for a page of `page_url`.
    pub fn cosmetic_css(&self, page_url: &str) -> String {
        let host = host_of(&page_url.to_ascii_lowercase());
        if host.is_empty() {
            return String::new();
        }
        let hidden: Vec<&str> = self
            .cosmetic
            .iter()
            .filter(|rule| rule.exception && rule.applies_to(&host))
            .map(|rule| rule.selector.as_str())
            .collect();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut css = String::new();
        for rule in &self.cosmetic {
            if rule.exception || hidden.contains(&rule.selector.as_str()) || !rule.applies_to(&host)
            {
                continue;
            }
            if !seen.insert(rule.selector.as_str()) {
                continue;
            }
            if css.len() + rule.selector.len() + 32 > MAX_COSMETIC_BYTES {
                break;
            }
            css.push_str(&rule.selector);
            css.push_str("{display:none !important}\n");
        }
        css
    }

    /// Total number of compiled rules (network, exceptions and cosmetic).
    pub fn rule_count(&self) -> usize {
        self.blocking.len() + self.exceptions.len() + self.cosmetic.len()
    }

    /// Number of network rules (blocking and exceptions).
    pub fn network_rule_count(&self) -> usize {
        self.blocking.len() + self.exceptions.len()
    }
}

static BUNDLED: OnceLock<ShieldEngine> = OnceLock::new();

/// The engine compiled from the bundled list.
pub fn bundled() -> &'static ShieldEngine {
    BUNDLED.get_or_init(|| ShieldEngine::parse(BUNDLED_SHIELD_LIST))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
! sample list
||ads.example.com^
||tracker.example.net/pixel.js$third-party
@@||ads.example.com/ok^
/ads/banner*.gif
example.org##.promo-box
example.org##.keep-me
example.org#@#.keep-me
~news.example.org##.cookie-wall
##.adsbygoogle
/^regex$/
||sponsor.example.com^$badoption
";

    #[test]
    fn only_web_urls_have_a_host() {
        assert_eq!(host_of("https://Example.ORG/x"), "example.org");
        assert_eq!(host_of("kitten://home"), "");
        assert_eq!(host_of("data:text/plain,hi"), "");
        let engine = ShieldEngine::parse("##.ad");
        assert!(engine.cosmetic_css("kitten://home").is_empty());
    }

    #[test]
    fn host_rules_match_the_domain_and_its_subdomains_only() {
        let engine = ShieldEngine::parse(SAMPLE);
        assert!(engine.blocks("https://ads.example.com/a.js", "https://site.test/", ResourceKind::Script));
        assert!(engine.blocks("https://cdn.ads.example.com/a.js", "https://site.test/", ResourceKind::Script));
        assert!(!engine.blocks("https://ads.example.com.example.info/a.js", "https://site.test/", ResourceKind::Script));
        assert!(!engine.blocks("https://example.com/a.js", "https://site.test/", ResourceKind::Script));
    }

    #[test]
    fn empty_page_url_means_a_first_party_navigation() {
        let engine = ShieldEngine::parse(SAMPLE);
        assert!(engine.blocks("https://ads.example.com/", "", ResourceKind::Document));
        // `$third-party` rules never block a top-level navigation.
        assert!(!engine.blocks("https://tracker.example.net/pixel.js", "", ResourceKind::Document));
        assert!(engine.blocks(
            "https://tracker.example.net/pixel.js",
            "https://news.test/",
            ResourceKind::Script
        ));
        // Same-site requests are first-party.
        assert!(!engine.blocks(
            "https://tracker.example.net/pixel.js",
            "https://tracker.example.net/",
            ResourceKind::Script
        ));
    }

    #[test]
    fn exceptions_and_wildcards_apply() {
        let engine = ShieldEngine::parse(SAMPLE);
        assert!(!engine.blocks("https://ads.example.com/ok/1.js", "https://site.test/", ResourceKind::Script));
        assert!(engine.blocks("https://site.test/ads/banner-300.gif", "https://site.test/", ResourceKind::Image));
        assert!(!engine.blocks("https://site.test/ads/banner-300.png", "https://site.test/", ResourceKind::Image));
    }

    #[test]
    fn unsupported_or_unknown_rules_are_dropped_not_widened() {
        let engine = ShieldEngine::parse(SAMPLE);
        assert!(!engine.blocks("https://sponsor.example.com/a", "https://site.test/", ResourceKind::Script));
        assert!(!engine.blocks("https://anything.test/regex", "https://site.test/", ResourceKind::Script));
        assert_eq!(engine.network_rule_count(), 4);
    }

    #[test]
    fn cosmetic_rules_are_scoped_by_domain_with_exceptions() {
        let engine = ShieldEngine::parse(SAMPLE);
        let css = engine.cosmetic_css("https://example.org/page");
        assert!(css.contains(".promo-box{display:none !important}"));
        assert!(css.contains(".adsbygoogle{display:none !important}"));
        assert!(!css.contains(".keep-me"), "exception selector must stay visible");
        // `~news.example.org` hides outside that host only.
        let news = engine.cosmetic_css("https://news.example.org/");
        assert!(!news.contains(".cookie-wall"));
        let blog = engine.cosmetic_css("https://blog.example.org/");
        assert!(blog.contains(".cookie-wall"));
    }

    #[test]
    fn cosmetic_selectors_cannot_break_out_of_the_stylesheet() {
        let engine = ShieldEngine::parse("##.ok\n##.bad{color:red}\n##<script>\n");
        let css = engine.cosmetic_css("https://site.test/");
        assert!(css.contains(".ok"));
        assert!(!css.contains("bad"));
        assert!(!css.contains("script"));
    }

    #[test]
    fn the_bundled_list_blocks_known_trackers_and_ships_cosmetic_rules() {
        let engine = bundled();
        assert!(engine.rule_count() > 40);
        assert!(engine.blocks("https://stats.doubleclick.net/x", "https://site.test/", ResourceKind::Xhr));
        assert!(engine.blocks("https://www.google-analytics.com/analytics.js", "https://site.test/", ResourceKind::Script));
        assert!(!engine.blocks("https://example.org/app.js", "https://example.org/", ResourceKind::Script));
        assert!(engine.cosmetic_css("https://example.org/").contains(".adsbygoogle"));
    }
}
