//! CSS parsing and style computation for Kitten Engine.
//!
//! Lengths are kept unresolved in `Declarations` and resolved against a
//! `LengthContext` when the style is computed, so `em`, `rem`, `%`, `vh` and
//! `vw` work instead of being silently dropped.

use crate::dom::{Node, NodeType};

/// A CSS length before it is resolved against the viewport and font size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    /// Absolute pixels.
    Px(f32),
    /// Relative to the element's own font size.
    Em(f32),
    /// Relative to the root font size.
    Rem(f32),
    /// Relative to the containing block width.
    Percent(f32),
    /// Relative to the viewport height.
    Vh(f32),
    /// Relative to the viewport width.
    Vw(f32),
}

impl Length {
    /// Parses a single CSS length such as `12px`, `1.5em`, `100%` or `11vh`.
    /// Unitless zero is accepted as `0px`; unknown units yield `None`.
    pub fn parse(value: &str) -> Option<Length> {
        let first = value.trim().split_ascii_whitespace().next()?.to_owned();
        let lower = first.to_ascii_lowercase();
        let split = lower
            .find(|c: char| c.is_ascii_alphabetic() || c == '%')
            .unwrap_or(lower.len());
        let (number, unit) = lower.split_at(split);
        let number: f32 = number.parse().ok()?;
        Some(match unit {
            "" | "px" => Length::Px(number),
            "em" => Length::Em(number),
            "rem" => Length::Rem(number),
            "%" => Length::Percent(number),
            "vh" => Length::Vh(number),
            "vw" => Length::Vw(number),
            _ => return None,
        })
    }

    /// Resolves the length to pixels, clamped to a sane range so a hostile
    /// stylesheet cannot ask for a four-kilometre margin.
    pub fn resolve(self, context: &LengthContext) -> f32 {
        let pixels = match self {
            Length::Px(value) => value,
            Length::Em(value) => value * context.font_size,
            Length::Rem(value) => value * context.root_font_size,
            Length::Percent(value) => value * context.viewport_width / 100.0,
            Length::Vh(value) => value * context.viewport_height / 100.0,
            Length::Vw(value) => value * context.viewport_width / 100.0,
        };
        pixels.clamp(0.0, 4096.0)
    }
}

/// The dimensions a relative length resolves against.
#[derive(Debug, Clone, Copy)]
pub struct LengthContext {
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub root_font_size: f32,
    /// Font size of the element the value belongs to (`em`).
    pub font_size: f32,
}

impl Default for LengthContext {
    fn default() -> Self {
        LengthContext {
            viewport_width: 800.0,
            viewport_height: 600.0,
            root_font_size: 16.0,
            font_size: 16.0,
        }
    }
}

/// Display modes supported by the software layout engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Block,
    Inline,
    None,
}

/// Parsed CSS declarations relevant to the engine.
#[derive(Debug, Clone, Default)]
pub struct Declarations {
    pub color: Option<String>,
    pub background_color: Option<String>,
    pub font_size: Option<Length>,
    pub margin: Option<Length>,
    pub padding: Option<Length>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub hidden: Option<bool>,
    pub display: Option<Display>,
    pub border_color: Option<String>,
    pub border_width: Option<Length>,
    pub border_radius: Option<Length>,
}

/// A single parsed CSS rule (simple and descendant selectors).
#[derive(Debug, Clone)]
pub struct Rule {
    pub selector: String,
    pub declarations: Declarations,
    pub specificity: i32,
    pub source_order: usize,
}

/// The resolved style of a node. All lengths are in pixels.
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
    pub display: Option<Display>,
    pub border_color: String,
    pub border_width: f32,
    pub border_radius: f32,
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
            display: None,
            border_color: "transparent".to_owned(),
            border_width: 0.0,
            border_radius: 0.0,
        }
    }
}

fn trim(value: &str) -> String {
    value.trim().to_owned()
}

fn lower(value: &str) -> String {
    value.to_ascii_lowercase()
}

