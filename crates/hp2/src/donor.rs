//! Cars of Need for Speed Underground (PC, 2003) read: their solids, their textures and what the game says of them.
//!
//! The layouts follow NFS-ModTools (github.com/NFSTools/NFS-ModTools, Common/Geometry and Common/Textures), checked on the
//! files. CARS\<CAR>\GEOMETRY.BIN and TEXTURES.BIN:
//! - Solid list 0x80134000: 0x80134001 headers, then 0x80134010 objects. An object: 0x134011 header (16-aligned in the
//!   file: 12 bytes, u8 version 0x13, u8, u16 flags, u32 name hash, u16 polys, u16 vertices, 4 bytes of counts, 4, f32 min[3],
//!   4, f32 max[3], 4, f32 pivot[16], 8, 4, 4, 4, then char[28] name), 0x134012 texture hashes (u32 hash, u32), 0x134013
//!   the light materials' hashes (the same), 0x13401A the position markers (80 bytes: u32 name hash, 12, f32 matrix[16]),
//!   0x80134100 the mesh: 0x134900 descriptor (16-aligned: ..., u32 materials at +16, u32 triangles at +36, u16 vertices at
//!   +52), 0x134b01 the vertex buffer (0x80-aligned; 36 bytes: position, normal, u32 colour, uv; 24: position, colour, uv;
//!   60: with bone weights), 0x134b02 the materials (16-aligned, 60 bytes: f32 min[3], u32 indices, f32 max[3], s32 texture,
//!   s32 light material, 4 words, u32 index offset, u32 flags), 0x134b03 the indices (16-aligned, u16 triangle lists, each
//!   material's in turn).
//! - Texture pack 0xb3300000: 0x33310001 info, 0x33310004 textures (124 bytes: 12, char[24] name, u32 hash, u32 class,
//!   u32 parent, u32 data offset, u32 palette offset, u32 data size, u32 palette size, u32 base size, u16 width, u16 height,
//!   u8 shift w, u8 shift h, u8 compression, u8, u16 palette entries, u8 mips, ... +86 the blending), 0x33310005 the D3D
//!   formats (32 bytes, the format at +20), 0x33320002 the data (0x80-aligned base).
//!
//! Alignment is to the position in the file, as the game reads them.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use sha1::Digest;

use crate::chunk::{FILLER, bhash, latin1};
use crate::pic::{Pic, nearest_size};
use crate::vec3::{V3, wide};
use crate::{Res, bail, codec, fault};

/// The game installed in a folder, by its program and tracks (NFS-ModTools' GameDetector).
pub fn detect(d: &Path) -> Option<&'static str> {
    let has = |p: &str| d.join(p).is_file();
    if has("speed.exe") {
        if has("TRACKS/L2RA.BUN") && has("TRACKS/STREAML2RA.BUN") {
            return Some("MostWanted");
        }
        if has("TRACKS/STREAML1RA.BUN") {
            return Some("Underground");
        }
    }
    let by_program = [("speed2.exe", "Underground2"), ("nfsc.exe", "Carbon"), ("nfs.exe", "ProStreet"), ("nfsw.exe", "World")];
    let game = by_program.iter().find(|(p, _)| has(p))?.1;
    Some(if game == "ProStreet" && has("TRACKS/L8R_MW2.BUN") { "Undercover" } else { game })
}
/// d, or the folder under it (four levels) that holds a game, and which.
pub fn find_root(d: &Path) -> Option<(PathBuf, &'static str)> {
    fn under(d: &Path, deeper: usize) -> Option<(PathBuf, &'static str)> {
        if let Some(g) = detect(d) {
            return Some((d.into(), g));
        }
        let mut dirs: Vec<PathBuf> = fs::read_dir(d).ok()?.flatten().map(|e| e.path()).filter(|p| deeper > 0 && p.is_dir()).collect();
        dirs.sort();
        dirs.iter().find_map(|p| under(p, deeper - 1))
    }
    under(d, 4)
}

/// The names in a folder, in order.
fn names_in(d: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
    out.sort();
    out
}
pub fn list_cars(root: &Path) -> Vec<String> {
    let cars = root.join("CARS");
    names_in(&cars).into_iter().filter(|f| cars.join(f).join("GEOMETRY.BIN").is_file()).map(|f| f.to_uppercase()).collect()
}
/// A file of a car's folder.
pub fn car_file(root: &Path, car: &str, name: &str) -> Res<Vec<u8>> {
    let p = root.join("CARS").join(car).join(name);
    fs::read(&p).map_err(|e| fault!("%s: cannot be read (%s)", p.display().to_string(), e.to_string()))
}

// ---- reading ---------------------------------------------------------------------------------------------------------------

/// A game file's bytes, read with care: a place outside of it is an error.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn cut(self, at: usize, len: usize) -> Res<&'a [u8]> {
        self.0.get(at..at.saturating_add(len)).ok_or_else(|| fault!("damaged file"))
    }
    fn get<const N: usize>(self, at: usize) -> Res<[u8; N]> {
        Ok(self.cut(at, N)?.try_into().unwrap())
    }
    fn u16(self, at: usize) -> Res<usize> {
        self.get(at).map(|b| u16::from_le_bytes(b) as usize)
    }
    fn u32(self, at: usize) -> Res<u32> {
        self.get(at).map(u32::from_le_bytes)
    }
    fn at(self, at: usize) -> Res<usize> {
        self.u32(at).map(|x| x as usize)
    }
    fn i32(self, at: usize) -> Res<i32> {
        self.get(at).map(i32::from_le_bytes)
    }
    fn f32(self, at: usize) -> Res<f32> {
        self.get(at).map(f32::from_le_bytes)
    }
    fn floats<const N: usize>(self, at: usize) -> Res<[f32; N]> {
        let b = self.cut(at, 4 * N)?;
        Ok(std::array::from_fn(|k| f32::from_le_bytes(b[4 * k..4 * k + 4].try_into().unwrap())))
    }
    /// A text up to its zero, in a field of that length.
    fn name(self, at: usize, len: usize) -> Res<String> {
        Ok(latin1(self.cut(at, len)?.split(|c| *c == 0).next().unwrap()))
    }
    /// The chunks of a stretch: (id, its payload's place, its size).
    fn chunks(self, mut at: usize, end: usize) -> impl Iterator<Item = (u32, usize, usize)> + 'a {
        let end = end.min(self.0.len());
        std::iter::from_fn(move || {
            let (id, size) = (at + 8 <= end).then(|| (self.u32(at).unwrap(), self.at(at + 4).unwrap()))?;
            let body = at + 8;
            at = body.saturating_add(size);
            Some((id, body, size.min(end - body)))
        })
    }
    /// The leaves of a stretch, whatever they are in.
    fn leaves(self, at: usize, end: usize, out: &mut Vec<(u32, usize, usize)>) {
        for (id, p, size) in self.chunks(at, end) {
            if id >> 31 != 0 { self.leaves(p, p + size, out) } else { out.push((id, p, size)) }
        }
    }
}

/// A packed file of the PC games (JDLZ so far), or its bytes as they are.
fn unpacked(b: Vec<u8>) -> Res<Vec<u8>> {
    if !b.starts_with(b"JDLZ") {
        return Ok(b);
    }
    let size = Bytes(&b).at(8)?;
    codec::jdlz(&b).filter(|x| x.len() == size).ok_or_else(|| fault!("damaged file"))
}

