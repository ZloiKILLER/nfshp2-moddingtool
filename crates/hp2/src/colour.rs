//! The colours a car can be chosen in, and more of them.
//!
//! A colour of a car type is a number in the list of its record (CarTypeInfo.AvailableSkinNumbers, ten at most), a record of
//! SkinInfo (its name, the paint the police radio names, the light material, the square of the car select) and two pictures,
//! <MODEL>_SKIN<n> and the small <MODEL>_SKIN<n>B. A type and its NFS Edition show one model, so the numbers are the model's.
//!
//! The game reads only the first 128 KB of the table of CARS/TEXTURES.tex, and there is room for 15 more pictures in it. So
//! the pictures of an added colour go into GLOBALB, which the game keeps in memory whole: into a texture pack of the tool's
//! own at the end of the file, with the squares of the colours the game has no square for (GetTextureInfo looks through every
//! pack in memory). SkinInfo grows where it is, and the empty chunk after it takes up the difference, so that all that follows
//! moves by a multiple of 128 and its pixels stay at round places. Without added colours the file is what it was, to the byte.

use crate::assets::GLOBALB;
use crate::car::{self, CarType};
use crate::chunk::*;
use crate::paint::Rgb;
use crate::pic::Pic;
use crate::restore::{SKIN_INFO, skin_info};
use crate::tex::{self, Loose, PACK};
use crate::convert::lab;
use crate::{Res, bail, fault, num};
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;

/// The most colours of a car type: the list in its record is that long.
pub const MOST: usize = 10;
/// With two players on one screen the lower half of the car select shows this many (the PS2; the port shows them all).
pub const SHOWN_TO_TWO: usize = 8;
/// The Windows port's own extra paints have the numbers from here on.
const NUMBERS: std::ops::Range<i32> = 1..60;
const PACK_NAME: &str = "ADDEDCOLOURS";
const PACK_FILE: &str = "Global\\AddedColours.tpk";
const EMPTY: u32 = 0;
const ROUND: usize = 128;
const INFO: usize = 64;

// ---- how a colour is lit and named -----------------------------------------------------------------------------------------

/// How a paint shines.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Gloss {
    Plain,
    Metallic,
    Pearl,
}
use Gloss::{Metallic, Pearl, Plain};
/// The light materials the game has for paints that are no one car's. (Their names' hashes are of the capitals.)
const MATERIALS: [(&str, Gloss); 10] = [
    ("REGPAINTBLACK", Plain), ("REGPAINTBLUE", Plain), ("REGPAINTRED", Plain), ("REGPAINTYELLOW", Plain), ("REGPAINTWHITE", Plain),
    ("METPAINTBLACK", Metallic), ("METPAINTBLUE", Metallic), ("METPAINTRED", Metallic), ("METPAINTSILVER", Metallic), ("PEARL", Pearl),
];
pub fn material(light: u32) -> Option<&'static str> {
    MATERIALS.iter().find(|m| bhash(m.0) == light).map(|m| m.0)
}
impl Gloss {
    pub const ALL: [Gloss; 3] = [Plain, Metallic, Pearl];
    /// None: a light material of one car's own.
    pub fn of(light: u32) -> Option<Gloss> {
        MATERIALS.iter().find(|m| bhash(m.0) == light).map(|m| m.1)
    }
    /// The material the game's cars of a colour (SkinInfo.PaintType) that shine so have.
    fn light(self, paint: u32) -> u32 {
        bhash(match (self, paint) {
            (Plain, 1) => "REGPAINTBLACK",
            (Plain, 4 | 512 | 1024) => "REGPAINTRED",
            (Plain, 8 | 64) => "REGPAINTYELLOW",
            (Plain, 16 | 32) => "REGPAINTWHITE",
            (Plain, _) => "REGPAINTBLUE",
            (Metallic, 1) => "METPAINTBLACK",
            (Metallic, 4 | 512 | 1024) => "METPAINTRED",
            (Metallic, 8 | 16 | 32 | 64) => "METPAINTSILVER",
            (Metallic, _) => "METPAINTBLUE",
            (Pearl, _) => "PEARL",
        })
    }
}

