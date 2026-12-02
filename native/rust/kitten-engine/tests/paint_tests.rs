//! End-to-end tests for the software paint layer.

use kitten_engine::{layout_with_font, parse_css, parse_html, render_document, Canvas, Color};

fn non_background_pixels(canvas: &Canvas, background: Color) -> usize {
    let mut count = 0usize;
    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            if let Some(pixel) = canvas.pixel(x, y) {
                if pixel != background {
                    count += 1;
                }
            }
        }
    }
    count
}

#[test]
fn renders_text_and_boxes_to_pixels() {
    let html = "<style>\
        body{background:#ffffff}\
        .card{background:#eef2f6;border:1px solid #c0c8d4;padding:8px}\
        h1{color:#111111}\
        </style>\
        <body><h1>Kitten</h1><p class='card'>Hello engine</p></body>";
    let canvas = render_document(html, 320);
    assert_eq!(canvas.width(), 320);
    assert!(canvas.height() > 40, "the page has a height");

    let white = Color::rgba(255, 255, 255, 255);
    let painted = non_background_pixels(&canvas, white);
    assert!(painted > 200, "expected drawn pixels, found {painted}");
}

#[test]
fn output_is_deterministic_and_is_a_png() {
    let html = "<style>body{background:#101116;color:#eef0f6}</style>\
                <body><p>Open Kitten</p></body>";
    let first = render_document(html, 240).to_png();
    let second = render_document(html, 240).to_png();
    assert_eq!(first, second, "rendering must be reproducible");
    assert_eq!(
        &first[..8],
        &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
    );
}

#[test]
fn the_document_background_comes_from_the_stylesheet() {
    let html = "<style>body{background:#101116}</style><body><p>dark</p></body>";
    let canvas = render_document(html, 200);
    assert_eq!(canvas.pixel(2, 2), Some(Color::rgba(16, 17, 22, 255)));
}

#[test]
fn an_image_with_declared_dimensions_reserves_a_box() {
    let html = "<body><img src='photo.png' width='120' height='60' alt='logo'></body>";
    let canvas = render_document(html, 300);
    let placeholder = Color::rgba(233, 236, 243, 255);
    let mut painted = 0usize;
    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            if canvas.pixel(x, y) == Some(placeholder) {
                painted += 1;
            }
        }
    }
    assert!(
        painted > 3_000,
        "the 120x60 placeholder should cover about 7200 pixels, found {painted}"
    );
}

#[test]
fn viewport_units_are_applied_to_padding() {
    let html = "<style>.page{padding:10vh 5vw}</style><body><div class='page'>x</div></body>";
    // 10% of a 1000px viewport height, 5% of 800px width.
    let tall = kitten_engine::render_document_with_viewport(html, 800, 1000);
    let short = kitten_engine::render_document_with_viewport(html, 800, 200);
    assert!(
        tall.height() > short.height(),
        "vh padding must scale with the viewport height"
    );
}

#[test]
fn at_rules_do_not_leak_into_the_cascade() {
    let rules = parse_css(
        "@media(max-width:600px){h1{font-size:28px}.grid{color:#ff0000}}\
         h1{font-size:40px}",
    );
    assert_eq!(rules.len(), 1, "only the unconditional rule survives");
    assert_eq!(rules[0].selector, "h1");
    assert_eq!(rules[0].declarations.font_size, Some(kitten_engine::Length::Px(40.0)));
}

#[test]
fn a_huge_document_cannot_allocate_an_unbounded_canvas() {
    let canvas = Canvas::new(16_384, 65_536, Color::rgba(0, 0, 0, 255));
    assert!(canvas.width() as u64 * canvas.height() as u64 <= 40_000_000);
}

#[test]
fn a_child_box_survives_its_parent_background() {
    let html = "<style>body{background:#000000}\
                .card{background:#ff0000;padding:6px}</style>\
                <body><div class='card'><p>x</p></div></body>";
    let canvas = render_document(html, 200);
    let red = Color::rgba(255, 0, 0, 255);
    let mut visible = false;
    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            if canvas.pixel(x, y) == Some(red) {
                visible = true;
            }
        }
    }
    assert!(
        visible,
        "the card background must not be painted over by the body"
    );
}

#[test]
fn block_padding_moves_its_children() {
    let html = "<style>.wrap{padding:32px}</style>\
                <body><main class='wrap'><p>hi</p></main></body>";
    let document = parse_html(html);
    let rules = parse_css(&kitten_engine::collect_style_text(document.root.as_ref()));
    let layout = layout_with_font(&document, &rules, 600.0);
    let paragraph = layout
        .fragments
        .iter()
        .find(|fragment| fragment.text.contains("hi"))
        .expect("the paragraph is laid out");
    assert!(
        paragraph.x >= 48.0,
        "padding should push text to 48px, got {}",
        paragraph.x
    );
}

#[test]
fn inline_chips_paint_a_background() {
    let html = "<style>.opt{background:#2a2f52;padding:4px}</style>\
                <body><a class='opt' href='x'>Chip</a></body>";
    let canvas = render_document(html, 200);
    let background = Color::rgba(255, 255, 255, 255);
    assert!(non_background_pixels(&canvas, background) > 50);
}

#[test]
fn descendant_selectors_reach_nested_elements() {
    let html = "<style>.card h1{font-size:30px}</style>\
                <body><div class='card'><h1>Big</h1></div></body>";
    let document = parse_html(html);
    let rules = parse_css(&kitten_engine::collect_style_text(document.root.as_ref()));
    assert_eq!(rules.len(), 1, "the descendant rule is kept");
    let layout = layout_with_font(&document, &rules, 600.0);
    let heading = layout
        .fragments
        .iter()
        .find(|fragment| fragment.text.contains("Big"))
        .expect("the heading is laid out");
    assert_eq!(heading.style.font_size_px, 30.0);
}
