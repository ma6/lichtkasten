//! Pure measures for "Tidy Up" (#42, #43): sharpness and exposure from grey
//! pixels, the distance of two feature prints, groups of similar shots and
//! which one of a group to keep. No system calls, all tested.

use serde::Serialize;

/// What one photo measured; stored in the index as a cache.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// Variance of the Laplacian in the sharpest of 4 × 4 tiles, at 512 px.
    pub sharpness: f32,
    /// Mean brightness, 0 to 255.
    pub brightness: f32,
    /// Share of nearly black pixels, 0 to 1.
    pub dark: f32,
    /// Share of nearly white pixels, 0 to 1.
    pub bright: f32,
    /// Mean capture quality of the faces (0 to 1), None without faces.
    pub faces: Option<f32>,
    /// macOS's aesthetics score (−1 to 1), from macOS 15 on.
    pub aesthetics: Option<f32>,
    /// macOS sees a document, screenshot or the like, not a photo (from
    /// macOS 15 on); such pictures are never called failed.
    pub utility: bool,
    /// The feature print, scaled to length 1; empty if Vision had none.
    pub print: Vec<f32>,
}

/// Why a photo counts as failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Flaw {
    Blurry,
    TooDark,
    TooBright,
}

/// Why the suggestion of a group was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    MostStars,
    Sharpest,
    BestExposure,
    BestFaces,
    BestOverall,
}

// The thresholds, calibrated on real folders (docs/entwicklung.md).

/// Below this sharpness (in the sharpest tile) a photo is blurry.
pub const BLURRY: f32 = 40.0;
/// Viel zu dunkel: mean below this and most pixels nearly black.
const DARK_MEAN: f32 = 30.0;
const DARK_SHARE: f32 = 0.6;
/// Viel zu hell: mean above this and most pixels nearly white.
const BRIGHT_MEAN: f32 = 225.0;
const BRIGHT_SHARE: f32 = 0.6;
/// A far too dark or bright photo also has little detail left; graphics on
/// white and night shots with lights have plenty.
const LITTLE_DETAIL: f32 = 800.0;
/// Shots further apart than this (seconds) are not one group.
pub const GROUP_GAP: i64 = 60;
/// Feature prints closer than this (unit vectors, 0 to 2) show the same.
pub const SIMILAR: f32 = 0.65;
/// Shots this close in time (seconds) may differ a little more: a second
/// try right after the first often has another framing.
const QUICK: i64 = 10;
const SIMILAR_QUICK: f32 = 0.74;

const NEARLY_BLACK: u8 = 20;
const NEARLY_WHITE: u8 = 235;
const TILES: usize = 4;

/// Sharpness and exposure of a grey image (one byte a pixel, rows of `width`).
pub fn measure_gray(pixels: &[u8], width: usize, height: usize) -> Analysis {
    let mut analysis = Analysis::default();
    if width < 3 || height < 3 || pixels.len() < width * height {
        return analysis;
    }
    let total = (width * height) as f32;
    let (mut sum, mut dark, mut bright) = (0u64, 0u32, 0u32);
    for &p in &pixels[..width * height] {
        sum += u64::from(p);
        dark += u32::from(p < NEARLY_BLACK);
        bright += u32::from(p > NEARLY_WHITE);
    }
    analysis.brightness = sum as f32 / total;
    analysis.dark = dark as f32 / total;
    analysis.bright = bright as f32 / total;

    // Variance of the 4-neighbour Laplacian, per tile.
    let mut sums = [[(0f64, 0f64, 0u32); TILES]; TILES];
    for y in 1..height - 1 {
        let ty = (y * TILES / height).min(TILES - 1);
        for x in 1..width - 1 {
            let at = |dx: isize, dy: isize| {
                f64::from(pixels[(y as isize + dy) as usize * width + (x as isize + dx) as usize])
            };
            let lap = at(-1, 0) + at(1, 0) + at(0, -1) + at(0, 1) - 4.0 * at(0, 0);
            let tile = &mut sums[ty][(x * TILES / width).min(TILES - 1)];
            tile.0 += lap;
            tile.1 += lap * lap;
            tile.2 += 1;
        }
    }
    analysis.sharpness = sums
        .iter()
        .flatten()
        .filter(|t| t.2 > 0)
        .map(|&(s, q, n)| {
            let mean = s / f64::from(n);
            (q / f64::from(n) - mean * mean) as f32
        })
        .fold(0.0, f32::max);
    analysis
}

