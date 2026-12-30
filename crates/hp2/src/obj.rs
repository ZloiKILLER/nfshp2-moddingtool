//! A car's or a track's geometry as Wavefront OBJ and back.
//!
//! Export: one object per solid (MCLAREN_A, MCLAREN_TIRE_FRONT_A, ...), vertices welded, vertex colours as `v x y z r g b`,
//! normals where the strips have them, UV with V = 1 - T. The material name carries what a strip needs besides its texture:
//! `<texture>__f<strip flags hex>__l<light material>__n<1 with normals>`.
//!
//! Import: any topology. An object named after a solid of the file replaces that solid: its triangles are grouped by
//! material, turned into triangle strips and packed into strip packets of at most 30 vertices, as the disc's packer lays
//! them out. What OBJ cannot carry (the vertex alpha bit, colours when the OBJ has none, the body damage keys) comes from
//! the nearest vertex of the solid being replaced. Solids not in the OBJ stay as they are, byte for byte.
//!
//! What an editor does to the names and numbers is put right where it can be and said (the lines marked bad): Blender's
//! .001 at the end of a name, centimetres for metres, a material that is no picture of the game's, a part of another name.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::hash::Hash;
use std::path::Path;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::chunk::*;
use crate::geometry::{DamageInfo, Geometry, Item, Solid, StripEntry};
use crate::strip::{MAX_STRIP_VERTS, Strip, Vertex, encode_strip};
use crate::vec3::*;
use crate::{Line, Res, bail, fault, line};

const ENTRY_SCALE: u16 = 0x8000;
/// The chunk of a person's bones in his solid.
const BONES: u32 = 0x34007;
/// A size against the old part's that is another unit: how many of it make a metre.
const UNITS: [(f64, &str); 6] = [(100.0, "centimetres"), (1000.0, "millimetres"), (39.3701, "inches"), (0.01, "hundreds of metres"),
                                 (0.001, "kilometres"), (0.0254, "another unit")];

/// Names of pictures by their hash, and the other way round (in capitals).
pub type Names = FxHashMap<u32, String>;
pub type Hashes = FxHashMap<String, u32>;

/// What has solids: a car's geometry, a track.
pub trait Parts {
    fn solids(&self) -> Vec<&Solid>;
    fn solids_mut(&mut self) -> Vec<&mut Solid>;
    fn damage_mut(&mut self) -> Vec<&mut DamageInfo>;
}
impl Parts for Geometry {
    fn solids(&self) -> Vec<&Solid> {
        Geometry::solids(self).iter().collect()
    }
    fn solids_mut(&mut self) -> Vec<&mut Solid> {
        Geometry::solids_mut(self).into_iter().flatten().collect()
    }
    fn damage_mut(&mut self) -> Vec<&mut DamageInfo> {
        self.items.iter_mut().filter_map(|i| if let Item::Damage(d) = i { Some(d) } else { None }).collect()
    }
}

// ---- materials ---------------------------------------------------------------------------------------------------------------

pub fn material_name(tex: &str, flags: u16, lm: i32, normals: bool) -> String {
    format!("{tex}__f{flags:04X}__l{lm}__n{}", normals as u8)
}

/// Without Blender's end of a name it had already (.001).
fn unnumbered(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((n, d)) if d.len() == 3 && d.bytes().all(|c| c.is_ascii_digit()) => n,
        _ => name,
    }
}

/// The texture part of a material's name, and the flags, light material and normals it says.
pub fn parse_material(name: &str) -> (&str, Option<u16>, Option<i32>, Option<bool>) {
    let mut parts = unnumbered(name).split("__");
    let (tex, mut flags, mut lm, mut normals) = (parts.next().unwrap(), None, None, None);
    for p in parts {
        match p.split_at_checked(1) {
            Some(("f", x)) => flags = u16::from_str_radix(x, 16).ok().or(flags),
            Some(("l", x)) => lm = x.parse().ok().or(lm),
            Some(("n", x)) => normals = Some(x == "1"),
            _ => {}
        }
    }
    (tex, flags, lm, normals)
}

pub fn texture_label(h: Option<u32>, names: &Names) -> String {
    match h {
        None => "NONE".into(),
        Some(h) => names.get(&h).cloned().unwrap_or_else(|| format!("H{h:08X}")),
    }
}

// ---- export ------------------------------------------------------------------------------------------------------------------

/// An object of the OBJ: a solid, moved by its matrix when it has one.
pub struct Object<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub matrix: Option<Matrix>,
    /// The matrix flips the winding.
    pub mirrored: bool,
}
pub fn objects_of<'a>(solids: impl IntoIterator<Item = &'a Solid>) -> Vec<Object<'a>> {
    solids.into_iter().map(|s| Object { name: s.full_name(), solid: s, matrix: None, mirrored: false }).collect()
}

/// Materials of an OBJ: name -> its picture's label.
pub type Materials = BTreeMap<String, String>;

