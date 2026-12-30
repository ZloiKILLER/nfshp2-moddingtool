//! A disc image of the game made from the installed game's data: the original image gives everything but the archive, the
//! archive (NFSHP2\ZZDATA.BIN and its directory ZDIR.BIN) is made again from data\ with every change in it. For PCSX2, OPL
//! and a burnt disc on a PS2: what lies before the archive (the system area with the PS2 logo, the volume descriptors, the
//! directories, the IOP modules) is the original's byte for byte, and both file systems (ISO9660, which the PS2 boots by,
//! and the UDF bridge) are made to follow the archive's new size.
//!
//! ZDIR: 12 bytes an entry {u32 name hash, u32 sector from the archive's start, u32 size}, in the archive's order, which is
//! data\index.txt's. Files the disc keeps compressed (.LZC, a COMP container) go in plain: the game's loader unpacks only
//! what begins with COMP and takes anything else as it is (ResourceFile::LoadResourceIfFileTransferFinished), as the
//! installer's notes have it and as the Russian disc does. Entries that name the same file share its sectors.
//!
//! The UDF of these discs is not exact (the archive's length is kept modulo 2^30 there); it is followed as it is: the moved
//! files' extents, the archive's length in the same form, the partition's length and the closing anchor.

use crate::chunk::{latin1, u16_at, u32_at};
use crate::history::{base_name, make_parent, norm, orig, rel_to, under, with};
use crate::disc::PAL_TAG;
use crate::{Line, Res, bail, fault, files, limits, line, stage, tex};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};

pub const SECTOR: usize = 2048;
const S: u64 = SECTOR as u64;
pub const ARCHIVE: &str = "/NFSHP2/ZZDATA.BIN";
pub const DIRECTORY: &str = "/NFSHP2/ZDIR.BIN";
/// Sectors of a single-layer DVD.
const DVD5: u64 = 2295104;

fn sectors(bytes: u64) -> u64 {
    bytes.div_ceil(S)
}
fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

