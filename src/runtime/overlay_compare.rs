//! Decide whether something native is on top of a Flutter app by comparing
//! Flutter's own screenshot with the device's.
//!
//! Both images are reduced to a coarse grid of mean grey levels in the
//! device image's coordinates. The Flutter image is scaled to the device
//! image's width and laid over it twice, aligned to the top (Flutter draws
//! under the status bar) and to the bottom (Flutter stops above it, as on a
//! desktop window with a title bar); the better fit is kept. Rows in the
//! status bar band and the system navigation band are ignored. A cell
//! differs when its mean grey level moves by more than [`CELL_DIFF`]; a
//! native overlay is reported when at least [`OVERLAY_FRACTION`] of the
//! compared cells differ. Scrims that dim the screen behind a system dialog
//! or sheet move almost every cell, so real prompts score far above the
//! threshold, while a blinking cursor or a spinner moves only a few cells.
//!
//! Everything here is pure and deterministic: no I/O besides PNG decoding.

use anyhow::{Context, Result};
use serde::Serialize;

/// Grid columns across the screen; rows follow the aspect ratio.
pub const GRID_COLS: usize = 36;
/// Top share of the device image ignored (status bar, notch, island).
pub const TOP_IGNORE: f64 = 0.08;
/// Bottom share of the device image ignored (home indicator, nav bar).
pub const BOTTOM_IGNORE: f64 = 0.06;
/// Grey-level change (0-255) above which a cell counts as different.
pub const CELL_DIFF: f64 = 24.0;
/// Share of differing cells at which a native overlay is reported.
pub const OVERLAY_FRACTION: f64 = 0.10;
/// The scaled Flutter image must be within this share of the device height.
const MIN_HEIGHT_RATIO: f64 = 0.75;
const MAX_HEIGHT_RATIO: f64 = 1.03;

/// An 8-bit greyscale image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// Decode any 8- or 16-bit PNG (grey, grey+alpha, RGB, RGBA, palette) to
/// greyscale using Rec. 601 luma. Alpha is ignored.
pub fn decode_gray(png_bytes: &[u8]) -> Result<Gray> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().context("not a readable PNG")?;
    let size = reader
        .output_buffer_size()
        .context("PNG is too large to decode")?;
    let mut buf = vec![0; size];
    let frame = reader
        .next_frame(&mut buf)
        .context("PNG could not be decoded")?;
    let channels = frame.color_type.samples();
    let (width, height) = (frame.width as usize, frame.height as usize);
    let mut pixels = Vec::with_capacity(width * height);
    for row in buf.chunks_exact(frame.line_size).take(height) {
        for px in row[..width * channels].chunks_exact(channels) {
            let luma = if channels >= 3 {
                (299 * px[0] as u32 + 587 * px[1] as u32 + 114 * px[2] as u32) / 1000
            } else {
                px[0] as u32
            };
            pixels.push(luma as u8);
        }
    }
    Ok(Gray {
        width,
        height,
        pixels,
    })
}

/// The outcome of a comparison that could be made.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Comparison {
    /// Share of compared cells that differ, 0.0 to 1.0, rounded to 2 places.
    pub covered_fraction: f64,
    pub detected: bool,
    /// Cells compared (status and navigation bands excluded).
    pub compared_cells: usize,
}

/// Compare result: either a comparison, or why the images can't be lined up.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Compared(Comparison),
    Incomparable(String),
}

/// Compare two PNGs: Flutter's render and the device screen.
pub fn compare_png(flutter: &[u8], native: &[u8]) -> Result<Outcome> {
    let f = decode_gray(flutter).context("Flutter screenshot")?;
    let n = decode_gray(native).context("device screenshot")?;
    Ok(compare(&f, &n))
}