/// Things by their hash, in the order they came.
#[derive(Clone, Debug)]
struct Table<T> {
    list: Vec<T>,
    at: FxHashMap<u32, usize>,
}
impl<T> Default for Table<T> {
    fn default() -> Table<T> {
        Table { list: Vec::new(), at: FxHashMap::default() }
    }
}
impl<T> Table<T> {
    fn get(&self, h: u32) -> Option<&T> {
        self.at.get(&h).map(|i| &self.list[*i])
    }
    /// Another of the same hash takes the place of the one there.
    fn put(&mut self, h: u32, x: T) {
        match self.at.get(&h) {
            Some(i) => self.list[*i] = x,
            None => self.add(h, x),
        }
    }
    /// Another of the same hash is left out.
    fn add(&mut self, h: u32, x: T) {
        if !self.at.contains_key(&h) {
            self.at.insert(h, self.list.len());
            self.list.push(x);
        }
    }
}

// ---- solids ----------------------------------------------------------------------------------------------------------------

pub type Tri = [u32; 3];
#[derive(Clone, Debug)]
pub struct Material {
    /// Its texture's hash.
    pub texture: Option<u32>,
    /// Its light material's name hash (CARSKIN, DULLPLASTIC, CHROME ...).
    pub light: Option<u32>,
    pub flags: u32,
    pub tris: Vec<Tri>,
}
/// A marker's matrix; rows: three axes, then the place.
pub type Frame = [[f32; 4]; 4];
#[derive(Clone, Debug, Default)]
pub struct Solid {
    pub name: String,
    pub hash: u32,
    pub pos: Vec<[f32; 3]>,
    /// None of them, or one a vertex.
    pub normal: Vec<[f32; 3]>,
    /// Red, green, blue, alpha.
    pub colour: Vec<[u8; 4]>,
    pub uv: Vec<[f32; 2]>,
    pub materials: Vec<Material>,
    /// The position markers: a name's hash and the place.
    pub frames: Vec<(u32, Frame)>,
}
impl Solid {
    /// It has levels of detail, and is of this one.
    fn level(&self) -> Option<char> {
        let mut end = self.name.chars().rev();
        let (l, bar) = (end.next()?.to_ascii_uppercase(), end.next()?);
        (bar == '_' && "ABCD".contains(l)).then_some(l)
    }
    pub fn triangles(&self) -> usize {
        self.materials.iter().map(|m| m.tris.len()).sum()
    }
}