/// A file of the image: where it lies, and where its directory record is.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub sector: u64,
    pub size: u64,
    record: (u64, usize),
}
#[derive(Default)]
struct Udf {
    /// The partition's descriptors, the main one and the reserve.
    parts: Vec<u64>,
    start: u64,
    /// The image ends with an anchor.
    closed: bool,
    /// The file entries by the sector they point at: (the entry's sector, its allocation descriptor's place in it).
    entries: BTreeMap<u64, (u64, usize)>,
}
/// An ISO9660 image read: its files and its UDF parts.
pub struct Image {
    pub path: PathBuf,
    file: File,
    pub sectors: u64,
    volume: u64,
    pub files: Vec<(String, Place)>,
    udf: Option<Udf>,
}
impl Image {
    pub fn open(path: &Path) -> Res<Image> {
        let file = File::open(path)?;
        let sectors = file.metadata()?.len() / S;
        let mut img = Image { path: path.into(), file, sectors, volume: 0, files: Vec::new(), udf: None };
        let first = img.sector(16)?;
        if first[..7] != *b"\x01CD001\x01" {
            bail!("%s is not a disc image", base_name(path));
        }
        img.volume = u32_at(&first, 80) as u64;
        let mut found = Vec::new();
        img.walk(u32_at(&first, 158) as u64, u32_at(&first, 166) as u64, "/", 0, &mut found)?;
        img.files = found;
        img.udf = img.read_udf()?;
        Ok(img)
    }
    /// Bytes of it; what lies past its end is a fault.
    pub fn read_at(&self, at: u64, size: usize) -> Res<Vec<u8>> {
        let (mut out, mut got) = (vec![0; size], 0);
        while got < size {
            match self.file.seek_read(&mut out[got..], at + got as u64)? {
                0 => bail!("%s is cut short", base_name(&self.path)),
                n => got += n,
            }
        }
        Ok(out)
    }
    /// A sector; past the end one of zeros.
    fn sector(&self, n: u64) -> Res<Vec<u8>> {
        if n < self.sectors { self.read_at(n * S, SECTOR) } else { Ok(vec![0; SECTOR]) }
    }
    pub fn find(&self, name: &str) -> Option<Place> {
        self.files.iter().find(|f| f.0 == name).map(|f| f.1)
    }
    pub fn read(&self, name: &str) -> Res<Vec<u8>> {
        let p = self.find(name).ok_or_else(|| fault!("%s has no %s", base_name(&self.path), name))?;
        self.read_at(p.sector * S, p.size as usize)
    }
    fn walk(&self, at: u64, size: u64, top: &str, deep: usize, out: &mut Vec<(String, Place)>) -> Res<()> {
        let broken = || fault!("%s: its list of files is damaged", base_name(&self.path));
        if deep > 16 || size > 1 << 24 {
            return Err(broken());
        }
        let b = self.read_at(at * S, (sectors(size) * S) as usize)?;
        let mut p = 0;
        while p < size as usize {
            let len = b[p] as usize;
            if len == 0 {
                p = (p / SECTOR + 1) * SECTOR;      // a record does not cross a sector
                continue;
            }
            let r = b.get(p..p + len).filter(|r| len > 33 && 33 + r[32] as usize <= len).ok_or_else(broken)?;
            let name = &r[33..33 + r[32] as usize];
            if !matches!(name, [0] | [1]) {
                let (sector, size) = (u32_at(r, 2) as u64, u32_at(r, 10) as u64);
                let name = format!("{top}{}", latin1(name.split(|c| *c == b';').next().unwrap()));
                if r[25] & 2 != 0 {
                    self.walk(sector, size, &format!("{name}/"), deep + 1, out)?;
                } else {
                    out.push((name.to_uppercase(), Place { sector, size, record: (at + (p / SECTOR) as u64, p % SECTOR) }));
                }
            }
            p += len;
        }
        Ok(())
    }
    fn read_udf(&self) -> Res<Option<Udf>> {
        let anchor = self.sector(256)?;
        if u16_at(&anchor, 0) != 2 {
            return Ok(None);
        }
        let mut u = Udf { closed: u16_at(&self.sector(self.sectors.saturating_sub(1))?, 0) == 2, ..Udf::default() };
        for at in [16, 24] {
            let (len, from) = (u32_at(&anchor, at) as u64, u32_at(&anchor, at + 4) as u64);
            for n in from..from + (len / S).min(1024) {
                let d = self.sector(n)?;
                if u16_at(&d, 0) == 5 {
                    u.parts.push(n);
                    u.start = u32_at(&d, 188) as u64;
                }
            }
        }
        if !u.parts.is_empty() {
            let first_file = self.files.iter().map(|f| f.1.sector).min().unwrap_or(0);
            for n in u.start..first_file.min(self.sectors) {
                let d = self.sector(n)?;
                // one short allocation descriptor
                if u16_at(&d, 0) == 261 && u32_at(&d, 172) == 8 {
                    let ad = 176 + u32_at(&d, 168) as usize;
                    if ad + 8 <= SECTOR {
                        u.entries.insert(u32_at(&d, ad + 4) as u64 + u.start, (n, ad));
                    }
                }
            }
        }
        Ok(Some(u))
    }
}

fn crc(b: &[u8]) -> u16 {
    b.iter().fold(0, |crc: u16, b| {
        (0..8).fold(crc ^ (*b as u16) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 })
    })
}
/// A UDF descriptor's tag made right again after a change: its location, CRC and checksum.
fn retag(d: &mut [u8], place: u64) {
    put32(d, 12, place as u32);
    let len = u16_at(d, 10) as usize;
    let sum = crc(&d[16..(16 + len).min(d.len())]);
    d[8..10].copy_from_slice(&sum.to_le_bytes());
    d[4] = (0..16).filter(|i| *i != 4).fold(0, |s: u8, i| s.wrapping_add(d[i]));
}

/// The archive's directory: (name hash, sector from the archive's start, size).
pub fn directory(b: &[u8]) -> Vec<(u32, u64, u64)> {
    b.chunks_exact(12).map(|e| (u32_at(e, 0), u32_at(e, 4) as u64, u32_at(e, 8) as u64)).collect()
}

