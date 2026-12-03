//! Lenient HTML parser for the Kitten Safe View renderer.

use std::collections::{HashMap, HashSet};

use crate::dom::{Document, Node, NodeType};

const MAXIMUM_NODES: usize = 50_000;
const MAXIMUM_TREE_DEPTH: usize = 256;

fn is_ascii_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn lower(value: &str) -> String {
    value.to_ascii_lowercase()
}

/// Extracts `source[start..end]` as a `String`, falling back to a byte copy when
/// the slice would otherwise split a multi-byte UTF-8 sequence.
fn slice(source: &str, start: usize, end: usize) -> String {
    if let Some(part) = source.get(start..end) {
        return part.to_owned();
    }
    String::from_utf8_lossy(&source.as_bytes()[start..end]).into_owned()
}

fn append_utf8(output: &mut Vec<u8>, code_point: u32) {
    if code_point <= 0x7f {
        output.push(code_point as u8);
    } else if code_point <= 0x7ff {
        output.push(0xc0 | (code_point >> 6) as u8);
        output.push(0x80 | (code_point & 0x3f) as u8);
    } else if code_point <= 0xffff {
        output.push(0xe0 | (code_point >> 12) as u8);
        output.push(0x80 | ((code_point >> 6) & 0x3f) as u8);
        output.push(0x80 | (code_point & 0x3f) as u8);
    } else {
        output.push(0xf0 | (code_point >> 18) as u8);
        output.push(0x80 | ((code_point >> 12) & 0x3f) as u8);
        output.push(0x80 | ((code_point >> 6) & 0x3f) as u8);
        output.push(0x80 | (code_point & 0x3f) as u8);
    }
}

fn numeric_entity(entity: &str) -> Option<u32> {
    let bytes = entity.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'#' {
        return None;
    }
    let mut position = 1usize;
    let mut base: u32 = 10;
    if position < bytes.len() && (bytes[position] == b'x' || bytes[position] == b'X') {
        base = 16;
        position += 1;
    }
    if position == bytes.len() {
        return None;
    }
    let mut value: u32 = 0;
    while position < bytes.len() {
        let character = bytes[position];
        let digit = if character.is_ascii_digit() {
            u32::from(character - b'0')
        } else if base == 16 && (b'a'..=b'f').contains(&character) {
            u32::from(character - b'a') + 10
        } else if base == 16 && (b'A'..=b'F').contains(&character) {
            u32::from(character - b'A') + 10
        } else {
            return None;
        };
        if value > (0x10ffff - digit) / base {
            return None;
        }
        value = value * base + digit;
        position += 1;
    }
    if value == 0 || value > 0x10ffff || (0xd800..=0xdfff).contains(&value) {
        return None;
    }
    Some(value)
}

fn decode_entities(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut position = 0usize;
    while position < bytes.len() {
        if bytes[position] != b'&' {
            output.push(bytes[position]);
            position += 1;
            continue;
        }
        let end = (position + 1..bytes.len()).find(|&i| bytes[i] == b';');
        let Some(end) = end else {
            output.push(bytes[position]);
            position += 1;
            continue;
        };
        if end - position > 16 {
            output.push(bytes[position]);
            position += 1;
            continue;
        }
        let entity = &input[position + 1..end];
        match entity {
            "amp" => output.push(b'&'),
            "lt" => output.push(b'<'),
            "gt" => output.push(b'>'),
            "quot" => output.push(b'"'),
            "apos" => output.push(b'\''),
            "nbsp" => output.push(b' '),
            _ => {
                if let Some(code_point) = numeric_entity(entity) {
                    append_utf8(&mut output, code_point);
                } else {
                    output.extend_from_slice(&bytes[position..=end]);
                    position = end + 1;
                    continue;
                }
            }
        }
        position = end + 1;
    }
    String::from_utf8(output).expect("entity decoding preserves UTF-8")
}

