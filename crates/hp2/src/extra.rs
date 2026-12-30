//! What the PC port adds to the game's cars (Options > Extras > Extra Cars & Liveries): the NFS Editions of the BMW M5 and Z8, and
//! more colours for ten of the disc's cars.
//! The game's files have nothing of them. speed.exe carries their paints and makes each car, as the game starts, of the disc's
//! car whose model it shows; so they are read from the game's speed.exe, and there are none where it has none. So are the colours.
//!
//! Its resource ALPHA_CARS: "ALPC", how many paints, how many pictures, how many bytes come after the tables; the paints
//! (SkinInfo, 64 bytes; a car type past the disc's 64 is one of the port's); the pictures' records (TextureInfo, 164 bytes, their
//! places counted from the bytes), a paint's two at twice its place; the bytes, from the next round 128. A picture the port has
//! sharper is a resource of its own, CAR_<name>, a PNG.
//!
//! The port draws data\replace\<name>.png in the place of the picture of that name (sharp.rs): so a paint of theirs is changed.

use crate::chunk::*;
use crate::colour::Label;
use crate::history::{is_added, orig, under};
use crate::pic::Pic;
use crate::stage::{self, Bytes, Files};
use crate::tex::{self, Loose, PACK, PACK_DATA, PACK_INFO, Texture};
use crate::{Res, fault, sharp};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The program that carries them, beside data\.
pub const EXE: &str = "speed.exe";
const RESOURCE: &str = "ALPHA_CARS";
/// The disc's car types; the port's own follow them.
const DISC_CARS: i32 = 64;
const PAINT: usize = 64;
const RECORD: usize = 164;
const ROUND: usize = 128;
/// The largest resource that is read.
const MOST: usize = 64 << 20;

/// A colour the port adds.
#[derive(Clone, Debug, PartialEq)]
pub struct Colour {
    /// The car of the disc whose model it is on, in capitals.
    pub model: String,
    pub number: i32,
    pub name: String,
    /// What the police call it (SkinInfo.PaintType), and its light material.
    pub paint: u32,
    pub light: u32,
    /// Of a car of the port's own, an NFS Edition; else one more for the disc's car.
    pub edition: bool,
}
impl Colour {
    /// The label of a copy of it among the game's colours. seen: its main colours.
    pub fn label(&self, seen: &[[u8; 3]]) -> Label {
        Label::new(seen, None).called(&self.name, self.paint, self.light)
    }
    /// The names of its two pictures.
    pub fn pictures(&self) -> [String; 2] {
        ["", "B"].map(|end| format!("{}_SKIN{}{end}", self.model, self.number))
    }
}
#[derive(Default)]
pub struct Extra {
    pub colours: Vec<Colour>,
    /// Their pictures, as a texture pack.
    pub pack: Bytes,
    pub textures: Vec<Texture>,
    /// The sharper ones the port has of some.
    large: FxHashMap<String, Vec<u8>>,
}

// ---- speed.exe -------------------------------------------------------------------------------------------------------------

