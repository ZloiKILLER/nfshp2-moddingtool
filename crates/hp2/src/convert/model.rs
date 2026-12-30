//! The model on its way: faces by their material, written as the OBJ the import reads.

use std::fmt::Write;

use crate::donor::Tri;
use crate::vec3::V3;

#[derive(Clone, Copy)]
pub struct Corner {
    pub p: V3,
    pub n: V3,
    /// As an OBJ has it: from the picture's lower left corner.
    pub uv: [f64; 2],
    /// Underground's own darkening, 0 none .. 1 black, of a part that is lit as the stock cars' paint is (brighter facing
    /// up, 14 + 9 * the normal's up); none: glass, lamps, wheels, the plain 15 the stock glass has.
    pub shade: Option<f64>,
}
/// Its corners, and the colour its light material multiplies the picture by.
pub type Face = ([Corner; 3], Option<V3>);

/// Faces by their material, in the order the materials came.
#[derive(Default)]
pub struct Faces(Vec<(String, Vec<Face>)>);
impl Faces {
    pub fn add(&mut self, label: &str, f: Face) {
        match self.0.iter_mut().find(|g| g.0 == label) {
            Some(g) => g.1.push(f),
            None => self.0.push((label.into(), vec![f])),
        }
    }
    /// Triangles of a mesh; uv: a vertex's place in the picture.
    pub fn put(&mut self, label: &str, tris: &[Tri], m: &Mesh, uv: impl Fn(usize) -> [f64; 2], lit: bool, tint: Option<V3>) {
        for t in tris {
            let corner = |k: u32| {
                let k = k as usize;
                Corner { p: m.pos[k], n: m.normal[k], uv: uv(k), shade: lit.then(|| m.shade[k]) }
            };
            self.add(label, (t.map(corner), tint));
        }
    }
}

/// A part's vertices, where they come to stand.
pub struct Mesh {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    /// How dark the vertex colours are taken for: their mean. Empty where nothing is lit by it.
    pub shade: Vec<f64>,
}

/// HP2 keeps the light baked into its vertex colours (RGB555: 15 of 31 shows the picture as it is, 31 twice as bright).
const PLAIN: f64 = 15.0 / 31.0;

pub struct Obj {
    pub text: String,
    count: usize,
    /// Materials with a vertex level of their own.
    pub levels: Vec<(String, f64)>,
}
impl Obj {
    pub fn new() -> Obj {
        Obj { text: "mtllib none.mtl\n".into(), count: 0, levels: Vec::new() }
    }
    pub fn put(&mut self, name: &str, faces: &Faces) {
        let out = &mut self.text;
        writeln!(out, "o {name}").unwrap();
        for (label, list) in &faces.0 {
            writeln!(out, "usemtl {label}").unwrap();
            let level = self.levels.iter().find(|l| l.0 == *label).map_or(PLAIN, |l| l.1);
            for (corners, tint) in list {
                for c in corners {
                    let k = c.shade.map_or(level, |s| ((14.0 + 9.0 * c.n[2]) * (1.0 - 0.6 * s) / 31.0).clamp(3.0 / 31.0, 1.0));
                    let [r, g, b] = tint.map_or([k; 3], |t| t.map(|t| (k * t).clamp(0.0, 1.0)));
                    let ([x, y, z], [i, j, l], [u, v]) = (c.p, c.n, c.uv);
                    writeln!(out, "v {x:.6} {y:.6} {z:.6} {r:.4} {g:.4} {b:.4}\nvt {u:.6} {v:.6}\nvn {i:.5} {j:.5} {l:.5}").unwrap();
                }
                let [a, b, c] = [1, 2, 3].map(|i| self.count + i);
                writeln!(out, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}").unwrap();
                self.count += 3;
            }
        }
    }
}
