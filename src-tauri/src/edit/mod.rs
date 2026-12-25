//! Non-destructive edits (#20–#23): a recipe in the sidecar, applied by
//! one render path whenever a photo is shown, so grid, single view,
//! slideshow and export all look the same. The original is never written.
//!
//! The recipe is JSON in `lichtkasten:edit` (xmp.rs). Its geometry works in
//! three frames, so each value stays meaningful when another one changes:
//!
//! - Red eyes: normalised to the upright original (EXIF orientation
//!   applied), before any edit.
//! - Straighten: turns the picture about its centre after the quarter
//!   turns and zooms in just enough that no empty corner shows. The frame
//!   keeps the size of the turned photo.
//! - Crop: normalised to that frame, top left origin.
//!
//! src/lib/edit/geometry.ts mirrors the maths for the crop and red-eye tools.

pub mod collage;
pub mod export;
#[cfg(target_os = "macos")]
mod macos;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::thumbs::backend::ThumbError;

/// The recipe format; a newer one is shown unedited rather than wrongly.
pub const VERSION: u32 = 1;

/// A crop rectangle, all four 0 to 1, in the frame (see above).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A red eye to fix: centre and radius, normalised to the upright
/// original (the radius to its long edge).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Eye {
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

/// What was done to a photo. Every slider runs from -1 to 1 (sepia and
/// sharpen 0 to 1), 0 meaning untouched; defaults are left out of the JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Recipe {
    pub v: u32,
    /// Quarter turns clockwise: 0, 90, 180 or 270.
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub rotate: u32,
    /// Degrees, -45 to 45, clockwise positive.
    #[serde(skip_serializing_if = "is_zero")]
    pub straighten: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    /// "Enhance" (#21): Core Image's automatic adjustments.
    #[serde(skip_serializing_if = "is_false")]
    pub auto: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub exposure: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub highlights: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub shadows: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub contrast: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub saturation: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub warmth: f64,
    /// Black and white (#22).
    #[serde(skip_serializing_if = "is_false")]
    pub mono: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub sepia: f64,
    #[serde(skip_serializing_if = "is_zero")]
    pub sharpen: f64,
    /// Find and fix red eyes by face detection (#23).
    #[serde(skip_serializing_if = "is_false")]
    pub red_eye_auto: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub red_eyes: Vec<Eye>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn is_false(v: &bool) -> bool {
    !*v
}

impl Recipe {
    /// The recipe in a sidecar's `lichtkasten:edit`, cleaned up; None if
    /// it is unreadable, from a newer version, or changes nothing.
    pub fn parse(json: &str) -> Option<Recipe> {
        let recipe: Recipe = serde_json::from_str(json).ok()?;
        if recipe.v > VERSION {
            return None;
        }
        Some(recipe.clamped()).filter(|r| !r.is_identity())
    }

