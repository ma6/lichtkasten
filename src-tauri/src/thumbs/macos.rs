//! Thumbnails with ImageIO (photos, RAW as macOS develops it) and
//! AVFoundation (videos). Both only read the original.

use std::path::Path;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2_av_foundation::{AVAssetImageGenerator, AVURLAsset};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFMutableData, CFNumber, CFRetained, CFString, CFType, CGSize, CFURL,
};
use objc2_core_graphics::CGImage;
use objc2_core_media::CMTime;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_image_io::{
    kCGImageDestinationLossyCompressionQuality, kCGImageSourceCreateThumbnailFromImageAlways,
    kCGImageSourceCreateThumbnailFromImageIfAbsent, kCGImageSourceCreateThumbnailWithTransform,
    kCGImagePropertyExifAuxDictionary, kCGImagePropertyExifAuxLensModel, kCGImagePropertyExifDateTimeOriginal,
    kCGImagePropertyExifDictionary, kCGImagePropertyExifExposureTime, kCGImagePropertyExifFNumber,
    kCGImagePropertyExifFocalLenIn35mmFilm, kCGImagePropertyExifFocalLength, kCGImagePropertyExifISOSpeedRatings,
    kCGImagePropertyExifLensModel, kCGImagePropertyExifOffsetTimeOriginal, kCGImagePropertyGPSDictionary,
    kCGImagePropertyGPSLatitude, kCGImagePropertyGPSLatitudeRef, kCGImagePropertyGPSLongitude,
    kCGImagePropertyGPSLongitudeRef, kCGImagePropertyOrientation, kCGImagePropertyPixelHeight,
    kCGImagePropertyPixelWidth, kCGImagePropertyTIFFDictionary, kCGImagePropertyTIFFMake, kCGImagePropertyTIFFModel,
    kCGImageSourceThumbnailMaxPixelSize, CGImageDestination, CGImageSource,
};

use super::backend::{ImageBackend, PhotoInfo, ThumbError};
use crate::folder::Kind;

/// JPEG quality of the cached thumbnails.
pub(crate) const QUALITY: f64 = 0.8;
/// JPEG quality of the large photos in the single view: looked at closely.
pub(crate) const RENDITION_QUALITY: f64 = 0.9;
/// An embedded preview smaller than this share of the asked size is too
/// blurry (old cameras store 160 px); then the full image is decoded.
const EMBEDDED_ENOUGH: f64 = 0.75;
/// How long a video may take before it counts as unreadable.
const VIDEO_TIMEOUT: Duration = Duration::from_secs(15);

pub struct MacBackend;

/// Runs `f` in its own autorelease pool. Vision, Core Image, AVFoundation
/// and Foundation hand back autoreleased objects, image buffers among them;
/// on our long-lived worker threads they would only be freed when the
/// thread ends, which it never does (#92). Every macOS call that works on
/// a picture off the main thread goes through here.
pub(crate) fn pooled<T>(f: impl FnOnce() -> T) -> T {
    objc2::rc::autoreleasepool(|_| f())
}

impl ImageBackend for MacBackend {
    fn thumbnail(&self, path: &Path, kind: Kind, max_px: u32) -> Result<Vec<u8>, ThumbError> {
        pooled(|| {
            let image = if kind.is_video() { video_frame(path, max_px)? } else { photo(path, max_px)? };
            jpeg(&image, QUALITY)
        })
    }

    fn rendition(&self, path: &Path, max_px: Option<u32>) -> Result<Vec<u8>, ThumbError> {
        pooled(|| {
            let source = open(path)?;
            let image = decode(&source, max_px, true).ok_or(ThumbError::Unreadable)?;
            jpeg(&image, RENDITION_QUALITY)
        })
    }

    fn size(&self, path: &Path) -> Option<(u32, u32)> {
        let source = open(path).ok()?;
        size_of_source(&Props::of(&source)?)
    }