/// What is wrong with a photo, if anything; exposure before sharpness, as a
/// dark photo has little detail anyway.
pub fn flaw_of(a: &Analysis) -> Option<Flaw> {
    if a.utility {
        None
    } else if a.brightness < DARK_MEAN && a.dark > DARK_SHARE && a.sharpness < LITTLE_DETAIL {
        Some(Flaw::TooDark)
    } else if a.brightness > BRIGHT_MEAN && a.bright > BRIGHT_SHARE && a.sharpness < LITTLE_DETAIL {
        Some(Flaw::TooBright)
    } else if a.sharpness < BLURRY {
        Some(Flaw::Blurry)
    } else {
        None
    }
}

/// Scales a feature print to length 1, so that prints of every Vision
/// revision compare on one scale.
pub fn unit(mut print: Vec<f32>) -> Vec<f32> {
    let length = print.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 0.0 {
        print.iter_mut().for_each(|v| *v /= length);
    }
    print
}

/// Distance of two unit prints; None if they cannot be compared.
pub fn distance(a: &[f32], b: &[f32]) -> Option<f32> {
    (!a.is_empty() && a.len() == b.len()).then(|| a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt())
}

/// One photo as grouping sees it.
pub struct Shot<'a> {
    /// Seconds, from the capture date or else the file's date.
    pub time: i64,
    pub print: &'a [f32],
}

/// Groups of similar shots (indexes into `shots`, two or more each): taken
/// at most `GROUP_GAP` apart one after the other and showing the same, as
/// the previous shot or the group's first.
pub fn groups(shots: &[Shot]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..shots.len()).collect();
    order.sort_by_key(|&i| shots[i].time);
    let mut out = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for i in order {
        let joins = current.last().is_some_and(|&prev| {
            let gap = shots[i].time - shots[prev].time;
            let limit = if gap <= QUICK { SIMILAR_QUICK } else { SIMILAR };
            let near = |j: usize| distance(shots[i].print, shots[j].print).is_some_and(|d| d < limit);
            gap <= GROUP_GAP && (near(prev) || near(current[0]))
        });
        if !joins {
            if current.len() > 1 {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
        }
        current.push(i);
    }
    if current.len() > 1 {
        out.push(current);
    }
    out
}

/// One member of a group as the suggestion sees it.
pub struct Candidate<'a> {
    pub rating: u8,
    pub analysis: &'a Analysis,
}

/// The one to keep of a group (index into `members`) and why. Stars win;
/// else sharpness, exposure, faces and the aesthetics score.
pub fn suggest(members: &[Candidate]) -> (usize, Reason) {
    if members.is_empty() {
        return (0, Reason::Sharpest);
    }
    let top = members.iter().map(|c| c.rating).max().unwrap_or(0);
    let pool: Vec<usize> = (0..members.len()).filter(|&i| members[i].rating == top).collect();

    // Each part from 0 to 1: sharpness relative to the group's sharpest (on
    // a log scale, as it spans orders of magnitude), the others absolute.
    let max_sharp = pool.iter().map(|&i| members[i].analysis.sharpness.max(0.0).ln_1p()).fold(0.0, f32::max);
    let sharp: Vec<f32> = pool
        .iter()
        .map(|&i| if max_sharp > 0.0 { members[i].analysis.sharpness.max(0.0).ln_1p() / max_sharp } else { 1.0 })
        .collect();
    let exposure: Vec<f32> = pool.iter().map(|&i| exposure_score(members[i].analysis).clamp(0.0, 1.0)).collect();
    let faces_raw: Vec<Option<f32>> = pool.iter().map(|&i| members[i].analysis.faces).collect();
    let faces: Vec<f32> = faces_raw.iter().map(|f| f.unwrap_or(0.0)).collect();
    let aesthetics_raw: Vec<Option<f32>> = pool.iter().map(|&i| members[i].analysis.aesthetics).collect();
    let aesthetics: Vec<f32> = aesthetics_raw.iter().map(|a| a.map_or(0.0, |a| (a + 1.0) / 2.0)).collect();
    let has_faces = faces_raw.iter().any(Option::is_some);
    let has_aesthetics = aesthetics_raw.iter().any(Option::is_some);

    let weights = [0.45, 0.2, if has_faces { 0.2 } else { 0.0 }, if has_aesthetics { 0.15 } else { 0.0 }];
    let parts = |k: usize| [sharp[k], exposure[k], faces[k], aesthetics[k]];
    let score = |k: usize| parts(k).iter().zip(weights).map(|(p, w)| p * w).sum::<f32>();
    let best = (0..pool.len()).max_by(|&a, &b| score(a).total_cmp(&score(b))).unwrap_or(0);

    let reason = if top > 0 && pool.len() < members.len() {
        Reason::MostStars
    } else {
        // The part where the choice is furthest ahead of the others.
        let n = pool.len() as f32;
        let lead = |part: usize| {
            let mean = (0..pool.len()).map(|k| parts(k)[part]).sum::<f32>() / n;
            (parts(best)[part] - mean) * weights[part]
        };
        let part = (0..4).max_by(|&a, &b| lead(a).total_cmp(&lead(b))).unwrap_or(0);
        [Reason::Sharpest, Reason::BestExposure, Reason::BestFaces, Reason::BestOverall][part]
    };
    (pool[best], reason)
}

