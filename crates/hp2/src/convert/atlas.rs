//! The skin's picture made of regions: the donor's pictures, packed, and swatches of flat colours.

use std::sync::Arc;

use rustc_hash::FxHashSet;

use super::badges::Badges;
use super::model::{Corner, Faces, Mesh};
use crate::donor::{Car, Tri};
use crate::num;
use crate::pic::Pic;
use crate::vec3::V3;

/// The greys of the swatches.
const GREYS: [f64; 5] = [0.06, 0.25, 0.5, 0.75, 1.0];
/// A swatch's side.
const CELL: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// The paint slot as Underground composes it.
    Skin,
    /// A texture of the donor's, by its hash.
    Own(u32),
    Badge(usize),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Swatch {
    Paint,
    /// Of GREYS.
    Grey(usize),
}

#[derive(Clone)]
pub struct Region {
    key: Key,
    x: usize,
    y: usize,
    pub w: usize,
    pub h: usize,
    pic: Arc<Pic>,
}

pub struct Atlas {
    w: usize,
    h: usize,
    pub regions: Vec<Region>,
    /// The greys something is drawn with.
    used: [bool; 5],
    /// The pictures laid over the paint: see-through where nothing is drawn.
    pub decals: FxHashSet<u32>,
}

impl Atlas {
    /// The swatches take a row at the bottom, the pictures the rest, as large as they go.
    pub fn new(w: usize, h: usize, mut pictures: Vec<(Key, Arc<Pic>)>, decals: FxHashSet<u32>) -> Atlas {
        pictures.sort_by_key(|p| std::cmp::Reverse(p.1.h));
        let mut out = Atlas { w, h, regions: Vec::new(), used: [false; 5], decals };
        let (mut lo, mut hi, mut best) = (0.01, 4.0, None);
        for _ in 0..30 {
            let k = (lo + hi) / 2.0;
            match out.packed(&pictures, k) {
                Some(r) => (lo, best) = (k, Some(r)),
                None => hi = k,
            }
        }
        out.regions = best.or_else(|| out.packed(&pictures, 0.01)).unwrap_or_default();
        out
    }
    /// The pictures times k, tallest first, each put where it ends highest up (a skyline of the filled height across the
    /// width), 2 px apart; None when they do not fit. A tall picture leaves the room beside it to the smaller ones.
    fn packed(&self, pictures: &[(Key, Arc<Pic>)], k: f64) -> Option<Vec<Region>> {
        let room = self.h - CELL - 2;
        let mut sky = vec![0; self.w];
        pictures.iter().map(|(key, pic)| {
            let of = |n: usize, most: usize| ((n as f64 * k) as usize).max(8).min(most);
            let (w, h) = (of(pic.w, self.w), of(pic.h, room));
            let tops = sky.windows(w).map(|s| *s.iter().max().unwrap());
            let (x, y) = tops.enumerate().min_by_key(|t| t.1)?;
            if y + h > room {
                return None;
            }
            let end = (x + w + 2).min(self.w);
            sky[x..end].fill(y + h + 2);
            Some(Region { key: *key, x, y, w, h, pic: pic.clone() })
        }).collect()
    }
    pub fn has(&self, key: Key) -> bool {
        self.region(key).is_some()
    }
    pub fn region(&self, key: Key) -> Option<&Region> {
        self.regions.iter().find(|r| r.key == key)
    }

    /// A swatch's middle, as an OBJ has it.
    pub fn swatch(&mut self, s: Swatch) -> [f64; 2] {
        let i = match s {
            Swatch::Paint => 0,
            Swatch::Grey(i) => {
                self.used[i] = true;
                i + 1
            }
        };
        let half = CELL as f64 / 2.0;
        [((i * CELL) as f64 + half) / self.w as f64, 1.0 - ((self.h - CELL) as f64 + half) / self.h as f64]
    }
    /// Where a place of a picture is in the atlas, as an OBJ has it; the places stay inside the picture.
    pub fn at(&self, key: Key, [u, v]: [f64; 2]) -> [f64; 2] {
        let r = self.region(key).expect("a picture of the atlas");
        let of = |t: f64, from: usize, n: usize, all: usize| (from as f64 + 0.5 + t.clamp(0.0, 1.0) * (n - 1) as f64) / all as f64;
        [of(u, r.x, r.w, self.w), 1.0 - of(v, r.y, r.h, self.h)]
    }