/// SkinInfo.PaintType of a car whose colour the police do not say: "any colour". Every car they name is recorded so too, and the
/// game has it for the police cars and the traffic. (Only "a red sports car", without the model, is not: that phrase is left out.)
pub const UNSPOKEN: u32 = 1 << 13;
/// A colour the police say over the radio (racerVehicleColor_t, SkinInfo.PaintType): all of them are recorded for every car.
pub struct Spoken {
    pub name: &'static str,
    pub paint: u32,
    /// The paints of the game's cars that are called so, as they are seen (twice the picture's own numbers), and how they shine.
    like: &'static [(Rgb, Gloss)],
}
impl Spoken {
    /// The one offered.
    pub fn rgb(&self) -> Rgb {
        self.like[0].0
    }
    pub fn gloss(&self) -> Gloss {
        self.like[0].1
    }
}
/// Only the brown is on no car of the game, and the gold and the green first here are lighter than the game's: its one gold is
/// the Vanquish's grey one.
#[rustfmt::skip]
pub const RADIO: [Spoken; 13] = [
    Spoken { name: "Black", paint: 1, like: &[([16, 16, 16], Plain), ([0, 0, 0], Plain), ([32, 32, 32], Plain), ([66, 66, 64], Metallic)] },
    Spoken { name: "White", paint: 16, like: &[([230, 230, 230], Plain), ([212, 212, 212], Plain), ([254, 254, 254], Plain)] },
    Spoken { name: "Silver", paint: 32, like: &[([160, 160, 160], Metallic), ([180, 180, 180], Metallic), ([130, 130, 130], Metallic),
        ([98, 98, 98], Metallic), ([140, 140, 176], Metallic), ([148, 148, 132], Metallic), ([184, 164, 184], Metallic),
        ([196, 196, 212], Metallic), ([182, 164, 148], Metallic)] },
    Spoken { name: "Red", paint: 4, like: &[([150, 0, 28], Plain), ([130, 16, 32], Plain), ([114, 32, 16], Metallic), ([98, 0, 16], Plain),
        ([82, 16, 32], Metallic), ([220, 0, 0], Plain), ([200, 24, 24], Plain)] },
    Spoken { name: "Orange", paint: 1024, like: &[([246, 82, 16], Plain), ([220, 64, 46], Plain), ([198, 72, 20], Plain), ([254, 158, 42], Plain)] },
    Spoken { name: "Yellow", paint: 8, like: &[([254, 196, 48], Plain), ([230, 180, 20], Plain), ([196, 180, 0], Plain), ([230, 196, 60], Plain),
        ([230, 160, 0], Plain), ([254, 254, 0], Plain)] },
    Spoken { name: "Gold", paint: 64, like: &[([150, 120, 64], Metallic), ([130, 114, 98], Metallic)] },
    Spoken { name: "Brown", paint: 512, like: &[([92, 58, 32], Metallic), ([60, 36, 20], Metallic), ([139, 69, 19], Plain)] },
    Spoken { name: "Green", paint: 256, like: &[([38, 80, 24], Plain), ([16, 42, 16], Plain), ([6, 28, 8], Plain), ([0, 32, 16], Plain),
        ([32, 64, 48], Metallic), ([82, 114, 114], Metallic), ([0, 128, 0], Plain)] },
    Spoken { name: "Light Green", paint: 4096, like: &[([88, 206, 68], Plain), ([0, 254, 0], Plain)] },
    Spoken { name: "Blue", paint: 2, like: &[([16, 48, 130], Plain), ([12, 26, 98], Metallic), ([20, 32, 80], Metallic), ([32, 32, 64], Metallic),
        ([32, 64, 130], Metallic), ([32, 48, 114], Plain), ([48, 82, 98], Metallic), ([32, 48, 82], Metallic), ([48, 96, 132], Metallic),
        ([58, 54, 116], Metallic), ([0, 8, 48], Plain), ([0, 0, 254], Plain)] },
    Spoken { name: "Light Blue", paint: 2048, like: &[([82, 114, 146], Metallic), ([98, 130, 148], Metallic), ([98, 114, 134], Metallic),
        ([148, 148, 164], Metallic), ([164, 164, 196], Metallic), ([32, 172, 238], Plain)] },
    Spoken { name: "Purple", paint: 128, like: &[([86, 24, 60], Plain), ([56, 18, 46], Plain), ([128, 0, 128], Plain), ([110, 40, 200], Plain)] },
];

