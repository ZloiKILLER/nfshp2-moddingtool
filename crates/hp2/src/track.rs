//! Tracks: TRACKS\TRACKB<nn>.BUN (the TRACKA files are empty) and their pictures TEX<nn>TRACK.tex, TEX<nn>LOCATION.tex.
//!
//! The drawn geometry is the cars' format: solid lists (0x80034000, ten a track) of eSolids with VU1 strip packets. Scenery
//! sections (0x80034100) place them: 0x34102 kinds {u32 name hash per level of detail [3], s16 far clip [3], ..., f32 radius
//! at +36}, 0x34103 instances (48 bytes, 16-aligned: s16 box min[3] max[3], s16 kind, u16 exclude flags, f32 position[3],
//! s16 rotation[9] in 2^-14; world = v x R + position, R by rows; flag 0x200: drawn where it is, the solid in world space),
//! 0x34104 the culling tree (24 bytes: s16 box[6], s16 children, s16 codes[5]: >= 0 an instance, < 0 node -code). See docs
//! scenery.md and the research notes.
//!
//! Import rebuilds the solids an OBJ names, as for cars, and makes the culling numbers follow: the instances' boxes, their
//! kinds' radius and the tree's boxes grow to take the new geometry in (they never shrink, which only costs a little
//! culling). The collision (0x34130-33), the AI's routes, the cameras and the rest stay as they are: cars drive on the old
//! ground. A changed solid list is followed by an empty chunk so that everything after it keeps its place modulo 2048, and
//! its own alignment.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use rustc_hash::{FxHashMap, FxHashSet};

use crate::chunk::*;
use crate::geometry::{DamageInfo, SOLID, SOLID_LIST, SOLID_LIST_HEADER, Solid, read_solid, write_solid};
use crate::obj::{Object, Parts};
use crate::vec3::*;
use crate::{Line, Res, bail, history, line};

const SECTION: u32 = 0x80034100;
const SEC_HEAD: u32 = 0x00034101;
const KINDS: u32 = 0x00034102;
const INSTANCES: u32 = 0x00034103;
const TREE: u32 = 0x00034104;

/// The tracks that have data: TRACKB12 and its file.
pub fn track_files(data: &Path) -> Vec<(String, PathBuf)> {
    let dir = data.join("TRACKS");
    let mut out: Vec<(String, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| {
            let name = d.file_name().to_string_lossy().to_uppercase();
            let full = d.metadata().is_ok_and(|m| m.len() > 0) && name.starts_with("TRACKB");
            full.then(|| Some((name.strip_suffix(".BUN")?.to_string(), d.path())))?
        })
        .collect();
    out.sort();
    out
}

/// The packs a track draws from: its own two and the game's shared ones.
pub fn texture_files(data: &Path, track: &str) -> Vec<String> {
    let n = track.to_uppercase().replace("TRACKB", "");
    let rels = [format!("TRACKS/TEX{n}TRACK.tex"), format!("TRACKS/TEX{n}LOCATION.tex"), "GLOBAL/GLOBALB.BUN".into(), "GLOBAL/INGAMEB.BUN".into()];
    rels.into_iter().filter(|r| history::under(data, r).is_file()).collect()
}