fn read_object(b: Bytes, at: usize, end: usize) -> Res<Solid> {
    let mut s = Solid::default();
    let (mut textures, mut lights) = (Vec::new(), Vec::new());
    let (mut verts, mut count, mut parts, mut indices) = (None, 0, Vec::new(), None);
    let hashes = |p: usize, size: usize| (0..size / 8).map(|i| b.u32(p + 8 * i)).collect::<Res<Vec<u32>>>();
    for (id, p, size) in b.chunks(at, end) {
        let aligned = p.next_multiple_of(16);
        match id {
            0x134011 => (s.hash, s.name) = (b.u32(aligned + 16)?, b.name(aligned + 148, 28)?),
            0x134012 => textures = hashes(p, size)?,
            0x134013 => lights = hashes(p, size)?,
            0x13401A => {
                for r in (aligned..(p + size).saturating_sub(79)).step_by(80) {
                    let m: [f32; 16] = b.floats(r + 16)?;
                    s.frames.push((b.u32(r)?, std::array::from_fn(|i| std::array::from_fn(|k| m[4 * i + k]))));
                }
            }
            0x80134100 => {
                for (id, p, size) in b.chunks(p, p + size) {
                    let (aligned, end) = (p.next_multiple_of(16), p + size);
                    match id {
                        0x134900 => count = b.u16(aligned + 52)?,
                        0x134b01 => verts = Some(b.0.get(p.next_multiple_of(128)..end).unwrap_or_default()),
                        0x134b02 => {
                            for r in (aligned..end.saturating_sub(59)).step_by(60) {
                                parts.push((b.at(r + 12)?, b.i32(r + 28)?, b.i32(r + 32)?, b.u32(r + 56)?));
                            }
                        }
                        0x134b03 => indices = Some(aligned),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    let Some(verts) = verts.filter(|_| count > 0) else { return Ok(s) };
    let stride = verts.len() / count;
    // where the colour stands: after the normal, or no normal
    let colour = match stride {
        36 | 60 => 24,
        24 => 12,
        _ => bail!("%s: vertices of %d bytes", &s.name, stride),
    };
    for v in verts.chunks_exact(stride).take(count).map(Bytes) {
        s.pos.push(v.floats(0)?);
        if colour == 24 {
            s.normal.push(v.floats(12)?);
        }
        let [blue, green, red, alpha] = v.get(colour)?;
        s.colour.push([red, green, blue, alpha]);
        s.uv.push(v.floats(colour + 4)?);
    }
    let mut p = indices.unwrap_or(b.0.len());
    for (n, texture, light, flags) in parts {
        let list: Vec<u32> = b.cut(p, 2 * n)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as u32).collect();
        if list.iter().any(|i| *i as usize >= count) {
            bail!("damaged file");
        }
        p += 2 * n;
        let of = |list: &[u32], i: i32| usize::try_from(i).ok().and_then(|i| list.get(i)).copied();
        let tris = list.chunks_exact(3).map(|t| t.try_into().unwrap()).collect();
        s.materials.push(Material { texture: of(&textures, texture), light: of(&lights, light), flags, tris });
    }
    Ok(s)
}

/// The solids of every list in the file.
pub fn read_solids(buf: &[u8]) -> Res<Vec<Solid>> {
    let (b, mut out) = (Bytes(buf), Vec::new());
    for (_, p, size) in b.chunks(0, buf.len()).filter(|c| c.0 == 0x8013_4000) {
        for (_, p, size) in b.chunks(p, p + size).filter(|c| c.0 == 0x8013_4010) {
            out.push(read_object(b, p, p + size)?);
        }
    }
    Ok(out)
}

// ---- textures ----------------------------------------------------------------------------------------------------------------

const DXT: [u32; 3] = [u32::from_le_bytes(*b"DXT1"), u32::from_le_bytes(*b"DXT3"), u32::from_le_bytes(*b"DXT5")];
/// D3D's A8R8G8B8 and X8R8G8B8.
const ARGB: [u32; 2] = [21, 22];

#[derive(Clone, Debug)]
pub struct Texture {
    pub name: String,
    pub hash: u32,
    pub width: usize,
    pub height: usize,
    format: u32,
    data: Vec<u8>,
    palette: Vec<u8>,
    /// AlphaBlendType: 0 none, 1 over by its alpha, 2 added (Speed.exe 0x40f451).
    pub blend: u8,
}
impl Texture {
    /// Its largest level; none for a format not known.
    pub fn rgba(&self) -> Option<Pic> {
        let (w, h) = (self.width, self.height);
        let argb = |c: &[u8]| [c[2], c[1], c[0], c[3]];
        let px: Vec<u8> = if DXT.contains(&self.format) {
            return self.blocks();
        } else if !self.palette.is_empty() && self.data.len() >= w * h {
            let table: Vec<[u8; 4]> = self.palette.chunks_exact(4).map(argb).collect();
            self.data[..w * h].iter().map(|i| table.get(*i as usize)).collect::<Option<Vec<_>>>()?.into_iter().flatten().copied().collect()
        } else if ARGB.contains(&self.format) && self.data.len() >= 4 * w * h {
            let whole = self.format == ARGB[1];
            self.data[..4 * w * h].chunks_exact(4).map(argb).flat_map(|c| [c[0], c[1], c[2], if whole { 255 } else { c[3] }]).collect()
        } else {
            return None;
        };
        Some(Pic::new(w, h, px))
    }
    /// S3's blocks of 4 by 4, as Pillow unpacks them.
    fn blocks(&self) -> Option<Pic> {
        let (w, h) = (self.width, self.height);
        let (across, down, one) = (w.div_ceil(4).max(1), h.div_ceil(4).max(1), self.format == DXT[0]);
        let size = if one { 8 } else { 16 };
        let data = self.data.get(..across * down * size)?;
        let mut out = Pic::plain(w, h, [0; 4]);
        for (i, b) in data.chunks_exact(size).enumerate() {
            let mut px = colours(b[size - 8..].try_into().unwrap(), !one);
            if self.format == DXT[1] {
                px.iter_mut().enumerate().for_each(|(n, p)| p[3] = (b[n / 2] >> (4 * (n & 1)) & 15) * 17);
            } else if self.format == DXT[2] {
                let (levels, bits) = (alphas(b[0], b[1]), u64::from_le_bytes(b[..8].try_into().unwrap()) >> 16);
                px.iter_mut().enumerate().for_each(|(n, p)| p[3] = levels[(bits >> (3 * n) & 7) as usize]);
            }
            for (n, p) in px.iter().enumerate() {
                let (x, y) = (i % across * 4 + n % 4, i / across * 4 + n / 4);
                if x < w && y < h {
                    out.px[(y * w + x) * 4..][..4].copy_from_slice(p);
                }
            }
        }
        Some(out)
    }
    /// The picture of a glass as one laid over what is behind it. An added one (blend 2) hides nothing: its black is clear,
    /// whatever its alpha says (most headlights' glass: black at alpha 119 to 255), its light as strong as it is bright.
    pub fn glass(&self) -> Option<Pic> {
        let p = self.rgba()?;
        if self.blend != 2 {
            return Some(p);
        }
        let byte = |x: f64| (x + 0.5).clamp(0.0, 255.0) as u8;
        Some(p.map(|[r, g, b, a]| {
            let top = r.max(g).max(b) as f64;
            let k = 255.0 / top.max(1.0);
            [byte(r as f64 * k), byte(g as f64 * k), byte(b as f64 * k), byte(a as f64 * (top / 255.0))]
        }))
    }
}
fn colours(b: [u8; 8], four: bool) -> [[u8; 4]; 16] {
    let c = [u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])];
    let wide = |c: u16| [(c >> 11) << 3 | c >> 13, (c >> 5 & 63) << 2 | c >> 9 & 3, (c & 31) << 3 | c >> 2 & 7];
    let [p, q] = c.map(wide);
    let mix = |a: u16, b: u16, by: u16| -> [u8; 4] {
        let m: [u16; 3] = std::array::from_fn(|k| (p[k] * a + q[k] * b) / by);
        [m[0] as u8, m[1] as u8, m[2] as u8, 255]
    };
    let table = if four || c[0] > c[1] {
        [mix(1, 0, 1), mix(0, 1, 1), mix(2, 1, 3), mix(1, 2, 3)]
    } else {
        [mix(1, 0, 1), mix(0, 1, 1), mix(1, 1, 2), [0; 4]]
    };
    let bits = u32::from_le_bytes(b[4..].try_into().unwrap());
    std::array::from_fn(|n| table[(bits >> (2 * n) & 3) as usize])
}
fn alphas(a: u8, b: u8) -> [u8; 8] {
    let mix = |k: u32, of: u32| (((of - k) * a as u32 + k * b as u32) / of) as u8;
    if a > b {
        [a, b, mix(1, 7), mix(2, 7), mix(3, 7), mix(4, 7), mix(5, 7), mix(6, 7)]
    } else {
        [a, b, mix(1, 5), mix(2, 5), mix(3, 5), mix(4, 5), 0, 255]
    }
}

fn read_pack(b: Bytes, at: usize, end: usize, out: &mut Table<Texture>) -> Res<()> {
    let (mut leaves, mut records, mut formats, mut base, mut packed) = (Vec::new(), Vec::new(), Vec::new(), None, FxHashMap::default());
    b.leaves(at, end, &mut leaves);
    for (id, p, size) in leaves {
        match id {
            0x33310004 => records.extend((0..size / 124).map(|i| p + 124 * i)),
            0x33310005 => formats = (0..size / 32).map(|i| b.u32(p + 32 * i + 20)).collect::<Res<_>>()?,
            0x33310003 => {
                for r in (0..size / 20).map(|i| p + 20 * i) {
                    packed.insert(b.u32(r)?, (b.at(r + 4)?, b.at(r + 8)?));
                }
            }
            0x33320002 => base = Some(p.next_multiple_of(128)),
            _ => {}
        }
    }
    let Some(base) = base else { return Ok(()) };
    for (k, r) in records.into_iter().enumerate() {
        let hash = b.u32(r + 36)?;
        let [data_at, palette_at, data_size, palette_size] = [48, 52, 56, 60].map(|o| b.at(r + o));
        let (data_at, palette_at, data_size, palette_size) = (data_at?, palette_at?, data_size?, palette_size?);
        let (data, palette) = if packed.is_empty() {
            let part = |at: usize, size: usize| if size == 0 { Ok(Vec::new()) } else { b.cut(base.saturating_add(at), size).map(<[u8]>::to_vec) };
            (part(data_at, data_size)?, part(palette_at, palette_size)?)
        } else {
            // each texture packed on its own at a place of the file: its pixels, then its palette
            let Some(&(at, size)) = packed.get(&hash) else { continue };
            let whole = unpacked(b.cut(at, size)?.to_vec())?;
            let part = |at: usize, size: usize| whole.get(at..at + size).unwrap_or_default().to_vec();
            (part(0, data_size), if palette_size == 0 { Vec::new() } else { part(palette_at.wrapping_sub(data_at), palette_size) })
        };
        let format = formats.get(k).copied().unwrap_or(0);
        let (width, height) = (b.u16(r + 68)?, b.u16(r + 70)?);
        out.put(hash, Texture { name: b.name(r + 12, 24)?, hash, width, height, format, data, palette, blend: b.cut(r + 86, 1)?[0] });
    }
    Ok(())
}
fn textures(buf: &[u8]) -> Res<Table<Texture>> {
    let (b, mut out) = (Bytes(buf), Table::default());
    for (_, p, size) in b.chunks(0, buf.len()).filter(|c| c.0 == 0xB330_0000) {
        read_pack(b, p, p + size, &mut out)?;
    }
    Ok(out)
}
/// The textures of every pack in the file.
pub fn read_textures(buf: &[u8]) -> Res<Vec<Texture>> {
    textures(buf).map(|t| t.list)
}

// ---- a car -------------------------------------------------------------------------------------------------------------------

/// The window slots (the old names of CarRenderInfo's replacement entries 9..20) and the picture each gets undamaged.
const WINDOW_SLOTS: [([u32; 6], &str); 2] = [
    ([0x7B220DDF, 0x1B0763A0, 0xE7E4EF49, 0x4CDEBFCA, 0x60F8B13C, 0x0AB88F5D], "WINDOW"),
    ([0x90E09671, 0x13EE21F2, 0xD689A31B, 0xB8F3415C, 0x2433DF4E, 0xF95D432F], "WINDOW2"),
];
/// The parts of a stock car (<CAR>_<part>_<level>). The file keeps 27 characters of a solid's name and the hash of the whole
/// of it: SUPRA_KIT00_RIGHT_SIDE_MIRR is SUPRA_KIT00_RIGHT_SIDE_MIRROR_A, ECLIPSE_KIT00_FRONT_BUMPER_ one of three.
const STOCK_PARTS: [&str; 16] = [
    "BASE", "KIT00_BODY", "KIT00_ROOF", "KIT00_TRUNK", "KIT00_HOOD", "KIT00_FRONT_BUMPER", "KIT00_REAR_BUMPER", "KIT00_SKIRT",
    "KIT00_SPOILER", "KIT00_LEFT_SIDE_MIRROR", "KIT00_RIGHT_SIDE_MIRROR", "KIT00_HEADLIGHT", "KIT00_BRAKELIGHT", "KIT00_WHEEL",
    "KIT00_EXHAUST", "KIT00_ENGINE",
];
/// Lamp pictures left in the packs that are none of the car's: another lamp's layout. By the SHA-1 of their data.
const LEFTOVER_LAMPS: [&str; 6] = [
    // several cars': headlights' DAMAGE0 of the Civic, Golf, Miata, RX7, Sentra and Skyline
    "a313f8239eacdc1872a332a79d0fab3404d050df",
    // brake lights' DAMAGE0 of the last five and the Skyline's ON
    "dc2065353b88fa830f72f27c3ca05c3364564844",
    // one car's: DAMAGE0 of the Peugeot's brake lights (three round lamps and a bar) and of its headlights
    "d614abc39a313de14a8538a980949bc3366f1c46", "9051118cd21d14c573e62338a56677282f15a277",
    // and of the RSX's headlights (a grey ramp) and the Eclipse's (empty)
    "b393e6f1b94611daf9160f1dc8e1831ae3fb1f25", "eb404792e34c740b728efc8a5bab473918c0cfec",
];
/// The markers the game hangs the exhaust on, all in one list (Speed.exe 0x56bfff): EXHAUST, LEFT_EXHAUST, RIGHT_EXHAUST and
/// three whose names are not known.
const EXHAUST_MARKERS: [u32; 6] = [0xA5B28001, 0xBCF8A18B, 0xBD7CF15E, 0xA2799C2B, 0xDF066A41, 0xF21BE91E];

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Lamp {
    Head,
    Brake,
}
impl Lamp {
    pub const BOTH: [Lamp; 2] = [Lamp::Head, Lamp::Brake];
    pub fn name(self) -> &'static str {
        match self {
            Lamp::Head => "HEADLIGHT",
            Lamp::Brake => "BRAKELIGHT",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum State {
    Off,
    On,
    Broken,
}
const SIDES: [&str; 3] = ["LEFT", "RIGHT", "CENTRE"];

/// What a material shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The car's skin slot: the paint.
    Paint,
    /// A lamp's slot.
    Slot,
    /// A lamp's glass.
    Glass,
    Texture,
    Unknown,
}

/// What the menus say of the real car. The game has none to read, its own screens fill "??? BHP @ ???? rpm" from its physics.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Specs {
    pub bhp: f64,
    pub zero_to_60: f64,
    pub top_mph: f64,
}
/// The makers' published figures, rounded, for the model and year the game names (YEAR_FULL_NAME_<CAR>).
const SPECS: [(&str, f64, f64, f64); 20] = [
    ("240SX", 155.0, 8.0, 130.0),    // 1992 Nissan 240SX
    ("350Z", 287.0, 5.4, 155.0),     // 2003 Nissan 350Z
    ("CELICA", 180.0, 7.0, 140.0),   // 2002 Toyota Celica GT-S
    ("CIVIC", 160.0, 7.3, 135.0),    // 2000 Honda Civic Si Coupe
    ("ECLIPSE", 210.0, 6.6, 140.0),  // 1999 Mitsubishi Eclipse GSX
    ("FOCUS", 130.0, 8.6, 120.0),    // Ford Focus ZX3
    ("GOLF", 115.0, 9.8, 120.0),     // 2003 Volkswagen Golf GTI 2.0L
    ("IMPREZA", 165.0, 7.4, 130.0),  // 2003 Subaru Impreza 2.5 RS
    ("INTEGRA", 195.0, 6.6, 145.0),  // 2000 Acura Integra Type-R
    ("LANCER", 120.0, 9.6, 120.0),   // 2003 Mitsubishi Lancer
    ("MIATA", 140.0, 7.9, 125.0),    // 1999 Mazda MX-5 Miata
    ("NEON", 132.0, 8.6, 120.0),     // 1999 Dodge Neon
    ("PEUGOT", 135.0, 8.4, 127.0),   // Peugeot 206
    ("RSX", 160.0, 7.6, 130.0),      // 2003 Acura RSX
    ("RX7", 255.0, 5.0, 155.0),      // 1995 Mazda RX-7
    ("S2000", 240.0, 5.5, 150.0),    // 2003 Honda S2000
    ("SENTRA", 175.0, 7.0, 130.0),   // 2004 Nissan Sentra SE-R Spec V
    ("SKYLINE", 276.0, 4.9, 155.0),  // 1999 Nissan Skyline R34 GT-R
    ("SUPRA", 320.0, 4.6, 155.0),    // 1998 Toyota Supra Turbo
    ("TIBURON", 172.0, 7.6, 135.0),  // 2003 Hyundai Tiburon GT
];

/// The car's names in one of the game's languages.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuNames {
    /// ENGLISH, FRENCH ...
    pub lang: String,
    pub full: Option<String>,
    pub short: Option<String>,
}
/// The game's number plate: a quad that faces -x, its top edge at z 0 and the rest below.
pub struct Plate {
    pub pos: Vec<V3>,
    pub uv: Vec<[f64; 2]>,
    pub tris: Vec<Tri>,
}

type Shown = (Option<Arc<Pic>>, Kind);
/// A car of the game: its stock parts, its textures, and the slots the game fills at run time filled as it fills them (the
/// paint for <CAR>_SKIN1, the lights' OFF pictures for theirs).
pub struct Car {
    pub root: PathBuf,
    pub name: String,
    pub solids: Vec<Solid>,
    textures: Table<Texture>,
    /// The pipes' tips.
    pub exhausts: Vec<V3>,
    lights: OnceLock<Table<(u32, Light)>>,
    brakes: OnceLock<Vec<Solid>>,
    shown: Mutex<FxHashMap<u32, Shown>>,
    skins: Mutex<FxHashMap<[i64; 3], Option<Arc<Pic>>>>,
}

impl Car {
    pub fn read(root: &Path, car: &str) -> Res<Car> {
        let name = car.to_uppercase();
        let mut solids = read_solids(&car_file(root, car, "GEOMETRY.BIN")?)?;
        let mut all = Table::default();
        let own = root.join("CARS").join(car).join("TEXTURES.BIN");
        for p in [own, root.join("CARS/TEXTURES.BIN"), root.join("GLOBAL/GLOBALB.BUN"), root.join("GLOBAL/INGAMEB.BUN")] {
            if p.is_file() {
                textures(&fs::read(p)?)?.list.into_iter().for_each(|t| all.add(t.hash, t));
            }
        }
        let levels = ["_A", "_B", "_C", "_D", ""];
        let whole = STOCK_PARTS.iter().flat_map(|p| levels.map(|l| format!("{name}_{p}{l}")));
        let whole: FxHashMap<u32, String> = whole.map(|n| (bhash(&n), n)).collect();
        for s in &mut solids {
            if let Some(n) = whole.get(&s.hash) {
                s.name.clone_from(n);
            }
        }
        let mut out = Car {
            root: root.into(), name, solids, textures: all, exhausts: Vec::new(), lights: OnceLock::new(), brakes: OnceLock::new(),
            shown: Mutex::default(), skins: Mutex::default(),
        };
        out.hang_exhausts();
        Ok(out)
    }

    /// The stock exhausts put where the game draws them: the model (its tip at 0, the pipe going +x) once on every exhaust
    /// marker (0x56f711), turned as the marker is. The game turns it by 90 degrees round y first (0x40ba40), the marker's
    /// axes being up, side and the way the pipe faces, as the number plate's are; a mirrored marker (the 350Z's right one)
    /// mirrors it. A car without a marker has none drawn.
    fn hang_exhausts(&mut self) {
        let frames = |s: &&Solid| s.frames.iter().filter(|f| EXHAUST_MARKERS.contains(&f.0)).map(|f| f.1).collect::<Vec<_>>();
        let at: Vec<[V3; 4]> =
            self.nearest_parts().iter().flat_map(frames).map(|f| f.map(|r| wide([r[0], r[1], r[2]]))).collect();
        self.exhausts = at.iter().map(|m| m[3]).collect();
        let prefix = format!("{}_KIT00_EXHAUST", self.name);
        for s in self.solids.iter_mut().filter(|s| s.name.to_uppercase().starts_with(&prefix) && !s.pos.is_empty()) {
            let n = s.pos.len() as u32;
            let turned = |v: &[f32; 3], m: &[V3; 4], to: V3| -> [f32; 3] {
                let v = wide(*v);
                std::array::from_fn(|k| (v[2] * m[0][k] + v[1] * m[1][k] - v[0] * m[2][k] + to[k]) as f32)
            };
            s.pos = at.iter().flat_map(|m| s.pos.iter().map(|v| turned(v, m, m[3])).collect::<Vec<_>>()).collect();
            s.normal = at.iter().flat_map(|m| s.normal.iter().map(|v| turned(v, m, [0.0; 3])).collect::<Vec<_>>()).collect();
            s.colour = s.colour.repeat(at.len());
            s.uv = s.uv.repeat(at.len());
            for m in &mut s.materials {
                let one = |(k, f): (usize, &[V3; 4])| {
                    let by = n * k as u32;
                    let mirrored = crate::vec3::dot(crate::vec3::cross(f[0], f[1]), f[2]) < 0.0;
                    m.tris.iter().map(move |t| if mirrored { [t[2], t[1], t[0]] } else { *t }.map(|i| i + by)).collect::<Vec<_>>()
                };
                m.tris = at.iter().enumerate().flat_map(one).collect();
            }
        }
    }

    /// The levels of detail the stock parts have.
    pub fn lods(&self) -> Vec<char> {
        let mut out: Vec<char> = self.stock_parts(None).iter().filter_map(|s| s.level()).collect();
        out.sort();
        out.dedup();
        out
    }
    /// The stock car's parts at a level of detail (none: at all of them): BASE and KIT00 (not the other kits, styles and
    /// decals), without the engine (under the bonnet) and the wheels.
    pub fn stock_parts(&self, lod: Option<char>) -> Vec<&Solid> {
        let mut out: Vec<&Solid> = Vec::new();
        for s in &self.solids {
            let n = s.name.to_uppercase();
            let Some(rest) = n.strip_prefix(&self.name).and_then(|r| r.strip_prefix('_')).filter(|_| !s.pos.is_empty()) else { continue };
            if !(rest.starts_with("BASE") || rest.starts_with("KIT00_")) || rest.contains("ENGINE") || rest.contains("WHEEL") {
                continue;
            }
            match s.level() {
                Some(l) if lod.is_some_and(|x| x != l) => continue,
                // a part without levels is taken once
                None if out.iter().any(|o| o.name.to_uppercase() == n) => continue,
                _ => out.push(s),
            }
        }
        out
    }
    /// The stock parts but those of the levels B, C and D.
    fn nearest_parts(&self) -> Vec<&Solid> {
        let mut out = self.stock_parts(None);
        out.retain(|s| s.level().is_none_or(|l| l == 'A'));
        out
    }
    pub fn wheel(&self, lod: char) -> Option<&Solid> {
        let (start, end) = (format!("{}_KIT00_WHEEL", self.name), format!("_{lod}"));
        self.solids.iter().find(|s| {
            let n = s.name.to_uppercase();
            n.starts_with(&start) && n.ends_with(&end) && !s.pos.is_empty()
        })
    }
    /// The stock brake (disc and caliper) of CARS/BRAKES.
    pub fn brake(&self) -> Option<&Solid> {
        let all = self.brakes.get_or_init(|| self.other_model("BRAKES").unwrap_or_default());
        all.iter().rfind(|s| s.name.eq_ignore_ascii_case("BRAKE_KIT00_A"))
    }
    fn other_model(&self, folder: &str) -> Res<Vec<Solid>> {
        read_solids(&car_file(&self.root, folder, "GEOMETRY.BIN")?)
    }
    /// CARS/PLATES, LICENSE_PLATE_STYLE01_A: one quad that the game puts on the car's REAR_LICENSE_PLATE marker; the marker's
    /// first axis is the plate's up, its second the side, its third the way the plate faces.
    pub fn plate_model(&self) -> Option<Plate> {
        let all = self.other_model("PLATES").ok()?;
        let s = all.iter().find(|s| s.name.to_uppercase().ends_with("_A") && !s.pos.is_empty() && !s.materials.is_empty())?;
        let tris = s.materials.iter().flat_map(|m| m.tris.clone()).collect();
        Some(Plate { pos: s.pos.iter().map(|p| wide(*p)).collect(), uv: s.uv.iter().map(|t| t.map(f64::from)).collect(), tris })
    }

    // ---- its pictures

    fn texture(&self, name: &str) -> Option<&Texture> {
        self.textures.get(bhash(name))
    }
    pub fn texture_name(&self, h: u32) -> Option<&str> {
        self.textures.get(h).map(|t| &t.name[..])
    }
    /// The picture a material shows and what it is: for the car's skin slot a flat colour, for a light slot its OFF picture,
    /// for a lamp's glass its OFF picture or none. The slots come first: some cars' packs hold a picture of the slot's own
    /// name too (the Golf's HEADLIGHT_GLASS_LEFT, all clear), and the game shows its OFF, ON or DAMAGE one there all the same.
    pub fn picture(&self, h: Option<u32>) -> Shown {
        let Some(h) = h else { return (None, Kind::Unknown) };
        if let Some(s) = self.shown.lock().get(&h) {
            return s.clone();
        }
        let t = self.textures.get(h);
        let off = self.slot_of(h).and_then(|(lamp, _)| self.lamp_picture(lamp, State::Off));
        let (pic, kind) = if off.is_some() {
            (off, Kind::Slot)
        } else if let Some(lamp) = self.glass_of(h) {
            // the lamp's glass (light material HEADLIGHTGLASS, BRAKELIGHTGLASS): the game fills the slot with
            // <CAR>_KIT00_<KIND>_GLASS_OFF or _ON (0x56cae0), mostly clear; the glass shows by its reflection
            let own = self.texture(&format!("{}_KIT00_{}_GLASS_OFF", self.name, lamp.name()));
            (own.or(t).and_then(Texture::glass), Kind::Glass)
        } else if let Some(t) = t {
            (t.rgba(), Kind::Texture)
        } else if (1..10).any(|k| h == bhash(&format!("{}_SKIN{k}", self.name))) {
            (Some(Pic::plain(4, 4, [140, 12, 12, 255])), Kind::Paint)
        } else {
            (None, Kind::Unknown)
        };
        self.shown.lock().entry(h).or_insert((pic.map(Arc::new), kind)).clone()
    }
    /// The picture the game puts on a window's slot (WINDOW_FRONT and the other glass names). CarRenderInfo's replacement
    /// table (built at 0x56a130) holds the window names as entries 9..20; 0x56ca70 fills their new names from 0x6f1b48 by the
    /// window's damage (0..3): entries 9..14 WINDOW, WINDOW_DAMAGE0..2, entries 15..20 WINDOW2, WINDOW2_DAMAGE0..2. The
    /// undamaged ones, from GLOBALB.
    pub fn window_picture(&self, h: u32) -> Option<Pic> {
        self.texture(window_slot(h)?)?.rgba()
    }
    /// The lamp and the side of a lamp slot.
    pub fn slot_of(&self, h: u32) -> Option<(Lamp, &'static str)> {
        let all = Lamp::BOTH.into_iter().flat_map(|l| SIDES.map(|s| (l, s)));
        all.into_iter().find(|(l, s)| h == bhash(&format!("{}_KIT00_{}_{s}", self.name, l.name())))
    }
    /// The lamp of a glass slot (the slots' names, 0x580e60: LEFT, RIGHT and CENTRE, each with a GLASS_ one; the pictures are
    /// the lamp's, the same for every side).
    fn glass_of(&self, h: u32) -> Option<Lamp> {
        Lamp::BOTH.into_iter().find(|l| SIDES.iter().any(|s| h == bhash(&format!("{}_KIT00_{}_GLASS_{s}", self.name, l.name()))))
    }
    /// The game's number plate (GLOBALB's LICENSE_PLATE, every car's).
    pub fn plate_picture(&self) -> Option<Arc<Pic>> {
        self.texture("LICENSE_PLATE")?.rgba().map(Arc::new)
    }
    /// The stock lamp's picture. Found by the hash of the whole name: the pack keeps names cut at 23 characters, and ..._OFF
    /// and ..._ON can come out the same.
    pub fn lamp_picture(&self, lamp: Lamp, state: State) -> Option<Pic> {
        let (start, ends): (_, &[&str]) = match state {
            State::Off => ("OF", &["OFF"]),
            State::On => ("ON", &["ON"]),
            State::Broken => ("DA", &["DAMAGE", "DAMAGED", "DAMAGE0", "DAM"]),
        };
        let name = format!("{}_KIT00_{}_", self.name, lamp.name());
        let cut = || self.textures.list.iter().find(|t| t.name.to_uppercase().starts_with(&format!("{name}{start}")));
        let t = ends.iter().find_map(|e| self.texture(&format!("{name}{e}"))).or_else(cut)?;
        let sum: String = sha1::Sha1::digest(&t.data).iter().map(|b| format!("{b:02x}")).collect();
        if LEFTOVER_LAMPS.contains(&&sum[..]) { None } else { t.rgba() }
    }

    fn door_lines(&self) -> Option<(&Texture, &Texture)> {
        let of = |end: &str| {
            let n = format!("{}_{end}", self.name);
            self.texture(&n).or_else(|| self.textures.list.iter().find(|t| t.name.eq_ignore_ascii_case(&n)))
        };
        Some((of("DOORLINE")?, of("DOORLINE_MASK")?))
    }
    pub fn has_skin(&self) -> bool {
        self.door_lines().is_some()
    }
    /// <CAR>_SKIN1 as the game makes it at run time (CompositeSkin): the paint, then <CAR>_DOORLINE over it where
    /// <CAR>_DOORLINE_MASK says so: a mask of 128 and above puts the door line picture's pixel, a smaller one mixes it in by
    /// mask/128 (the panel gaps). That is where the paint slot's parts get their colours: the black plastic, the grille, the
    /// trim, the reflectors and the lettering are drawn in that picture.
    pub fn skin(&self, paint: [f64; 3]) -> Option<Arc<Pic>> {
        let key = paint.map(|c| (c * 1e4).round() as i64);
        if let Some(s) = self.skins.lock().get(&key) {
            return s.clone();
        }
        let made = self.door_lines().and_then(|(lines, mask)| {
            let (p, m) = (lines.rgba()?, mask.rgba()?);
            let green: Vec<u8> = m.pixels().map(|c| c[1]).collect();
            let green = nearest_size(&green, m.w, m.h, p.w, p.h);
            let base = paint.map(|c| c * 255.0);
            let px = p.pixels().zip(green).flat_map(|(c, m)| {
                let w = m as f64 / 128.0;
                let of = |k: usize| if m >= 128 { c[k] } else { (w * c[k] as f64 + (1.0 - w) * base[k]).clamp(0.0, 255.0) as u8 };
                [of(0), of(1), of(2), 255]
            });
            Some(Arc::new(Pic::new(p.w, p.h, px.collect())))
        });
        self.skins.lock().entry(key).or_insert(made).clone()
    }

    // ---- its markers

    /// The places of the stock parts' markers of that name (LEFT_HEADLIGHT, REAR_LICENSE_PLATE, LEFT_EXHAUST ...).
    pub fn markers(&self, name: &str) -> Vec<V3> {
        let h = bhash(name);
        let mut out = Vec::new();
        for (_, f) in self.nearest_parts().iter().flat_map(|s| &s.frames).filter(|f| f.0 == h) {
            let at = wide([f[3][0], f[3][1], f[3][2]]);
            if !out.contains(&at) {
                out.push(at);
            }
        }
        out
    }
    /// The whole matrix of the first of them.
    pub fn marker_frame(&self, name: &str) -> Option<Frame> {
        let h = bhash(name);
        self.nearest_parts().iter().flat_map(|s| &s.frames).find(|f| f.0 == h).map(|f| f.1)
    }

    // ---- how it is lit

    /// The light material of that name hash; CARSKIN is not in the table, the game puts the chosen paint's in its place.
    pub fn light(&self, h: Option<u32>) -> Option<&Light> {
        self.lights.get_or_init(|| light_table(&self.root)).get(h?).map(|l| &l.1)
    }

    // ---- the car in the menus

    /// The maker as the car record has it (+192: NISSAN), or nothing.
    pub fn make(&self) -> String {
        record(&self.root, &self.name).and_then(|r| Bytes(&r).name(192, 32).ok()).unwrap_or_default().trim().to_uppercase()
    }
    pub fn specs(&self) -> Option<Specs> {
        SPECS.iter().find(|s| s.0 == self.name).map(|s| Specs { bhp: s.1, zero_to_60: s.2, top_mph: s.3 })
    }
    /// Its names in the game's own languages (LANGUAGES\<Language>.bin, keys FULL_NAME_<CAR> and CAR_NAME_<CAR>).
    pub fn menu_texts(&self) -> Vec<MenuNames> {
        let (d, keys) = (self.root.join("LANGUAGES"), [bhash(&format!("FULL_NAME_{}", self.name)), bhash(&format!("CAR_NAME_{}", self.name))]);
        let mut out = Vec::new();
        for f in names_in(&d) {
            let up = f.to_uppercase();
            let Some(lang) = up.strip_suffix(".BIN").filter(|s| !["LANGUAGE", "LABELS", "LARGEST"].iter().any(|x| s.starts_with(x))) else { continue };
            let table = fs::read(d.join(&f)).map(|b| read_language(&b)).unwrap_or_default();
            let [full, short] = keys.map(|k| table.get(&k).cloned());
            if full.is_some() || short.is_some() {
                out.push(MenuNames { lang: lang.into(), full, short });
            }
        }
        out
    }
    /// The car's name as the car select shows it, and the maker's badge: from the game's FrontEnd\FrontB
    /// (SECONDARY_LOGO_<CAR>, CARSELECT_MANUFACTURER_<MAKE>), else from a pack in scripts that has them (the PC buttons packs
    /// keep the same pictures under the same hashes).
    pub fn menu_pictures(&self) -> (Option<Pic>, Option<Pic>) {
        let want = [bhash(&format!("PC_SECONDARY_LOGO_{}", self.name)), bhash(&format!("PC_CARSELECT_MANUFACTURER_{}", self.make()))];
        let files = |d: &str, is: fn(&str) -> bool| {
            let d = self.root.join(d);
            names_in(&d).into_iter().filter(|f| is(&f.to_uppercase())).map(|f| d.join(f)).collect::<Vec<_>>()
        };
        let mut found = [None, None];
        for p in files("FRONTEND", |f| f.starts_with("FRONTB")).into_iter().chain(files("SCRIPTS", |f| f.ends_with(".TPK"))) {
            if found.iter().all(Option::is_some) {
                break;
            }
            let Ok(pack) = fs::read(p).map_err(Into::into).and_then(unpacked).and_then(|b| textures(&b)) else { continue };
            for (f, h) in found.iter_mut().zip(want).filter(|(f, _)| f.is_none()) {
                *f = pack.get(h).and_then(Texture::rgba);
            }
        }
        let [name, badge] = found;
        (name, badge)
    }
}
/// The picture's name a window slot shows undamaged.
pub fn window_slot(h: u32) -> Option<&'static str> {
    WINDOW_SLOTS.iter().find(|s| s.0.contains(&h)).map(|s| s.1)
}
/// The levels of detail of a car's stock parts; none for a folder that is no whole car. Reads its GEOMETRY.BIN only.
pub fn lods_of(root: &Path, car: &str) -> Res<Vec<char>> {
    let start = [format!("{}_BASE", car.to_uppercase()), format!("{}_KIT00_", car.to_uppercase())];
    let solids = read_solids(&car_file(root, car, "GEOMETRY.BIN")?)?;
    let mine = solids.iter().filter(|s| !s.pos.is_empty() && start.iter().any(|p| s.name.to_uppercase().starts_with(p)));
    let mut out: Vec<char> = mine.filter_map(Solid::level).collect();
    out.sort();
    out.dedup();
    Ok(out)
}

