//! What a 3D view draws: the strips of cars, tracks and plain meshes as triangles, one part for each picture.

use crate::assets::Pictures;
use crate::car;
use crate::geometry::Solid;
use crate::obj::texture_label;
use crate::pic::Pic;
use crate::track::{Ground, Placed, Route, Side, Track};
use crate::vec3::*;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

/// A corner as the card takes it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vert {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// In the scene's space, as long as the file has it (0: none).
    pub normal: [f32; 3],
    /// The tool's own light on it.
    pub colour: [u8; 4],
    /// As the GS has it: 128 is 1.
    pub raw: [u8; 4],
    /// 2 the game's lighter, 4 its sphere map (the strip's flags 0x80 and 0x100); then the material's index.
    pub kind: [u8; 4],
}

/// The alpha test of a part that is not blended. The game (AttachSolidPolys) has none for a picture that is see-through or has a
/// gloss map in its alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// What is not quite clear stays.
    Faint,
    /// The game's: what is over 48 of 128 stays.
    Test,
    Whole,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    pub pic: Option<Arc<Pic>>,
    /// Its corners in the scene's list.
    pub at: Range<u32>,
    /// Lines, two corners each, and not triangles.
    pub lines: bool,
    pub blend: bool,
    /// Blended: added to what is behind.
    pub add: bool,
    pub cut: Cut,
    /// The low bits of an instance's ExcludeFlags (a track): one direction leaves it out.
    pub excluded: u16,
    pub sky: bool,
    /// Its picture's alpha is a gloss map.
    pub gloss: bool,
    /// How the game itself blends it, by the texture's flag (a car).
    pub semi: Option<bool>,
    /// Of its lines, in pixels.
    pub width: f32,
    /// A part of an Underground car, as its own game draws it.
    pub donor: Option<Arc<Garage>>,
}
/// How Underground's garage draws a part (u1look).
#[derive(Clone, Debug, PartialEq)]
pub struct Garage {
    /// Its light material's floats.
    pub light: Option<[f32; 28]>,
    /// Its strip's: u1look::REFLECTS, SHOWS.
    pub flags: u32,
    /// The picture the game draws there, where the tool's own look has a stand-in.
    pub pic: Option<Arc<Pic>>,
}
impl Part {
    fn new(name: impl Into<String>) -> Part {
        Part {
            name: name.into(), pic: None, at: 0..0, lines: false, blend: false, add: false, cut: Cut::Faint, excluded: 0, sky: false,
            gloss: false, semi: None, width: 1.0, donor: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub verts: Vec<Vert>,
    pub corners: Vec<u32>,
    pub parts: Vec<Part>,
    /// The light materials' name hashes, by a corner's index.
    pub materials: Vec<Option<u32>>,
    /// Whose paint CARSKIN takes: the car and its skin.
    pub paint: Option<(String, i32)>,
    /// Its box.
    pub bounds: Option<(V3, V3)>,
}
impl Scene {
    pub fn triangles(&self) -> usize {
        self.parts.iter().filter(|p| !p.lines).map(|p| p.at.len() / 3).sum()
    }
    fn add(&mut self, mut part: Part, verts: Vec<Vert>, corners: Vec<u32>) {
        if corners.is_empty() {
            return;
        }
        let (base, from) = (self.verts.len() as u32, self.corners.len() as u32);
        self.verts.extend(verts);
        self.corners.extend(corners.iter().map(|c| c + base));
        part.at = from..self.corners.len() as u32;
        self.parts.push(part);
    }
    fn measured(mut self) -> Scene {
        self.bounds = bounds(self.verts.iter().map(|v| wide(v.pos)));
        self
    }
}

// ---- the tool's own light ------------------------------------------------------------------------------------------------

static LIGHTS: LazyLock<[V3; 2]> = LazyLock::new(|| [[0.45, 0.35, 0.82], [-0.5, -0.6, 0.3]].map(|v| div(v, norm(v))));

/// The way to the sun.
pub fn sun() -> V3 {
    LIGHTS[0]
}
/// The sun and a fill light on a surface that faces `n`.
fn light(n: V3) -> f64 {
    let l = norm(n);
    if l <= 0.0 {
        return 0.8;
    }
    let n = div(n, l);
    0.38 + 0.62 * dot(n, LIGHTS[0]).max(0.0) + 0.18 * dot(n, LIGHTS[1]).max(0.0)
}
fn byte(x: f64) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}
/// A vertex's own colour in 1/128: 0..248.
fn gs(rgba: u16) -> [u8; 3] {
    [0, 5, 10].map(|s| ((rgba >> s & 31) * 8) as u8)
}
fn narrow(v: V3) -> [f32; 3] {
    v.map(|x| x as f32)
}

// ---- a car -----------------------------------------------------------------------------------------------------------------

/// A car's parts put together, painted with a skin.
pub fn of_car(placed: &[car::Placed], pics: &Pictures, name: &str, skin: i32) -> Scene {
    let mut scene = Scene { paint: Some((name.into(), skin)), ..Scene::default() };
    let mut groups: Vec<(Part, Vec<Vert>, Vec<u32>)> = Vec::new();
    let mut index: FxHashMap<String, usize> = FxHashMap::default();
    for p in placed {
        for (e, st) in p.solid.entries.iter().zip(&p.solid.strips) {
            let hash = usize::try_from(e.texture()).ok().and_then(|i| p.solid.textures.get(i)).copied();
            let label = car::skin_label(&texture_label(hash, &pics.names), name, skin, p.small_skin);
            let g = *index.entry(label.clone()).or_insert_with(|| {
                let t = pics.slot(&label, name);
                let pic = t.and_then(|t| pics.shared(t.hash));
                let blend = pic.as_ref().is_some_and(|p| p.min_alpha() < 250);
                let (gloss, semi) = (t.is_some_and(|t| t.gloss), t.map_or(blend, |t| t.semi));
                let cut = if semi || gloss { Cut::Whole } else { Cut::Test };
                let part = Part { pic, blend, gloss, semi: Some(semi), cut, ..Part::new(label) };
                groups.push((part, Vec::new(), Vec::new()));
                groups.len() - 1
            });
            let lit = st.verts.first().is_some_and(|v| v.normal.is_some());
            let material = usize::try_from(e.0[0x1F] as i8).ok().and_then(|i| p.solid.light_materials.get(i)).copied();
            let m = scene.materials.iter().position(|x| *x == material).unwrap_or_else(|| {
                scene.materials.push(material);
                scene.materials.len() - 1
            });
            let kind = [if lit { (e.flags() >> 6 & 7) as u8 } else { 0 }, m as u8, 0, 0];
            let (_, verts, corners) = &mut groups[g];
            let base = verts.len() as u32;
            verts.extend(st.verts.iter().map(|v| {
                let own = gs(v.rgba);
                let (mut c, mut n) = (own.map(|x| x as f64 / 128.0), [0.0; 3]);
                if let Some(vn) = v.normal {
                    n = p.matrix.turn(vn.map(f64::from));
                    let shade = 0.45 + 0.55 * ((c[0] + c[1] + c[2]) / 3.0).min(1.0);
                    c = [light(n) * shade; 3];
                }
                Vert {
                    pos: narrow(p.matrix.point(v.pos)),
                    uv: v.st.map(|x| x as f32),
                    normal: narrow(div(n, 127.0)),
                    colour: [byte(c[0]), byte(c[1]), byte(c[2]), 255],
                    raw: [own[0], own[1], own[2], if v.rgba & 0x8000 != 0 { 128 } else { 0 }],
                    kind,
                }
            }));
            for [a, b, c] in st.triangles() {
                let t = if p.mirrored { [a, c, b] } else { [a, b, c] };
                corners.extend(t.map(|i| base + i as u32));
            }
        }
    }
    groups.into_iter().for_each(|(p, v, c)| scene.add(p, v, c));
    scene.measured()
}

/// Where the tyres stand: the ground of a car's view.
pub fn ground_of(ct: &car::CarType) -> f64 {
    ct.wheels().iter().map(|w| w[2] - w[3]).fold(f64::INFINITY, f64::min)
}

// ---- a track ----------------------------------------------------------------------------------------------------------------

/// Drawn blended (shadows, road paint, glass) and not whole with its cut-outs left out (leaves, fences)? The game's solid
/// pictures are not all 128 of 128: the asphalt is 112..127. So: a good part of it is neither clear nor nearly solid.
fn see_through(p: &Pic) -> bool {
    let some = p.pixels().filter(|c| (25..200).contains(&c[3])).count();
    some as f64 > 0.04 * (p.w * p.h) as f64
}

/// A solid's strips that share a picture, in its own space.
struct Piece {
    hash: Option<u32>,
    verts: Vec<Vert>,
    /// Lit: its strips have normals.
    lit: Vec<bool>,
    corners: Vec<u32>,
}
fn pieces(s: &Solid) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for (e, st) in s.entries.iter().zip(&s.strips) {
        if st.triangles().next().is_none() {
            continue;
        }
        let hash = usize::try_from(e.texture()).ok().and_then(|i| s.textures.get(i)).copied();
        let i = out.iter().position(|p| p.hash == hash).unwrap_or_else(|| {
            out.push(Piece { hash, verts: Vec::new(), lit: Vec::new(), corners: Vec::new() });
            out.len() - 1
        });
        let (p, lit) = (&mut out[i], st.verts[0].normal.is_some());
        let base = p.verts.len() as u32;
        for v in &st.verts {
            let own = gs(v.rgba);
            let normal = v.normal.filter(|_| lit).unwrap_or_default().map(f32::from);
            let c = own.map(|x| byte(x as f64 / 128.0));
            p.verts.push(Vert {
                pos: narrow(v.pos), uv: v.st.map(|x| x as f32), normal, colour: [c[0], c[1], c[2], 255], raw: [own[0], own[1], own[2], 128],
                kind: [0; 4],
            });
            p.lit.push(normal != [0.0; 3]);
        }
        p.corners.extend(st.triangles().flatten().map(|c| base + c as u32));
    }
    out
}

