//! A model of fewer triangles: edges taken away one by one, the one that changes the shape least first (quadric error
//! metrics), a corner always going to a corner that is there, so the pictures' places stay right along every seam.

use crate::obj::{Corner, Face};
use crate::vec3::{V3, bounds, cross, dot, norm, sub};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// The squared distances to a set of planes, as a symmetric 4x4 matrix.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: V3, d: f64, w: f64) -> Quadric {
        let p = [n[0], n[1], n[2], d];
        let mut q = [0.0; 10];
        let mut k = 0;
        for i in 0..4 {
            for j in i..4 {
                q[k] = w * p[i] * p[j];
                k += 1;
            }
        }
        Quadric(q)
    }
    fn add(&mut self, o: &Quadric) {
        self.0.iter_mut().zip(o.0).for_each(|(a, b)| *a += b);
    }
    fn at(&self, p: V3) -> f64 {
        let (q, [x, y, z]) = (&self.0, p);
        q[0] * x * x + 2.0 * q[1] * x * y + 2.0 * q[2] * x * z + 2.0 * q[3] * x + q[4] * y * y + 2.0 * q[5] * y * z + 2.0 * q[6] * y
            + q[7] * z * z + 2.0 * q[8] * z + q[9]
    }
}
/// The cheapest first; equal ones in the order of their points, so that the same model always comes out the same.
struct Step {
    cost: f64,
    from: u32,
    to: u32,
    turn: (u32, u32),
}
impl PartialEq for Step {
    fn eq(&self, o: &Step) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, o: &Step) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Step {
    fn cmp(&self, o: &Step) -> Ordering {
        o.cost.total_cmp(&self.cost).then(o.from.cmp(&self.from)).then(o.to.cmp(&self.to))
    }
}

struct Model<'a> {
    points: &'a [V3],
    /// Each face's points, numbered by their place: corners at one place are one point.
    at: Vec<[u32; 3]>,
    place: Vec<V3>,
    faces: Vec<Face>,
    live: Vec<bool>,
    round: Vec<Vec<u32>>,
    sum: Vec<Quadric>,
    turn: Vec<u32>,
    uvs: &'a [[f64; 2]],
}
/// Of the same picture, at the same place in it.
type Seam = (u32, [u64; 2]);

impl Model<'_> {
    fn seam(&self, mat: u32, c: &Corner) -> Seam {
        (mat, c.1.map_or([0; 2], |i| self.uvs[i].map(f64::to_bits)))
    }
    fn near(&self, p: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self.round[p as usize].iter().filter(|f| self.live[**f as usize]).flat_map(|f| self.at[*f as usize]).filter(|q| *q != p).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
    fn normal(&self, p: [u32; 3]) -> V3 {
        let [a, b, c] = p.map(|i| self.place[i as usize]);
        cross(sub(b, a), sub(c, a))
    }
    /// The faces that hold both points.
    fn shared(&self, a: u32, b: u32) -> Vec<u32> {
        self.round[a as usize].iter().copied().filter(|f| self.live[*f as usize] && self.at[*f as usize].contains(&b)).collect()
    }
    /// The corner at `p` of the same picture whose place in it is nearest.
    fn nearest(&self, p: u32, mat: u32, c: &Corner) -> Option<Corner> {
        let uv = |c: &Corner| c.1.map_or([0.0; 2], |i| self.uvs[i]);
        let a = uv(c);
        let there = self.round[p as usize].iter().filter(|f| self.live[**f as usize] && self.faces[**f as usize].0 == mat);
        let corner = |f: &u32| self.faces[*f as usize].1[self.at[*f as usize].iter().position(|q| *q == p).expect("a point of the face")];
        let far = |c: &Corner| { let b = uv(c); (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) };
        there.map(corner).min_by(|x, y| far(x).total_cmp(&far(y)))
    }
    /// Which corner of `to` each corner of `from` becomes; none: the seams or the shape would break. loose: a seam may move,
    /// and an open edge.
    fn way(&self, from: u32, to: u32, loose: bool) -> Option<FxHashMap<Seam, Corner>> {
        let shared = self.shared(from, to);
        // an open edge stays one: its points go along it only
        let open = |p: u32| self.near(p).iter().any(|q| self.shared(p, *q).len() == 1);
        if shared.is_empty() || !loose && (shared.len() > 2 || shared.len() == 2 && open(from)) {
            return None;
        }
        let mut map = FxHashMap::default();
        for f in &shared {
            let (at, (mat, c)) = (self.at[*f as usize], &self.faces[*f as usize]);
            let corner = |p: u32| &c[at.iter().position(|q| *q == p).expect("a point of the face")];
            map.insert(self.seam(*mat, corner(from)), *corner(to));
        }
        for f in self.round[from as usize].iter().filter(|f| self.live[**f as usize] && !shared.contains(f)) {
            let (at, (mat, c)) = (self.at[*f as usize], &self.faces[*f as usize]);
            let k = at.iter().position(|q| *q == from)?;
            let seam = self.seam(*mat, &c[k]);
            if !map.contains_key(&seam) {
                map.insert(seam, self.nearest(to, *mat, &c[k]).filter(|_| loose)?);
            }
            let mut moved = at;
            moved[k] = to;
            let (was, now) = (self.normal(at), self.normal(moved));
            if dot(was, now) <= if loose { 0.0 } else { 0.3 } * norm(was) * norm(now) {
                return None;
            }
        }
        Some(map)
    }
    fn step(&self, from: u32, to: u32) -> Step {
        let mut q = self.sum[from as usize];
        q.add(&self.sum[to as usize]);
        Step { cost: q.at(self.place[to as usize]).max(0.0), from, to, turn: (self.turn[from as usize], self.turn[to as usize]) }
    }
}

