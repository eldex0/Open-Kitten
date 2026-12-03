//! Software paint layer for Kitten Engine.
//!
//! `layout` produces geometry (boxes and text fragments); this module turns it
//! into an RGBA8 software buffer. `to_png` compresses it for inspection.

use crate::css::{compute_style, parse_css, ComputedStyle};
use crate::dom::{Node, NodeType};
use crate::font;
use crate::html::{collect_style_text, parse_html};
use crate::layout::{layout_with_font_in, BoxFragment, Fragment, LayoutResult};

/// An 8-bit RGBA colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// Builds a colour from its components.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }

    /// Fully transparent, used for `background-color: transparent`.
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);

    /// Whether the colour contributes any pixel.
    pub fn is_visible(self) -> bool {
        self.a > 0
    }

    /// Parses `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)`, `rgba(...)` and a
    /// handful of CSS colour keywords. Unknown names yield `None`.
    pub fn parse(input: &str) -> Option<Color> {
        let value = input.trim().to_ascii_lowercase();
        if value.is_empty() {
            return None;
        }
        let named = match value.as_str() {
            "transparent" => Some(Color::TRANSPARENT),
            "white" => Some(Color::rgba(255, 255, 255, 255)),
            "black" => Some(Color::rgba(0, 0, 0, 255)),
            "red" => Some(Color::rgba(255, 0, 0, 255)),
            "green" => Some(Color::rgba(0, 128, 0, 255)),
            "blue" => Some(Color::rgba(0, 0, 255, 255)),
            "gray" | "grey" => Some(Color::rgba(128, 128, 128, 255)),
            _ => None,
        };
        if named.is_some() {
            return named;
        }
        if let Some(hex) = value.strip_prefix('#') {
            let digits: Vec<u8> = hex
                .chars()
                .map(|c| c.to_digit(16).map(|d| d as u8))
                .collect::<Option<Vec<u8>>>()?;
            return match digits.len() {
                3 => Some(Color::rgba(
                    digits[0] * 17,
                    digits[1] * 17,
                    digits[2] * 17,
                    255,
                )),
                6 => Some(Color::rgba(
                    digits[0] * 16 + digits[1],
                    digits[2] * 16 + digits[3],
                    digits[4] * 16 + digits[5],
                    255,
                )),
                8 => Some(Color::rgba(
                    digits[0] * 16 + digits[1],
                    digits[2] * 16 + digits[3],
                    digits[4] * 16 + digits[5],
                    digits[6] * 16 + digits[7],
                )),
                _ => None,
            };
        }
        if let Some(inner) = value
            .strip_prefix("rgb(")
            .or_else(|| value.strip_prefix("rgba("))
            .and_then(|rest| rest.strip_suffix(')'))
        {
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            if parts.len() < 3 {
                return None;
            }
            let channel = |index: usize| -> Option<u8> {
                let raw = parts[index];
                let numeric: f32 = raw.trim_end_matches('%').parse().ok()?;
                let scaled = if raw.ends_with('%') {
                    numeric * 2.55
                } else {
                    numeric
                };
                Some(scaled.round().clamp(0.0, 255.0) as u8)
            };
            let alpha = if parts.len() >= 4 {
                parts[3]
                    .parse::<f32>()
                    .map(|a| (a * 255.0).round().clamp(0.0, 255.0) as u8)
                    .unwrap_or(255)
            } else {
                255
            };
            return Some(Color::rgba(channel(0)?, channel(1)?, channel(2)?, alpha));
        }
        None
    }
}

