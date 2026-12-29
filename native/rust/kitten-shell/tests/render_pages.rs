//! Renders the browser's own `kitten://` pages with Kitten Engine.
//!
//! This is the integration point for roadmap milestone 1: the shell's built-in
//! pages leave the system web view and are painted by `kitten-engine` itself.
//! The PNGs are written under `target/dev-render/` (git-ignored) so the output
//! can be inspected by hand.

use kitten_engine::{render_document, Canvas, Color};
use kitten_shell::{home_page, settings_page, UiLanguage};

fn render_directory() -> std::path::PathBuf {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/dev-render");
    std::fs::create_dir_all(&directory).expect("the render directory is writable");
    directory
}

fn painted_pixels(canvas: &Canvas) -> usize {
    let mut count = 0usize;
    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            if let Some(pixel) = canvas.pixel(x, y) {
                if pixel != Color::rgba(0, 0, 0, 255) {
                    count += 1;
                }
            }
        }
    }
    count
}

fn save(name: &str, canvas: &Canvas) -> std::path::PathBuf {
    let path = render_directory().join(format!("{name}.png"));
    std::fs::write(&path, canvas.to_png()).expect("the render is written");
    println!(
        "rendered {}x{} -> {}",
        canvas.width(),
        canvas.height(),
        path.display()
    );
    path
}

#[test]
fn the_home_page_renders_with_the_kitten_engine() {
    let html = home_page(UiLanguage::French, false, "kitten", 64, &[]);
    let canvas = render_document(&html, 900);

    assert_eq!(canvas.width(), 900);
    assert!(
        canvas.height() > 300,
        "the home page should be taller than 300px, got {}",
        canvas.height()
    );
    let background = canvas.pixel(0, 0).expect("a pixel exists");
    assert_ne!(background.r, 0, "the stylesheet background is applied");

    let mut off_background = 0usize;
    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            if let Some(pixel) = canvas.pixel(x, y) {
                if pixel != background {
                    off_background += 1;
                }
            }
        }
    }
    assert!(
        off_background > 2_000,
        "the page should paint text and cards, found {off_background} pixels"
    );

    let path = save("home", &canvas);
    assert!(path.exists());

    // Geometry report, printed with `cargo test -- --nocapture`.
    let document = kitten_engine::parse_html(&html);
    let rules =
        kitten_engine::parse_css(&kitten_engine::collect_style_text(document.root.as_ref()));
    let layout = kitten_engine::layout_with_font(&document, &rules, 900.0);
    println!(
        "rules={} fragments={} boxes={} height={:.0}",
        rules.len(),
        layout.fragments.len(),
        layout.boxes.iter().filter(|b| b.visible()).count(),
        layout.content_height
    );
    for fragment in layout.fragments.iter().take(4) {
        println!(
            "  text {:?} at ({:.0}, {:.0})",
            fragment.text, fragment.x, fragment.y
        );
    }
    for block in layout.boxes.iter().filter(|b| b.visible()).take(4) {
        println!(
            "  box at ({:.0}, {:.0}) {:.0}x{:.0} bg={}",
            block.x, block.y, block.width, block.height, block.background_color
        );
    }
}

#[test]
fn the_settings_page_renders_with_the_kitten_engine() {
    let html = settings_page(
        UiLanguage::French,
        "kitten",
        false,
        true,
        true,
        true,
        true,
        false,
        true,
        "Default",
        1.0,
        "%LOCALAPPDATA%\\Open Kitten\\Default",
    );
    let canvas = render_document(&html, 900);
    assert_eq!(canvas.width(), 900);
    assert!(canvas.height() > 400);
    assert!(painted_pixels(&canvas) > 5_000);
    let path = save("settings", &canvas);
    assert!(path.exists());
}

#[test]
fn rendering_the_same_page_twice_produces_identical_pixels() {
    let html = home_page(UiLanguage::English, true, "duckduckgo", 12, &[]);
    let first = render_document(&html, 720);
    let second = render_document(&html, 720);
    assert_eq!(first.pixels(), second.pixels());
}
