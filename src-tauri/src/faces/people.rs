//! From faces to people (#28). Named faces in the sidecars are the truth;
//! the rest is suggested by how alike the faces look. Pure, see the tests.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::Serialize;

use super::store::StoredFace;
use super::{groups, unit_sum, GROUP_MIN, MIN_QUALITY, SAME_PERSON};
use crate::sidecar::{overlap, SAME_FACE};
use crate::xmp::Region;

/// A face as the frontend sees it: where in which photo, from the top
/// left, 0 to 1. `idx` is the found face; None for a name another program
/// set where Lichtkasten found no face.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceRef {
    pub path: String,
    pub idx: Option<i64>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// `n:Anna` for a name, `g:<photo>#<face>` for a group without one.
    pub id: String,
    pub name: Option<String>,
    /// The best caught face, for the round picture.
    pub cover: FaceRef,
    pub faces: Vec<FaceRef>,
    /// Each photo once, in the order found.
    pub paths: Vec<String>,
}

fn face_ref(f: &StoredFace) -> FaceRef {
    FaceRef { path: f.path.to_string_lossy().into_owned(), idx: Some(f.idx), x: f.x, y: f.y, w: f.w, h: f.h }
}

/// MWG's centre and size, from the top left and size.
pub fn centre(x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
    (x + w / 2.0, y + h / 2.0, w, h)
}

fn person(id: String, name: Option<String>, mut faces: Vec<(FaceRef, f32)>) -> Person {
    faces.sort_by(|a, b| b.1.total_cmp(&a.1));
    let cover = faces[0].0.clone();
    let mut seen = HashSet::new();
    let paths = faces.iter().filter(|(f, _)| seen.insert(f.path.clone())).map(|(f, _)| f.path.clone()).collect();
    Person { id, name, cover, faces: faces.into_iter().map(|(f, _)| f).collect(), paths }
}