// ---- the game's own records ---------------------------------------------------------------------------------------------------

/// The game's CarTypeInfo (GLOBALB 0x34600): name +0, base model +32, geometry +64, maker +192, wheels at +288, 48 bytes each
/// (x, y, z, 0, radius, width, ...), FL FR RR RL as in HP2.
const CAR_TYPE: usize = 3216;

fn globalb(root: &Path) -> Vec<u8> {
    fs::read(root.join("GLOBAL/GLOBALB.BUN")).unwrap_or_default()
}
/// The car's record, by its name or its base model's.
fn record(root: &Path, car: &str) -> Option<Vec<u8>> {
    let buf = globalb(root);
    let b = Bytes(&buf);
    for (_, mut p, size) in b.chunks(0, buf.len()).filter(|c| c.0 == 0x34600) {
        let end = p + size;
        while p < end && buf[p] == FILLER && p % 16 != 0 {
            p += 1;
        }
        let is = |r: &&[u8]| [0, 32].iter().any(|o| Bytes(r).name(*o, 32).is_ok_and(|n| n.eq_ignore_ascii_case(car)));
        if let Some(r) = buf[p..end].chunks_exact(CAR_TYPE).find(is) {
            return Some(r.to_vec());
        }
    }
    None
}

/// {the key's hash: its text} of a language file (chunk 0x39000: +8 u32 16, u32 count, u32 table, u32 texts, both from +8; the
/// table {u32 key hash, u32 offset into the texts}).
fn read_language(buf: &[u8]) -> FxHashMap<u32, String> {
    let b = Bytes(buf);
    let read = || -> Res<FxHashMap<u32, String>> {
        if b.u32(0)? != 0x39000 {
            return Ok(FxHashMap::default());
        }
        let (count, table, texts) = (b.at(12)?, b.at(16)?, b.at(20)?);
        (0..count).map(|i| {
            let (h, o) = (b.u32(8 + table + 8 * i)?, b.at(12 + table + 8 * i)?);
            let at = 8 + texts + o;
            Ok((h, b.name(at, buf.len().saturating_sub(at))?))
        }).collect()
    };
    read().unwrap_or_default()
}

