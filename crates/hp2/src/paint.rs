//! A skin's paint made another.
//!
//! HP2 has no paint apart from the picture: a colour of a car is a whole picture of 512x320 in 16 colours, with the seams,
//! badges, lamps and seats in it. What is paint is told by where the model's strips under the paint's light (CARSKIN) lie on
//! the picture, and by the one colour that covers most of them.
//!
//! A paint with a hue is found in every texel by its mixture with white (a seam has less of it, a badge's edge more white),
//! and the new one takes its place there. A silver, a white or a black is not told from the lamps and grilles by its colour:
//! there only what lies on a field of it changes, or, where the car has the same picture in a colour with a hue, that one is
//! painted in its place: all the plain colours of a car are one drawing.
//!
//! The picture's colours are half of what is seen: the GS multiplies them by the light, 128 is one.

use crate::chunk::bhash;
use crate::geometry::Geometry;
use crate::pic::Pic;
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::sync::Arc;

pub type Rgb = [u8; 3];

const CARSKIN: u32 = 0xD6D6080A;
/// The most colours of one skin that can be changed.
pub const MOST: usize = 4;
/// Two colours no further apart are the same to the eye in a small picture of 16 colours.
const SAME: u8 = 14;

/// Where a car's strips lie on its skin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    w: usize,
    h: usize,
    /// Drawn under the paint's light, and under another.
    painted: Vec<bool>,
    other: Vec<bool>,
    /// Painted, and the main colour of some skin of the car is there: a grille that all of them have is not. (Not known: none.)
    paint: Vec<bool>,
    /// A shade of the paint is there in the car's skins, whatever colour they are: the seats of some cars too. (Not known: none.)
    tinted: Vec<bool>,
}
impl Body {
    pub fn new(w: usize, h: usize, painted: Vec<bool>, other: Vec<bool>) -> Body {
        Body { w, h, paint: vec![false; w * h], tinted: vec![false; w * h], painted, other }
    }
    pub fn of(geo: &Geometry, car: &str) -> Body {
        const W: usize = 512;
        const H: usize = 320;
        let car = car.to_uppercase();
        let skins = [bhash(&format!("{car}_SKIN1")), bhash(&format!("{car}_SKIN1B"))];
        let (mut painted, mut other) = (vec![false; W * H], vec![false; W * H]);
        for s in geo.solids() {
            for (e, st) in s.entries.iter().zip(&s.strips) {
                let skin = usize::try_from(e.texture()).ok().and_then(|i| s.textures.get(i));
                if !skin.is_some_and(|h| skins.contains(h)) {
                    continue;
                }
                let light = usize::try_from(e.0[0x1F] as i8).ok().and_then(|i| s.light_materials.get(i));
                let to = if light == Some(&CARSKIN) { &mut painted } else { &mut other };
                for t in st.triangles() {
                    lay(to, W, H, t.map(|i| [st.verts[i].st[0] * W as f64, st.verts[i].st[1] * H as f64]));
                }
            }
        }
        if !painted.contains(&true) {
            painted.fill(true); // a model with no strip under the paint's light
        }
        other.iter_mut().zip(&painted).for_each(|(o, p)| *o &= !p);
        Body::new(W, H, painted, other)
    }
    /// One of the zones, for a picture that is w x h.
    fn zone(&self, zone: &[bool], w: usize, h: usize) -> Vec<bool> {
        if (w, h) == (self.w, self.h) {
            return zone.to_vec();
        }
        (0..w * h).map(|i| zone[(i / w * self.h / h) * self.w + i % w * self.w / w]).collect()
    }
}
/// The texels a triangle touches.
fn lay(to: &mut [bool], w: usize, h: usize, t: [[f64; 2]; 3]) {
    let range = |k: usize, most: usize| {
        let (lo, hi) = t.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[k]), h.max(p[k])));
        lo.floor().max(0.0) as usize..(hi.ceil().max(0.0) as usize).min(most)
    };
    let edge = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let area = edge(t[0], t[1], t[2]);
    if area == 0.0 || !area.is_finite() {
        return;
    }
    // (half a texel of room round it, so that a thin one touches something)
    let sides: [_; 3] = std::array::from_fn(|i| (t[i], t[(i + 1) % 3]));
    let room = sides.map(|(a, b)| -0.5 * ((b[0] - a[0]).abs() + (b[1] - a[1]).abs()));
    for y in range(1, h) {
        for x in range(0, w) {
            let p = [x as f64 + 0.5, y as f64 + 0.5];
            if sides.iter().zip(room).all(|(&(a, b), room)| edge(a, b, p) * area.signum() >= room) {
                to[y * w + x] = true;
            }
        }
    }
}