/// The files of the new archive in its order; none: an empty one the game's folder has not (PAL.TAG of the European discs).
type Files = Vec<(u32, Option<PathBuf>, u64)>;
fn plan(data: &Path, img: &Image) -> Res<Files> {
    let index = files::read_index(data)?;
    let mut faults = Vec::new();
    let list = directory(&img.read(DIRECTORY)?);
    let tag = list.iter().position(|e| e.0 == PAL_TAG && e.2 == 0 && index.iter().all(|i| i.0 != PAL_TAG));
    let mut mine: Vec<u32> = index.iter().map(|e| e.0).chain(tag.map(|_| PAL_TAG)).collect();
    let mut disc: Vec<u32> = list.iter().map(|e| e.0).collect();
    disc.sort_unstable();
    mine.sort_unstable();
    if disc != mine {
        faults.push(line!("the image's archive names other files than data\\index.txt: it is not the disc the game was installed from \
                           (%d entries against %d)", disc.len(), mine.len()));
    }
    let (mut out, mut gone) = (Vec::new(), Vec::new());
    for (h, rel) in index {
        let p = under(data, &rel);
        match std::fs::metadata(&p) {
            Ok(m) if m.is_file() => out.push((h, Some(p), m.len())),
            _ if gone.contains(&rel) => {}
            _ => gone.push(rel),
        }
    }
    const SAID: usize = 10;
    faults.extend(gone.iter().take(SAID).map(|rel| line!("%s is missing from data", rel)));
    if gone.len() > SAID {
        faults.push(line!("… and %d more", gone.len() - SAID));
    }
    if !faults.is_empty() {
        bail!("%s", Line::joined(faults, "; "));
    }
    if let Some(at) = tag {
        out.insert(at, (PAL_TAG, None, 0));
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub files: usize,
    pub archive_sectors: u64,
    pub sectors: u64,
    /// More than a single-layer DVD holds.
    pub over_dvd5: bool,
}

struct Writer<'a> {
    out: BufWriter<File>,
    at: u64,
    total: u64,
    progress: &'a dyn Fn(u64, u64),
}
impl Writer<'_> {
    /// `size` bytes, and zeros up to the sector's end.
    fn take(&mut self, mut from: impl Read, size: u64, name: &str) -> Res<()> {
        let mut buf = vec![0; 1 << 22];
        let mut left = size;
        while left > 0 {
            let n = from.read(&mut buf[..left.min(1 << 22) as usize])?;
            if n == 0 {
                bail!("%s is cut short", name);
            }
            self.out.write_all(&buf[..n])?;
            left -= n as u64;
            self.at += n as u64;
            (self.progress)(self.at, self.total);
        }
        let rest = sectors(size) * S - size;
        self.at += rest;
        Ok(self.out.write_all(&vec![0; rest as usize])?)
    }
}