/// What its texts have no name for, or only one in capitals.
const TITLES: [(&str, &str); 2] = [("PEUGOT", "Peugeot 206"), ("IMPREZA", "Subaru Impreza 2.5 RS")];
/// (a car, its full name) in the game's English texts.
pub fn car_titles(root: &Path) -> Vec<(String, String)> {
    let Ok(b) = fs::read(root.join("LANGUAGES/ENGLISH.BIN")) else { return Vec::new() };
    let table = read_language(&b);
    let known = |c: &str| TITLES.iter().find(|t| t.0 == c).map(|t| t.1.to_string());
    let of = |c: String| {
        let said = table.get(&bhash(&format!("FULL_NAME_{c}"))).map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
        known(&c).or(said).map(|n| (c, n))
    };
    list_cars(root).into_iter().filter_map(of).collect()
}

/// The outer faces' y of the car's four wheels from its record (+28 of each wheel's). The game draws its stock wheel with the
/// outer face there (Speed.exe 0x56c250 copies it, 0x56f9b2 draws by it); +32, further out, is for a changed body (a body kit,
/// part hash 0xd01ed5c9); HP2 has none, so stock always.
pub fn wheel_faces(root: &Path, car: &str) -> Option<[f64; 4]> {
    let r = record(root, car)?;
    Some(std::array::from_fn(|k| Bytes(&r).f32(288 + 48 * k + 28).unwrap() as f64))
}
/// x, y, z, radius and width of the car's four wheels from its record.
pub fn car_wheels(root: &Path, car: &str) -> Option<[[f64; 5]; 4]> {
    let r = record(root, car)?;
    let at = |k: usize, o: usize| Bytes(&r).f32(288 + 48 * k + o).unwrap() as f64;
    Some(std::array::from_fn(|k| [0, 4, 8, 16, 20].map(|o| at(k, o))))
}

