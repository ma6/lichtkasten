//! Measuring a photo for "Tidy Up" on the Mac: grey pixels from the 512 px
//! rendition ImageIO decodes (thumbs/macos.rs), Vision for the feature
//! print, the faces and, from macOS 15 on, the aesthetics score. Only reads
//! the file; everything runs on the device.

use std::path::Path;

use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::AnyThread;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{
    VNCalculateImageAestheticsScoresRequest, VNDetectFaceCaptureQualityRequest, VNElementType,
    VNGenerateImageFeaturePrintRequest, VNImageRequestHandler, VNRequest,
};

use super::measure::{measure_gray, unit, Analysis};
use crate::thumbs::macos as io;

/// The size photos are measured at: enough for sharpness, quick to decode.
const SIZE: u32 = 512;

pub fn analyze(path: &Path) -> Option<Analysis> {
    let image = io::photo(path, SIZE).ok()?;
    let (pixels, width, height) = gray(&image)?;
    let mut analysis = measure_gray(&pixels, width, height);
    vision(&image, &mut analysis);
    Some(analysis)
}

/// The image as one grey byte a pixel.
fn gray(image: &CGImage) -> Option<(Vec<u8>, usize, usize)> {
    let (width, height) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if width == 0 || height == 0 {
        return None;
    }
    let mut pixels = vec![0u8; width * height];
    let space = CGColorSpace::new_device_gray()?;
    // SAFETY: the buffer holds `height` rows of `width` bytes and outlives
    // the context, which is dropped before the buffer is used.
    let context = unsafe {
        CGBitmapContextCreate(pixels.as_mut_ptr().cast(), width, height, 8, width, Some(&space), CGImageAlphaInfo::None.0)
    }?;
    let rect = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: width as f64, height: height as f64 } };
    // Transparent parts count as white, as they show on a page.
    CGContext::set_gray_fill_color(Some(&context), 1.0, 1.0);
    CGContext::fill_rect(Some(&context), rect);
    CGContext::draw_image(Some(&context), rect, Some(image));
    drop(context);
    Some((pixels, width, height))
}

