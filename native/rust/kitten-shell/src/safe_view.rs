//! Kitten Safe View render model — port of `BrowserTab::show_html` and the
//! `collect_css` helper in `browser_tab.cpp`.
//!
//! Turns raw HTML (fetched without remote scripts) into a parsed document plus
//! the extracted stylesheet and a display title.

use kitten_engine::{parse_css, parse_html, text_content, Document, Node, Rule};
use url::Url;

/// Appends the text of every `<style>` element (depth-first) to `output`.
pub fn collect_css(node: &Node, output: &mut String) {
    if node.name == "style" {
        output.push_str(&text_content(node));
        output.push('\n');
    }
    for child in &node.children {
        collect_css(child, output);
    }
}

/// Collapses internal whitespace runs to single spaces and trims, mirroring
/// Qt's `QString::simplified`.
pub fn simplify(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The parsed, ready-to-layout representation of a Safe View page.
#[derive(Debug, Clone)]
pub struct SafeViewPage {
    pub title: String,
    pub document: Document,
    pub rules: Vec<Rule>,
    pub url: String,
}

impl SafeViewPage {
    /// Builds a Safe View page from raw HTML and its final URL.
    ///
    /// Mirrors `BrowserTab::show_html`: parse the document, collect `<style>`
    /// CSS, derive the title (document title, else URL host, else the product
    /// name), and parse the collected stylesheet.
    pub fn from_html(source: &str, final_url: &str) -> SafeViewPage {
        let document = parse_html(source);
        let mut css = String::new();
        if let Some(root) = &document.root {
            collect_css(root, &mut css);
        }

        let mut title = if document.title.is_empty() {
            Url::parse(final_url)
                .ok()
                .and_then(|url| url.host_str().map(str::to_owned))
                .unwrap_or_default()
        } else {
            simplify(&document.title)
        };
        if title.is_empty() {
            title = "Open Kitten".to_owned();
        }

        let rules = parse_css(&css);
        SafeViewPage {
            title,
            document,
            rules,
            url: final_url.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_stylesheet_text() {
        let document = parse_html(
            "<html><head><style>h1 { color: red }</style></head>\
             <body><style>p { margin: 4px }</style></body></html>",
        );
        let mut css = String::new();
        collect_css(document.root.as_ref().unwrap(), &mut css);
        assert_eq!(css, "h1 { color: red }\np { margin: 4px }\n");
    }

    #[test]
    fn simplifies_whitespace_like_qt() {
        assert_eq!(simplify("  a\n\t b   c  "), "a b c");
        assert_eq!(simplify("   "), "");
    }

    #[test]
    fn extracts_title_and_rules() {
        let page = SafeViewPage::from_html(
            "<title>  Tom   &amp;\n Kitten </title><style>.note{color:#123456}</style>\
             <p class='note'>x</p>",
            "https://example.org/a",
        );
        assert_eq!(page.title, "Tom & Kitten");
        assert_eq!(page.url, "https://example.org/a");
        assert_eq!(page.rules.len(), 1);
        assert_eq!(page.rules[0].selector, ".note");
    }

    #[test]
    fn title_falls_back_to_host_then_product_name() {
        let no_title = SafeViewPage::from_html("<p>hi</p>", "https://example.org/path");
        assert_eq!(no_title.title, "example.org");

        let bad_url = SafeViewPage::from_html("<p>hi</p>", "not a url");
        assert_eq!(bad_url.title, "Open Kitten");
    }
}