    /// Values brought into their ranges, so a hand-edited sidecar cannot
    /// make the render fail.
    pub fn clamped(mut self) -> Recipe {
        let unit = |v: f64| if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 };
        let part = |v: f64| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        self.v = VERSION;
        self.rotate = (self.rotate / 90 % 4) * 90;
        self.straighten = if self.straighten.is_finite() { self.straighten.clamp(-45.0, 45.0) } else { 0.0 };
        self.crop = self.crop.and_then(|c| {
            let x = part(c.x);
            let y = part(c.y);
            let w = part(c.w).min(1.0 - x);
            let h = part(c.h).min(1.0 - y);
            let whole = x == 0.0 && y == 0.0 && w >= 1.0 && h >= 1.0;
            (w > 0.001 && h > 0.001 && !whole).then_some(Crop { x, y, w, h })
        });
        for v in [
            &mut self.exposure,
            &mut self.highlights,
            &mut self.shadows,
            &mut self.contrast,
            &mut self.saturation,
            &mut self.warmth,
        ] {
            *v = unit(*v);
        }
        self.sepia = part(self.sepia);
        self.sharpen = part(self.sharpen);
        self.red_eyes.retain(|e| [e.x, e.y, e.r].iter().all(|v| v.is_finite()));
        for eye in &mut self.red_eyes {
            eye.x = part(eye.x);
            eye.y = part(eye.y);
            eye.r = eye.r.clamp(0.001, 0.2);
        }
        self
    }

    pub fn is_identity(&self) -> bool {
        *self == Recipe { v: self.v, ..Recipe::default() }
    }

    /// The JSON as written to the sidecar.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a recipe serialises")
    }

    /// Changes with every value; part of the cache key and the URLs, so an
    /// edited photo never shows an old picture. FNV-1a like the cache.
    pub fn hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.to_json().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    /// The hash as the frontend puts it into URLs (`e=`).
    pub fn tag(&self) -> String {
        format!("{:016x}", self.hash())
    }

    /// The recipe after quarter turns clockwise (negative: the other way);
    /// the crop turns along with the picture.
    pub fn rotated(mut self, quarters: i32) -> Recipe {
        let steps = quarters.rem_euclid(4);
        for _ in 0..steps {
            self.crop = self.crop.map(|c| Crop { x: 1.0 - c.y - c.h, y: c.x, w: c.h, h: c.w });
        }
        self.rotate = (self.rotate + 90 * steps as u32) % 360;
        self
    }

    /// The size of the result for a photo of `width`×`height` (upright).
    pub fn shown_size(&self, width: u32, height: u32) -> (u32, u32) {
        let (w, h) = if self.rotate % 180 == 90 { (height, width) } else { (width, height) };
        let (kw, kh) = self.kept();
        ((f64::from(w) * kw).round().max(1.0) as u32, (f64::from(h) * kh).round().max(1.0) as u32)
    }

    /// How much of the frame's width and height the result keeps.
    pub fn kept(&self) -> (f64, f64) {
        self.crop.map_or((1.0, 1.0), |c| (c.w, c.h))
    }
}

/// The zoom that makes a picture of `w`×`h` turned by `degrees` cover a
/// frame of the same size without empty corners.
pub fn cover_scale(w: f64, h: f64, degrees: f64) -> f64 {
    let a = degrees.abs().to_radians();
    let (sin, cos) = a.sin_cos();
    (cos + h / w * sin).max(cos + w / h * sin)
}

/// The hash of the recipe in a sidecar as the frontend shows it in URLs
/// (`e=`), or None for an unedited photo.
pub fn tag_of(json: Option<&str>) -> Option<String> {
    json.and_then(Recipe::parse).map(|r| r.tag())
}

/// The recipe of a photo, read from its sidecar now.
pub fn recipe_of(path: &Path) -> Option<Recipe> {
    let dir = path.parent()?;
    let name = path.file_name()?.to_str()?;
    crate::sidecar::fields_of(dir, name).edit.as_deref().and_then(Recipe::parse)
}

/// What a render is for: the JPEG quality and whether an embedded
/// preview may stand in for the photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Thumbnail,
    Rendition,
}

/// A JPEG of the photo with the recipe applied, at most `max_px` on its
/// long edge (None: full size).
pub fn render(path: &Path, recipe: &Recipe, max_px: Option<u32>, purpose: Use) -> Result<Vec<u8>, ThumbError> {
    // A surprise from Core Image costs this picture, never a thumbnail worker.
    #[cfg(target_os = "macos")]
    return std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::thumbs::macos::pooled(|| macos::render(path, recipe, max_px, purpose))))
        .unwrap_or(Err(ThumbError::Unreadable));
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (path, recipe, max_px, purpose);
        Err(ThumbError::Unsupported)
    }
}

/// The live preview of the edit view: the photo with `recipe` applied at
/// most `max_px` on its long edge, as a JPEG. The decoded photo is kept
/// for the next call, so dragging a slider only costs the filters.
#[tauri::command]
pub async fn edit_preview(path: String, recipe: Recipe, max_px: u32) -> Result<tauri::ipc::Response, ()> {
    tauri::async_runtime::spawn_blocking(move || {
        let recipe = recipe.clamped();
        #[cfg(target_os = "macos")]
        let jpeg = std::panic::catch_unwind(|| {
            crate::thumbs::macos::pooled(|| macos::preview(Path::new(&path), &recipe, max_px.clamp(256, 4096)))
        })
            .unwrap_or(Err(ThumbError::Unreadable));
        #[cfg(not(target_os = "macos"))]
        let jpeg: Result<Vec<u8>, ThumbError> = {
            let _ = (&path, max_px);
            Err(ThumbError::Unsupported)
        };
        jpeg.map(tauri::ipc::Response::new).map_err(|_| ())
    })
    .await
    .map_err(|_| ())?
}