/// `dst`: the image `src` with its archive made from data. `progress`: bytes done, and of how many.
pub fn build(src: &Path, data: &Path, dst: &Path, log: &mut dyn FnMut(Line), progress: &dyn Fn(u64, u64)) -> Res<Report> {
    if norm(src) == norm(dst) {
        bail!("The new image must be another file than the original.");
    }
    make_parent(dst)?;
    let tmp = with(dst, ".part");
    let made = written(src, data, &tmp, log, progress).and_then(|r| {
        std::fs::rename(&tmp, dst)?;
        Ok(r)
    });
    if made.is_err() {
        _ = std::fs::remove_file(&tmp);
    }
    made
}
fn written(src: &Path, data: &Path, tmp: &Path, log: &mut dyn FnMut(Line), progress: &dyn Fn(u64, u64)) -> Res<Report> {
    let img = Image::open(src)?;
    let (Some(archive), Some(list)) = (img.find(ARCHIVE), img.find(DIRECTORY)) else {
        bail!("%s has no %s", base_name(src), if img.find(ARCHIVE).is_none() { ARCHIVE } else { DIRECTORY });
    };
    let entries = plan(data, &img)?;
    let old_end = archive.sector + sectors(archive.size);
    let mut after: Vec<&(String, Place)> = img.files.iter().filter(|f| f.1.sector >= old_end).collect();
    after.sort_by_key(|f| (f.1.sector, &f.0));
    let used = img.files.iter().map(|f| f.1.sector + sectors(f.1.size)).max().unwrap_or(0);
    let gap = img.volume.saturating_sub(used);
    // the archive's layout: each file from a new sector, the entries of one file on the same sectors
    let (mut at, mut placed, mut dir, mut order) = (0, FxHashMap::default(), Vec::new(), Vec::new());
    for (h, p, size) in &entries {
        let place = p.as_ref().map_or(at, |p| *placed.entry(norm(p)).or_insert_with(|| {
            order.push((p, *size));
            let here = at;
            at += sectors(*size);
            here
        }));
        for v in [*h, place as u32, *size as u32] {
            dir.extend(v.to_le_bytes());
        }
    }
    let new_size = at * S;
    if new_size > u32::MAX as u64 {
        bail!("the game would be %.1f GB, more than its disc can hold (4 GB)", new_size as f64 / (1u64 << 30) as f64);
    }
    if dir.len() as u64 != list.size {
        bail!("the disc's list of files would be of another size (%d instead of %d)", dir.len(), list.size);
    }
    // where the files after the archive go
    let mut pos = archive.sector + at;
    let moved: Vec<(&(String, Place), u64)> = after.into_iter().map(|f| {
        let here = pos;
        pos += sectors(f.1.size);
        (f, here)
    }).collect();
    let total = pos + gap;
    let over = if total > DVD5 { line!("; more than a single-layer DVD holds (%d)", DVD5) } else { Line::default() };
    log(line!("archive: %d files, %d sectors (was %d); the image %d sectors (was %d)%s", order.len(), at, sectors(archive.size), total,
              img.sectors, over));
    // everything before the archive as it is, then the archive, then the files that were after it
    let mut w = Writer { out: BufWriter::with_capacity(1 << 20, File::create(tmp)?), at: 0, total: total * S, progress };
    let mut old = &img.file;
    old.seek(SeekFrom::Start(0))?;
    w.take(old, archive.sector * S, &base_name(src))?;
    for (p, size) in &order {
        w.take(File::open(p)?, *size, &rel_to(p, data))?;
    }
    for (f, _) in &moved {
        old.seek(SeekFrom::Start(f.1.sector * S))?;
        w.take(old, f.1.size, &f.0)?;
    }
    w.out.write_all(&vec![0; (gap * S) as usize])?;
    // the file systems follow
    let mut out = w.out.into_inner().map_err(|e| e.into_error())?;
    let mut put = |sector: u64, at: usize, b: &[u8]| -> Res<()> {
        out.seek(SeekFrom::Start(sector * S + at as u64))?;
        Ok(out.write_all(b)?)
    };
    let both = |v: u64| [(v as u32).to_le_bytes(), (v as u32).to_be_bytes()].concat();
    put(list.sector, 0, &dir)?;
    put(archive.record.0, archive.record.1 + 10, &both(new_size))?;
    for (f, to) in &moved {
        put(f.1.record.0, f.1.record.1 + 2, &both(*to))?;
    }
    put(16, 80, &both(total))?;
    if let Some(u) = &img.udf {
        for n in &u.parts {
            let mut d = img.sector(*n)?;
            put32(&mut d, 192, (total - u.start - 1) as u32);
            retag(&mut d, *n);
            put(*n, 0, &d)?;
        }
        for (target, (n, ad)) in &u.entries {
            let mut d = img.sector(*n)?;
            if *target == archive.sector {
                put64(&mut d, 56, new_size);
                let flags = u32_at(&d, *ad) & 0xC000_0000;
                put32(&mut d, *ad, flags | (new_size as u32 & 0x3FFF_FFFF));
                put64(&mut d, 64, at);      // the blocks recorded
            } else {
                // (an empty file may share another's sector: the first of the image's list has it)
                let first = img.files.iter().find(|f| f.1.sector == *target);
                let Some((_, to)) = moved.iter().find(|m| first.is_some_and(|f| f.0 == m.0.0)) else { continue };
                put32(&mut d, *ad + 4, (to - u.start) as u32);
            }
            retag(&mut d, n - u.start);     // a file entry's place counts from the partition
            put(*n, 0, &d)?;
        }
        // the closing anchor at the new end (the old one is not copied: only what lay before the archive is)
        if u.closed {
            let mut d = img.sector(256)?;
            retag(&mut d, total - 1);
            put(total - 1, 0, &d)?;
        }
    }
    out.sync_all()?;
    Ok(Report { files: order.len(), archive_sectors: at, sectors: total, over_dvd5: total > DVD5 })
}