/// The police's word nearest to a paint, as it is seen, and how the game's cars of that paint shine.
pub fn spoken(seen: Rgb) -> (&'static Spoken, Gloss) {
    let of = |c: Rgb| lab(c.map(|x| x as f64 / 255.0));
    let want = of(seen);
    // lightness counts half (as CIE94 has it): a dark orange is an orange, not a red
    let far = |c: Rgb| {
        let is = of(c);
        num::sum(&std::array::from_fn::<f64, 3, _>(|k| ((is[k] - want[k]) * if k == 0 { 0.5 } else { 1.0 }).powi(2)))
    };
    let all = RADIO.iter().flat_map(|s| s.like.iter().map(move |l| (s, l.1, far(l.0))));
    let (s, gloss, _) = all.min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
    (s, gloss)
}

/// What SkinInfo keeps of a colour.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Label {
    pub name: String,
    /// What the radio calls it: a word of RADIO's, or UNSPOKEN.
    pub paint: u32,
    pub light: u32,
    /// The car select's square, by its hash.
    pub square: u32,
    /// What is on the square, when it is one of the tool's.
    colours: Vec<Rgb>,
}
impl Label {
    /// Of a paint: its main colours as they are seen, the largest first (two are shown). gloss: none as the game's cars have it.
    /// The radio has a word for the colours offered; any other is one's own, and the police do not name it.
    pub fn new(seen: &[Rgb], gloss: Option<Gloss>) -> Label {
        let (s, auto) = spoken(seen[0]);
        let mut colours = seen[..seen.len().min(2)].to_vec();
        colours.dedup();
        let paint = if s.rgb() == seen[0] { s.paint } else { UNSPOKEN };
        Label { name: s.name.into(), paint, light: gloss.unwrap_or(auto).light(s.paint), square: bhash(&square_name(&colours)), colours }
    }
    /// A paint of the game's own: called by the nearest word, whatever its shade.
    pub fn worded(self, seen: Rgb) -> Label {
        Label { paint: spoken(seen).0.paint, ..self }
    }
    /// The same with a name, a word and a light that are known; its square stays.
    pub fn called(self, name: &str, paint: u32, light: u32) -> Label {
        let light = if material(light).is_some() { light } else { self.light };
        Label { name: name.into(), paint, light, ..self }
    }
    /// The same that shines otherwise. seen: its first main colour, for a paint the radio has no word for.
    pub fn lit(&self, gloss: Gloss, seen: Rgb) -> Label {
        let paint = if self.paint == UNSPOKEN { spoken(seen).0.paint } else { self.paint };
        Label { light: gloss.light(paint), ..self.clone() }
    }
}
fn square_name(colours: &[Rgb]) -> String {
    let hex = |c: &Rgb| format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
    format!("SWATCH_{}", colours.iter().map(hex).collect::<Vec<_>>().join("_"))
}
/// The square of a colour, or of two, in the shapes of the game's black and of its police's.
fn square(b: &[u8], colours: &[Rgb]) -> Res<Loose> {
    let like = if colours.len() == 1 { "COLORSWATCH_BLACK" } else { "COLORSWATCH_COP" };
    let t = tex::read_textures(b).into_iter().find(|t| t.name == like && t.parent == 0).ok_or_else(|| fault!("%s: no such picture", like))?;
    let was = tex::decode(&t, b).ok_or_else(|| fault!("%s: no such picture", like))?;
    let made = was.map(|c| {
        let of = colours[if c[0] < 128 { 0 } else { colours.len() - 1 }];
        [of[0], of[1], of[2], 254]
    });
    Loose::of(b, &t).named(&square_name(colours)).drawn(&made)
}

