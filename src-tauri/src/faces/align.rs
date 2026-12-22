//! A face set straight for the face model (#50): five points (eyes, nose
//! tip, mouth corners) are moved onto the 112 × 112 template SFace and
//! ArcFace were trained on, by the similarity (turn, scale, shift) that
//! fits them best. Pure and platform-free; Vision finds the points.

/// The side of the aligned face.
pub const SIDE: usize = 112;

/// Where the five points sit in the aligned face: left eye, right eye, nose
/// tip, left and right mouth corner (left and right as seen in the image).
const TEMPLATE: [(f64, f64); 5] =
    [(38.2946, 51.6963), (73.5318, 51.5014), (56.0252, 71.7366), (41.5493, 92.3655), (70.7299, 92.2041)];

/// A similarity: `(x, y) ↦ (a·x − b·y + tx, b·x + a·y + ty)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Similarity {
    a: f64,
    b: f64,
    tx: f64,
    ty: f64,
}

impl Similarity {
    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (self.a * x - self.b * y + self.tx, self.b * x + self.a * y + self.ty)
    }

    /// The other way round; None if it squashes everything to a point.
    pub fn inverse(&self) -> Option<Similarity> {
        let d = self.a * self.a + self.b * self.b;
        if d < 1e-12 {
            return None;
        }
        let (a, b) = (self.a / d, -self.b / d);
        Some(Similarity { a, b, tx: -(a * self.tx - b * self.ty), ty: -(b * self.tx + a * self.ty) })
    }
}

/// The similarity that moves `from` onto `to` best (least squares, after
/// Umeyama); None for points all in one place.
pub fn fit(from: &[(f64, f64)], to: &[(f64, f64)]) -> Option<Similarity> {
    let n = from.len().min(to.len()) as f64;
    if n < 2.0 {
        return None;
    }
    let mean = |p: &[(f64, f64)]| {
        let (sx, sy) = p.iter().fold((0.0, 0.0), |(sx, sy), (x, y)| (sx + x, sy + y));
        (sx / n, sy / n)
    };
    let (fx, fy) = mean(from);
    let (tx, ty) = mean(to);
    let (mut dot, mut cross, mut norm) = (0.0, 0.0, 0.0);
    for ((x, y), (u, v)) in from.iter().zip(to) {
        let (px, py, qx, qy) = (x - fx, y - fy, u - tx, v - ty);
        dot += px * qx + py * qy;
        cross += px * qy - py * qx;
        norm += px * px + py * py;
    }
    if norm < 1e-9 {
        return None;
    }
    let (a, b) = (dot / norm, cross / norm);
    Some(Similarity { a, b, tx: tx - (a * fx - b * fy), ty: ty - (b * fx + a * fy) })
}

/// The aligned face from an RGBA image (`width × height`, rows from the
/// top, 4 bytes a pixel) and its five points in pixels: RGB values 0–255,
/// channel after channel (NCHW), as SFace takes them. None if the points
/// do not make a face.
pub fn aligned(rgba: &[u8], width: usize, height: usize, points: &[(f64, f64); 5]) -> Option<Vec<f32>> {
    if rgba.len() < width * height * 4 || width == 0 || height == 0 {
        return None;
    }
    let back = fit(points, &TEMPLATE)?.inverse()?;
    let mut out = vec![0.0f32; 3 * SIDE * SIDE];
    let pixel = |x: isize, y: isize, c: usize| -> f64 {
        // Outside the photo: black, as OpenCV does.
        if x < 0 || y < 0 || x as usize >= width || y as usize >= height {
            return 0.0;
        }
        f64::from(rgba[(y as usize * width + x as usize) * 4 + c])
    };
    for v in 0..SIDE {
        for u in 0..SIDE {
            let (x, y) = back.apply((u as f64, v as f64));
            let (x0, y0) = (x.floor(), y.floor());
            let (dx, dy) = (x - x0, y - y0);
            let (x0, y0) = (x0 as isize, y0 as isize);
            for c in 0..3 {
                let top = pixel(x0, y0, c) * (1.0 - dx) + pixel(x0 + 1, y0, c) * dx;
                let bottom = pixel(x0, y0 + 1, c) * (1.0 - dx) + pixel(x0 + 1, y0 + 1, c) * dx;
                out[c * SIDE * SIDE + v * SIDE + u] = (top * (1.0 - dy) + bottom * dy) as f32;
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
    }

    #[test]
    fn the_template_fits_itself() {
        let s = fit(&TEMPLATE, &TEMPLATE).unwrap();
        for p in TEMPLATE {
            assert!(close(s.apply(p), p));
        }
    }

    #[test]
    fn finds_back_a_turned_scaled_and_shifted_face() {
        let (angle, scale) = (0.3f64, 2.5);
        let moved: Vec<(f64, f64)> = TEMPLATE
            .iter()
            .map(|&(x, y)| {
                let (c, s) = (angle.cos() * scale, angle.sin() * scale);
                (c * x - s * y + 400.0, s * x + c * y + 120.0)
            })
            .collect();
        let s = fit(&moved, &TEMPLATE).unwrap();
        for (m, t) in moved.iter().zip(TEMPLATE) {
            assert!(close(s.apply(*m), t), "{:?} vs {t:?}", s.apply(*m));
        }
        let back = s.inverse().unwrap();
        assert!(close(back.apply(TEMPLATE[2]), moved[2]));
    }

    #[test]
    fn points_in_one_place_make_no_face() {
        assert_eq!(fit(&[(1.0, 1.0); 5], &TEMPLATE), None);
    }

    #[test]
    fn samples_the_photo_where_the_face_is() {
        // A 224 × 224 photo, left half red, right half blue; the face is
        // the template at twice the size, so the aligned face splits the
        // same way at u = 56.
        let (w, h) = (224, 224);
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                if x < 112 { rgba[i] = 200 } else { rgba[i + 2] = 100 }
            }
        }
        let points = TEMPLATE.map(|(x, y)| (x * 2.0, y * 2.0));
        let face = aligned(&rgba, w, h, &points).unwrap();
        let at = |c: usize, u: usize, v: usize| face[c * SIDE * SIDE + v * SIDE + u];
        assert_eq!(at(0, 10, 50), 200.0, "red on the left");
        assert_eq!(at(2, 10, 50), 0.0);
        assert_eq!(at(2, 100, 50), 100.0, "blue on the right");
        assert_eq!(at(0, 100, 50), 0.0);
    }
}
