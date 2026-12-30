//! See-through pictures laid over the body. HP2 draws its skins solid, so such a picture gets what lies behind it. Behind
//! most is the paint (Atlas::decals, a colour a skin). For the others (the Sentra's and the Civic's emblems on their black
//! grilles, the stickers on the windows) what is behind is looked up texel by texel.

use std::collections::BTreeSet;
use std::sync::Arc;

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::atlas::SkinParts;
use super::special;
use crate::donor::{Car, Kind, Material, Solid, Tri};
use crate::num;
use crate::pic::Pic;
use crate::vec3::{V3, add, cross, dot, mul, norm, sub, wide};

/// How far behind a badge the body is looked for, in metres.
const DEPTH: f64 = 0.06;
/// A window as seen from outside.
const WINDOW: f64 = 12.0;

/// One such picture: its cut-out of the texture, and what lies behind it: a colour and the paint's share, a texel.
pub struct Badge {
    pub pic: Arc<Pic>,
    pub fixed: Vec<V3>,
    pub paint: Vec<f64>,
    /// The cut-out's texels of the texture: from and to.
    from: [i64; 2],
    to: [i64; 2],
    size: [f64; 2],
}
impl Badge {
    /// A place in the texture as one in the cut-out.
    pub fn uv(&self, uv: [f32; 2]) -> [f64; 2] {
        std::array::from_fn(|k| (uv[k] as f64 * self.size[k] - self.from[k] as f64) / (self.to[k] - self.from[k]) as f64)
    }
}

/// A triangle told by its picture and its corners' places.
type Place = (u32, [[u64; 3]; 3]);
fn place(texture: u32, t: &Tri, pos: &[[f32; 3]]) -> Place {
    (texture, t.map(|v| pos[v as usize].map(|c| ((c as f64 * 1e5).round_ties_even() / 1e5).to_bits())))
}

#[derive(Default)]
pub struct Badges {
    pub list: Vec<Badge>,
    /// The triangles that show one of them, in the order they were met; None: nothing at all shows, every texel is clear.
    of: Vec<Option<usize>>,
    at: FxHashMap<Place, usize>,
}
impl Badges {
    fn set(&mut self, p: Place, b: Option<usize>) {
        let n = self.of.len();
        match *self.at.entry(p).or_insert(n) {
            i if i < n => self.of[i] = b,
            _ => self.of.push(b),
        }
    }
    /// Of a triangle: None: no badge; Some(None): it shows nothing.
    pub fn get(&self, texture: u32, t: &Tri, pos: &[[f32; 3]]) -> Option<Option<usize>> {
        self.at.get(&place(texture, t, pos)).map(|i| self.of[*i])
    }
    /// Those that something shows, in the order they were met.
    pub fn met(&self) -> Vec<usize> {
        let mut seen = BTreeSet::new();
        self.of.iter().flatten().copied().filter(|b| seen.insert(*b)).collect()
    }