/// A scenery section, its bytes kept; the kinds, instances and nodes are read and patched in place.
#[derive(Clone, Debug)]
pub struct Section {
    /// The whole chunk, header included, as it was in the file.
    raw: Vec<u8>,
    pub number: i32,
    kinds: (usize, usize),
    instances: (usize, usize),
    tree: (usize, usize),
}
/// An instance: where a kind of scenery stands.
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    pub bounds: [i16; 6],
    pub kind: i16,
    pub flags: u16,
    pub at: V3,
    /// world = v x turn + at
    pub turn: [V3; 3],
}
impl Section {
    fn new(raw: Vec<u8>, file_at: usize) -> Res<Section> {
        let mut s = Section { number: -1, kinds: (0, 0), instances: (0, 0), tree: (0, 0), raw };
        for c in chunks(&s.raw, 8, s.raw.len())? {
            let p = c.body();
            match c.id {
                SEC_HEAD => s.number = i32_at(&s.raw, if s.raw[p] == FILLER { p.next_multiple_of(16) } else { p } + 8),
                KINDS => s.kinds = (p, c.size / 40),
                INSTANCES => {
                    let pad = (0..16.min(c.size)).find(|i| s.raw[p + i] != FILLER || (file_at + p + i) % 16 == 0).unwrap_or(16.min(c.size));
                    s.instances = (p + pad, (c.size - pad) / 48);
                }
                TREE => s.tree = (p, c.size / 24),
                _ => {}
            }
        }
        Ok(s)
    }
    /// A kind's solids (their names' hashes by level of detail) and radius.
    pub fn kind(&self, i: usize) -> ([u32; 3], f32) {
        let o = self.kinds.0 + 40 * i;
        (std::array::from_fn(|k| u32_at(&self.raw, o + 4 * k)), f32_at(&self.raw, o + 36))
    }
    pub fn instance(&self, i: usize) -> Instance {
        let (b, o) = (&self.raw, self.instances.0 + 48 * i);
        Instance {
            bounds: std::array::from_fn(|k| i16_at(b, o + 2 * k)),
            kind: i16_at(b, o + 12),
            flags: u16_at(b, o + 14),
            at: std::array::from_fn(|k| f32_at(b, o + 16 + 4 * k) as f64),
            turn: std::array::from_fn(|r| std::array::from_fn(|k| i16_at(b, o + 28 + 6 * r + 2 * k) as f64 / 16384.0)),
        }
    }
    pub fn instances(&self) -> impl Iterator<Item = Instance> + '_ {
        (0..self.instances.1).map(|i| self.instance(i))
    }
    fn put_box(&mut self, at: usize, b: [i16; 6]) {
        (0..6).for_each(|k| put_u16(&mut self.raw, at + 2 * k, b[k] as u16));
    }
    /// The culling tree's boxes grown to hold what they have in them. A node met again is not gone into.
    fn grow_tree(&mut self) {
        fn visit(s: &mut Section, n: usize, seen: &mut FxHashSet<usize>) -> [i16; 6] {
            let o = s.tree.0 + 24 * n;
            let was: [i16; 6] = std::array::from_fn(|k| i16_at(&s.raw, o + 2 * k));
            if n >= s.tree.1 || !seen.insert(n) {
                return was;
            }
            let mut b = was;
            for k in 0..i16_at(&s.raw, o + 12).clamp(0, 5) as usize {
                let code = i16_at(&s.raw, o + 14 + 2 * k);
                let c = if code >= 0 { s.instance(code as usize).bounds } else { visit(s, -(code as i32) as usize, seen) };
                b = std::array::from_fn(|k| if k < 3 { b[k].min(c[k]) } else { b[k].max(c[k]) });
            }
            if b != was {
                s.put_box(o, b);
            }
            b
        }
        if self.tree.1 > 0 {
            visit(self, 0, &mut FxHashSet::default());
        }
    }
}

enum Item {
    Raw(Vec<u8>),
    /// The list's header, its solids, its place and size in the file it was read from.
    Solids { head: Vec<u8>, solids: Vec<Solid>, at: usize, size: usize },
    Section(Section),
}

/// A solid where the track has it.
pub struct Placed<'a> {
    /// S<section>_I<instance>_<the solid's name>
    pub label: String,
    pub solid: &'a Solid,
    pub matrix: Matrix,
    pub section: i32,
    pub flags: u16,
    /// The name hashes of its nearer and further levels of detail.
    pub levels: [u32; 3],
}
impl<'a> Placed<'a> {
    pub fn object(&self) -> Object<'a> {
        Object { name: self.label.clone(), solid: self.solid, matrix: Some(self.matrix), mirrored: false }
    }
}

/// The game leaves out the instances whose ExcludeFlags share a low bit with the view's: 0x08 on a forward race, 0x04 on a
/// backward one (and 0x01 in split screen). Both kinds stand in the file at the same places, so drawn together they overlap:
/// barriers of the other direction, doubled signs and road pieces.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Direction {
    Forward,
    Backward,
}
impl Direction {
    pub fn excluded(self) -> u16 {
        if self == Direction::Forward { 0x08 } else { 0x04 }
    }
}