// The game's CarTypeInfo against HP2's (physics::FIELDS, 1376 bytes): the same records in the same order, the wheels 48 bytes
// each instead of 32 (+64 from the tyres on), 16 bytes more after the body (+80 from the suspension on), and a turbo table of
// 9 after the engine's torque curve (+116 from the engine braking on). Measured on the disc: the tyres (12, 1, 1, grip), the
// body (mass, box, Ixx = m(Y²+Z²)/12), the drive (TorqueSplit 0.5 on the Skyline, 0 on the Civic, 1 on the Supra; 6 and 5
// gears) and the rpm (850/8000/9000) all read as HP2's do. The stock car is the first set; the upgrades follow it.
/// From, to, moved by.
const SHIFT: [(usize, usize, usize); 7] =
    [(272, 288, 0), (416, 480, 64), (480, 496, 64), (560, 688, 80), (688, 740, 80), (740, 752, 116), (752, 804, 128)];
/// The turbo table: 9 values, added to the torque curve's (0 on the cars without one).
const BOOST: usize = 820;

/// The stock car's numbers by HP2's field names: centre of gravity, tyres, mass and size, suspension, gearbox and drive, engine
/// (its turbo table added to the torque curve), aero and controls (drag, downforce, steering, brakes, brake bias, yaw control;
/// +128: HP2's constants YawControlNFS 2.5 and MaxZMomentAcc 17 read the same in every car). The speed limiter is 0: none, as
/// HP2 reads 0 too (RigidBody::GetDerivative skips it).
pub fn car_physics(root: &Path, car: &str) -> Option<Vec<(String, f64)>> {
    use crate::physics::{FIELDS, Kind};
    let r = record(root, car)?;
    let r = Bytes(&r);
    let mut out = Vec::new();
    for f in FIELDS.iter() {
        let Some(s) = SHIFT.iter().find(|s| (s.0..s.1).contains(&f.at)) else { continue };
        let at = f.at + s.2;
        let mut v = if f.kind == Kind::Int { r.i32(at).ok()? as f64 } else { r.f32(at).ok()? as f64 };
        if let Some(i) = f.name.strip_prefix("Torque").and_then(|n| n.parse::<usize>().ok()) {
            v += r.f32(BOOST + 4 * i).ok()? as f64;
        }
        out.push((f.name.clone(), v));
    }
    Some(out)
}