fn assign(declarations: &mut Declarations, name: &str, value: &str) {
    let name = lower(&trim(name));
    let value = trim(value);
    match name.as_str() {
        "color" => declarations.color = Some(value),
        "background" | "background-color" => declarations.background_color = Some(value),
        "font-size" => declarations.font_size = Length::parse(&value).filter(|n| n.pixels() > 0.0),
        "margin" => declarations.margin = Length::parse(&value),
        "padding" => declarations.padding = Length::parse(&value),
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
        "display" => {
            if let Some(display) = match lower(&value).as_str() {
                "block" => Some(Display::Block),
                "inline" => Some(Display::Inline),
                "none" => Some(Display::None),
                _ => None,
            } {
                declarations.display = Some(display);
            }
        }
        "visibility" => declarations.hidden = Some(lower(&value) == "hidden"),
        "border-radius" => {
            if let Some(radius) = Length::parse(&value) {
                if !matches!(radius, Length::Percent(_)) {
                    declarations.border_radius = Some(radius);
                }
            }
        }
        "border" | "border-color" | "border-width" => {
            let mut width: Option<Length> = None;
            let mut color: Option<String> = None;
            for token in value.split_ascii_whitespace() {
                let normalized = lower(token);
                if normalized == "none" {
                    width = Some(Length::Px(0.0));
                    continue;
                }
                if matches!(
                    normalized.as_str(),
                    "solid" | "dashed" | "dotted" | "double" | "hidden"
                ) {
                    continue;
                }
                match Length::parse(token) {
                    Some(px) => width = Some(px),
                    None => color = Some(token.to_owned()),
                }
            }
            match name.as_str() {
                "border-color" => declarations.border_color = color,
                "border-width" => declarations.border_width = width,
                _ => {
                    declarations.border_color = color;
                    declarations.border_width = width.or(Some(Length::Px(1.0)));
                }
            }
        }
        _ => {}
    }
}

