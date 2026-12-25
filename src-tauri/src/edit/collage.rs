//! Collage (#30): 2 to 9 photos on one new picture. The cells come from
//! `cells`, which `src/lib/edit/collage.ts` mirrors for the live preview
//! (same numbers, see the tests on both sides). Every photo is drawn with
//! its edit, fills its cell and is cut in the middle. The result is a new
//! JPEG without any metadata of the photos (no place, no camera); nothing
//! is ever replaced.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::export::ExportError;

/// The arrangements on offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// As square as it gets; a shorter last row is spread out.
    Grid,
    /// Side by side.
    Row,
    /// One above the other.
    Column,
    /// The first one large on the left, the rest stacked on the right.
    BigLeft,
    /// The first one large on top, the rest in a row below.
    BigTop,
    /// Rows of 2 and 3 in turn.
    Mosaic,
}

/// A cell in pixels, from the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The share of the large photo in `BigLeft` and `BigTop`.
const BIG: f64 = 0.62;

/// How many photos sit in each row of a mosaic: 2, 3, 2 … and never a
/// row of one.
fn mosaic_rows(n: usize) -> Vec<usize> {
    let mut rows = Vec::new();
    let mut left = n;
    let mut next = 2;
    while left > 0 {
        let mut take = next.min(left);
        if left - take == 1 {
            take += 1;
        }
        rows.push(take);
        left -= take;
        next = if next == 2 { 3 } else { 2 };
    }
    rows
}

/// Rows of the grid: as many columns as the square root says, the photos
/// left over in a last row.
fn grid_rows(n: usize) -> Vec<usize> {
    let cols = (n as f64).sqrt().ceil() as usize;
    let mut rows = vec![cols; n / cols];
    if !n.is_multiple_of(cols) {
        rows.push(n % cols);
    }
    rows
}

/// Rows of even height, each split into even cells, in a unit box.
fn rows_in(rows: &[usize], x: f64, y: f64, w: f64, h: f64) -> Vec<Cell> {
    let mut cells = Vec::new();
    let row_h = h / rows.len() as f64;
    for (r, &count) in rows.iter().enumerate() {
        let cell_w = w / count as f64;
        for c in 0..count {
            cells.push(Cell { x: x + c as f64 * cell_w, y: y + r as f64 * row_h, w: cell_w, h: row_h });
        }
    }
    cells
}

/// The cells of `layout` for `n` photos on a `width` × `height` picture
/// with `gap` pixels between the photos and around them.
pub fn cells(layout: Layout, n: usize, width: f64, height: f64, gap: f64) -> Vec<Cell> {
    if n == 0 {
        return Vec::new();
    }
    let unit = match layout {
        Layout::Grid => rows_in(&grid_rows(n), 0.0, 0.0, 1.0, 1.0),
        Layout::Row => rows_in(&[n], 0.0, 0.0, 1.0, 1.0),
        Layout::Column => rows_in(&vec![1; n], 0.0, 0.0, 1.0, 1.0),
        Layout::Mosaic => rows_in(&mosaic_rows(n), 0.0, 0.0, 1.0, 1.0),
        Layout::BigLeft | Layout::BigTop if n == 1 => rows_in(&[1], 0.0, 0.0, 1.0, 1.0),
        Layout::BigLeft => {
            let big = if n == 2 { 0.5 } else { BIG };
            let mut cells = vec![Cell { x: 0.0, y: 0.0, w: big, h: 1.0 }];
            cells.extend(rows_in(&vec![1; n - 1], big, 0.0, 1.0 - big, 1.0));
            cells
        }
        Layout::BigTop => {
            let big = if n == 2 { 0.5 } else { BIG };
            let mut cells = vec![Cell { x: 0.0, y: 0.0, w: 1.0, h: big }];
            cells.extend(rows_in(&[n - 1], 0.0, big, 1.0, 1.0 - big));
            cells
        }
    };
    // Half the gap around the whole area and half around each cell: the
    // same gap between photos as at the edge.
    let half = gap / 2.0;
    let (area_w, area_h) = ((width - gap).max(0.0), (height - gap).max(0.0));
    unit.into_iter()
        .map(|c| Cell {
            x: half + c.x * area_w + half,
            y: half + c.y * area_h + half,
            w: (c.w * area_w - gap).max(1.0),
            h: (c.h * area_h - gap).max(1.0),
        })
        .collect()
}

