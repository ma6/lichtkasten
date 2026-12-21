//! Thumbnails for the grid (#6): made by the platform's ImageBackend, kept
//! in the cache, handed to the WebView over the lk-thumb scheme.

mod backend;
mod cache;
#[cfg(target_os = "macos")]
mod macos;

pub use backend::{system, ImageBackend, ThumbError};
