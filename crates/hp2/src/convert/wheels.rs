//! The donor's wheel and brake as Underground draws them.

use super::model::Mesh;
use crate::donor::{Car, Solid, Tri};
use crate::vec3::{V3, bounds, cross, dot, mul, sub, wide};

/// Underground stretches its wheel model's y by the record's width / this (Speed.exe 0x6f1ccc).
pub const MODEL_WIDTH: f64 = 0.184;
/// The marker in a wheel model whose y is where the brake goes (0x56b8f8).
const BRAKE_MARKER: u32 = 0xea8dfb05;
/// The corners of a circle.
const SEGMENTS: u32 = 24;

pub struct Mat {
    pub texture: Option<u32>,
    pub light: Option<u32>,
    pub flags: u32,
    pub tris: Vec<Tri>,
    /// A circle made of a square.
    pub disc: bool,
}
/// A wheel or a brake, the squares that stand for discs made real circles.
pub struct Wheel {
    pub mesh: Mesh,
    pub uv: Vec<[f64; 2]>,
    pub mats: Vec<Mat>,
}

/// A flat set of triangles: its corners, and the way it faces.
struct Flat {
    corners: Vec<u32>,
    tris: Vec<Tri>,
    axis: usize,
}
fn flat(tris: Vec<Tri>, pos: &[V3]) -> Option<Flat> {
    let mut corners = tris.concat();
    corners.sort();
    corners.dedup();
    let (lo, hi) = bounds(corners.iter().map(|&v| pos[v as usize]))?;
    let size = sub(hi, lo);
    let axis = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b]))?;
    (size[axis] < 1e-3).then_some(Flat { corners, tris, axis })
}

/// The squares of a material that stand for a disc: Underground cuts its dark disc behind the rim round by its picture's
/// alpha, HP2 draws the skin opaque and the corners would stand out of the tyre. A tyre's: every flat pair of triangles that
/// reaches out of the tyre's circle, alone or among others of the material (the 240SX's near wheel, the Eclipse's middle
/// one), whatever its corners' alpha (the Supra's far one). Any: a flat quad whose picture is see-through at its corners.
fn squares(m: &crate::donor::Material, pos: &[V3], uv: &[[f64; 2]], donor: &Car, tyre: bool) -> Vec<Flat> {
    if tyre {
        let (lo, hi) = bounds(pos.iter().copied()).unwrap();
        let (mid, r) = ([(hi[0] + lo[0]) / 2.0, (hi[2] + lo[2]) / 2.0], (hi[0] - lo[0]) / 2.0);
        let outside = |v: &&u32| {
            let p = pos[**v as usize];
            (p[0] - mid[0]).hypot(p[2] - mid[1]) > 1.25 * r
        };
        let depth = |t: &Tri| {
            let y = t.map(|v| pos[v as usize][1]);
            ((y[0] + y[1] + y[2]) / 3.0 * 1000.0).round_ties_even() as i64
        };
        let mut found = std::collections::BTreeMap::<i64, Vec<Tri>>::new();
        for t in m.tris.iter().filter(|t| t.iter().filter(outside).count() >= 2) {
            found.entry(depth(t)).or_default().push(*t);
        }
        let found: Vec<Flat> = found.into_values().filter_map(|t| flat(t, pos)).filter(|q| q.axis == 1).collect();
        if !found.is_empty() {
            return found;
        }
    }
    let Some(pic) = donor.picture(m.texture).0.filter(|_| m.tris.len() <= 4) else { return Vec::new() };
    let clear = |v: &u32| {
        let at = |k: usize, n: usize| ((uv[*v as usize][k].rem_euclid(1.0) * n as f64) as usize).min(n - 1);
        pic.at(at(0, pic.w), at(1, pic.h))[3] == 0
    };
    flat(m.tris.clone(), pos).into_iter().filter(|q| q.corners.iter().all(clear)).collect()
}

/// a, b, c of the plane z = a x + b y + c nearest the points.
fn plane(x: &[f64], y: &[f64], z: &[f64]) -> [f64; 3] {
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (mx, my, mz) = (mean(x), mean(y), mean(z));
    let sum = |f: &dyn Fn(usize) -> f64| (0..x.len()).map(f).sum::<f64>();
    let (xx, yy, xy) = (sum(&|i| (x[i] - mx).powi(2)), sum(&|i| (y[i] - my).powi(2)), sum(&|i| (x[i] - mx) * (y[i] - my)));
    let (xz, yz) = (sum(&|i| (x[i] - mx) * (z[i] - mz)), sum(&|i| (y[i] - my) * (z[i] - mz)));
    let det = xx * yy - xy * xy;
    let (a, b) = ((xz * yy - yz * xy) / det, (yz * xx - xz * xy) / det);
    [a, b, mz - a * mx - b * my]
}