impl Length {
    /// The numeric part, used only to reject non-positive font sizes.
    fn pixels(self) -> f32 {
        match self {
            Length::Px(value)
            | Length::Em(value)
            | Length::Rem(value)
            | Length::Percent(value)
            | Length::Vh(value)
            | Length::Vw(value) => value,
        }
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

/// Matches a selector that may contain descendant combinators against `node`
/// and its ancestor chain (nearest ancestor last).
fn matches_with_ancestors(node: &Node, selector: &str, ancestors: &[&Node]) -> bool {
    let parts: Vec<&str> = selector.split_ascii_whitespace().collect();
    let Some((subject, rest)) = parts.split_last() else {
        return false;
    };
    if !matches_simple(node, subject) {
        return false;
    }
    let mut remaining = rest;
    for ancestor in ancestors.iter().rev() {
        if remaining.is_empty() {
            break;
        }
        let target = remaining[remaining.len() - 1];
        if matches_simple(ancestor, target) {
            remaining = &remaining[..remaining.len() - 1];
        }
    }
    remaining.is_empty()
}

fn matches_simple(node: &Node, selector: &str) -> bool {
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
    let element = selector
        .split_ascii_whitespace()
        .filter(|part| {
            !part.is_empty()
                && !part.starts_with('#')
                && !part.starts_with('.')
                && !part.starts_with('*')
        })
        .count() as i32;
    ids * 100 + classes * 10 + element
}

fn apply(style: &mut ComputedStyle, values: &Declarations, context: &LengthContext) {
    if let Some(value) = &values.color {
        style.color = value.clone();
    }
    if let Some(value) = &values.background_color {
        style.background_color = value.clone();
    }
    if let Some(value) = values.font_size {
        style.font_size_px = value.resolve(context).clamp(4.0, 256.0);
    }
    if let Some(value) = values.margin {
        style.margin_px = value.resolve(context);
    }
    if let Some(value) = values.padding {
        style.padding_px = value.resolve(context);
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
    if let Some(value) = values.display {
        style.display = Some(value);
    }
    if let Some(value) = &values.border_color {
        style.border_color = value.clone();
    }
    if let Some(value) = values.border_width {
        style.border_width = value.resolve(context).min(32.0);
    }
    if let Some(value) = values.border_radius {
        style.border_radius = value.resolve(context).max(0.0);
    }
}

/// Parses a stylesheet into rules. At-rules (`@media`, `@supports`, …) are
/// skipped as a whole so their inner rules never leak into the base cascade.
pub fn parse_css(source: &str) -> Vec<Rule> {
    let mut cleaned = source.to_owned();
    loop {
        let Some(start) = cleaned.find("/*") else { break };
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
        let Some(opening) = opening else { break };
        let selector_text = &source[position..opening];
        if selector_text.trim_start().starts_with('@') {
            // A statement at-rule (`@import url(...);`) ends at its semicolon and
            // must not swallow the rule that follows it.
            if let Some(semicolon) = selector_text.find(';') {
                position += semicolon + 1;
                continue;
            }
            let bytes = source.as_bytes();
            let mut depth = 0i32;
            let mut index = opening;
            while index < bytes.len() {
                match bytes[index] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            index += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                index += 1;
            }
            position = index;
            continue;
        }
        let closing = source[opening + 1..]
            .find('}')
            .map(|offset| opening + 1 + offset);
        let Some(closing) = closing else { break };
        let declarations = parse_declarations(&source[opening + 1..closing]);
        for selector in selector_text.split(',') {
            let selector = lower(&trim(selector));
            // Descendant selectors (`.card h2`) are kept; child, sibling,
            // pseudo-class and attribute selectors are still unsupported.
            let simple = !selector.is_empty()
                && !selector.chars().any(|c| matches!(c, '>' | '+' | '~' | ':' | '['));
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
    compute_style_with_ancestors(node, inherited, rules, &[], &LengthContext::default())
}

/// Computes the style of `node` together with its ancestor chain and the
/// viewport, so descendant selectors and relative lengths both resolve.
pub fn compute_style_with_ancestors(
    node: &Node,
    inherited: &ComputedStyle,
    rules: &[Rule],
    ancestors: &[&Node],
    context: &LengthContext,
) -> ComputedStyle {
    let mut context = *context;
    context.font_size = inherited.font_size_px;
    let mut style = inherited.clone();
    style.margin_px = 0.0;
    style.padding_px = 0.0;
    style.display = None;
    style.border_radius = 0.0;
    match node.name.as_str() {
        "p" | "ul" | "ol" | "blockquote" | "section" | "form" | "table" | "pre" => {
            style.margin_px = 10.0;
        }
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
        .filter(|rule| matches_with_ancestors(node, &rule.selector, ancestors))
        .collect();
    matching.sort_by_key(|rule| (rule.specificity, rule.source_order));
    for rule in matching {
        apply(&mut style, &rule.declarations, &context);
    }
    apply(
        &mut style,
        &parse_declarations(node.attribute("style")),
        &context,
    );
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style_of(html_rules: &str, node: &Node) -> ComputedStyle {
        let rules = parse_css(html_rules);
        compute_style(node, &ComputedStyle::default(), &rules)
    }

    #[test]
    fn relative_units_resolve_against_the_context() {
        assert_eq!(Length::parse("12px"), Some(Length::Px(12.0)));
        assert_eq!(Length::parse("1.5em"), Some(Length::Em(1.5)));
        assert_eq!(Length::parse("2rem"), Some(Length::Rem(2.0)));
        assert_eq!(Length::parse("100%"), Some(Length::Percent(100.0)));
        assert_eq!(Length::parse("11vh"), Some(Length::Vh(11.0)));
        assert_eq!(Length::parse("6vw"), Some(Length::Vw(6.0)));
        assert_eq!(Length::parse("auto"), None);
        assert_eq!(Length::parse("solid"), None);

        let context = LengthContext {
            viewport_width: 900.0,
            viewport_height: 1000.0,
            root_font_size: 16.0,
            font_size: 20.0,
        };
        assert_eq!(Length::Vh(11.0).resolve(&context), 110.0);
        assert_eq!(Length::Vw(10.0).resolve(&context), 90.0);
        assert_eq!(Length::Em(1.5).resolve(&context), 30.0);
        assert_eq!(Length::Rem(2.0).resolve(&context), 32.0);
        assert_eq!(Length::Percent(50.0).resolve(&context), 450.0);
    }

    #[test]
    fn a_viewport_unit_padding_is_applied_instead_of_dropped() {
        let document = crate::html::parse_html("<div class='page'>x</div>");
        let node = &document.root.as_ref().unwrap().children[0];
        let style = style_of(".page{padding:11vh}", node);
        assert_eq!(style.padding_px, 66.0, "11vh of the default 600px viewport");
    }
}
