//! What the thumbnails need from the operating system. macOS uses ImageIO
//! and AVFoundation (macos.rs); Windows and Linux get their own backend
//! later (#33) and until then show no thumbnails.

use std::path::Path;

use crate::folder::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbError {
    /// The file is there but cannot be decoded (damaged, unknown format).
    Unreadable,
    /// This platform has no backend yet.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Unsupported,
}

pub trait ImageBackend: Send + Sync {
    /// A JPEG of the photo or the video's first second, the right way up,
    /// at most `max_px` on its long edge. Reads the file, never writes it.
    fn thumbnail(&self, path: &Path, kind: Kind, max_px: u32) -> Result<Vec<u8>, ThumbError>;

    /// A JPEG of the whole photo for the single view (#7), decoded from
    /// the image itself (never an embedded preview), the right way up, at
    /// most `max_px` on its long edge, or full size with None.
    fn rendition(&self, path: &Path, max_px: Option<u32>) -> Result<Vec<u8>, ThumbError>;

    /// Width and height of the photo as shown, the right way up, read from
    /// its header without decoding it.
    fn size(&self, path: &Path) -> Option<(u32, u32)>;
}

/// The backend of this platform.
pub fn system() -> Box<dyn ImageBackend> {
    #[cfg(target_os = "macos")]
    return Box::new(super::macos::MacBackend);
    #[cfg(not(target_os = "macos"))]
    return Box::new(NoBackend);
}

#[cfg(not(target_os = "macos"))]
struct NoBackend;

#[cfg(not(target_os = "macos"))]
impl ImageBackend for NoBackend {
    fn thumbnail(&self, _: &Path, _: Kind, _: u32) -> Result<Vec<u8>, ThumbError> {
        Err(ThumbError::Unsupported)
    }

    fn rendition(&self, _: &Path, _: Option<u32>) -> Result<Vec<u8>, ThumbError> {
        Err(ThumbError::Unsupported)
    }

    fn size(&self, _: &Path) -> Option<(u32, u32)> {
        None
    }
}