/// Puts a number as printf's %.<digits>g does.
fn put_g(out: &mut String, x: f64, digits: usize) {
    if x == 0.0 {
        return out.push_str(if x.is_sign_negative() { "-0" } else { "0" });
    }
    let from = out.len();
    write!(out, "{x:.*e}", digits - 1).unwrap();
    let e = from + out[from..].rfind('e').unwrap();
    let exp: i32 = out[e + 1..].parse().unwrap();
    out.truncate(e);
    let trim = |out: &mut String| {
        if out[from..].contains('.') {
            let end = out.trim_end_matches('0').trim_end_matches('.').len();
            out.truncate(end);
        }
    };
    if exp < -4 || exp >= digits as i32 {
        trim(out);
        write!(out, "e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs()).unwrap();
        return;
    }
    // the same digits with the point moved
    let first = from + (x < 0.0) as usize;
    if exp < 0 {
        if digits > 1 {
            out.remove(first + 1);
        }
        out.insert_str(first, &"0.000"[..1 + exp.unsigned_abs() as usize]);
    } else if digits > 1 {
        out.remove(first + 1);
        let at = first + 1 + exp as usize;
        if at < out.len() {
            out.insert(at, '.');
        }
    }
    trim(out);
}

/// The text of an OBJ of these objects; the materials are added to `mats`.
pub fn obj_text(objects: &[Object], names: &Names, mtl: &str, mats: &mut Materials) -> String {
    let mut o = String::with_capacity(1 << 20);
    write!(o, "# NFS Hot Pursuit 2 car geometry, hp2assets\n# x forward, y left, z up; V = 1 - T\nmtllib {mtl}\n").unwrap();
    let (mut nv, mut nt, mut nn) = (0u32, 0u32, 0u32);
    let row = |o: &mut String, head: &str, xs: &[(f64, usize)]| {
        o.push_str(head);
        for &(x, d) in xs {
            o.push(' ');
            put_g(o, x, d);
        }
        o.push('\n');
    };
    type Corner = (u32, u32, u32);
    for ob in objects {
        writeln!(o, "o {}", ob.name).unwrap();
        let (s, m) = (ob.solid, &ob.matrix);
        let (mut vs, mut ts, mut ns) = (FxHashMap::default(), FxHashMap::default(), FxHashMap::default());
        let mut faces: Vec<(String, Vec<[Corner; 3]>)> = Vec::new();
        let mut place: FxHashMap<(i32, u16, i32, bool), usize> = FxHashMap::default();
        for (e, st) in s.entries.iter().zip(&s.strips) {
            let normals = st.verts[0].normal.is_some();
            let corners: Vec<Corner> = st
                .verts
                .iter()
                .map(|v| {
                    let vk = (v.pos.map(|x| (x as f32).to_bits()), v.rgba);
                    let vi = *vs.entry(vk).or_insert_with(|| {
                        nv += 1;
                        let p = m.map_or(v.pos, |m| m.point(v.pos));
                        let c = [0, 5, 10].map(|k| (v.rgba >> k & 31) as f64 / 31.0);
                        row(&mut o, "v", &[(p[0], 9), (p[1], 9), (p[2], 9), (c[0], 9), (c[1], 9), (c[2], 9)]);
                        nv
                    });
                    let ti = *ts.entry(v.st.map(|x| (x as f32).to_bits())).or_insert_with(|| {
                        nt += 1;
                        row(&mut o, "vt", &[(v.st[0], 9), (1.0 - v.st[1], 17)]);
                        nt
                    });
                    let ni = v.normal.filter(|_| normals).map_or(0, |n| {
                        *ns.entry(n).or_insert_with(|| {
                            nn += 1;
                            // the stored bytes over 127, not normalised: they come back exactly
                            let f = n.map(|c| c as f64 / 127.0);
                            let f = m.map_or(f, |m| m.turn(f));
                            row(&mut o, "vn", &f.map(|x| (x, 9)));
                            nn
                        })
                    });
                    (vi, ti, ni)
                })
                .collect();
            let at = *place.entry((e.texture(), e.flags(), st.light_material, normals)).or_insert_with(|| {
                let h = usize::try_from(e.texture()).ok().and_then(|i| s.textures.get(i)).copied();
                let label = texture_label(h, names);
                let mat = material_name(&label, e.flags(), st.light_material, normals);
                mats.insert(mat.clone(), label);
                faces.iter().position(|f| f.0 == mat).unwrap_or_else(|| {
                    faces.push((mat, Vec::new()));
                    faces.len() - 1
                })
            });
            let turned = |[a, b, c]: [usize; 3]| if ob.mirrored { [a, c, b] } else { [a, b, c] };
            faces[at].1.extend(st.triangles().map(|t| turned(t).map(|i| corners[i])));
        }
        for (mat, tris) in &faces {
            writeln!(o, "usemtl {mat}").unwrap();
            for t in tris {
                o.push('f');
                for (v, t, n) in t {
                    if *n == 0 { write!(o, " {v}/{t}") } else { write!(o, " {v}/{t}/{n}") }.unwrap();
                }
                o.push('\n');
            }
        }
    }
    o
}

/// The .mtl of these materials. picture(label): the picture's name; none for the whole .mtl: a grey model.
pub fn mtl_text(mats: &Materials, picture: Option<&dyn Fn(&str) -> Option<String>>, dir: &str) -> String {
    let mut o = String::new();
    for (mat, label) in mats {
        match picture {
            None => write!(o, "newmtl {mat}\nKd 0.7 0.7 0.7\n\n"),
            Some(p) => {
                let map = p(label).map_or(String::new(), |png| format!("map_Kd {dir}/{png}.png\n"));
                write!(o, "newmtl {mat}\nKd 1 1 1\n{map}\n")
            }
        }
        .unwrap();
    }
    o
}

// ---- OBJ reader --------------------------------------------------------------------------------------------------------------

/// A corner of a face: its point, its place in the picture, its normal.
pub(crate) type Corner = (usize, Option<usize>, Option<usize>);
/// A triangle and its material's number.
pub(crate) type Face = (u32, [Corner; 3]);

#[derive(Default, Debug, Clone)]
pub struct ObjMesh {
    pub v: Vec<V3>,
    pub colour: Vec<Option<V3>>,
    pub vt: Vec<[f64; 2]>,
    pub vn: Vec<V3>,
    pub materials: Vec<String>,
    /// In the file's order.
    pub objects: Vec<(String, Vec<Face>)>,
}

pub fn read_obj(path: &Path) -> Res<ObjMesh> {
    let b = fs::read(path)?;
    parse_obj(&String::from_utf8_lossy(&b))
}
pub fn parse_obj(text: &str) -> Res<ObjMesh> {
    let mut m = ObjMesh { materials: vec!["NONE".into()], ..Default::default() };
    let (mut cur, mut mat): (Option<usize>, u32) = (None, 0);
    let open = |m: &mut ObjMesh, name: &str| match m.objects.iter().position(|o| o.0 == name) {
        Some(i) => i,
        None => {
            m.objects.push((name.into(), Vec::new()));
            m.objects.len() - 1
        }
    };
    let mut mats: FxHashMap<String, u32> = FxHashMap::default();
    for (at, l) in text.lines().enumerate() {
        let bad = || fault!("line %d of the OBJ cannot be read: %s", at + 1, l.trim().chars().take(80).collect::<String>());
        let mut p = l.split_whitespace();
        let Some(k) = p.next() else { continue };
        let mut numbers = |n: usize| -> Res<Vec<f64>> { p.by_ref().take(n).map(|x| x.parse().map_err(|_| bad())).collect() };
        let three = |x: &[f64]| -> Res<V3> { x.get(..3).and_then(|x| x.try_into().ok()).ok_or_else(bad) };
        let rest = |p: std::str::SplitWhitespace| p.collect::<Vec<_>>().join(" ");
        match k {
            "v" => {
                let x = numbers(6)?;
                m.v.push(three(&x)?);
                m.colour.push(x.get(3..6).map(|c| c.try_into().unwrap()));
            }
            "vt" => {
                let x = numbers(2)?;
                m.vt.push([*x.first().ok_or_else(bad)?, x.get(1).copied().unwrap_or(0.0)]);
            }
            "vn" => {
                let x = numbers(3)?;
                m.vn.push(three(&x)?);
            }
            "o" | "g" => {
                let name = Some(rest(p)).filter(|n| !n.is_empty()).unwrap_or("default".into());
                if k == "g" && cur.is_some_and(|c| name.starts_with(&m.objects[c].0)) {
                    continue; // Blender's "g object_material" groups stay in their object
                }
                cur = Some(open(&mut m, &name));
            }
            "usemtl" => {
                let name = rest(p);
                mat = *mats.entry(name.clone()).or_insert_with(|| {
                    m.materials.push(name);
                    m.materials.len() as u32 - 1
                });
            }
            "f" => {
                let c = *cur.get_or_insert_with(|| open(&mut m, "default"));
                let one = |s: &str, n: usize| -> Res<usize> {
                    let i: i64 = s.parse().map_err(|_| bad())?;
                    let i = if i > 0 { i - 1 } else { n as i64 + i };
                    usize::try_from(i).ok().filter(|i| *i < n).ok_or_else(bad)
                };
                let mut poly: Vec<Corner> = Vec::with_capacity(4);
                for q in p {
                    let mut q = q.split('/');
                    let v = one(q.next().unwrap(), m.v.len())?;
                    let mut opt = |n| q.next().filter(|s| !s.is_empty()).map(|s| one(s, n)).transpose();
                    poly.push((v, opt(m.vt.len())?, opt(m.vn.len())?));
                }
                if poly.len() == 3 {
                    m.objects[c].1.push((mat, [poly[0], poly[1], poly[2]]));
                } else {
                    let points: Vec<V3> = poly.iter().map(|c| m.v[c.0]).collect();
                    m.objects[c].1.extend(cut(&points).into_iter().map(|t| (mat, t.map(|i| poly[i]))));
                }
            }
            _ => {}
        }
    }
    Ok(m)
}

/// A polygon's triangles, the same way round: a fan where it is convex, ears cut off one by one where it is not.
pub fn cut(p: &[V3]) -> Vec<[usize; 3]> {
    let n = p.len();
    let fan = || (1..n.max(2) - 1).map(|i| [0, i, i + 1]).collect::<Vec<_>>();
    if n < 4 {
        return fan();
    }
    let mut normal = [0.0; 3];
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let turn = |a: usize, b: usize, c: usize| dot(cross(sub(p[b], p[a]), sub(p[c], p[b])), normal);
    if normal == [0.0; 3] || (0..n).all(|i| turn(i, (i + 1) % n, (i + 2) % n) >= 0.0) {
        return fan();
    }
    let (mut left, mut out): (Vec<usize>, Vec<[usize; 3]>) = ((0..n).collect(), Vec::new());
    while left.len() > 3 {
        let l = left.len();
        let corner = |k: usize| [left[(k + l - 1) % l], left[k], left[(k + 1) % l]];
        let ear = |k: &usize| {
            let [a, b, c] = corner(*k);
            let inside = |x: usize| turn(a, b, x) >= 0.0 && turn(b, c, x) >= 0.0 && turn(c, a, x) >= 0.0;
            turn(a, b, c) > 0.0 && !left.iter().any(|&x| x != a && x != b && x != c && inside(x))
        };
        let k = (0..l).find(ear).unwrap_or(1); // it crosses itself: no ear, any corner
        out.push(corner(k));
        left.remove(k);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

// ---- strips ------------------------------------------------------------------------------------------------------------------
//
// In a sub-strip starting at local vertex 0 (0 and 1 suppressed), the triangle completed by local vertex v is (v-2, v-1, v)
// for an even v and (v-2, v, v-1) for an odd one (Strip::triangles). A strip is built so that each of its triangles comes out
// with the winding the OBJ face has.

/// Triangle strips (lists of vertex ids) covering `tris`, each listed in the order above.
pub fn stripify(tris: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let round = |[a, b, c]: [u32; 3]| [[a, b, c], [b, c, a], [c, a, b]];
    let mut edge: FxHashMap<(u32, u32), Vec<(u32, u32)>> = FxHashMap::default();
    for (i, t) in tris.iter().enumerate() {
        round(*t).iter().for_each(|&[x, y, z]| edge.entry((x, y)).or_default().push((i as u32, z)));
    }
    let neighbours = |t: &[u32; 3]| round(*t).iter().map(|[x, y, _]| edge.get(&(*y, *x)).map_or(0, Vec::len)).sum::<usize>();
    let mut order: Vec<usize> = (0..tris.len()).collect();
    order.sort_by_cached_key(|&i| neighbours(&tris[i]));
    let (mut used, mut mark, mut stamp) = (vec![false; tris.len()], vec![0u32; tris.len()], 0u32);
    let mut strips = Vec::new();
    for i in order {
        if used[i] {
            continue;
        }
        let mut best: Option<(Vec<u32>, Vec<u32>)> = None;
        for start in round(tris[i]) {
            stamp += 1;
            let (mut s, mut mine) = (start.to_vec(), vec![i as u32]);
            mark[i] = stamp;
            loop {
                let (v, l, k) = (s.len(), s[s.len() - 1], s[s.len() - 2]);
                // the next triangle is (s[v-2], s[v], s[v-1]) at an odd place: it holds the edge s[v-1] -> s[v-2]
                let key = if v & 1 == 1 { (l, k) } else { (k, l) };
                let free = |j: &&(u32, u32)| !used[j.0 as usize] && mark[j.0 as usize] != stamp;
                let Some(&(j, z)) = edge.get(&key).and_then(|e| e.iter().find(free)) else { break };
                mark[j as usize] = stamp;
                mine.push(j);
                s.push(z);
            }
            if best.as_ref().is_none_or(|b| s.len() > b.0.len()) {
                best = Some((s, mine));
            }
        }
        let (s, mine) = best.unwrap();
        mine.into_iter().for_each(|j| used[j as usize] = true);
        strips.push(s);
    }
    strips
}

/// Packets of at most `limit` vertices: each a list of vertex ids and the restart flags. A strip longer than a packet is cut
/// at an even vertex, so its triangles keep their winding.
pub fn pack_strips(strips: &[Vec<u32>], limit: usize) -> Vec<(Vec<u32>, Vec<bool>)> {
    let (mut out, mut cur, mut dead) = (Vec::new(), Vec::new(), Vec::new());
    let mut flush = |cur: &mut Vec<u32>, dead: &mut Vec<bool>| {
        if !cur.is_empty() {
            out.push((std::mem::take(cur), std::mem::take(dead)));
        }
    };
    for s in strips {
        let mut rem = &s[..];
        while !rem.is_empty() {
            let room = limit - cur.len();
            let take = if rem.len() <= room { rem.len() } else { room & !1 };
            if take >= 4 || take == rem.len() {
                cur.extend_from_slice(&rem[..take]);
                dead.extend((0..take).map(|i| i < 2));
                if take == rem.len() {
                    break;
                }
                rem = &rem[take - 2..];
            }
            flush(&mut cur, &mut dead);
        }
    }
    flush(&mut cur, &mut dead);
    out
}

// ---- import ------------------------------------------------------------------------------------------------------------------

/// How many of each, in the order they came.
struct Tally<K>(Vec<(K, usize)>);
impl<K: PartialEq + Copy> Tally<K> {
    fn new() -> Tally<K> {
        Tally(Vec::new())
    }
    fn add(&mut self, k: K, n: usize) {
        match self.0.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 += n,
            None => self.0.push((k, n)),
        }
    }
    /// The one there is most of, the first of equals.
    fn most(&self) -> Option<K> {
        self.0.iter().fold(None, |m: Option<&(K, usize)>, x| m.filter(|m| m.1 >= x.1).or(Some(x))).map(|x| x.0)
    }
    fn total(&self) -> usize {
        self.0.iter().map(|x| x.1).sum()
    }
}

/// Nx, Ny, Nz, Nt and MaterialDensity of a strip entry: the mean face normal turned round (16384 = 1; on the disc it points
/// against the faces), the widest face from it (65536 to the turn) and the texels' density, ST area over world area.
fn strip_numbers(verts: &[Vertex], tris: &[[usize; 3]]) -> ([i16; 4], f32) {
    let (mut faces, mut area, mut st_area) = (Vec::with_capacity(tris.len()), 0.0, 0.0);
    for &[a, b, c] in tris {
        let (a, b, c) = (&verts[a], &verts[b], &verts[c]);
        let n = cross(sub(b.pos, a.pos), sub(c.pos, a.pos));
        let ln = norm(n);
        if ln > 0.0 {
            faces.push(div(n, ln));
            area += ln / 2.0;
        }
        let (u, v) = ([b.st[0] - a.st[0], b.st[1] - a.st[1]], [c.st[0] - a.st[0], c.st[1] - a.st[1]]);
        st_area += (u[0] * v[1] - u[1] * v[0]).abs() / 2.0;
    }
    if faces.is_empty() {
        return ([0, 0, 16384, 0], 0.0);
    }
    let sum = faces.iter().fold([0.0; 3], |s, n| add(s, *n));
    let ln = norm(sum);
    let avg = if ln > 0.0 { div(sum, ln) } else { [0.0, 0.0, 1.0] };
    let cone = faces.iter().map(|n| dot(*n, avg).clamp(-1.0, 1.0).acos()).fold(0.0, f64::max);
    let nt = (cone * 65536.0 / (2.0 * std::f64::consts::PI)).round_ties_even().min(32767.0) as i16;
    let [x, y, z] = avg.map(|c| (-c * 16384.0).round_ties_even() as i16);
    ([x, y, z, nt], if area > 0.0 { (st_area / area) as f32 } else { 0.0 })
}

/// The box of vertices as the game's floats, a centimetre wider.
fn wide_box<'a>(verts: impl Iterator<Item = &'a Vertex>) -> Option<([f32; 3], [f32; 3])> {
    let (lo, hi) = bounds(verts.map(|v| v.pos))?;
    Some((lo.map(|x| x as f32 - 0.01f32), hi.map(|x| x as f32 + 0.01f32)))
}

struct Drawn {
    texture: Option<usize>,
    offset: u32,
    flags: u16,
    group: u8,
}

fn entry(d: &Drawn, none: usize, st: &Strip, packet: &[u8]) -> StripEntry {
    let tris: Vec<[usize; 3]> = st.triangles().collect();
    let (n, density) = strip_numbers(&st.verts, &tris);
    let (lo, hi) = wide_box(st.verts.iter()).unwrap();
    let mut raw = [0u8; 64];
    raw[0] = d.texture.unwrap_or(none) as u8;
    put_u16(&mut raw, 4, ENTRY_SCALE);
    put_u16(&mut raw, 6, ENTRY_SCALE);
    put_u32(&mut raw, 8, d.offset);
    put_u16(&mut raw, 0x0C, (packet.len() / 16) as u16);
    put_u16(&mut raw, 0x0E, d.flags);
    (0..3).for_each(|k| put_f32(&mut raw, 0x10 + 4 * k, lo[k]));
    raw[0x1C..0x20].copy_from_slice(&[d.group, st.verts.len() as u8, tris.len() as u8, st.light_material as u8]);
    (0..3).for_each(|k| put_f32(&mut raw, 0x20 + 4 * k, hi[k]));
    put_u16(&mut raw, 0x2C, d.flags);
    (0..4).for_each(|k| put_u16(&mut raw, 0x30 + 2 * k, n[k] as u16));
    put_f32(&mut raw, 0x38, density);
    StripEntry(raw)
}

/// A value for a place: -0.0 is 0.0.
fn place_key(p: V3) -> [u64; 3] {
    p.map(|x| (x + 0.0).to_bits())
}
fn count_of(x: usize) -> u16 {
    x.min(32767) as u16
}

/// Replaces solid s by the OBJ's faces. `known`: every picture hash the file or the game has a use for.
pub fn rebuild_solid(
    s: &mut Solid, faces: &[Face], mesh: &ObjMesh, hashes: &Hashes, known: &FxHashSet<u32>, v3: bool, report: &mut Vec<Line>,
) -> Res<Rebuilt> {
    // what the old solid says: per texture, the flags / light material / normals it was drawn with
    let name = s.full_name();
    let old: Vec<Vertex> = s.strips.iter().flat_map(|st| st.verts.iter().copied()).collect();
    let old_pos: Vec<V3> = old.iter().map(|v| v.pos).collect();
    let texture_of = |s: &Solid, e: &StripEntry| usize::try_from(e.texture()).ok().and_then(|i| s.textures.get(i)).copied();
    type How = (u16, i32, bool);
    let (mut by_tex, mut overall): (Vec<(Option<u32>, Tally<How>)>, Tally<How>) = (Vec::new(), Tally::new());
    for (e, st) in s.entries.iter().zip(&s.strips) {
        let (h, k) = (texture_of(s, e), (e.flags(), st.light_material, st.verts[0].normal.is_some()));
        let at = by_tex.iter().position(|x| x.0 == h).unwrap_or_else(|| {
            by_tex.push((h, Tally::new()));
            by_tex.len() - 1
        });
        by_tex[at].1.add(k, st.verts.len());
        overall.add(k, st.verts.len());
    }
    let default = overall.most().unwrap_or((0x4080, -1, false));
    // the picture the part is mostly drawn with
    let mut drawn = Tally::new();
    by_tex.iter().filter_map(|(h, t)| Some(((*h)?, t.total()))).for_each(|(h, n)| drawn.add(h, n));
    let main = drawn.most();
    let mut strange: Vec<(String, usize)> = Vec::new();
    let resolve = |label: &str| -> Result<Option<u32>, u32> {
        let up = label.to_uppercase();
        let Some(main) = main else {
            return Ok(if up == "NONE" { None } else { Some(by_label(label, &up, hashes)) });
        };
        if up == "NONE" && by_tex.iter().any(|x| x.0.is_none()) {
            return Ok(None);
        }
        let h = by_label(label, &up, hashes);
        if h_label(label).is_some() || known.contains(&h) { Ok(Some(h)) } else { Err(main) }
    };

    // the faces by material, their corners by what a vertex is
    type Group = (Option<u32>, u16, i32, bool);
    let mut of_mat: FxHashMap<u32, (Group, bool)> = FxHashMap::default();
    let (mut groups, mut keys): (Vec<(Group, Vec<[u32; 3]>)>, Vec<(Corner, bool)>) = (Vec::new(), Vec::new());
    let (mut group_at, mut key_at): (FxHashMap<Group, usize>, FxHashMap<(Corner, bool), u32>) = Default::default();
    let mut unmapped = 0;
    for (mat, tri) in faces {
        let label = parse_material(&mesh.materials[*mat as usize]);
        let (mk, odd) = *of_mat.entry(*mat).or_insert_with(|| {
            let (label, flags, lm, normals) = label;
            let r = resolve(label);
            let h = r.unwrap_or_else(Some);
            let (f0, l0, n0) = by_tex.iter().find(|x| x.0 == h).and_then(|x| x.1.most()).unwrap_or(default);
            let mut lm = lm.unwrap_or(l0);
            if lm >= s.light_materials.len() as i32 {
                report.push(line!("  %s: light material %d past its table of %d, none used", s.name(), lm, s.light_materials.len()));
                lm = -1;
            }
            ((h, flags.unwrap_or(f0), lm, normals.unwrap_or(n0)), r.is_err())
        });
        if odd {
            match strange.iter_mut().find(|x| x.0 == label.0) {
                Some(x) => x.1 += 1,
                None => strange.push((label.0.into(), 1)),
            }
        }
        unmapped += tri.iter().any(|c| c.1.is_none()) as usize;
        let ids = tri.map(|c| {
            *key_at.entry((c, mk.3)).or_insert_with(|| {
                keys.push((c, mk.3));
                keys.len() as u32 - 1
            })
        });
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2] {
            let g = *group_at.entry(mk).or_insert_with(|| {
                groups.push((mk, Vec::new()));
                groups.len() - 1
            });
            groups[g].1.push(ids);
        }
    }
    for (label, n) in strange {
        report.push(if label.eq_ignore_ascii_case("NONE") {
            line!("%s: %d faces have no material; they take the part's main picture", &name, n)
        } else {
            line!("%s: the material %s is no picture of the game; its %d faces take the part's main picture", &name, label, n)
        }.bad());
    }
    if unmapped > 0 {
        report.push(line!("%s: %d faces have no picture coordinates (UV); the picture cannot lie on them right", &name, unmapped).bad());
    }

    // vertices
    let pos: Vec<V3> = keys.iter().map(|k| mesh.v[k.0.0]).collect();
    let near = nearest_index(&pos, &old_pos);
    let mut smooth: FxHashMap<[u64; 3], V3> = FxHashMap::default();
    if keys.iter().any(|(c, normals)| *normals && c.2.is_none()) {
        for t in groups.iter().flat_map(|g| &g.1) {
            let [a, b, c] = t.map(|i| pos[i as usize]);
            let n = cross(sub(b, a), sub(c, a));
            for p in [a, b, c] {
                let s = smooth.entry(place_key(p)).or_default();
                *s = add(*s, n);
            }
        }
    }
    let bones = skinned(s);
    let single = |x: f64| x as f32 as f64;
    let verts: Vec<Vertex> = keys
        .iter()
        .enumerate()
        .map(|(i, &((vi, ti, ni), normals))| {
            let was = old.get(near[i]);
            let alpha = was.map_or(0x8000, |v| v.rgba & 0x8000);
            let rgba = match mesh.colour[vi] {
                Some(c) => {
                    let [r, g, b] = c.map(|c| (c * 31.0).round_ties_even().clamp(0.0, 31.0) as u16);
                    r | g << 5 | b << 10 | alpha
                }
                None => was.map_or(0xFFFF, |v| v.rgba),
            };
            let [u, v] = ti.map_or([0.0, 0.0], |t| mesh.vt[t]);
            let normal = normals.then(|| {
                // the faces' own, area-weighted, where the file has none
                let n = ni.map_or_else(|| smooth.get(&place_key(mesh.v[vi])).copied().unwrap_or_default(), |n| mesh.vn[n]);
                let ln = norm(n);
                // the disc has 53 of no length; they stay
                let n = if ln == 0.0 { [0.0; 3] } else if ln > 1.0001 || ln < 0.9 { div(n, ln) } else { n };
                n.map(|c| (c * 127.0).round_ties_even().clamp(-127.0, 127.0) as i8)
            });
            let mut p = mesh.v[vi].map(single);
            if let Some(w) = was.filter(|_| bones) {
                p = std::array::from_fn(|k| with_low_byte(p[k], w.pos[k]));
            }
            Vertex { pos: p, st: [single(u), single(1.0 - v)], rgba, normal, normal_f: None }
        })
        .collect();

    // the order the game draws them in: the solid's own groups where they were, new opaque ones before the first see-through
    // one, new see-through ones (flag 0x8000: the glass) last. The game draws the glass blended without writing depth, so
    // whatever comes after it (the seats, the body) is drawn over it and the glass is gone
    let places: Vec<(Option<u32>, u16)> = s.entries.iter().map(|e| (texture_of(s, e), e.flags())).collect();
    let first_blend = places.iter().position(|p| p.1 & 0x8000 != 0).unwrap_or(places.len());
    let rank = |g: &Group| match places.iter().position(|p| *p == (g.0, g.1)) {
        Some(i) => 2 * i as i64,
        None if g.1 & 0x8000 != 0 => i64::MAX,
        None => 2 * first_blend as i64 - 1,
    };
    groups.sort_by_cached_key(|(g, _)| (rank(g), g.0.map_or("None".into(), |h| h.to_string()), g.1, g.2, g.3));

    let (mut textures, mut out_verts) = (s.textures.clone(), Vec::new());
    let (mut drawn, mut strips, mut packets) = (Vec::new(), Vec::new(), Vec::new());
    let (mut offset, mut flags_or, mut polys) = (0u32, 0u16, 0usize);
    for (group, ((h, flags, lm, _), tris)) in groups.iter().enumerate() {
        let texture = h.map(|h| {
            textures.iter().position(|t| *t == h).unwrap_or_else(|| {
                textures.push(h);
                report.push(line!("  %s: texture %08x added to its table", s.name(), h));
                textures.len() - 1
            })
        });
        for (ids, dead) in pack_strips(&stripify(tris), MAX_STRIP_VERTS) {
            let st = Strip {
                verts: ids.iter().map(|&i| verts[i as usize]).collect(),
                dead,
                light_material: *lm,
                raw_adc: [0; 4],
                v3_adc: v3,
                float_normals: v3,
            };
            let packet = encode_strip(&st, None)?;
            drawn.push(Drawn { texture, offset, flags: *flags, group: group.min(255) as u8 });
            offset += packet.len() as u32;
            flags_or |= flags;
            polys += st.triangles().count();
            out_verts.extend(ids);
            strips.push(st);
            packets.push(packet);
        }
    }
    if strips.len() > 32767 {
        bail!("%s: %d strips, more than a solid holds", s.name(), strips.len());
    }
    if out_verts.len() > 32767 {
        bail!("%s: %d vertices, more than a solid's count holds", s.name(), out_verts.len());
    }
    if textures.len() > 127 {
        bail!("%s: %d pictures, more than a solid holds", s.name(), textures.len());
    }
    s.entries = drawn.iter().zip(&strips).zip(&packets).map(|((d, st), p)| entry(d, textures.len(), st, p)).collect();
    (s.strips, s.packets, s.textures, s.raw_tex_table) = (strips, packets, textures, None);

    // the header
    let h = &mut s.header;
    let n = [flags_or, s.strips.len() as u16, count_of(polys), out_verts.len() as u16, count_of(keys.len()), 0, 0];
    n.iter().enumerate().for_each(|(i, v)| put_u16(h, 0x32 + 2 * i, *v));
    if let Some((lo, hi)) = wide_box(s.strips.iter().flat_map(|st| &st.verts)) {
        for (at, v) in [(0x40, lo), (0x50, hi)] {
            [v[0], v[1], v[2], 0.0].iter().enumerate().for_each(|(i, x)| put_f32(h, at + 4 * i, *x));
        }
    }
    Ok(Rebuilt {
        name: s.name(),
        said: line!("%s: %d triangles in %d strips, %d strip vertices (was %d)", name, polys, s.strips.len(), out_verts.len(), old.len()),
        old: old_pos,
        new: out_verts.iter().map(|&i| verts[i as usize].pos).collect(),
    })
}
/// A solid's vertices before and after, in the order the damage walk goes.
pub struct Rebuilt {
    name: String,
    said: Line,
    old: Vec<V3>,
    new: Vec<V3>,
}