pub struct Track {
    items: Vec<Item>,
}
impl Parts for Track {
    fn solids(&self) -> Vec<&Solid> {
        self.items.iter().filter_map(|i| if let Item::Solids { solids, .. } = i { Some(solids) } else { None }).flatten().collect()
    }
    fn solids_mut(&mut self) -> Vec<&mut Solid> {
        self.items.iter_mut().filter_map(|i| if let Item::Solids { solids, .. } = i { Some(solids) } else { None }).flatten().collect()
    }
    fn damage_mut(&mut self) -> Vec<&mut DamageInfo> {
        Vec::new()
    }
}
impl Track {
    pub fn read(buf: &[u8]) -> Res<Track> {
        let mut items = Vec::new();
        for c in all_chunks(buf)? {
            items.push(match c.id {
                SOLID_LIST => {
                    let (mut head, mut solids) = (Vec::new(), Vec::new());
                    for c in c.inside(buf)? {
                        match c.id {
                            SOLID_LIST_HEADER => head = c.payload(buf).to_vec(),
                            SOLID => solids.push(read_solid(buf, c)?),
                            id => bail!("chunk %08x in a solid list", id),
                        }
                    }
                    Item::Solids { head, solids, at: c.at, size: c.size + 8 }
                }
                SECTION => Item::Section(Section::new(buf[c.at..c.end()].to_vec(), c.at)?),
                _ => Item::Raw(buf[c.at..c.end()].to_vec()),
            });
        }
        Ok(Track { items })
    }

    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        self.items.iter().filter_map(|i| if let Item::Section(s) = i { Some(s) } else { None })
    }

    /// Every instance at its nearest level of detail (the whole track).
    pub fn placed(&self) -> Vec<Placed<'_>> {
        let by_hash: FxHashMap<u32, &Solid> = self.solids().into_iter().map(|s| (s.name_hash(), s)).collect();
        let mut out = Vec::new();
        for sec in self.sections() {
            for (i, p) in sec.instances().enumerate() {
                let Some(kind) = usize::try_from(p.kind).ok().filter(|k| *k < sec.kinds.1) else { continue };
                let levels = sec.kind(kind).0;
                let Some(&solid) = by_hash.get(&levels[0]) else { continue };
                // world = v x R + P: the rows of R multiply x, y, z; as a matrix on a column vector it is R transposed
                let matrix = Matrix { rows: std::array::from_fn(|r| p.turn.map(|t| t[r])), at: p.at };
                let label = format!("S{}_I{i}_{}", sec.number, solid.full_name());
                out.push(Placed { label, solid, matrix, section: sec.number, flags: p.flags, levels });
            }
        }
        out
    }

    pub fn build(&self) -> Vec<u8> {
        let mut w = Writer::new(0);
        for i in &self.items {
            match i {
                Item::Raw(b) => w.raw(b),
                Item::Section(s) => w.raw(&s.raw),
                Item::Solids { head, solids, at, size } => {
                    w.open(SOLID_LIST);
                    w.leaf(SOLID_LIST_HEADER, head);
                    solids.iter().for_each(|s| write_solid(&mut w, s));
                    w.close();
                    // what follows keeps its place modulo 2048: an empty chunk takes up the difference
                    let pad = (at + size) as i64 - w.tell() as i64;
                    let mut pad = pad.rem_euclid(2048) as usize;
                    if pad > 0 {
                        if pad < 8 {
                            pad += 2048;
                        }
                        let mut empty = vec![0; pad];
                        put_u32(&mut empty, 4, pad as u32 - 8);
                        w.raw(&empty);
                    }
                }
            }
        }
        w.out
    }

    /// After solids changed: the boxes of the instances drawing them (at any level), their kinds' radius, and the culling
    /// tree's boxes, grown to take the new geometry in.
    pub fn update_culling(&mut self, changed: &FxHashSet<u32>) -> Vec<Line> {
        let points: FxHashMap<u32, Vec<V3>> = self.solids().into_iter().map(|s| (s.name_hash(), s)).collect::<FxHashMap<_, _>>()
            .into_iter().map(|(h, s)| (h, crate::obj::solid_points(s).collect())).collect();
        let mut lines = Vec::new();
        for sec in self.items.iter_mut().filter_map(|i| if let Item::Section(s) = i { Some(s) } else { None }) {
            let mut touched = 0;
            for k in 0..sec.kinds.1 {
                let (hashes, radius) = sec.kind(k);
                if !hashes.iter().any(|h| *h != 0 && changed.contains(h)) {
                    continue;
                }
                if changed.contains(&hashes[0]) {
                    let far = |p: &V3| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                    let r = points.get(&hashes[0]).into_iter().flatten().map(far).fold(0.0, f64::max);
                    if r > radius as f64 {
                        put_f32(&mut sec.raw, sec.kinds.0 + 40 * k + 36, r as f32);
                    }
                }
                for i in 0..sec.instances.1 {
                    let p = sec.instance(i);
                    if p.kind as usize != k {
                        continue;
                    }
                    let mut b = p.bounds;
                    for h in hashes.iter().filter(|h| **h != 0) {
                        let world = |v: &V3| std::array::from_fn(|c| v[0] * p.turn[0][c] + v[1] * p.turn[1][c] + v[2] * p.turn[2][c] + p.at[c]);
                        if let Some((lo, hi)) = bounds(points.get(h).into_iter().flatten().map(world)) {
                            // (a number past what 16 bits hold becomes the last one they do)
                            b = std::array::from_fn(|c| if c < 3 { b[c].min(lo[c].floor() as i16) } else { b[c].max(hi[c - 3].ceil() as i16) });
                        }
                    }
                    if b != p.bounds {
                        sec.put_box(sec.instances.0 + 48 * i, b);
                        touched += 1;
                    }
                }
            }
            if touched > 0 {
                sec.grow_tree();
                lines.push(line!("section %d: %d instance boxes grown", sec.number, touched));
            }
        }
        lines
    }
}

