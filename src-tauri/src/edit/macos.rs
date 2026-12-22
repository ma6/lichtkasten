//! The recipe applied with Core Image. The photo is decoded upright by
//! ImageIO (thumbs/macos.rs) at the size the result needs, run through the
//! filters, turned and cropped, and written as a JPEG. Only reads the file.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use objc2::rc::Retained;
use objc2::Message;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{
    CFDictionary, CFMutableData, CFMutableDictionary, CFNumber, CFRetained, CFString, CFType, CGAffineTransform, CGPoint,
    CGRect, CGSize,
};
use objc2_core_graphics::CGImage;
use objc2_core_image::{
    kCIFormatRGBA8, kCIImageAutoAdjustEnhance, kCIImageAutoAdjustRedEye, kCIInputImageKey, CIContext, CIFilter,
    CIImage, CIVector,
};
use objc2_image_io::{
    kCGImageDestinationLossyCompressionQuality, kCGImagePropertyExifDictionary, kCGImagePropertyExifPixelXDimension,
    kCGImagePropertyExifPixelYDimension, kCGImagePropertyGPSDictionary, kCGImagePropertyOrientation,
    kCGImagePropertyPixelHeight, kCGImagePropertyPixelWidth, kCGImagePropertyTIFFDictionary,
    kCGImagePropertyTIFFOrientation, CGImageDestination,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObjectNSKeyValueCoding, NSString};

use super::{cover_scale, Recipe, Use};
use crate::thumbs::backend::ThumbError;
use crate::thumbs::macos as io;

/// One context for every render: it is thread-safe and costly to make.
fn context() -> &'static CIContext {
    static CONTEXT: OnceLock<Retained<CIContext>> = OnceLock::new();
    // SAFETY: a context with default options.
    CONTEXT.get_or_init(|| unsafe { CIContext::new() })
}

pub fn render(path: &Path, recipe: &Recipe, max_px: Option<u32>, purpose: Use) -> Result<Vec<u8>, ThumbError> {
    let need = max_px.map(|px| decode_size(recipe, px));
    let base = match (purpose, need) {
        (Use::Thumbnail, Some(need)) => io::photo(path, need)?,
        _ => io::decode(&*io::open(path)?, need, true).ok_or(ThumbError::Unreadable)?,
    };
    let image = apply(&base, recipe, max_px)?;
    let quality = if purpose == Use::Thumbnail { io::QUALITY } else { io::RENDITION_QUALITY };
    io::jpeg(&image, quality)
}

/// The whole photo with the recipe applied, upright, at most `max_px` on
/// its long edge (None: full size), for a new file (#24, #25).
pub fn rendered(path: &Path, recipe: &Recipe, max_px: Option<u32>) -> Result<CFRetained<CGImage>, ThumbError> {
    let source = io::open(path)?;
    if recipe.is_identity() {
        return io::decode(&source, max_px, true).ok_or(ThumbError::Unreadable);
    }
    let base = io::decode(&source, max_px.map(|px| decode_size(recipe, px)), true).ok_or(ThumbError::Unreadable)?;
    apply(&base, recipe, max_px)
}

