//! Text-first layout for Kitten Engine.
//!
//! Layout walks the DOM, resolves each element's computed style, and produces
//! two things the paint layer consumes: background/border **boxes** and
//! positioned text **fragments**. It is a flow layout (block and inline), not a
//! full CSS layout engine: flexbox, grid and floats are not implemented yet.
//!
//! Two invariants matter for painting:
//!
//! 1. Boxes are emitted in document (pre-)order, so a parent's background is
//!    painted before its children's. Pushing a parent box after its children
//!    would paint the parent over them.
//! 2. A block's margin and padding are applied exactly once, and only advance
//!    the cursor when the current line actually holds content.

use crate::css::{compute_style_with_ancestors, ComputedStyle, LengthContext, Rule};
use crate::dom::{Document, Node, NodeType};
use crate::font;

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

/// A painted box: the background and border of an element.
#[derive(Debug, Clone)]
pub struct BoxFragment {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub background_color: String,
    pub border_color: String,
    pub border_width: f32,
    pub border_radius: f32,
}

impl BoxFragment {
    /// Whether the box would paint anything at all.
    pub fn visible(&self) -> bool {
        let background = self.background_color.trim().to_ascii_lowercase();
        let has_background = !background.is_empty() && background != "transparent";
        has_background || (self.border_width > 0.0 && !self.border_color.trim().is_empty())
    }
}

/// The output of layout.
#[derive(Debug, Default)]
pub struct LayoutResult {
    pub fragments: Vec<Fragment>,
    pub boxes: Vec<BoxFragment>,
    pub content_height: f32,
}

const BLOCKS: &[&str] = &[
    "address", "article", "aside", "blockquote", "body", "div", "footer", "form", "h1", "h2",
    "h3", "h4", "h5", "h6", "header", "hr", "li", "main", "nav", "ol", "p", "pre", "section",
    "table", "ul",
];
const HIDDEN: &[&str] = &["head", "meta", "script", "style", "title"];
/// Line height used when nothing on the line is taller.
const DEFAULT_LINE_HEIGHT: f32 = 20.0;

struct Cursor {
    x: f32,
    y: f32,
    line_height: f32,
    /// True when the current line holds content, so ending it must advance.
    line_used: bool,
}

impl Default for Cursor {
    fn default() -> Self {
        Cursor {
            x: 16.0,
            y: 16.0,
            line_height: DEFAULT_LINE_HEIGHT,
            line_used: false,
        }
    }
}

impl Cursor {
    /// Ends the current line and starts a new one after `spacing`.
    ///
    /// The vertical advance happens only when the line holds content: an empty
    /// line would otherwise add a blank row before every block, and a block's
    /// own margin is passed as `spacing`, so it is applied once.
    fn new_line(&mut self, left: f32, spacing: f32) {
        self.x = left;
        if self.line_used {
            self.y += self.line_height;
            self.line_used = false;
        }
        self.y += spacing;
        self.line_height = DEFAULT_LINE_HEIGHT;
    }

    /// Marks the current line as holding content.
    fn used(&mut self) {
        self.line_used = true;
    }
}

fn words(source: &str) -> Vec<String> {
    source.split_ascii_whitespace().map(str::to_owned).collect()
}

