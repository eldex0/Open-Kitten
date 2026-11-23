//! CSS parsing and style computation for the Kitten Safe View renderer.

use crate::dom::{Node, NodeType};

/// Parsed CSS declarations relevant to the safe-view renderer.
#[derive(Debug, Clone, Default)]
pub struct Declarations {
    pub color: Option<String>,
    pub background_color: Option<String>,
    pub font_size_px: Option<f32>,
    pub margin_px: Option<f32>,
    pub padding_px: Option<f32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub hidden: Option<bool>,
}

/// A single parsed CSS rule (simple selectors only).
#[derive(Debug, Clone)]
pub struct Rule {
    pub selector: String,
    pub declarations: Declarations,
    pub specificity: i32,
    pub source_order: usize,
}

/// The resolved style of a node.
#[derive(Debug, Clone)]
pub struct ComputedStyle {
    pub color: String,
    pub background_color: String,
    pub font_size_px: f32,
    pub margin_px: f32,
    pub padding_px: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub hidden: bool,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        ComputedStyle {
            color: "#202124".to_owned(),
            background_color: "transparent".to_owned(),
            font_size_px: 16.0,
            margin_px: 0.0,
            padding_px: 0.0,
            bold: false,
            italic: false,
            underline: false,
            hidden: false,
        }
    }
}

fn trim(value: &str) -> String {
    value.trim().to_owned()
}

fn lower(value: &str) -> String {
    value.to_ascii_lowercase()
}

fn pixels(value: &str) -> Option<f32> {
    let mut value = lower(&trim(value));
    if value.ends_with("px") {
        value.truncate(value.len() - 2);
    }
    let parsed: f32 = value.parse().ok()?;
    Some(parsed.clamp(0.0, 256.0))
}

fn assign(declarations: &mut Declarations, name: &str, value: &str) {
    let name = lower(&trim(name));
    let value = trim(value);
    match name.as_str() {
        "color" => declarations.color = Some(value),
        "background" | "background-color" => declarations.background_color = Some(value),
        "font-size" => declarations.font_size_px = pixels(&value),
        "margin" => declarations.margin_px = pixels(&value),
        "padding" => declarations.padding_px = pixels(&value),
        "font-weight" => {
            let normalized = lower(&value);
            if normalized == "bold" || normalized == "bolder" {
                declarations.bold = Some(true);
            } else if normalized == "normal" || normalized == "lighter" {
                declarations.bold = Some(false);
            } else if let Ok(weight) = normalized.parse::<i32>() {
                declarations.bold = Some(weight >= 600);
            }
        }
        "font-style" => declarations.italic = Some(lower(&value) == "italic"),
        "text-decoration" => {
            let normalized = lower(&value);
            if normalized == "none" {
                declarations.underline = Some(false);
            } else if normalized.contains("underline") {
                declarations.underline = Some(true);
            }
        }
        "display" => declarations.hidden = Some(lower(&value) == "none"),
        "visibility" => declarations.hidden = Some(lower(&value) == "hidden"),
        _ => {}
    }
}

fn parse_declarations(source: &str) -> Declarations {
    let mut result = Declarations::default();
    for declaration in source.split(';') {
        if let Some(colon) = declaration.find(':') {
            assign(&mut result, &declaration[..colon], &declaration[colon + 1..]);
        }
    }
    result
}

fn matches(node: &Node, selector: &str) -> bool {
    if node.node_type != NodeType::Element || selector.is_empty() {
        return false;
    }
    let bytes = selector.as_bytes();
    let mut tag = String::new();
    let mut id = String::new();
    let mut required_classes: Vec<String> = Vec::new();
    let mut position = 0usize;
    while position < bytes.len() && bytes[position] != b'.' && bytes[position] != b'#' {
        tag.push(bytes[position] as char);
        position += 1;
    }
    while position < bytes.len() {
        let marker = bytes[position];
        position += 1;
        let start = position;
        while position < bytes.len() && bytes[position] != b'.' && bytes[position] != b'#' {
            position += 1;
        }
        if start == position {
            return false;
        }
        if marker == b'#' {
            id = selector[start..position].to_owned();
        } else {
            required_classes.push(selector[start..position].to_owned());
        }
    }
    if !tag.is_empty() && tag != "*" && node.name != tag {
        return false;
    }
    if !id.is_empty() && lower(node.attribute("id")) != id {
        return false;
    }
    if required_classes.is_empty() {
        return true;
    }
    let actual_classes: Vec<String> = node
        .attribute("class")
        .split_whitespace()
        .map(lower)
        .collect();
    required_classes
        .iter()
        .all(|required| actual_classes.iter().any(|actual| actual == required))
}