    fn info(&self, path: &Path) -> Option<PhotoInfo> {
        let source = open(path).ok()?;
        let props = Props::of(&source)?;
        // SAFETY (all keys below): static CFStrings from ImageIO.
        let tiff = props.dict(unsafe { kCGImagePropertyTIFFDictionary });
        let exif = props.dict(unsafe { kCGImagePropertyExifDictionary });
        let aux = props.dict(unsafe { kCGImagePropertyExifAuxDictionary });
        let gps = props.dict(unsafe { kCGImagePropertyGPSDictionary });
        let (width, height) = size_of_source(&props).unzip();
        let text = |dict: &Option<Props>, key: &CFString| dict.as_ref().and_then(|d| d.string(key));
        let number = |dict: &Option<Props>, key: &CFString| dict.as_ref().and_then(|d| d.number(key));
        let coordinate = |value: &CFString, reference: &CFString| {
            let degrees = number(&gps, value)?;
            Some(signed_coordinate(degrees, text(&gps, reference).as_deref()))
        };
        Some(PhotoInfo {
            make: text(&tiff, unsafe { kCGImagePropertyTIFFMake }),
            model: text(&tiff, unsafe { kCGImagePropertyTIFFModel }),
            lens: text(&exif, unsafe { kCGImagePropertyExifLensModel })
                .or_else(|| text(&aux, unsafe { kCGImagePropertyExifAuxLensModel })),
            taken: text(&exif, unsafe { kCGImagePropertyExifDateTimeOriginal }).and_then(|t| exif_date(&t)),
            offset: text(&exif, unsafe { kCGImagePropertyExifOffsetTimeOriginal }),
            f_number: number(&exif, unsafe { kCGImagePropertyExifFNumber }).filter(|n| *n > 0.0),
            exposure: number(&exif, unsafe { kCGImagePropertyExifExposureTime }).filter(|n| *n > 0.0),
            iso: exif
                .as_ref()
                .and_then(|d| d.first_number(unsafe { kCGImagePropertyExifISOSpeedRatings }))
                .filter(|n| *n > 0.0)
                .map(|n| n.round() as u32),
            focal_length: number(&exif, unsafe { kCGImagePropertyExifFocalLength }).filter(|n| *n > 0.0),
            focal_length_35: number(&exif, unsafe { kCGImagePropertyExifFocalLenIn35mmFilm })
                .filter(|n| *n > 0.0)
                .map(|n| n.round() as u32),
            latitude: coordinate(unsafe { kCGImagePropertyGPSLatitude }, unsafe { kCGImagePropertyGPSLatitudeRef }),
            longitude: coordinate(unsafe { kCGImagePropertyGPSLongitude }, unsafe { kCGImagePropertyGPSLongitudeRef }),
            width,
            height,
            ai: None,
        })
    }
}

/// The properties ImageIO reads from a photo's header, or one of their
/// sub-dictionaries ({Exif}, {GPS} …).
struct Props(CFRetained<CFDictionary>);

impl Props {
    fn of(source: &CGImageSource) -> Option<Props> {
        // SAFETY: no options.
        unsafe { source.properties_at_index(0, None) }.map(Props)
    }

    fn value(&self, key: &CFString) -> Option<&CFType> {
        // SAFETY: a CFString key; the value lives as long as the dictionary.
        unsafe { self.0.value((key as *const CFString).cast()).cast::<CFType>().as_ref() }
    }

    fn dict(&self, key: &CFString) -> Option<Props> {
        let dict = self.value(key)?.downcast_ref::<CFDictionary>()?;
        // SAFETY: a valid dictionary, retained so it outlives its parent.
        Some(Props(unsafe { CFRetained::retain(NonNull::from(dict)) }))
    }

    fn number(&self, key: &CFString) -> Option<f64> {
        self.value(key)?.downcast_ref::<CFNumber>()?.as_f64()
    }

