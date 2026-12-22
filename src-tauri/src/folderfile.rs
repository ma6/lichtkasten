//! The folder file `.lichtkasten` (docs/plaene/grundlagen.md): a hidden
//! JSON file next to the photos for settings of the folder itself, such as
//! the sort order (#13) or whether subfolders are shown (#14). Photo data
//! never goes in here; that lives in the sidecars.
//!
//! Only known keys are changed; anything else in the file stays. The file
//! is written atomically and only when something changes, and it does not
//! come into being for a default value.

use std::path::Path;

use serde_json::{Map, Value};

use crate::sidecar::SidecarError;

pub const FILE: &str = ".lichtkasten";

/// The keys Lichtkasten writes.
const KEYS: [&str; 2] = ["sort", "subfolders"];

/// What the folder file says; empty without one or if it is not JSON.
pub fn read(dir: &Path) -> Map<String, Value> {
    std::fs::read(dir.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|value| match value {
            Value::Object(map) => Some(map),
            _ => None,
        })
        .unwrap_or_default()
}

/// Sets `key` to `value`, or removes it with None. Returns whether the file
/// changed.
pub fn set(dir: &Path, key: &str, value: Option<Value>) -> Result<bool, SidecarError> {
    if !KEYS.contains(&key) {
        return Err(SidecarError::Other);
    }
    let path = dir.join(FILE);
    let exists = path.is_file();
    if exists && std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_none_or(|v| !v.is_object()) {
        // Someone else's file under this name: left alone.
        return Err(SidecarError::Unreadable);
    }
    let mut map = read(dir);
    let before = map.get(key).cloned();
    if before == value {
        return Ok(false);
    }
    match value {
        Some(value) => map.insert(key.to_owned(), value),
        None => map.remove(key),
    };
    if !exists && map.is_empty() {
        return Ok(false);
    }
    let mut bytes = serde_json::to_vec_pretty(&Value::Object(map)).map_err(|_| SidecarError::Other)?;
    bytes.push(b'\n');
    crate::sidecar::write_atomically(&path, &bytes).map_err(|e| crate::sidecar::error_of(&e))?;
    Ok(true)
}

#[tauri::command]
pub async fn folder_settings(folder: String) -> Map<String, Value> {
    crate::blocking(move || read(Path::new(&folder))).await
}

#[tauri::command]
pub async fn set_folder_setting(folder: String, key: String, value: Option<Value>) -> Result<(), SidecarError> {
    crate::blocking(move || set(Path::new(&folder), &key, value).map(|_| ())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn writes_only_what_differs_from_before() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(set(dir.path(), "sort", None), Ok(false), "no file for a default");
        assert!(!dir.path().join(FILE).exists());
        assert_eq!(set(dir.path(), "sort", Some(json!({"key": "taken", "desc": true}))), Ok(true));
        assert_eq!(set(dir.path(), "sort", Some(json!({"key": "taken", "desc": true}))), Ok(false));
        assert_eq!(read(dir.path())["sort"]["key"], "taken");
        assert_eq!(set(dir.path(), "sort", None), Ok(true));
        assert!(read(dir.path()).is_empty());
    }

    #[test]
    fn keeps_what_others_wrote() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), br#"{"cover": "a.jpg"}"#).unwrap();
        set(dir.path(), "subfolders", Some(json!(true))).unwrap();
        let map = read(dir.path());
        assert_eq!(map["cover"], "a.jpg");
        assert_eq!(map["subfolders"], true);
    }

    #[test]
    fn leaves_a_file_that_is_not_ours_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), b"not json").unwrap();
        assert_eq!(set(dir.path(), "sort", Some(json!({}))), Err(SidecarError::Unreadable));
        assert_eq!(std::fs::read(dir.path().join(FILE)).unwrap(), b"not json");
        assert_eq!(set(dir.path(), "colour", Some(json!(1))), Err(SidecarError::Other));
    }
}
