//! Points and directions.

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}
pub fn div(a: V3, k: f64) -> V3 {
    a.map(|x| x / k)
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn wide(a: [f32; 3]) -> V3 {
    a.map(f64::from)
}

/// The least and the greatest of points; none without points.
pub fn bounds(points: impl IntoIterator<Item = V3>) -> Option<(V3, V3)> {
    points.into_iter().fold(None, |b, p| {
        let (lo, hi) = b.unwrap_or((p, p));
        Some((std::array::from_fn(|k| f64::min(lo[k], p[k])), std::array::from_fn(|k| f64::max(hi[k], p[k]))))
    })
}

/// A place in the car or the world: three rows and an offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub rows: [V3; 3],
    pub at: V3,
}
impl Matrix {
    pub const ONE: Matrix = Matrix { rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at: [0.0; 3] };

    pub fn point(&self, p: V3) -> V3 {
        std::array::from_fn(|i| self.rows[i][0] * p[0] + self.rows[i][1] * p[1] + self.rows[i][2] * p[2] + self.at[i])
    }
    pub fn turn(&self, n: V3) -> V3 {
        self.rows.map(|r| r[0] * n[0] + r[1] * n[1] + r[2] * n[2])
    }
}

/// For each point the nearest of `refs`; of equal distances the first. Without refs: 0.
pub fn nearest_index(points: &[V3], refs: &[V3]) -> Vec<usize> {
    use rayon::prelude::*;
    let mut order: Vec<usize> = (0..refs.len()).collect();
    order.sort_by(|&a, &b| refs[a][0].total_cmp(&refs[b][0]));
    let xs: Vec<f64> = order.iter().map(|&i| refs[i][0]).collect();
    points
        .par_iter()
        .with_min_len(256)
        .map(|p| {
            let mut best = (f64::INFINITY, 0);
            let mut look = |k: usize| {
                let (i, dx) = (order[k], p[0] - xs[k]);
                if dx * dx > best.0 {
                    return false; // and so are the ones beyond it
                }
                let (dy, dz) = (p[1] - refs[i][1], p[2] - refs[i][2]);
                let d = dx * dx + dy * dy + dz * dz;
                if d < best.0 || (d == best.0 && i < best.1) {
                    best = (d, i);
                }
                true
            };
            let from = xs.partition_point(|&x| x < p[0]);
            let (mut l, mut r) = (from, from);
            let (mut left, mut right) = (true, true);
            while left || right {
                left = left && l > 0 && look(l - 1);
                l -= left as usize;
                right = right && r < xs.len() && look(r);
                r += right as usize;
            }
            best.1
        })
        .collect()
}
