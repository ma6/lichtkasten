//! The face model (#50): SFace, a MobileFaceNet trained to tell people
//! apart (OpenCV model zoo, Apache-2.0), run on the CPU with tract. Its
//! 128 values per face are what the groups compare. Loaded once, from the
//! app's resources (`models/sface.onnx`, fetched by scripts/fetch-models.sh).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tract_onnx::prelude::*;

use super::align::SIDE;

type Model = TypedRunnableModel<TypedModel>;

static PATH: OnceLock<PathBuf> = OnceLock::new();
static MODEL: OnceLock<Option<Model>> = OnceLock::new();

/// Where the model is; call once at launch. Without it (tests, a dev run
/// before setup) the file next to the sources is used.
pub fn set_path(path: PathBuf) {
    let _ = PATH.set(path);
}

fn path() -> PathBuf {
    PATH.get()
        .filter(|p| p.is_file())
        .cloned()
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/models/sface.onnx"))
}

/// Read into memory first: a mapped file would change under the running
/// app when the bundle is replaced.
fn load(path: &Path) -> TractResult<Model> {
    let bytes = std::fs::read(path)?;
    tract_onnx::onnx()
        .model_for_read(&mut std::io::Cursor::new(bytes))?
        .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
        .into_optimized()?
        .into_runnable()
}

fn model() -> Option<&'static Model> {
    MODEL
        .get_or_init(|| {
            let path = path();
            match load(&path) {
                Ok(model) => Some(model),
                Err(error) => {
                    eprintln!("Gesichtsmodell nicht geladen ({}): {error}", path.display());
                    None
                }
            }
        })
        .as_ref()
}

/// Whether the model is there and loads.
pub fn ready() -> bool {
    model().is_some()
}

/// The print of an aligned face (see align::aligned), as a unit vector.
pub fn print(face: &[f32]) -> Option<Vec<f32>> {
    let input: Tensor = tract_ndarray::Array4::from_shape_vec((1, 3, SIDE, SIDE), face.to_vec()).ok()?.into();
    let out = match model()?.run(tvec!(input.into())) {
        Ok(out) => out,
        Err(error) => {
            eprintln!("Gesichtsmodell: {error}");
            return None;
        }
    };
    let values: Vec<f32> = out.first()?.as_slice::<f32>().ok()?.to_vec();
    Some(crate::cleanup::measure::unit(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the model file: `scripts/fetch-models.sh`, then
    /// `cargo test --release model_gives_128_values -- --ignored`.
    #[test]
    #[ignore]
    fn model_gives_128_values() {
        let face: Vec<f32> = (0..3 * SIDE * SIDE).map(|i| (i % 251) as f32).collect();
        let print = print(&face).expect("model loads and runs");
        assert_eq!(print.len(), 128);
        let length: f32 = print.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((length - 1.0).abs() < 1e-4);
    }
}