/// The size of the picture: `long_edge` on the long side, `aspect` = width / height.
pub fn canvas(aspect: f64, long_edge: u32) -> (u32, u32) {
    let long = f64::from(long_edge.clamp(256, 8192));
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect.clamp(0.2, 5.0) } else { 1.0 };
    if aspect >= 1.0 { (long as u32, (long / aspect).round() as u32) } else { ((long * aspect).round() as u32, long as u32) }
}

/// What the collage dialog chose.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollageOptions {
    pub layout: Layout,
    /// Width / height of the picture.
    pub aspect: f64,
    /// 0 to 0.05 of the short edge.
    pub gap: f64,
    /// `#rrggbb`.
    pub background: String,
    pub long_edge: u32,
}

/// `#rrggbb` as three values from 0 to 1; white if it is none.
pub fn rgb(colour: &str) -> (f64, f64, f64) {
    let hex = colour.trim().trim_start_matches('#');
    let part = |i: usize| hex.get(i..i + 2).and_then(|p| u8::from_str_radix(p, 16).ok());
    match (hex.len(), part(0), part(2), part(4)) {
        (6, Some(r), Some(g), Some(b)) => (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0),
        _ => (1.0, 1.0, 1.0),
    }
}

/// The name proposed in the save dialog: `Collage 2026-12-22.jpg`.
pub fn proposed_name(date: &str) -> String {
    format!("Collage {date}.jpg")
}

/// The JPEG of the collage.
pub fn render(paths: &[PathBuf], options: &CollageOptions) -> Result<Vec<u8>, ExportError> {
    if paths.len() < 2 || paths.len() > 9 {
        return Err(ExportError::Other);
    }
    if paths.iter().any(|p| !p.is_file()) {
        return Err(ExportError::NotFound);
    }
    let (width, height) = canvas(options.aspect, options.long_edge);
    let gap = options.gap.clamp(0.0, 0.05) * f64::from(width.min(height));
    let cells = cells(options.layout, paths.len(), f64::from(width), f64::from(height), gap.round());
    #[cfg(target_os = "macos")]
    {
        std::panic::catch_unwind(|| {
            crate::thumbs::macos::pooled(|| macos::draw(paths, &cells, width, height, rgb(&options.background)))
        })
            .unwrap_or(Err(ExportError::Unreadable))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cells;
        Err(ExportError::Unreadable)
    }
}