/// The new image read back as the installer reads one: every archive entry's bytes against data. Answers how many differ.
pub fn check(dst: &Path, data: &Path, log: &mut dyn FnMut(Line), progress: &dyn Fn(u64, u64)) -> Res<usize> {
    let img = Image::open(dst)?;
    let archive = img.find(ARCHIVE).ok_or_else(|| fault!("%s has no %s", base_name(dst), ARCHIVE))?;
    let entries = directory(&img.read(DIRECTORY)?);
    let index: FxHashMap<u32, String> = files::read_index(data)?.into_iter().collect();
    let (total, mut done, mut bad) = (entries.iter().map(|e| e.2).sum(), 0, 0);
    let mut seen = FxHashMap::default();
    for (h, at, size) in &entries {
        let same = match (index.get(h), seen.get(&(*h, *at, *size))) {
            (_, Some(known)) => *known,
            (None, _) => *h == PAL_TAG && *size == 0,
            (Some(rel), _) => same_bytes(&img, (archive.sector + at) * S, *size, &under(data, rel))?,
        };
        seen.insert((*h, *at, *size), same);
        if !same {
            bad += 1;
            if bad <= 5 {
                log(line!("differs: %08x %s", *h, index.get(h).map_or("?", |r| r)).bad());
            }
        }
        done += size;
        progress(done, total);
    }
    let mut boot: Vec<&str> = img.files.iter().map(|f| &f.0[..]).filter(|n| !n.starts_with("/NFSHP2/")).collect();
    boot.sort_unstable();
    log(line!("read back: %d archive entries, %d differ; boot files %s", entries.len(), bad, boot.join(", ")));
    Ok(bad)
}
fn same_bytes(img: &Image, at: u64, size: u64, file: &Path) -> Res<bool> {
    let mut f = match File::open(file) {
        Ok(f) if f.metadata()?.len() == size => f,
        _ => return Ok(false),
    };
    let (mut buf, mut done) = (vec![0; 1 << 22], 0);
    while done < size {
        let n = (size - done).min(1 << 22) as usize;
        f.read_exact(&mut buf[..n])?;
        if img.read_at(at + done, n)? != buf[..n] {
            return Ok(false);
        }
        done += n as u64;
    }
    Ok(true)
}

/// What the port takes and a PS2 may not: pictures wider or taller than the GS's 1024, and pictures of another size.
pub fn ps2_warnings(data: &Path) -> Res<Vec<Line>> {
    let mut out = Vec::new();
    for p in limits::texture_files(data) {
        if !orig(&p).is_file() {
            continue;       // the disc's own file: as the PS2 has it
        }
        let (now, disc) = (stage::read_disk(&p)?, stage::original(&p)?);
        let rel = rel_to(&p, data);
        let disc: FxHashMap<u32, (usize, usize, u8)> = tex::read_textures(&disc).iter().map(|t| (t.hash, (t.width, t.height, t.bpp))).collect();
        let mut said = FxHashSet::default();
        for t in tex::read_textures(&now) {
            if t.width.max(t.height) > limits::GS_SIDE {
                out.push(line!("%s: %s is %dx%d; a PS2 draws at most %d a side", &rel, &t.name, t.width, t.height, limits::GS_SIDE));
            } else if let Some(d) = disc.get(&t.hash).filter(|d| t.parent == 0 && **d != (t.width, t.height, t.bpp)) && said.insert(t.hash) {
                out.push(line!("%s: %s is %dx%d %d-bit (the disc's %dx%d %d-bit): textures of a new size are not recommended on a disc for a \
                                PS2 yet", &rel, &t.name, t.width, t.height, t.bpp, d.0, d.1, d.2));
            }
        }
    }
    Ok(out)
}