// ---- GLOBALB's parts -------------------------------------------------------------------------------------------------------

/// The tool's own pack, always the file's last chunk.
fn own_pack(b: &[u8], all: &[Chunk]) -> Option<Chunk> {
    let named = |c: &&Chunk| c.id == PACK && tex::pack_name(b, c).is_some_and(|n| n == PACK_NAME);
    all.last().filter(named).copied()
}
fn own_pictures(b: &[u8]) -> Res<Vec<Loose>> {
    let Some(p) = own_pack(b, &all_chunks(b)?) else { return Ok(Vec::new()) };
    Ok(tex::read_textures(b).iter().filter(|t| t.rec_at > p.at).map(|t| Loose::of(b, t)).collect())
}
type Info = [u8; INFO];
fn infos(b: &[u8]) -> Res<Vec<Info>> {
    Ok(skin_info(b)?.into_iter().map(|r| b[r..r + INFO].try_into().unwrap()).collect())
}
fn key(i: &Info) -> (i32, i32) {
    (i32_at(i, 0), i32_at(i, 4))
}
fn skin_name(model: &str, number: i32) -> String {
    format!("{}_SKIN{number}", model.to_uppercase())
}

/// The file with these records of SkinInfo and these pictures in the tool's pack: of the squares there those that are used.
fn written(b: &[u8], infos: &[Info], mut pictures: Vec<Loose>) -> Res<Vec<u8>> {
    let mut all = all_chunks(b)?;
    let mut end = b.len();
    if let Some(p) = own_pack(b, &all) {
        all.pop();
        // (the empty chunk that put it at a round place)
        end = all.pop_if(|c| c.id == EMPTY && c.size < ROUND).map_or(p.at, |c| c.at);
    }
    let at = all.iter().position(|c| c.id == SKIN_INFO).ok_or_else(|| fault!("%s: no colours of cars in it", GLOBALB))?;
    let c = all[at];
    let mut out = b[..c.at].to_vec();
    let size = infos.len() * INFO;
    if size == c.size {
        out.extend_from_slice(&b[c.at..c.body()]);
        out.extend_from_slice(infos.as_flattened());
        out.extend_from_slice(&b[c.end()..end]);
    } else {
        let mut w = Writer::new(c.at);
        w.leaf(SKIN_INFO, infos.as_flattened());
        let after = all.get(at + 1).filter(|n| n.id == EMPTY).map_or(c.end(), |n| n.end());
        // what follows keeps its place in a line of 128 bytes
        w.leaf(EMPTY, &vec![0; (after % ROUND + ROUND * 2 - (w.tell() + 8) % ROUND) % ROUND]);
        out.extend(w.out);
        out.extend_from_slice(&b[after..end]);
    }
    let used: BTreeSet<u32> = infos.iter().map(|i| u32_at(i, 48)).collect();
    pictures.retain(|p| !p.name.starts_with("SWATCH_") || used.contains(&bhash(&p.name)));
    pictures.sort_by(|a, b| a.name.cmp(&b.name));
    pictures.dedup_by(|a, b| a.name == b.name);
    if !pictures.is_empty() {
        let mut w = Writer::new(out.len());
        w.leaf(EMPTY, &vec![0; (out.len() + 8).next_multiple_of(ROUND) - (out.len() + 8)]);
        let pack = tex::pack(PACK_NAME, PACK_FILE, &pictures, w.tell());
        w.raw(&pack);
        out.extend(w.out);
    }
    Ok(out)
}