/// The type of a photo as ImageIO names it (`public.jpeg`, `public.heic` …).
pub fn type_of(path: &Path) -> Option<String> {
    // SAFETY: a plain getter.
    unsafe { io::open(path).ok()?.r#type() }.map(|t| t.to_string())
}

/// Whether ImageIO can write files of this type.
pub fn can_write(uti: &str) -> bool {
    // SAFETY: an array of CFStrings.
    let types = unsafe { CGImageDestination::type_identifiers() };
    (0..types.count()).any(|i| {
        let item = unsafe { types.value_at_index(i).cast::<CFType>().as_ref() };
        item.and_then(|t| t.downcast_ref::<CFString>()).is_some_and(|t| t.to_string() == uti)
    })
}

/// `image` as a file of type `uti`, with the metadata of the original
/// (EXIF, IPTC, GPS unless `strip_location`), marked upright, since the
/// image is turned already.
pub fn encode(original: &Path, image: &CGImage, uti: &str, quality: f64, strip_location: bool) -> Result<Vec<u8>, ThumbError> {
    let data = CFMutableData::new(None, 0).ok_or(ThumbError::Unreadable)?;
    let kind = CFString::from_str(uti);
    // SAFETY (whole block): ImageIO calls with the documented key and
    // value types; every dictionary is a mutable copy we own.
    unsafe {
        let destination = CGImageDestination::with_data(&data, &kind, 1, None).ok_or(ThumbError::Unreadable)?;
        let source = io::open(original).ok();
        let props = source.as_ref().and_then(|s| s.properties_at_index(0, None));
        let props = CFMutableDictionary::new_copy(None, 0, props.as_deref()).ok_or(ThumbError::Unreadable)?;
        let set = |dict: &CFMutableDictionary, key: &CFString, value: &CFType| {
            CFMutableDictionary::set_value(Some(dict), (key as *const CFString).cast(), (value as *const CFType).cast());
        };
        let remove = |dict: &CFMutableDictionary, key: &CFString| {
            CFMutableDictionary::remove_value(Some(dict), (key as *const CFString).cast());
        };
        let up = CFNumber::new_i32(1);
        set(&props, kCGImagePropertyOrientation, &up);
        for key in [kCGImagePropertyPixelWidth, kCGImagePropertyPixelHeight] {
            remove(&props, key);
        }
        // Sub-dictionaries with values that would be wrong now.
        let sub = |key: &CFString| -> Option<CFRetained<CFMutableDictionary>> {
            let value = props.value((key as *const CFString).cast()).cast::<CFType>().as_ref()?;
            let dict = value.downcast_ref::<CFDictionary>()?;
            CFMutableDictionary::new_copy(None, 0, Some(dict))
        };
        if let Some(tiff) = sub(kCGImagePropertyTIFFDictionary) {
            set(&tiff, kCGImagePropertyTIFFOrientation, &up);
            set(&props, kCGImagePropertyTIFFDictionary, &tiff);
        }
        if let Some(exif) = sub(kCGImagePropertyExifDictionary) {
            remove(&exif, kCGImagePropertyExifPixelXDimension);
            remove(&exif, kCGImagePropertyExifPixelYDimension);
            set(&props, kCGImagePropertyExifDictionary, &exif);
        }
        if strip_location {
            remove(&props, kCGImagePropertyGPSDictionary);
        }
        let quality = CFNumber::new_f64(quality.clamp(0.0, 1.0));
        set(&props, kCGImageDestinationLossyCompressionQuality, &quality);
        destination.add_image(image, Some(props.as_opaque()));
        if !destination.finalize() {
            return Err(ThumbError::Unreadable);
        }
    }
    Ok(data.to_vec())
}

/// The long edge to decode so the cropped, straightened result still has
/// `max_px` on its long edge.
fn decode_size(recipe: &Recipe, max_px: u32) -> u32 {
    let (w, h) = recipe.kept();
    let zoom = cover_scale(4.0, 3.0, recipe.straighten);
    (f64::from(max_px) * zoom / w.min(h)).ceil().min(f64::from(u32::MAX)) as u32
}

/// The photo kept by the preview, decoded once per edit session.
struct Base {
    path: PathBuf,
    size: u32,
    image: CFRetained<CGImage>,
}

// SAFETY: a CGImage is immutable and may be used from any thread.
unsafe impl Send for Base {}

static PREVIEW: Mutex<Option<Base>> = Mutex::new(None);

pub fn preview(path: &Path, recipe: &Recipe, max_px: u32) -> Result<Vec<u8>, ThumbError> {
    let need = decode_size(recipe, max_px);
    let mut kept = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
    let fits = kept.as_ref().is_some_and(|b| b.path == path && b.size >= need);
    if !fits {
        let image = io::decode(&*io::open(path)?, Some(need), true).ok_or(ThumbError::Unreadable)?;
        *kept = Some(Base { path: path.to_path_buf(), size: need, image });
    }
    let base = CFRetained::clone(&kept.as_ref().expect("just set").image);
    drop(kept);
    let image = apply(&base, recipe, Some(max_px))?;
    io::jpeg(&image, io::QUALITY)
}

pub fn forget_preview() {
    *PREVIEW.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The recipe applied to an upright photo, at most `max_px` on its long
/// edge afterwards.
fn apply(base: &CGImage, recipe: &Recipe, max_px: Option<u32>) -> Result<CFRetained<CGImage>, ThumbError> {
    // SAFETY (whole function): Core Image calls with the parameter types
    // its filter reference documents; every image is retained.
    unsafe {
        let mut image = CIImage::imageWithCGImage(base);
        let extent = image.extent();
        let (w0, h0) = (extent.size.width, extent.size.height);

        for eye in &recipe.red_eyes {
            let centre = CIVector::vectorWithX_Y(eye.x * w0, (1.0 - eye.y) * h0);
            let radius = eye.r * w0.max(h0);
            image = fix_red_eye(&image, &centre, radius);
        }
        if recipe.red_eye_auto {
            image = auto_adjusted(&image, false, true);
        }
        if recipe.auto {
            image = auto_adjusted(&image, true, false);
        }
        if recipe.exposure != 0.0 {
            image = filtered(&image, "CIExposureAdjust", &[("inputEV", &number(recipe.exposure * 1.5))]);
        }
        if recipe.highlights < 0.0 || recipe.shadows != 0.0 {
            image = filtered(
                &image,
                "CIHighlightShadowAdjust",
                &[
                    ("inputHighlightAmount", &number(1.0 + recipe.highlights.min(0.0) * 0.8)),
                    ("inputShadowAmount", &number(recipe.shadows * 0.8)),
                ],
            );
        }
        if recipe.highlights > 0.0 {
            // Brighter highlights: lift the upper part of the tone curve.
            let lift = recipe.highlights * 0.12;
            let points: [(&str, Retained<CIVector>); 5] = [
                ("inputPoint0", CIVector::vectorWithX_Y(0.0, 0.0)),
                ("inputPoint1", CIVector::vectorWithX_Y(0.25, 0.25)),
                ("inputPoint2", CIVector::vectorWithX_Y(0.5, 0.5 + lift * 0.3)),
                ("inputPoint3", CIVector::vectorWithX_Y(0.75, 0.75 + lift)),
                ("inputPoint4", CIVector::vectorWithX_Y(1.0, 1.0)),
            ];
            let params: Vec<(&str, &AnyObject)> = points.iter().map(|(k, v)| (*k, &**v as &AnyObject)).collect();
            image = filtered(&image, "CIToneCurve", &params);
        }
        if recipe.contrast != 0.0 || recipe.saturation != 0.0 || recipe.mono {
            let saturation = if recipe.mono { 0.0 } else { 1.0 + recipe.saturation };
            image = filtered(
                &image,
                "CIColorControls",
                &[
                    ("inputContrast", &number(1.0 + recipe.contrast * 0.25)),
                    ("inputSaturation", &number(saturation)),
                    ("inputBrightness", &number(0.0)),
                ],
            );
        }
        if recipe.warmth != 0.0 {
            // A neutral higher than the target turns the picture warmer;
            // steps in mired, so both directions feel alike.
            let neutral = CIVector::vectorWithX_Y(1e6 / (1e6 / 6500.0 - recipe.warmth * 40.0), 0.0);
            let target = CIVector::vectorWithX_Y(6500.0, 0.0);
            image = filtered(&image, "CITemperatureAndTint", &[("inputNeutral", &neutral), ("inputTargetNeutral", &target)]);
        }
        if recipe.sepia > 0.0 {
            image = filtered(&image, "CISepiaTone", &[("inputIntensity", &number(recipe.sepia))]);
        }

        image = geometry(&image, recipe);

        let size = image.extent().size;
        let long_edge = size.width.max(size.height);
        if let Some(max_px) = max_px.map(f64::from).filter(|px| long_edge > *px) {
            let s = max_px / long_edge;
            image = image.imageByApplyingTransform_highQualityDownsample(scale(s), true);
            image = to_origin(&image);
        }
        if recipe.sharpen > 0.0 {
            let size = image.extent().size;
            let radius = (1.7 * size.width.max(size.height) / 3000.0).clamp(0.4, 2.5);
            image = filtered(
                &image,
                "CISharpenLuminance",
                &[("inputSharpness", &number(recipe.sharpen)), ("inputRadius", &number(radius))],
            )
            .imageByCroppingToRect(image.extent());
        }

        let mut rect = image.extent();
        rect.origin = CGPoint { x: rect.origin.x.round(), y: rect.origin.y.round() };
        rect.size = CGSize { width: rect.size.width.round().max(1.0), height: rect.size.height.round().max(1.0) };
        let space = CGImage::color_space(Some(base));
        let rendered = context()
            .createCGImage_fromRect_format_colorSpace(&image, rect, kCIFormatRGBA8, space.as_deref())
            .or_else(|| context().createCGImage_fromRect(&image, rect));
        rendered.map(|r| CFRetained::from(&*r)).ok_or(ThumbError::Unreadable)
    }
}

/// Quarter turns, straightening and crop.
unsafe fn geometry(image: &CIImage, recipe: &Recipe) -> Retained<CIImage> {
    let mut image = image.retain();
    // SAFETY: plain Core Image transforms.
    unsafe {
        if recipe.rotate != 0 {
            let extent = image.extent();
            let (w, h) = (extent.size.width, extent.size.height);
            // Clockwise on screen is clockwise in Core Image's y-up space
            // turned the other way round.
            let t = match recipe.rotate {
                90 => CGAffineTransform { a: 0.0, b: -1.0, c: 1.0, d: 0.0, tx: 0.0, ty: w },
                180 => CGAffineTransform { a: -1.0, b: 0.0, c: 0.0, d: -1.0, tx: w, ty: h },
                _ => CGAffineTransform { a: 0.0, b: 1.0, c: -1.0, d: 0.0, tx: h, ty: 0.0 },
            };
            image = to_origin(&image.imageByApplyingTransform(t));
        }
        let frame = image.extent();
        let (w, h) = (frame.size.width, frame.size.height);
        if recipe.straighten != 0.0 {
            let s = cover_scale(w, h, recipe.straighten);
            let (sin, cos) = (-recipe.straighten).to_radians().sin_cos();
            let (cx, cy) = (w / 2.0, h / 2.0);
            let (a, b, c, d) = (s * cos, s * sin, -s * sin, s * cos);
            let t = CGAffineTransform { a, b, c, d, tx: cx - (a * cx + c * cy), ty: cy - (b * cx + d * cy) };
            image = image.imageByClampingToExtent().imageByApplyingTransform(t).imageByCroppingToRect(frame);
        }
        if let Some(crop) = recipe.crop {
            let rect = CGRect {
                origin: CGPoint { x: crop.x * w, y: (1.0 - crop.y - crop.h) * h },
                size: CGSize { width: crop.w * w, height: crop.h * h },
            };
            image = to_origin(&image.imageByCroppingToRect(rect));
        }
    }
    image
}

/// Turns the red of a pupil grey within `radius` of `centre`, fading out
/// towards the edge so the iris around it stays as it is.
unsafe fn fix_red_eye(image: &CIImage, centre: &CIVector, radius: f64) -> Retained<CIImage> {
    // SAFETY: documented filter parameters.
    unsafe {
        let grey_red = CIVector::vectorWithX_Y_Z_W(0.1, 0.45, 0.45, 0.0);
        let corrected = filtered(image, "CIColorMatrix", &[("inputRVector", &grey_red)]);
        let mask = generated(
            "CIRadialGradient",
            &[("inputCenter", centre), ("inputRadius0", &number(radius * 0.6)), ("inputRadius1", &number(radius))],
        );
        let Some(mask) = mask else { return image.retain() };
        filtered(&corrected, "CIBlendWithMask", &[("inputBackgroundImage", image), ("inputMaskImage", &mask)])
            .imageByCroppingToRect(image.extent())
    }
}

/// Core Image's own suggestions for the photo: enhancement (tone curve,
/// vibrance, ...) or red-eye fixes found by face detection.
unsafe fn auto_adjusted(image: &CIImage, enhance: bool, red_eye: bool) -> Retained<CIImage> {
    // SAFETY: option keys from Core Image with boolean values; each filter
    // takes the image under kCIInputImageKey.
    unsafe {
        let keys = [kCIImageAutoAdjustEnhance, kCIImageAutoAdjustRedEye];
        let values = [NSNumber::new_bool(enhance), NSNumber::new_bool(red_eye)];
        let values: Vec<&NSNumber> = values.iter().map(|v| &**v).collect();
        let options = NSDictionary::from_slices(&keys, &values);
        let options: &NSDictionary<NSString, AnyObject> = &*((&*options as *const NSDictionary<NSString, NSNumber>).cast());
        let mut out = image.retain();
        // Without anything to suggest (no face for red eyes) Core Image
        // answers nil, which the generated binding does not allow for.
        let filters: Option<Retained<NSArray<CIFilter>>> =
            objc2::msg_send![image, autoAdjustmentFiltersWithOptions: options];
        for filter in filters.into_iter().flatten() {
            filter.setValue_forKey(Some(&out), kCIInputImageKey);
            if let Some(next) = filter.outputImage() {
                out = next;
            }
        }
        out
    }
}

unsafe fn filtered(image: &CIImage, name: &str, params: &[(&str, &AnyObject)]) -> Retained<CIImage> {
    let keys: Vec<Retained<NSString>> = params.iter().map(|(k, _)| NSString::from_str(k)).collect();
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&AnyObject> = params.iter().map(|(_, v)| *v).collect();
    let dict = NSDictionary::from_slices(&keys, &values);
    // SAFETY: the caller passes the filter's documented parameters.
    unsafe { image.imageByApplyingFilter_withInputParameters(&NSString::from_str(name), &dict) }
}

/// The output of a filter without an input image (a gradient).
unsafe fn generated(name: &str, params: &[(&str, &AnyObject)]) -> Option<Retained<CIImage>> {
    let keys: Vec<Retained<NSString>> = params.iter().map(|(k, _)| NSString::from_str(k)).collect();
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&AnyObject> = params.iter().map(|(_, v)| *v).collect();
    let dict = NSDictionary::from_slices(&keys, &values);
    // SAFETY: the caller passes the filter's documented parameters.
    unsafe { CIFilter::filterWithName_withInputParameters(&NSString::from_str(name), Some(&dict))?.outputImage() }
}

fn number(value: f64) -> Retained<NSNumber> {
    NSNumber::new_f64(value)
}

fn scale(s: f64) -> CGAffineTransform {
    CGAffineTransform { a: s, b: 0.0, c: 0.0, d: s, tx: 0.0, ty: 0.0 }
}

/// Moves the image so its extent starts at 0, 0.
unsafe fn to_origin(image: &CIImage) -> Retained<CIImage> {
    // SAFETY: a translation.
    unsafe {
        let origin = image.extent().origin;
        image.imageByApplyingTransform(CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: -origin.x, ty: -origin.y })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use objc2_core_foundation::CFData;
    use objc2_image_io::CGImageSource;

    use super::super::{Crop, Eye};
    use super::*;

    /// Width, height and the RGB of a few points of a JPEG (x, y from the
    /// top left, 0 to 1).
    fn look(jpeg: &[u8], points: &[(f64, f64)]) -> (usize, usize, Vec<[u8; 3]>) {
        let data = CFData::from_bytes(jpeg);
        let source = unsafe { CGImageSource::with_data(&data, None) }.unwrap();
        let image = unsafe { source.image_at_index(0, None) }.unwrap();
        let (w, h) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        // Draw into a known RGBA buffer through Core Image.
        let ci = unsafe { CIImage::imageWithCGImage(&image) };
        let mut pixels = vec![0u8; w * h * 4];
        let space = objc2_core_graphics::CGColorSpace::new_device_rgb();
        unsafe {
            context().render_toBitmap_rowBytes_bounds_format_colorSpace(
                &ci,
                std::ptr::NonNull::new(pixels.as_mut_ptr().cast()).unwrap(),
                (w * 4) as isize,
                ci.extent(),
                kCIFormatRGBA8,
                space.as_deref(),
            );
        }
        let colours = points
            .iter()
            .map(|(x, y)| {
                let px = ((x * w as f64) as usize).min(w - 1);
                let py = ((y * h as f64) as usize).min(h - 1);
                let i = (py * w + px) * 4;
                [pixels[i], pixels[i + 1], pixels[i + 2]]
            })
            .collect();
        (w, h, colours)
    }

    /// A 400×200 PNG: left half red, right half blue, made with sips from
    /// a PPM.
    fn two_halves(dir: &Path) -> PathBuf {
        let (w, h) = (400usize, 200usize);
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        for _ in 0..h {
            for x in 0..w {
                ppm.extend(if x < w / 2 { [220, 30, 30] } else { [30, 30, 220] });
            }
        }
        let ppm_path = dir.join("a.ppm");
        fs::write(&ppm_path, ppm).unwrap();
        let png = dir.join("a.png");
        let ok = std::process::Command::new("sips")
            .args(["-s", "format", "png"])
            .arg(&ppm_path)
            .arg("--out")
            .arg(&png)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "sips makes the test photo");
        png
    }

    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) < 40)
    }

    #[test]
    fn turns_and_crops() {
        let dir = tempfile::tempdir().unwrap();
        let png = two_halves(dir.path());
        let before = fs::read(&png).unwrap();

        let turned = Recipe { rotate: 90, ..Recipe::default() };
        let (w, h, c) = look(&render(&png, &turned, None, Use::Rendition).unwrap(), &[(0.5, 0.1), (0.5, 0.9)]);
        assert_eq!((w, h), (200, 400), "a quarter turn swaps the sides");
        // Turned clockwise, the red left half is now on top.
        assert!(close(c[0], [220, 30, 30]), "top is red: {:?}", c[0]);
        assert!(close(c[1], [30, 30, 220]), "bottom is blue: {:?}", c[1]);

        let left = Recipe { crop: Some(Crop { x: 0.0, y: 0.0, w: 0.5, h: 1.0 }), ..Recipe::default() };
        let (w, h, c) = look(&render(&png, &left, None, Use::Rendition).unwrap(), &[(0.9, 0.5)]);
        assert_eq!((w, h), (200, 200));
        assert!(close(c[0], [220, 30, 30]), "only the red half is left: {:?}", c[0]);

        assert_eq!(fs::read(&png).unwrap(), before, "the original stays as it was");
    }

    #[test]
    fn straightening_leaves_no_empty_corners() {
        let dir = tempfile::tempdir().unwrap();
        let png = two_halves(dir.path());
        let recipe = Recipe { straighten: 20.0, ..Recipe::default() };
        let (w, h, c) = look(&render(&png, &recipe, None, Use::Rendition).unwrap(), &[(0.01, 0.01), (0.99, 0.99)]);
        assert_eq!((w, h), (400, 200), "the frame keeps its size");
        assert!(close(c[0], [220, 30, 30]), "corner filled: {:?}", c[0]);
        assert!(close(c[1], [30, 30, 220]), "corner filled: {:?}", c[1]);
    }

    #[test]
    fn colour_filters_do_what_they_say() {
        let dir = tempfile::tempdir().unwrap();
        let png = two_halves(dir.path());
        let mono = Recipe { mono: true, ..Recipe::default() };
        let (_, _, c) = look(&render(&png, &mono, None, Use::Rendition).unwrap(), &[(0.25, 0.5)]);
        let [r, g, b] = c[0];
        assert!(r.abs_diff(g) < 8 && g.abs_diff(b) < 8, "grey: {:?}", c[0]);

        let brighter = Recipe { exposure: 0.5, ..Recipe::default() };
        let (_, _, c) = look(&render(&png, &brighter, None, Use::Rendition).unwrap(), &[(0.75, 0.5)]);
        assert!(c[0][2] > 235, "brighter blue: {:?}", c[0]);

        let warmer = Recipe { warmth: 1.0, ..Recipe::default() };
        let cooler = Recipe { warmth: -1.0, ..Recipe::default() };
        let (_, _, w) = look(&render(&png, &warmer, None, Use::Rendition).unwrap(), &[(0.75, 0.5)]);
        let (_, _, k) = look(&render(&png, &cooler, None, Use::Rendition).unwrap(), &[(0.75, 0.5)]);
        let warmth = |c: [u8; 3]| i32::from(c[0]) - i32::from(c[2]);
        assert!(warmth(w[0]) > warmth(k[0]), "warmer has more red: {:?} {:?}", w[0], k[0]);

        let sepia = Recipe { sepia: 1.0, sharpen: 1.0, ..Recipe::default() };
        let (_, _, c) = look(&render(&png, &sepia, None, Use::Rendition).unwrap(), &[(0.75, 0.5)]);
        assert!(c[0][0] > c[0][2], "sepia turns blue brown: {:?}", c[0]);
    }

    #[test]
    fn fixes_a_red_eye_where_asked() {
        let dir = tempfile::tempdir().unwrap();
        let png = two_halves(dir.path());
        let recipe = Recipe { red_eyes: vec![Eye { x: 0.25, y: 0.5, r: 0.1 }], ..Recipe::default() };
        let (_, _, c) = look(&render(&png, &recipe, None, Use::Rendition).unwrap(), &[(0.25, 0.5), (0.02, 0.05)]);
        assert!(c[0][0] < 100, "the red is gone in the circle: {:?}", c[0]);
        assert!(close(c[1], [220, 30, 30]), "and stays outside: {:?}", c[1]);
    }

    #[test]
    fn renders_at_the_asked_size() {
        let dir = tempfile::tempdir().unwrap();
        let png = two_halves(dir.path());
        let recipe = Recipe { auto: true, red_eye_auto: true, sharpen: 0.5, ..Recipe::default() };
        let (w, h, _) = look(&render(&png, &recipe, Some(100), Use::Thumbnail).unwrap(), &[]);
        assert_eq!((w, h), (100, 50));
        let (w, h, _) = look(&preview(&png, &recipe, 256).unwrap(), &[]);
        assert_eq!((w, h), (256, 128));
        forget_preview();
    }
}