// ---- colours ---------------------------------------------------------------------------------------------------------------

fn rgb(c: [u8; 4]) -> Rgb {
    [c[0], c[1], c[2]]
}
fn luma(c: Rgb) -> f64 {
    c.iter().map(|x| *x as f64).sum::<f64>() / 3.0
}
fn apart(a: Rgb, b: Rgb) -> u8 {
    (0..3).map(|k| a[k].abs_diff(b[k])).max().unwrap()
}
/// It has a hue: no grey is taken for it.
fn hue(c: Rgb) -> bool {
    let (lo, hi) = (*c.iter().min().unwrap() as i32, *c.iter().max().unwrap() as i32);
    hi - lo >= 10 && (hi - lo) * 3 >= hi
}
fn bytes(c: [f64; 3]) -> Rgb {
    c.map(|x| x.round().clamp(0.0, 255.0) as u8)
}
/// Colour c as so much of `from` and so much white, and how far off the mixture is.
fn parts(from: Rgb, c: Rgb) -> (f64, f64, f64) {
    let (p, c) = (from.map(f64::from), c.map(f64::from));
    // least squares over the paint and white
    let (pp, pw, ww) = (p.iter().map(|x| x * x).sum::<f64>(), p.iter().sum::<f64>(), 3.0);
    let (pc, wc) = (p.iter().zip(&c).map(|(a, b)| a * b).sum::<f64>(), c.iter().sum::<f64>());
    let det = pp * ww - pw * pw;
    let (much, white) = ((pc * ww - wc * pw) / det, (wc * pp - pc * pw) / det);
    (much, white, (0..3).map(|k| (much * p[k] + white - c[k]).abs()).fold(0.0, f64::max))
}
/// Colour c with `to` in the place of the `from` in it; and how far off the mixture is. None: it has none of it, or is far from
/// being made of it.
fn mixed(from: Rgb, to: Rgb, c: Rgb) -> Option<(Rgb, f64)> {
    let (much, white, off) = parts(from, c);
    let made = to.map(|t| much * t as f64 + white);
    (much > 0.12 && much <= 1.5 && off < 26.0).then(|| (bytes(made), off))
}
/// Colour c on a field of the grey `from`: its darker shades are so much darker, the lighter ones go back to what they were.
fn shaded(from: Rgb, to: Rgb, c: Rgb) -> Option<Rgb> {
    let much = luma(c) / luma(from).max(1.0);
    let off = (0..3).map(|k| (much * from[k] as f64 - c[k] as f64).abs()).fold(0.0, f64::max);
    if off > 14.0 {
        return None;
    }
    if much <= 1.0 {
        return Some(bytes(to.map(|t| much * t as f64)));
    }
    let left = (1.0 - (luma(c) - luma(from)) / 40.0).max(0.0);
    Some(bytes(std::array::from_fn(|k| c[k] as f64 + left * (to[k] as f64 - from[k] as f64))))
}

/// Whether c is a shade of the paint.
fn shade(paint: Rgb, c: Rgb) -> bool {
    if !hue(paint) {
        return shaded(paint, paint, c).is_some();
    }
    let (much, _, off) = parts(paint, c);
    (0.3..=1.5).contains(&much) && off < 14.0
}

// ---- the main colours ------------------------------------------------------------------------------------------------------

