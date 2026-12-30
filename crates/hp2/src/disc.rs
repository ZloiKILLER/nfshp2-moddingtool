//! A disc image of the game (.iso) opened in the program: unpacked into a game folder the pages read, beside the image.
//!
//! The pages read files of a folder (data\ with data\index.txt, as the port's installer lays the game out), so an image is
//! unpacked once into "<image name> (ModManager)" beside it (or a folder chosen when that one cannot be written) and opened;
//! the same image opened again opens that folder at once (data\disc.txt names the image, its size and its time). The changes
//! made go into that folder; the Disc image page makes a new image from it.
//!
//! Two layouts of the disc:
//! - the retail discs (USA, Europe v1.00 and v2.00, Asia, Korea, the Russian rebuilt one): NFSHP2\ZZDATA.BIN and its
//!   directory NFSHP2\ZDIR.BIN;
//! - the prototype of 7 March 2002 (A0.98): DATA.BIN and DIR.BIN at the root, laid out before the retail one was.
//!
//! They are unpacked as the port's installer unpacks a disc (install.cpp, install_game): data\index.txt ("<hash> <path>" in
//! the directory's order), every file under the name the game asks for it by, .LZC files (COMP) written unpacked under the
//! name of what they hold (.BUN, or .geo for a car's geometry), the plain twin of an .LZC not written a second time, and the
//! kinds of .BIN named by what they are (.tex .geo .lang .replay .nis .markers .sndbank). The program goes into data\ as
//! SLUS_203.62.
//!
//! The names: the discs keep only hashes (bStringHash). disc_names.txt has those of every file of the retail discs and of
//! A0.98. What a disc built anew adds is found by hashing what its own program and its car records can ask for
//! (files::names_from), and an engine's sound bank by the engine's name in its .MSH. A file none of them names goes by what
//! it holds, as the installer's unnamed files do. data\disc.txt says which disc the folder was made from: the pages that
//! read the retail program's tables go by it.

use crate::chunk::{bhash, latin1, to_latin1};
use crate::history::{base_name, make_parent, under, write_whole};
use crate::iso::{ARCHIVE, DIRECTORY, Image, SECTOR, directory};
use crate::{Line, Res, bail, codec, fault, files, line};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const NOTE: &str = "disc.txt";
/// The archive, its directory, the note's name of the disc.
const LAYOUTS: [(&str, &str, &str); 2] = [(ARCHIVE, DIRECTORY, "retail"), ("/DATA.BIN", "/DIR.BIN", "A0.98 prototype")];
/// PAL.TAG, the European discs' empty file: the installer leaves it out (the port draws NTSC).
pub(crate) const PAL_TAG: u32 = 0xbf0a_6606;
const REPLAY_HEAD: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0x91, 3, 0];
/// The program's place in data\.
const PROGRAM: &str = "SLUS_203.62";

fn layout(img: &Image) -> Option<(&'static str, &'static str, &'static str)> {
    LAYOUTS.into_iter().find(|l| img.find(l.0).is_some() && img.find(l.1).is_some())
}
/// Whether a file is an image of the game's disc (retail or the prototype).
pub fn is_disc(path: &Path) -> bool {
    Image::open(path).is_ok_and(|img| layout(&img).is_some())
}

// ---- the folder --------------------------------------------------------------------------------------------------------------

/// The folder an image is unpacked into: beside it.
pub fn folder_for(iso: &Path) -> PathBuf {
    let stem = iso.file_stem().unwrap_or_default().to_string_lossy();
    std::path::absolute(iso).unwrap_or_else(|_| iso.into()).with_file_name(format!("{stem} (ModManager)"))
}
/// An image by its name, size and time.
fn stamp(iso: &Path) -> Res<String> {
    let m = std::fs::metadata(iso)?;
    let time = m.modified()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs());
    Ok(format!("{} {} {time}", base_name(iso), m.len()))
}
/// Whether root holds this very image unpacked.
pub fn unpacked(iso: &Path, root: &Path) -> bool {
    let data = root.join("data");
    let (Ok(note), Ok(now)) = (std::fs::read(data.join(NOTE)), stamp(iso)) else { return false };
    // up to 0.17 the Python tool wrote the note in Latin-1, a letter it has not as "?"
    let old = String::from_utf8_lossy(&to_latin1(&now)).into_owned();
    let note = String::from_utf8_lossy(&note);
    data.join("index.txt").is_file() && [now, old].iter().any(|s| note.contains(&format!("image: {s}")))
}

// ---- the names ---------------------------------------------------------------------------------------------------------------

