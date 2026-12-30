//! A car's collision volume: the convex solid <CAR>_CV in its GEOMETRY.geo that the game tests against the world and the
//! other cars (not the drawn body, and not the CarType record's box, which only gives the physics its inertia).
//!
//! The solid sits in a container chunk 0x80034020 as five chunks, each one's data 16-aligned from the file's start:
//!   0x34021 header: 48 bytes of zeros, u32 the name's hash, the name;
//!   0x34024 vertices, 20 bytes: u8 0, u8 edges, u16 0, f32 x y z, u32 the first of its planes;
//!   0x34023 edges, 12 bytes: u8 1, u8 4, s16 x y z (the direction from its first vertex to its second, a unit vector in
//!           1/8192), u32 the first of its four planes (two vertices, then two faces);
//!   0x34022 faces, 24 bytes: u8 2, u8 edges, u16 0, f32 the normal, f32 the plane's offset, u32 the first of its planes;
//!   0x34025 planes, 24 bytes: u32 0, f32 the normal, f32 offset, u32 the feature on its other side (index << 4 | kind).
//! The planes are each feature's Voronoi region (V-Clip). In every car of the game their numbers are (0, 0, 1) and 0: the
//! game makes them at load from the rest, so only their links matter and they are left as they are.
//!
//! Every racer's volume is one shape (36 vertices, 102 edges, 68 faces) fitted to its body. A replacement body takes the
//! target's volume moved and stretched axis by axis from the old body's box to the new one's (fit), so it keeps the same
//! relation to the body that the original had.

use crate::Res;
use crate::chunk::*;
use crate::vec3::V3;

const CONTAINER: u32 = 0x80034020;
const IDS: [u32; 5] = [0x34021, 0x34024, 0x34023, 0x34022, 0x34025];
const SIZES: [usize; 4] = [20, 12, 24, 24];
const UNIT: f32 = 8192.0;
type F3 = [f32; 3];

#[derive(Clone, Debug)]
pub struct Volume {
    pub name: String,
    /// Where the vertices, the edges and the faces stand in the file.
    at: [usize; 3],
    pub vertices: Vec<F3>,
    pub directions: Vec<[i16; 3]>,
    pub normals: Vec<F3>,
    pub offsets: Vec<f32>,
    /// Each edge's two vertices and two faces.
    pub edges: Vec<([usize; 2], [usize; 2])>,
    /// Each face's edges.
    pub faces: Vec<Vec<usize>>,
}

fn f3(b: &[u8], at: usize) -> F3 {
    std::array::from_fn(|k| f32_at(b, at + 4 * k))
}

fn read(buf: &[u8], g: &[Chunk]) -> Volume {
    let start = |k: usize| g[k].body().next_multiple_of(16);
    let count = |k: usize| g[k + 1].end().saturating_sub(start(k + 1)) / SIZES[k];
    let (v, e, f, p) = (start(1), start(2), start(3), start(4));
    let feature = |plane: usize| u32_at(buf, p + 24 * plane + 20) as usize >> 4;
    let link = |at: usize| u32_at(buf, at) as usize;
    let edge = |i: usize| {
        let l = link(e + 12 * i + 8);
        ([feature(l), feature(l + 1)], [feature(l + 2), feature(l + 3)])
    };
    let face = |i: usize| {
        let l = link(f + 24 * i + 20);
        (0..buf[f + 24 * i + 1] as usize).map(|k| feature(l + k)).collect()
    };
    Volume {
        name: name_at(buf, start(0) + 52, g[0].end() - start(0) - 52),
        at: [v, e, f],
        vertices: (0..count(0)).map(|i| f3(buf, v + 20 * i + 4)).collect(),
        directions: (0..count(1)).map(|i| std::array::from_fn(|k| i16_at(buf, e + 12 * i + 2 + 2 * k))).collect(),
        normals: (0..count(2)).map(|i| f3(buf, f + 24 * i + 4)).collect(),
        offsets: (0..count(2)).map(|i| f32_at(buf, f + 24 * i + 16)).collect(),
        edges: (0..count(1)).map(edge).collect(),
        faces: (0..count(2)).map(face).collect(),
    }
}

/// Every collision solid of a file (GEOMETRY.geo).
pub fn volumes(buf: &[u8]) -> Res<Vec<Volume>> {
    let mut out = Vec::new();
    for c in all_chunks(buf)?.iter().filter(|c| c.id == CONTAINER) {
        for g in c.inside(buf)?.chunks_exact(5).filter(|g| g.iter().map(|c| c.id).eq(IDS)) {
            out.push(read(buf, g));
        }
    }
    Ok(out)
}
pub fn volume(buf: &[u8], name: &str) -> Res<Option<Volume>> {
    Ok(volumes(buf)?.into_iter().find(|v| v.name.eq_ignore_ascii_case(name)))
}

