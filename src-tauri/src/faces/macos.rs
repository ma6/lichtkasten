//! Faces on the Mac (#28): Vision finds them and rates how well each is
//! caught; a feature print of each face's own crop is what groups them.
//! Only reads the file; everything runs on the device.

use std::path::Path;

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNDetectFaceCaptureQualityRequest, VNElementType, VNGenerateImageFeaturePrintRequest, VNImageRequestHandler,
    VNRequest,
};

use super::{FoundFace, MIN_FACE};
use crate::cleanup::measure::unit;
use crate::thumbs::macos as io;

/// The size photos are looked at: a face of 4 % is still 50 px.
const SIZE: u32 = 1280;

/// The faces of a photo; None if it cannot be read.
pub fn faces_in(path: &Path) -> Option<Vec<FoundFace>> {
    let image = io::photo(path, SIZE).ok()?;
    Some(faces_of(&image))
}

pub fn faces_of(image: &CGImage) -> Vec<FoundFace> {
    let (width, height) = (CGImage::width(Some(image)) as f64, CGImage::height(Some(image)) as f64);
    let mut out = Vec::new();
    // SAFETY: plain Vision requests on images we hold; results are read
    // after performRequests returned, on this thread.
    unsafe {
        let handler =
            VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), image, &NSDictionary::new());
        let faces = VNDetectFaceCaptureQualityRequest::new();
        let requests: Vec<Retained<VNRequest>> = vec![Retained::into_super(Retained::into_super(faces.clone()))];
        if handler.performRequests_error(&NSArray::from_retained_slice(&requests)).is_err() {
            return out;
        }
        let Some(found) = faces.results() else { return out };
        for face in found.iter() {
            // Vision counts from the bottom left; we from the top left.
            let b = face.boundingBox();
            let (x, y, w, h) = (b.origin.x, 1.0 - b.origin.y - b.size.height, b.size.width, b.size.height);
            if h < MIN_FACE {
                continue;
            }
            let quality = face.faceCaptureQuality().map_or(0.0, |q| q.floatValue());
            // The face with some room around it, square, inside the photo.
            let side = (w * width).max(h * height) * 1.4;
            let (cx, cy) = ((x + w / 2.0) * width, (y + h / 2.0) * height);
            let left = (cx - side / 2.0).clamp(0.0, (width - side).max(0.0));
            let top = (cy - side / 2.0).clamp(0.0, (height - side).max(0.0));
            let crop = CGRect {
                origin: CGPoint { x: left, y: top },
                size: CGSize { width: side.min(width), height: side.min(height) },
            };
            let Some(cut) = CGImage::with_image_in_rect(Some(image), crop) else { continue };
            let Some(print) = print_of(&cut) else { continue };
            out.push(FoundFace { x, y, w, h, quality, print });
        }
    }
    out
}

/// The feature print of an image, as a unit vector.
fn print_of(image: &CGImage) -> Option<Vec<f32>> {
    // SAFETY: as above.
    unsafe {
        let handler =
            VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), image, &NSDictionary::new());
        let print = VNGenerateImageFeaturePrintRequest::new();
        let requests: Vec<Retained<VNRequest>> = vec![Retained::into_super(Retained::into_super(print.clone()))];
        handler.performRequests_error(&NSArray::from_retained_slice(&requests)).ok()?;
        let observation = print.results()?.firstObject()?;
        let bytes = observation.data().to_vec();
        let values: Vec<f32> = if observation.elementType() == VNElementType::Double {
            bytes.as_chunks::<8>().0.iter().map(|c| f64::from_ne_bytes(*c) as f32).collect()
        } else {
            bytes.as_chunks::<4>().0.iter().map(|c| f32::from_ne_bytes(*c)).collect()
        };
        Some(unit(values))
    }
}