/// The resources of a program (RT_RCDATA) that are read by their names.
struct Exe {
    f: File,
    /// The start of the resources, with the names of all, and where they are in the file and in memory.
    head: Vec<u8>,
    at: usize,
    va: usize,
}
fn n16(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn n32(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
}
fn part(f: &mut File, at: usize, n: usize) -> Option<Vec<u8>> {
    let mut b = Vec::new();
    f.seek(SeekFrom::Start(at as u64)).ok()?;
    f.take(n as u64).read_to_end(&mut b).ok()?;
    Some(b)
}
const FOLDER: usize = 0x8000_0000;
impl Exe {
    fn open(path: &Path) -> Option<Exe> {
        let mut f = File::open(path).ok()?;
        let b = part(&mut f, 0, 4096)?;
        let pe = n32(&b, 0x3C)?;
        if b.get(..2)? != b"MZ" || b.get(pe..pe.checked_add(4)?)? != b"PE\0\0" {
            return None;
        }
        let (sections, optional) = (n16(&b, pe + 6)?, n16(&b, pe + 20)?);
        let of = pe + 24;
        let folders = of + if n16(&b, of)? == 0x20B { 112 } else { 96 };
        let va = n32(&b, folders + 2 * 8)?;
        let section = (0..sections).map(|i| of + optional + 40 * i).find(|&s| {
            n32(&b, s + 12).zip(n32(&b, s + 8)).is_some_and(|(at, size)| va != 0 && (at..at + size).contains(&va))
        })?;
        let at = n32(&b, section + 20)? + va - n32(&b, section + 12)?;
        let head = part(&mut f, at, 256 << 10)?;
        Some(Exe { f, head, at, va })
    }
    /// The entries of a folder of the resources: the name or the number, and what is there.
    fn entries(&self, folder: usize) -> Vec<(usize, usize)> {
        let h = &self.head;
        let count = n16(h, folder + 12).zip(n16(h, folder + 14)).map_or(0, |(a, b)| a + b);
        (0..count).map_while(|i| Some((n32(h, folder + 16 + 8 * i)?, n32(h, folder + 20 + 8 * i)?))).collect()
    }
    fn resource(&mut self, name: &str) -> Option<Vec<u8>> {
        const RCDATA: usize = 10;
        let inside = |to: usize| (to & FOLDER != 0).then_some(to & !FOLDER);
        let named = |id: usize| -> Option<String> {
            let at = inside(id)?;
            let letters: Option<Vec<u16>> = (0..n16(&self.head, at)?.min(256)).map(|k| n16(&self.head, at + 2 + 2 * k).map(|c| c as u16)).collect();
            String::from_utf16(&letters?).ok()
        };
        let kind = inside(self.entries(0).into_iter().find(|e| e.0 == RCDATA)?.1)?;
        let one = inside(self.entries(kind).into_iter().find(|e| named(e.0).is_some_and(|n| n.eq_ignore_ascii_case(name)))?.1)?;
        let leaf = self.entries(one).first().filter(|e| e.1 & FOLDER == 0)?.1;
        let (at, size) = (n32(&self.head, leaf)?.checked_sub(self.va)?, n32(&self.head, leaf + 4)?);
        let b = part(&mut self.f, self.at + at, size.min(MOST))?;
        (b.len() == size).then_some(b)
    }
}

// ---- the port's colours ----------------------------------------------------------------------------------------------------

/// What the resource has.
fn parse(b: &[u8]) -> Option<(Vec<Colour>, Vec<Loose>)> {
    let (paints, pictures, bytes) = (n32(b, 4)?, n32(b, 8)?, n32(b, 12)?);
    if b.get(..4)? != b"ALPC" || paints > 1000 || !(2 * paints..=10_000).contains(&pictures) {
        return None;
    }
    let infos = 16 + paints * PAINT;
    let data = (infos + pictures * RECORD).next_multiple_of(ROUND);
    if data.checked_add(bytes)? != b.len() {
        return None;
    }
    // (a pack of them, as a file of the game would have it)
    let mut w = Writer::new(0);
    w.open(PACK);
    w.leaf(PACK_INFO, &b[infos..infos + pictures * RECORD]);
    w.open(PACK_DATA);
    w.raw(&vec![0; w.tell().next_multiple_of(ROUND) - w.tell()]);
    w.raw(&b[data..]);
    w.close();
    w.close();
    let all = tex::read_textures(&w.out);
    let (mut colours, mut loose) = (Vec::new(), Vec::new());
    for i in 0..paints {
        let p = &b[16 + i * PAINT..][..PAINT];
        let (Some(t), Some(small)) = (all.get(2 * i), all.get(2 * i + 1)) else { return None };
        let Some((model, _)) = t.name.rsplit_once("_SKIN") else { continue };
        let c = Colour {
            model: model.to_uppercase(), number: i32_at(p, 4), name: name_at(p, 8, 32), paint: u32_at(p, 40), light: u32_at(p, 44),
            edition: i32_at(p, 0) >= DISC_CARS,
        };
        if c.pictures() == [t.name.to_uppercase(), small.name.to_uppercase()] && [t, small].iter().all(|t| tex::shown(t, &w.out, 0).is_some()) {
            colours.push(c);
            loose.extend([Loose::of(&w.out, t), Loose::of(&w.out, small)]);
        }
    }
    Some((colours, loose))
}

impl Extra {
    /// Nothing, when the program does not carry them.
    pub fn read(exe: &Path) -> Extra {
        let make = || {
            let mut f = Exe::open(exe)?;
            let (colours, loose) = parse(&f.resource(RESOURCE)?)?;
            let pack = tex::pack("", "", &loose, 0);
            let textures = tex::read_textures(&pack);
            let names = colours.iter().flat_map(Colour::pictures);
            let large = names.filter_map(|n| f.resource(&format!("CAR_{n}")).map(|b| (n, b))).collect();
            Some(Extra { colours, pack: Arc::new(pack), textures, large })
        };
        // (records that a spoilt file has can point anywhere)
        crate::line::guarded(|| Ok(make())).ok().flatten().unwrap_or_default()
    }
    /// The colours it adds on a model of the disc's.
    pub fn of_model(&self, model: &str) -> impl Iterator<Item = &Colour> {
        self.colours.iter().filter(move |c| c.model.eq_ignore_ascii_case(model))
    }
    pub fn numbers(&self, model: &str) -> Vec<i32> {
        self.of_model(model).map(|c| c.number).collect()
    }
    pub fn colour(&self, model: &str, number: i32) -> Option<&Colour> {
        self.of_model(model).find(|c| c.number == number)
    }
    pub fn texture(&self, name: &str) -> Option<&Texture> {
        self.textures.iter().find(|t| t.name.eq_ignore_ascii_case(name))
    }
    /// The picture of that name as the port has it by itself.
    pub fn own(&self, name: &str) -> Option<Pic> {
        let large = self.large.get(&name.to_uppercase()).and_then(|b| Pic::decode(b).ok());
        large.map(|p| p.0).or_else(|| tex::shown(self.texture(name)?, &self.pack, 0))
    }
    /// The picture of that name as the port draws it.
    pub fn picture(&self, data: &Path, name: &str) -> Option<Pic> {
        self.texture(name)?;
        sharp::read(data, name).or_else(|| self.own(name))
    }

    /// The files that make a picture that of a colour: it, and the small one the game shows from further away.
    pub fn files(&self, data: &Path, c: &Colour, p: &Pic) -> Res<Files> {
        let mut out = Files::new();
        for (i, name) in c.pictures().iter().enumerate() {
            let t = self.texture(name).ok_or_else(|| fault!("%s: no such picture", name))?;
            let k = if i == 0 { sharp::times(t, p.w, p.h) } else { 1 };
            let (w, h) = (t.width * k, t.height * k);
            let sized = if (p.w, p.h) == (w, h) { p.clone() } else { p.scaled(w, h) };
            out.push((under(data, &sharp::rel_of(name)), sized.png_bytes()?));
        }
        Ok(out)
    }
    /// What of a colour's pictures is not as it was, put back.
    pub fn back(&self, data: &Path, c: &Colour) -> Res<Files> {
        let mut out = Files::new();
        for p in c.pictures().iter().map(|n| under(data, &sharp::rel_of(n))) {
            let now = if stage::exists(&p) { Some(stage::read(&p)?) } else { None };
            let was = if orig(&p).is_file() || p.is_file() && !is_added(&p) { Some(stage::original(&p)?) } else { None };
            if now != was {
                // (an empty file that the disc never had is none: history.rs)
                out.push((p, was.map_or(Vec::new(), |b| b.to_vec())));
            }
        }
        Ok(out)
    }
}

type Known = (PathBuf, Option<(SystemTime, u64)>, Arc<Extra>);
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// What the port adds to a game: read again when its speed.exe is another.
pub fn of(data: &Path) -> Arc<Extra> {
    let Some(exe) = data.parent().map(|p| p.join(EXE)) else { return Arc::default() };
    let stamp = std::fs::metadata(&exe).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let mut known = KNOWN.lock();
    if let Some(k) = known.as_ref().filter(|k| k.0 == exe && k.1 == stamp) {
        return k.2.clone();
    }
    let e = Arc::new(if stamp.is_some() { Extra::read(&exe) } else { Extra::default() });
    *known = Some((exe, stamp, e.clone()));
    e
}
