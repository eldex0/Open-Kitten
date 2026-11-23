//! Kitten Engine 2.0 safe-view renderer.
//!
//! A pure-Rust port of the C++ `kitten_engine_core` library: HTML parsing,
//! CSS parsing and cascade, text-first layout and URL policy.

pub mod css;
pub mod dom;
pub mod html;
pub mod layout;
pub mod url_policy;

pub use css::{compute_style, parse_css, ComputedStyle, Declarations, Rule};
pub use dom::{Document, Node, NodeType};
pub use html::{parse_html, text_content};
pub use layout::{layout_document, Fragment, LayoutResult, Size};
pub use url_policy::{is_safe_web_url, resolve_url};