/// Single-precision products added in double, as the Python tool's library has them.
fn dot(a: F3, b: F3) -> f32 {
    (0..3).map(|k| (a[k] * b[k]) as f64).sum::<f64>() as f32
}

impl Volume {
    /// Every point p goes to p * scale + offset (scale per axis, all > 0): the vertices, the faces' normals and offsets,
    /// the edges' directions.
    pub fn stretch(&mut self, scale: V3, offset: V3) {
        let (scale, offset) = (scale.map(|x| x as f32), offset.map(|x| x as f32));
        self.vertices.iter_mut().for_each(|v| *v = std::array::from_fn(|k| v[k] * scale[k] + offset[k]));
        for (i, n) in self.normals.iter_mut().enumerate() {
            let m: F3 = std::array::from_fn(|k| n[k] / scale[k]);
            let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
            *n = m.map(|x| x / l);
            let ends = set_order(self.faces[i].iter().flat_map(|&e| self.edges[e].0));
            self.offsets[i] = mean(&ends.iter().map(|&v| dot(*n, self.vertices[v])).collect::<Vec<_>>());
        }
        for (d, ([a, b], _)) in self.directions.iter_mut().zip(&self.edges) {
            let v: F3 = std::array::from_fn(|k| self.vertices[*b][k] - self.vertices[*a][k]);
            let l = dot(v, v).sqrt().max(1e-9);
            *d = v.map(|x| (x / l * UNIT).trunc() as i16);
        }
    }

    /// The solid's numbers back into the file they were read from.
    pub fn write_into(&self, buf: &mut [u8]) {
        let put = |buf: &mut [u8], at: usize, v: F3| (0..3).for_each(|k| put_f32(buf, at + 4 * k, v[k]));
        for (i, v) in self.vertices.iter().enumerate() {
            put(buf, self.at[0] + 20 * i + 4, *v);
        }
        for (i, d) in self.directions.iter().enumerate() {
            (0..3).for_each(|k| put_u16(buf, self.at[1] + 12 * i + 2 + 2 * k, d[k] as u16));
        }
        for (i, (n, d)) in self.normals.iter().zip(&self.offsets).enumerate() {
            put(buf, self.at[2] + 24 * i + 4, *n);
            put_f32(buf, self.at[2] + 24 * i + 16, *d);
        }
    }
}

/// The sum of eight and more goes eight at a time, as numpy's.
fn mean(x: &[f32]) -> f32 {
    let whole = if x.len() < 8 { 0 } else { x.len() & !7 };
    let mut r = [0f32; 8];
    x[..whole].chunks_exact(8).enumerate().for_each(|(i, c)| (0..8).for_each(|k| r[k] = if i == 0 { c[k] } else { r[k] + c[k] }));
    let head = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
    x[whole..].iter().fold(head, |s, v| s + v) / x.len() as f32
}

/// Numbers once each, in the order a Python set of them is gone through: what is added up in single precision depends on it.
fn set_order(xs: impl Iterator<Item = usize>) -> Vec<usize> {
    fn place(t: &mut [Option<usize>], x: usize) -> bool {
        let mask = t.len() - 1;
        let (mut i, mut perturb) = (x & mask, x);
        loop {
            for j in i..=if i + 9 <= mask { i + 9 } else { i } {
                match t[j] {
                    None => {
                        t[j] = Some(x);
                        return true;
                    }
                    Some(y) if y == x => return false,
                    _ => {}
                }
            }
            perturb >>= 5;
            i = (i * 5 + 1 + perturb) & mask;
        }
    }
    let (mut t, mut used) = (vec![None; 8], 0);
    for x in xs {
        used += place(&mut t, x) as usize;
        if used * 5 >= (t.len() - 1) * 3 {
            let mut n = 8;
            while n <= used * 4 {
                n <<= 1;
            }
            let mut wider = vec![None; n];
            t.into_iter().flatten().for_each(|y| _ = place(&mut wider, y));
            t = wider;
        }
    }
    t.into_iter().flatten().collect()
}

/// The solid <name> stretched in place from one box to another ((least, greatest) each); None: the file has no such solid.
pub fn fit(buf: &mut [u8], name: &str, old: (V3, V3), new: (V3, V3)) -> Res<Option<Volume>> {
    let Some(mut v) = volume(buf, name)? else { return Ok(None) };
    let scale: V3 = std::array::from_fn(|k| (new.1[k] - new.0[k]) / (old.1[k] - old.0[k]).max(1e-6));
    v.stretch(scale, std::array::from_fn(|k| new.0[k] - old.0[k] * scale[k]));
    v.write_into(buf);
    Ok(Some(v))
}
