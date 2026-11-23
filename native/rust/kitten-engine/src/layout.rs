//! Text-first layout for the Kitten Safe View renderer.

use crate::css::{compute_style, ComputedStyle, Rule};
use crate::dom::{Document, Node, NodeType};

/// A measured width and height in device-independent pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

/// A positioned run of text ready to be painted.
#[derive(Debug, Clone)]
pub struct Fragment {
    pub text: String,
    pub href: String,
    pub style: ComputedStyle,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The output of layout.
#[derive(Debug, Default)]
pub struct LayoutResult {
    pub fragments: Vec<Fragment>,
    pub content_height: f32,
}

const BLOCKS: &[&str] = &[
    "address", "article", "aside", "blockquote", "body", "div", "footer", "form", "h1", "h2",
    "h3", "header", "hr", "li", "main", "nav", "ol", "p", "pre", "section", "table", "ul",
];
const HIDDEN: &[&str] = &["head", "meta", "script", "style", "title"];

struct Cursor {
    x: f32,
    y: f32,
    line_height: f32,
}

impl Default for Cursor {
    fn default() -> Self {
        Cursor {
            x: 16.0,
            y: 16.0,
            line_height: 20.0,
        }
    }
}

impl Cursor {
    fn new_line(&mut self, left: f32, spacing: f32) {
        self.x = left;
        self.y += self.line_height + spacing;
        self.line_height = 20.0;
    }
}

fn words(source: &str) -> Vec<String> {
    source.split_ascii_whitespace().map(str::to_owned).collect()
}

#[allow(clippy::too_many_arguments)]
fn layout_node(
    node: &Node,
    inherited: &ComputedStyle,
    rules: &[Rule],
    viewport_width: f32,
    measure: &dyn Fn(&str, &ComputedStyle) -> Size,
    inherited_href: &str,
    cursor: &mut Cursor,
    result: &mut LayoutResult,
    left: f32,
) {
    if node.node_type == NodeType::Text {
        for word in words(&node.text) {
            let rendered = if cursor.x > left {
                format!(" {word}")
            } else {
                word.clone()
            };
            let mut size = measure(&rendered, inherited);
            if cursor.x + size.width > viewport_width - 16.0 && cursor.x > left {
                cursor.new_line(left, 0.0);
                size = measure(&word, inherited);
                result.fragments.push(Fragment {
                    text: word.clone(),
                    href: inherited_href.to_owned(),
                    style: inherited.clone(),
                    x: cursor.x,
                    y: cursor.y,
                    width: size.width,
                    height: size.height,
                });
            } else {
                result.fragments.push(Fragment {
                    text: rendered,
                    href: inherited_href.to_owned(),
                    style: inherited.clone(),
                    x: cursor.x,
                    y: cursor.y,
                    width: size.width,
                    height: size.height,
                });
            }
            cursor.x += size.width;
            cursor.line_height = cursor.line_height.max(size.height);
        }
        return;
    }
    if node.node_type == NodeType::Element && HIDDEN.contains(&node.name.as_str()) {
        return;
    }

    let style = if node.node_type == NodeType::Element {
        compute_style(node, inherited, rules)
    } else {
        inherited.clone()
    };
    if style.hidden {
        return;
    }
    let block = node.node_type == NodeType::Document || BLOCKS.contains(&node.name.as_str());
    let child_left = left + style.margin_px + style.padding_px;
    if block && cursor.x > left {
        cursor.new_line(left, style.margin_px);
    }
    if block {
        cursor.x = child_left;
        cursor.y += style.margin_px + style.padding_px;
    }

    let mut href = inherited_href.to_owned();
    if node.name == "a" {
        href = node.attribute("href").to_owned();
    }
    if node.name == "br" {
        cursor.new_line(child_left, 0.0);
    }
    if node.name == "img" {
        let alt = node.attribute("alt");
        let alt = if alt.is_empty() { "[image]" } else { alt };
        let size = measure(alt, &style);
        if cursor.x + size.width > viewport_width - 16.0 {
            cursor.new_line(child_left, 0.0);
        }
        result.fragments.push(Fragment {
            text: alt.to_owned(),
            href: href.clone(),
            style: style.clone(),
            x: cursor.x,
            y: cursor.y,
            width: size.width,
            height: size.height,
        });
        cursor.x += size.width;
        cursor.line_height = cursor.line_height.max(size.height);
    }
    for child in &node.children {
        layout_node(
            child,
            &style,
            rules,
            viewport_width,
            measure,
            &href,
            cursor,
            result,
            child_left,
        );
    }
    if block {
        cursor.new_line(left, style.padding_px + style.margin_px);
    }
}

/// Lays out a document into positioned fragments.
pub fn layout_document(
    document: &Document,
    rules: &[Rule],
    viewport_width: f32,
    measure: &dyn Fn(&str, &ComputedStyle) -> Size,
) -> LayoutResult {
    let mut result = LayoutResult::default();
    let Some(root) = document.root.as_ref() else {
        return result;
    };
    if viewport_width <= 32.0 {
        return result;
    }
    let mut cursor = Cursor::default();
    layout_node(
        root,
        &ComputedStyle::default(),
        rules,
        viewport_width,
        measure,
        "",
        &mut cursor,
        &mut result,
        16.0,
    );
    result.content_height = cursor.y + cursor.line_height + 16.0;
    result
}