    /// The whole picture in this paint; solid, as HP2 draws its skins.
    pub fn picture(&self, paint: V3, donor: &Car, badges: &Badges) -> Pic {
        let flat = |c: V3| c.map(|c| (c * 255.0) as u8);
        let mut out = {
            // the free room and the swatches nothing shows take the paint's colour: many skins have a palette of 16
            let [r, g, b] = flat(paint);
            Pic::plain(self.w, self.h, [r, g, b, 255])
        };
        let mut lay = |x0: usize, y0: usize, w: usize, h: usize, of: &dyn Fn(usize, usize) -> [u8; 3]| {
            for y in 0..h {
                for x in 0..w {
                    let i = ((y0 + y) * out.w + x0 + x) * 4;
                    out.px[i..i + 3].copy_from_slice(&of(x, y));
                }
            }
        };
        for (i, _) in self.used.iter().enumerate().filter(|u| *u.1) {
            lay((i + 1) * CELL, self.h - CELL, CELL, CELL, &|_, _| flat([GREYS[i]; 3]));
        }
        let full = paint.map(|c| c * 255.0);
        for r in &self.regions {
            let over = |back: &dyn Fn(usize) -> V3| {
                let one = |(i, c): (usize, [u8; 4])| {
                    let (a, back) = (c[3] as f64 / 255.0, back(i));
                    let mix = |k: usize| (c[k] as f64 * a + back[k] * (1.0 - a) + 0.5).clamp(0.0, 255.0) as u8;
                    [mix(0), mix(1), mix(2), 255]
                };
                Arc::new(Pic::new(r.pic.w, r.pic.h, r.pic.pixels().enumerate().flat_map(one).collect()))
            };
            let pic = match r.key {
                Key::Skin => donor.skin(paint).unwrap_or_else(|| r.pic.clone()),
                Key::Badge(b) => {
                    let b = &badges.list[b];
                    over(&|i| std::array::from_fn(|k| b.fixed[i][k] + b.paint[i] * full[k]))
                }
                Key::Own(h) if self.decals.contains(&h) => over(&|_| full),
                Key::Own(_) => r.pic.clone(),
            };
            let pic = pic.scaled(r.w, r.h);
            lay(r.x, r.y, r.w, r.h, &|x, y| {
                let c = pic.at(x, y);
                [c[0], c[1], c[2]]
            });
        }
        out
    }
}

/// The grey swatch nearest the colour and the tint left, so the picture itself is about right (a view of it shows the picture
/// more than the vertex colours), the vertex colour making up the rest.
pub fn grey(tint: V3) -> (Swatch, V3) {
    let g = num::mean(&tint).max(1e-3);
    let i = (0..GREYS.len()).min_by(|a, b| (GREYS[*a] - g).abs().total_cmp(&(GREYS[*b] - g).abs())).unwrap();
    (Swatch::Grey(i), tint.map(|t| (t / GREYS[i]).min(2.0)))
}

/// Underground's composed skin in two: what is drawn on it (0..255), and the paint's share; it is the first plus the paint's
/// colour times the second.
pub struct SkinParts {
    pub w: usize,
    pub h: usize,
    pub drawn: Vec<V3>,
    pub share: Vec<f64>,
}
impl SkinParts {
    pub fn of(donor: &Car) -> Option<SkinParts> {
        let (black, white) = (donor.skin([0.0; 3])?, donor.skin([1.0; 3])?);
        let of = |p: &Pic| p.pixels().map(|c| [c[0] as f64, c[1] as f64, c[2] as f64]).collect::<Vec<V3>>();
        let (drawn, white) = (of(&black), of(&white));
        let one = |(b, w): (&V3, &V3)| num::mean(&std::array::from_fn::<_, 3, _>(|k| ((w[k] - b[k]) / 255.0).clamp(0.0, 1.0)));
        let share = drawn.iter().zip(&white).map(one).collect();
        Some(SkinParts { w: black.w, h: black.h, drawn, share })
    }