/// A main colour of a skin.
#[derive(Clone, Debug, PartialEq)]
pub struct Main {
    pub rgb: Rgb,
    /// How much of the painted body has it.
    pub share: f64,
    /// The colours of the picture it is made of: some paints are a few of one shade.
    of: Vec<Rgb>,
    /// It lies where other skins of the car have their paint: a stripe. (The seats of the car can have its colour.)
    stripe: bool,
}
impl Main {
    fn has(&self, c: Rgb) -> bool {
        self.of.iter().any(|o| apart(*o, c) <= 1)
    }
}
/// The skin's main colours, the largest first.
pub fn mains(p: &Pic, body: &Body) -> Vec<Main> {
    let count = |zone: &[bool]| {
        let (mut n, mut all) = (FxHashMap::<Rgb, usize>::default(), 0);
        for (c, _) in p.pixels().zip(body.zone(zone, p.w, p.h)).filter(|c| c.1) {
            *n.entry(rgb(c)).or_default() += 1;
            all += 1;
        }
        (n, all.max(1) as f64)
    };
    let ((n, all), (inside, paint)) = (count(&body.painted), count(&body.paint));
    let mut n: Vec<(Rgb, f64)> = n.into_iter().map(|(c, n)| (c, n as f64 / all)).collect();
    n.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut out: Vec<Main> = Vec::new();
    for (c, share) in n.into_iter().take(16) {
        let shade = |m: &Main| apart(m.of[0], c) as f64 <= luma(m.of[0]) * 0.45 && apart(m.of[0], c) <= 16;
        if let Some(m) = out.iter_mut().find(|m| shade(m) && share >= 0.25 * m.share / m.of.len() as f64) {
            m.of.push(c);
            m.share += share;
        // (a police car's doors are white in both of its skins)
        } else {
            let stripe = !out.is_empty() && inside.get(&c).is_some_and(|n| *n as f64 > 0.04 * paint);
            if out.is_empty() || stripe || share > 0.12 && luma(c) > 60.0 {
                out.push(Main { rgb: c, share, of: vec![c], stripe });
            }
        }
    }
    out.truncate(MOST);
    out
}

/// The texels of a main colour: its fields, all but those that do not lie on `on` (a seat's patch) and, in the small picture
/// of a traffic car, the specks in its lamps. The seats and the wheel arches of a black car are black too: only what lies on
/// `on` is looked at there. A small field needs some of the painted body.
fn field(px: &[Rgb], w: usize, m: &Main, on: &[bool], painted: &[bool]) -> Vec<bool> {
    let dark = !hue(m.rgb) && luma(m.rgb) < 20.0;
    let like: Vec<bool> = px.iter().zip(on).map(|(c, on)| m.has(*c) && (*on || !dark)).collect();
    let (mut out, mut seen) = (vec![false; px.len()], vec![false; px.len()]);
    for from in 0..px.len() {
        if !like[from] || seen[from] {
            continue;
        }
        let (mut all, mut next, mut there) = (vec![from], 0, 0);
        seen[from] = true;
        while let Some(&i) = all.get(next) {
            next += 1;
            there += on[i] as usize;
            let x = i % w;
            let sides = [(x > 0).then(|| i - 1), (x + 1 < w).then_some(i + 1), i.checked_sub(w), Some(i + w).filter(|j| *j < px.len())];
            for j in sides.into_iter().flatten().filter(|j| like[*j]) {
                if !std::mem::replace(&mut seen[j], true) {
                    all.push(j);
                }
            }
        }
        let (large, small) = (all.len() * 50 > px.len(), px.len() <= 128 * 128 && all.len() < 33);
        if (there > 0 && large || there * 4 > all.len() * 3 && !small) && (large || all.iter().any(|i| painted[*i])) {
            all.into_iter().for_each(|i| out[i] = true);
        }
    }
    out
}
/// How much of the 7x7 texels round each is in the field.
fn round(field: &[bool], w: usize) -> Vec<f32> {
    let h = field.len() / w;
    let mut sum = vec![0u32; (w + 1) * (h + 1)];
    for y in 0..h {
        for x in 0..w {
            let at = (y + 1) * (w + 1) + x + 1;
            sum[at] = sum[at - 1] + sum[at - w - 1] - sum[at - w - 2] + field[y * w + x] as u32;
        }
    }
    (0..field.len()).map(|i| {
        let (x, y) = (i % w, i / w);
        let (x0, y0, x1, y1) = (x.saturating_sub(3), y.saturating_sub(3), (x + 4).min(w), (y + 4).min(h));
        let at = |x: usize, y: usize| sum[y * (w + 1) + x];
        (at(x1, y1) + at(x0, y0) - at(x0, y1) - at(x1, y0)) as f32 / ((x1 - x0) * (y1 - y0)) as f32
    }).collect()
}