// ---- what a race uses: the start, the ground ------------------------------------------------------------------------

/// TrackPositionMarker, 24 bytes: list node (8), name hash, param, x, y.
const MARKERS: u32 = 0x00034146;
/// TopologyTreePolygon, 32 bytes: the collision surface.
const TOPO_POLYGONS: u32 = 0x00034132;
const MARKER_NAMES: [&str; 6] = ["ForwardStartingPosition", "BackwardStartingPosition", "ForwardStartLine", "BackwardStartLine",
                                 "SplitTimeBoundary1", "SplitTimeBoundary2"];

/// Where a chunk's payload is past the alignment filler.
fn past_filler(buf: &[u8], c: &Chunk) -> (usize, usize) {
    let (mut p, end) = (c.body(), c.end());
    while p < end && buf[p] == FILLER && p % 16 != 0 {
        p += 1;
    }
    (p, end)
}
/// Every chunk of the file, those inside others too, with the chunk each is in.
fn each_chunk(buf: &[u8], see: &mut dyn FnMut(u32, &Chunk) -> bool) -> Res<()> {
    fn walk(buf: &[u8], list: Vec<Chunk>, parent: u32, see: &mut dyn FnMut(u32, &Chunk) -> bool) -> Res<bool> {
        for c in list {
            if !see(parent, &c) || c.id & 0x80000000 != 0 && !walk(buf, c.inside(buf)?, c.id, see)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    walk(buf, all_chunks(buf)?, 0, see).map(drop)
}
fn leaf(buf: &[u8], id: u32) -> Res<Option<(usize, usize)>> {
    let mut hit = None;
    each_chunk(buf, &mut |_, c| {
        hit = (c.id == id).then(|| past_filler(buf, c));
        hit.is_none()
    })?;
    Ok(hit)
}

/// The track's named points (the starting grids, the start lines, the split times): param, x, y, in order.
pub type Markers = FxHashMap<String, Vec<(i32, f32, f32)>>;
pub fn read_markers(buf: &[u8]) -> Res<Markers> {
    let mut out = Markers::default();
    let Some((p, end)) = leaf(buf, MARKERS)? else { return Ok(out) };
    for r in buf[p..end].chunks_exact(24) {
        let h = u32_at(r, 8);
        let name = MARKER_NAMES.iter().find(|n| bhash(n) == h).map_or_else(|| format!("{h:08x}"), |n| n.to_string());
        out.entry(name).or_default().push((i32_at(r, 12), f32_at(r, 16), f32_at(r, 20)));
    }
    out.values_mut().for_each(|v| v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal)));
    Ok(out)
}

/// x, y and heading (radians) of a direction's starting grid, first place first. The cars face the start line: the grid
/// stands behind it.
pub fn start_places(markers: &Markers, d: Direction) -> Vec<[f64; 3]> {
    let of = |end: &str| markers.get(&format!("{d:?}{end}")).map(|v| v.iter().map(|m| [m.1 as f64, m.2 as f64]).collect::<Vec<_>>());
    let Some(grid) = of("StartingPosition") else { return Vec::new() };
    let n = grid.len() as f64;
    let mid = [grid.iter().map(|p| p[0]).sum::<f64>() / n, grid.iter().map(|p| p[1]).sum::<f64>() / n];
    let aim = of("StartLine").map_or([2.0 * grid[0][0] - mid[0], 2.0 * grid[0][1] - mid[1]], |l| l[0]);
    let heading = (aim[1] - mid[1]).atan2(aim[0] - mid[0]);
    grid.iter().map(|p| [p[0], p[1], heading]).collect()
}

