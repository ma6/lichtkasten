//! From faces to people (#28). Named faces in the sidecars are the truth;
//! the rest is suggested by how alike the faces look. Pure, see the tests.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use serde::Serialize;

use super::hidden::Hidden;
use super::store::StoredFace;
use super::{distance, groups, unit_sum, GROUP_MIN, MIN_QUALITY, SAME_PERSON};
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
    /// For a named person: how many unnamed groups may be them too (#49).
    pub suggested: usize,
    /// Hidden from the overview (#52).
    pub hidden: bool,
    /// How they look: the middles of their parts, for hiding (#52).
    #[serde(skip)]
    pub middles: Vec<Vec<f32>>,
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
    Person { id, name, cover, faces: faces.into_iter().map(|(f, _)| f).collect(), paths, suggested: 0, hidden: false, middles: Vec::new() }
}

/// An unnamed group is suggested for a person (#49) when its middle is
/// this close to one of the person's parts: looser than SAME_PERSON, as
/// you confirm each one. 1.25 offered mostly strangers in real use; 1.15
/// stays below 1.2, where strangers began to mix in on the contact
/// sheets (#50).
pub const SUGGEST: f32 = 1.15;
/// At most this many suggestions at a time.
pub const SUGGEST_MAX: usize = 12;

/// The middles of a person's parts (#49): their named faces in groups of
/// alike ones, as a face changes over the years. Parts of two faces or
/// more; only single faces if there is nothing else.
pub(crate) fn parts(prints: &[&[f32]]) -> Vec<Vec<f32>> {
    let qualities = vec![1.0; prints.len()];
    let found = groups(prints, &qualities, SAME_PERSON);
    let middle = |g: &Vec<usize>| unit_sum(&g.iter().map(|&i| prints[i]).collect::<Vec<_>>());
    let big: Vec<Vec<f32>> = found.iter().filter(|g| g.len() >= 2).map(middle).collect();
    if big.is_empty() { found.iter().map(middle).collect() } else { big }
}

/// The distance to the nearest of `parts`.
pub(crate) fn nearest(parts: &[Vec<f32>], print: &[f32]) -> f32 {
    parts.iter().map(|m| distance(m, print)).fold(f32::MAX, f32::min)
}

/// What `people` works out: the people and, by name, the unnamed groups
/// that may be that person too (indexes into `people`, nearest first).
struct Analysis {
    people: Vec<Person>,
    suggested: HashMap<String, Vec<usize>>,
    /// Faces without a name in their sidecar that join a named person.
    recognised: Vec<(FaceRef, String)>,
}

/// The people in the photos: named ones first (most photos first), then
/// groups of alike faces without a name.
pub fn people(
    faces: &[StoredFace],
    regions: &[(PathBuf, Vec<Region>)],
    rejects: &HashSet<(PathBuf, i64, String)>,
    hidden: &Hidden,
) -> Vec<Person> {
    analyse(faces, regions, rejects, hidden).people
}

/// Unnamed groups that may be `name` too (#49), nearest first; none a face
/// of which you said is not them, none hidden (#52). A group near two
/// people is suggested for the nearer one.
pub fn suggestions(
    faces: &[StoredFace],
    regions: &[(PathBuf, Vec<Region>)],
    rejects: &HashSet<(PathBuf, i64, String)>,
    hidden: &Hidden,
    name: &str,
) -> Vec<Person> {
    let found = analyse(faces, regions, rejects, hidden);
    let list = found.suggested.get(name).cloned().unwrap_or_default();
    list.into_iter().take(SUGGEST_MAX).map(|i| found.people[i].clone()).collect()
}

/// A face on the chosen photos (#51) with the name it has now.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoFace {
    #[serde(flatten)]
    pub face: FaceRef,
    pub name: Option<String>,
}

/// Alike faces on the chosen photos (#51) and the name they likely share:
/// the one their named faces carry, or None.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoGroup {
    pub name: Option<String>,
    pub faces: Vec<PhotoFace>,
    /// Without a name: a person they look somewhat like, to offer.
    pub suggestion: Option<String>,
}