    /// Of the donor's see-through pictures the ones that do not lie on the paint.
    pub fn of(donor: &Car, lods: &[char], skin: &SkinParts) -> Badges {
        let mut out = Badges::default();
        // the texture, the cut-out, the middle on the car
        let mut made: Vec<(u32, [i64; 4], V3)> = Vec::new();
        for lod in lods {
            let mut behind = Body { donor, skin, solid: Vec::new(), tris: Vec::new() };
            let mut over = Vec::new();
            for part in donor.stock_parts(Some(*lod)) {
                for m in part.materials.iter().filter(|m| !m.tris.is_empty() && !part.uv.is_empty()) {
                    let (pic, kind) = donor.picture(m.texture);
                    let name = m.texture.and_then(|h| donor.texture_name(h)).unwrap_or_default().to_uppercase();
                    match (pic, kind) {
                        (_, Kind::Glass) => {}
                        (Some(p), Kind::Texture) if !special(&name) && p.min_alpha() < 255 => over.push((part, m, p)),
                        (pic, kind) => behind.put(part, m, pic, kind),
                    }
                }
            }
            if behind.solid.is_empty() {
                continue;
            }
            for (part, m, pic) in over {
                let texture = m.texture.unwrap();
                for tris in connected(&m.tris, &part.pos) {
                    let size = [pic.w as f64, pic.h as f64];
                    let uv: Vec<[[f64; 2]; 3]> =
                        tris.iter().map(|t| t.map(|v| std::array::from_fn(|k| part.uv[v as usize][k] as f64 * size[k]))).collect();
                    let all = |k: usize| uv.iter().flatten().map(move |c| c[k]);
                    let from = [0, 1].map(|k| (all(k).fold(f64::MAX, f64::min) + 1e-3).floor() as i64);
                    let to = [0, 1].map(|k| (all(k).fold(f64::MIN, f64::max) - 1e-3).ceil() as i64);
                    if from.iter().any(|x| *x < 0) || to[0] > pic.w as i64 || to[1] > pic.h as i64 || to[0] <= from[0] || to[1] <= from[1] {
                        continue; // a repeated picture
                    }
                    let (w, h) = ((to[0] - from[0]) as usize, (to[1] - from[1]) as usize);
                    let cut: Vec<[u8; 4]> =
                        (0..w * h).map(|i| pic.at(from[0] as usize + i % w, from[1] as usize + i / w)).collect();
                    let at = texels(&tris, &uv, part, from, w, h);
                    let inside = at.iter().flatten().count();
                    let clear: Vec<usize> = (0..w * h).filter(|&i| at[i].is_some() && cut[i][3] < 128).collect();
                    let shows = |i: usize| at[i].is_some() && cut[i][3] >= 8;
                    if inside > 0 && !(0..w * h).any(shows) {
                        tris.iter().for_each(|t| out.set(place(texture, t, &part.pos), None));
                        continue;
                    }
                    if (clear.len() as f64) < 0.02 * inside.max(1) as f64 {
                        continue;
                    }
                    let corners = tris.iter().flatten().map(|&v| wide(part.pos[v as usize]));
                    let centre = mul(corners.fold([0.0; 3], add), 1.0 / (tris.len() * 3) as f64);
                    let bounds = [from[0], from[1], to[0], to[1]];
                    let near = |(t, b, c): &(u32, [i64; 4], V3)| {
                        *t == texture && b.iter().zip(&bounds).all(|(a, b)| (a - b).abs() <= 2) && norm(sub(*c, centre)) < 0.1
                    };
                    let same = match made.iter().position(near) {
                        Some(b) => b,
                        None => {
                            // a few texels first: most badges lie on the paint
                            let few: Vec<usize> = clear.iter().copied().step_by((clear.len() / 40).max(1)).collect();
                            let on_paint = |found: &[Option<(V3, f64)>], most: f64| {
                                let share: Vec<f64> = found.iter().flatten().map(|f| f.1).collect();
                                share.is_empty() || num::mean(&share) > most
                            };
                            if on_paint(&behind.seen(&at, &few), 0.95) {
                                continue;
                            }
                            let found = behind.seen(&at, &clear);
                            if on_paint(&found, 0.9) {
                                continue;
                            }
                            let middle = |k: usize| num::median(found.iter().flatten().map(|f| if k < 3 { f.0[k] } else { f.1 })).unwrap();
                            let usual = ([0, 1, 2].map(middle), middle(3));
                            let mut all = vec![usual; w * h];
                            clear.iter().zip(&found).for_each(|(&i, f)| all[i] = f.unwrap_or(usual));
                            made.push((texture, bounds, centre));
                            let (fixed, paint) = all.into_iter().unzip();
                            let pic = Arc::new(Pic::new(w, h, cut.concat()));
                            out.list.push(Badge { pic, fixed, paint, from, to, size });
                            out.list.len() - 1
                        }
                    };
                    tris.iter().for_each(|t| out.set(place(texture, t, &part.pos), Some(same)));
                }
            }
        }
        out
    }
}

/// The triangles in their connected pieces (corners at the same place are one).
fn connected(tris: &[Tri], pos: &[[f32; 3]]) -> Vec<Vec<Tri>> {
    // the places in order, whatever the sign of a zero
    let near = |p: &[f32; 3]| p.map(|c| (c * 1e4).round_ties_even() / 1e4 + 0.0);
    let mut places: Vec<[f32; 3]> = pos.iter().map(near).collect();
    let order = |a: &[f32; 3], b: &[f32; 3]| a.partial_cmp(b).unwrap();
    places.sort_by(order);
    places.dedup();
    let at = |v: u32| places.binary_search_by(|p| order(p, &near(&pos[v as usize]))).unwrap();
    let mut root: Vec<usize> = (0..places.len()).collect();
    fn find(root: &mut [usize], mut a: usize) -> usize {
        while root[a] != a {
            root[a] = root[root[a]];
            a = root[a];
        }
        a
    }
    for t in tris {
        for (a, b) in [(t[0], t[1]), (t[1], t[2])] {
            let to = find(&mut root, at(b));
            let from = find(&mut root, at(a));
            root[from] = to;
        }
    }
    let mut out = std::collections::BTreeMap::<usize, Vec<Tri>>::new();
    tris.iter().for_each(|t| out.entry(find(&mut root, at(t[0]))).or_default().push(*t));
    out.into_values().collect()
}

