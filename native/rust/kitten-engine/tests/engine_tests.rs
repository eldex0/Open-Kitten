//! Integration tests for the engine's parser, style, layout and URL policy.

use kitten_engine::{
    compute_style, is_safe_web_url, layout_document, parse_css, parse_html, resolve_url,
    text_content, ComputedStyle, Size,
};

#[test]
fn engine_parses_styles_and_lays_out_documents() {
    let document = parse_html(
        "<title>Kitten test</title><style>.note{color:#123456}</style>\
         <h1>Hello</h1><p class='note featured'>small <a href='/next'>link</a></p>",
    );
    assert!(document.root.is_some());
    assert_eq!(document.title, "Kitten test");
    assert!(text_content(document.root.as_ref().unwrap()).contains("Hello"));

    let entities = parse_html(
        "<title>Tom &amp; Kitten</title><p title='A &quot;quote&quot;'>\
         1 &lt; 2 &#38;&#x20AC; &unknown;</p>",
    );
    assert_eq!(entities.title, "Tom & Kitten");
    assert!(text_content(entities.root.as_ref().unwrap()).contains("1 < 2 &\u{20AC} &unknown;"));
    let paragraph = entities.root.as_ref().unwrap().children.last().unwrap();
    assert_eq!(paragraph.attribute("title"), "A \"quote\"");

    let mut wide_document = String::with_capacity(240_000);
    for _ in 0..60_000 {
        wide_document.push_str("<br>");
    }
    let bounded_nodes = parse_html(&wide_document);
    let mut nodes = vec![bounded_nodes.root.as_ref().unwrap()];
    let mut node_count = 0usize;
    while let Some(node) = nodes.pop() {
        node_count += 1;
        for child in &node.children {
            nodes.push(child);
        }
    }
    assert!(node_count <= 50_000);

    let mut deep_document = String::new();
    for _ in 0..1000 {
        deep_document.push_str("<div>");
    }
    deep_document.push_str("safe");
    for _ in 0..1000 {
        deep_document.push_str("</div>");
    }
    let bounded_depth = parse_html(&deep_document);
    let mut maximum_depth = 0usize;
    let mut pending = vec![(bounded_depth.root.as_ref().unwrap(), 1usize)];
    while let Some((node, depth)) = pending.pop() {
        maximum_depth = maximum_depth.max(depth);
        for child in &node.children {
            pending.push((child, depth + 1));
        }
    }
    assert!(maximum_depth <= 257);

    let rules = parse_css(
        ".note { color: #123456; background-color: #eef2f6; font-size: 18px } \
         h1 { margin: 8px }",
    );
    assert_eq!(rules.len(), 2);
    let note = document.root.as_ref().unwrap().children.last().unwrap();
    let note_style = compute_style(note, &ComputedStyle::default(), &rules);
    assert_eq!(note_style.color, "#123456");
    assert_eq!(note_style.background_color, "#eef2f6");
    assert_eq!(note_style.font_size_px, 18.0);

    let compound_rules = parse_css(
        "p.note.featured { font-weight: 600; text-decoration: underline } \
         p#summary { visibility: hidden } .note { font-weight: normal }",
    );
    let compound_style = compute_style(note, &ComputedStyle::default(), &compound_rules);
    assert!(compound_style.bold);
    assert!(compound_style.underline);

    let summary = parse_html("<p id='summary'>hidden</p>");
    assert!(compute_style(
        summary.root.as_ref().unwrap().children.last().unwrap(),
        &ComputedStyle::default(),
        &compound_rules
    )
    .hidden);

    assert!(is_safe_web_url("https://example.org/path"));
    assert!(!is_safe_web_url("javascript:alert(1)"));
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
    assert!(!is_safe_web_url("https://user@example.org/"));
    assert!(is_safe_web_url("HTTPS://example.org:443/path"));
    assert!(is_safe_web_url("http://[::1]:8080/"));
    assert!(!is_safe_web_url("https://example.org:bad/"));
    assert!(!is_safe_web_url("https://example.org:70000/"));
    assert!(!is_safe_web_url("https://example..org/"));
    assert!(!is_safe_web_url("http://[::1]trailing/"));

    let layout = layout_document(&document, &rules, 480.0, &|text: &str, style: &ComputedStyle| {
        Size {
            width: text.len() as f32 * style.font_size_px * 0.55,
            height: style.font_size_px * 1.25,
        }
    });
    assert!(!layout.fragments.is_empty());
    assert!(layout.content_height > 20.0);
    let mut found_link = false;
    for fragment in &layout.fragments {
        if fragment.href == "/next" {
            found_link = true;
        }
        assert!(fragment.x.is_finite());
        assert!(fragment.y.is_finite());
    }
    assert!(found_link);
}
