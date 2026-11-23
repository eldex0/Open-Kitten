//! Kitten Safe View — isolated, text-first reading.
//!
//! Renders a parsed document to a static, self-contained HTML page with no
//! `<script>`, no remote resources, and no `javascript:` links. This is the
//! Rust replacement for the C++ `EngineView` text renderer: it reuses the
//! `kitten-engine` parser and re-emits only safe, reader-friendly markup.

use kitten_engine::{is_safe_web_url, Document, Node, NodeType};
use url::Url;

use crate::pages::html_escape;

/// Elements that are dropped entirely from reader output.
const SKIP: &[&str] = &[
    "head", "script", "style", "meta", "title", "link", "noscript", "iframe", "svg", "canvas",
    "object", "embed", "template",
];

fn resolve_href(base: &str, href: &str) -> String {
    Url::parse(base)
        .ok()
        .and_then(|base_url| base_url.join(href).ok())
        .map(|url| url.to_string())
        .unwrap_or_else(|| href.to_owned())
}

fn render_children(node: &Node, base: &str, output: &mut String) {
    for child in &node.children {
        render_node(child, base, output);
    }
}

fn render_node(node: &Node, base: &str, output: &mut String) {
    match node.node_type {
        NodeType::Text => output.push_str(&html_escape(&node.text)),
        NodeType::Document => render_children(node, base, output),
        NodeType::Element => {
            let name = node.name.as_str();
            if SKIP.contains(&name) {
                return;
            }
            match name {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    output.push_str(&format!("<{name}>"));
                    render_children(node, base, output);
                    output.push_str(&format!("</{name}>"));
                }
                "a" => {
                    let resolved = resolve_href(base, node.attribute("href"));
                    if is_safe_web_url(&resolved) {
                        output.push_str(&format!("<a href=\"{}\">", html_escape(&resolved)));
                        render_children(node, base, output);
                        output.push_str("</a>");
                    } else {
                        // javascript:, data:, mailto: … — text only, never a live link.
                        render_children(node, base, output);
                    }
                }
                "br" => output.push_str("<br>"),
                "img" => {
                    let alt = node.attribute("alt");
                    let alt = if alt.is_empty() { "[image]" } else { alt };
                    output.push_str(&html_escape(alt));
                }
                "p" => {
                    output.push_str("<p>");
                    render_children(node, base, output);
                    output.push_str("</p>");
                }
                "li" => {
                    output.push_str("<li>");
                    render_children(node, base, output);
                    output.push_str("</li>");
                }
                "ul" | "ol" => {
                    output.push_str(&format!("<{name}>"));
                    render_children(node, base, output);
                    output.push_str(&format!("</{name}>"));
                }
                "pre" => {
                    output.push_str("<pre>");
                    render_children(node, base, output);
                    output.push_str("</pre>");
                }
                "blockquote" => {
                    output.push_str("<blockquote>");
                    render_children(node, base, output);
                    output.push_str("</blockquote>");
                }
                "strong" | "b" => {
                    output.push_str("<strong>");
                    render_children(node, base, output);
                    output.push_str("</strong>");
                }
                "em" | "i" => {
                    output.push_str("<em>");
                    render_children(node, base, output);
                    output.push_str("</em>");
                }
                "code" => {
                    output.push_str("<code>");
                    render_children(node, base, output);
                    output.push_str("</code>");
                }
                "hr" => output.push_str("<hr>"),
                // Block containers and table structure pass through as blocks.
                "div" | "section" | "article" | "header" | "footer" | "main" | "nav" | "aside"
                | "body" | "html" | "table" | "thead" | "tbody" | "tr" | "td" | "th" | "form"
                | "figure" | "figcaption" => {
                    output.push_str(&format!("<{name}>"));
                    render_children(node, base, output);
                    output.push_str(&format!("</{name}>"));
                }
                // Inline or unknown elements: keep their text.
                _ => render_children(node, base, output),
            }
        }
    }
}

/// Renders a parsed document as a self-contained reader page.
pub fn reader_html(document: &Document, base_url: &str) -> String {
    let mut body = String::new();
    if let Some(root) = &document.root {
        render_node(root, base_url, &mut body);
    }
    let title = html_escape(&document.title);
    format!(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>
:root{{color-scheme:dark}}*{{box-sizing:border-box}}body{{margin:0;background:#101116;color:#e8eaed;font-family:Georgia,"Segoe UI",serif;line-height:1.7;padding:4vh 6vw 6vh;max-width:760px;margin:0 auto}}
h1,h2,h3,h4,h5,h6{{color:#fff;line-height:1.25;margin:1.2em 0 .5em}}a{{color:#7f8cff;text-decoration:none;word-break:break-all}}a:hover{{text-decoration:underline}}p{{margin:.6em 0}}pre{{background:#1a1d24;padding:1em;border-radius:8px;overflow:auto}}code{{background:#1a1d24;padding:.1em .35em;border-radius:4px}}blockquote{{border-left:3px solid #3a3f4b;margin:.8em 0;padding-left:1em;color:#b7bdca}}li{{margin:.25em 0}}hr{{border:0;border-top:1px solid #2a2e38;margin:1.5em 0}}img{{max-width:100%}}
</style></head><body><main>{body}</main></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitten_engine::parse_html;

    #[test]
    fn renders_headings_links_and_escaped_text() {
        let doc = parse_html(
            "<title>Test</title><h1>Hello</h1><p>a &lt; b &amp; <a href='/next'>link</a></p>",
        );
        let html = reader_html(&doc, "https://example.org/a/");
        assert!(html.contains("<h1>Hello</h1>"));
        assert!(html.contains("a &lt; b &amp; "));
        assert!(html.contains("<a href=\"https://example.org/next\">link</a>"));
    }

    #[test]
    fn drops_scripts_and_javascript_links() {
        let doc = parse_html(
            "<h1>X</h1><script>evil()</script>\
             <a href='javascript:alert(1)'>bad</a><a href='https://ok.example/'>good</a>",
        );
        let html = reader_html(&doc, "https://example.org/");
        assert!(!html.contains("evil()"));
        assert!(!html.contains("javascript:"));
        assert!(html.contains("<a href=\"https://ok.example/\">good</a>"));
        // The javascript link degrades to plain text.
        assert!(html.contains("bad"));
    }

    #[test]
    fn renders_images_as_alt_text() {
        let doc = parse_html("<p><img alt='a cat'> tail</p>");
        let html = reader_html(&doc, "https://example.org/");
        assert!(html.contains("a cat"));
        assert!(!html.contains("<img"));
    }
}