/// The names of disc_names.txt by their hashes.
pub(crate) fn table_names() -> FxHashMap<u32, String> {
    let lines = include_str!("disc_names.txt").lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(|l| l.split_once(' ').and_then(|(h, n)| Some((u32::from_str_radix(h, 16).ok()?, n.to_string())))).collect()
}
/// The hashes of the file that lies at rel in a game's folder, by either of its places: the one of its name, and the one made
/// of its hash, where the port's installer up to 0.20 and this program up to 0.17 put the files whose names were not known.
pub(crate) fn hashes_of(rel: &str) -> Vec<u32> {
    let (stem, end) = rel.rsplit('/').next().unwrap().rsplit_once('.').unwrap_or_default();
    let by_hash = stem.rsplit('_').next().filter(|h| h.len() == 8).and_then(|h| u32::from_str_radix(h, 16).ok());
    if let Some(h) = by_hash {
        return vec![if end.eq_ignore_ascii_case("MSH") { h.wrapping_add(6) } else { h }];   // (a bank goes by its .MSB's)
    }
    let none = FxHashSet::default();
    table_names().into_iter().filter(|(_, n)| place(&n.replace('\\', "/"), &none).0.eq_ignore_ascii_case(rel)).map(|x| x.0).collect()
}
/// Whether s is `head`, something, `tail`; what lies between them.
fn between<'a>(s: &'a str, head: &str, tail: &str) -> Option<&'a str> {
    s.strip_prefix(head)?.strip_suffix(tail)
}
fn is_geometry(rel: &str) -> bool {
    let car = |tail| between(rel, "CARS/", tail).is_some_and(|c| !c.is_empty() && !c.contains('/'));
    rel == "GLOBAL/CHARACTERSA.BIN" || car("/GEOMETRY.BIN") || car("/DASHGEOM.BIN")
}
fn is_textures(rel: &str) -> bool {
    let track = |tail| between(rel, "TRACKS/TEX", tail).is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
    ["CARS/TEXTURES.BIN", "GLOBAL/DYNTEX.BIN", "GLOBAL/HUDTEX.BIN", "GLOBAL/DRIVTEX.BIN", "FRONTEND/TSELECT.BIN"].contains(&rel)
        || track("TRACK.BIN") || track("LOCATION.BIN")
}
/// The end the installer gives a .BIN by what it is.
fn kind_of(rel: &str) -> Option<&'static str> {
    let in_folder = |f| between(rel, f, ".BIN").is_some();
    match () {
        _ if is_textures(rel) => Some(".tex"),
        _ if is_geometry(rel) => Some(".geo"),
        _ if in_folder("LANGUAGES/") => Some(".lang"),
        _ if in_folder("REPLAY/") => Some(".replay"),
        _ if in_folder("NIS/") => Some(".nis"),
        _ if in_folder("MARKERS/") => Some(".markers"),
        _ if in_folder("SOUND/SND") => Some(".sndbank"),
        _ => None,
    }
}
/// The tag a sound bank's .MSH holds at +12 (E911, EBMW...).
fn bank_tag(head: &[u8]) -> Option<String> {
    let tag = head.get(12..16)?;
    tag.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'_').then(|| latin1(tag))
}
/// Where a file nothing names goes: by what it holds.
fn unnamed_place(h: u32, heads: &FxHashMap<u32, Vec<u8>>, named: &dyn Fn(u32) -> bool) -> String {
    let head = &heads[&h][..];
    if head.starts_with(b"RIFF") {
        return format!("MOVIES/unnamed/{h:08x}.avi");
    }
    if head.starts_with(&REPLAY_HEAD) {
        let who = head[12..].split(|c| !c.is_ascii_uppercase()).find(|w| w.len() >= 3).map_or("unknown".into(), |w| latin1(w).to_lowercase());
        return format!("REPLAY/DEMO/{who}_{h:08x}.replay");
    }
    if head.starts_with(b"\x7fELF") {
        return format!("unknown/{h:08x}.elf");
    }
    // a sound bank: its .MSB at h, its .MSH at h + 6 (B and H), the .MSH a short table with the bank's tag
    let (up, down) = (h.wrapping_add(6), h.wrapping_sub(6));
    let beside = |k: u32| heads.get(&k).filter(|_| !named(k));
    if let Some(tag) = beside(up).and_then(|b| bank_tag(b)) {
        return format!("SOUND/unnamed/{tag}_{h:08x}.MSB");
    }
    if let Some(tag) = beside(down).and_then(|_| bank_tag(head)) {
        return format!("SOUND/unnamed/{tag}_{down:08x}.MSH");
    }
    format!("unknown/{h:08x}.dat")
}