/// Internal node stored in an arena while parsing; children are indices.
struct RawNode {
    node_type: NodeType,
    name: String,
    text: String,
    attributes: HashMap<String, String>,
    children: Vec<usize>,
}

fn append_text(
    arena: &mut Vec<RawNode>,
    parent_index: usize,
    value: String,
    node_count: &mut usize,
    decode: bool,
) -> bool {
    if value.is_empty() {
        return true;
    }
    if *node_count >= MAXIMUM_NODES {
        return false;
    }
    let text = if decode {
        decode_entities(&value)
    } else {
        value
    };
    let index = arena.len();
    arena.push(RawNode {
        node_type: NodeType::Text,
        name: String::new(),
        text,
        attributes: HashMap::new(),
        children: Vec::new(),
    });
    arena[parent_index].children.push(index);
    *node_count += 1;
    true
}

fn tag_end(source: &str, offset: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut quote: u8 = 0;
    let mut index = offset;
    while index < bytes.len() {
        let current = bytes[index];
        if quote != 0 {
            if current == quote {
                quote = 0;
            }
        } else if current == b'\'' || current == b'"' {
            quote = current;
        } else if current == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn parse_attributes(input: &str, node: &mut RawNode) {
    let bytes = input.as_bytes();
    let mut position = 0usize;
    while position < bytes.len() {
        while position < bytes.len() && is_ascii_ws(bytes[position]) {
            position += 1;
        }
        let name_start = position;
        while position < bytes.len() && !is_ascii_ws(bytes[position]) && bytes[position] != b'=' {
            position += 1;
        }
        if position == name_start {
            break;
        }
        let name = lower(&slice(input, name_start, position));
        while position < bytes.len() && is_ascii_ws(bytes[position]) {
            position += 1;
        }
        let mut value = String::new();
        if position < bytes.len() && bytes[position] == b'=' {
            position += 1;
            while position < bytes.len() && is_ascii_ws(bytes[position]) {
                position += 1;
            }
            if position < bytes.len() && (bytes[position] == b'\'' || bytes[position] == b'"') {
                let quote = bytes[position];
                position += 1;
                let start = position;
                while position < bytes.len() && bytes[position] != quote {
                    position += 1;
                }
                value = slice(input, start, position);
                if position < bytes.len() {
                    position += 1;
                }
            } else {
                let start = position;
                while position < bytes.len() && !is_ascii_ws(bytes[position]) {
                    position += 1;
                }
                value = slice(input, start, position);
            }
        }
        node.attributes.insert(name, decode_entities(&value));
    }
}

fn materialize(arena: &[RawNode], index: usize) -> Node {
    let raw = &arena[index];
    Node {
        node_type: raw.node_type,
        name: raw.name.clone(),
        text: raw.text.clone(),
        attributes: raw.attributes.clone(),
        children: raw
            .children
            .iter()
            .map(|&c| materialize(arena, c))
            .collect(),
    }
}

/// Parses an HTML source into a `Document`.
pub fn parse_html(source: &str) -> Document {
    let mut arena: Vec<RawNode> = vec![RawNode {
        node_type: NodeType::Document,
        name: "document".to_owned(),
        text: String::new(),
        attributes: HashMap::new(),
        children: Vec::new(),
    }];
    let mut stack: Vec<usize> = vec![0];
    let lowered_source = lower(source);
    let void_tags: HashSet<&str> = [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source",
        "track", "wbr",
    ]
    .iter()
    .copied()
    .collect();

    let mut position = 0usize;
    let mut node_count = 1usize;
    let bytes = source.as_bytes();

    while position < bytes.len() {
        // Raw text inside <script> and <style>.
        {
            let top = stack[stack.len() - 1];
            let top_name = arena[top].name.clone();
            if (top_name == "script" || top_name == "style") && stack.len() > 1 {
                let closing = format!("</{top_name}");
                match lowered_source[position..].find(&closing) {
                    None => {
                        append_text(
                            &mut arena,
                            top,
                            slice(source, position, source.len()),
                            &mut node_count,
                            false,
                        );
                        break;
                    }
                    Some(end) => {
                        let end = position + end;
                        if !append_text(
                            &mut arena,
                            top,
                            slice(source, position, end),
                            &mut node_count,
                            false,
                        ) {
                            break;
                        }
                        position = end;
                    }
                }
            }
        }

        let opening = source[position..].find('<').map(|offset| position + offset);
        let Some(opening) = opening else {
            append_text(
                &mut arena,
                stack[stack.len() - 1],
                slice(source, position, source.len()),
                &mut node_count,
                true,
            );
            break;
        };
        if !append_text(
            &mut arena,
            stack[stack.len() - 1],
            slice(source, position, opening),
            &mut node_count,
            true,
        ) {
            break;
        }
        if source[opening..].starts_with("<!--") {
            let end = source[opening + 4..]
                .find("-->")
                .map(|offset| opening + 4 + offset);
            position = end.map_or(source.len(), |e| e + 3);
            continue;
        }
        let end = tag_end(source, opening + 1);
        let Some(end) = end else {
            break;
        };
        let mut inside = slice(source, opening + 1, end);
        position = end + 1;
        inside = inside
            .trim_matches(|c: char| c.is_ascii_whitespace())
            .to_owned();
        if inside.is_empty() || inside.starts_with('!') {
            continue;
        }
        if inside.starts_with('/') {
            let name = lower(inside[1..].trim_end_matches(|c: char| c.is_ascii_whitespace()));
            for index in (1..stack.len()).rev() {
                if arena[stack[index]].name == name {
                    stack.truncate(index);
                    break;
                }
            }
            continue;
        }
        let self_closing = inside.ends_with('/');
        if self_closing {
            inside.pop();
        }
        let separator = inside.find(|c: char| c.is_ascii_whitespace());
        let name = match separator {
            Some(sep) => lower(&inside[..sep]),
            None => lower(&inside),
        };
        if name.is_empty() {
            continue;
        }
        if node_count >= MAXIMUM_NODES {
            break;
        }
        let index = arena.len();
        let mut node = RawNode {
            node_type: NodeType::Element,
            name,
            text: String::new(),
            attributes: HashMap::new(),
            children: Vec::new(),
        };
        if let Some(sep) = separator {
            parse_attributes(&inside[sep + 1..], &mut node);
        }
        arena.push(node);
        arena[stack[stack.len() - 1]].children.push(index);
        node_count += 1;
        if !self_closing
            && !void_tags.contains(arena[index].name.as_str())
            && stack.len() < MAXIMUM_TREE_DEPTH
        {
            stack.push(index);
        }
    }

    let root = materialize(&arena, 0);
    let title = {
        let mut pending: Vec<&Node> = vec![&root];
        let mut found = String::new();
        while let Some(node) = pending.pop() {
            if node.name == "title" {
                found = text_content(node);
                break;
            }
            for child in &node.children {
                pending.push(child);
            }
        }
        found
    };

    Document {
        root: Some(root),
        title,
    }
}

/// Returns the concatenated text of every `<style>` element, which is the
/// stylesheet the paint layer applies.
pub fn collect_style_text(root: Option<&Node>) -> String {
    fn walk(node: &Node, output: &mut String) {
        if node.node_type == NodeType::Element && node.name == "style" {
            output.push_str(&text_content(node));
        }
        for child in &node.children {
            walk(child, output);
        }
    }
    let mut output = String::new();
    if let Some(root) = root {
        walk(root, &mut output);
    }
    output
}

/// Returns the concatenated text content of `node` and its descendants.
pub fn text_content(node: &Node) -> String {
    if node.node_type == NodeType::Text {
        return node.text.clone();
    }
    let mut result = String::new();
    for child in &node.children {
        result.push_str(&text_content(child));
    }
    result
}