/// Where the texels of a cut-out lie on the model, and the way in from there.
type Texels = Vec<Option<(V3, V3)>>;
fn texels(tris: &[Tri], uv: &[[[f64; 2]; 3]], part: &Solid, from: [i64; 2], w: usize, h: usize) -> Texels {
    let mut out = vec![None; w * h];
    for (t, q) in tris.iter().zip(uv) {
        let q = q.map(|q| [q[0] - from[0] as f64, q[1] - from[1] as f64]);
        let (e1, e2) = ([q[1][0] - q[0][0], q[1][1] - q[0][1]], [q[2][0] - q[0][0], q[2][1] - q[0][1]]);
        let det = e1[0] * e2[1] - e1[1] * e2[0];
        if det.abs() < 1e-9 {
            continue;
        }
        let p = t.map(|v| wide(part.pos[v as usize]));
        let (a, b) = (sub(p[1], p[0]), sub(p[2], p[0]));
        let n = cross(a, b);
        let mut n = mul(n, 1.0 / norm(n).max(1e-12));
        if !part.normal.is_empty() {
            let own = t.map(|v| wide(part.normal[v as usize]));
            if dot(n, add(add(own[0], own[1]), own[2])) < 0.0 {
                n = mul(n, -1.0);
            }
        }
        for (i, o) in out.iter_mut().enumerate() {
            let (dx, dy) = ((i % w) as f64 + 0.5 - q[0][0], (i / w) as f64 + 0.5 - q[0][1]);
            let (s, r) = ((dx * e2[1] - dy * e2[0]) / det, (dy * e1[0] - dx * e1[1]) / det);
            if s >= -1e-6 && r >= -1e-6 && s + r <= 1.0 + 1e-6 {
                *o = Some((add(add(p[0], mul(a, s)), mul(b, r)), mul(n, -1.0)));
            }
        }
    }
    out
}

/// What of the car is not such a picture.
struct Body<'a> {
    donor: &'a Car,
    skin: &'a SkinParts,
    solid: Vec<(&'a Material, Option<Arc<Pic>>, Kind)>,
    /// A triangle's corners, their places in the picture, and which of `solid` it is of.
    tris: Vec<([V3; 3], [[f64; 2]; 3], usize)>,
}
impl<'a> Body<'a> {
    fn put(&mut self, part: &Solid, m: &'a Material, pic: Option<Arc<Pic>>, kind: Kind) {
        let of = self.solid.len();
        self.tris.extend(m.tris.iter().map(|t| (t.map(|v| wide(part.pos[v as usize])), t.map(|v| part.uv[v as usize].map(f64::from)), of)));
        self.solid.push((m, pic, kind));
    }
    /// Behind these texels: the colour, and the paint's share.
    fn seen(&self, at: &Texels, which: &[usize]) -> Vec<Option<(V3, f64)>> {
        let spots: Vec<(V3, V3)> = which.iter().map(|&i| at[i].unwrap()).collect();
        let Some((lo, hi)) = crate::vec3::bounds(spots.iter().map(|s| s.0)) else { return Vec::new() };
        let near = |t: &&([V3; 3], [[f64; 2]; 3], usize)| {
            (0..3).all(|k| t.0.iter().any(|p| p[k] > lo[k] - DEPTH) && t.0.iter().any(|p| p[k] < hi[k] + DEPTH))
        };
        let near: Vec<_> = self.tris.iter().filter(near).collect();
        spots.par_iter().map(|(at, way)| {
            let from = sub(*at, mul(*way, 0.002));
            let mut best: Option<(f64, [f64; 3], _)> = None;
            for t in &near {
                let (a, e1, e2) = (t.0[0], sub(t.0[1], t.0[0]), sub(t.0[2], t.0[0]));
                let h = cross(*way, e2);
                let det = dot(e1, h);
                if det.abs() <= 1e-14 {
                    continue;
                }
                let (inv, s) = (1.0 / det, sub(from, a));
                let u = inv * dot(s, h);
                let q = cross(s, e1);
                let (v, far) = (inv * dot(q, *way), inv * dot(e2, q));
                if u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 && far > 0.0 && far < DEPTH && best.is_none_or(|b| far < b.0) {
                    best = Some((far, [1.0 - u - v, u, v], *t));
                }
            }
            let (_, w, t) = best?;
            let of = |k: usize| (w[0] * t.1[0][k] + w[1] * t.1[1][k] + w[2] * t.1[2][k]).rem_euclid(1.0);
            let texel = |w: usize, h: usize| ((of(1) * h as f64) as usize).min(h - 1) * w + ((of(0) * w as f64) as usize).min(w - 1);
            let (m, pic, kind) = &self.solid[t.2];
            let k = self.donor.light(m.light).and_then(|l| l.tint()).unwrap_or([1.0; 3]);
            let times = |c: V3| std::array::from_fn(|i| c[i] * k[i]);
            match (kind, pic) {
                (Kind::Paint, _) => {
                    let i = texel(self.skin.w, self.skin.h);
                    Some((times(self.skin.drawn[i]), self.skin.share[i] * num::mean(&k)))
                }
                (Kind::Texture, Some(p)) => {
                    let i = texel(p.w, p.h) * 4;
                    Some((times([0, 1, 2].map(|k| p.px[i + k] as f64)), 0.0))
                }
                (Kind::Unknown, _) => Some(([WINDOW; 3], 0.0)),
                _ => None,
            }
        }).collect()
    }
}
