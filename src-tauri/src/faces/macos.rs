//! Faces on the Mac (#28, #50): Vision finds them, their landmarks and
//! how well each is caught; each face is set straight on its eyes, nose and
//! mouth (align.rs) and the face model (model.rs) gives the print that
//! groups them. Only reads the file; everything runs on the device.

use std::path::Path;

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNDetectFaceCaptureQualityRequest, VNDetectFaceLandmarksRequest, VNFaceLandmarkRegion2D, VNFaceObservation,
    VNFaceObservationAccepting, VNImageRequestHandler, VNRequest,
};

use super::{align, model, FoundFace, MIN_FACE};
use crate::thumbs::macos as io;

/// The size photos are looked at: a face of 4 % is still 50 px.
const SIZE: u32 = 1280;

/// The faces of a photo (none if it cannot be read); None if the face
/// model failed, so the photo is looked at again later instead of counting
/// as one without faces.
pub fn faces_in(path: &Path) -> Option<Vec<FoundFace>> {
    let Ok(image) = io::photo(path, SIZE) else { return Some(Vec::new()) };
    faces_of(&image)
}

/// The image as RGBA bytes, rows from the top.
fn rgba(image: &CGImage) -> Option<(Vec<u8>, usize, usize)> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if width == 0 || height == 0 {
        return None;
    }
    let mut pixels = vec![0u8; width * height * 4];
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: the buffer holds `height` rows of `4 · width` bytes and
    // outlives the context, which is dropped before the buffer is used.
    let context = unsafe {
        CGBitmapContextCreate(pixels.as_mut_ptr().cast(), width, height, 8, width * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0)
    }?;
    let rect = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: width as f64, height: height as f64 } };
    CGContext::draw_image(Some(&context), rect, Some(image));
    drop(context);
    Some((pixels, width, height))
}

/// The points of a landmark region in pixels from the top left.
///
/// # Safety
/// `region` must come from a finished Vision request.
unsafe fn points(region: &VNFaceLandmarkRegion2D, width: f64, height: f64) -> Vec<(f64, f64)> {
    let count = unsafe { region.pointCount() };
    if count == 0 {
        return Vec::new();
    }
    let first = unsafe { region.pointsInImageOfSize(CGSize { width, height }) };
    // SAFETY: Vision gives `count` points there, alive with the region.
    let list = unsafe { std::slice::from_raw_parts(first.as_ptr(), count) };
    list.iter().map(|p| (p.x, height - p.y)).collect()
}

/// The five points align.rs wants: eyes, nose tip, mouth corners, each
/// pair left to right as seen in the image.
///
/// # Safety
/// `face` must come from a finished landmarks request.
unsafe fn five(face: &VNFaceObservation, width: f64, height: f64) -> Option<[(f64, f64); 5]> {
    unsafe {
        let marks = face.landmarks()?;
        let one = |r: Option<Retained<VNFaceLandmarkRegion2D>>| r.and_then(|r| points(&r, width, height).first().copied());
        let (e1, e2) = (one(marks.leftPupil())?, one(marks.rightPupil())?);
        let (left_eye, right_eye) = if e1.0 <= e2.0 { (e1, e2) } else { (e2, e1) };
        // The nose tip: the lowest point of the crest down its middle.
        let crest = marks.noseCrest()?;
        let crest = points(&crest, width, height);
        let nose = crest.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        let lips = marks.outerLips()?;
        let lips = points(&lips, width, height);
        let left_mouth = *lips.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        let right_mouth = *lips.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        Some([left_eye, right_eye, nose, left_mouth, right_mouth])
    }
}

pub fn faces_of(image: &CGImage) -> Option<Vec<FoundFace>> {
    let mut out = Vec::new();
    each_face(image, |face, _| out.push(face)).then_some(out)
}

