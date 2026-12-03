//! DOM model for the Kitten Safe View renderer.

use std::collections::HashMap;

/// The kind of a DOM node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeType {
    Document,
    Element,
    Text,
}

impl Default for NodeType {
    fn default() -> Self {
        NodeType::Element
    }
}

/// A DOM node. Children are owned directly (the C++ `parent` back-pointer is
/// never read, so it is intentionally dropped).
#[derive(Debug, Clone, Default)]
pub struct Node {
    pub node_type: NodeType,
    pub name: String,
    pub text: String,
    pub attributes: HashMap<String, String>,
    pub children: Vec<Node>,
}

impl Node {
    /// Returns the value of `key`, or an empty string when absent.
    pub fn attribute(&self, key: &str) -> &str {
        self.attributes.get(key).map(String::as_str).unwrap_or("")
    }
}

/// A parsed document: an optional root node plus the extracted title.
#[derive(Debug, Clone, Default)]
pub struct Document {
    pub root: Option<Node>,
    pub title: String,
}