/// The skin with other main colours: each of `to` is one of them (see mains) and what it becomes. The picture made has no more
/// than `most` colours, the new ones exactly.
pub fn repaint(p: &Pic, body: &Body, to: &[(Rgb, Rgb)], most: usize) -> Pic {
    if to.iter().all(|t| t.0 == t.1) { p.clone() } else { repaint_on(p, p, body, to, most) }
}
/// The same with the paint of one picture on another of the same drawing: what is no paint stays as it is in `on`.
fn repaint_on(on: &Pic, p: &Pic, body: &Body, to: &[(Rgb, Rgb)], most: usize) -> Pic {
    let mains = mains(p, body);
    let new = |m: &Main| to.iter().find(|t| t.0 == m.rgb).map_or(m.rgb, |t| t.1);
    let (px, other): (Vec<Rgb>, _) = (p.pixels().map(rgb).collect(), body.zone(&body.other, p.w, p.h));
    let (outside, paint): (Vec<bool>, _) = (other.iter().map(|o| !o).collect(), body.zone(&body.paint, p.w, p.h));
    // (a seat drawn under the paint's light is black in a black car alone)
    let painted = if paint.contains(&true) { paint.clone() } else { body.zone(&body.painted, p.w, p.h) };
    let fields: Vec<(Vec<bool>, Vec<f32>)> = mains.iter().map(|m| {
        let f = field(&px, p.w, m, if m.stripe { &paint } else { &outside }, &painted);
        let near = round(&f, p.w);
        (f, near)
    }).collect();
    let tinted = body.zone(&body.tinted, p.w, p.h);
    let mut known: FxHashMap<Rgb, Vec<Option<(Rgb, f64)>>> = FxHashMap::default();
    let mut out: Vec<[u8; 4]> = Vec::with_capacity(px.len());
    for (i, (c, was)) in px.iter().zip(on.pixels()).enumerate() {
        let made = if let Some(k) = fields.iter().position(|f| f.0[i]) {
            Some(new(&mains[k]))
        } else if tinted[i] && !mains[1..].iter().any(|m| m.has(*c)) {
            let of = &mains[0];
            if hue(of.rgb) { mixed(of.rgb, new(of), *c).map(|m| m.0) } else { shaded(of.rgb, new(of), *c) }
        } else {
            let of = known.entry(*c).or_insert_with(|| {
                mains.iter().map(|m| if hue(m.rgb) { mixed(m.rgb, new(m), *c) } else { shaded(m.rgb, new(m), *c).map(|s| (s, 0.0)) }).collect()
            });
            // the paint most of which is round it: a third at least, or a little when the colour is its own, or cannot be another's
            // and is not in the seats
            let near = |k: usize| fields[k].1[i];
            let least = |k: usize| if mains[k].has(*c) { 0.02 } else if hue(mains[k].rgb) && !other[i] { 0.04 } else { 0.35 };
            let fit = (0..mains.len()).filter_map(|k| {
                let (made, off) = of[k]?;
                (near(k) >= least(k)).then(|| (near(k) as f64 - off / 100.0, made))
            });
            fit.max_by(|a, b| a.0.total_cmp(&b.0)).map(|f| f.1)
        };
        let made = made.unwrap_or(rgb(was));
        out.push([made[0], made[1], made[2], was[3]]);
    }
    let keep: Vec<Rgb> = mains.iter().map(new).collect();
    Pic::new(p.w, p.h, fewer(&out, most, &keep).into_flattened())
}

/// The nearest colours put together until there are `most`; `keep`: those that stay as they are.
fn fewer(px: &[[u8; 4]], most: usize, keep: &[Rgb]) -> Vec<[u8; 4]> {
    let (u, which, n) = crate::quant::colours(px);
    if u.len() <= most {
        return px.to_vec();
    }
    struct Group {
        at: [f64; 4],
        n: f64,
        kept: bool,
        of: Vec<usize>,
    }
    let one = |(i, (c, n)): (usize, (&[u8; 4], &u32))| Group { at: c.map(f64::from), n: *n as f64, kept: keep.contains(&rgb(*c)), of: vec![i] };
    let mut all: Vec<Group> = u.iter().zip(&n).enumerate().map(one).collect();
    while all.len() > most {
        let cost = |a: &Group, b: &Group| {
            let far: f64 = (0..4).map(|k| (a.at[k] - b.at[k]).powi(2)).sum();
            // two that stay are never one
            if a.kept && b.kept { f64::MAX } else if a.kept { b.n * far } else if b.kept { a.n * far } else { a.n * b.n / (a.n + b.n) * far }
        };
        let pairs = (0..all.len()).flat_map(|a| (a + 1..all.len()).map(move |b| (a, b)));
        let (a, b) = pairs.min_by(|x, y| cost(&all[x.0], &all[x.1]).total_cmp(&cost(&all[y.0], &all[y.1]))).unwrap();
        let gone = all.swap_remove(b);
        let to = &mut all[a];
        if gone.kept {
            to.at = gone.at;
        } else if !to.kept {
            to.at = std::array::from_fn(|k| (to.at[k] * to.n + gone.at[k] * gone.n) / (to.n + gone.n));
        }
        (to.n, to.kept) = (to.n + gone.n, to.kept || gone.kept);
        to.of.extend(gone.of);
    }
    let mut now = u.clone();
    all.iter().for_each(|g| g.of.iter().for_each(|&i| now[i] = g.at.map(|x| x.round() as u8)));
    which.into_iter().map(|i| now[i as usize]).collect()
}