impl Wheel {
    pub fn of(s: &Solid, donor: &Car, tyre: bool) -> Wheel {
        let mut pos: Vec<V3> = s.pos.iter().map(|p| wide(*p)).collect();
        let mut normal: Vec<V3> = if s.normal.is_empty() { vec![[0.0; 3]; pos.len()] } else { s.normal.iter().map(|n| wide(*n)).collect() };
        let mut uv: Vec<[f64; 2]> = if s.uv.is_empty() { vec![[0.0; 2]; pos.len()] } else { s.uv.iter().map(|u| u.map(f64::from)).collect() };
        let own = pos.clone();
        let mut mats = Vec::new();
        for m in s.materials.iter().filter(|m| !m.tris.is_empty()) {
            let squares = squares(m, &own, &uv, donor, tyre);
            let rest: Vec<Tri> = m.tris.iter().filter(|t| !squares.iter().any(|q| q.tris.contains(t))).copied().collect();
            if !rest.is_empty() {
                mats.push(Mat { texture: m.texture, light: m.light, flags: m.flags, tris: rest, disc: false });
            }
            for q in squares {
                // the circle in the square's plane, its places in the picture by the square's own affine mapping
                let [a, b]: [usize; 2] = (0..3).filter(|k| *k != q.axis).collect::<Vec<_>>().try_into().unwrap();
                let of = |k: usize| q.corners.iter().map(|&v| own[v as usize][k]).collect::<Vec<f64>>();
                let (lo, hi) = bounds(q.corners.iter().map(|&v| own[v as usize])).unwrap();
                let centre: V3 = std::array::from_fn(|k| (hi[k] + lo[k]) / 2.0);
                let r = (hi[a] - lo[a]).min(hi[b] - lo[b]) / 2.0;
                let into = [0, 1].map(|k| plane(&of(a), &of(b), &q.corners.iter().map(|&v| uv[v as usize][k]).collect::<Vec<_>>()));
                let mut ring = vec![centre];
                ring.extend((0..SEGMENTS).map(|i| {
                    let t = i as f64 * (2.0 * std::f64::consts::PI / SEGMENTS as f64);
                    let mut p = centre;
                    p[a] += r * t.cos();
                    p[b] += r * t.sin();
                    p
                }));
                let mean = |k: usize| q.corners.iter().map(|&v| normal[v as usize][k]).sum::<f64>() / q.corners.len() as f64;
                let n = [mean(0), mean(1), mean(2)];
                let c = q.tris[0].map(|v| own[v as usize]);
                let face = cross(sub(c[1], c[0]), sub(c[2], c[0])); // the square's own winding, kept
                let turned = dot(cross(sub(ring[1], ring[0]), sub(ring[2], ring[0])), face) < 0.0;
                let count = pos.len() as u32;
                let fan = (0..SEGMENTS).map(|k| (1 + k, 1 + (k + 1) % SEGMENTS)).map(|(k, l)| if turned { [0, l, k] } else { [0, k, l] });
                mats.push(Mat { texture: m.texture, light: m.light, flags: m.flags, tris: fan.map(|t| t.map(|i| i + count)).collect(), disc: true });
                // (rounded: the picture's very edge is its last texel's, not a hair short of it)
                uv.extend(ring.iter().map(|p| into.map(|m| ((p[a] * m[0] + p[b] * m[1] + m[2]) * 1e12).round() / 1e12)));
                normal.extend(std::iter::repeat_n(n, ring.len()));
                pos.extend(ring);
            }
        }
        Wheel { mesh: Mesh { pos, normal, shade: Vec::new() }, uv, mats }
    }

    /// The tyre as Underground draws it, about the wheel's centre: y * width / 0.184 - width / 2 (its outer face at
    /// -width / 2, a right wheel), x and z as they are (its own radius; the solid's pivot, 0.961 on the 350Z, is not
    /// applied: the game does not apply pivots, its spoilers' are metres off). s: the whole car's scale.
    pub fn tyre(&self, width: f64, s: f64) -> Mesh {
        let k = width / MODEL_WIDTH;
        let pos = self.mesh.pos.iter().map(|p| mul([p[0], p[1] * k - width / 2.0, p[2]], s)).collect();
        let normal = self.mesh.normal.iter().map(|n| {
            let n = [n[0], n[1] / k, n[2]];
            let l = dot(n, n).sqrt();
            if l > 1e-9 { n.map(|x| x / l) } else { n }
        });
        Mesh { pos, normal: normal.collect(), shade: Vec::new() }
    }
    /// The brake as Underground draws it (Speed.exe 0x56fb6b), about the drawn wheel's centre: as it is (a right one, HP2
    /// mirrors it in y for the left as Underground does), moved in by `depth` from the outer face of the tyre model HP2 draws
    /// there, of width `drawn`.
    pub fn brake(&self, depth: f64, drawn: f64, s: f64) -> Mesh {
        let by = depth - drawn / 2.0;
        let pos = self.mesh.pos.iter().map(|p| mul([p[0], p[1] + by, p[2]], s)).collect();
        Mesh { pos, normal: self.mesh.normal.clone(), shade: Vec::new() }
    }
}

/// How far in from the outer face of a wheel of this width the brake goes: the model's marker stretched with the tyre, or the
/// tyre's middle without a marker.
pub fn brake_depth(wheel: &Solid, width: f64) -> f64 {
    let y = wheel.frames.iter().find(|f| f.0 == BRAKE_MARKER).map_or(0.0, |f| f.1[3][1] as f64);
    if y != 0.0 { y * width / MODEL_WIDTH } else { width / 2.0 }
}