/// H and eight digits: a picture whose name nobody knows.
fn h_label(label: &str) -> Option<u32> {
    label.strip_prefix('H').filter(|x| x.len() == 8).and_then(|x| u32::from_str_radix(x, 16).ok())
}
/// The object of the near body once more under the name of a far one, with about as many triangles as that one has now; what
/// the OBJ had of that name goes. The far one's own pictures are drawn as it draws them, the others as the near one does.
pub fn far_copy(mesh: &mut ObjMesh, near: &str, far: &Solid, hashes: &Hashes) -> bool {
    let is = |o: &str, name: &str| unnumbered(&o.to_uppercase()) == name.to_uppercase();
    let mut faces: Vec<Face> = mesh.objects.iter().filter(|o| is(&o.0, near)).flat_map(|o| o.1.iter().copied()).collect();
    if faces.is_empty() {
        return false;
    }
    let mut to: FxHashMap<u32, u32> = FxHashMap::default();
    for f in &mut faces {
        f.0 = *to.entry(f.0).or_insert_with(|| {
            let (label, flags, _, normals) = parse_material(&mesh.materials[f.0 as usize]);
            let own = far.textures.contains(&by_label(label, &label.to_uppercase(), hashes));
            let name = match flags.filter(|_| !own) {
                Some(x) => format!("{label}__f{x:04X}__n{}", normals.unwrap_or(true) as u8),
                None => label.to_string(),
            };
            mesh.materials.iter().position(|m| *m == name).unwrap_or_else(|| {
                mesh.materials.push(name);
                mesh.materials.len() - 1
            }) as u32
        });
    }
    let want = far.counts()[3].max(1) as usize;
    let faces = crate::simple::fewer(&mesh.v, &mesh.vt, &faces, want);
    mesh.objects.retain(|o| !is(&o.0, &far.full_name()));
    mesh.objects.push((far.full_name(), faces));
    true
}