/// Mean grey level per grid cell of `native`, and the grid's rows.
fn native_grid(native: &Gray, rows: usize) -> Vec<f64> {
    let mut sums = vec![0u64; GRID_COLS * rows];
    let mut counts = vec![0u32; GRID_COLS * rows];
    for y in 0..native.height {
        let row = y * rows / native.height;
        let line = &native.pixels[y * native.width..(y + 1) * native.width];
        for (x, &v) in line.iter().enumerate() {
            let cell = row * GRID_COLS + x * GRID_COLS / native.width;
            sums[cell] += v as u64;
            counts[cell] += 1;
        }
    }
    sums.iter()
        .zip(&counts)
        .map(|(&s, &c)| if c == 0 { 0.0 } else { s as f64 / c as f64 })
        .collect()
}

/// Mean grey level of the Flutter image per native grid cell when its top
/// edge sits `offset` device pixels down, scaled by `scale`. `None` for
/// cells Flutter does not fully cover.
fn flutter_grid(
    flutter: &Gray,
    native: &Gray,
    rows: usize,
    scale: f64,
    offset: f64,
) -> Vec<Option<f64>> {
    let mut sums = vec![0u64; GRID_COLS * rows];
    let mut counts = vec![0u32; GRID_COLS * rows];
    let cell_h = native.height as f64 / rows as f64;
    for y in 0..flutter.height {
        let ny = (y as f64 + 0.5) * scale + offset;
        if ny < 0.0 || ny >= native.height as f64 {
            continue;
        }
        let row = ((ny / cell_h) as usize).min(rows - 1);
        let line = &flutter.pixels[y * flutter.width..(y + 1) * flutter.width];
        for (x, &v) in line.iter().enumerate() {
            let cell = row * GRID_COLS + x * GRID_COLS / flutter.width;
            sums[cell] += v as u64;
            counts[cell] += 1;
        }
    }
    let top = offset;
    let bottom = offset + flutter.height as f64 * scale;
    (0..GRID_COLS * rows)
        .map(|cell| {
            let row = cell / GRID_COLS;
            let (y0, y1) = (row as f64 * cell_h, (row + 1) as f64 * cell_h);
            let covered = y0 >= top - 0.5 && y1 <= bottom + 0.5 && counts[cell] > 0;
            covered.then(|| sums[cell] as f64 / counts[cell] as f64)
        })
        .collect()
}