/// Calibration: `LK_FACES=<dir> LK_FACES_OUT=<dir> [LK_FACES_MAX=600] [LK_FACES_T=0.5]
/// cargo test --release face_sheets -- --ignored --nocapture` finds the
/// faces in photos below `LK_FACES` (only reads them), groups them and
/// writes one contact sheet per large group.
#[cfg(test)]
#[test]
#[ignore]
fn face_sheets() {
    use objc2_core_graphics::{CGBitmapContextCreate, CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImageAlphaInfo};
    let (Ok(dir), Ok(out)) = (std::env::var("LK_FACES"), std::env::var("LK_FACES_OUT")) else { return };
    let max: usize = std::env::var("LK_FACES_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    let threshold: f32 = std::env::var("LK_FACES_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
    let mut photos = Vec::new();
    for folder in crate::index::folders_below(Path::new(&dir)) {
        let Ok(read) = std::fs::read_dir(&folder) else { continue };
        let mut names: Vec<_> = read.flatten().map(|e| e.path()).collect();
        names.sort();
        photos.extend(names.into_iter().filter(|p| {
            p.file_name().and_then(|n| n.to_str()).and_then(crate::folder::kind_of).is_some_and(|k| !k.is_video())
        }));
    }
    // Spread over the whole folder.
    let step = (photos.len() / max.max(1)).max(1);
    let photos: Vec<_> = photos.into_iter().step_by(step).take(max).collect();
    let start = std::time::Instant::now();
    let mut faces: Vec<(std::path::PathBuf, FoundFace)> = Vec::new();
    for path in &photos {
        for face in faces_in(path).unwrap_or_default() {
            faces.push((path.clone(), face));
        }
    }
    println!("{} photos, {} faces in {:?}", photos.len(), faces.len(), start.elapsed());
    let good: Vec<usize> = (0..faces.len()).filter(|&i| faces[i].1.quality >= 0.3).collect();
    let prints: Vec<&[f32]> = good.iter().map(|&i| faces[i].1.print.as_slice()).collect();
    let qualities: Vec<f32> = good.iter().map(|&i| faces[i].1.quality).collect();
    let found = super::groups(&prints, &qualities, threshold);
    println!("{} good faces, {} groups, sizes {:?}", good.len(), found.len(), found.iter().take(20).map(Vec::len).collect::<Vec<_>>());
    std::fs::create_dir_all(&out).unwrap();
    // One row per group, its first faces; groups of one left out.
    const CELL: usize = 64;
    const COLS: usize = 14;
    let rows: Vec<&Vec<usize>> = found.iter().filter(|g| g.len() > 1).take(40).collect();
    let (w, h) = (COLS * CELL, rows.len().max(1) * CELL);
    let space = CGColorSpace::new_device_rgb().unwrap();
    let context = unsafe {
        CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, Some(&space), CGImageAlphaInfo::NoneSkipLast.0)
    }
    .unwrap();
    for (row, group) in rows.iter().enumerate() {
        for (col, &g) in group.iter().take(COLS).enumerate() {
            let (path, face) = &faces[good[g]];
            let Ok(image) = io::photo(path, SIZE) else { continue };
            let (iw, ih) = (CGImage::width(Some(&image)) as f64, CGImage::height(Some(&image)) as f64);
            let crop = CGRect {
                origin: CGPoint { x: face.x * iw, y: face.y * ih },
                size: CGSize { width: face.w * iw, height: face.h * ih },
            };
            let Some(cut) = CGImage::with_image_in_rect(Some(&image), crop) else { continue };
            let rect = CGRect {
                origin: CGPoint { x: (col * CELL) as f64, y: (h - (row + 1) * CELL) as f64 },
                size: CGSize { width: CELL as f64, height: CELL as f64 },
            };
            CGContext::draw_image(Some(&context), rect, Some(&cut));
        }
    }
    let sheet = CGBitmapContextCreateImage(Some(&context)).unwrap();
    std::fs::write(Path::new(&out).join(format!("groups-{threshold}.jpg")), io::jpeg(&sheet, 0.8).unwrap()).unwrap();
}