fn record<'a>(all: &'a [CarType], ctype: &str) -> Res<(i32, &'a CarType)> {
    let i = all.iter().position(|r| r.name().eq_ignore_ascii_case(ctype)).ok_or_else(|| fault!("the game has no car type %s", ctype))?;
    Ok((i as i32, &all[i]))
}
fn put(i: &mut Info, l: &Label) {
    i[8..40].fill(0);
    let name = &to_latin1(&l.name)[..];
    let cut = &name[..name.len().min(31)];
    i[8..8 + cut.len()].copy_from_slice(cut);
    [l.paint, l.light, l.square].iter().enumerate().for_each(|(k, v)| put_u32(i, 40 + 4 * k, *v));
}
/// The picture of a label's square among the pack's, unless it is one of the game's.
fn with_square(b: &[u8], pictures: &mut Vec<Loose>, l: &Label) -> Res<()> {
    if !l.colours.is_empty() && !pictures.iter().any(|p| bhash(&p.name) == l.square) {
        pictures.push(square(b, &l.colours)?);
    }
    Ok(())
}

// ---- what can be done ------------------------------------------------------------------------------------------------------

/// How many more colours a car type takes: only the racing ones do (the police cars are the first two of theirs, and a race
/// loads all of the traffic's), and not the prototype's.
pub fn free(b: &[u8], ctype: &str) -> Res<usize> {
    let all = car::records(b)?;
    let r = record(&all, ctype)?.1;
    let racing = i32_at(&r.raw, 1336) == 0 && r.own.is_none();
    Ok(if racing { MOST - r.available_skins().len() } else { 0 })
}
/// The colours of one car type.
#[derive(Clone, Debug, PartialEq)]
pub struct Shelf {
    pub ctype: String,
    pub skins: Vec<i32>,
    /// How many more it takes.
    pub free: usize,
    /// Its colours are chosen in the car select.
    pub racing: bool,
}
/// The colours of each car type of a model: its own first, then its HP version's.
pub fn shelves(b: &[u8], model: &str) -> Res<Vec<Shelf>> {
    let all = car::records(b)?;
    let one = |r: &&CarType| -> Res<Shelf> {
        let skins = r.available_skins().into_iter().map(i32::from).collect();
        Ok(Shelf { ctype: r.name(), skins, free: free(b, &r.name())?, racing: i32_at(&r.raw, 1336) == 0 })
    };
    car::types_of(&all, model).iter().map(one).collect()
}
/// The first number that no colour of a model has, nor a picture. car_textures: CARS/TEXTURES.tex.
pub fn next_number(b: &[u8], car_textures: &[u8], model: &str) -> Res<i32> {
    let all = car::records(b)?;
    let mine: Vec<i32> = (0..).zip(&all).filter(|(_, r)| r.base_model().eq_ignore_ascii_case(model)).map(|r| r.0).collect();
    let mut taken: BTreeSet<i32> = infos(b)?.iter().map(key).filter(|k| mine.contains(&k.0)).map(|k| k.1).collect();
    taken.extend(mine.iter().flat_map(|i| all[*i as usize].available_skins()).map(i32::from));
    let names: Vec<String> = [b, car_textures].iter().flat_map(|b| tex::read_textures(b)).map(|t| t.name).collect();
    taken.extend(car::skins(model, &names));
    NUMBERS.into_iter().find(|n| !taken.contains(n)).ok_or_else(|| fault!("%s: no free number for one more colour", model))
}