/// Compare Flutter's render with the device screen.
pub fn compare(flutter: &Gray, native: &Gray) -> Outcome {
    if flutter.width == 0 || flutter.height == 0 || native.width == 0 || native.height == 0 {
        return Outcome::Incomparable("an image is empty".into());
    }
    let scale = native.width as f64 / flutter.width as f64;
    let scaled_height = flutter.height as f64 * scale;
    let ratio = scaled_height / native.height as f64;
    if !(MIN_HEIGHT_RATIO..=MAX_HEIGHT_RATIO).contains(&ratio) {
        return Outcome::Incomparable(format!(
            "the images have different shapes (Flutter {}x{}, device {}x{}); the screen may be \
             rotated, split or showing a window",
            flutter.width, flutter.height, native.width, native.height
        ));
    }
    let rows =
        ((GRID_COLS as f64 * native.height as f64 / native.width as f64).round() as usize).max(1);
    let reference = native_grid(native, rows);
    let cell_h = native.height as f64 / rows as f64;
    let top_cut = native.height as f64 * TOP_IGNORE;
    let bottom_cut = native.height as f64 * (1.0 - BOTTOM_IGNORE);

    let spare = native.height as f64 - scaled_height;
    let mut offsets = vec![0.0];
    if spare > cell_h / 2.0 {
        offsets.push(spare);
    }
    let best = offsets
        .into_iter()
        .map(|offset| {
            let grid = flutter_grid(flutter, native, rows, scale, offset.max(0.0));
            let (mut compared, mut differ) = (0usize, 0usize);
            for (cell, value) in grid.iter().enumerate() {
                let centre = (cell / GRID_COLS) as f64 * cell_h + cell_h / 2.0;
                if centre < top_cut || centre > bottom_cut {
                    continue;
                }
                if let Some(v) = value {
                    compared += 1;
                    if (v - reference[cell]).abs() > CELL_DIFF {
                        differ += 1;
                    }
                }
            }
            (compared, differ)
        })
        .filter(|(compared, _)| *compared > 0)
        .min_by(|a, b| {
            let fa = a.1 as f64 / a.0 as f64;
            let fb = b.1 as f64 / b.0 as f64;
            fa.total_cmp(&fb)
        });
    let Some((compared, differ)) = best else {
        return Outcome::Incomparable("no part of the screen could be compared".into());
    };
    let fraction = differ as f64 / compared as f64;
    Outcome::Compared(Comparison {
        covered_fraction: (fraction * 100.0).round() / 100.0,
        detected: fraction >= OVERLAY_FRACTION,
        compared_cells: compared,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A "screen": light background, a dark app bar band and a darker
    /// button, drawn at any resolution from the same logical layout.
    fn app_screen(width: usize, height: usize) -> Gray {
        let mut pixels = vec![240u8; width * height];
        for y in 0..height {
            for x in 0..width {
                let (fx, fy) = (x as f64 / width as f64, y as f64 / height as f64);
                let v = if fy < 0.12 {
                    60 // app bar, under the status bar
                } else if (0.3..0.4).contains(&fy) && (0.2..0.8).contains(&fx) {
                    30 // button
                } else if (0.5..0.52).contains(&fy) {
                    120 // divider
                } else {
                    240
                };
                pixels[y * width + x] = v;
            }
        }
        Gray {
            width,
            height,
            pixels,
        }
    }

    /// Paint a rectangle given in fractions of the screen.
    fn paint(img: &mut Gray, x0: f64, y0: f64, x1: f64, y1: f64, value: u8) {
        for y in (y0 * img.height as f64) as usize..(y1 * img.height as f64) as usize {
            for x in (x0 * img.width as f64) as usize..(x1 * img.width as f64) as usize {
                img.pixels[y * img.width + x] = value;
            }
        }
    }

    /// Dim everything like a dialog scrim (black at `alpha`).
    fn dim(img: &mut Gray, alpha: f64) {
        for p in &mut img.pixels {
            *p = (*p as f64 * (1.0 - alpha)) as u8;
        }
    }

    fn compared(outcome: Outcome) -> Comparison {
        match outcome {
            Outcome::Compared(c) => c,
            Outcome::Incomparable(why) => panic!("incomparable: {why}"),
        }
    }

    #[test]
    fn same_screen_at_different_resolutions_matches() {
        // Flutter at 1x logical-ish size, device at 3x physical pixels.
        let c = compared(compare(&app_screen(393, 852), &app_screen(1179, 2556)));
        assert!(!c.detected, "{c:?}");
        assert_eq!(c.covered_fraction, 0.0);
        assert!(c.compared_cells > 500);
    }

    #[test]
    fn status_bar_and_home_indicator_are_ignored() {
        let flutter = app_screen(390, 844);
        let mut native = app_screen(1170, 2532);
        paint(&mut native, 0.05, 0.01, 0.95, 0.05, 255); // clock and icons
        paint(&mut native, 0.3, 0.965, 0.7, 0.975, 0); // home indicator
        let c = compared(compare(&flutter, &native));
        assert_eq!(c.covered_fraction, 0.0, "{c:?}");
    }

    #[test]
    fn a_permission_dialog_with_a_scrim_is_detected() {
        let flutter = app_screen(390, 844);
        let mut native = app_screen(1170, 2532);
        dim(&mut native, 0.3);
        paint(&mut native, 0.12, 0.35, 0.88, 0.62, 250); // the alert
        let c = compared(compare(&flutter, &native));
        assert!(c.detected, "{c:?}");
        assert!(c.covered_fraction > 0.6, "{c:?}");
    }

    #[test]
    fn a_dialog_over_a_black_app_is_detected_without_a_visible_scrim() {
        let mut flutter = app_screen(390, 844);
        paint(&mut flutter, 0.0, 0.0, 1.0, 1.0, 0);
        let mut native = Gray {
            width: 1170,
            height: 2532,
            pixels: vec![0; 1170 * 2532],
        };
        paint(&mut native, 0.12, 0.38, 0.88, 0.58, 220);
        let c = compared(compare(&flutter, &native));
        assert!(c.detected && c.covered_fraction > 0.15, "{c:?}");
    }

    #[test]
    fn a_bottom_sheet_is_detected() {
        let flutter = app_screen(412, 915);
        let mut native = app_screen(1080, 2400);
        dim(&mut native, 0.3); // scrim over the app
        paint(&mut native, 0.0, 0.55, 1.0, 1.0, 250); // the sheet
        paint(&mut native, 0.1, 0.65, 0.6, 0.68, 40); // a row of text
        let c = compared(compare(&flutter, &native));
        assert!(c.detected, "{c:?}");
    }

    #[test]
    fn small_changes_are_not_an_overlay() {
        let flutter = app_screen(390, 844);
        let mut native = app_screen(1170, 2532);
        paint(&mut native, 0.45, 0.7, 0.55, 0.75, 0); // a spinner frame
        paint(&mut native, 0.2, 0.85, 0.8, 0.9, 40); // a small toast
        let c = compared(compare(&flutter, &native));
        assert!(!c.detected, "{c:?}");
        assert!(c.covered_fraction > 0.0);
    }

    #[test]
    fn flutter_that_stops_above_the_navigation_bar_is_bottom_or_top_aligned() {
        // Android without edge-to-edge: Flutter covers the top 94%.
        let full = app_screen(1080, 2400);
        let flutter = Gray {
            width: 1080,
            height: 2256,
            pixels: full.pixels[..1080 * 2256].to_vec(),
        };
        let c = compared(compare(&flutter, &full));
        assert!(!c.detected, "{c:?}");

        // A window whose title bar sits above Flutter's content.
        let content = app_screen(800, 600);
        let mut window = Gray {
            width: 800,
            height: 656,
            pixels: vec![200; 800 * 56],
        };
        window.pixels.extend_from_slice(&content.pixels);
        let c = compared(compare(&content, &window));
        assert!(!c.detected, "{c:?}");
    }

    #[test]
    fn mismatched_shapes_are_not_compared() {
        let portrait = app_screen(390, 844);
        let landscape = app_screen(2532, 1170);
        assert!(matches!(
            compare(&portrait, &landscape),
            Outcome::Incomparable(why) if why.contains("rotated")
        ));
        let empty = Gray {
            width: 0,
            height: 0,
            pixels: vec![],
        };
        assert!(matches!(
            compare(&empty, &portrait),
            Outcome::Incomparable(_)
        ));
    }

    #[test]
    fn the_result_is_deterministic() {
        let flutter = app_screen(390, 844);
        let mut native = app_screen(1170, 2532);
        paint(&mut native, 0.1, 0.4, 0.9, 0.6, 250);
        let a = compare(&flutter, &native);
        let b = compare(&flutter, &native);
        assert_eq!(a, b);
    }

    fn encode(width: u32, height: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn decodes_rgb_rgba_and_grey_pngs_to_luma() {
        let rgba = encode(2, 1, png::ColorType::Rgba, &[255, 0, 0, 255, 0, 0, 255, 0]);
        assert_eq!(decode_gray(&rgba).unwrap().pixels, vec![76, 29]);
        let rgb = encode(1, 1, png::ColorType::Rgb, &[0, 255, 0]);
        assert_eq!(decode_gray(&rgb).unwrap().pixels, vec![149]);
        let grey = encode(3, 1, png::ColorType::Grayscale, &[0, 128, 255]);
        let g = decode_gray(&grey).unwrap();
        assert_eq!((g.width, g.height, g.pixels), (3, 1, vec![0, 128, 255]));
        assert!(decode_gray(b"nope").is_err());
    }

    #[test]
    fn compare_png_decodes_both_images() {
        let screen = app_screen(90, 195);
        let png = encode(90, 195, png::ColorType::Grayscale, &screen.pixels);
        let c = compared(compare_png(&png, &png).unwrap());
        assert!(!c.detected);
        assert!(compare_png(&png, b"bad").is_err());
    }
}