/// The name of each face from the sidecar regions (overlap ≥ SAME_FACE).
fn labels(faces: &[StoredFace], regions: &[(PathBuf, Vec<Region>)]) -> Vec<Option<String>> {
    let mut by_path: HashMap<&PathBuf, Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        by_path.entry(&f.path).or_default().push(i);
    }
    let mut label: Vec<Option<String>> = vec![None; faces.len()];
    for (path, list) in regions {
        let Some(ids) = by_path.get(path) else { continue };
        for r in list {
            if let Some(&i) = ids.iter().find(|&&i| {
                let f = &faces[i];
                label[i].is_none() && overlap(centre(f.x, f.y, f.w, f.h), (r.x, r.y, r.w, r.h)) >= SAME_FACE
            }) {
                label[i] = Some(r.name.clone());
            }
        }
    }
    label
}

/// Every named person of the photo folders with the middles of their
/// parts, sorted by name: what faces on chosen photos are compared with.
pub fn named_parts(faces: &[StoredFace], regions: &[(PathBuf, Vec<Region>)]) -> Vec<(String, Vec<Vec<f32>>)> {
    // Only names you gave (#54).
    let yours: Vec<(PathBuf, Vec<Region>)> =
        regions.iter().map(|(p, list)| (p.clone(), list.iter().filter(|r| !r.recognised).cloned().collect())).collect();
    let label = labels(faces, &yours);
    let mut by_name: HashMap<&str, Vec<&[f32]>> = HashMap::new();
    for (i, name) in label.iter().enumerate() {
        if let Some(name) = name {
            by_name.entry(name).or_default().push(&faces[i].print);
        }
    }
    let mut out: Vec<(String, Vec<Vec<f32>>)> = by_name.into_iter().map(|(name, prints)| (name.to_owned(), parts(&prints))).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The faces of a few photos in groups (#51): named ones by their name,
/// unnamed ones like a part of a named person join them, the rest by how
/// alike they look, single faces too. Named groups first, then by size.
pub fn photo_groups(faces: &[StoredFace], regions: &[(PathBuf, Vec<Region>)], known: &[(String, Vec<Vec<f32>>)]) -> Vec<PhotoGroup> {
    let label = labels(faces, regions);
    let mut names: Vec<String> = label.iter().flatten().cloned().collect::<HashSet<_>>().into_iter().collect();
    names.sort();
    let parts_of: Vec<Vec<Vec<f32>>> = names
        .iter()
        .map(|name| parts(&(0..faces.len()).filter(|&i| label[i].as_deref() == Some(name)).map(|i| faces[i].print.as_slice()).collect::<Vec<_>>()))
        .collect();
    let mut joined: Vec<Vec<usize>> = names.iter().map(|name| (0..faces.len()).filter(|&i| label[i].as_deref() == Some(name)).collect()).collect();
    let mut pool = Vec::new();
    for i in (0..faces.len()).filter(|&i| label[i].is_none()) {
        let near = parts_of.iter().enumerate().map(|(n, p)| (n, nearest(p, &faces[i].print))).min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((n, d)) if d < SAME_PERSON => joined[n].push(i),
            _ => pool.push(i),
        }
    }
    let to_face = |i: usize| PhotoFace { face: face_ref(&faces[i]), name: label[i].clone() };
    let mut out: Vec<PhotoGroup> =
        names.into_iter().zip(joined).map(|(name, list)| PhotoGroup { name: Some(name), faces: list.into_iter().map(to_face).collect(), suggestion: None }).collect();
    out.sort_by(|a, b| b.faces.len().cmp(&a.faces.len()).then_with(|| a.name.cmp(&b.name)));
    let prints: Vec<&[f32]> = pool.iter().map(|&i| faces[i].print.as_slice()).collect();
    let qualities: Vec<f32> = pool.iter().map(|&i| faces[i].quality).collect();
    for group in groups(&prints, &qualities, SAME_PERSON) {
        // Like a person named elsewhere: their name, close enough to be
        // them as in the overview; a bit further off only offered.
        let middle = unit_sum(&group.iter().map(|&g| prints[g]).collect::<Vec<_>>());
        let near = known.iter().map(|(n, p)| (n, nearest(p, &middle))).min_by(|a, b| a.1.total_cmp(&b.1));
        let (name, suggestion) = match near {
            Some((n, d)) if d < SAME_PERSON => (Some(n.clone()), None),
            Some((n, d)) if d < SUGGEST => (None, Some(n.clone())),
            _ => (None, None),
        };
        out.push(PhotoGroup { name, faces: group.into_iter().map(|g| to_face(pool[g])).collect(), suggestion });
    }
    out
}

/// Faces that join a named person but carry no name in their sidecar yet
/// (#54): for writing it there, marked as recognised.
pub fn recognised(
    faces: &[StoredFace],
    regions: &[(PathBuf, Vec<Region>)],
    rejects: &HashSet<(PathBuf, i64, String)>,
) -> Vec<(FaceRef, String)> {
    analyse(faces, regions, rejects, &Hidden::default()).recognised
}

fn analyse(
    faces: &[StoredFace],
    regions: &[(PathBuf, Vec<Region>)],
    rejects: &HashSet<(PathBuf, i64, String)>,
    hidden: &Hidden,
) -> Analysis {
    let mut by_path: HashMap<&PathBuf, Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        by_path.entry(&f.path).or_default().push(i);
    }
    let rejected = |f: &StoredFace, person: &str| rejects.contains(&(f.path.clone(), f.idx, person.to_owned()));

    // 1. Faces named in a sidecar; those you named, not face recognition
    // (#54), are what new faces are compared with.
    let mut label: Vec<Option<String>> = vec![None; faces.len()];
    let mut yours = vec![false; faces.len()];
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
                    yours[i] = !r.recognised;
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

    // 2. Faces like a part of a named person join them, unless told
    // otherwise: the nearest part, not one middle over all the years (#49).
    let mut by_name: Vec<(String, Vec<Vec<f32>>)> = Vec::new();
    for name in named.keys() {
        let prints: Vec<&[f32]> =
            (0..faces.len()).filter(|&i| yours[i] && label[i].as_deref() == Some(name)).map(|i| faces[i].print.as_slice()).collect();
        if !prints.is_empty() {
            by_name.push((name.clone(), parts(&prints)));
        }
    }
    by_name.sort_by(|a, b| a.0.cmp(&b.0));
    let mut pool = Vec::new();
    let mut recognised = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        if label[i].is_some() || f.quality < MIN_QUALITY {
            continue;
        }
        let near = by_name
            .iter()
            .filter(|(name, _)| !rejected(f, name))
            .map(|(name, parts)| (name, nearest(parts, &f.print)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((name, d)) if d < SAME_PERSON => {
                named.get_mut(name).expect("named").push((face_ref(f), f.quality));
                recognised.push((face_ref(f), name.clone()));
            }
            _ if !rejected(f, "") => pool.push(i),
            _ => {}
        }
    }

    // 3. The rest in groups of alike faces.
    let prints: Vec<&[f32]> = pool.iter().map(|&i| faces[i].print.as_slice()).collect();
    let qualities: Vec<f32> = pool.iter().map(|&i| faces[i].quality).collect();
    let mut out: Vec<Person> = named
        .into_iter()
        .map(|(name, list)| {
            let mut p = person(format!("n:{name}"), Some(name.clone()), list);
            p.middles = by_name.iter().find(|(n, _)| *n == name).map(|(_, parts)| parts.clone()).unwrap_or_default();
            p.hidden = hidden.hides(Some(&name), &p.middles);
            p
        })
        .collect();
    out.sort_by(|a, b| b.paths.len().cmp(&a.paths.len()).then_with(|| a.name.cmp(&b.name)));
    let mut near: Vec<(f32, String, usize)> = Vec::new();
    for group in groups(&prints, &qualities, SAME_PERSON) {
        if group.len() < GROUP_MIN {
            continue;
        }
        let list: Vec<(FaceRef, f32)> = group.iter().map(|&g| (face_ref(&faces[pool[g]]), faces[pool[g]].quality)).collect();
        let first = &faces[pool[group[0]]];
        let id = format!("g:{}#{}", first.path.to_string_lossy(), first.idx);
        let middle = unit_sum(&group.iter().map(|&g| prints[g]).collect::<Vec<_>>());
        let mut p = person(id, None, list);
        p.hidden = hidden.hides(None, std::slice::from_ref(&middle));
        p.middles = vec![middle.clone()];
        let shown = !p.hidden;
        out.push(p);
        if !shown {
            continue;
        }
        // Who this group may be, unless you said no for one of its faces.
        let said_no = |name: &str| group.iter().any(|&g| rejected(&faces[pool[g]], name));
        let best = by_name
            .iter()
            .filter(|(name, _)| !said_no(name))
            .map(|(name, parts)| (name, nearest(parts, &middle)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((name, d)) = best
            && d < SUGGEST
        {
            near.push((d, name.clone(), out.len() - 1));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut suggested: HashMap<String, Vec<usize>> = HashMap::new();
    for (_, name, i) in near {
        suggested.entry(name).or_default().push(i);
    }
    for p in &mut out {
        if let Some(name) = &p.name {
            p.suggested = suggested.get(name).map_or(0, Vec::len);
        }
    }
    Analysis { people: out, suggested, recognised }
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
        Region { name: name.into(), kind: "Face".into(), x: x + 0.05, y: 0.25, w: 0.1, h: 0.1, recognised: false }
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
        let people = people(&faces, &regions, &HashSet::new(), &Hidden::default());
        assert_eq!(people.len(), 2, "{people:?}");
        assert_eq!(people[0].name.as_deref(), Some("Anna"));
        assert_eq!(people[0].paths, ["/a.jpg", "/b.jpg", "/z.jpg"]);
        assert_eq!(people[0].cover.path, "/a.jpg");
        assert_eq!(people[1].name, None);
        assert_eq!(people[1].paths, ["/c.jpg", "/d.jpg", "/e.jpg"], "a group of three without a name; /f alone is none");
    }

    #[test]
    fn groups_the_faces_of_chosen_photos() {
        let faces = vec![
            face("/a.jpg", 0, 0.1, [1.0, 0.0, 0.0], 0.9),
            face("/a.jpg", 1, 0.5, [0.0, 1.0, 0.0], 0.9),
            face("/b.jpg", 0, 0.1, [0.98, 0.05, 0.0], 0.8),
            face("/b.jpg", 1, 0.5, [0.02, 0.99, 0.0], 0.7),
            face("/c.jpg", 0, 0.5, [0.0, 0.0, 1.0], 0.6),
        ];
        let regions = vec![(PathBuf::from("/a.jpg"), vec![named("Anna", 0.1)])];
        let found = photo_groups(&faces, &regions, &[]);
        type Shape<'a> = Vec<(Option<&'a str>, Vec<(&'a str, i64, Option<&'a str>)>)>;
        let shape: Shape = found
            .iter()
            .map(|g| (g.name.as_deref(), g.faces.iter().map(|f| (f.face.path.as_str(), f.face.idx.unwrap(), f.name.as_deref())).collect()))
            .collect();
        assert_eq!(
            shape,
            [
                (Some("Anna"), vec![("/a.jpg", 0, Some("Anna")), ("/b.jpg", 0, None)]),
                (None, vec![("/a.jpg", 1, None), ("/b.jpg", 1, None)]),
                (None, vec![("/c.jpg", 0, None)]),
            ],
            "Anna's look-alike joins her, unnamed alike faces group, a single face stays"
        );
        // A name somewhere else in the photo belongs to no face.
        let elsewhere = vec![(PathBuf::from("/c.jpg"), vec![named("Ben", 0.1)])];
        assert!(photo_groups(&faces, &elsewhere, &[]).iter().all(|g| g.name.is_none()));
    }

    #[test]
    fn chosen_faces_take_or_offer_a_name_from_elsewhere() {
        let near = (deg(SAME_PERSON) + deg(SUGGEST)) / 2.0;
        let faces = vec![
            face("/x.jpg", 0, 0.1, at(0.5), 0.9),
            face("/x.jpg", 1, 0.5, at(near), 0.9),
            face("/x.jpg", 2, 0.8, at(170.0), 0.9),
        ];
        let known = vec![("Anna".to_owned(), vec![crate::cleanup::measure::unit(at(0.0).to_vec())])];
        let found = photo_groups(&faces, &[], &known);
        let shape: Vec<(Option<&str>, Option<&str>)> = found.iter().map(|g| (g.name.as_deref(), g.suggestion.as_deref())).collect();
        assert_eq!(shape, [(Some("Anna"), None), (None, Some("Anna")), (None, None)]);
        let everyone = vec![face("/a.jpg", 0, 0.1, at(0.0), 0.9), face("/b.jpg", 0, 0.5, at(90.0), 0.9)];
        let regions = vec![(PathBuf::from("/a.jpg"), vec![named("Anna", 0.1)])];
        assert_eq!(named_parts(&everyone, &regions), known);
    }

    #[test]
    fn recognised_names_count_but_do_not_draw_more_faces() {
        let step = deg(SAME_PERSON) * 0.8;
        let faces = vec![
            face("/a.jpg", 0, 0.1, at(0.0), 0.9),
            face("/b.jpg", 0, 0.1, at(step), 0.9),
            face("/c.jpg", 0, 0.1, at(2.0 * step), 0.9),
            face("/d.jpg", 0, 0.1, at(0.3), 0.9),
        ];
        let mut by_lk = named("Anna", 0.1);
        by_lk.recognised = true;
        let regions = vec![(PathBuf::from("/a.jpg"), vec![named("Anna", 0.1)]), (PathBuf::from("/b.jpg"), vec![by_lk])];
        let found = people(&faces, &regions, &HashSet::new(), &Hidden::default());
        assert_eq!(found[0].name.as_deref(), Some("Anna"));
        assert_eq!(found[0].paths, ["/a.jpg", "/b.jpg", "/d.jpg"], "/c is only like the recognised /b");
        let to_write = recognised(&faces, &regions, &HashSet::new());
        assert_eq!(to_write.iter().map(|(f, n)| (f.path.as_str(), n.as_str())).collect::<Vec<_>>(), [("/d.jpg", "Anna")]);
        let no = HashSet::from([(PathBuf::from("/d.jpg"), 0, "Anna".to_owned())]);
        assert!(recognised(&faces, &regions, &no).is_empty(), "not after a no");
    }

    #[test]
    fn not_this_person_stays_out() {
        let faces = vec![face("/a.jpg", 0, 0.1, [1.0, 0.0, 0.0], 0.9), face("/b.jpg", 0, 0.5, [0.98, 0.05, 0.0], 0.8)];
        let regions = vec![(PathBuf::from("/a.jpg"), vec![named("Anna", 0.1)])];
        let rejects = HashSet::from([(PathBuf::from("/b.jpg"), 0, "Anna".to_owned())]);
        let people = people(&faces, &regions, &rejects, &Hidden::default());
        assert_eq!(people[0].paths, ["/a.jpg"]);
    }

    /// The angle between two unit prints `d` apart, in degrees.
    fn deg(d: f32) -> f32 {
        2.0 * (d / 2.0).asin().to_degrees()
    }

    /// A unit print at `angle` degrees in the x-y plane.
    fn at(angle: f32) -> [f32; 3] {
        let r = angle.to_radians();
        [r.cos(), r.sin(), 0.0]
    }

    #[test]
    fn a_person_over_the_years_draws_faces_near_each_part() {
        // Anna as a child and grown up, far apart, so one middle between
        // them would be near neither; a stranger in that middle.
        let same = deg(SAME_PERSON);
        let faces = vec![
            face("/kind1.jpg", 0, 0.1, at(0.0), 0.9),
            face("/kind2.jpg", 0, 0.1, at(0.05 * same), 0.9),
            face("/gross1.jpg", 0, 0.1, at(2.2 * same), 0.9),
            face("/gross2.jpg", 0, 0.1, at(2.15 * same), 0.9),
            face("/neu-kind.jpg", 0, 0.5, at(0.2 * same), 0.8),
            face("/neu-gross.jpg", 0, 0.5, at(2.0 * same), 0.8),
            face("/fremd.jpg", 0, 0.5, at(1.1 * same), 0.8),
        ];
        let regions: Vec<(PathBuf, Vec<Region>)> = ["/kind1.jpg", "/kind2.jpg", "/gross1.jpg", "/gross2.jpg"]
            .iter()
            .map(|p| (PathBuf::from(p), vec![named("Anna", 0.1)]))
            .collect();
        let people = people(&faces, &regions, &HashSet::new(), &Hidden::default());
        let mut anna = people[0].paths.clone();
        anna.sort();
        assert_eq!(anna, ["/gross1.jpg", "/gross2.jpg", "/kind1.jpg", "/kind2.jpg", "/neu-gross.jpg", "/neu-kind.jpg"]);
    }

    #[test]
    fn suggests_groups_near_a_part_nearest_first_and_not_after_no() {
        let mut faces = vec![face("/a1.jpg", 0, 0.1, at(0.0), 0.9), face("/a2.jpg", 0, 0.1, at(1.0), 0.9)];
        // Three groups of three: two between SAME_PERSON and SUGGEST from
        // Anna (near, not near enough to join), on either side; one far.
        let (same, suggest) = (deg(SAME_PERSON), deg(SUGGEST));
        let near = |share: f32| same + 2.0 + (suggest - same - 4.0) * share;
        for (k, angle) in [(0, -near(0.7)), (1, near(0.2)), (2, 170.0)] {
            for j in 0..3 {
                faces.push(face(&format!("/g{k}-{j}.jpg"), 0, 0.5, at(angle + j as f32 * 0.5), 0.8));
            }
        }
        let regions = vec![
            (PathBuf::from("/a1.jpg"), vec![named("Anna", 0.1)]),
            (PathBuf::from("/a2.jpg"), vec![named("Anna", 0.1)]),
        ];
        let found = suggestions(&faces, &regions, &HashSet::new(), &Hidden::default(), "Anna");
        let firsts: Vec<&str> = found.iter().map(|p| p.paths[0].as_str()).collect();
        assert_eq!(firsts.len(), 2, "{firsts:?}");
        assert!(firsts[0].starts_with("/g1-") && firsts[1].starts_with("/g0-"), "nearest first: {firsts:?}");
        assert!(suggestions(&faces, &regions, &HashSet::new(), &Hidden::default(), "Ben").is_empty());
        assert_eq!(people(&faces, &regions, &HashSet::new(), &Hidden::default())[0].suggested, 2, "the count beside Anna");

        let no = HashSet::from([(PathBuf::from("/g1-0.jpg"), 0, "Anna".to_owned())]);
        let after = suggestions(&faces, &regions, &no, &Hidden::default(), "Anna");
        assert!(after.iter().all(|p| !p.paths[0].starts_with("/g1-")), "said no");
    }

    #[test]
    fn hidden_people_are_marked_and_not_suggested() {
        let mut faces = vec![face("/a1.jpg", 0, 0.1, at(0.0), 0.9), face("/a2.jpg", 0, 0.1, at(1.0), 0.9)];
        let near = (deg(SAME_PERSON) + deg(SUGGEST)) / 2.0;
        for j in 0..3 {
            faces.push(face(&format!("/g-{j}.jpg"), 0, 0.5, at(near + j as f32 * 0.5), 0.8));
        }
        let regions = vec![
            (PathBuf::from("/a1.jpg"), vec![named("Anna", 0.1)]),
            (PathBuf::from("/a2.jpg"), vec![named("Anna", 0.1)]),
        ];
        let shown = people(&faces, &regions, &HashSet::new(), &Hidden::default());
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|p| !p.hidden));
        let mut hidden = Hidden::default();
        hidden.hide(None, &shown[1].middles);
        let found = people(&faces, &regions, &HashSet::new(), &hidden);
        assert_eq!(found.iter().map(|p| p.hidden).collect::<Vec<_>>(), [false, true]);
        assert_eq!(found[0].suggested, 0, "a hidden group is no suggestion");
        hidden.hide(Some("Anna"), &[]);
        assert!(people(&faces, &regions, &HashSet::new(), &hidden)[0].hidden);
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
        let found = people(&faces, &[], &HashSet::new(), &Hidden::default());
        println!("{} faces, {} people in {:?}", faces.len(), found.len(), start.elapsed());
    }
}

/// What #54 would write, from a copy of your index (only reads):
/// `LK_INDEX=<copy of index.sqlite> cargo test --release recognised_dry_run -- --ignored --nocapture`.
#[cfg(test)]
#[test]
#[ignore]
fn recognised_dry_run() {
    let Ok(db) = std::env::var("LK_INDEX") else { return };
    let index = crate::index::Index::open(std::path::Path::new(&db));
    let all = [PathBuf::from("/")];
    let faces = super::store::faces_under(&index, &all);
    let regions = index.regions_under(&all);
    let list = recognised(&faces, &regions, &super::store::rejects(&index));
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for (_, name) in &list {
        *by_name.entry(name).or_default() += 1;
    }
    let files: HashSet<&str> = list.iter().map(|(f, _)| f.path.as_str()).collect();
    let mut names: Vec<_> = by_name.into_iter().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.1));
    println!("{} names into {} files, {} faces, {} photos with names", list.len(), files.len(), faces.len(), regions.len());
    for (name, n) in names {
        println!("  {n:5}  {name}");
    }
}