    fn string(&self, key: &CFString) -> Option<String> {
        let text = self.value(key)?.downcast_ref::<CFString>()?.to_string();
        let text = text.trim().trim_end_matches('\0').trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    /// The first number of an array, as ISO speeds are stored.
    fn first_number(&self, key: &CFString) -> Option<f64> {
        let value = self.value(key)?;
        if let Some(number) = value.downcast_ref::<CFNumber>() {
            return number.as_f64();
        }
        let array = value.downcast_ref::<CFArray>()?;
        // SAFETY: index checked; ImageIO stores numbers in this array.
        if array.count() == 0 {
            return None;
        }
        let first = unsafe { array.value_at_index(0).cast::<CFType>().as_ref() }?;
        first.downcast_ref::<CFNumber>()?.as_f64()
    }
}

fn size_of_source(props: &Props) -> Option<(u32, u32)> {
    let int = |key: &CFString| props.number(key).and_then(|n| (n >= 0.0).then_some(n as u32));
    let width = int(unsafe { kCGImagePropertyPixelWidth })?;
    let height = int(unsafe { kCGImagePropertyPixelHeight })?;
    // Orientations 5 to 8 turn the photo by 90°.
    let turned = matches!(props.number(unsafe { kCGImagePropertyOrientation }).map(|n| n as i64), Some(5..=8));
    Some(if turned { (height, width) } else { (width, height) })
}

/// EXIF writes `2023:08:12 14:32:10`; the frontend wants ISO 8601.
fn exif_date(text: &str) -> Option<String> {
    let (date, time) = text.trim().split_once(' ')?;
    let date = date.replace(':', "-");
    let valid = date.len() == 10 && time.len() >= 8 && !date.starts_with("0000");
    valid.then(|| format!("{date}T{}", &time[..8]))
}

/// GPS stores degrees without sign plus N/S or E/W.
fn signed_coordinate(degrees: f64, reference: Option<&str>) -> f64 {
    match reference {
        Some("S" | "W") => -degrees.abs(),
        _ => degrees,
    }
}

pub(crate) fn open(path: &Path) -> Result<CFRetained<CGImageSource>, ThumbError> {
    let url = CFURL::from_file_path(path).ok_or(ThumbError::Unreadable)?;
    // SAFETY: no options.
    unsafe { CGImageSource::with_url(&url, None) }.ok_or(ThumbError::Unreadable)
}

/// The first image of `source`, turned upright, at most `max_px` on its
/// long edge (None: full size). `always` decodes the image itself instead
/// of an embedded preview.
pub(crate) fn decode(source: &CGImageSource, max_px: Option<u32>, always: bool) -> Option<CFRetained<CGImage>> {
    let yes = CFBoolean::new(true);
    // SAFETY: the static keys come from ImageIO and live for the program.
    let from = unsafe {
        if always {
            kCGImageSourceCreateThumbnailFromImageAlways
        } else {
            kCGImageSourceCreateThumbnailFromImageIfAbsent
        }
    };
    let mut keys: Vec<&CFString> = vec![unsafe { kCGImageSourceCreateThumbnailWithTransform }, from];
    let mut values: Vec<&CFType> = vec![yes, yes];
    let size = max_px.map(|px| CFNumber::new_i32(px.min(i32::MAX as u32) as i32));
    if let Some(size) = &size {
        keys.push(unsafe { kCGImageSourceThumbnailMaxPixelSize });
        values.push(size);
    }
    let options = CFDictionary::from_slices(&keys, &values);
    // SAFETY: keys and values have the types ImageIO documents.
    unsafe { source.thumbnail_at_index(0, Some(options.as_opaque())) }
}

pub(crate) fn photo(path: &Path, max_px: u32) -> Result<CFRetained<CGImage>, ThumbError> {
    let source = open(path)?;
    let first = decode(&source, Some(max_px), false).ok_or(ThumbError::Unreadable)?;
    let long_edge = CGImage::width(Some(&first)).max(CGImage::height(Some(&first)));
    if (long_edge as f64) < f64::from(max_px) * EMBEDDED_ENOUGH {
        // Small embedded preview: decode the photo itself, unless the
        // photo is just small (then the result is the same size again).
        if let Some(full) = decode(&source, Some(max_px), true) {
            return Ok(full);
        }
    }
    Ok(first)
}

fn video_frame(path: &Path, max_px: u32) -> Result<CFRetained<CGImage>, ThumbError> {
    let path = path.to_str().ok_or(ThumbError::Unreadable)?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    // SAFETY: a file URL and no options.
    let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&url, None) };
    // SAFETY: plain property setters on a generator we own.
    let generator = unsafe { AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset) };
    let side = f64::from(max_px);
    unsafe {
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize { width: side, height: side });
        // Around the first second; short videos snap to their start.
        let tolerance = CMTime::with_seconds(1.0, 600);
        generator.setRequestedTimeToleranceBefore(tolerance);
        generator.setRequestedTimeToleranceAfter(tolerance);
    }
    let (tx, rx) = mpsc::sync_channel::<Option<CFRetained<CGImage>>>(1);
    let handler = RcBlock::new(move |image: *mut CGImage, _actual: CMTime, _error: *mut NSError| {
        // The image is not retained for us: retain it before the block ends.
        let image = NonNull::new(image).map(|image| unsafe { CFRetained::retain(image) });
        let _ = tx.try_send(image);
    });
    // SAFETY: the block is Send (only a SyncSender inside) and lives until
    // the call returns; AVFoundation copies it.
    unsafe {
        generator.generateCGImageAsynchronouslyForTime_completionHandler(CMTime::with_seconds(1.0, 600), &handler);
    }
    match rx.recv_timeout(VIDEO_TIMEOUT) {
        Ok(Some(image)) => Ok(image),
        _ => {
            unsafe { generator.cancelAllCGImageGeneration() };
            Err(ThumbError::Unreadable)
        }
    }
}