/// "Save…" in the collage dialog: the system's save dialog, starting in
/// the folder of the first photo, then the new file. None if cancelled.
#[tauri::command]
pub async fn save_collage(
    app: tauri::AppHandle,
    paths: Vec<String>,
    options: CollageOptions,
    date: String,
    title: String,
) -> Result<Option<String>, ExportError> {
    use tauri_plugin_dialog::DialogExt;
    crate::blocking(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let dir = paths.first().and_then(|p| p.parent()).unwrap_or(Path::new("/")).to_path_buf();
        let picked = app
            .dialog()
            .file()
            .set_title(title)
            .set_directory(&dir)
            .set_file_name(proposed_name(&date))
            .add_filter("JPEG", &["jpg", "jpeg"])
            .blocking_save_file();
        let Some(target) = picked.and_then(|p| p.into_path().ok()) else {
            return Ok(None);
        };
        if target.exists() {
            return Err(ExportError::Exists);
        }
        let bytes = render(&paths, &options)?;
        let file = super::export::write_new_file(&target, &bytes)?;
        super::export::reindex(&app, &file);
        Ok(Some(file.to_string_lossy().into_owned()))
    })
    .await
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;

    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        kCGColorSpaceSRGB, CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage,
        CGImageAlphaInfo, CGInterpolationQuality,
    };

    use super::{Cell, ExportError};
    use crate::edit::{macos as render, recipe_of};

    /// The long edge to decode a photo of aspect `ratio` at, so that it
    /// covers a `w` × `h` cell.
    fn cover_edge(ratio: f64, w: f64, h: f64) -> u32 {
        let edge = if ratio >= 1.0 { w.max(h * ratio) } else { h.max(w / ratio) };
        edge.ceil().clamp(16.0, 16384.0) as u32
    }

    pub fn draw(paths: &[PathBuf], cells: &[Cell], width: u32, height: u32, rgb: (f64, f64, f64)) -> Result<Vec<u8>, ExportError> {
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB })).ok_or(ExportError::Unreadable)?;
        // SAFETY: Core Graphics owns the pixels (null data); 4 bytes a pixel.
        let context = unsafe {
            CGBitmapContextCreate(
                std::ptr::null_mut(),
                width as usize,
                height as usize,
                8,
                0,
                Some(&space),
                CGImageAlphaInfo::NoneSkipLast.0,
            )
        }
        .ok_or(ExportError::Unreadable)?;
        let c = Some(&*context);
        let (w, h) = (f64::from(width), f64::from(height));
        CGContext::set_interpolation_quality(c, CGInterpolationQuality::High);
        CGContext::set_rgb_fill_color(c, rgb.0, rgb.1, rgb.2, 1.0);
        CGContext::fill_rect(c, CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w, height: h } });
        for (path, cell) in paths.iter().zip(cells) {
            let recipe = recipe_of(path).unwrap_or_default();
            // A small look first for the shape after the edit, then just
            // the size the cell needs.
            let shape = render::rendered(path, &recipe, Some(64)).map_err(|_| ExportError::Unreadable)?;
            let ratio = CGImage::width(Some(&shape)) as f64 / (CGImage::height(Some(&shape)).max(1)) as f64;
            let image = render::rendered(path, &recipe, Some(cover_edge(ratio, cell.w, cell.h)))
                .map_err(|_| ExportError::Unreadable)?;
            let (iw, ih) = (CGImage::width(Some(&image)) as f64, CGImage::height(Some(&image)) as f64);
            let scale = (cell.w / iw).max(cell.h / ih);
            let (dw, dh) = (iw * scale, ih * scale);
            // Core Graphics counts from the bottom.
            let bottom = h - cell.y - cell.h;
            let box_rect = CGRect { origin: CGPoint { x: cell.x, y: bottom }, size: CGSize { width: cell.w, height: cell.h } };
            let draw_rect = CGRect {
                origin: CGPoint { x: cell.x + (cell.w - dw) / 2.0, y: bottom + (cell.h - dh) / 2.0 },
                size: CGSize { width: dw, height: dh },
            };
            CGContext::save_g_state(c);
            CGContext::clip_to_rect(c, box_rect);
            CGContext::draw_image(c, draw_rect, Some(&image));
            CGContext::restore_g_state(c);
        }
        let image = CGBitmapContextCreateImage(c).ok_or(ExportError::Unreadable)?;
        crate::thumbs::macos::jpeg(&image, 0.92).map_err(|_| ExportError::Unreadable)
    }

    #[cfg(test)]
    mod tests {
        use super::cover_edge;

        #[test]
        fn decodes_just_enough_to_cover_the_cell() {
            // A 3:2 photo in a square cell of 100: its short side must be 100.
            assert_eq!(cover_edge(1.5, 100.0, 100.0), 150);
            // A 2:3 photo in a wide cell.
            assert_eq!(cover_edge(2.0 / 3.0, 300.0, 100.0), 450);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rounded(cells: &[Cell]) -> Vec<[i64; 4]> {
        cells.iter().map(|c| [c.x, c.y, c.w, c.h].map(|v| v.round() as i64)).collect()
    }

    #[test]
    fn the_same_gap_between_photos_as_at_the_edge() {
        // Kept equal to src/lib/edit/collage.test.ts.
        assert_eq!(rounded(&cells(Layout::Row, 2, 1000.0, 500.0, 20.0)), [[20, 20, 470, 460], [510, 20, 470, 460]]);
        assert_eq!(rounded(&cells(Layout::Column, 2, 1000.0, 500.0, 0.0)), [[0, 0, 1000, 250], [0, 250, 1000, 250]]);
    }

    #[test]
    fn a_grid_spreads_a_shorter_last_row() {
        assert_eq!(
            rounded(&cells(Layout::Grid, 5, 900.0, 600.0, 0.0)),
            [[0, 0, 300, 300], [300, 0, 300, 300], [600, 0, 300, 300], [0, 300, 450, 300], [450, 300, 450, 300]]
        );
    }

    #[test]
    fn one_large_photo_and_the_rest() {
        assert_eq!(
            rounded(&cells(Layout::BigLeft, 3, 1000.0, 1000.0, 0.0)),
            [[0, 0, 620, 1000], [620, 0, 380, 500], [620, 500, 380, 500]]
        );
        assert_eq!(rounded(&cells(Layout::BigTop, 2, 1000.0, 1000.0, 0.0)), [[0, 0, 1000, 500], [0, 500, 1000, 500]]);
    }

    #[test]
    fn a_mosaic_has_no_row_of_one() {
        assert_eq!(mosaic_rows(7), [2, 3, 2]);
        assert_eq!(mosaic_rows(5), [2, 3]);
        assert_eq!(mosaic_rows(4), [2, 2]);
        assert_eq!(mosaic_rows(3), [3]);
        assert_eq!(mosaic_rows(6), [2, 4]);
        assert_eq!(mosaic_rows(9), [2, 3, 2, 2]);
    }

    #[test]
    fn canvas_and_colours() {
        assert_eq!(canvas(1.0, 2048), (2048, 2048));
        assert_eq!(canvas(16.0 / 9.0, 2048), (2048, 1152));
        assert_eq!(canvas(4.0 / 5.0, 2048), (1638, 2048));
        assert_eq!(rgb("#ff8000"), (1.0, 128.0 / 255.0, 0.0));
        assert_eq!(rgb("nonsense"), (1.0, 1.0, 1.0));
        assert_eq!(proposed_name("2026-12-22"), "Collage 2026-12-22.jpg");
    }

    /// A look at real photos: `LK_COLLAGE=<dir> LK_COLLAGE_OUT=<file.jpg>
    /// cargo test collage_look -- --ignored`.
    #[test]
    #[ignore]
    fn collage_look() {
        let (Ok(dir), Ok(out)) = (std::env::var("LK_COLLAGE"), std::env::var("LK_COLLAGE_OUT")) else { return };
        let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("heic")))
            .collect();
        paths.sort();
        paths.truncate(7);
        let options =
            CollageOptions { layout: Layout::Mosaic, aspect: 3.0 / 2.0, gap: 0.02, background: "#ffffff".into(), long_edge: 2048 };
        std::fs::write(out, render(&paths, &options).unwrap()).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn draws_a_new_picture_of_the_chosen_size() {
        let dir = tempfile::tempdir().unwrap();
        let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/128x128.png");
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        std::fs::copy(&icon, &a).unwrap();
        std::fs::copy(&icon, &b).unwrap();
        let options =
            CollageOptions { layout: Layout::Row, aspect: 16.0 / 9.0, gap: 0.02, background: "#000000".into(), long_edge: 1024 };
        let bytes = render(&[a, b], &options).unwrap();
        let out = dir.path().join("c.jpg");
        std::fs::write(&out, &bytes).unwrap();
        let source = crate::thumbs::macos::open(&out).unwrap();
        let image = crate::thumbs::macos::decode(&source, None, true).unwrap();
        assert_eq!(
            (objc2_core_graphics::CGImage::width(Some(&image)), objc2_core_graphics::CGImage::height(Some(&image))),
            (1024, 576)
        );
        assert_eq!(render(&[dir.path().join("x.jpg")], &options), Err(ExportError::Other), "one photo is no collage");
    }
}
