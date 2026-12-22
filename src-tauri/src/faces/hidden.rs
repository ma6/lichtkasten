//! People hidden from the overview (#52). In the app's own store
//! (`state.json`, key `hiddenPeople`), not in the cache, so it outlives a
//! deleted cache: named people by name, unnamed groups by how they look
//! (the middle of their faces), so a group finds its way back however the
//! faces are grouped next time and with new photos of that person.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Runtime};
use tauri_plugin_store::StoreExt;

use super::{distance, SAME_PERSON};

const STORE: &str = "state.json";
const KEY: &str = "hiddenPeople";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    #[serde(default)]
    pub names: Vec<String>,
    /// Middles of hidden faces, unit vectors.
    #[serde(default)]
    pub looks: Vec<Vec<f32>>,
}

impl Hidden {
    /// Whether a person with this name (if any) and these middles is hidden.
    pub fn hides(&self, name: Option<&str>, middles: &[Vec<f32>]) -> bool {
        name.is_some_and(|n| self.names.iter().any(|h| h == n)) || middles.iter().any(|m| self.near(m))
    }

    fn near(&self, middle: &[f32]) -> bool {
        self.looks.iter().any(|l| distance(l, middle) < SAME_PERSON)
    }

    /// Hides a person: by name if it has one, and by how it looks.
    pub fn hide(&mut self, name: Option<&str>, middles: &[Vec<f32>]) {
        if let Some(n) = name
            && !self.names.iter().any(|h| h == n)
        {
            self.names.push(n.to_owned());
        }
        for m in middles {
            if !self.near(m) {
                self.looks.push(m.clone());
            }
        }
    }

    /// Shows a person again: their name and every look near them go.
    pub fn show(&mut self, name: Option<&str>, middles: &[Vec<f32>]) {
        if let Some(n) = name {
            self.names.retain(|h| h != n);
        }
        self.looks.retain(|l| !middles.iter().any(|m| distance(l, m) < SAME_PERSON));
    }

}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> Hidden {
    app.store(STORE).ok().and_then(|s| s.get(KEY)).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub fn save<R: Runtime>(app: &AppHandle<R>, hidden: &Hidden) {
    if let Ok(store) = app.store(STORE) {
        store.set(KEY, serde_json::json!(hidden));
        let _ = store.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: [f32; 3]) -> Vec<f32> {
        crate::cleanup::measure::unit(v.to_vec())
    }

    #[test]
    fn hides_by_name_and_by_look_and_shows_again() {
        let mut hidden = Hidden::default();
        hidden.hide(Some("Anna"), &[unit([1.0, 0.0, 0.0])]);
        hidden.hide(None, &[unit([0.0, 1.0, 0.0])]);
        assert!(hidden.hides(Some("Anna"), &[]), "by name");
        assert!(hidden.hides(None, &[unit([0.03, 0.99, 0.0])]), "a new face of the same stranger");
        assert!(!hidden.hides(None, &[unit([0.0, 0.0, 1.0])]), "someone else");
        assert!(hidden.hides(Some("Ben"), &[unit([0.0, 0.98, 0.05])]), "named later, still hidden");
        hidden.hide(None, &[unit([0.01, 1.0, 0.0])]);
        assert_eq!(hidden.looks.len(), 2, "a look once");
        hidden.show(None, &[unit([0.0, 1.0, 0.0])]);
        hidden.show(Some("Anna"), &[unit([1.0, 0.0, 0.0])]);
        assert_eq!(hidden, Hidden::default());
    }

    #[test]
    fn reads_what_it_wrote() {
        let mut hidden = Hidden::default();
        hidden.hide(Some("Anna"), &[vec![0.6, 0.8]]);
        let back: Hidden = serde_json::from_value(serde_json::json!(hidden)).unwrap();
        assert_eq!(back, hidden);
        let old: Hidden = serde_json::from_value(serde_json::json!({ "names": ["Ben"] })).unwrap();
        assert_eq!(old.names, ["Ben"]);
    }
}