/// A track put together: every instance at its place. The parts one direction leaves out and the sky are apart.
///
/// As the game draws them: the picture's AlphaBits (GS ALPHA's low byte) say 10 none, 68 over what is behind, 72 added to it
/// (the sun, glows); one with a gloss map in its alpha (roads) is drawn whole, the others where their alpha is over 48 of 128.
pub fn of_track(t: &Track, pics: &Pictures) -> Scene {
    of_placed(&t.placed(), pics)
}
/// Models of a file, each where it is in its own space.
pub fn of_solids<'a>(list: &[&'a Solid], pics: &Pictures) -> Scene {
    let one = |s: &&'a Solid| Placed { label: String::new(), solid: s, matrix: Matrix::ONE, section: 0, flags: 0, levels: [0; 3] };
    of_placed(&list.iter().map(one).collect::<Vec<_>>(), pics)
}
fn of_placed(placed: &[Placed], pics: &Pictures) -> Scene {
    let mut solids: FxHashMap<*const Solid, (usize, bool)> = FxHashMap::default();
    let mut list: Vec<&Solid> = Vec::new();
    for p in placed {
        solids.entry(p.solid as *const Solid).or_insert_with(|| {
            list.push(p.solid);
            (list.len() - 1, p.solid.full_name().to_uppercase().contains("SKY"))
        });
    }
    let cut: Vec<Vec<Piece>> = list.par_iter().map(|s| pieces(s)).collect();
    // what each part is made of, in the order the game's list gives them
    let mut groups: Vec<(u16, bool, Option<u32>, Vec<(usize, &Piece)>)> = Vec::new();
    for only in [0, 0x04, 0x08, 0x0C] {
        for sky in [false, true] {
            let mut index: FxHashMap<Option<u32>, usize> = FxHashMap::default();
            for (i, p) in placed.iter().enumerate() {
                let (s, is_sky) = solids[&(p.solid as *const Solid)];
                if p.flags & 0x0C != only || is_sky != sky {
                    continue;
                }
                for piece in &cut[s] {
                    let g = *index.entry(piece.hash).or_insert_with(|| {
                        groups.push((only, sky, piece.hash, Vec::new()));
                        groups.len() - 1
                    });
                    groups[g].3.push((i, piece));
                }
            }
        }
    }
    let hashes: Vec<u32> = {
        let mut h: Vec<u32> = groups.iter().filter_map(|g| g.2).collect();
        h.sort_unstable();
        h.dedup();
        h
    };
    hashes.par_iter().for_each(|h| {
        pics.shared(*h);
    });
    let made: Vec<_> = groups
        .par_iter()
        .map(|(only, sky, hash, of)| {
            let (mut verts, mut corners) = (Vec::with_capacity(of.iter().map(|x| x.1.verts.len()).sum()), Vec::new());
            for (i, piece) in of {
                let (m, base) = (&placed[*i].matrix, verts.len() as u32);
                verts.extend(piece.verts.iter().zip(&piece.lit).map(|(v, lit)| {
                    let mut v = Vert { pos: narrow(m.point(wide(v.pos))), ..*v };
                    if *lit {
                        let n = m.turn(wide(v.normal));
                        let l = light(n);
                        v.normal = narrow(div(n, 127.0));
                        v.colour[..3].fill(byte(l));
                        v.raw[..3].fill((l * 128.0).round() as u8);
                    }
                    v
                }));
                corners.extend(piece.corners.iter().map(|c| base + c));
            }
            let pic = hash.and_then(|h| pics.shared(h));
            let record = hash.and_then(|h| pics.get(h));
            let bits = record.map(|(t, b)| b[t.rec_at + t.alpha_bits_at]);
            let blend = match bits {
                None => pic.as_ref().is_some_and(|p| see_through(p)),
                Some(b) => b >> 6 & 3 == 1 && b & 3 != b >> 2 & 3, // D is Cd, A is not B
            };
            let part = Part {
                pic, blend,
                add: blend && bits.is_some_and(|b| b >> 2 & 3 == 2), // (Cs - 0) As + Cd
                cut: if blend || record.is_some_and(|(t, _)| t.gloss) { Cut::Whole } else { Cut::Test },
                excluded: *only,
                sky: *sky,
                ..Part::new(hash.map_or("NONE".into(), |h| pics.names.get(&h).cloned().unwrap_or_else(|| format!("H{h:08X}"))))
            };
            (part, verts, corners)
        })
        .collect();
    let mut scene = Scene::default();
    made.into_iter().for_each(|(p, v, c)| scene.add(p, v, c));
    scene.measured()
}