/// Every face of an image with its aligned pixels (for the calibration
/// sheets). False if the face model failed on one.
fn each_face(image: &CGImage, mut found_one: impl FnMut(FoundFace, &[f32])) -> bool {
    let Some((pixels, pw, ph)) = rgba(image) else { return true };
    let (width, height) = (pw as f64, ph as f64);
    // SAFETY: plain Vision requests on images we hold; results are read
    // after performRequests returned, on this thread.
    unsafe {
        let handler =
            VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), image, &NSDictionary::new());
        let landmarks = VNDetectFaceLandmarksRequest::new();
        let requests: Vec<Retained<VNRequest>> = vec![Retained::into_super(Retained::into_super(landmarks.clone()))];
        if handler.performRequests_error(&NSArray::from_retained_slice(&requests)).is_err() {
            return true;
        }
        let Some(found) = landmarks.results() else { return true };
        let found: Vec<Retained<VNFaceObservation>> = found.iter().collect();
        if found.is_empty() {
            return true;
        }
        // How well each is caught, for the same faces.
        let quality = VNDetectFaceCaptureQualityRequest::new();
        quality.setInputFaceObservations(Some(&NSArray::from_retained_slice(&found)));
        let requests: Vec<Retained<VNRequest>> = vec![Retained::into_super(Retained::into_super(quality.clone()))];
        let rated: Vec<Retained<VNFaceObservation>> = if handler.performRequests_error(&NSArray::from_retained_slice(&requests)).is_ok() {
            quality.results().map(|r| r.iter().collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        for face in &found {
            // Vision counts from the bottom left; we from the top left.
            let b = face.boundingBox();
            let (x, y, w, h) = (b.origin.x, 1.0 - b.origin.y - b.size.height, b.size.width, b.size.height);
            if h < MIN_FACE {
                continue;
            }
            let same = |o: &&Retained<VNFaceObservation>| {
                let r = o.boundingBox();
                (r.origin.x - b.origin.x).abs() < 1e-3 && (r.origin.y - b.origin.y).abs() < 1e-3
            };
            let quality = rated.iter().find(same).and_then(|o| o.faceCaptureQuality()).map_or(0.0, |q| q.floatValue());
            // Too far turned for eyes, nose and mouth: no print.
            let Some(five) = five(face, width, height) else { continue };
            let Some(aligned) = align::aligned(&pixels, pw, ph, &five) else { continue };
            let Some(print) = model::print(&aligned) else { return false };
            found_one(FoundFace { x, y, w, h, quality, print }, &aligned);
        }
    }
    true
}