/// Writes the recipe of a photo into its sidecar (None, or one that
/// changes nothing, goes back to the original) and returns the photo's new
/// edit tag for the URLs.
#[tauri::command]
pub async fn save_edit(
    app: tauri::AppHandle,
    path: String,
    recipe: Option<Recipe>,
) -> Result<Option<String>, crate::sidecar::SidecarError> {
    crate::blocking(move || {
        let recipe = recipe.map(Recipe::clamped).filter(|r| !r.is_identity());
        let path = Path::new(&path);
        let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
            return Err(crate::sidecar::SidecarError::NotFound);
        };
        let change = crate::sidecar::Change::Edit { recipe: recipe.as_ref().map(Recipe::to_json) };
        crate::sidecar::apply(dir, name, &change)?;
        crate::index::sidecars_changed(&app, dir, std::iter::once(name));
        Ok(recipe.map(|r| r.tag()))
    })
    .await
}

/// The recipe of a photo for the edit view; None if unedited.
#[tauri::command]
pub async fn edit_recipe(path: String) -> Option<Recipe> {
    crate::blocking(move || recipe_of(Path::new(&path))).await
}

/// What happened to one photo of `rotate_photos`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rotated {
    pub path: String,
    /// The photo's new edit tag.
    pub edit: Option<String>,
    pub error: Option<crate::sidecar::SidecarError>,
}

/// ⌘R and ⌥⌘R in the grid: turns photos by quarter turns (negative:
/// anticlockwise), keeping the rest of each recipe.
#[tauri::command]
pub async fn rotate_photos(app: tauri::AppHandle, paths: Vec<String>, quarters: i32) -> Vec<Rotated> {
    crate::blocking(move || {
        paths
            .into_iter()
            .map(|path| {
                let file = Path::new(&path);
                let (Some(dir), Some(name)) = (file.parent(), file.file_name().and_then(|n| n.to_str())) else {
                    return Rotated { path, edit: None, error: Some(crate::sidecar::SidecarError::NotFound) };
                };
                let before = recipe_of(file).unwrap_or_default();
                let after = before.rotated(quarters).clamped();
                let recipe = (!after.is_identity()).then_some(after);
                let change = crate::sidecar::Change::Edit { recipe: recipe.as_ref().map(Recipe::to_json) };
                match crate::sidecar::apply(dir, name, &change) {
                    Ok(_) => {
                        crate::index::sidecars_changed(&app, dir, std::iter::once(name));
                        Rotated { edit: recipe.map(|r| r.tag()), error: None, path }
                    }
                    Err(error) => Rotated { edit: recipe_of(file).map(|r| r.tag()), error: Some(error), path },
                }
            })
            .collect()
    })
    .await
}