#[allow(clippy::too_many_arguments)]
fn layout_node<'a>(
    node: &'a Node,
    inherited: &ComputedStyle,
    rules: &[Rule],
    context: LengthContext,
    measure: &dyn Fn(&str, &ComputedStyle) -> Size,
    inherited_href: &str,
    cursor: &mut Cursor,
    result: &mut LayoutResult,
    left: f32,
    right: f32,
    ancestors: &mut Vec<&'a Node>,
) {
    if node.node_type == NodeType::Text {
        for word in words(&node.text) {
            let rendered = if cursor.x > left {
                format!(" {word}")
            } else {
                word.clone()
            };
            let mut size = measure(&rendered, inherited);
            if cursor.x + size.width > right && cursor.x > left {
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
            cursor.used();
            cursor.x += size.width;
            cursor.line_height = cursor.line_height.max(size.height);
        }
        return;
    }
    if node.node_type == NodeType::Element && HIDDEN.contains(&node.name.as_str()) {
        return;
    }

    let style = if node.node_type == NodeType::Element {
        compute_style_with_ancestors(node, inherited, rules, ancestors, &context)
    } else {
        inherited.clone()
    };
    use crate::css::Display;
    if style.hidden || style.display == Some(Display::None) {
        return;
    }
    let block = node.node_type == NodeType::Document
        || match style.display {
            Some(Display::Block) => true,
            Some(Display::Inline | Display::None) => false,
            None => BLOCKS.contains(&node.name.as_str()),
        };
    // Children are inset by the parent's margin and padding on both sides, so
    // text never lands on a card's border.
    let child_left = left + style.margin_px + style.padding_px;
    let child_right = right - style.margin_px - style.padding_px;

    // Blocks reserve their background box *before* laying out children so the
    // paint order stays parent-first; the height is filled in afterwards.
    let mut box_index: Option<usize> = None;
    if block {
        cursor.new_line(left, style.margin_px + style.padding_px);
        cursor.x = child_left;
        let box_top = cursor.y;
        let candidate = BoxFragment {
            x: left,
            y: box_top - style.padding_px,
            width: (right - left).max(0.0),
            height: 0.0,
            background_color: style.background_color.clone(),
            border_color: style.border_color.clone(),
            border_width: style.border_width,
            border_radius: style.border_radius,
        };
        if candidate.visible() {
            result.boxes.push(candidate);
            box_index = Some(result.boxes.len() - 1);
        }
    }
    // Inline elements (chips, tags, buttons) paint their own background and
    // border over the run of text they produce.
    let inline_box = !block && node.node_type == NodeType::Element;
    let inline_start = (cursor.x, cursor.y, cursor.line_height);

    let mut href = inherited_href.to_owned();
    if node.name == "a" {
        href = node.attribute("href").to_owned();
    }
    if node.name == "br" {
        cursor.new_line(child_left, 0.0);
    }
    if node.name == "hr" {
        cursor.new_line(child_left, style.margin_px);
        let height = style.border_width.max(1.0);
        result.boxes.push(BoxFragment {
            x: child_left,
            y: cursor.y,
            width: (child_right - child_left).max(0.0),
            height,
            background_color: if style.border_color.trim().is_empty() {
                "#c0c4cc".to_owned()
            } else {
                style.border_color.clone()
            },
            border_color: String::new(),
            border_width: 0.0,
            border_radius: 0.0,
        });
        cursor.y += height;
        cursor.used();
    }
    if node.name == "img" {
        // There is no image decoder yet: an image with declared dimensions
        // becomes a reserved placeholder box, and one without falls back to its
        // alternative text.
        let declared_width = node.attribute("width").trim().parse::<f32>().ok();
        let declared_height = node.attribute("height").trim().parse::<f32>().ok();
        let sized = match (declared_width, declared_height) {
            (Some(width), Some(height)) if width > 0.0 && height > 0.0 => Some((width, height)),
            _ => None,
        };
        if let Some((width, height)) = sized {
            let width = width.min((child_right - child_left).max(1.0));
            if cursor.x + width > child_right && cursor.x > child_left {
                cursor.new_line(child_left, 0.0);
            }
            result.boxes.push(BoxFragment {
                x: cursor.x,
                y: cursor.y,
                width,
                height,
                background_color: "#e9ecf3".to_owned(),
                border_color: "#9aa3b8".to_owned(),
                border_width: 1.0,
                border_radius: style.border_radius,
            });
            cursor.used();
            cursor.x += width;
            cursor.line_height = cursor.line_height.max(height);
        } else {
            let alt = node.attribute("alt");
            let alt = if alt.is_empty() { "[image]" } else { alt };
            let size = measure(alt, &style);
            if cursor.x + size.width > child_right && cursor.x > child_left {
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
            cursor.used();
            cursor.x += size.width;
            cursor.line_height = cursor.line_height.max(size.height);
        }
    }

    ancestors.push(node);
    for child in &node.children {
        layout_node(
            child,
            &style,
            rules,
            context,
            measure,
            &href,
            cursor,
            result,
            child_left,
            child_right,
            ancestors,
        );
    }
    ancestors.pop();

    if inline_box {
        let width = (cursor.x - inline_start.0).max(0.0);
        // The box must stay inside the line box: overlapping the next line
        // would paint a chip's border across the following row's text.
        let candidate = BoxFragment {
            x: inline_start.0 - 2.0,
            y: inline_start.1,
            width: width + 4.0,
            height: inline_start.2.max(cursor.line_height),
            background_color: style.background_color.clone(),
            border_color: style.border_color.clone(),
            border_width: style.border_width,
            border_radius: style.border_radius,
        };
        if candidate.visible() && candidate.width >= 1.0 {
            result.boxes.push(candidate);
            cursor.used();
        }
    }

    if block {
        let content_bottom = if cursor.line_used {
            cursor.y + cursor.line_height
        } else {
            cursor.y
        };
        cursor.new_line(left, style.padding_px + style.margin_px);
        if let Some(index) = box_index {
            let top = result.boxes[index].y;
            result.boxes[index].height =
                (content_bottom + style.padding_px - top).max(1.0);
        }
    }
}

/// Lays out a document into positioned fragments and boxes, using `measure` for
/// text metrics.
pub fn layout_document(
    document: &Document,
    rules: &[Rule],
    viewport_width: f32,
    measure: &dyn Fn(&str, &ComputedStyle) -> Size,
) -> LayoutResult {
    layout_document_in(
        document,
        rules,
        viewport_width,
        viewport_width * 0.75,
        measure,
    )
}

/// Lays out a document against an explicit viewport, so `vh`/`vw` resolve
/// against the window the page will be shown in.
pub fn layout_document_in(
    document: &Document,
    rules: &[Rule],
    viewport_width: f32,
    viewport_height: f32,
    measure: &dyn Fn(&str, &ComputedStyle) -> Size,
) -> LayoutResult {
    let mut result = LayoutResult::default();
    let Some(root) = document.root.as_ref() else {
        return result;
    };
    if viewport_width <= 32.0 {
        return result;
    }
    let context = LengthContext {
        viewport_width,
        viewport_height,
        root_font_size: 16.0,
        font_size: 16.0,
    };
    let mut cursor = Cursor::default();
    let mut ancestors: Vec<&Node> = Vec::new();
    layout_node(
        root,
        &ComputedStyle::default(),
        rules,
        context,
        measure,
        "",
        &mut cursor,
        &mut result,
        16.0,
        viewport_width - 16.0,
        &mut ancestors,
    );
    result.content_height = cursor.y + cursor.line_height + 16.0;
    result
}

/// Lays out a document with the built-in bitmap font metrics, which is what the
/// paint layer uses.
pub fn layout_with_font(document: &Document, rules: &[Rule], viewport_width: f32) -> LayoutResult {
    layout_with_font_in(document, rules, viewport_width, viewport_width * 0.75)
}

/// Lays out a document with the bitmap font metrics against an explicit
/// viewport size.
pub fn layout_with_font_in(
    document: &Document,
    rules: &[Rule],
    viewport_width: f32,
    viewport_height: f32,
) -> LayoutResult {
    layout_document_in(
        document,
        rules,
        viewport_width,
        viewport_height,
        &|text: &str, style: &ComputedStyle| Size {
            width: font::text_width(text, style),
            height: font::line_height(style.font_size_px),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse_html;

    fn measure(text: &str, style: &ComputedStyle) -> Size {
        Size {
            width: text.chars().count() as f32 * style.font_size_px * 0.55,
            height: font::line_height(style.font_size_px),
        }
    }

    #[test]
    fn display_rules_override_tag_defaults_and_hide_descendants() {
        let document = parse_html(
            concat!(
                "<body><span style='display:block'>First</span>",
                "<span>Second</span><div style='display:inline'>Third</div>",
                "<div style='display:none'><p>Hidden</p></div></body>",
            ),
        );
        let layout = layout_document(&document, &[], 400.0, &measure);
        assert_eq!(layout.fragments.len(), 3);
        assert!(layout.fragments[0].y < layout.fragments[1].y);
        assert_eq!(layout.fragments[1].y, layout.fragments[2].y);
    }

    #[test]
    fn blocks_produce_boxes_and_text_produces_fragments() {
        let document = parse_html(
            "<style>.card{background:#eef2f6;border:1px solid #c0c8d4;padding:6px}</style>\
             <body><p class='card'>Kitten</p></body>",
        );
        let rules =
            crate::css::parse_css(&crate::html::collect_style_text(document.root.as_ref()));
        let layout = layout_document(&document, &rules, 400.0, &measure);
        assert!(!layout.fragments.is_empty());
        assert!(layout.boxes.iter().any(|b| b.visible()));
        let card = layout
            .boxes
            .iter()
            .find(|b| b.background_color.contains("eef2f6"))
            .expect("the card background is painted");
        assert!(card.width > 100.0);
        assert!(card.height > 0.0);
        assert!(card.border_width > 0.0);
    }

    #[test]
    fn descendant_selectors_style_nested_elements() {
        let document = parse_html(
            "<style>.card h1{font-size:30px}</style>\
             <body><div class='card'><h1>Big</h1></div></body>",
        );
        let rules =
            crate::css::parse_css(&crate::html::collect_style_text(document.root.as_ref()));
        let layout = layout_with_font(&document, &rules, 600.0);
        let heading = layout
            .fragments
            .iter()
            .find(|f| f.text.contains("Big"))
            .expect("the heading is laid out");
        assert_eq!(heading.style.font_size_px, 30.0);
    }

    #[test]
    fn a_parent_box_is_emitted_before_its_child_boxes() {
        let document = parse_html(
            "<style>.outer{background:#111111}.inner{background:#222222}</style>\
             <body><div class='outer'><div class='inner'><p>text</p></div></div></body>",
        );
        let rules =
            crate::css::parse_css(&crate::html::collect_style_text(document.root.as_ref()));
        let layout = layout_with_font(&document, &rules, 400.0);
        let outer = layout
            .boxes
            .iter()
            .position(|b| b.background_color.contains("111111"))
            .expect("the outer box exists");
        let inner = layout
            .boxes
            .iter()
            .position(|b| b.background_color.contains("222222"))
            .expect("the inner box exists");
        assert!(
            outer < inner,
            "paint order must be parent-first, got outer={outer} inner={inner}"
        );
    }

    #[test]
    fn text_stays_inside_block_padding() {
        let document = parse_html(
            "<style>.card{padding:20px}</style>\
             <body><div class='card'>aaaa bbbb cccc dddd eeee ffff gggg hhhh</div></body>",
        );
        let rules =
            crate::css::parse_css(&crate::html::collect_style_text(document.root.as_ref()));
        let layout = layout_with_font(&document, &rules, 200.0);
        let limit = 200.0 - 16.0 - 20.0;
        for fragment in &layout.fragments {
            assert!(
                fragment.x + fragment.width <= limit + 1.0,
                "fragment {:?} ends at {} which overflows the padding edge {limit}",
                fragment.text,
                fragment.x + fragment.width
            );
        }
    }

    #[test]
    fn block_margin_is_applied_once() {
        let document = parse_html(
            "<style>.a{margin:20px}</style><body><div class='a'>hi</div></body>",
        );
        let rules =
            crate::css::parse_css(&crate::html::collect_style_text(document.root.as_ref()));
        let layout = layout_with_font(&document, &rules, 400.0);
        let text = layout
            .fragments
            .iter()
            .find(|f| f.text.contains("hi"))
            .expect("the text is laid out");
        // 16px page inset + one 20px margin, not two.
        assert!(
            (35.0..37.0).contains(&text.y),
            "expected y around 36, got {}",
            text.y
        );
        assert!(
            (35.0..37.0).contains(&text.x),
            "expected x around 36, got {}",
            text.x
        );
    }
}
