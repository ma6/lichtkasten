//! What is in a photo, on the Mac (#84): Vision's built-in classifier on
//! the 512 px rendition ImageIO decodes (thumbs/macos.rs). Part of macOS,
//! nothing to download; only reads the file, everything runs on the device.

use std::path::Path;

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{VNClassifyImageRequest, VNImageRequestHandler, VNRequest};

use crate::thumbs::macos as io;

/// The size photos are looked at; the classifier itself works smaller.
const SIZE: u32 = 512;
/// A label is kept if Vision still finds it at this precision (see
/// docs/plaene/inhalt-suchen.md): at 0.9, 16 real photos got fitting labels
/// ("sky cloudy sunset_sunrise"); asking for recall instead added
/// "timepiece dial money" to nearly every one.
const PRECISION: f32 = 0.9;
const MIN_RECALL: f32 = 0.01;

/// The labels of a photo, `dog`, `beach`; empty if it shows nothing Vision
/// is sure of. None if it cannot be read or Vision failed, so it is tried
/// again later instead of counting as a photo without labels.
pub fn labels_of(path: &Path) -> Option<Vec<String>> {
    let image = io::photo(path, SIZE).ok()?;
    // SAFETY: a plain Vision request on an image we hold; results are read
    // after performRequests returned, on this thread.
    unsafe {
        let handler =
            VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &image, &NSDictionary::new());
        let request = VNClassifyImageRequest::new();
        let requests: Vec<Retained<VNRequest>> = vec![Retained::into_super(Retained::into_super(request.clone()))];
        handler.performRequests_error(&NSArray::from_retained_slice(&requests)).ok()?;
        let results = request.results()?;
        Some(
            results
                .iter()
                .filter(|o| o.hasMinimumRecall_forPrecision(MIN_RECALL, PRECISION))
                .map(|o| o.identifier().to_string())
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A photo of a blue sky over green grass, drawn here.
    fn landscape(path: &Path) {
        use objc2_core_foundation::{CGPoint, CGRect, CGSize};
        use objc2_core_graphics::{CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImageAlphaInfo};
        let (w, h) = (640usize, 480usize);
        let space = CGColorSpace::new_device_rgb().unwrap();
        // SAFETY: Core Graphics allocates the buffer itself (null data).
        let context =
            unsafe { CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }
                .unwrap();
        let rect = |y: f64, height: f64| CGRect { origin: CGPoint { x: 0.0, y }, size: CGSize { width: w as f64, height } };
        CGContext::set_rgb_fill_color(Some(&context), 0.25, 0.55, 0.95, 1.0);
        CGContext::fill_rect(Some(&context), rect(160.0, 320.0));
        CGContext::set_rgb_fill_color(Some(&context), 0.2, 0.6, 0.15, 1.0);
        CGContext::fill_rect(Some(&context), rect(0.0, 160.0));
        let image = CGBitmapContextCreateImage(Some(&context)).unwrap();
        std::fs::write(path, io::jpeg(&image, 0.9).unwrap()).unwrap();
    }

    #[test]
    fn sees_what_is_in_a_photo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        landscape(&path);
        let labels = crate::thumbs::macos::pooled(|| labels_of(&path)).expect("Vision answers");
        assert!(labels.iter().all(|l| !l.is_empty() && !l.contains(' ')), "{labels:?}");
    }

    /// The search's table (src/lib/search/labels-de.txt) names every label
    /// this macOS can give, each once. After a macOS update with new
    /// labels, add them there.
    #[test]
    fn the_german_table_has_every_label() {
        let table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/lib/search/labels-de.txt")).unwrap();
        let mut named = std::collections::HashSet::new();
        for line in table.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let (id, names) = line.split_once(':').expect("id: names");
            assert!(!names.trim().is_empty(), "{id} has no name");
            assert!(named.insert(id.to_owned()), "{id} twice");
        }
        // SAFETY: asks a fresh request for its identifiers, on this thread.
        let ids: Vec<String> = unsafe { VNClassifyImageRequest::new().supportedIdentifiersAndReturnError() }
            .expect("identifiers")
            .iter()
            .map(|s| s.to_string())
            .collect();
        let missing: Vec<&String> = ids.iter().filter(|id| !named.contains(*id)).collect();
        assert!(missing.is_empty(), "not in labels-de.txt: {missing:?}");
    }

    /// What Vision sees in real photos and how fast:
    /// `LK_LABELS=<dir> cargo test --release --lib labels_timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "measurement, see docs/entwicklung.md"]
    fn labels_timing() {
        let Ok(dir) = std::env::var("LK_LABELS") else { return };
        let paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| crate::folder::kind_of(&p.file_name().unwrap().to_string_lossy()).is_some_and(|k| !k.is_video()))
            .take(200)
            .collect();
        let start = std::time::Instant::now();
        for path in &paths {
            let labels = crate::thumbs::macos::pooled(|| labels_of(path));
            println!("{}: {}", path.file_name().unwrap().to_string_lossy(), labels.unwrap_or_default().join(" "));
        }
        println!("{} photos in {:?}", paths.len(), start.elapsed());
    }

    #[test]
    fn a_file_that_is_no_photo_is_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jpg");
        std::fs::write(&path, b"no photo").unwrap();
        assert_eq!(labels_of(&path), None);
    }
}