    /// The triangles that show a single texel of the skin, or a few alike beside each other (the Neon's cabin: from one
    /// texel's corner to the next's), that is a grey of its own and not the paint, by its colour (0..1); the rest with None.
    pub fn one_texel(&self, tris: &[Tri], uv: &[[f32; 2]]) -> Vec<(Vec<Tri>, Option<V3>)> {
        let size = [self.w as i64, self.h as i64];
        let (mut rest, mut own) = (Vec::new(), Vec::<([i64; 3], Vec<Tri>)>::new());
        for t in tris {
            let of = |k: usize| {
                let c = t.map(|v| uv[v as usize][k] as f64 * size[k] as f64);
                let mut lo = (c[0].min(c[1]).min(c[2]) + 0.02).floor() as i64;
                let hi = (c[0].max(c[1]).max(c[2]) - 0.02).ceil() as i64 - 1;
                // a triangle all on one point between two texels: the next one, but the last of the picture at its very end
                if hi < lo && lo > 0 && lo % size[k] == 0 {
                    lo = hi;
                }
                (lo, hi.max(lo))
            };
            let ((x0, x1), (y0, y1)) = (of(0), of(1));
            match self.plain((x0, x1), (y0, y1)) {
                Some(c) => {
                    let c = c.map(|c| (c * 100.0).round_ties_even() as i64);
                    match own.iter_mut().find(|o| o.0 == c) {
                        Some(o) => o.1.push(*t),
                        None => own.push((c, vec![*t])),
                    }
                }
                None => rest.push(*t),
            }
        }
        own.sort_by_key(|o| o.0);
        let mut out = if rest.is_empty() { Vec::new() } else { vec![(rest, None)] };
        out.extend(own.into_iter().map(|(c, t)| (t, Some(c.map(|c| c as f64 / 100.0)))));
        out
    }
    /// The colour of up to three texels each way, when they are alike and none is the paint's.
    fn plain(&self, (x0, x1): (i64, i64), (y0, y1): (i64, i64)) -> Option<V3> {
        if (x1 - x0).max(y1 - y0) >= 3 {
            return None;
        }
        let at = |x: i64, y: i64| y.rem_euclid(self.h as i64) as usize * self.w + x.rem_euclid(self.w as i64) as usize;
        let seen: Vec<usize> = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| at(x, y))).collect();
        let colours: Vec<V3> = seen.iter().map(|&i| self.drawn[i].map(|c| c / 255.0)).collect();
        let all = || colours.iter().flatten().copied();
        let spread = all().fold(f64::MIN, f64::max) - all().fold(f64::MAX, f64::min);
        let alike = seen.iter().all(|&i| self.share[i] < 0.1) && spread < 0.06;
        alike.then(|| std::array::from_fn(|k| colours.iter().skip(1).fold(colours[0][k], |s, c| s + c[k]) / colours.len() as f64))
    }
}

// ---- pictures that repeat --------------------------------------------------------------------------------------------------

/// The weights of a triangle's corners that make a point of it.
type Weights = V3;
fn mix<const N: usize>(w: Weights, of: [[f64; N]; 3]) -> [f64; N] {
    std::array::from_fn(|k| w[2].mul_add(of[2][k], w[1].mul_add(of[1][k], w[0] * of[0][k])))
}
/// The same of one number.
fn mix1(w: Weights, of: V3) -> f64 {
    w[2].mul_add(of[2], w[0].mul_add(of[0], w[1] * of[1]))
}
fn wide2(u: [f32; 2]) -> [f64; 2] {
    u.map(f64::from)
}