// TopologyTreePolygon flags
pub const INFINITELY_HIGH: u8 = 1;
pub const VERTICAL: u8 = 2;
pub const Z_TIMES_FOUR: u8 = 4;
pub const UPSIDE_DOWN: u8 = 8;
const QUAD: u8 = 16;

/// A polygon of the collision surface.
#[derive(Clone, Debug)]
pub struct Polygon {
    pub terrain: i8,
    pub flags: u8,
    corners: [V3; 4],
    pub normal: V3,
    d: f64,
    /// A wall's foot: its two vertices farthest apart in x and y.
    foot: [[f64; 2]; 2],
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Ground,
    Wall,
    Under,
}
impl Polygon {
    pub fn corners(&self) -> &[V3] {
        &self.corners[..if self.flags & QUAD != 0 { 4 } else { 3 }]
    }
    pub fn side(&self) -> Side {
        match self.flags {
            f if f & VERTICAL != 0 => Side::Wall,
            f if f & UPSIDE_DOWN != 0 => Side::Under,
            _ => Side::Ground,
        }
    }
    fn heights(&self) -> (f64, f64) {
        let z = self.corners.map(|c| c[2]);
        (z.into_iter().fold(f64::INFINITY, f64::min), z.into_iter().fold(f64::NEG_INFINITY, f64::max))
    }
    fn holds(&self, x: f64, y: f64) -> bool {
        let p = self.corners();
        let mut sign = 0.0;
        for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
            let c = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
            if c * sign < 0.0 {
                return false;
            }
            if c != 0.0 {
                sign = c.signum();
            }
        }
        true
    }
}

/// The collision surface (the TopologyTreePolygons of chunk 0x34132) as the game's GetElevation and its walls use it: x and y
/// in eighths of a metre, z in 1/256 above a whole-metre base (four times that on the tall walls). A grid of cells finds the
/// polygons near a point.
#[derive(Default)]
pub struct Ground {
    pub polygons: Vec<Polygon>,
    cells: FxHashMap<(i32, i32), Vec<u32>>,
}
const CELL: f64 = 24.0;
fn cell(x: f64) -> i32 {
    (x / CELL).floor() as i32
}

impl Ground {
    pub fn read(buf: &[u8]) -> Res<Ground> {
        let Some((p, end)) = leaf(buf, TOPO_POLYGONS)? else { return Ok(Ground::default()) };
        let polygons: Vec<Polygon> = buf[p..end].chunks_exact(32).map(|r| {
            let (flags, base) = (r[3], (i16_at(r, 4) as i32) << 16);
            let up = if flags & Z_TIMES_FOUR != 0 { 4.0 } else { 1.0 };
            let corners: [V3; 4] = std::array::from_fn(|i| {
                let z = ((i16_at(r, 24 + 2 * i) as i32) << 8).wrapping_add(base); // added as words: it wraps
                [i16_at(r, 8 + 2 * i) as f64 / 8.0, i16_at(r, 16 + 2 * i) as f64 / 8.0, z as f64 / 65536.0 * up]
            });
            let n = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
            let normal = div(n, (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9));
            let mut p = Polygon { terrain: r[2] as i8, flags, corners, normal, d: 0.0, foot: [[0.0; 2]; 2] };
            p.d = corners[0][0] * normal[0] + corners[0][1] * normal[1] + corners[0][2] * normal[2];
            if p.side() == Side::Wall {
                let c = p.corners().to_vec();
                let mut far = -1.0;
                for (a, b) in c.iter().flat_map(|a| c.iter().map(move |b| (a, b))) {
                    let d = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
                    if d > far {
                        (far, p.foot) = (d, [[a[0], a[1]], [b[0], b[1]]]);
                    }
                }
            }
            p
        }).collect();
        let mut cells: FxHashMap<(i32, i32), Vec<u32>> = FxHashMap::default();
        for (i, p) in polygons.iter().enumerate() {
            let (lo, hi) = bounds(p.corners).unwrap();
            for cx in cell(lo[0])..=cell(hi[0]) {
                (cell(lo[1])..=cell(hi[1])).for_each(|cy| cells.entry((cx, cy)).or_default().push(i as u32));
            }
        }
        Ok(Ground { polygons, cells })
    }