// ---- unpacking ---------------------------------------------------------------------------------------------------------------

/// A file of the archive and where it goes.
#[derive(Clone, Debug)]
pub struct Entry {
    pub hash: u32,
    sector: u64,
    pub size: u64,
    pub rel: String,
    /// To be unpacked.
    packed: bool,
    /// The plain copy of an .LZC: in the index only.
    pub twin: bool,
}
/// An image read: what it holds and where all of it goes.
pub struct Plan {
    img: Image,
    archive: u64,
    kind: &'static str,
    boot: String,
    program: Vec<u8>,
    pub entries: Vec<Entry>,
    pub said: Vec<Line>,
}
impl Plan {
    pub fn read(iso: &Path) -> Res<Plan> {
        let img = Image::open(iso)?;
        let Some((archive, list, kind)) = layout(&img) else {
            bail!("%s: not the game's disc (no NFSHP2\\ZZDATA.BIN, nor DATA.BIN at its root)", iso.display().to_string());
        };
        let cnf = img.read("/SYSTEM.CNF").unwrap_or_default();
        let boot = latin1(&cnf).split_once("cdrom0:\\").map(|x| x.1.split([';', '\r', '\n']).next().unwrap().to_uppercase());
        let boot = boot.filter(|b| img.find(&format!("/{b}")).is_some()).unwrap_or(PROGRAM.into());
        let program = img.read(&format!("/{boot}"))?;
        let archive = img.find(archive).unwrap();
        let mut found = directory(&img.read(list)?);
        found.retain(|e| e.0 != PAL_TAG);
        if let Some(e) = found.iter().find(|e| e.1 * SECTOR as u64 + e.2 > archive.size) {
            bail!("%s: the file %08x lies past the archive's end", base_name(iso), e.0);
        }
        let read = |sector: u64, size: u64| img.read_at((archive.sector + sector) * SECTOR as u64, size as usize);
        let heads = found.iter().map(|e| Ok((e.0, read(e.1, e.2.min(64))?))).collect::<Res<FxHashMap<u32, Vec<u8>>>>()?;
        let mut said = Vec::new();

        // the names: the table's, those of this disc's files alone (it names .LZC files that are on no retail disc, TRACKA*, and a
        // file is another's plain copy only where that one is there); then the program's and GLOBALB's strings (the prototype's
        // car records are laid out otherwise, but their geometry paths and names are there as text)
        let hashes: FxHashSet<u32> = found.iter().map(|e| e.0).collect();
        let wanted = |h: u32| hashes.contains(&h);
        let mut names = table_names();
        names.retain(|h, _| wanted(*h));
        let globalb = found.iter().find(|e| names.get(&e.0).is_some_and(|n| n.eq_ignore_ascii_case("GLOBAL\\GLOBALB.LZC")));
        let plain = globalb.map(|e| plain(read(e.1, e.2)?)).transpose().unwrap_or_else(|e| {
            said.push(line!("car records not read (%s): names from the program only", e));
            None
        });
        let strings = [&program[..], &[0], plain.as_deref().unwrap_or_default()].concat();
        for (h, n) in files::names_from(&strings, plain.as_deref(), &wanted) {
            names.entry(h).or_insert(n);
        }
        // an engine's sound bank: its .MSH begins c0 01 00 00 with the engine's name at +12 ("ECorvetteOnGI"), and the disc
        // names it by that name's head in capitals (SOUND\ECORVETTE.MSH), its .MSB 6 below (B and H)
        for (h, _, _) in &found {
            let head = &heads[h];
            if names.contains_key(h) || head.len() < 44 || !head.starts_with(&[0xc0, 1, 0, 0]) {
                continue;
            }
            let word = latin1(head[12..44].split(|c| *c == 0).next().unwrap()).to_uppercase();
            let ends = (2..=word.len()).rev().filter(|k| word.is_char_boundary(*k));
            if let Some(bank) = ends.map(|k| format!("SOUND\\{}", &word[..k])).find(|b| bhash(&format!("{b}.MSH")) == *h) {
                names.insert(*h, format!("{bank}.MSH"));
                names.entry(h.wrapping_sub(6)).or_insert(format!("{bank}.MSB"));
            }
        }
        let known = hashes.iter().filter(|h| names.contains_key(h)).count();
        said.push(line!("%s: %d files, %d named, %d by what they hold", base_name(iso), found.len(), known, hashes.len() - known));
        let all: FxHashSet<String> = names.values().map(|n| n.replace('\\', "/").to_uppercase()).collect();
        let entries = found.iter().map(|&(hash, sector, size)| {
            let (rel, packed, twin) = match names.get(&hash) {
                None => (unnamed_place(hash, &heads, &|h| names.contains_key(&h)), false, false),
                Some(name) => place(&name.replace('\\', "/"), &all),
            };
            // (the prototype has its program in the archive as well: data\ has the disc's own there)
            let rel = if rel == PROGRAM { format!("ARCHIVE/{rel}") } else { rel };
            Entry { hash, sector, size, rel, packed, twin }
        }).collect();
        let archive = archive.sector;
        Ok(Plan { img, archive, kind, boot, program, entries, said })
    }
    /// The bytes all its files take in the archive.
    pub fn size(&self) -> u64 {
        self.entries.iter().map(|e| e.size).sum()
    }
    pub fn index(&self) -> String {
        self.entries.iter().map(|e| format!("{:08x} {}\n", e.hash, e.rel)).collect()
    }
    pub fn note(&self) -> String {
        format!("{} disc ({}), unpacked by ModManager", self.kind, self.boot)
    }
    /// Every file to be written, in any order and several at once.
    pub fn files(&self, write: &(dyn Fn(&str, &[u8]) -> Res<()> + Sync), progress: &(dyn Fn(u64, u64) + Sync)) -> Res<()> {
        let (done, total) = (AtomicU64::new(0), self.size());
        // (a file of two entries is their last one's)
        let last: FxHashMap<&str, u32> = self.entries.iter().filter(|e| !e.twin).map(|e| (&e.rel[..], e.hash)).collect();
        write(PROGRAM, &self.program)?;
        self.entries.par_iter().try_for_each(|e| {
            if !e.twin && last[&e.rel[..]] == e.hash {
                let b = self.img.read_at((self.archive + e.sector) * SECTOR as u64, e.size as usize)?;
                let b = if e.packed { plain(b).map_err(|f| fault!("%s: %s", &e.rel, f))? } else { b };
                write(&e.rel, &b)?;
            }
            progress(done.fetch_add(e.size, Ordering::Relaxed) + e.size, total);
            Ok(())
        })
    }
}
/// What a COMP container holds; anything else as it is.
fn plain(b: Vec<u8>) -> Res<Vec<u8>> {
    if !b.starts_with(b"COMP") {
        return Ok(b);
    }
    codec::comp(&b).ok_or_else(|| fault!("it cannot be unpacked, it is damaged"))
}
/// A named file's (path in data\, packed, twin).
fn place(rel: &str, all: &FxHashSet<String>) -> (String, bool, bool) {
    let name = rel.rsplit('/').next().unwrap();
    let (stem, end) = name.rfind('.').filter(|i| *i > 0).map_or((rel, ""), |i| rel.split_at(rel.len() - name.len() + i));
    let up = end.to_uppercase();
    let twin = [".BIN", ".BUN"].contains(&&up[..]) && all.contains(&format!("{}.LZC", stem.to_uppercase()));
    if up == ".LZC" || twin {
        let end = if is_geometry(&format!("{stem}.BIN")) { ".geo" } else { ".BUN" };
        return (format!("{stem}{end}"), !twin, twin);
    }
    (kind_of(rel).map_or(rel.into(), |end| format!("{stem}{end}")), false, false)
}