/// Triangles on a region of the atlas whose places repeat the picture: Underground repeats it and a region cannot, so each
/// triangle is moved by whole tiles into the picture, and one that spans more than a tile (the Miata's grille) is cut along
/// the tiles' borders.
#[allow(clippy::too_many_arguments)]
pub fn tiled(out: &mut Faces, atlas: &Atlas, key: Key, tris: &[Tri], m: &Mesh, uv: &[[f32; 2]], label: &str, lit: bool, tint: Option<V3>) {
    let into = |t: &Tri| {
        let c = t.map(|v| wide2(uv[v as usize]));
        let from: [f64; 2] = std::array::from_fn(|k| (c[0][k].min(c[1][k]).min(c[2][k]) + 1e-6).floor());
        c.map(|c| [c[0] - from[0], c[1] - from[1]])
    };
    let (held, cut): (Vec<_>, Vec<_>) = tris.iter().map(|t| (*t, into(t))).partition(|(_, c)| c.iter().flatten().all(|x| *x <= 1.0 + 4e-3));
    for (t, c) in held {
        let corner = |j: usize| {
            let k = t[j] as usize;
            Corner { p: m.pos[k], n: m.normal[k], uv: atlas.at(key, c[j]), shade: lit.then(|| m.shade[k]) }
        };
        out.add(label, ([corner(0), corner(1), corner(2)], tint));
    }
    for (t, c) in cut {
        let of = t.map(|k| k as usize);
        for w in pieces(c) {
            let at = w.map(|w| mix(w, c));
            let tile: [f64; 2] = std::array::from_fn(|k| ((at[0][k] + at[1][k] + at[2][k]) / 3.0).floor());
            let corner = |j: usize| {
                let n = mix(w[j], of.map(|k| m.normal[k]));
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
                Corner {
                    p: mix(w[j], of.map(|k| m.pos[k])),
                    n: n.map(|x| x / l),
                    uv: atlas.at(key, [at[j][0] - tile[0], at[j][1] - tile[1]]),
                    shade: lit.then(|| mix1(w[j], of.map(|k| m.shade[k]))),
                }
            };
            out.add(label, ([corner(0), corner(1), corner(2)], tint));
        }
    }
}

/// A triangle's places cut along the whole numbers of both directions: the pieces' corners as weights.
fn pieces(c: [[f64; 2]; 3]) -> Vec<[Weights; 3]> {
    let mut polys: Vec<Vec<Weights>> = vec![vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]];
    for axis in 0..2 {
        let of = c.map(|c| c[axis]);
        let far = |w: &Weights, line: i64| mix1(*w, of) - line as f64;
        let lo = of[0].min(of[1]).min(of[2]).floor() as i64 + 1;
        let hi = of[0].max(of[1]).max(of[2]).ceil() as i64;
        for line in lo..hi {
            let mut cut = Vec::new();
            for poly in &polys {
                let d: Vec<f64> = poly.iter().map(|w| far(w, line)).collect();
                for side in [1.0, -1.0] {
                    let mut piece = Vec::new();
                    for i in 0..poly.len() {
                        let j = (i + 1) % poly.len();
                        if d[i] * side >= 0.0 {
                            piece.push(poly[i]);
                        }
                        if d[i] * d[j] < 0.0 {
                            let f = d[i] / (d[i] - d[j]);
                            piece.push(std::array::from_fn(|k| poly[i][k] * (1.0 - f) + poly[j][k] * f));
                        }
                    }
                    if piece.len() >= 3 && piece.iter().any(|w| far(w, line).abs() > 1e-6) {
                        cut.push(piece);
                    }
                }
            }
            polys = cut;
        }
    }
    polys.iter().flat_map(|p| (1..p.len() - 1).map(|i| [p[0], p[i], p[i + 1]])).collect()
}