    fn near(&self, x: f64, y: f64) -> impl Iterator<Item = &Polygon> {
        self.cells.get(&(cell(x), cell(y))).into_iter().flatten().map(|i| &self.polygons[*i as usize])
    }

    /// Height and terrain of the highest ground under (x, y) and not above `below` (so a car stays under a bridge it drives
    /// beneath); None off the surface.
    pub fn elevation(&self, x: f64, y: f64, below: Option<f64>) -> Option<(f64, i8)> {
        let floor = |p: &&Polygon| p.side() == Side::Ground && p.normal[2].abs() > 1e-3 && p.holds(x, y);
        self.near(x, y)
            .filter(floor)
            .map(|p| ((p.d - p.normal[0] * x - p.normal[1] * y) / p.normal[2], p.terrain))
            .filter(|(z, _)| below.is_none_or(|b| *z <= b))
            .fold(None, |m: Option<(f64, i8)>, h| m.filter(|m| m.0 >= h.0).or(Some(h)))
    }

    /// The unit direction along the foot of the wall that the move a -> b crosses between the heights lo and hi.
    pub fn wall_hit(&self, a: [f64; 2], b: [f64; 2], lo: f64, hi: f64) -> Option<[f64; 2]> {
        let at = |p: &Polygon| {
            let (zlo, zhi) = p.heights();
            p.side() == Side::Wall && zhi >= lo && (zlo <= hi || p.flags & INFINITELY_HIGH != 0) && cross_over(a, b, p.foot[0], p.foot[1])
        };
        let hit = self.near(a[0], a[1]).chain(self.near(b[0], b[1])).find(|p| at(p))?;
        let d = [hit.foot[1][0] - hit.foot[0][0], hit.foot[1][1] - hit.foot[0][1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        Some([d[0] / l, d[1] / l])
    }
}
fn cross_over(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]) > 0.0;
    side(c, d, a) != side(c, d, b) && side(a, b, c) != side(a, b, d)
}

/// The TerrainType table's order: a collision polygon's terrain number names one of them.
pub const TERRAINS: [&str; 33] = [
    "none", "road", "dirt", "dirt road", "puddle", "deep water", "grass", "sand", "snow", "dirt shoulder", "sand shoulder", "snow shoulder",
    "sidewalk", "snow sidewalk", "rock", "wood wall", "cactus wall", "solid wall", "boardwalk", "cobblestone", "mud puddle", "rough road",
    "grass shoulder", "autumn leaves", "autumn leaves shoulder", "mulch", "mulch shoulder", "road (autumn)", "plant", "post", "metal grate",
    "pothole", "car",
];

/// TrackRoute records, back to back: the AI's and the traffic's ways round the track.
const ROUTES: u32 = 0x00034121;
const ROUTE_MAX: usize = 1024;
/// A record's shape: its head and a point in bytes, the 21 lines' flags in the head, the lines' offsets in a point. The
/// retail's, and the prototype's (A0.98; its .mdebug: TrackRoute s111648 with the points at 1056, TrackRoutePoint s108 with
/// DrivingLineOffsets at 44); the rest of a point is at the same place in both.
type Layout = [usize; 4];
const ROUTE_LAYOUTS: [Layout; 2] = [[1064, 112, 40, 48], [1056, 108, 32, 44]];

/// A point of a route: the centreline (x, y in the world's metres, its elevation), the unit direction, the road's width to
/// the left and to the right, the bank (height per metre aside) and the 21 driving lines' offsets aside in metres (right
/// positive, as the game's lateral: (p - centre) . (dir.y, -dir.x)).
#[derive(Clone, Debug)]
pub struct RoutePoint {
    pub at: V3,
    pub dir: [f64; 2],
    pub left: f64,
    pub right: f64,
    bank: f64,
    pub offsets: [f64; 21],
}
impl RoutePoint {
    /// The point `lateral` metres right of the centreline.
    pub fn aside(&self, lateral: f64) -> V3 {
        [self.at[0] + self.dir[1] * lateral, self.at[1] + -self.dir[0] * lateral, self.at[2] + self.bank * lateral]
    }
}
/// One TrackRoute: number (racing below 50, traffic from 50); lines: the numbers of the valid, not made-up lines.
#[derive(Clone, Debug)]
pub struct Route {
    pub number: u16,
    pub traffic: bool,
    pub lines: Vec<usize>,
    pub points: Vec<RoutePoint>,
}