/// These triangles as `want` of them, or as few as can be without breaking the shape. points and uvs: the whole model's.
pub fn fewer(points: &[V3], uvs: &[[f64; 2]], faces: &[Face], want: usize) -> Vec<Face> {
    let mut seen: FxHashMap<[i64; 3], u32> = FxHashMap::default();
    let mut m = Model {
        points, at: Vec::new(), place: Vec::new(), faces: Vec::new(), live: Vec::new(), round: Vec::new(), sum: Vec::new(), turn: Vec::new(), uvs,
    };
    for f in faces {
        let at = f.1.map(|c| {
            let p = m.points[c.0];
            *seen.entry(p.map(|x| (x * 1e5).round() as i64)).or_insert_with(|| {
                m.place.push(p);
                m.place.len() as u32 - 1
            })
        });
        // (one without a surface draws nothing)
        if at[0] != at[1] && at[1] != at[2] && at[0] != at[2] {
            m.at.push(at);
            m.faces.push(*f);
        }
    }
    let n = m.place.len();
    (m.live, m.round, m.sum, m.turn) = (vec![true; m.at.len()], vec![Vec::new(); n], vec![Quadric::default(); n], vec![0; n]);
    let mut edges: FxHashMap<(u32, u32), Vec<u32>> = FxHashMap::default();
    for (i, at) in m.at.iter().enumerate() {
        let v = m.normal(*at);
        let area = norm(v);
        for k in 0..3 {
            m.round[at[k] as usize].push(i as u32);
            let (a, b) = (at[k], at[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i as u32);
        }
        if area > 0.0 {
            let u = v.map(|x| x / area);
            let q = Quadric::plane(u, -dot(u, m.place[at[0] as usize]), area);
            at.iter().for_each(|p| m.sum[*p as usize].add(&q));
        }
    }
    let mut order: Vec<(u32, u32)> = edges.keys().copied().collect();
    order.sort_unstable();
    for e in &order {
        // an open edge, or one between two pictures: a plane along it holds its line
        let on = &edges[e];
        if on.len() == 2 && m.faces[on[0] as usize].0 == m.faces[on[1] as usize].0 {
            continue;
        }
        let (a, b) = (m.place[e.0 as usize], m.place[e.1 as usize]);
        let side = cross(sub(b, a), m.normal(m.at[on[0] as usize]));
        let long = norm(side);
        if long > 0.0 {
            let u = side.map(|x| x / long);
            let q = Quadric::plane(u, -dot(u, a), 8.0 * dot(sub(b, a), sub(b, a)));
            [e.0, e.1].iter().for_each(|p| m.sum[*p as usize].add(&q));
        }
    }
    m.less(want, false);
    m.less(want, true);
    m.without_specks(want);
    m.faces.iter().zip(&m.live).filter(|f| *f.1).map(|f| *f.0).collect()
}

impl Model<'_> {
    fn left(&self) -> usize {
        self.live.iter().filter(|l| **l).count()
    }
    fn less(&mut self, want: usize, loose: bool) {
        let m = self;
        let mut left = m.left();
        if left <= want {
            return;
        }
        let mut heap: BinaryHeap<Step> = (0..m.place.len() as u32).filter(|p| m.turn[*p as usize] != u32::MAX)
            .flat_map(|p| m.near(p).into_iter().map(move |q| (p, q)).collect::<Vec<_>>()).map(|(p, q)| m.step(p, q)).collect();
        while left > want && let Some(s) = heap.pop() {
        if s.turn != (m.turn[s.from as usize], m.turn[s.to as usize]) {
            continue;
        }
        let Some(map) = m.way(s.from, s.to, loose) else { continue };
        for f in std::mem::take(&mut m.round[s.from as usize]) {
            let i = f as usize;
            if !m.live[i] {
                continue;
            }
            if m.at[i].contains(&s.to) {
                m.live[i] = false;
                left -= 1;
                continue;
            }
            let k = m.at[i].iter().position(|q| *q == s.from).expect("a point of the face");
            let c = map[&m.seam(m.faces[i].0, &m.faces[i].1[k])];
            (m.at[i][k], m.faces[i].1[k]) = (s.to, c);
            m.round[s.to as usize].push(f);
        }
        let q = m.sum[s.from as usize];
        m.sum[s.to as usize].add(&q);
        m.turn[s.from as usize] = u32::MAX;
        m.turn[s.to as usize] += 1;
        let near: FxHashSet<u32> = m.near(s.to).into_iter().collect();
        for p in near {
            heap.push(m.step(s.to, p));
            heap.push(m.step(p, s.to));
        }
        }
    }
    /// The small loose pieces gone, the smallest first, while there is too much: a grille, a badge.
    fn without_specks(&mut self, want: usize) {
        let mut left = self.left();
        if left <= want {
            return;
        }
        let mut piece = vec![u32::MAX; self.at.len()];
        let mut all: Vec<(f64, Vec<u32>)> = Vec::new();
        for i in 0..self.at.len() {
            if !self.live[i] || piece[i] != u32::MAX {
                continue;
            }
            let (mut mine, mut todo) = (Vec::new(), vec![i as u32]);
            piece[i] = all.len() as u32;
            while let Some(f) = todo.pop() {
                mine.push(f);
                for g in self.at[f as usize].iter().flat_map(|p| &self.round[*p as usize]) {
                    if self.live[*g as usize] && piece[*g as usize] == u32::MAX {
                        piece[*g as usize] = all.len() as u32;
                        todo.push(*g);
                    }
                }
            }
            let b = bounds(mine.iter().flat_map(|f| self.at[*f as usize]).map(|p| self.place[p as usize])).unwrap_or_default();
            all.push((norm(sub(b.1, b.0)), mine));
        }
        let b = bounds(self.at.iter().zip(&self.live).filter(|x| *x.1).flat_map(|x| *x.0).map(|p| self.place[p as usize])).unwrap_or_default();
        let speck = 0.15 * norm(sub(b.1, b.0));
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (size, mine) in all {
            if left <= want || size > speck {
                break;
            }
            left -= mine.len();
            mine.iter().for_each(|f| self.live[*f as usize] = false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A sheet of n by n squares, its left half of one picture and its right half of another.
    fn sheet(n: usize, high: impl Fn(f64, f64) -> f64) -> (Vec<V3>, Vec<[f64; 2]>, Vec<Face>) {
        let (mut p, mut uv, mut f) = (Vec::new(), Vec::new(), Vec::new());
        for y in 0..=n {
            for x in 0..=n {
                let (x, y) = (x as f64 / n as f64, y as f64 / n as f64);
                p.push([x, y, high(x, y)]);
                uv.push([x, y]);
            }
        }
        let c = |x: usize, y: usize| (y * (n + 1) + x, Some(y * (n + 1) + x), None);
        for y in 0..n {
            for x in 0..n {
                let mat = (x >= n / 2) as u32;
                f.push((mat, [c(x, y), c(x + 1, y), c(x + 1, y + 1)]));
                f.push((mat, [c(x, y), c(x + 1, y + 1), c(x, y + 1)]));
            }
        }
        (p, uv, f)
    }
    fn area(p: &[V3], f: &[Face], mat: u32) -> f64 {
        f.iter().filter(|f| f.0 == mat).map(|f| norm(cross(sub(p[f.1[1].0], p[f.1[0].0]), sub(p[f.1[2].0], p[f.1[0].0]))) / 2.0).sum()
    }
    #[test]
    fn a_flat_sheet_keeps_its_outline_and_its_seam() {
        let (p, uv, f) = sheet(16, |_, _| 0.0);
        let few = fewer(&p, &uv, &f, 8);
        assert!(few.len() <= 8, "{} of {}", few.len(), f.len());
        for mat in [0, 1] {
            assert!((area(&p, &few, mat) - 0.5).abs() < 1e-9, "each picture keeps its half");
        }
        assert!(few.iter().all(|f| f.1.iter().all(|c| c.1 == Some(c.0))), "each corner keeps its own place in the picture");
    }
    #[test]
    fn a_bent_one_keeps_its_shape() {
        let high = |x: f64, y: f64| 0.3 * (3.0 * x).sin() * (2.0 * y).cos();
        let (p, uv, f) = sheet(32, high);
        let few = fewer(&p, &uv, &f, 300);
        assert!(few.len() <= 300 && few.len() > 200, "{}", few.len());
        for t in &few {
            let mid: V3 = std::array::from_fn(|k| t.1.iter().map(|c| p[c.0][k]).sum::<f64>() / 3.0);
            assert!((mid[2] - high(mid[0], mid[1])).abs() < 0.02, "{mid:?}");
        }
        assert_eq!(fewer(&p, &uv, &f, 300).iter().map(|f| f.1.map(|c| c.0)).collect::<Vec<_>>(), few.iter().map(|f| f.1.map(|c| c.0)).collect::<Vec<_>>());
    }
    #[test]
    fn enough_already_stays() {
        let (p, uv, f) = sheet(4, |_, _| 0.0);
        assert_eq!(fewer(&p, &uv, &f, 1000).len(), f.len());
    }
}