/// Where to look at a track from above: the middle of what stands on it (not its sky), and how far.
pub fn over_track(t: &Track) -> (V3, f64) {
    let placed = t.placed();
    let (lo, hi) = bounds(placed.iter().filter(|p| !p.solid.full_name().to_uppercase().contains("SKY")).map(|p| p.matrix.at))
        .unwrap_or_default();
    (div(add(lo, hi), 2.0), norm(sub(hi, lo)) * 0.6)
}

// ---- plain meshes -----------------------------------------------------------------------------------------------------------

/// How a plain mesh's material is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum How {
    /// Blended when its picture has anything see-through.
    #[default]
    ByPicture,
    Blend,
    /// Whole, without what is under half in its picture's alpha.
    Cut,
}
#[derive(Clone, Default)]
pub struct Material {
    pub name: String,
    pub pic: Option<Arc<Pic>>,
    pub corners: Vec<u32>,
    pub how: How,
    /// What its picture is multiplied by.
    pub tint: Option<V3>,
    pub donor: Option<Arc<Garage>>,
}
/// A mesh of any kind: normals, UV and colours may be missing (a colour of 0.5 leaves the picture as it is).
#[derive(Clone, Default)]
pub struct Mesh {
    pub pos: Vec<V3>,
    pub normal: Vec<V3>,
    pub uv: Vec<[f64; 2]>,
    pub colour: Vec<[f64; 3]>,
    pub materials: Vec<Material>,
}
pub fn of_meshes(meshes: &[Mesh]) -> Scene {
    let mut groups: Vec<(Part, Vec<Vert>, Vec<u32>)> = Vec::new();
    for m in meshes {
        let vert = |i: usize, tint: V3| {
            let n = m.normal.get(i).copied();
            let shade = n.map_or(1.0, |n| if norm(n) > 0.0 { light(n) } else { 0.38 });
            let own = m.colour.get(i).map_or([1.0; 3], |c| c.map(|x| (x * 2.0).clamp(0.0, 1.0)));
            let c: V3 = std::array::from_fn(|k| (own[k] * tint[k] * shade).clamp(0.0, 1.0));
            Vert {
                pos: narrow(m.pos[i]), uv: m.uv.get(i).map_or([0.0; 2], |t| t.map(|x| x as f32)), normal: narrow(n.unwrap_or_default()),
                colour: [byte(c[0]), byte(c[1]), byte(c[2]), 255], raw: [byte(c[0]) / 2, byte(c[1]) / 2, byte(c[2]) / 2, 128], kind: [0; 4],
            }
        };
        for mat in &m.materials {
            let i = groups.iter().position(|g| g.0.name == mat.name).unwrap_or_else(|| {
                let blend = match mat.how {
                    How::Blend => true,
                    How::Cut => false,
                    How::ByPicture => mat.pic.as_ref().is_some_and(|p| p.min_alpha() < 250),
                };
                let cut = if mat.how == How::Cut { Cut::Test } else { Cut::Faint };
                groups.push((Part { pic: mat.pic.clone(), blend, cut, donor: mat.donor.clone(), ..Part::new(&mat.name) }, Vec::new(), Vec::new()));
                groups.len() - 1
            });
            let (_, into, corners) = &mut groups[i];
            let mut moved: FxHashMap<u32, u32> = FxHashMap::default();
            let tint = mat.tint.map_or([1.0; 3], |t| t.map(|x| x.clamp(0.0, 1.0)));
            for c in &mat.corners[..mat.corners.len() / 3 * 3] {
                corners.push(*moved.entry(*c).or_insert_with(|| {
                    into.push(vert(*c as usize, tint));
                    into.len() as u32 - 1
                }));
            }
        }
    }
    let mut scene = Scene::default();
    groups.into_iter().for_each(|(p, v, c)| scene.add(p, v, c));
    scene.measured()
}