// ---- a car's skins -----------------------------------------------------------------------------------------------------------

/// Where a shade of the paint lies in nearly all of the skins of one colour, when they are of different ones.
fn tinted(body: &Body, all: &[(i32, Arc<Pic>)]) -> Vec<bool> {
    let of: Vec<(Rgb, &Pic)> = all.iter().filter(|(_, p)| (p.w, p.h) == (body.w, body.h)).filter_map(|(_, p)| match &mains(p, body)[..] {
        [m] if luma(m.rgb) > 20.0 => Some((m.rgb, &**p)), // (the shades of a dark one have no hue)
        _ => None,
    }).collect();
    let mut kinds: Vec<Rgb> = Vec::new();
    for (c, _) in &of {
        if !kinds.iter().any(|k| shade(*k, *c) && shade(*c, *k)) {
            kinds.push(*c);
        }
    }
    let mut n = vec![[0; 2]; body.w * body.h];
    if kinds.len() < 2 || !kinds.iter().any(|k| hue(*k)) {
        return vec![false; n.len()];
    }
    for (m, p) in &of {
        let mut known: FxHashMap<Rgb, bool> = FxHashMap::default();
        for (n, c) in n.iter_mut().zip(p.pixels().map(rgb)) {
            n[hue(*m) as usize] += *known.entry(c).or_insert_with(|| shade(*m, c)) as usize;
        }
    }
    // (what is grey is a shade of every grey paint, so the others are counted apart)
    let all = of.iter().fold([0; 2], |mut a, (m, _)| { a[hue(*m) as usize] += 1; a });
    let on: Vec<bool> = n.into_iter().map(|n| (0..2).all(|k| n[k] * 4 >= all[k] * 3)).collect();
    // (the speckles of a seat are of it too)
    round(&on, body.w).iter().zip(&on).map(|(near, on)| *on || *near >= 0.4).collect()
}

