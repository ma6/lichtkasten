//! Place names for photos with GPS data (#85), without the internet: the
//! nearest place of the bundled list `places.bin` (GeoNames, CC BY 4.0,
//! every place with at least 1,000 inhabitants, built by
//! scripts/make-places.sh), with its region and country, in English and
//! German. Worked out when asked and never stored anywhere: not in the
//! files, not even in the index, which already holds the coordinates.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Serialize;

/// A place closer than this is where the photo was taken.
const CITY_KM: f64 = 30.0;
/// Farther than this from any place: only the sea, no name.
const REGION_KM: f64 = 100.0;
const NONE: u32 = u32::MAX;
const RECORD: usize = 26;
/// Squares of the index per degree: 5, so a square is 0.2° (22 km north to south).
const PER_DEGREE: f64 = 5.0;

/// A name in both languages of the app; the frontend shows the one it
/// speaks, and the search finds both ("Lissabon" and "Lisbon").
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Names {
    pub en: String,
    pub de: String,
}

/// Where a photo was taken, as far as the list knows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Place {
    /// A section of the city, as Warnemünde of Rostock; the search finds
    /// the photo by both names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district: Option<Names>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<Names>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<Names>,
    /// ISO 3166 code, `PT`; the frontend names it in its language.
    pub country: String,
}