fn by_label(label: &str, up: &str, hashes: &Hashes) -> u32 {
    h_label(label).or_else(|| hashes.get(up).copied()).unwrap_or_else(|| bhash(label))
}

/// A person's body: the low byte of each coordinate's float is not the place but its bones (x and y the two it hangs on, z
/// the share of the second; DoBlendingOnStrip).
pub fn skinned(s: &Solid) -> bool {
    s.order.contains(&BONES)
}
fn with_low_byte(x: f64, old: f64) -> f64 {
    f32::from_bits((x as f32).to_bits() & !0xFF | (old as f32).to_bits() & 0xFF) as f64
}
pub fn solid_points(s: &Solid) -> impl Iterator<Item = V3> + '_ {
    s.strips.iter().flat_map(|st| st.verts.iter().map(|v| v.pos))
}

/// The OBJ's points brought to the game's metres when all of it is another unit's size against the parts it replaces; a size
/// or a side that is only unlike them is said.
fn to_metres(mesh: &mut ObjMesh, parts: &[(&Solid, &Vec<Face>)], report: &mut Vec<Line>) {
    let mut sizes: Vec<(V3, V3, String)> = Vec::new();
    for (s, faces) in parts {
        let corners = faces.iter().flat_map(|f| f.1.iter().map(|c| mesh.v[c.0]));
        if let (Some(a), Some(b)) = (bounds(solid_points(s)), bounds(corners)) {
            let (a, b) = (sub(a.1, a.0), sub(b.1, b.0));
            if norm(a) > 0.0 && norm(b) > 0.0 {
                sizes.push((a, b, s.full_name()));
            }
        }
    }
    let mut ratios: Vec<f64> = sizes.iter().map(|(a, b, _)| norm(*b) / norm(*a)).collect();
    ratios.sort_by(f64::total_cmp);
    let n = ratios.len();
    if n == 0 {
        return;
    }
    let ratio = if n % 2 == 1 { ratios[n / 2] } else { (ratios[n / 2 - 1] + ratios[n / 2]) / 2.0 };
    if let Some((unit, name)) = UNITS.iter().find(|(u, _)| (ratio / u).ln().abs() < 1.3f64.ln()) {
        mesh.v.iter_mut().for_each(|p| *p = div(*p, *unit));
        sizes.iter_mut().for_each(|s| s.1 = div(s.1, *unit));
        report.push(line!("the model is in %s: brought back to the game's metres", Line::from(*name)).bad());
    } else if !(ratio > 0.2 && ratio < 5.0) {
        report.push(line!("the model is %.3g times the size of what it replaces", ratio).bad());
    }
    let (a, b, name) = sizes.iter().fold(&sizes[0], |m, s| if norm(s.0) > norm(m.0) { s } else { m });
    let (a, b) = (a.map(|x| x.max(0.01)), b.map(|x| x.max(0.01)));
    let off = |x: V3| (0..3).map(|k| (x[k] / a[k]).ln().abs()).fold(0.0, f64::max);
    if off(b) > 0.4 && off([b[0], b[2], b[1]]) < 0.2 {
        report.push(line!("%s lies on its side: export it with Z up and Y forward, as the tool's own OBJ is", name).bad());
    }
}