/// One more colour of a car type.
#[derive(Clone)]
pub struct New {
    pub ctype: String,
    pub number: i32,
    pub label: Label,
    /// The large picture and the small one, of any skins of the model: they take the new names.
    pub pictures: Vec<Loose>,
}
pub fn add(b: &[u8], new: &New) -> Res<Vec<u8>> {
    let all = car::records(b)?;
    let (index, r) = record(&all, &new.ctype)?;
    if free(b, &new.ctype)? == 0 {
        if r.available_skins().len() >= MOST {
            bail!("%s has %d colours, the most the game takes", &new.ctype, MOST);
        }
        bail!("%s takes no more colours", &new.ctype);
    }
    let (mut infos, mut pictures) = (infos(b)?, own_pictures(b)?);
    let name = skin_name(&r.base_model(), new.number);
    let names: Vec<String> = pictures.iter().map(|p| p.name.clone()).collect();
    let there = infos.iter().any(|i| i32_at(i, 4) == new.number && all.get(i32_at(i, 0) as usize).is_some_and(|t| t.base_model() == r.base_model()));
    if there || names.contains(&name) || !NUMBERS.contains(&new.number) {
        bail!("%s has a colour %d", &new.ctype, new.number);
    }
    // the added ones follow the game's own, in the order of the types and numbers
    let first = infos.iter().rposition(|i| !is_added(&all, &names, i)).map_or(0, |i| i + 1);
    let mut info: Info = [0; INFO];
    put_u32(&mut info, 0, index as u32);
    put_u32(&mut info, 4, new.number as u32);
    put(&mut info, &new.label);
    infos.push(info);
    infos[first..].sort_by_key(key);
    pictures.extend(new.pictures.iter().zip(["", "B"]).map(|(p, end)| p.clone().named(&format!("{name}{end}"))));
    with_square(b, &mut pictures, &new.label)?;
    let mut b = b.to_vec();
    let n = r.available_skins().len();
    b[r.at + 1348 + n] = new.number as u8;
    b[r.at + 229] = n as u8 + 1;
    written(&b, &infos, pictures)
}
fn is_added(all: &[CarType], own: &[String], i: &Info) -> bool {
    all.get(i32_at(i, 0) as usize).is_some_and(|t| own.contains(&skin_name(&t.base_model(), i32_at(i, 4))))
}

/// The colours that were added: the car types and the numbers.
pub fn added(b: &[u8]) -> Res<Vec<(String, i32)>> {
    let (all, own) = (car::records(b)?, own_pictures(b)?.into_iter().map(|p| p.name).collect::<Vec<_>>());
    Ok(infos(b)?.iter().filter(|i| is_added(&all, &own, i)).map(|i| (all[i32_at(i, 0) as usize].name(), i32_at(i, 4))).collect())
}
/// An added colour gone, with its pictures.
pub fn remove(b: &[u8], ctype: &str, number: i32) -> Res<Vec<u8>> {
    if !added(b)?.iter().any(|a| a.0.eq_ignore_ascii_case(ctype) && a.1 == number) {
        bail!("%s: colour %d is the game's own", ctype, number);
    }
    let all = car::records(b)?;
    let (index, r) = record(&all, ctype)?;
    let (mut infos, mut pictures) = (infos(b)?, own_pictures(b)?);
    infos.retain(|i| key(i) != (index, number));
    let name = skin_name(&r.base_model(), number);
    pictures.retain(|p| p.name != name && p.name != format!("{name}B"));
    let mut list = r.available_skins();
    let n = list.len();
    list.retain(|k| *k as i32 != number);
    let mut b = b.to_vec();
    b[r.at + 229] = list.len() as u8;
    list.resize(n, 0);
    b[r.at + 1348..r.at + 1348 + n].copy_from_slice(&list.iter().map(|k| *k as u8).collect::<Vec<_>>());
    written(&b, &infos, pictures)
}
/// The file without a model's added colours.
pub fn without(b: &[u8], model: &str) -> Res<Vec<u8>> {
    let all = car::records(b)?;
    let mut b = b.to_vec();
    for (t, n) in added(&b)? {
        if record(&all, &t)?.1.base_model().eq_ignore_ascii_case(model) {
            b = remove(&b, &t, n)?;
        }
    }
    Ok(b)
}
/// The file without the squares no colour has any more.
pub fn tidy(b: &[u8]) -> Res<Vec<u8>> {
    let pictures = own_pictures(b)?;
    if pictures.is_empty() { Ok(b.to_vec()) } else { written(b, &infos(b)?, pictures) }
}

/// What the file has of each car type's colours: another value when any of them is another.
pub fn signs(b: &[u8]) -> Res<FxHashMap<String, Vec<u8>>> {
    let (all, own) = (car::records(b)?, own_pictures(b)?);
    let mut out: Vec<(String, String, Vec<u8>)> = all.iter().map(|r| (r.name(), r.base_model(), [&r.raw[229..230], &r.raw[1348..1358]].concat())).collect();
    for i in infos(b)? {
        if let Some(t) = out.get_mut(i32_at(&i, 0) as usize) {
            t.2.extend(i);
            let name = skin_name(&t.1, i32_at(&i, 4));
            own.iter().filter(|p| p.name.strip_prefix(&name[..]).is_some_and(|r| r.is_empty() || r == "B")).for_each(|p| t.2.extend(p.bytes()));
        }
    }
    Ok(out.into_iter().map(|t| (t.0, t.2)).collect())
}