// ---- a track's collision and lanes ---------------------------------------------------------------------------------------------

/// A terrain's colour in the views.
pub fn terrain_colour(terrain: i8) -> [f64; 3] {
    let known = TERRAIN_COLOURS.iter().find(|c| c.0 == terrain);
    known.unwrap_or(&TERRAIN_COLOURS[0]).1
}
pub const TERRAIN_COLOURS: [(i8, [f64; 3]); 33] = [
    (0, [0.62, 0.36, 0.72]), (1, [0.56, 0.6, 0.68]), (2, [0.58, 0.42, 0.26]), (3, [0.68, 0.54, 0.36]),
    (4, [0.38, 0.62, 0.86]), (5, [0.16, 0.36, 0.78]), (6, [0.36, 0.62, 0.3]), (7, [0.86, 0.78, 0.5]),
    (8, [0.93, 0.95, 1.0]), (9, [0.78, 0.64, 0.4]), (10, [0.88, 0.8, 0.56]), (11, [0.84, 0.88, 0.94]),
    (12, [0.74, 0.74, 0.76]), (13, [0.86, 0.88, 0.92]), (14, [0.52, 0.47, 0.44]), (15, [0.86, 0.56, 0.26]),
    (16, [0.5, 0.7, 0.3]), (17, [0.92, 0.36, 0.3]), (18, [0.62, 0.46, 0.3]), (19, [0.64, 0.58, 0.52]),
    (20, [0.46, 0.36, 0.26]), (21, [0.5, 0.52, 0.6]), (22, [0.56, 0.7, 0.4]), (23, [0.8, 0.5, 0.2]),
    (24, [0.84, 0.62, 0.34]), (25, [0.46, 0.34, 0.22]), (26, [0.6, 0.46, 0.3]), (27, [0.6, 0.58, 0.6]),
    (28, [0.3, 0.56, 0.24]), (29, [0.96, 0.8, 0.2]), (30, [0.46, 0.52, 0.58]), (31, [0.34, 0.34, 0.38]),
    (32, [1.0, 0.2, 1.0]),
];

