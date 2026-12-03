//! Presentation helpers between Kitten Engine and the Win32 content view.
//!
//! The engine produces an RGBA [`Canvas`]; Windows wants a 32-bit
//! device-independent bitmap in BGRA, usually bottom-up. This module owns that
//! conversion and the `BITMAPINFOHEADER` layout, so the window code contains no
//! pixel arithmetic. It is free of `unsafe` and runs without a desktop, which
//! makes it testable in CI.
//!
//! Wiring it into `main.rs` (the `WM_PAINT` handler and the per-tab child
//! window) is the remaining step before `kitten://` pages can be shown without
//! WebView2.

use kitten_engine::Canvas;

/// Bytes per pixel in a 32-bit DIB.
pub const BYTES_PER_PIXEL: usize = 4;

/// Size of a `BITMAPINFOHEADER` in bytes.
pub const BITMAPINFOHEADER_SIZE: usize = 40;

/// Converts the canvas to BGRA with rows top-down.
pub fn to_bgra_top_down(canvas: &Canvas) -> Vec<u8> {
    let pixels = canvas.pixels();
    let mut output = Vec::with_capacity(pixels.len());
    for chunk in pixels.chunks_exact(4) {
        // RGBA -> BGRA
        output.extend_from_slice(&[chunk[2], chunk[1], chunk[0], chunk[3]]);
    }
    output
}

/// Converts the canvas to BGRA with rows bottom-up, which is the classic DIB
/// order (`biHeight` positive).
pub fn to_dib_bottom_up(canvas: &Canvas) -> Vec<u8> {
    let width = canvas.width() as usize;
    let height = canvas.height() as usize;
    let stride = width * BYTES_PER_PIXEL;
    let pixels = canvas.pixels();
    let mut output = vec![0u8; stride * height];
    for row in 0..height {
        let source_row = &pixels[row * stride..(row + 1) * stride];
        let target = (height - 1 - row) * stride;
        let destination = &mut output[target..target + stride];
        for column in 0..width {
            let source = &source_row[column * BYTES_PER_PIXEL..(column + 1) * BYTES_PER_PIXEL];
            let slot = &mut destination[column * BYTES_PER_PIXEL..(column + 1) * BYTES_PER_PIXEL];
            slot[0] = source[2];
            slot[1] = source[1];
            slot[2] = source[0];
            slot[3] = source[3];
        }
    }
    output
}

/// Builds the 40-byte `BITMAPINFOHEADER` for a bottom-up 32-bit `BI_RGB`
/// bitmap, ready to be passed to `CreateDIBSection` or `StretchDIBits`.
pub fn bitmap_info_header(width: u32, height: u32) -> [u8; BITMAPINFOHEADER_SIZE] {
    let mut header = [0u8; BITMAPINFOHEADER_SIZE];
    header[0..4].copy_from_slice(&(BITMAPINFOHEADER_SIZE as u32).to_le_bytes()); // biSize
    header[4..8].copy_from_slice(&width.to_le_bytes()); // biWidth
    header[8..12].copy_from_slice(&height.to_le_bytes()); // biHeight, positive: bottom-up
    header[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
    header[14..16].copy_from_slice(&32u16.to_le_bytes()); // biBitCount
    header[16..20].copy_from_slice(&0u32.to_le_bytes()); // biCompression: BI_RGB
    header[20..24].copy_from_slice(
        &width.saturating_mul(height).saturating_mul(4).to_le_bytes(),
    ); // biSizeImage
    header[24..28].copy_from_slice(&3_780u32.to_le_bytes()); // biXPelsPerMeter
    header[28..32].copy_from_slice(&3_780u32.to_le_bytes()); // biYPelsPerMeter
    header[32..36].copy_from_slice(&0u32.to_le_bytes()); // biClrUsed
    header[36..40].copy_from_slice(&0u32.to_le_bytes()); // biClrImportant
    header
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitten_engine::Color;

    fn sample() -> Canvas {
        let mut canvas = Canvas::new(2, 2, Color::rgba(0, 0, 0, 255));
        canvas.fill_rect(0.0, 0.0, 1.0, 1.0, Color::rgba(255, 0, 0, 255));
        canvas.fill_rect(1.0, 1.0, 1.0, 1.0, Color::rgba(0, 0, 255, 255));
        canvas
    }

    #[test]
    fn rgba_becomes_bgra() {
        let canvas = sample();
        let bgra = to_bgra_top_down(&canvas);
        // Top-left pixel is red: BGRA = 00 00 FF FF.
        assert_eq!(&bgra[0..4], &[0, 0, 255, 255]);
        // Bottom-right pixel is blue: BGRA = FF 00 00 FF.
        assert_eq!(&bgra[12..16], &[255, 0, 0, 255]);
        assert_eq!(bgra.len(), canvas.pixels().len());
    }

    #[test]
    fn the_dib_order_starts_with_the_bottom_row() {
        let canvas = sample();
        let dib = to_dib_bottom_up(&canvas);
        // First row of a bottom-up DIB is the last row of the image: black, blue.
        assert_eq!(&dib[0..4], &[0, 0, 0, 255]);
        assert_eq!(&dib[4..8], &[255, 0, 0, 255]);
        let bgra = to_bgra_top_down(&canvas);
        assert_eq!(dib.len(), bgra.len());
    }

    #[test]
    fn the_header_describes_a_bottom_up_32_bit_bitmap() {
        let header = bitmap_info_header(120, 60);
        assert_eq!(header.len(), BITMAPINFOHEADER_SIZE);
        assert_eq!(u32::from_le_bytes(header[0..4].try_into().unwrap()), 40);
        assert_eq!(u32::from_le_bytes(header[4..8].try_into().unwrap()), 120);
        assert_eq!(u32::from_le_bytes(header[8..12].try_into().unwrap()), 60);
        assert_eq!(u16::from_le_bytes(header[12..14].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(header[14..16].try_into().unwrap()), 32);
        assert_eq!(u32::from_le_bytes(header[16..20].try_into().unwrap()), 0);
        assert_eq!(
            u32::from_le_bytes(header[20..24].try_into().unwrap()),
            120 * 60 * 4
        );
    }
}