/// A colour of a car type as SkinInfo has it.
pub fn label_of(b: &[u8], ctype: &str, number: i32) -> Res<Option<Label>> {
    let index = record(&car::records(b)?, ctype)?.0;
    let Some(i) = infos(b)?.into_iter().find(|i| key(i) == (index, number)) else { return Ok(None) };
    let square = u32_at(&i, 48);
    let own = own_pictures(b)?.into_iter().find(|p| bhash(&p.name) == square);
    let hex = |s: &str| Some([0, 2, 4].map(|k| u8::from_str_radix(s.get(k..k + 2)?, 16).ok())).and_then(|c| Some([c[0]?, c[1]?, c[2]?]));
    let colours = own.iter().flat_map(|p| p.name.split('_').skip(1).filter_map(hex)).collect();
    Ok(Some(Label { name: name_at(&i, 8, 32), paint: u32_at(&i, 40), light: u32_at(&i, 44), square, colours }))
}
/// Another label for a colour of a model: of every car type that has it, they show one picture. A police car or one of the
/// traffic takes only the light: the radio has no name for them, and the car select no square.
pub fn relabel(b: &[u8], model: &str, number: i32, l: &Label) -> Res<Vec<u8>> {
    let all = car::records(b)?;
    let (mut infos, mut pictures) = (infos(b)?, own_pictures(b)?);
    let mut racing = false;
    for i in infos.iter_mut().filter(|i| i32_at(*i, 4) == number) {
        let Some(t) = all.get(i32_at(i, 0) as usize).filter(|t| t.base_model().eq_ignore_ascii_case(model)) else { continue };
        if i32_at(&t.raw, 1336) == 0 && t.own.is_none() {
            put(i, l);
            racing = true;
        } else {
            put_u32(i, 44, l.light);
        }
    }
    if racing {
        with_square(b, &mut pictures, l)?;
    }
    if pictures.is_empty() {
        let mut b = b.to_vec();
        skin_info(&b)?.into_iter().zip(infos).for_each(|(at, i)| b[at..at + INFO].copy_from_slice(&i));
        return Ok(b);
    }
    written(b, &infos, pictures)
}
/// The picture of a colour's square.
pub fn square_picture(b: &[u8], hash: u32) -> Option<Pic> {
    let ts = tex::read_textures(b);
    tex::shown(ts.iter().find(|t| t.hash == hash)?, b, 0)
}

// ---- two files' colours put together ---------------------------------------------------------------------------------------