fn route(buf: &[u8], q: usize, [head, point, lines, offsets]: Layout) -> Route {
    let real = |k: &usize| u32_at(buf, q + lines + 48 * k) & 3 == 1;
    let points = (0..u32_at(buf, q + 16) as usize).map(|i| {
        let o = q + head + i * point;
        let f = |k: usize| f32_at(buf, o + k) as f64;
        let aside = |k| i16_at(buf, o + offsets + 2 * k) as f64 / 256.0;
        RoutePoint { at: [f(0), f(4), f(8)], dir: [f(12), f(16)], left: f(24), right: f(28), bank: f(32), offsets: std::array::from_fn(aside) }
    });
    Route { number: u16_at(buf, q + 10), traffic: u32_at(buf, q + 12) == 1, lines: (0..21).filter(real).collect(), points: points.collect() }
}

/// The routes of a track file; the records have no count and end where the chunk does.
pub fn read_routes(buf: &[u8]) -> Res<Vec<Route>> {
    let Some((start, end)) = leaf(buf, ROUTES)? else { return Ok(Vec::new()) };
    let walk = |l: &Layout| {
        let (mut q, mut at) = (start, Vec::new());
        while q + l[0] <= end {
            let n = u32_at(buf, q + 16) as usize;
            if u16_at(buf, q + 8) != 1 || n > ROUTE_MAX || q + l[0] + n * l[1] > end {
                break;
            }
            at.push(q);
            q += l[0] + n * l[1]; // a record keeps only its own points
        }
        (at, end - q)
    };
    // the layout whose records fill the chunk (the retail's when neither does: as many as read)
    let walks = ROUTE_LAYOUTS.map(|l| (walk(&l), l));
    let ((at, _), l) = walks.iter().find(|((at, left), _)| *left < 16 && !at.is_empty()).unwrap_or(&walks[0]);
    Ok(at.iter().map(|&q| route(buf, q, *l)).collect())
}

// ---- the replay's cameras ---------------------------------------------------------------------------------------------

/// The replay's highlight cameras: one 0x34450 block each.
const HIGHLIGHTS: u32 = 0x80034405;
const CAMERA: u32 = 0x00034450;

/// One replay camera: its kind (0: in the world, looking at the car; 1: riding with the car, its points the car's own; 2: in
/// the world, looking along its own points), the spline the eye runs along, what a kind 2 looks at, the first field of view,
/// and the area (points and triangles) where the car calls it in. The block: kind, name (32), the kind's figures, a FOV
/// table of 32 x 16 bytes at 160 (kind 0) or 112, then the eye's points, their bank, the look's points (16 bytes each), the
/// area's faces (16) and points (8).
#[derive(Clone, Debug)]
pub struct Camera {
    pub kind: u32,
    pub name: String,
    pub fov: f64,
    pub eye: Vec<V3>,
    pub look: Vec<V3>,
    pub faces: Vec<[i32; 3]>,
    pub area: Vec<[f64; 2]>,
}
impl Camera {
    pub fn in_world(&self) -> bool {
        self.kind != 1
    }
}
fn camera(buf: &[u8], p: usize, end: usize) -> Option<Camera> {
    let b = buf.get(p..end)?;
    let kind = u32_at(b.get(..160)?, 0);
    let (counts, start) = match kind {
        0 => (116, 160),
        1 => (72, 112),
        _ => (76, 112),
    };
    let count = |k: usize| usize::try_from(i32_at(b, counts + 4 * k)).ok().filter(|n| *n < 1 << 20);
    let (area, faces, eye, look) = (count(0)?, count(1)?, count(2)?, if kind == 0 { 0 } else { count(3)? });
    let mut q = start + 512;
    let mut next = |n: usize, size: usize| {
        q += n * size;
        b.get(q - n * size..q)
    };
    let points = |b: &[u8]| b.chunks_exact(16).map(|r| wide(std::array::from_fn(|k| f32_at(r, 4 * k)))).collect();
    // the eye's points, then their bank
    let eye = &next(eye, 32)?[..eye * 16];
    let look = next(look, 16)?;
    let faces = next(faces, 16)?.chunks_exact(16).map(|r| std::array::from_fn(|k| i32_at(r, 4 * k))).collect();
    let area = next(area, 8)?.chunks_exact(8).map(|r| [f32_at(r, 0) as f64, f32_at(r, 4) as f64]).collect();
    Some(Camera { kind, name: name_at(b, 4, 32), fov: f32_at(b, start) as f64, eye: points(eye), look: points(look), faces, area })
}
/// The cameras of the track's replay highlights; checked on the 30 tracks: every block ends where its sizes say.
pub fn read_cameras(buf: &[u8]) -> Res<Vec<Camera>> {
    let mut out = Vec::new();
    each_chunk(buf, &mut |parent, c| {
        if c.id == CAMERA && parent == HIGHLIGHTS {
            let (p, end) = past_filler(buf, c);
            out.extend(camera(buf, p, end));
        }
        true
    })?;
    Ok(out)
}