/// The list, read once.
pub struct Places {
    data: Vec<u8>,
    ends: Vec<u32>,
    strings_at: usize,
    regions_at: usize,
    places_at: usize,
    /// Square (lat, lon) of 0.2° → the places in it, as record numbers.
    cells: HashMap<(i32, i32), Vec<u32>>,
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn i32_at(data: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

impl Places {
    /// Reads the list from its bytes; None if it is not one.
    pub fn parse(data: Vec<u8>) -> Option<Places> {
        if data.get(0..4)? != b"LKPL" || u32_at(&data, 4)? != 2 {
            return None;
        }
        let (strings, regions, places) =
            (u32_at(&data, 8)? as usize, u32_at(&data, 12)? as usize, u32_at(&data, 16)? as usize);
        let mut at = 20;
        let ends: Vec<u32> = (0..strings).map(|i| u32_at(&data, at + 4 * i)).collect::<Option<_>>()?;
        at += 4 * strings;
        let strings_at = at;
        at += *ends.last().unwrap_or(&0) as usize;
        let regions_at = at;
        at += 8 * regions;
        let places_at = at;
        if data.len() != places_at + RECORD * places {
            return None;
        }
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for i in 0..places {
            let r = places_at + RECORD * i;
            let cell = cell_of(i32_at(&data, r)? as f64 / 1e5, i32_at(&data, r + 4)? as f64 / 1e5);
            cells.entry(cell).or_default().push(i as u32);
        }
        Some(Places { data, ends, strings_at, regions_at, places_at, cells })
    }

    fn string(&self, i: u32) -> String {
        let i = i as usize;
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        let end = self.ends.get(i).copied().unwrap_or(0) as usize;
        String::from_utf8_lossy(&self.data[self.strings_at + start..self.strings_at + end]).into_owned()
    }

    fn names(&self, en: u32, de: u32) -> Names {
        Names { en: self.string(en), de: self.string(de) }
    }

    fn region(&self, i: u32) -> Option<Names> {
        if i == NONE {
            return None;
        }
        let at = self.regions_at + 8 * i as usize;
        Some(self.names(u32_at(&self.data, at)?, u32_at(&self.data, at + 4)?))
    }

    /// The place at `lat`, `lon` (degrees): the nearest town within 30 km,
    /// else only the region and country of one within 100 km, else None.
    pub fn at(&self, lat: f64, lon: f64) -> Option<Place> {
        if !lat.is_finite() || !lon.is_finite() || lat.abs() > 90.0 || lon.abs() > 180.0 || (lat, lon) == (0.0, 0.0) {
            return None;
        }
        let (clat, clon) = cell_of(lat, lon);
        let lon_cells = (360.0 * PER_DEGREE) as i32;
        // The narrow side of a square here, east to west.
        let square_km = 111.0 / PER_DEGREE * lat.to_radians().cos().max(0.05);
        let mut best: Option<(f64, usize)> = None;
        // Rings of squares around the photo, until no closer place can come.
        for ring in 0i32..=60 {
            if best.is_some_and(|(km, _)| km <= (ring - 1).max(0) as f64 * square_km) || (ring - 1) as f64 * square_km > REGION_KM {
                break;
            }
            for dlat in -ring..=ring {
                for dlon in -ring..=ring {
                    if dlat.abs() != ring && dlon.abs() != ring {
                        continue;
                    }
                    // Across the date line, -180° follows 179.8°.
                    let half = lon_cells / 2;
                    let cell = (clat + dlat, (clon + dlon + half).rem_euclid(lon_cells) - half);
                    let Some(list) = self.cells.get(&cell) else { continue };
                    for &i in list {
                        let r = self.places_at + RECORD * i as usize;
                        let (Some(plat), Some(plon)) = (i32_at(&self.data, r), i32_at(&self.data, r + 4)) else { continue };
                        let km = distance_km(lat, lon, plat as f64 / 1e5, plon as f64 / 1e5);
                        if best.is_none_or(|(b, _)| km < b) {
                            best = Some((km, i as usize));
                        }
                    }
                }
            }
        }
        let (km, i) = best.filter(|(km, _)| *km <= REGION_KM)?;
        let near = km <= CITY_KM;
        let r = self.places_at + RECORD * i;
        let name_at = |r: usize| self.names(u32_at(&self.data, r + 8).unwrap_or(0), u32_at(&self.data, r + 12).unwrap_or(0));
        // A section names its city too, and the city gives region and country.
        let parent = u32_at(&self.data, r + 22).filter(|&p| p != NONE).map(|p| self.places_at + RECORD * p as usize);
        let district = parent.filter(|_| near).map(|_| name_at(r));
        let r = parent.unwrap_or(r);
        let country = String::from_utf8_lossy(&self.data[r + 20..r + 22]).trim().to_owned();
        let city = near.then(|| name_at(r));
        Some(Place { district, city, region: self.region(u32_at(&self.data, r + 16)?), country })
    }
}

/// The square of the index a point is in.
fn cell_of(lat: f64, lon: f64) -> (i32, i32) {
    ((lat * PER_DEGREE).floor() as i32, (lon * PER_DEGREE).floor() as i32)
}

/// Great-circle distance.
fn distance_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    6371.0 * 2.0 * a.sqrt().min(1.0).asin()
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static PLACES: OnceLock<Option<Places>> = OnceLock::new();

/// Where the bundled list is (the app's resources); set at launch.
pub fn set_path(path: PathBuf) {
    let _ = PATH.set(path);
}

fn places() -> Option<&'static Places> {
    PLACES
        .get_or_init(|| {
            let path = PATH
                .get()
                .filter(|p| p.is_file())
                .cloned()
                .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/places.bin"));
            Places::parse(std::fs::read(path).ok()?)
        })
        .as_ref()
}

/// Places already looked up, by coordinates rounded to about 500 m: photos
/// come in heaps, and the timeline asks for 50,000 of them at once.
type Seen = std::sync::Mutex<HashMap<(i32, i32), Option<Place>>>;
static SEEN: OnceLock<Seen> = OnceLock::new();
const SEEN_MAX: usize = 200_000;

/// The place at these coordinates, if any; the list is read the first time.
pub fn place_at(lat: Option<f64>, lon: Option<f64>) -> Option<Place> {
    let (lat, lon) = (lat?, lon?);
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    let key = ((lat * 200.0).round() as i32, (lon * 200.0).round() as i32);
    let seen = SEEN.get_or_init(Default::default);
    if let Some(place) = seen.lock().unwrap().get(&key) {
        return place.clone();
    }
    let place = places()?.at(lat, lon);
    let mut seen = seen.lock().unwrap();
    if seen.len() >= SEEN_MAX {
        seen.clear();
    }
    seen.insert(key, place.clone());
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_50000_photos_quickly() {
        let started = std::time::Instant::now();
        for i in 0..50_000 {
            let _ = place_at(Some(48.0 + (i % 400) as f64 * 0.01), Some(11.0 + (i / 400) as f64 * 0.01));
        }
        assert!(started.elapsed().as_secs_f64() < 5.0, "{:?}", started.elapsed());
    }

    fn city(lat: f64, lon: f64) -> Option<(String, String, String, String, String)> {
        let p = place_at(Some(lat), Some(lon))?;
        let c = p.city?;
        let r = p.region.unwrap_or(Names { en: String::new(), de: String::new() });
        Some((c.en, c.de, r.en, r.de, p.country))
    }

    #[test]
    fn names_places_in_both_languages() {
        let (en, de, _, _, country) = city(48.137, 11.575).unwrap();
        assert_eq!((en.as_str(), de.as_str(), country.as_str()), ("Munich", "München", "DE"));
        let (_, _, region_en, region_de, country) = city(38.7223, -9.1393).unwrap();
        assert!(region_en.contains("Lisbon") && region_de.contains("Lissabon"), "{region_en} / {region_de}");
        assert_eq!(country, "PT");
        assert_eq!(city(54.178, 12.081).unwrap().4, "DE", "the Baltic coast");
    }

    #[test]
    fn a_section_of_a_city_names_the_city_too() {
        let p = place_at(Some(54.178), Some(12.083)).unwrap();
        assert_eq!(p.district.map(|d| d.de).as_deref(), Some("Warnemünde"));
        assert_eq!(p.city.map(|c| c.de).as_deref(), Some("Rostock"));
        assert_eq!(p.country, "DE");
    }

    #[test]
    fn the_open_sea_and_broken_data_have_no_place() {
        assert_eq!(place_at(Some(35.0), Some(-40.0)), None, "middle of the Atlantic");
        assert_eq!(place_at(Some(0.0), Some(0.0)), None);
        assert_eq!(place_at(Some(f64::NAN), Some(1.0)), None);
        assert_eq!(place_at(None, Some(1.0)), None);
    }

    #[test]
    fn looks_across_cell_borders_and_the_date_line() {
        // Fiji's Taveuni lies across 180°; a point just west of it finds a place.
        assert!(place_at(Some(-16.8), Some(179.99)).is_some() || place_at(Some(-16.8), Some(-179.99)).is_some());
        // Right on a whole degree, the place may be in the next square.
        assert!(city(48.0, 11.0).is_some());
    }

    #[test]
    fn reads_the_list_quickly() {
        let started = std::time::Instant::now();
        let data = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/places.bin")).unwrap();
        let places = Places::parse(data).unwrap();
        assert!(places.at(52.52, 13.405).is_some());
        // Generous for a debug build; a release build takes a fraction.
        assert!(started.elapsed().as_millis() < 2000, "{:?}", started.elapsed());
        assert!(Places::parse(b"LKPL nonsense".to_vec()).is_none());
    }
}