/// A light material: how the game lights a strip.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub name: String,
    /// What the texture is multiplied by: the mean of the material's two ends (lit, unlit).
    pub diffuse: V3,
    /// The environment map's strength, the mean of its two ends.
    pub reflection: f64,
    /// Its floats from +48, as the game's shader takes them (u1look::material).
    pub raw: [f32; 28],
}
impl Light {
    /// Like a mirror (CHROME, the reflectors: black with a strong reflection; their picture is what shows).
    pub fn mirror(&self) -> bool {
        self.reflection >= 1.0 && self.diffuse.iter().all(|c| *c < 0.05)
    }
    /// What the game multiplies the picture by (RUBBER 0.43, INTERIOR and PLAINNOTHING black, WINDOWMASK nearly black).
    pub fn tint(&self) -> Option<V3> {
        (!self.mirror()).then_some(self.diffuse)
    }
}
/// GLOBALB's light materials (chunks 0x135200, 160 bytes: +12 name hash, +20 name, +48 floats: diffuse min scale, r, g, b, max
/// scale, r, g, b, two alphas, specular power, min and max as the diffuse, then the environment map: power, min and max as the
/// diffuse).
fn light_table(root: &Path) -> Table<(u32, Light)> {
    let (buf, mut out) = (globalb(root), Table::default());
    let b = Bytes(&buf);
    for (_, p, _) in b.chunks(0, buf.len()).filter(|c| c.0 == 0x135200 && c.2 >= 152) {
        let read = || -> Res<_> {
            let raw: [f32; 28] = b.floats(p + 48)?;
            let f = raw.map(f64::from);
            let diffuse = std::array::from_fn(|k| (f[1 + k] * f[0] + f[5 + k] * f[4]) / 2.0);
            Ok((b.u32(p + 12)?, Light { name: b.name(p + 20, 28)?, diffuse, reflection: (f[20] + f[24]) / 2.0, raw }))
        };
        if let Ok((h, l)) = read() {
            out.put(h, (h, l));
        }
    }
    out
}
/// The light materials with their names' hashes.
pub fn lights(root: &Path) -> Vec<(u32, Light)> {
    light_table(root).list
}