/// 1 for a mid-grey mean without clipping, less the further off.
fn exposure_score(a: &Analysis) -> f32 {
    1.0 - ((a.brightness - 118.0).abs() / 118.0) - a.dark - a.bright
}

/// Seconds of a capture date like `2023-08-12T14:32:10` (days counted from
/// 1970, without time zones: only differences matter).
pub fn seconds_of(taken: &str) -> Option<i64> {
    let num = |range: std::ops::Range<usize>| taken.get(range)?.parse::<i64>().ok();
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, min, s) = (num(11..13).unwrap_or(0), num(14..16).unwrap_or(0), num(17..19).unwrap_or(0));
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, f: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).map(|(x, y)| f(x, y)).collect()
    }

    #[test]
    fn sharp_edges_measure_higher_than_soft_ones() {
        let sharp = image(64, 64, |x, y| if (x / 4 + y / 4) % 2 == 0 { 30 } else { 220 });
        let soft = image(64, 64, |x, _| (60.0 + 120.0 * ((x as f32) / 20.0).sin().abs()) as u8);
        let a = measure_gray(&sharp, 64, 64);
        let b = measure_gray(&soft, 64, 64);
        assert!(a.sharpness > 1000.0, "{}", a.sharpness);
        assert!(b.sharpness < BLURRY, "{}", b.sharpness);
        assert_eq!(flaw_of(&b), Some(Flaw::Blurry));
        assert_eq!(flaw_of(&a), None);
    }

    #[test]
    fn a_sharp_corner_is_enough() {
        // A portrait: sharp subject in one tile, the rest smooth.
        let photo = image(64, 64, |x, y| if x < 16 && y < 16 && (x + y) % 2 == 0 { 250 } else { 120 });
        assert_eq!(flaw_of(&measure_gray(&photo, 64, 64)), None);
    }

    #[test]
    fn extreme_exposure_counts_mild_does_not() {
        let black = measure_gray(&image(32, 32, |_, _| 5), 32, 32);
        let white = measure_gray(&image(32, 32, |_, _| 250), 32, 32);
        assert_eq!(flaw_of(&black), Some(Flaw::TooDark));
        assert_eq!(flaw_of(&white), Some(Flaw::TooBright));
        let dim = measure_gray(&image(32, 32, |x, y| if (x + y) % 2 == 0 { 20 } else { 90 }), 32, 32);
        assert_ne!(flaw_of(&dim), Some(Flaw::TooDark));
        assert!((black.dark - 1.0).abs() < 1e-6 && black.brightness < 6.0);
        // Black text on white: bright, but full of detail.
        let page = measure_gray(&image(32, 32, |x, y| if y % 8 == 0 && x % 2 == 0 { 0 } else { 255 }), 32, 32);
        assert_eq!(flaw_of(&page), None, "{page:?}");
        assert_eq!(flaw_of(&Analysis { utility: true, ..black }), None, "a screenshot is not a failed photo");
    }

    #[test]
    fn tiny_images_measure_nothing() {
        assert_eq!(measure_gray(&[1, 2], 2, 1), Analysis::default());
    }

    #[test]
    fn prints_compare_as_unit_vectors() {
        let a = unit(vec![3.0, 4.0]);
        assert!((a[0] - 0.6).abs() < 1e-6);
        assert_eq!(distance(&a, &a), Some(0.0));
        assert!((distance(&unit(vec![1.0, 0.0]), &unit(vec![0.0, 2.0])).unwrap() - 2f32.sqrt()).abs() < 1e-6);
        assert_eq!(distance(&a, &[1.0]), None);
        assert_eq!(distance(&[], &[]), None);
    }

    #[test]
    fn groups_need_time_and_likeness() {
        let same = unit(vec![1.0, 0.0, 0.0]);
        let close = unit(vec![1.0, 0.2, 0.0]);
        let other = unit(vec![0.0, 1.0, 0.0]);
        let shots = [
            Shot { time: 100, print: &same },
            Shot { time: 0, print: &same },
            Shot { time: 10, print: &close },
            Shot { time: 20, print: &other },
            Shot { time: 30, print: &same },
            Shot { time: 500, print: &same },
            Shot { time: 510, print: &[] },
        ];
        // Sorted by time: 0 same, 10 close, 20 other, 30 same, 100 same, …
        // 0 and 10 group; 20 breaks; 30 and 100 are 70 s apart.
        assert_eq!(groups(&shots), vec![vec![1, 2]]);
        let chain = [Shot { time: 0, print: &same }, Shot { time: 50, print: &close }, Shot { time: 100, print: &same }];
        assert_eq!(groups(&chain), vec![vec![0, 1, 2]], "a chain of short gaps stays one group");
        // 0.7 apart: one group only if taken right after each other.
        let a = unit(vec![1.0, 0.0]);
        let angle = 2.0 * 0.35f32.asin();
        let b = vec![angle.cos(), angle.sin()];
        assert!((distance(&a, &b).unwrap() - 0.7).abs() < 0.01);
        assert_eq!(groups(&[Shot { time: 0, print: &a }, Shot { time: 5, print: &b }]).len(), 1);
        assert!(groups(&[Shot { time: 0, print: &a }, Shot { time: 30, print: &b }]).is_empty());
    }

    fn analysis(sharpness: f32, brightness: f32) -> Analysis {
        Analysis { sharpness, brightness, ..Analysis::default() }
    }

    #[test]
    fn the_sharpest_is_suggested_unless_one_has_more_stars() {
        let (a, b, c) = (analysis(50.0, 118.0), analysis(900.0, 118.0), analysis(300.0, 118.0));
        let plain = [
            Candidate { rating: 0, analysis: &a },
            Candidate { rating: 0, analysis: &b },
            Candidate { rating: 0, analysis: &c },
        ];
        assert_eq!(suggest(&plain), (1, Reason::Sharpest));
        let starred = [
            Candidate { rating: 0, analysis: &a },
            Candidate { rating: 0, analysis: &b },
            Candidate { rating: 3, analysis: &c },
        ];
        assert_eq!(suggest(&starred), (2, Reason::MostStars));
    }

    #[test]
    fn exposure_decides_between_equally_sharp_ones() {
        let (a, b) = (analysis(500.0, 40.0), analysis(500.0, 120.0));
        let members = [Candidate { rating: 0, analysis: &a }, Candidate { rating: 0, analysis: &b }];
        assert_eq!(suggest(&members), (1, Reason::BestExposure));
    }

    #[test]
    fn faces_count_when_there_are_some() {
        let a = Analysis { faces: Some(0.2), ..analysis(500.0, 118.0) };
        let b = Analysis { faces: Some(0.8), ..analysis(480.0, 118.0) };
        let members = [Candidate { rating: 0, analysis: &a }, Candidate { rating: 0, analysis: &b }];
        assert_eq!(suggest(&members), (1, Reason::BestFaces));
    }

    #[test]
    fn capture_dates_become_seconds() {
        assert_eq!(seconds_of("1970-01-01T00:00:00"), Some(0));
        assert_eq!(seconds_of("1970-01-02T00:00:10"), Some(86_410));
        assert_eq!(seconds_of("2024-03-01T00:00:00").unwrap() - seconds_of("2024-02-28T00:00:00").unwrap(), 2 * 86_400);
        assert_eq!(seconds_of("kaputt"), None);
    }
}