/// The kinds of lanes: name, what the legend says, colour, how solid, how wide.
pub const LANES: [(&str, &str, [f64; 3], f64, f32); 4] = [
    ("route", "Racing routes", [1.0, 0.69, 0.13], 1.0, 2.5),
    ("edges", "Road edges", [0.96, 0.96, 0.96], 0.85, 1.5),
    ("lines", "AI lines", [0.25, 0.85, 1.0], 0.6, 1.0),
    ("traffic", "Traffic lanes", [0.4, 0.92, 0.45], 0.9, 2.0),
];

fn flat(pos: V3, c: [f64; 3], alpha: f64) -> Vert {
    let gs = |x: f64| (x * 128.0).round() as u8;
    Vert {
        pos: narrow(pos), colour: [byte(c[0]), byte(c[1]), byte(c[2]), byte(alpha)], raw: [gs(c[0]), gs(c[1]), gs(c[2]), gs(alpha)],
        ..Vert::default()
    }
}
impl Scene {
    /// Lines of one colour, by their ends.
    pub fn of_lines(lines: impl IntoIterator<Item = [V3; 2]>, rgb: [f64; 3], alpha: f64, width: f32) -> Scene {
        let mut s = plain("lines", true, lines.into_iter().flatten().map(|v| flat(v, rgb, alpha)).collect());
        s.parts.iter_mut().for_each(|p| (p.width, p.blend) = (width, alpha < 1.0));
        s
    }
    /// Triangles of one colour.
    pub fn of_triangles(tris: impl IntoIterator<Item = [V3; 3]>, rgb: [f64; 3], alpha: f64) -> Scene {
        plain("triangles", false, tris.into_iter().flatten().map(|v| flat(v, rgb, alpha)).collect())
    }
}
fn plain(name: &str, lines: bool, verts: Vec<Vert>) -> Scene {
    let mut s = Scene::default();
    let corners = (0..verts.len() as u32).collect();
    s.add(Part { lines, blend: true, ..Part::new(name) }, verts, corners);
    s.measured()
}