/// Feature print, faces and aesthetics; what Vision cannot tell stays empty.
fn vision(image: &CGImage, analysis: &mut Analysis) {
    // SAFETY: plain Vision requests on an image we hold; results are read
    // after performRequests returned, on this thread.
    unsafe {
        let handler =
            VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), image, &NSDictionary::new());
        let print = VNGenerateImageFeaturePrintRequest::new();
        let faces = VNDetectFaceCaptureQualityRequest::new();
        let mut requests: Vec<Retained<VNRequest>> =
            vec![Retained::into_super(Retained::into_super(print.clone())), Retained::into_super(Retained::into_super(faces.clone()))];
        // From macOS 15 on; the class is missing before.
        let aesthetics = AnyClass::get(c"VNCalculateImageAestheticsScoresRequest")
            .map(|_| VNCalculateImageAestheticsScoresRequest::new());
        if let Some(request) = &aesthetics {
            requests.push(Retained::into_super(Retained::into_super(request.clone())));
        }
        // A failed request leaves its results empty; the others still count.
        let _ = handler.performRequests_error(&NSArray::from_retained_slice(&requests));

        if let Some(observation) = print.results().and_then(|r| r.firstObject()) {
            let bytes = observation.data().to_vec();
            let values: Vec<f32> = if observation.elementType() == VNElementType::Double {
                bytes.as_chunks::<8>().0.iter().map(|c| f64::from_ne_bytes(*c) as f32).collect()
            } else {
                bytes.as_chunks::<4>().0.iter().map(|c| f32::from_ne_bytes(*c)).collect()
            };
            analysis.print = unit(values);
        }
        if let Some(found) = faces.results() {
            let qualities: Vec<f32> = found.iter().filter_map(|f| f.faceCaptureQuality()).map(|q| q.floatValue()).collect();
            if !qualities.is_empty() {
                analysis.faces = Some(qualities.iter().sum::<f32>() / qualities.len() as f32);
            }
        }
        if let Some(observation) = aesthetics.and_then(|r| r.results()).and_then(|r| r.firstObject()) {
            analysis.aesthetics = Some(observation.overallScore());
            analysis.utility = observation.isUtility();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::measure::{distance, flaw_of, SIMILAR};

    fn sips(dir: &Path, name: &str, args: &[&str]) -> std::path::PathBuf {
        let path = dir.join(name);
        let status = std::process::Command::new("sips").args(args).arg("--out").arg(&path).output().unwrap().status;
        assert!(status.success());
        path
    }

    /// A test image with edges and colour (the template's old app icon),
    /// kept apart so a new app icon does not change the measurements.
    fn icon() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cleanup/testbild.png")
    }

    #[test]
    fn a_softer_copy_measures_less_sharp_and_alike() {
        let dir = tempfile::tempdir().unwrap();
        let sharp = sips(dir.path(), "sharp.jpg", &["-s", "format", "jpeg", icon().to_str().unwrap()]);
        // Down to 12 px and up again: all detail gone.
        let small = sips(dir.path(), "small.png", &["-Z", "12", icon().to_str().unwrap()]);
        let blurred = sips(dir.path(), "blurred.jpg", &["-s", "format", "jpeg", "-Z", "512", small.to_str().unwrap()]);
        let a = analyze(&sharp).expect("measured");
        let b = analyze(&blurred).expect("measured");
        assert!(a.sharpness > b.sharpness * 3.0, "{} vs {}", a.sharpness, b.sharpness);
        assert_eq!(flaw_of(&a), None, "{}", a.sharpness);
        assert!(!a.print.is_empty(), "Vision gives a feature print");
        let similar = distance(&a.print, &b.print).unwrap();
        assert!(similar < SIMILAR * 1.5, "the same picture, only softer: {similar}");
    }

    #[test]
    fn a_different_picture_is_not_similar() {
        let dir = tempfile::tempdir().unwrap();
        let photo = sips(dir.path(), "a.jpg", &["-s", "format", "jpeg", icon().to_str().unwrap()]);
        let turned = sips(dir.path(), "b.jpg", &["-s", "format", "jpeg", "-r", "180", "-f", "horizontal", icon().to_str().unwrap()]);
        let flat = sips(dir.path(), "c.jpg", &["-s", "format", "jpeg", "-Z", "4", icon().to_str().unwrap()]);
        let a = analyze(&photo).unwrap();
        let c = analyze(&flat).unwrap();
        let near = distance(&a.print, &analyze(&turned).unwrap().print).unwrap();
        let far = distance(&a.print, &c.print).unwrap();
        assert!(far > near, "{far} vs {near}");
    }
}

/// Calibration: `LK_MEASURE=<folder> cargo test print_measures -- --ignored --nocapture`
/// prints what each photo of the folder measures (only reads it).
#[cfg(test)]
#[test]
#[ignore]
fn print_measures() {
    let Ok(dir) = std::env::var("LK_MEASURE") else { return };
    let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut last: Option<Vec<f32>> = None;
    for path in paths {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if crate::folder::kind_of(&name).is_none_or(|k| k.is_video()) {
            continue;
        }
        let start = std::time::Instant::now();
        let Some(a) = analyze(&path) else { continue };
        let d = last.as_ref().and_then(|l| super::measure::distance(l, &a.print));
        println!(
            "{name:40} sharp {:8.1} mean {:5.1} dark {:4.2} bright {:4.2} faces {:?} aest {:?} util {} dprev {:?} {:?} {}ms",
            a.sharpness, a.brightness, a.dark, a.bright, a.faces, a.aesthetics, a.utility, d, super::measure::flaw_of(&a),
            start.elapsed().as_millis()
        );
        last = Some(a.print);
    }
}