pub(crate) fn jpeg(image: &CGImage, quality: f64) -> Result<Vec<u8>, ThumbError> {
    let data = CFMutableData::new(None, 0).ok_or(ThumbError::Unreadable)?;
    let jpeg_type = CFString::from_static_str("public.jpeg");
    // SAFETY: one image, no options.
    let destination =
        unsafe { CGImageDestination::with_data(&data, &jpeg_type, 1, None) }.ok_or(ThumbError::Unreadable)?;
    let quality = CFNumber::new_f64(quality);
    let keys: [&CFString; 1] = [unsafe { kCGImageDestinationLossyCompressionQuality }];
    let values: [&CFType; 1] = [&quality];
    let properties = CFDictionary::from_slices(&keys, &values);
    // SAFETY: a number for the quality key, as ImageIO documents.
    let written = unsafe {
        destination.add_image(image, Some(properties.as_opaque()));
        destination.finalize()
    };
    if !written {
        return Err(ThumbError::Unreadable);
    }
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    use objc2_core_foundation::CFData;

    use super::*;

    /// Width and height of a JPEG the backend made.
    fn size_of(jpeg: &[u8]) -> (usize, usize) {
        let data = CFData::from_bytes(jpeg);
        let source = unsafe { CGImageSource::with_data(&data, None) }.expect("a JPEG");
        let image = unsafe { source.image_at_index(0, None) }.expect("an image");
        (CGImage::width(Some(&image)), CGImage::height(Some(&image)))
    }

    /// A plain 24-bit BMP, which sips turns into the formats under test.
    fn bmp(width: u32, height: u32) -> Vec<u8> {
        let row = (width * 3).div_ceil(4) * 4;
        let pixels = row * height;
        let mut out = Vec::new();
        out.extend(b"BM");
        out.extend((54 + pixels).to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(24u16.to_le_bytes());
        out.extend([0u8; 24]);
        for y in 0..height {
            for x in 0..row {
                out.push(((x + y) % 251) as u8);
            }
        }
        out
    }

    fn convert(dir: &Path, format: &str, name: &str) -> PathBuf {
        let source = dir.join("source.bmp");
        if !source.exists() {
            fs::write(&source, bmp(1200, 800)).unwrap();
        }
        let out = dir.join(name);
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", format])
            .arg(&source)
            .arg("--out")
            .arg(&out)
            .output()
            .expect("sips")
            .status;
        assert!(status.success(), "sips could not make {name}");
        out
    }

    /// Puts an EXIF block saying "turn 90° clockwise" (orientation 6)
    /// right after the JPEG's start marker, as cameras held upright do.
    fn with_orientation_6(jpeg: &[u8]) -> Vec<u8> {
        let exif: [u8; 36] = [
            0xFF, 0xE1, 0x00, 0x22, b'E', b'x', b'i', b'f', 0, 0, // APP1, length 34
            b'M', b'M', 0x00, 0x2A, 0x00, 0x00, 0x00, 0x08, // TIFF header
            0x00, 0x01, // one entry
            0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00, // Orientation = 6
            0x00, 0x00, 0x00, 0x00, // no next IFD
        ];
        let mut out = jpeg[..2].to_vec();
        out.extend(exif);
        out.extend(&jpeg[2..]);
        out
    }

    #[test]
    fn makes_thumbnails_of_common_formats() {
        let dir = tempfile::tempdir().unwrap();
        for (format, name) in [("jpeg", "a.jpg"), ("png", "a.png"), ("heic", "a.heic"), ("tiff", "a.tiff")] {
            let path = convert(dir.path(), format, name);
            let jpeg = MacBackend.thumbnail(&path, Kind::Image, 320).unwrap();
            // HEIC rounds the short edge to an even number.
            let (w, h) = size_of(&jpeg);
            assert!(w == 320 && (213..=214).contains(&h), "{name}: {w}×{h}");
            assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "{name} is a JPEG");
        }
    }

    #[test]
    fn turns_photos_the_right_way_up() {
        let dir = tempfile::tempdir().unwrap();
        let plain = convert(dir.path(), "jpeg", "plain.jpg");
        let upright = dir.path().join("upright.jpg");
        fs::write(&upright, with_orientation_6(&fs::read(&plain).unwrap())).unwrap();
        let jpeg = MacBackend.thumbnail(&upright, Kind::Image, 320).unwrap();
        assert_eq!(size_of(&jpeg), (213, 320));
    }

    #[test]
    fn honours_the_larger_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = convert(dir.path(), "jpeg", "a.jpg");
        let jpeg = MacBackend.thumbnail(&path, Kind::Image, 640).unwrap();
        assert_eq!(size_of(&jpeg), (640, 427));
    }

    #[test]
    fn makes_renditions_from_the_whole_photo() {
        let dir = tempfile::tempdir().unwrap();
        for (format, name) in [("heic", "a.heic"), ("tiff", "a.tiff")] {
            let path = convert(dir.path(), format, name);
            let (w, h) = size_of(&MacBackend.rendition(&path, Some(1000)).unwrap());
            assert!(w == 1000 && (666..=667).contains(&h), "{name}: {w}×{h}");
            assert_eq!(size_of(&MacBackend.rendition(&path, None).unwrap()), (1200, 800), "{name} full size");
        }
        let plain = convert(dir.path(), "jpeg", "plain.jpg");
        let upright = dir.path().join("upright.jpg");
        fs::write(&upright, with_orientation_6(&fs::read(&plain).unwrap())).unwrap();
        assert_eq!(size_of(&MacBackend.rendition(&upright, None).unwrap()), (800, 1200));
        assert_eq!(MacBackend.size(&upright), Some((800, 1200)), "size the right way up");
        assert_eq!(MacBackend.size(&dir.path().join("a.heic")), Some((1200, 800)));
        assert_eq!(MacBackend.size(&dir.path().join("gone.jpg")), None);
    }

    /// A JPEG with the EXIF, TIFF and GPS details a phone writes.
    fn with_details(dir: &Path) -> PathBuf {
        let plain = convert(dir, "jpeg", "plain.jpg");
        let source = open(&plain).unwrap();
        let image = unsafe { source.image_at_index(0, None) }.unwrap();
        let s = |t: &str| CFString::from_str(t);
        let n = CFNumber::new_f64;
        let iso = CFArray::from_retained_objects(&[CFNumber::new_i32(200)]);
        let (f, t, focal, focal35) = (n(1.8), n(0.004), n(5.7), n(26.0));
        let (date, offset, lens) = (s("2023:08:12 14:32:10"), s("+02:00"), s("iPhone 14 back camera 5.7mm f/1.8"));
        let exif = unsafe {
            CFDictionary::<CFString, CFType>::from_slices(
                &[
                    kCGImagePropertyExifFNumber,
                    kCGImagePropertyExifExposureTime,
                    kCGImagePropertyExifISOSpeedRatings,
                    kCGImagePropertyExifDateTimeOriginal,
                    kCGImagePropertyExifOffsetTimeOriginal,
                    kCGImagePropertyExifFocalLength,
                    kCGImagePropertyExifFocalLenIn35mmFilm,
                    kCGImagePropertyExifLensModel,
                ],
                &[&f, &t, &iso, &date, &offset, &focal, &focal35, &lens],
            )
        };
        let (make, model) = (s("Apple"), s("iPhone 14"));
        let tiff = unsafe {
            CFDictionary::<CFString, CFType>::from_slices(
                &[kCGImagePropertyTIFFMake, kCGImagePropertyTIFFModel],
                &[&make, &model],
            )
        };
        let (lat, north, lon, west) = (n(52.52), s("N"), n(13.405), s("W"));
        let gps = unsafe {
            CFDictionary::<CFString, CFType>::from_slices(
                &[
                    kCGImagePropertyGPSLatitude,
                    kCGImagePropertyGPSLatitudeRef,
                    kCGImagePropertyGPSLongitude,
                    kCGImagePropertyGPSLongitudeRef,
                ],
                &[&lat, &north, &lon, &west],
            )
        };
        let properties = unsafe {
            CFDictionary::<CFString, CFType>::from_slices(
                &[kCGImagePropertyExifDictionary, kCGImagePropertyTIFFDictionary, kCGImagePropertyGPSDictionary],
                &[&*exif, &*tiff, &*gps],
            )
        };
        let data = CFMutableData::new(None, 0).unwrap();
        let jpeg_type = CFString::from_static_str("public.jpeg");
        let destination = unsafe { CGImageDestination::with_data(&data, &jpeg_type, 1, None) }.unwrap();
        unsafe {
            destination.add_image(&image, Some(properties.as_opaque()));
            assert!(destination.finalize());
        }
        let out = dir.join("details.jpg");
        fs::write(&out, data.to_vec()).unwrap();
        out
    }

    #[test]
    fn reads_the_details_of_a_photo() {
        let dir = tempfile::tempdir().unwrap();
        let info = MacBackend.info(&with_details(dir.path())).unwrap();
        assert_eq!(info.make.as_deref(), Some("Apple"));
        assert_eq!(info.model.as_deref(), Some("iPhone 14"));
        assert_eq!(info.lens.as_deref(), Some("iPhone 14 back camera 5.7mm f/1.8"));
        assert_eq!(info.taken.as_deref(), Some("2023-08-12T14:32:10"));
        assert_eq!(info.offset.as_deref(), Some("+02:00"));
        assert_eq!(info.f_number, Some(1.8));
        assert_eq!(info.exposure, Some(0.004));
        assert_eq!(info.iso, Some(200));
        assert_eq!(info.focal_length, Some(5.7));
        assert_eq!(info.focal_length_35, Some(26));
        assert!((info.latitude.unwrap() - 52.52).abs() < 1e-4);
        assert!((info.longitude.unwrap() + 13.405).abs() < 1e-4, "west is negative");
        assert_eq!((info.width, info.height), (Some(1200), Some(800)));
    }

    #[test]
    fn leaves_out_what_a_photo_does_not_say() {
        let dir = tempfile::tempdir().unwrap();
        let info = MacBackend.info(&convert(dir.path(), "png", "a.png")).unwrap();
        assert_eq!(info, PhotoInfo { width: Some(1200), height: Some(800), ..PhotoInfo::default() });
        let broken = dir.path().join("broken.jpg");
        fs::write(&broken, b"not a photo").unwrap();
        assert_eq!(MacBackend.info(&broken), None);
    }

    #[test]
    fn converts_exif_dates_and_coordinates() {
        assert_eq!(exif_date("2023:08:12 14:32:10").as_deref(), Some("2023-08-12T14:32:10"));
        assert_eq!(exif_date("0000:00:00 00:00:00"), None, "cameras without a clock");
        assert_eq!(exif_date("garbage"), None);
        assert_eq!(signed_coordinate(33.9, Some("S")), -33.9);
        assert_eq!(signed_coordinate(151.2, Some("E")), 151.2);
    }

    #[test]
    fn damaged_files_are_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.jpg");
        fs::write(&path, b"not a photo").unwrap();
        assert_eq!(MacBackend.thumbnail(&path, Kind::Image, 320), Err(ThumbError::Unreadable));
        let video = dir.path().join("broken.mov");
        fs::write(&video, b"not a video").unwrap();
        assert_eq!(MacBackend.thumbnail(&video, Kind::Video, 320), Err(ThumbError::Unreadable));
    }

    #[test]
    fn originals_stay_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = convert(dir.path(), "jpeg", "a.jpg");
        let before = (fs::read(&path).unwrap(), fs::metadata(&path).unwrap().modified().unwrap());
        MacBackend.thumbnail(&path, Kind::Image, 320).unwrap();
        let after = (fs::read(&path).unwrap(), fs::metadata(&path).unwrap().modified().unwrap());
        assert_eq!(before, after);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "nothing written next to the photo");
    }

    /// Throughput of one worker: 100 photos of 1600×1067 px without an
    /// embedded preview, the slow case. Run with --release --nocapture.
    #[test]
    #[ignore]
    fn makes_100_thumbnails_quickly() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.bmp");
        fs::write(&source, bmp(1600, 1067)).unwrap();
        let photo = dir.path().join("photo.jpg");
        let ok = Command::new("/usr/bin/sips")
            .args(["-s", "format", "jpeg"])
            .arg(&source)
            .arg("--out")
            .arg(&photo)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok);
        let started = std::time::Instant::now();
        for _ in 0..100 {
            MacBackend.thumbnail(&photo, Kind::Image, 320).unwrap();
        }
        let each = started.elapsed() / 100;
        println!("ein Vorschaubild in {} ms (ein Worker)", each.as_millis());
        assert!(each < Duration::from_millis(100));
    }

    /// A real video: LK_TEST_VIDEO=/path/to/clip.mov cargo test video -- --ignored
    #[test]
    #[ignore]
    fn makes_a_thumbnail_of_a_video() {
        let path = PathBuf::from(std::env::var("LK_TEST_VIDEO").expect("LK_TEST_VIDEO"));
        let jpeg = MacBackend.thumbnail(&path, Kind::Video, 320).unwrap();
        let (w, h) = size_of(&jpeg);
        assert_eq!(w.max(h), 320);
    }
}