/// Calibration: `LK_FACES=<dir> LK_FACES_OUT=<dir> [LK_FACES_MAX=600] [LK_FACES_T=0.5]
/// cargo test --release face_sheets -- --ignored --nocapture` finds the
/// faces in photos below `LK_FACES` (only reads them), groups them and
/// writes one contact sheet per large group.
#[cfg(test)]
#[test]
#[ignore]
fn face_sheets() {
    use objc2_core_graphics::CGBitmapContextCreateImage;
    let (Ok(dir), Ok(out)) = (std::env::var("LK_FACES"), std::env::var("LK_FACES_OUT")) else { return };
    let max: usize = std::env::var("LK_FACES_MAX").ok().and_then(|v| v.parse().ok()).unwrap_or(600);
    let threshold: f32 = std::env::var("LK_FACES_T").ok().and_then(|v| v.parse().ok()).unwrap_or(super::SAME_PERSON);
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
    let mut aligned: Vec<Vec<f32>> = Vec::new();
    for path in &photos {
        let Ok(image) = io::photo(path, SIZE) else { continue };
        each_face(&image, |face, pixels| {
            faces.push((path.clone(), face));
            if aligned.len() < 48 {
                aligned.push(pixels.to_vec());
            }
        });
    }
    // The first aligned faces as the model sees them, 8 a row (PPM).
    {
        let side = align::SIDE;
        let (cols, rows) = (8, aligned.len().div_ceil(8).max(1));
        let (w, h) = (cols * side, rows * side);
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        let mut body = vec![0u8; w * h * 3];
        for (k, face) in aligned.iter().enumerate() {
            let (ox, oy) = ((k % cols) * side, (k / cols) * side);
            for v in 0..side {
                for u in 0..side {
                    for c in 0..3 {
                        body[((oy + v) * w + ox + u) * 3 + c] = face[c * side * side + v * side + u] as u8;
                    }
                }
            }
        }
        ppm.extend(body);
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(Path::new(&out).join("aligned.ppm"), ppm).unwrap();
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

/// Calibration with your names (#50): `LK_INDEX=<copy of index.sqlite>
/// LK_FACES_OUT=<dir> cargo test --release named_sheets -- --ignored --nocapture`.
/// For each named person: how near the faces without a name come, by how
/// well they are caught, and a sheet per person of those just inside and
/// just outside SAME_PERSON (only reads).
#[cfg(test)]
#[test]
#[ignore]
fn named_sheets() {
    use objc2_core_graphics::CGBitmapContextCreateImage;
    use std::collections::HashMap;
    use std::path::PathBuf;
    let (Ok(db), Ok(out)) = (std::env::var("LK_INDEX"), std::env::var("LK_FACES_OUT")) else { return };
    let index = crate::index::Index::open(Path::new(&db));
    let all = [PathBuf::from("/")];
    let faces = super::store::faces_under(&index, &all);
    let regions = index.regions_under(&all);
    let mut by_path: HashMap<&PathBuf, Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        by_path.entry(&f.path).or_default().push(i);
    }
    let mut label: Vec<Option<String>> = vec![None; faces.len()];
    for (path, list) in &regions {
        for r in list {
            if let Some(&i) = by_path.get(path).and_then(|ids| {
                ids.iter().find(|&&i| {
                    let f = &faces[i];
                    label[i].is_none()
                        && crate::sidecar::overlap(super::people::centre(f.x, f.y, f.w, f.h), (r.x, r.y, r.w, r.h)) >= crate::sidecar::SAME_FACE
                })
            }) {
                label[i] = Some(r.name.clone());
            }
        }
    }
    let mut names: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, l) in label.iter().enumerate() {
        if let Some(n) = l {
            names.entry(n.clone()).or_default().push(i);
        }
    }
    println!("{} faces, {} named", faces.len(), label.iter().flatten().count());
    std::fs::create_dir_all(&out).unwrap();
    for (name, ids) in &names {
        if ids.len() < 5 {
            continue;
        }
        let prints: Vec<&[f32]> = ids.iter().map(|&i| faces[i].print.as_slice()).collect();
        let parts = super::people::parts(&prints);
        let q: Vec<f32> = ids.iter().map(|&i| faces[i].quality).collect();
        let mut near: Vec<(f32, usize)> = (0..faces.len())
            .filter(|&i| label[i].is_none())
            .map(|i| (super::people::nearest(&parts, &faces[i].print), i))
            .filter(|(d, _)| *d < 1.3)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let count = |lo: f32, hi: f32, qlo: f32, qhi: f32| {
            near.iter().filter(|(d, i)| *d >= lo && *d < hi && faces[*i].quality >= qlo && faces[*i].quality < qhi).count()
        };
        println!(
            "{name}: {} named (quality min {:.2}), {} parts; unnamed d<1.05: q<0.2 {} · 0.2–0.35 {} · ≥0.35 {}; 1.05–1.15: {} · {} · {}; 1.15–1.3: {} · {} · {}",
            ids.len(),
            q.iter().cloned().fold(1.0, f32::min),
            parts.len(),
            count(0.0, 1.05, 0.0, 0.2), count(0.0, 1.05, 0.2, 0.35), count(0.0, 1.05, 0.35, 2.0),
            count(1.05, 1.15, 0.0, 0.2), count(1.05, 1.15, 0.2, 0.35), count(1.05, 1.15, 0.35, 2.0),
            count(1.15, 1.3, 0.0, 0.2), count(1.15, 1.3, 0.2, 0.35), count(1.15, 1.3, 0.35, 2.0),
        );
        // Rows: low quality inside, 1.05–1.15, 1.15–1.3 (14 each, nearest first).
        const CELL: usize = 64;
        const COLS: usize = 14;
        let pick = |lo: f32, hi: f32, qhi: f32| -> Vec<usize> {
            near.iter().filter(|(d, i)| *d >= lo && *d < hi && faces[*i].quality < qhi).map(|(_, i)| *i).take(COLS * 2).collect()
        };
        let rows: Vec<Vec<usize>> = vec![ids.iter().copied().take(COLS).collect(), pick(0.0, 1.05, 0.35), pick(1.05, 1.15, 2.0), pick(1.15, 1.3, 2.0)];
        let lines: Vec<Vec<usize>> = rows.iter().flat_map(|r| r.chunks(COLS).map(|c| c.to_vec()).collect::<Vec<_>>()).collect();
        let (w, h) = (COLS * CELL, lines.len().max(1) * CELL);
        let space = CGColorSpace::new_device_rgb().unwrap();
        let context = unsafe {
            CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, 0, Some(&space), CGImageAlphaInfo::NoneSkipLast.0)
        }
        .unwrap();
        for (row, line) in lines.iter().enumerate() {
            for (col, &i) in line.iter().enumerate() {
                let f = &faces[i];
                let Ok(image) = io::photo(&f.path, SIZE) else { continue };
                let (iw, ih) = (CGImage::width(Some(&image)) as f64, CGImage::height(Some(&image)) as f64);
                let crop = CGRect { origin: CGPoint { x: f.x * iw, y: f.y * ih }, size: CGSize { width: f.w * iw, height: f.h * ih } };
                let Some(cut) = CGImage::with_image_in_rect(Some(&image), crop) else { continue };
                let rect = CGRect {
                    origin: CGPoint { x: (col * CELL) as f64, y: (h - (row + 1) * CELL) as f64 },
                    size: CGSize { width: CELL as f64, height: CELL as f64 },
                };
                CGContext::draw_image(Some(&context), rect, Some(&cut));
            }
        }
        let sheet = CGBitmapContextCreateImage(Some(&context)).unwrap();
        std::fs::write(Path::new(&out).join(format!("named-{name}.jpg")), io::jpeg(&sheet, 0.8).unwrap()).unwrap();
    }
}