/// The large pictures of a car's skins, and where its paint lies on them.
#[derive(Clone, Default)]
pub struct Skins {
    body: Body,
    all: Vec<(i32, Arc<Pic>)>,
    /// What each skin asked about is painted from (see same_drawing).
    drawings: Arc<Mutex<FxHashMap<i32, Option<Drawing>>>>,
}
type Drawing = (Arc<Pic>, Rgb);
impl Skins {
    pub fn new(geo: &Geometry, car: &str, all: Vec<(i32, Arc<Pic>)>) -> Skins {
        Skins::with(Body::of(geo, car), all)
    }
    fn with(mut body: Body, all: Vec<(i32, Arc<Pic>)>) -> Skins {
        let mut paint = vec![false; body.painted.len()];
        for (_, p) in all.iter().filter(|(_, p)| (p.w, p.h) == (body.w, body.h)) {
            // (a black car's grille has its colour)
            if let Some(m) = mains(p, &body).first().filter(|m| luma(m.rgb) > 20.0) {
                p.pixels().zip(&mut paint).for_each(|(c, on)| *on |= m.of.contains(&rgb(c)));
            }
        }
        body.paint = paint.iter().zip(&body.painted).map(|(a, b)| *a && *b).collect();
        body.tinted = tinted(&body, &all);
        Skins { body, all, drawings: Arc::default() }
    }
    pub fn numbers(&self) -> Vec<i32> {
        self.all.iter().map(|s| s.0).collect()
    }
    pub fn picture(&self, k: i32) -> Option<Arc<Pic>> {
        self.all.iter().find(|s| s.0 == k).map(|s| s.1.clone())
    }
    pub fn mains(&self, k: i32) -> Vec<Main> {
        self.picture(k).map_or(Vec::new(), |p| mains(&p, &self.body))
    }
    /// The skin's picture with other main colours.
    pub fn repainted(&self, k: i32, to: &[(Rgb, Rgb)]) -> Option<Pic> {
        let p = self.picture(k)?;
        // (as many colours as it has: 16, or the 256 of one made larger)
        let most = match crate::tex::colour_count(&p) { 0..=16 => 16, 17..=256 => 256, _ => usize::MAX };
        let mains = mains(&p, &self.body);
        let first = mains.first()?;
        if let (Some(now), [_]) = (to.iter().find(|t| t.0 == first.rgb), &mains[..]) {
            let known = self.drawings.lock().get(&k).cloned();
            let of = known.unwrap_or_else(|| self.same_drawing(k, &p, first.rgb));
            self.drawings.lock().insert(k, of.clone());
            if let Some((q, from)) = of {
                return Some(repaint_on(&p, &q, &self.body, &[(from, now.1)], most));
            }
        }
        Some(repaint(&p, &self.body, to, most))
    }
    /// Another skin of the car that is this one in another colour (painted in this one's it is the same picture) and whose
    /// colour is told better from the rest of the picture: a yellow is in the gold of a badge too, a red is not. In a dark one
    /// the shades of the seams are lost.
    fn same_drawing(&self, k: i32, p: &Arc<Pic>, colour: Rgb) -> Option<Drawing> {
        // the texels that change though they are on no field of the paint
        let loose = |q: &Pic, from: Rgb| {
            let made = repaint(q, &self.body, &[(from, [from[1], from[2], 127 - from[0].min(127)])], 256);
            let n = q.pixels().zip(made.pixels()).filter(|(a, b)| a != b && apart(rgb(*a), from) > 1).count();
            (from.iter().all(|c| *c < 45), n)
        };
        let mut best = hue(colour).then(|| (loose(p, colour), p.clone(), colour));
        for (_, q) in self.all.iter().filter(|(n, q)| *n != k && (q.w, q.h) == (p.w, p.h)) {
            let m = mains(q, &self.body);
            let [Main { rgb: from, .. }] = m[..] else { continue };
            if !hue(from) || best.as_ref().is_some_and(|b| loose(q, from) >= b.0) {
                continue;
            }
            let made = repaint(q, &self.body, &[(from, colour)], 256);
            let off = made.pixels().zip(p.pixels()).filter(|(a, b)| apart(rgb(*a), rgb(*b)) > SAME).count();
            if off * 100 < p.w * p.h * 3 && self.moved_elsewhere(&made, p) < 0.05 {
                best = Some((loose(q, from), q.clone(), from));
            }
        }
        best.map(|b| (b.1, b.2))
    }
    /// How much of the painted body has that very colour in a picture.
    pub fn share(&self, p: &Pic, c: Rgb) -> f64 {
        let on = self.body.zone(&self.body.painted, p.w, p.h);
        let n = p.pixels().zip(&on).filter(|(x, on)| **on && rgb(*x) == c).count();
        n as f64 / on.iter().filter(|x| **x).count().max(1) as f64
    }
    /// What the model has under other lights alone, but the seats in the paint's colour.
    fn no_paint(&self, p: &Pic) -> Vec<bool> {
        let on: Vec<bool> = self.body.other.iter().zip(&self.body.tinted).map(|(o, t)| *o && !t).collect();
        self.body.zone(&on, p.w, p.h)
    }
    /// How much of it has that colour.
    pub fn elsewhere(&self, p: &Pic, c: Rgb) -> f64 {
        let on = self.no_paint(p);
        let n = p.pixels().zip(&on).filter(|(x, on)| **on && apart(rgb(*x), c) <= 16).count();
        n as f64 / on.iter().filter(|x| **x).count().max(1) as f64
    }
    /// How much of it is another colour in the second picture.
    pub fn moved_elsewhere(&self, a: &Pic, b: &Pic) -> f64 {
        let on = self.no_paint(a);
        let n = a.pixels().zip(b.pixels()).zip(&on).filter(|((x, y), on)| **on && apart(rgb(*x), rgb(*y)) > SAME).count();
        n as f64 / on.iter().filter(|x| **x).count().max(1) as f64
    }
}