/// The people in the photos: named ones first (most photos first), then
/// groups of alike faces without a name.
pub fn people(faces: &[StoredFace], regions: &[(PathBuf, Vec<Region>)], rejects: &HashSet<(PathBuf, i64, String)>) -> Vec<Person> {
    let mut by_path: HashMap<&PathBuf, Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        by_path.entry(&f.path).or_default().push(i);
    }
    let rejected = |f: &StoredFace, person: &str| rejects.contains(&(f.path.clone(), f.idx, person.to_owned()));

    // 1. Faces named in a sidecar.
    let mut label: Vec<Option<String>> = vec![None; faces.len()];
    let mut named: HashMap<String, Vec<(FaceRef, f32)>> = HashMap::new();
    for (path, list) in regions {
        for r in list {
            let found = by_path.get(path).and_then(|ids| {
                ids.iter().copied().find(|&i| {
                    let f = &faces[i];
                    label[i].is_none() && overlap(centre(f.x, f.y, f.w, f.h), (r.x, r.y, r.w, r.h)) >= SAME_FACE
                })
            });
            match found {
                Some(i) => {
                    label[i] = Some(r.name.clone());
                    named.entry(r.name.clone()).or_default().push((face_ref(&faces[i]), faces[i].quality));
                }
                None => {
                    let (x, y) = (r.x - r.w / 2.0, r.y - r.h / 2.0);
                    let face = FaceRef { path: path.to_string_lossy().into_owned(), idx: None, x, y, w: r.w, h: r.h };
                    named.entry(r.name.clone()).or_default().push((face, -1.0));
                }
            }
        }
    }

    // 2. Faces like a named person's join them, unless told otherwise.
    let mut middles: Vec<(String, Vec<f32>)> = Vec::new();
    for name in named.keys() {
        let prints: Vec<&[f32]> =
            (0..faces.len()).filter(|&i| label[i].as_deref() == Some(name)).map(|i| faces[i].print.as_slice()).collect();
        if !prints.is_empty() {
            middles.push((name.clone(), unit_sum(&prints)));
        }
    }
    middles.sort_by(|a, b| a.0.cmp(&b.0));
    let mut pool = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        if label[i].is_some() || f.quality < MIN_QUALITY {
            continue;
        }
        let near = middles
            .iter()
            .filter(|(name, _)| !rejected(f, name))
            .map(|(name, m)| (name, super::distance(m, &f.print)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((name, d)) if d < SAME_PERSON => {
                named.get_mut(name).expect("named").push((face_ref(f), f.quality));
            }
            _ if !rejected(f, "") => pool.push(i),
            _ => {}
        }
    }

    // 3. The rest in groups of alike faces.
    let prints: Vec<&[f32]> = pool.iter().map(|&i| faces[i].print.as_slice()).collect();
    let qualities: Vec<f32> = pool.iter().map(|&i| faces[i].quality).collect();
    let mut out: Vec<Person> = named.into_iter().map(|(name, list)| person(format!("n:{name}"), Some(name), list)).collect();
    out.sort_by(|a, b| b.paths.len().cmp(&a.paths.len()).then_with(|| a.name.cmp(&b.name)));
    for group in groups(&prints, &qualities, SAME_PERSON) {
        if group.len() < GROUP_MIN {
            continue;
        }
        let list: Vec<(FaceRef, f32)> = group.iter().map(|&g| (face_ref(&faces[pool[g]]), faces[pool[g]].quality)).collect();
        let first = &faces[pool[group[0]]];
        out.push(person(format!("g:{}#{}", first.path.to_string_lossy(), first.idx), None, list));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(path: &str, idx: i64, x: f64, print: [f32; 3], quality: f32) -> StoredFace {
        StoredFace {
            path: PathBuf::from(path),
            idx,
            x,
            y: 0.2,
            w: 0.1,
            h: 0.1,
            quality,
            print: crate::cleanup::measure::unit(print.to_vec()),
        }
    }

    fn named(name: &str, x: f64) -> Region {
        Region { name: name.into(), kind: "Face".into(), x: x + 0.05, y: 0.25, w: 0.1, h: 0.1 }
    }

    #[test]
    fn names_from_sidecars_spread_to_alike_faces() {
        let faces = vec![
            face("/a.jpg", 0, 0.1, [1.0, 0.0, 0.0], 0.9),
            face("/b.jpg", 0, 0.5, [0.98, 0.05, 0.0], 0.8),
            face("/c.jpg", 0, 0.5, [0.0, 1.0, 0.0], 0.7),
            face("/d.jpg", 0, 0.5, [0.02, 0.99, 0.0], 0.6),
            face("/e.jpg", 0, 0.5, [0.0, 0.97, 0.05], 0.5),
            face("/f.jpg", 0, 0.5, [0.0, 0.0, 1.0], 0.9),
        ];
        let regions = vec![
            (PathBuf::from("/a.jpg"), vec![named("Anna", 0.1)]),
            // A name another program set where no face was found.
            (PathBuf::from("/z.jpg"), vec![named("Anna", 0.7)]),
        ];
        let people = people(&faces, &regions, &HashSet::new());
        assert_eq!(people.len(), 2, "{people:?}");
        assert_eq!(people[0].name.as_deref(), Some("Anna"));
        assert_eq!(people[0].paths, ["/a.jpg", "/b.jpg", "/z.jpg"]);
        assert_eq!(people[0].cover.path, "/a.jpg");
        assert_eq!(people[1].name, None);
        assert_eq!(people[1].paths, ["/c.jpg", "/d.jpg", "/e.jpg"], "a group of three without a name; /f alone is none");
    }

    #[test]
    fn not_this_person_stays_out() {
        let faces = vec![face("/a.jpg", 0, 0.1, [1.0, 0.0, 0.0], 0.9), face("/b.jpg", 0, 0.5, [0.98, 0.05, 0.0], 0.8)];
        let regions = vec![(PathBuf::from("/a.jpg"), vec![named("Anna", 0.1)])];
        let rejects = HashSet::from([(PathBuf::from("/b.jpg"), 0, "Anna".to_owned())]);
        let people = people(&faces, &regions, &rejects);
        assert_eq!(people[0].paths, ["/a.jpg"]);
    }

    /// How long the people take for many faces:
    /// `cargo test --release people_timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn people_timing() {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f32 / u32::MAX as f32) - 0.25
        };
        // 300 people with 30 faces each, 768 values a print.
        let people_count = 300;
        let middles: Vec<Vec<f32>> = (0..people_count).map(|_| (0..768).map(|_| next()).collect()).collect();
        let faces: Vec<StoredFace> = (0..people_count * 30)
            .map(|i| {
                let print: Vec<f32> = middles[i % people_count].iter().map(|v| v + next() * 0.3).collect();
                StoredFace {
                    path: PathBuf::from(format!("/p/{i}.jpg")),
                    idx: 0,
                    x: 0.1,
                    y: 0.1,
                    w: 0.1,
                    h: 0.1,
                    quality: 0.5 + next().abs() * 0.4,
                    print: crate::cleanup::measure::unit(print),
                }
            })
            .collect();
        let start = std::time::Instant::now();
        let found = people(&faces, &[], &HashSet::new());
        println!("{} faces, {} people in {:?}", faces.len(), found.len(), start.elapsed());
    }
}