/// The surface cars drive on and hit, in its terrains' colours lit by the sun.
pub struct Collision {
    pub ground: Scene,
    /// See-through: they stand tens of metres high.
    pub walls: Scene,
    /// All of it see-through, to lie over the track.
    pub glass: Scene,
    pub edges: Scene,
}
pub fn of_collision(g: &Ground) -> Collision {
    let (mut ground, mut walls, mut glass, mut edges) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for p in &g.polygons {
        let (c, side) = (p.corners(), p.side());
        for k in 2..c.len() {
            let tri = [c[0], c[k - 1], c[k]];
            let n = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
            let mut l = 0.5 + 0.5 * dot(div(n, norm(n).max(1e-9)), sun()).abs();
            if side == Side::Under {
                l *= 0.6;
            }
            let rgb = terrain_colour(p.terrain).map(|x| x * l);
            if side == Side::Wall { &mut walls } else { &mut ground }.extend(tri.map(|v| flat(v, rgb, if side == Side::Wall { 0.42 } else { 1.0 })));
            glass.extend(tri.map(|v| flat(v, rgb, 0.5)));
        }
        for k in 0..c.len() {
            edges.extend([c[k], c[(k + 1) % c.len()]].map(|v| flat(v, [0.0; 3], 0.35)));
        }
    }
    Collision {
        ground: plain("ground", false, ground), walls: plain("walls", false, walls), glass: plain("glass", false, glass),
        edges: plain("edges", true, edges),
    }
}

/// The routes as lines a hair over the road, in LANES' order: the racing routes' middles with arrows the way they run, the
/// road's edges, the lines the AI may drive, and the traffic's lanes.
pub fn of_lanes(routes: &[Route]) -> [Scene; 4] {
    let mut segs: [Vec<V3>; 4] = Default::default();
    let at = |kind: &str| LANES.iter().position(|l| l.0 == kind).unwrap();
    let up = |v: V3| [v[0], v[1], v[2] + 0.12];
    let mut strip = |kind: usize, p: Vec<V3>| segs[kind].extend(p.windows(2).flat_map(|w| [up(w[0]), up(w[1])]));
    let mut marks: Vec<(usize, [V3; 4])> = Vec::new();
    for r in routes.iter().filter(|r| r.points.len() >= 2) {
        let main = at(if r.traffic { "traffic" } else { "route" });
        strip(main, r.points.iter().map(|p| p.aside(0.0)).collect());
        for p in r.points.iter().skip(5).step_by(12) {
            let (c, d) = (up(p.aside(0.0)), [p.dir[0], p.dir[1], 0.0]);
            let s = [d[1], -d[0], 0.0];
            let (tip, back) = (add(c, mul(d, 2.0)), sub(c, d));
            marks.push((main, [add(back, mul(s, 1.4)), tip, tip, sub(back, mul(s, 1.4))]));
        }
        if r.traffic {
            continue;
        }
        strip(at("edges"), r.points.iter().map(|p| p.aside(-p.left)).collect());
        strip(at("edges"), r.points.iter().map(|p| p.aside(p.right)).collect());
        for k in &r.lines {
            strip(at("lines"), r.points.iter().map(|p| p.aside(p.offsets[*k])).collect());
        }
    }
    marks.into_iter().for_each(|(k, m)| segs[k].extend(m));
    std::array::from_fn(|k| {
        let (_, _, rgb, alpha, width) = LANES[k];
        Scene::of_lines(segs[k].chunks_exact(2).map(|s| [s[0], s[1]]), rgb, alpha, width)
    })
}