fn specificity(selector: &str) -> i32 {
    let ids = selector.bytes().filter(|&b| b == b'#').count() as i32;
    let classes = selector.bytes().filter(|&b| b == b'.').count() as i32;
    let element = if !selector.is_empty()
        && !selector.starts_with('#')
        && !selector.starts_with('.')
        && !selector.starts_with('*')
    {
        1
    } else {
        0
    };
    ids * 100 + classes * 10 + element
}

fn apply(style: &mut ComputedStyle, values: &Declarations) {
    if let Some(value) = &values.color {
        style.color = value.clone();
    }
    if let Some(value) = &values.background_color {
        style.background_color = value.clone();
    }
    if let Some(value) = values.font_size_px {
        style.font_size_px = value;
    }
    if let Some(value) = values.margin_px {
        style.margin_px = value;
    }
    if let Some(value) = values.padding_px {
        style.padding_px = value;
    }
    if let Some(value) = values.bold {
        style.bold = value;
    }
    if let Some(value) = values.italic {
        style.italic = value;
    }
    if let Some(value) = values.underline {
        style.underline = value;
    }
    if let Some(value) = values.hidden {
        style.hidden = value;
    }
}

/// Parses a stylesheet into a list of simple rules.
pub fn parse_css(source: &str) -> Vec<Rule> {
    let mut cleaned = source.to_owned();
    loop {
        let Some(start) = cleaned.find("/*") else { break; };
        match cleaned[start + 2..].find("*/") {
            Some(end) => cleaned.replace_range(start..start + 2 + end + 2, ""),
            None => {
                cleaned.truncate(start);
                break;
            }
        }
    }
    let source = cleaned;
    let mut rules = Vec::new();
    let mut position = 0usize;
    let mut order = 0usize;
    while position < source.len() {
        let opening = source[position..].find('{').map(|offset| position + offset);
        let Some(opening) = opening else { break; };
        let closing = source[opening + 1..]
            .find('}')
            .map(|offset| opening + 1 + offset);
        let Some(closing) = closing else { break; };
        let selectors = &source[position..opening];
        let declarations = parse_declarations(&source[opening + 1..closing]);
        for selector in selectors.split(',') {
            let selector = lower(&trim(selector));
            let simple = !selector.is_empty()
                && !selector.chars().any(|c| matches!(c, ' ' | '>' | '+' | '~' | ':' | '['));
            if simple {
                rules.push(Rule {
                    specificity: specificity(&selector),
                    selector: selector.clone(),
                    declarations: declarations.clone(),
                    source_order: order,
                });
                order += 1;
            }
        }
        position = closing + 1;
    }
    rules
}

/// Computes the style of `node`, cascading default tag styles, matching rules
/// and the inline `style` attribute.
pub fn compute_style(node: &Node, inherited: &ComputedStyle, rules: &[Rule]) -> ComputedStyle {
    let mut style = inherited.clone();
    style.margin_px = 0.0;
    style.padding_px = 0.0;
    match node.name.as_str() {
        "h1" => {
            style.font_size_px = 32.0;
            style.bold = true;
            style.margin_px = 12.0;
        }
        "h2" => {
            style.font_size_px = 26.0;
            style.bold = true;
            style.margin_px = 10.0;
        }
        "h3" => {
            style.font_size_px = 22.0;
            style.bold = true;
            style.margin_px = 8.0;
        }
        "b" | "strong" => style.bold = true,
        "i" | "em" => style.italic = true,
        "a" => {
            style.color = "#2457c5".to_owned();
            style.underline = true;
        }
        _ => {}
    }
    let mut matching: Vec<&Rule> = rules
        .iter()
        .filter(|rule| matches(node, &rule.selector))
        .collect();
    matching.sort_by_key(|rule| (rule.specificity, rule.source_order));
    for rule in matching {
        apply(&mut style, &rule.declarations);
    }
    apply(&mut style, &parse_declarations(node.attribute("style")));
    style
}