/// Forgets the photo kept for the preview (the edit view closed).
#[tauri::command]
pub fn edit_preview_done() {
    #[cfg(target_os = "macos")]
    macos::forget_preview();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_defaults_out_of_the_json() {
        assert_eq!(Recipe::default().clamped().to_json(), r#"{"v":1}"#);
        let r = Recipe { rotate: 90, exposure: 0.5, mono: true, ..Recipe::default() }.clamped();
        assert_eq!(r.to_json(), r#"{"v":1,"rotate":90,"exposure":0.5,"mono":true}"#);
        assert_eq!(Recipe::parse(&r.to_json()), Some(r));
    }

    #[test]
    fn reads_only_what_it_understands() {
        assert_eq!(Recipe::parse("not json"), None);
        assert_eq!(Recipe::parse(r#"{"v":1}"#), None, "changes nothing");
        assert_eq!(Recipe::parse(r#"{"v":2,"rotate":90}"#), None, "newer version");
        let r = Recipe::parse(r#"{"v":1,"rotate":90,"future":true}"#).unwrap();
        assert_eq!(r.rotate, 90, "unknown keys are ignored");
    }

    #[test]
    fn brings_values_into_range() {
        let r = Recipe::parse(
            r#"{"v":1,"rotate":450,"straighten":99,"exposure":3,"sepia":-1,
                "crop":{"x":0.5,"y":-1,"w":0.9,"h":0.5},"redEyes":[{"x":2,"y":0.5,"r":9}]}"#,
        )
        .unwrap();
        assert_eq!(r.rotate, 90);
        assert_eq!(r.straighten, 45.0);
        assert_eq!(r.exposure, 1.0);
        assert_eq!(r.sepia, 0.0);
        assert_eq!(r.crop, Some(Crop { x: 0.5, y: 0.0, w: 0.5, h: 0.5 }));
        assert_eq!(r.red_eyes, vec![Eye { x: 1.0, y: 0.5, r: 0.2 }]);
        let whole = Recipe::parse(r#"{"v":1,"crop":{"x":0,"y":0,"w":1,"h":1}}"#);
        assert_eq!(whole, None, "a crop of everything is no crop");
    }

    #[test]
    fn hash_changes_with_every_value() {
        let a = Recipe { exposure: 0.5, ..Recipe::default() }.clamped();
        let b = Recipe { exposure: 0.51, ..Recipe::default() }.clamped();
        assert_eq!(a.hash(), a.clone().hash());
        assert_ne!(a.hash(), b.hash());
        assert_eq!(tag_of(Some(&a.to_json())), Some(format!("{:016x}", a.hash())));
        assert_eq!(tag_of(Some(r#"{"v":1}"#)), None);
        assert_eq!(tag_of(None), None);
    }

    #[test]
    fn the_crop_turns_with_the_picture() {
        let crop = Some(Crop { x: 0.1, y: 0.2, w: 0.3, h: 0.4 });
        let r = Recipe { crop, ..Recipe::default() }.rotated(1);
        assert_eq!(r.rotate, 90);
        let c = r.crop.unwrap();
        assert!((c.x - 0.4).abs() < 1e-9 && (c.y - 0.1).abs() < 1e-9 && c.w == 0.4 && c.h == 0.3);
        let back = r.rotated(-1);
        assert_eq!(back.rotate, 0);
        let c = back.crop.unwrap();
        assert!((c.x - 0.1).abs() < 1e-9 && (c.y - 0.2).abs() < 1e-9);
        assert!(Recipe::default().rotated(4).clamped().is_identity(), "four turns change nothing");
        let half = Recipe { crop: Some(Crop { x: 0.0, y: 0.0, w: 0.5, h: 1.0 }), ..Recipe::default() }.rotated(1);
        assert_eq!(half.shown_size(4000, 3000), (3000, 2000));
    }

    #[test]
    fn rotating_writes_the_sidecar_and_back() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.jpg"), b"photo").unwrap();
        let photo = dir.path().join("a.jpg");
        let turn = |q: i32| {
            let r = recipe_of(&photo).unwrap_or_default().rotated(q).clamped();
            let json = (!r.is_identity()).then(|| r.to_json());
            crate::sidecar::apply(dir.path(), "a.jpg", &crate::sidecar::Change::Edit { recipe: json }).unwrap();
        };
        turn(1);
        assert_eq!(recipe_of(&photo).map(|r| r.rotate), Some(90));
        turn(-1);
        assert_eq!(recipe_of(&photo), None, "turned back is unedited");
        assert_eq!(std::fs::read(&photo).unwrap(), b"photo", "the photo itself is untouched");
    }

    #[test]
    fn zooms_just_enough_to_cover_the_frame() {
        assert_eq!(cover_scale(4.0, 3.0, 0.0), 1.0);
        let s = cover_scale(4.0, 3.0, 10.0);
        // Every corner of the frame lies inside the turned, zoomed picture.
        let a = 10f64.to_radians();
        for (x, y) in [(2.0, 1.5), (-2.0, 1.5)] {
            let (u, v) = (x * a.cos() + y * a.sin(), -x * a.sin() + y * a.cos());
            assert!(u.abs() <= 2.0 * s + 1e-9 && v.abs() <= 1.5 * s + 1e-9);
        }
        assert_eq!(cover_scale(4.0, 3.0, -10.0), s, "both directions alike");
    }
}