/// A paint part's attribute: its light material's name hash.
const PAINT_LIGHT: u32 = 0x6BA02C05;
#[derive(Clone, Debug, PartialEq)]
pub struct Paint {
    pub name: String,
    pub rgb: [f64; 3],
    /// The light material the game puts in place of the car's CARSKIN (REGPAINTRED, METPAINTBLUE, PEARL3 ...).
    pub light: Option<u32>,
}
/// The game's paints in its own order (the car part database, GLOBALB 0x80034602: 48-byte parts {u32 name offset, ..., u32 first
/// attribute at +20, u32 count at +28}, 8-byte attributes {u32 key hash, u32 value}, RED GREEN BLUE among them).
fn paint_parts(root: &Path) -> Res<Vec<Paint>> {
    let (buf, mut out) = (globalb(root), Vec::new());
    let b = Bytes(&buf);
    let Some((_, p, size)) = b.chunks(0, buf.len()).find(|c| c.0 == 0x8003_4602) else { return Ok(out) };
    let part = |id: u32| b.chunks(p, p + size).filter(|c| c.0 == id).last();
    let (Some(parts), Some(attributes), Some(texts)) = (part(0x34604), part(0x34605), part(0x34606)) else { return Ok(out) };
    for r in (0..parts.2 / 48).map(|i| parts.1 + 48 * i) {
        let (name, first, count) = (b.at(r)?, b.at(r + 20)?, b.at(r + 28)?);
        if name >= texts.2 {
            continue;
        }
        let name = b.name(texts.1 + name, texts.2 - name)?;
        if !["GLOSS_L", "METAL_L", "PEARL"].iter().any(|s| name.starts_with(s)) {
            continue;
        }
        let of: FxHashMap<u32, u32> = (first..(first + count).min(attributes.2 / 8))
            .map(|k| Ok((b.u32(attributes.1 + 8 * k)?, b.u32(attributes.1 + 8 * k + 4)?)))
            .collect::<Res<_>>()?;
        let [red, green, blue] = ["RED", "GREEN", "BLUE"].map(|n| of.get(&bhash(n)).map(|v| (v & 255) as f64 / 255.0));
        if let (Some(r), Some(g), Some(b)) = (red, green, blue) {
            out.push(Paint { name, rgb: [r, g, b], light: of.get(&PAINT_LIGHT).copied() });
        }
    }
    Ok(out)
}
/// The game's paints, gloss first.
pub fn paints(root: &Path) -> Vec<Paint> {
    let mut out = paint_parts(root).unwrap_or_default();
    out.sort_by_key(|p| (!p.name.starts_with("GLOSS"), p.name.clone()));
    out
}
/// The light material of the paint of that colour.
pub fn paint_light(root: &Path, rgb: [f64; 3]) -> Option<u32> {
    paint_parts(root).ok()?.iter().find(|p| p.rgb == rgb && p.light.is_some())?.light
}