/// Rebuilds the solids the OBJ names (`only`: just these) and answers the report; geo is changed in place.
pub fn import_obj(geo: &mut dyn Parts, mut mesh: ObjMesh, hashes: &Hashes, only: Option<&HashSet<String>>) -> Res<Vec<Line>> {
    let mut report = Vec::new();
    // solid -> its faces, of every object that goes into it
    let mut parts: Vec<(usize, Vec<Face>)> = Vec::new();
    {
        let solids = geo.solids();
        let mut by_name: FxHashMap<String, usize> = FxHashMap::default();
        by_name.extend(solids.iter().enumerate().map(|(i, s)| (s.full_name().to_uppercase(), i)));
        for (i, s) in solids.iter().enumerate() {
            by_name.entry(s.name().to_uppercase()).or_insert(i);
        }
        for (oname, faces) in std::mem::take(&mut mesh.objects) {
            let up = oname.to_uppercase();
            // Blender's MCLAREN_A.001
            let hit = by_name.get(&up).or_else(|| by_name.get(unnumbered(&up))).copied();
            let Some(i) = hit else {
                let up = unnumbered(&up);
                if (up.starts_with("WHEEL_") || up.starts_with("BRAKE_")) && up.contains("__") {
                    report.push(line!("object %s: a placed copy from the whole car (edit the part itself), skipped", oname));
                } else if !faces.is_empty() {
                    report.push(line!("%s: the game has no part of that name here, left out", oname).bad());
                }
                continue;
            };
            let s = solids[i];
            if only.is_some_and(|o| !o.contains(&s.name()) && !o.contains(&s.full_name())) {
                continue;
            }
            if faces.is_empty() {
                report.push(line!("object %s: no faces, skipped", oname));
            } else if let Some(p) = parts.iter_mut().find(|p| p.0 == i) {
                p.1.extend(faces);
                report.push(line!("%s went into %s with the object before it", oname, s.full_name()));
            } else {
                parts.push((i, faces));
            }
        }
        let list: Vec<(&Solid, &Vec<Face>)> = parts.iter().map(|(i, f)| (solids[*i], f)).collect();
        to_metres(&mut mesh, &list, &mut report);
    }
    let mut known: FxHashSet<u32> = hashes.values().copied().collect();
    known.extend(geo.solids().iter().flat_map(|s| &s.textures));
    // the prototype's packets keep the ADC seeds in three words: new strips as the solid's (or the car's) own are
    let any_v3 = geo.solids().iter().find_map(|s| s.strips.first()).is_some_and(|s| s.v3_adc);
    for (i, faces) in &parts {
        let mut solids = geo.solids_mut();
        let s = &mut *solids[*i];
        let v3 = s.strips.first().map_or(any_v3, |s| s.v3_adc);
        let done = rebuild_solid(s, faces, &mesh, hashes, &known, v3, &mut report)?;
        known.extend(&s.textures);
        // body damage: each new vertex takes the key of the nearest old one, in the order the damage walk goes
        for d in geo.damage_mut().into_iter().filter(|d| d.name() == done.name) {
            if d.num_vertices as usize != done.old.len() || d.keys.len() != done.old.len() {
                report.push(line!("  %s: its damage info does not match its old vertices, left as it was (dents off)", &done.name));
                break;
            }
            d.keys = nearest_index(&done.new, &done.old).into_iter().map(|j| d.keys[j] & !7).collect();
            d.num_vertices = done.new.len() as i32;
            report.push(line!("  %s: damage keys moved over to %d vertices", &done.name, done.new.len()));
        }
        report.push(done.said);
    }
    if parts.is_empty() {
        report.push(line!("nothing imported"));
    }
    Ok(report)
}