/// Any run of what is not a letter, a digit or one of `keep`, as one _.
fn plain_name(s: &str, keep: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || keep.contains(c) {
            out.push(c);
        } else if !out.ends_with('_') || keep.contains('_') {
            out.push('_');
        }
    }
    out
}

/// The collision surface and the lanes as an OBJ (and its .mtl) for Blender and the like, in the world's space of
/// <TRACK>_world.obj (x, y, z up, metres): an object per terrain (floors, under-sides and walls apart), each racing route's
/// centreline, its road edges and its AI lines, the traffic lanes, and the replay cameras' eye paths, all as polylines.
pub fn collision_obj(mtl: &str, ground: &Ground, routes: &[Route], cameras: &[Camera], colour: &dyn Fn(i8) -> [f64; 3]) -> (String, String) {
    let tname = |t: i8| match usize::try_from(t).ok().and_then(|t| TERRAINS.get(t)) {
        Some(n) => plain_name(n, ""),
        None => format!("terrain{t}"),
    };
    let mut o = String::from("# NFS Hot Pursuit 2 track: the collision surface and the lanes, from the HP2 modding suite\n\
                              # the world's x, y, z (z up), metres: the same space as the track's _world.obj\n");
    writeln!(o, "mtllib {mtl}").unwrap();
    let (mut n, mut used) = (0, std::collections::BTreeSet::new());
    for (side, name) in [(Side::Ground, "ground"), (Side::Under, "underside"), (Side::Wall, "walls")] {
        let kinds: std::collections::BTreeSet<i8> = ground.polygons.iter().filter(|p| p.side() == side).map(|p| p.terrain).collect();
        for t in kinds {
            writeln!(o, "o collision_{name}_{0}\nusemtl {0}", tname(t)).unwrap();
            used.insert(t);
            for p in ground.polygons.iter().filter(|p| p.side() == side && p.terrain == t) {
                p.corners().iter().for_each(|[x, y, z]| writeln!(o, "v {x:.4} {y:.4} {z:.4}").unwrap());
                o.push('f');
                (0..p.corners().len()).for_each(|j| write!(o, " {}", n + 1 + j).unwrap());
                o.push('\n');
                n += p.corners().len();
            }
        }
    }
    let mut polyline = |name: String, pts: Vec<V3>| {
        if pts.len() > 1 {
            writeln!(o, "o {name}").unwrap();
            pts.iter().for_each(|[x, y, z]| writeln!(o, "v {x:.4} {y:.4} {z:.4}").unwrap());
            o.push('l');
            (0..pts.len()).for_each(|j| write!(o, " {}", n + 1 + j).unwrap());
            o.push('\n');
            n += pts.len();
        }
    };
    for r in routes {
        let along = |f: &dyn Fn(&RoutePoint) -> f64| r.points.iter().map(|p| p.aside(f(p))).collect::<Vec<_>>();
        if r.traffic {
            polyline(format!("traffic_{}", r.number), along(&|_| 0.0));
            continue;
        }
        polyline(format!("route_{}", r.number), along(&|_| 0.0));
        polyline(format!("route_{}_edge_left", r.number), along(&|p| -p.left));
        polyline(format!("route_{}_edge_right", r.number), along(&|p| p.right));
        for &k in &r.lines {
            polyline(format!("route_{}_ai_line_{k}", r.number), along(&|p| p.offsets[k]));
        }
    }
    for c in cameras.iter().filter(|c| c.in_world()) {
        polyline(format!("camera_{}", plain_name(&c.name, ".")), c.eye.clone());
    }
    let mut m = String::new();
    for t in used {
        let [r, g, b] = colour(t);
        writeln!(m, "newmtl {}\nKd {r:.3} {g:.3} {b:.3}\n", tname(t)).unwrap();
    }
    (o, m)
}