/// A raster surface of `width * height` RGBA8 pixels.
#[derive(Debug, Clone)]
pub struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    /// Creates a canvas filled with `background`.
    ///
    /// The surface is capped by total area, not only by each dimension, so a
    /// pathological document cannot ask for a multi-gigabyte allocation.
    pub fn new(width: u32, height: u32, background: Color) -> Self {
        const MAX_PIXELS: u32 = 40_000_000;
        let width = width.clamp(1, 16_384);
        let mut height = height.clamp(1, 65_536);
        if width.saturating_mul(height) > MAX_PIXELS {
            height = (MAX_PIXELS / width).max(1);
        }
        let mut canvas = Canvas {
            width,
            height,
            pixels: vec![0u8; (width as usize) * (height as usize) * 4],
        };
        canvas.fill_rect(0.0, 0.0, width as f32, height as f32, background);
        canvas
    }

    /// Canvas width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Canvas height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The raw RGBA8 buffer, row by row.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Reads one pixel, or `None` when the coordinate is outside the canvas.
    pub fn pixel(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Some(Color::rgba(
            self.pixels[index],
            self.pixels[index + 1],
            self.pixels[index + 2],
            self.pixels[index + 3],
        ))
    }

    /// Source-over composites `color` onto the pixel at `(x, y)`.
    fn blend(&mut self, x: i32, y: i32, color: Color) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        if color.a == 0 {
            return;
        }
        let index = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if color.a == 255 {
            self.pixels[index] = color.r;
            self.pixels[index + 1] = color.g;
            self.pixels[index + 2] = color.b;
            self.pixels[index + 3] = 255;
            return;
        }
        let source_alpha = f32::from(color.a) / 255.0;
        let destination_alpha = f32::from(self.pixels[index + 3]) / 255.0;
        let out_alpha = source_alpha + destination_alpha * (1.0 - source_alpha);
        if out_alpha <= 0.0 {
            return;
        }
        let channels = [color.r, color.g, color.b];
        for offset in 0..3 {
            let source = f32::from(channels[offset]) * source_alpha;
            let destination =
                f32::from(self.pixels[index + offset]) * destination_alpha * (1.0 - source_alpha);
            self.pixels[index + offset] = ((source + destination) / out_alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        self.pixels[index + 3] = (out_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    /// Fills an axis-aligned rectangle. Fractional edges are rounded outwards so
    /// no row or column disappears.
    pub fn fill_rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Color) {
        if !color.is_visible() || width <= 0.0 || height <= 0.0 {
            return;
        }
        let left = x.floor() as i32;
        let top = y.floor() as i32;
        let right = (x + width).ceil() as i32;
        let bottom = (y + height).ceil() as i32;
        for row in top.max(0)..bottom.min(self.height as i32) {
            for column in left.max(0)..right.min(self.width as i32) {
                self.blend(column, row, color);
            }
        }
    }

    /// Draws a one-pixel outline of the given thickness.
    pub fn stroke_rect(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        thickness: f32,
        color: Color,
    ) {
        if thickness <= 0.0 {
            return;
        }
        self.fill_rect(x, y, width, thickness, color);
        self.fill_rect(x, y + height - thickness, width, thickness, color);
        self.fill_rect(x, y, thickness, height, color);
        self.fill_rect(x + width - thickness, y, thickness, height, color);
    }

    fn paint_rounded_box(&mut self, block: &BoxFragment) {
        let half_width = block.width / 2.0;
        let half_height = block.height / 2.0;
        let radius = block.border_radius.min(half_width).min(half_height);
        let background = Color::parse(&block.background_color);
        let border = Color::parse(&block.border_color);
        let cx = block.x + half_width;
        let cy = block.y + half_height;
        for row in (block.y.floor() as i32).max(0)
            ..((block.y + block.height).ceil() as i32).min(self.height as i32)
        {
            for col in (block.x.floor() as i32).max(0)
                ..((block.x + block.width).ceil() as i32).min(self.width as i32)
            {
                let dx = (col as f32 + 0.5 - cx).abs() - (half_width - radius);
                let dy = (row as f32 + 0.5 - cy).abs() - (half_height - radius);
                let distance = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
                if distance <= 0.0 {
                    if let Some(color) = background {
                        self.blend(col, row, color);
                    }
                    if block.border_width > 0.0 && distance > -block.border_width {
                        if let Some(color) = border {
                            self.blend(col, row, color);
                        }
                    }
                }
            }
        }
    }

    /// Draws `text` with the built-in bitmap font at the fragment's style.
    pub fn draw_text(&mut self, text: &str, x: f32, y: f32, style: &ComputedStyle) {
        let Some(color) = Color::parse(&style.color) else {
            return;
        };
        if !color.is_visible() {
            return;
        }
        let scale = font::scale_for(style.font_size_px) as i32;
        let bold_extra = if style.bold { 1 } else { 0 };
        let advance = ((font::GLYPH_ADVANCE + bold_extra) as i32) * scale;
        let mut pen_x = x.round() as i32;
        let pen_y = y.round() as i32;
        for character in text.chars() {
            let rows = font::glyph_rows(character);
            for (row_index, row) in rows.iter().enumerate() {
                for column in 0..font::GLYPH_WIDTH as i32 {
                    // Bit 4 is the leftmost column of the glyph.
                    if row & (1 << (font::GLYPH_WIDTH as i32 - 1 - column)) == 0 {
                        continue;
                    }
                    let pixel_x = pen_x + column * scale;
                    let pixel_y = pen_y + row_index as i32 * scale;
                    let repeat = if style.bold { 2 } else { 1 };
                    for offset in 0..repeat {
                        self.fill_rect(
                            (pixel_x + offset) as f32,
                            pixel_y as f32,
                            scale as f32,
                            scale as f32,
                            color,
                        );
                    }
                }
            }
            pen_x += advance;
        }
        if style.underline {
            let width = font::text_width(text, style);
            self.fill_rect(
                x,
                y + font::line_height(style.font_size_px) - 2.0,
                width,
                1.0,
                color,
            );
        }
    }

    /// Encodes the canvas as a PNG file.
    pub fn to_png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(((self.width as usize) * 4 + 1) * (self.height as usize));
        for row in 0..self.height as usize {
            raw.push(0); // filter type 0: none
            let start = row * (self.width as usize) * 4;
            raw.extend_from_slice(&self.pixels[start..start + (self.width as usize) * 4]);
        }
        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&self.width.to_be_bytes());
        header.extend_from_slice(&self.height.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        push_chunk(&mut png, b"IHDR", &header);
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
        push_chunk(&mut png, b"IDAT", &compressed);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn push_chunk(output: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    output.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let mut body = Vec::with_capacity(4 + payload.len());
    body.extend_from_slice(kind);
    body.extend_from_slice(payload);
    output.extend_from_slice(&body);
    output.extend_from_slice(&crc32(&body).to_be_bytes());
}

fn background_of(rules: &[crate::css::Rule], root: Option<&Node>, fallback: Color) -> Color {
    let Some(root) = root else { return fallback };
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        if node.node_type == NodeType::Element && node.name == "body" {
            let style = compute_style(node, &ComputedStyle::default(), rules);
            return Color::parse(&style.background_color).unwrap_or(fallback);
        }
        for child in &node.children {
            pending.push(child);
        }
    }
    fallback
}

/// Paints an already laid-out document onto a canvas of the given width.
pub fn paint_layout(layout: &LayoutResult, width: u32, background: Color) -> Canvas {
    let height = (layout.content_height.ceil() as u32).clamp(32, 65_536);
    let mut canvas = Canvas::new(width, height, background);
    for block in &layout.boxes {
        if block.border_radius > 0.0 {
            canvas.paint_rounded_box(block);
            continue;
        }
        if let Some(color) = Color::parse(&block.background_color) {
            canvas.fill_rect(block.x, block.y, block.width, block.height, color);
        }
        if block.border_width > 0.0 {
            if let Some(color) = Color::parse(&block.border_color) {
                canvas.stroke_rect(
                    block.x,
                    block.y,
                    block.width,
                    block.height,
                    block.border_width,
                    color,
                );
            }
        }
    }
    for fragment in &layout.fragments {
        paint_fragment(&mut canvas, fragment);
    }
    canvas
}

fn paint_fragment(canvas: &mut Canvas, fragment: &Fragment) {
    canvas.draw_text(&fragment.text, fragment.x, fragment.y, &fragment.style);
}

/// Parses `html`, lays it out at `width` and paints it. This is the entry point
/// used by the browser's static engine preview.
pub fn render_document(html: &str, width: u32) -> Canvas {
    render_document_with_viewport(html, width, (width as f32 * 0.75) as u32)
}

/// Renders `html` against an explicit viewport, so `vh`/`vw` match the window
/// the page is shown in.
pub fn render_document_with_viewport(html: &str, width: u32, height: u32) -> Canvas {
    let document = parse_html(html);
    let css_text = collect_style_text(document.root.as_ref());
    let rules = parse_css(&css_text);
    let fallback = Color::rgba(255, 255, 255, 255);
    let background = background_of(&rules, document.root.as_ref(), fallback);
    let layout = layout_with_font_in(&document, &rules, width as f32, height as f32);
    paint_layout(&layout, width, background)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_from_the_css_forms_pages_use() {
        assert_eq!(Color::parse("#fff"), Some(Color::rgba(255, 255, 255, 255)));
        assert_eq!(Color::parse("#101116"), Some(Color::rgba(16, 17, 22, 255)));
        assert_eq!(
            Color::parse("rgb(16, 17, 22)"),
            Some(Color::rgba(16, 17, 22, 255))
        );
        assert_eq!(Color::parse("transparent"), Some(Color::TRANSPARENT));
        assert_eq!(Color::parse("not-a-colour"), None);
    }

    #[test]
    fn canvas_blends_and_clips() {
        let mut canvas = Canvas::new(4, 4, Color::rgba(255, 255, 255, 255));
        canvas.fill_rect(1.0, 1.0, 2.0, 2.0, Color::rgba(0, 0, 0, 128));
        let blended = canvas.pixel(1, 1).expect("inside the canvas");
        assert!(blended.r > 100 && blended.r < 160);
        assert_eq!(canvas.pixel(0, 0), Some(Color::rgba(255, 255, 255, 255)));
        canvas.fill_rect(-10.0, -10.0, 3.0, 3.0, Color::rgba(0, 0, 0, 255));
        assert!(canvas.pixel(0, 0).is_some());
        assert_eq!(canvas.pixel(9, 9), None);
    }

    #[test]
    fn a_rounded_box_clears_its_corners_and_keeps_its_border() {
        let background = Color::rgba(255, 255, 255, 255);
        let mut canvas = Canvas::new(12, 12, background);
        canvas.paint_rounded_box(&BoxFragment {
            x: 0.0,
            y: 0.0,
            width: 12.0,
            height: 12.0,
            border_radius: 5.0,
            border_width: 1.0,
            background_color: "#00ff00".into(),
            border_color: "#ff0000".into(),
        });
        assert_eq!(canvas.pixel(0, 0), Some(background));
        assert_eq!(canvas.pixel(6, 0), Some(Color::rgba(255, 0, 0, 255)));
        assert_eq!(canvas.pixel(6, 6), Some(Color::rgba(0, 255, 0, 255)));
    }

    #[test]
    fn png_has_a_valid_signature_and_is_deterministic() {
        let mut canvas = Canvas::new(8, 8, Color::rgba(255, 255, 255, 255));
        canvas.fill_rect(0.0, 0.0, 4.0, 4.0, Color::rgba(255, 0, 0, 255));
        let first = canvas.to_png();
        assert_eq!(
            &first[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
        );
        assert_eq!(first, canvas.to_png());
        let length = u32::from_be_bytes(first[33..37].try_into().unwrap()) as usize;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&first[41..41 + length]).unwrap();
        assert_eq!(raw.len(), 8 * (1 + 8 * 4));
        assert_eq!(&raw[1..5], &[255, 0, 0, 255]);
        assert_eq!(&raw[17..21], &[255, 255, 255, 255]);
    }
}