/// The set of what a geometry's triangles are, for telling that two draw the same: vertices with their material, winding
/// kept (turned round to start at the least).
pub fn triangle_set(s: &Solid) -> Vec<impl Ord + Hash + use<>> {
    let mut out = Vec::new();
    for (e, st) in s.entries.iter().zip(&s.strips) {
        let h = usize::try_from(e.texture()).ok().and_then(|i| s.textures.get(i)).copied();
        for t in st.triangles() {
            let mut k = t.map(|i| st.verts[i].key());
            if k[0] == k[1] || k[1] == k[2] || k[0] == k[2] {
                continue; // a degenerate triangle draws nothing, and the import drops it
            }
            let least = (0..3).min_by_key(|&i| k[i]).unwrap();
            k.rotate_left(least);
            out.push(((h, e.flags(), st.light_material), k));
        }
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_printf_writes_them() {
        for (x, d, want) in [(0.5, 9, "0.5"), (1.0, 9, "1"), (-1.25, 9, "-1.25"), (0.0322580645, 9, "0.0322580645"), (0.000123456789012, 9, "0.000123456789"),
                             (0.0000123456789, 9, "1.23456789e-05"), (123456789.0, 9, "123456789"), (1234567890.0, 9, "1.23456789e+09"), (-0.0, 9, "-0"),
                             (0.1, 17, "0.10000000000000001"), (100.0, 9, "100"), (0.001, 9, "0.001"), (0.99999999999, 9, "1"), (-0.0625, 9, "-0.0625")] {
            let mut s = String::from("x");
            put_g(&mut s, x, d);
            assert_eq!(&s[1..], want);
        }
    }

    #[test]
    fn a_long_strip_is_cut_and_every_triangle_kept() {
        let strip: Vec<u32> = (0..71).collect();
        let packed = pack_strips(&[vec![100, 101, 102], strip], 30);
        assert!(packed.iter().all(|(v, d)| v.len() <= 30 && v.len() == d.len() && d[0] && d[1]));
        let tris: usize = packed.iter().map(|p| p.1.iter().filter(|d| !**d).count()).sum();
        assert_eq!(tris, 1 + 69);
    }

    #[test]
    fn a_polygon_with_a_notch_is_cut_into_its_own_triangles() {
        let p = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 4.0, 0.0], [2.0, 1.0, 0.0], [0.0, 4.0, 0.0]];
        let area: f64 = cut(&p).iter().map(|t| cross(sub(p[t[1]], p[t[0]]), sub(p[t[2]], p[t[0]]))[2] / 2.0).sum();
        let each = cut(&p).iter().all(|t| cross(sub(p[t[1]], p[t[0]]), sub(p[t[2]], p[t[0]]))[2] > 0.0);
        assert!((area - 10.0).abs() < 1e-9 && each);
    }
}
