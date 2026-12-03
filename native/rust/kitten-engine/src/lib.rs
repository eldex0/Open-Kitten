//! Kitten Engine 2.0.
//!
//! A self-contained, dependency-free Rust engine: HTML parsing, CSS parsing and
//! cascade, flow layout, and a software paint layer that produces pixels.
//!
//! `render_document` is the end-to-end entry point: HTML in, `Canvas` out. The
//! browser uses it to draw its own `kitten://` pages with this engine instead of
//! a system web view.

pub mod css;
pub mod dom;
pub mod font;
pub mod html;
pub mod layout;
pub mod paint;
pub mod url_policy;

pub use css::{
    compute_style, compute_style_with_ancestors, parse_css, ComputedStyle, Declarations, Length,
    LengthContext, Rule,
};
pub use dom::{Document, Node, NodeType};
pub use font::{line_height, text_width};
pub use html::{collect_style_text, parse_html, text_content};
pub use layout::{
    layout_document, layout_document_in, layout_with_font, layout_with_font_in, BoxFragment,
    Fragment, LayoutResult, Size,
};
pub use paint::{paint_layout, render_document, render_document_with_viewport, Canvas, Color};
pub use url_policy::{is_safe_web_url, resolve_url};