/// A disc image -> root\data\ as the installer lays a game out. Answers data\'s path. `progress`: bytes done, and of how many.
pub fn unpack(iso: &Path, root: &Path, log: &mut dyn FnMut(Line), progress: &(dyn Fn(u64, u64) + Sync)) -> Res<PathBuf> {
    let plan = Plan::read(iso)?;
    let data = root.join("data");
    if data.join("index.txt").is_file() && !unpacked(iso, root) {
        bail!("%s already holds a game (data\\index.txt): choose an empty folder", root.display().to_string());
    }
    plan.said.iter().for_each(|l| log(l.clone()));
    std::fs::create_dir_all(&data)?;
    // half unpacked until the end
    if data.join(NOTE).is_file() {
        std::fs::remove_file(data.join(NOTE))?;
    }
    plan.files(&|rel, b| {
        let p = under(&data, rel);
        make_parent(&p)?;
        Ok(std::fs::write(&p, b)?)
    }, progress)?;
    std::fs::write(data.join("index.txt"), plan.index())?;
    std::fs::create_dir_all(data.join("replace"))?;
    let path = std::path::absolute(iso)?;
    write_whole(&data.join(NOTE), format!("{}\nimage: {}\npath: {}\n", plan.note(), stamp(iso)?, path.display()).as_bytes())?;
    log(line!("unpacked to %s", data.display().to_string()));
    Ok(data)
}