/// The colours of the tool's lifted out of a file.
#[derive(Clone, Default)]
pub struct Lifted {
    /// The file without them: made as the disc's is.
    pub plain: Vec<u8>,
    added: Vec<(New, Info)>,
    squares: Vec<Loose>,
}
impl Lifted {
    /// A file with none of them.
    pub fn none(b: &[u8]) -> Lifted {
        Lifted { plain: b.to_vec(), ..Lifted::default() }
    }
    fn get(&self, of: &New) -> Option<&(New, Info)> {
        self.added.iter().find(|a| a.0.ctype == of.ctype && a.0.number == of.number)
    }
}
/// None: there are none of them, or it is no such file.
pub fn lift(b: &[u8]) -> Option<Lifted> {
    let (all, own) = (car::records(b).ok()?, own_pictures(b).ok()?);
    if own.is_empty() {
        return None;
    }
    let (squares, _): (Vec<Loose>, Vec<Loose>) = own.iter().cloned().partition(|p| p.name.starts_with("SWATCH_"));
    let (mut plain, mut added) = (b.to_vec(), Vec::new());
    let infos = infos(b).ok()?;
    for (ctype, number) in self::added(b).ok()? {
        let (index, r) = record(&all, &ctype).ok()?;
        let name = skin_name(&r.base_model(), number);
        let pictures = own.iter().filter(|p| p.name == name || p.name == format!("{name}B")).cloned().collect();
        let info = *infos.iter().find(|i| key(i) == (index, number))?;
        added.push((New { ctype: ctype.clone(), number, label: Label::default(), pictures }, info));
        plain = remove(&plain, &ctype, number).ok()?;
    }
    // (the squares of the game's own colours that were painted: the records keep their names)
    let left = self::infos(&plain).ok()?;
    let plain = written(&plain, &left, Vec::new()).ok()?;
    Some(Lifted { plain, added, squares })
}
/// The colours of `mine` and `theirs`, both made of `base`, in one file; and those of theirs there was no room for. What one of
/// them changed or took away goes for both. A number they gave to different colours: theirs gets the next one.
pub fn lay_back(plain: Vec<u8>, base: &Lifted, mut mine: Lifted, mut theirs: Lifted) -> Res<(Vec<u8>, Vec<String>)> {
    let same = |a: Option<&(New, Info)>, b: Option<&(New, Info)>| match (a, b) {
        (Some(a), Some(b)) => a.1 == b.1 && a.0.pictures == b.0.pictures,
        (a, b) => a.is_none() && b.is_none(),
    };
    let keep = |of: &Lifted, other: &Lifted, first: bool| -> Vec<bool> {
        let one = |a: &(New, Info)| {
            let (a, b, o) = (Some(a), base.get(&a.0), other.get(&a.0));
            if same(a, o) { first } else { !same(a, b) }
        };
        of.added.iter().map(one).collect()
    };
    let (m, t) = (keep(&mine, &theirs, true), keep(&theirs, &mine, false));
    let (mut m, mut t) = (m.into_iter(), t.into_iter());
    mine.added.retain(|_| m.next().unwrap());
    theirs.added.retain(|_| t.next().unwrap());
    let (mut out, mut lost) = (plain, Vec::new());
    let mut squares = [&mine.squares[..], &theirs.squares[..]].concat();
    squares.sort_by(|a, b| a.name.cmp(&b.name));
    squares.dedup_by(|a, b| a.name == b.name);
    // (written() keeps the squares that are used by then)
    out = written(&out, &infos(&out)?, squares.clone())?;
    let named = |l: &Lifted| l.added.iter().map(|a| (a.0.pictures.first().map(|p| p.name.clone()), a.0.number)).collect::<Vec<_>>();
    let used = [named(&mine), named(&theirs)].concat();
    for (theirs_, (new, info)) in mine.added.iter().map(|a| (false, a)).chain(theirs.added.iter().map(|a| (true, a))) {
        let model = record(&car::records(&out)?, &new.ctype)?.1.base_model();
        let mut number = new.number;
        let twin = mine.added.iter().find(|a| theirs_ && a.0.number == number && a.0.pictures.first().map(|p| &p.name) == new.pictures.first().map(|p| &p.name));
        if twin.is_some() {
            let head = skin_name(&model, 0);
            let head = &head[..head.len() - 1];
            let last = used.iter().filter(|u| u.0.as_ref().is_some_and(|n| n.starts_with(head))).map(|u| u.1).max().unwrap_or(number);
            number = next_number(&out, &[], &model)?.max(last + 1);
        }
        if free(&out, &new.ctype)? == 0 {
            lost.push(format!("{} {}", new.ctype, new.number));
            continue;
        }
        let label = Label {
            name: name_at(info, 8, 32), paint: u32_at(info, 40), light: u32_at(info, 44), square: u32_at(info, 48), colours: Vec::new(),
        };
        out = add(&out, &New { ctype: new.ctype.clone(), number, label, pictures: new.pictures.clone() })?;
        let mut own = own_pictures(&out)?;
        own.extend(squares.iter().cloned());
        out = written(&out, &infos(&out)?, own)?;
    }
    Ok((out, lost))
}
