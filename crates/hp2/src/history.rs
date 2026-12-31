//! What the tool changed in the game, the versions before each write, and mods as one file.
//!
//! Every game file the tool changes keeps the disc's copy beside it (<file>.orig) the first time. Each later write also
//! keeps the version it replaces, in <game>\modsuite\history\<the file's path under data>\<time>, the newest KEEP of them;
//! restoring the disc's keeps the version it replaces too. So any write can be taken back.
//!
//! A mod package (.hp2mod) is a zip: manifest.json (name, author, version, description, and per file its path under data,
//! size, SHA-1, and the SHA-1 of the disc's copy it was made over) and the files whole under files/. Installing one keeps,
//! per file, the version it replaces in <game>\modsuite\mods\<id>\before, so removing it puts those back. The installed
//! packages are listed in <game>\modsuite\mods.json. All of it is the Python tool's (0.16 and later): both go on from
//! what the other did.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf, absolute};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::line::Kind;
use crate::merge::{Merged, Wins, merge};
use crate::{Fault, Line, Res, bail, fault, line};

/// Versions kept per file.
pub const KEEP: usize = 5;
/// The package format.
const FORMAT: i64 = 1;
pub const EXT: &str = "hp2mod";

// ---- places ------------------------------------------------------------------------------------------------------------

/// The path of a file of the game: `rel` is under data, with /.
pub fn under(data: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(data.to_path_buf(), |p, s| p.join(s))
}

/// p with more letters at its end.
pub fn with(p: &Path, end: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(end);
    s.into()
}
pub fn orig(p: &Path) -> PathBuf {
    with(p, ".orig")
}
pub fn base_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
fn full(p: &Path) -> PathBuf {
    absolute(p).unwrap_or_else(|_| p.to_path_buf())
}
/// A path in the letters two spellings of it share.
pub fn norm(p: &Path) -> String {
    full(p).to_string_lossy().to_lowercase()
}

/// (data folder, path under it with /) of a game file, or (its folder, its name) when no data folder holds it.
pub fn data_of(path: &Path) -> (PathBuf, String) {
    let p = full(path);
    let parts: Vec<String> = p.iter().map(|s| s.to_string_lossy().into_owned()).collect();
    match (0..parts.len().saturating_sub(1)).rev().find(|&i| parts[i].eq_ignore_ascii_case("data")) {
        Some(i) => (p.iter().take(i + 1).collect(), parts[i + 1..].join("/")),
        None => (p.parent().map(Path::to_path_buf).unwrap_or_default(), base_name(&p)),
    }
}

/// The tool's own folder in the install: <game>\modsuite (beside data, never in it).
pub fn base_of(data: &Path) -> PathBuf {
    let data = full(data);
    match data.parent() {
        Some(up) if base_name(&data).eq_ignore_ascii_case("data") => up.join("modsuite"),
        _ => data.join("modsuite"),
    }
}
fn history_of(path: &Path) -> PathBuf {
    let (data, rel) = data_of(path);
    under(&base_of(&data).join("history"), &rel)
}

/// Every file below a folder.
pub fn walk(dir: &Path) -> Vec<PathBuf> {
    let (mut out, mut dirs) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(e.path()),
                Ok(_) => out.push(e.path()),
                Err(_) => {}
            }
        }
    }
    out
}
/// The path under `top`, with /.
pub fn rel_to(p: &Path, top: &Path) -> String {
    let r = p.strip_prefix(top).unwrap_or(p);
    r.iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join("/")
}
pub fn folder_size(d: &Path) -> u64 {
    walk(d).iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum()
}

fn hash(mut from: impl Read) -> io::Result<String> {
    let (mut h, mut buf) = (Sha1::new(), vec![0; 1 << 20]);
    loop {
        match from.read(&mut buf)? {
            0 => return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => h.update(&buf[..n]),
        }
    }
}
pub fn sha1(path: &Path) -> Res<String> {
    Ok(hash(fs::File::open(path)?)?)
}

fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}
fn now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// When a file was written, "2026-12-25 22:53" by the clock here.
pub fn written(path: &Path) -> Option<String> {
    let at: chrono::DateTime<chrono::Local> = path.metadata().ok()?.modified().ok()?.into();
    Some(at.format("%Y-%m-%d %H:%M").to_string())
}

/// A copy made under another name and renamed when it is whole: one cut short is never taken for the file.
fn copy(src: &Path, dst: &Path) -> io::Result<()> {
    let tmp = with(dst, ".part");
    let made = fs::copy(src, &tmp).and_then(|n| {
        if n != src.metadata()?.len() || n != tmp.metadata()?.len() {
            return Err(io::Error::other(format!("{}: the copy came out short", src.display())));
        }
        fs::rename(&tmp, dst)
    });
    if made.is_err() {
        forget(&tmp);
    }
    made
}
fn forget(p: &Path) {
    let _ = fs::remove_file(p);
}
pub(crate) fn make_parent(p: &Path) -> io::Result<()> {
    p.parent().map_or(Ok(()), fs::create_dir_all)
}
/// A small file of the tool's own, written whole.
pub fn write_whole(p: &Path, b: &[u8]) -> io::Result<()> {
    make_parent(p)?;
    let tmp = with(p, ".new");
    fs::write(&tmp, b).and_then(|()| fs::rename(&tmp, p)).inspect_err(|_| forget(&tmp))
}
/// JSON as Python's indent=1 lays it.
pub fn json_text(v: &impl Serialize) -> Vec<u8> {
    let mut out = Vec::new();
    let f = serde_json::ser::PrettyFormatter::with_indent(b" ");
    v.serialize(&mut serde_json::Serializer::with_formatter(&mut out, f)).expect("plain values");
    out
}

/// Keeps the file as it is now among its versions (before a write or a restore). The disc's version needs none: <file>.orig
/// is it (`added`: a file the disc never had). Answers the kept copy's path.
fn snapshot(path: &Path, why: &str, added: bool) -> io::Result<Option<PathBuf>> {
    if !path.is_file() || !(added || orig(path).exists()) {
        return Ok(None);
    }
    let d = history_of(path);
    fs::create_dir_all(&d)?;
    let name = format!("{}_{why}", stamp());
    let dst = std::iter::once(d.join(&name)).chain((2..).map(|k| d.join(format!("{name}_{k:02}")))).find(|p| !p.exists());
    let dst = dst.expect("a free name");
    copy(path, &dst)?;
    Ok(Some(dst))
}
fn trim(path: &Path) {
    versions(path).iter().skip(KEEP).for_each(|v| forget(&v.path));
}

/// An earlier version of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// "2026-12-25 22:53:07".
    pub when: String,
    pub path: PathBuf,
    /// write, restore, mod or unmod.
    pub why: String,
}

/// A file's earlier versions, newest first.
pub fn versions(path: &Path) -> Vec<Version> {
    let mut names: Vec<String> =
        fs::read_dir(history_of(path)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
    names.sort_by(|a, b| b.cmp(a));
    let d = history_of(path);
    names.into_iter().filter_map(|f| version_of(&f).map(|(when, why)| Version { when, why, path: d.join(&f) })).collect()
}
/// 2026-12-25_22-53-07_write, with _02 and so on for more of one second.
fn version_of(f: &str) -> Option<(String, String)> {
    let mut p = f.split('_');
    let (day, time, why) = (p.next()?, p.next()?, p.next()?);
    let digits = |s: &str, lens: &[usize]| {
        let v: Vec<&str> = s.split('-').collect();
        v.len() == lens.len() && v.iter().zip(lens).all(|(x, n)| x.len() == *n && x.bytes().all(|c| c.is_ascii_digit()))
    };
    let more = p.next().is_none_or(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())) && p.next().is_none();
    let word = !why.is_empty() && why.bytes().all(|c| c.is_ascii_lowercase());
    (digits(day, &[4, 2, 2]) && digits(time, &[2, 2, 2]) && word && more)
        .then(|| (format!("{day} {}", time.replace('-', ":")), why.to_string()))
}

// ---- files the disc never had ------------------------------------------------------------------------------------------

fn added_list(data: &Path) -> PathBuf {
    base_of(data).join("added.json")
}
fn noted(data: &Path) -> BTreeSet<String> {
    fs::read(added_list(data)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The files (paths under data) the tool put into the game that the disc did not have (a converted car's engine bank, a
/// package's new files): the ones it noted, and the ones data\index.txt lists and its original does not.
pub fn added_files(data: &Path) -> BTreeSet<String> {
    let mut out = noted(data);
    let idx = data.join("index.txt");
    let names = |p: &Path| -> Option<HashSet<String>> {
        let text = crate::chunk::latin1(&fs::read(p).ok()?);
        Some(text.lines().filter_map(|l| l.split_once(' ').map(|x| x.1.to_string())).collect())
    };
    if let Some((now, disc)) = names(&orig(&idx)).and_then(|disc| Some((names(&idx)?, disc))) {
        out.extend(now.difference(&disc).cloned());
    }
    out.retain(|rel| under(data, rel).is_file());
    out
}
fn upper(names: BTreeSet<String>) -> HashSet<String> {
    names.iter().map(|r| r.to_uppercase()).collect()
}
pub fn is_added(path: &Path) -> bool {
    let (data, rel) = data_of(path);
    upper(added_files(&data)).contains(&rel.to_uppercase())
}
fn note_added(data: &Path, add: &[String], drop: &[String]) -> io::Result<()> {
    let was = noted(data);
    let mut new = was.clone();
    new.extend(add.iter().cloned());
    drop.iter().for_each(|d| {
        new.remove(d);
    });
    if new == was { Ok(()) } else { write_whole(&added_list(data), &json_text(&new)) }
}

// ---- several files as one change ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    /// Its new version (tmp) takes its place.
    Put,
    /// Its original comes back.
    Disc,
    /// It goes.
    Drop,
}

/// One file of a change.
struct Op {
    what: What,
    path: PathBuf,
    tmp: Option<PathBuf>,
    why: &'static str,
    had: bool,
    added: bool,
    kept: Option<PathBuf>,
    made_orig: bool,
    done: bool,
}

impl Op {
    fn new(what: What, path: &Path, tmp: Option<PathBuf>, why: &'static str) -> Op {
        let path = full(path);
        let had = path.is_file();
        let added = had && is_added(&path);
        let what = if what == What::Disc && added { What::Drop } else { what };
        Op { what, path, tmp, why, had, added, kept: None, made_orig: false, done: false }
    }

    fn apply(&mut self) -> io::Result<()> {
        let (p, disc) = (&self.path, orig(&self.path));
        if self.had {
            if self.what == What::Put && !self.added && !disc.exists() {
                copy(p, &disc)?;
                self.made_orig = true;
            } else {
                self.kept = snapshot(p, self.why, self.added)?;
            }
        }
        match self.what {
            What::Put => fs::rename(self.tmp.as_ref().expect("a new version"), p)?,
            What::Disc => fs::rename(&disc, p)?,
            What::Drop if self.had => {
                fs::remove_file(p)?;
                forget(&disc); // an older tool kept an "original" of a file it had added itself
            }
            What::Drop => {}
        }
        self.done = true;
        Ok(())
    }

    fn undo(&mut self) {
        let (p, disc) = (&self.path, orig(&self.path));
        if self.done {
            if self.what == What::Disc {
                let _ = fs::rename(p, &disc);
            }
            if self.what == What::Put && !self.had {
                forget(p);
            } else if self.made_orig {
                let _ = fs::rename(&disc, p);
            } else if let Some(k) = &self.kept {
                let _ = copy(k, p);
            }
        } else if self.made_orig {
            forget(&disc);
        }
        if let Some(k) = &self.kept {
            forget(k);
        }
    }
}

/// An error of Windows in words a player can act on.
fn why_not(e: io::Error, path: &Path) -> Fault {
    let (name, code) = (base_name(path), e.raw_os_error().unwrap_or(0));
    let f = match code {
        5 | 19 | 32 | 33 => fault!("%s can't be written: close the game and other programs that use it, or allow writing to \
                                    its folder. Nothing was changed.", name),
        39 | 112 => fault!("Not enough room on the disk for %s. Nothing was changed.", name),
        _ => return e.into(),
    };
    f.of(Kind::Io(code))
}

/// Room left on the disk that holds a path.
pub fn free_space(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = full(p).as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut())
    };
    (ok != 0).then_some(free)
}

/// The changes together: when one of them fails, those already made go back, and the game stays as it was.
fn commit(ops: &mut [Op]) -> Res<()> {
    let done = try_commit(ops);
    if done.is_err() {
        ops.iter_mut().rev().for_each(Op::undo);
    }
    ops.iter().filter_map(|o| o.tmp.as_deref()).for_each(forget);
    done?;
    let places: Vec<(PathBuf, String)> = ops.iter().map(|o| data_of(&o.path)).collect();
    for data in places.iter().map(|p| &p.0).collect::<HashSet<_>>() {
        let of = |pick: &dyn Fn(&Op) -> bool| -> Vec<String> {
            ops.iter().zip(&places).filter(|(o, p)| p.0 == *data && pick(o)).map(|(_, p)| p.1.clone()).collect()
        };
        note_added(data, &of(&|o| o.what == What::Put && !o.had), &of(&|o| o.what == What::Drop))?;
    }
    ops.iter().for_each(|o| trim(&o.path));
    Ok(())
}
fn try_commit(ops: &mut [Op]) -> Res<()> {
    let need: u64 = ops.iter().filter(|o| o.had && o.what != What::Disc).filter_map(|o| o.path.metadata().ok()).map(|m| m.len()).sum();
    if let Some(o) = ops.first()
        && free_space(&data_of(&o.path).0).is_some_and(|free| free < need + (1 << 20))
    {
        return Err(why_not(io::Error::from_raw_os_error(112), &o.path));
    }
    for o in ops {
        if o.what == What::Put {
            make_parent(&o.path).map_err(|e| why_not(e, &o.path))?;
        }
        o.apply().map_err(|e| why_not(e, &o.path))?;
    }
    Ok(())
}

pub fn same(path: &Path, b: &[u8]) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && m.len() == b.len() as u64) && fs::read(path).is_ok_and(|x| x == b)
}

/// The new version beside its file, written whole (.new).
fn lay(path: &Path, b: &[u8]) -> Res<PathBuf> {
    let tmp = with(path, ".new");
    let write = || -> io::Result<()> {
        make_parent(path)?;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(b)?;
        f.sync_all()
    };
    write().map_err(|e| {
        forget(&tmp);
        why_not(e, path)
    })?;
    Ok(tmp)
}

/// So many bytes for this file say that it is not there: an empty one that the disc never had.
pub fn none(path: &Path, size: usize) -> bool {
    size == 0 && !orig(path).exists() && (is_added(path) || !path.exists())
}

/// These files written as one change: all of them or none. A file the same as it is stays untouched. Each file keeps the
/// disc's copy the first time and the version it replaces after (the install's files may be hard links, so they are renamed
/// over, never written into). One that is none() goes. Answers the paths written.
pub fn write_files<B: Deref<Target = T>, T: AsRef<[u8]> + ?Sized>(
    files: impl IntoIterator<Item = (PathBuf, B)>, why: &'static str,
) -> Res<Vec<PathBuf>> {
    try_write_files(files.into_iter().map(Ok), why)
}
/// The same with files that are made ready one after another.
pub fn try_write_files<B: Deref<Target = T>, T: AsRef<[u8]> + ?Sized>(
    files: impl IntoIterator<Item = Res<(PathBuf, B)>>, why: &'static str,
) -> Res<Vec<PathBuf>> {
    let mut ops = Vec::new();
    let laid = || -> Res<()> {
        for f in files {
            let (path, b) = f?;
            let b: &[u8] = (*b).as_ref();
            if same(&path, b) {
                continue;
            }
            if none(&path, b.len()) {
                ops.extend(path.exists().then(|| Op::new(What::Disc, &path, None, why)));
                continue;
            }
            ops.push(if same(&orig(&path), b) && !is_added(&path) {
                Op::new(What::Disc, &path, None, why) // the original again: no longer a changed file
            } else {
                Op::new(What::Put, &path, Some(lay(&path, b)?), why)
            });
        }
        Ok(())
    };
    if let Err(e) = laid() {
        ops.iter().filter_map(|o| o.tmp.as_deref()).for_each(forget);
        return Err(e);
    }
    commit(&mut ops)?;
    Ok(ops.into_iter().map(|o| o.path).collect())
}

/// The originals back, as one change; a file the disc never had goes. Answers the paths restored.
pub fn restore_files(paths: impl IntoIterator<Item = PathBuf>, why: &'static str) -> Res<Vec<PathBuf>> {
    let mut ops: Vec<Op> = paths
        .into_iter()
        .filter(|p| orig(p).exists() || (p.is_file() && is_added(p)))
        .map(|p| Op::new(What::Disc, &p, None, why))
        .collect();
    commit(&mut ops)?;
    Ok(ops.into_iter().map(|o| o.path).collect())
}

/// The game as the disc has it, as one change: every changed file its original, the added ones gone, no mod installed. Each
/// file as it was is kept among its versions. Answers how many files changed.
pub fn all_originals(data: &Path) -> Res<usize> {
    let done = restore_files(changed_files(data).iter().map(|r| under(data, r)), "restore")?;
    if !installed(data).is_empty() {
        save_installed(data, &[])?;
        let _ = fs::remove_dir_all(base_of(data).join("mods"));
    }
    Ok(done.len())
}

/// A kept version back in the file's place; the version there now is kept first.
pub fn put_back(path: &Path, kept: &Path) -> Res<()> {
    let tmp = with(path, ".new"); // taken before the versions are thinned out: it may be the oldest of them
    fs::copy(kept, &tmp).map_err(|e| why_not(e, path))?;
    commit(&mut [Op::new(What::Put, path, Some(tmp), "restore")])?;
    forget(kept);
    Ok(())
}

/// The path under data of every file the tool changed (it keeps <file>.orig) or added, sorted.
pub fn changed_files(data: &Path) -> Vec<String> {
    let mut out = added_files(data);
    for p in walk(data) {
        if p.extension().is_some_and(|e| e == "orig") && p.with_extension("").is_file() {
            out.insert(rel_to(&p.with_extension(""), data));
        }
    }
    out.into_iter().collect()
}

/// The files that are the disc's again (or gone) and still have versions kept, sorted.
pub fn original_with_versions(data: &Path) -> Vec<String> {
    let top = base_of(data).join("history");
    let changed: HashSet<String> = changed_files(data).into_iter().collect();
    let kept: BTreeSet<String> = walk(&top).iter().filter_map(|p| p.parent()).map(|d| rel_to(d, &top)).collect();
    kept.into_iter().filter(|r| !changed.contains(r) && !versions(&under(data, r)).is_empty()).collect()
}
pub fn history_size(data: &Path) -> u64 {
    folder_size(&base_of(data).join("history"))
}
pub fn clear_history(data: &Path) {
    let _ = fs::remove_dir_all(base_of(data).join("history"));
}

// ---- packages ----------------------------------------------------------------------------------------------------------

/// Text, whatever the package's maker wrote there.
fn loose<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => s,
        Value::Null => String::new(),
        v => v.to_string(),
    })
}

/// What a package says of itself.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct About {
    #[serde(deserialize_with = "loose")]
    pub name: String,
    #[serde(deserialize_with = "loose")]
    pub author: String,
    #[serde(deserialize_with = "loose")]
    pub version: String,
    #[serde(deserialize_with = "loose")]
    pub description: String,
    #[serde(deserialize_with = "loose")]
    pub made: String,
    #[serde(deserialize_with = "loose")]
    pub tool: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Entry {
    #[serde(deserialize_with = "loose")]
    pub path: String,
    pub size: u64,
    #[serde(deserialize_with = "loose")]
    pub sha1: String,
    pub disc_sha1: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Manifest {
    #[serde(default)]
    pub format: i64,
    #[serde(flatten)]
    pub about: About,
    pub files: Vec<Entry>,
}

/// Writes a package of the given files (paths under data) as they are now. `step(done, of)`: false stops it.
pub fn make_package(
    data: &Path, out: &Path, files: &[String], about: &About, step: &mut dyn FnMut(usize, usize) -> bool,
) -> Res<Manifest> {
    let mut man = Manifest { format: FORMAT, about: About { made: now(), ..about.clone() }, files: Vec::new() };
    for rel in files {
        let p = under(data, rel);
        let disc = orig(&p);
        man.files.push(Entry {
            path: rel.clone(),
            size: p.metadata()?.len(),
            sha1: sha1(&p)?,
            disc_sha1: if disc.exists() { Some(sha1(&disc)?) } else { None },
        });
    }
    let tmp = with(out, ".new");
    let mut write = || -> Res<()> {
        let mut z = zip::ZipWriter::new(io::BufWriter::new(fs::File::create(&tmp)?));
        let o = zip::write::SimpleFileOptions::default().compression_level(Some(6));
        let bad = |e: zip::result::ZipError| Fault::from(io::Error::from(e));
        z.start_file("manifest.json", o).map_err(bad)?;
        z.write_all(&json_text(&man))?;
        for (k, e) in man.files.iter().enumerate() {
            if !step(k, man.files.len()) {
                return Err(fault!("Stopped.").of(Kind::Stopped));
            }
            z.start_file(format!("files/{}", e.path), o.large_file(e.size >= 1 << 32)).map_err(bad)?;
            io::copy(&mut fs::File::open(under(data, &e.path))?, &mut z)?;
        }
        z.finish().map_err(bad)?.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        Ok(fs::rename(&tmp, out)?)
    };
    write().inspect_err(|_| forget(&tmp))?;
    Ok(man)
}

const NOT_DATA: [&str; 14] =
    [".orig", ".new", ".part", ".exe", ".dll", ".com", ".bat", ".cmd", ".ps1", ".vbs", ".js", ".lnk", ".scr", ".msi"];

/// Why a package's path is not a game file it may bring.
fn refused(rel: &str) -> Option<&'static str> {
    let device = |s: &str| {
        let s = s.split('.').next().unwrap().to_uppercase();
        matches!(&s[..], "CON" | "PRN" | "AUX" | "NUL")
            || (s.len() == 4 && (s.starts_with("COM") || s.starts_with("LPT")) && matches!(s.as_bytes()[3], b'1'..=b'9'))
    };
    let part = |s: &str| matches!(s, "" | "." | "..") || s.ends_with(['.', ' ']) || device(s);
    if rel.chars().any(|c| (c as u32) < 32 || r#"<>"|?*\:"#.contains(c)) || rel.split('/').any(part) {
        return Some("a file outside the game");
    }
    let name = rel.rsplit('/').next().unwrap().to_uppercase();
    let n = name.as_bytes();
    let program = n.len() == 11 // SLUS_203.62
        && n[0] == b'S'
        && n[1..4].iter().all(u8::is_ascii_uppercase)
        && (n[4], n[8]) == (b'_', b'.')
        && [5, 6, 7, 9, 10].iter().all(|&i| n[i].is_ascii_digit());
    if program || NOT_DATA.iter().any(|e| rel.to_lowercase().ends_with(e)) {
        return Some("not a file a mod may change");
    }
    None
}

type Zip = zip::ZipArchive<io::BufReader<fs::File>>;

fn open_package(path: &Path) -> Res<(Zip, Manifest)> {
    let bad = || fault!("%s is not a mod package, or it is damaged.", base_name(path));
    let mut z = zip::ZipArchive::new(io::BufReader::new(fs::File::open(path)?)).map_err(|_| bad())?;
    let mut text = Vec::new();
    z.by_name("manifest.json").map_err(|_| bad())?.read_to_end(&mut text).map_err(|_| bad())?;
    let v: Value = serde_json::from_slice(&text).map_err(|_| bad())?;
    if v.get("format").and_then(Value::as_i64).unwrap_or(0) > FORMAT {
        bail!("%s is of a newer format (%s): update the modding suite", base_name(path), v["format"].to_string());
    }
    let man: Manifest = serde_json::from_value(v).map_err(|_| bad())?;
    let names: HashSet<String> = z.file_names().map(String::from).collect();
    let mut seen = HashSet::new();
    for e in &man.files {
        if let Some(why) = refused(&e.path) {
            bail!("%s: %s (%s)", base_name(path), Line::from(why), &e.path);
        }
        if !names.contains(&format!("files/{}", e.path)) || !seen.insert(e.path.to_uppercase()) || e.sha1.is_empty() {
            bail!("%s is damaged (%s).", base_name(path), &e.path);
        }
    }
    Ok((z, man))
}
/// The manifest of a package, checked.
pub fn read_package(path: &Path) -> Res<Manifest> {
    open_package(path).map(|x| x.1)
}

/// What installing a file of a package does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    New,
    /// It is this already.
    Same,
    OverOriginal,
    /// Over a change: yours or another mod's.
    OverChange,
    /// Put together with a change: what the mod changed goes in, the rest stays.
    Beside,
    /// The original here is not the one the package was made over: a disc of another region, or a file changed by another
    /// program.
    AnotherGame,
}
impl State {
    pub fn text(self) -> &'static str {
        match self {
            State::New => "new",
            State::Same => "same",
            State::OverOriginal => "over the original",
            State::OverChange => "over a change",
            State::Beside => "together with a change",
            State::AnotherGame => "another version of the game",
        }
    }
}

/// Where this game has a package's file: at its path, or at the other place of that file, when the package was made on a game
/// whose installer did not know the names of 32 files yet (disc::hashes_of), or this game was.
fn places(data: &Path, man: &Manifest) -> Vec<String> {
    let mut index = None;
    let place = |e: &Entry| {
        if under(data, &e.path).exists() {
            return e.path.clone();
        }
        let index = index.get_or_insert_with(|| crate::files::read_index(data).unwrap_or_default());
        let hashes = if index.is_empty() { Vec::new() } else { crate::disc::hashes_of(&e.path) };
        let other = index.iter().find(|(h, rel)| hashes.contains(h) && under(data, rel).is_file());
        other.map_or(e.path.clone(), |x| x.1.clone())
    };
    man.files.iter().map(place).collect()
}

pub fn check_package(data: &Path, man: &Manifest) -> Res<Vec<(String, State)>> {
    let added = upper(added_files(data));
    let of = |e: &Entry, rel: &str| -> Res<State> {
        let p = under(data, rel);
        if !p.exists() {
            return Ok(State::New);
        }
        let (now, disc, mine) = (sha1(&p)?, orig(&p), added.contains(&rel.to_uppercase()));
        if now == e.sha1 {
            return Ok(State::Same);
        }
        let here = match (mine, disc.exists()) {
            (true, _) => None,
            (_, true) => Some(sha1(&disc)?),
            _ => Some(now),
        };
        let other = matches!((&here, &e.disc_sha1), (Some(a), Some(b)) if !b.is_empty() && a != b);
        Ok(if other {
            State::AnotherGame
        } else if mine || disc.exists() {
            State::OverChange
        } else {
            State::OverOriginal
        })
    };
    man.files.iter().zip(places(data, man)).map(|(e, rel)| of(e, &rel).map(|s| (rel, s))).collect()
}

/// The game's file with what a package's copy changed, when the file has other changes already and both were made over the
/// same original. None: the package's copy goes in whole.
fn beside(p: &Path, e: &Entry, theirs: &[u8]) -> Res<Option<Merged>> {
    let disc = orig(p);
    if is_added(p) || !p.is_file() || !disc.is_file() || e.disc_sha1.as_deref() != Some(&sha1(&disc)?[..]) {
        return Ok(None);
    }
    Ok(laid(&fs::read(&disc)?, &fs::read(p)?, theirs))
}
fn laid(disc: &[u8], here: &[u8], theirs: &[u8]) -> Option<Merged> {
    if here == disc || here == theirs { None } else { merge(disc, here, theirs, Wins::Theirs) }
}
fn is_index(e: &Entry) -> bool {
    e.path.eq_ignore_ascii_case("index.txt")
}
/// data\index.txt with a package's: this game's, which may have the lines of other mods or be of another region's disc, and the
/// package's lines of files this game had not. A line of a file that is not there would keep the game from starting. None:
/// this game's is still the one the package's was made over.
fn index_over(data: &Path, man: &Manifest, e: &Entry, theirs: &[u8]) -> Res<Option<Merged>> {
    let p = under(data, &e.path);
    if !is_index(e) || !p.is_file() || e.disc_sha1.as_deref() == Some(&sha1(&p)?[..]) {
        return Ok(None);
    }
    let hash = |l: &str| l.split_once(' ').and_then(|x| u32::from_str_radix(x.0, 16).ok());
    let mut text = crate::chunk::latin1(&fs::read(&p)?);
    let mut had: HashSet<u32> = text.lines().filter_map(hash).collect();
    let brought: HashSet<String> = man.files.iter().map(|f| f.path.to_uppercase()).collect();
    for l in crate::chunk::latin1(theirs).lines() {
        let Some((_, rel)) = l.split_once(' ') else { continue };
        let there = brought.contains(&rel.to_uppercase()) || (refused(rel).is_none() && under(data, rel).is_file());
        if there && hash(l).is_some_and(|h| had.insert(h)) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text += l;
            text.push('\n');
        }
    }
    Ok(Some(Merged { bytes: crate::chunk::to_latin1(&text), both: Vec::new() }))
}
/// data\index.txt without the lines of the files a mod added, but for those that others brought too.
fn index_less(b: &[u8], rec: &Installed, others: &[Installed]) -> Vec<u8> {
    let has = |m: &Installed, rel: &str, new: bool| m.files.iter().any(|f| f.path.eq_ignore_ascii_case(rel) && (!new || f.before == "none"));
    let text = crate::chunk::latin1(b);
    let stays = |l: &&str| l.trim_end().split_once(' ').is_none_or(|(_, rel)| !has(rec, rel, true) || others.iter().any(|m| has(m, rel, false)));
    crate::chunk::to_latin1(&text.split_inclusive('\n').filter(stays).collect::<String>())
}
/// A package's manifest and what each of its files would do here.
pub fn look_package(data: &Path, path: &Path) -> Res<(Manifest, Vec<(String, State)>)> {
    let (mut z, man) = open_package(path)?;
    let mut plan = check_package(data, &man)?;
    let more = |e: &Entry, s: State| s == State::OverChange || (is_index(e) && s != State::Same);
    for (e, s) in man.files.iter().zip(&mut plan).filter(|x| more(x.0, x.1.1)) {
        let mut b = Vec::new();
        z.by_name(&format!("files/{}", e.path)).map_err(|x| Fault::from(io::Error::from(x)))?.read_to_end(&mut b)?;
        if index_over(data, &man, e, &b)?.or(beside(&under(data, &s.0), e, &b)?).is_some() {
            s.1 = State::Beside;
        }
    }
    Ok((man, plan))
}

/// A file of an installed mod: what stood there before, "none", "disc" (the original) or "kept" (under mods\<id>\before).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Placed {
    pub path: String,
    pub sha1: String,
    pub before: String,
    /// It went in as the package has it, nothing of what stood there is in it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Installed {
    pub id: String,
    #[serde(deserialize_with = "loose")]
    pub name: String,
    #[serde(deserialize_with = "loose")]
    pub version: String,
    #[serde(deserialize_with = "loose")]
    pub author: String,
    #[serde(deserialize_with = "loose")]
    pub installed: String,
    #[serde(deserialize_with = "loose")]
    pub package: String,
    pub files: Vec<Placed>,
}

fn mods_list(data: &Path) -> PathBuf {
    base_of(data).join("mods.json")
}
pub fn installed(data: &Path) -> Vec<Installed> {
    let p = mods_list(data);
    let Ok(b) = fs::read(&p) else { return Vec::new() };
    serde_json::from_slice(&b).unwrap_or_else(|_| {
        let _ = fs::rename(&p, with(&p, ".damaged")); // kept aside, not written over
        Vec::new()
    })
}
fn save_installed(data: &Path, mods: &[Installed]) -> Res<()> {
    Ok(write_whole(&mods_list(data), &json_text(&mods))?)
}
fn before(data: &Path, id: &str, rel: &str) -> PathBuf {
    under(&base_of(data).join("mods").join(id).join("before"), rel)
}
/// The package's own copy of a file that was put together with what stood there.
fn own(data: &Path, id: &str, rel: &str) -> PathBuf {
    under(&base_of(data).join("mods").join(id).join("own"), rel)
}

/// Puts a package's files into the game as one change (all of them or none): each changed file keeps the disc's (.orig) and
/// the version it replaces (to put back on removal). Answers the record of the installed package.
pub fn install(data: &Path, path: &Path, log: &mut dyn FnMut(Line)) -> Res<Installed> {
    let (mut z, man) = open_package(path)?;
    let name = if man.about.name.is_empty() { "mod" } else { &man.about.name };
    let mut id = String::new();
    for c in name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }) {
        if c != '_' || !id.ends_with('_') {
            id.push(c);
        }
    }
    id.truncate(40);
    let (base, mods) = (format!("{id}_{}", stamp()), installed(data));
    let taken = |id: &str| mods.iter().any(|m| m.id == id);
    let id = std::iter::once(base.clone()).chain((2..).map(|k| format!("{base}_{k}"))).find(|i| !taken(i)).expect("a free name");
    let mut rec = Installed {
        id: id.clone(),
        name: man.about.name.clone(),
        version: man.about.version.clone(),
        author: man.about.author.clone(),
        installed: now(),
        package: base_name(path),
        files: Vec::new(),
    };
    let added = upper(added_files(data));
    let (mut ops, mut said): (Vec<Op>, Vec<Line>) = Default::default();
    let mut put = || -> Res<()> {
        for (e, rel) in man.files.iter().zip(places(data, &man)) {
            let p = under(data, &rel);
            make_parent(&p).map_err(|x| why_not(x, &p))?;
            let tmp = with(&p, ".new");
            ops.push(Op::new(What::Put, &p, Some(tmp.clone()), "mod"));
            let had = ops.last().unwrap().had;
            let cut = || fault!("%s is damaged: nothing was installed.", base_name(path));
            let mut src = z.by_name(&format!("files/{}", e.path)).map_err(|_| cut())?;
            let mut dst = fs::File::create(&tmp).map_err(|x| why_not(x, &p))?;
            io::copy(&mut src, &mut dst).map_err(|x| if x.raw_os_error().is_some() { why_not(x, &p) } else { cut() })?;
            drop(dst);
            if sha1(&tmp)? != e.sha1 {
                bail!("%s: the package's copy is damaged", &e.path);
            }
            let mut sum = e.sha1.clone();
            let theirs = if had { fs::read(&tmp)? } else { Vec::new() };
            let index = if had { index_over(data, &man, e, &theirs)? } else { None };
            let merged = if had && index.is_none() { beside(&p, e, &theirs)? } else { None };
            if merged.is_some() {
                write_whole(&own(data, &id, &rel), &theirs)?;
            }
            if let Some(m) = index.or(merged) {
                fs::write(&tmp, &m.bytes).map_err(|x| why_not(x, &p))?;
                sum = sha1(&tmp)?;
                said.push(line!("%s: put together with what was changed there already", &rel));
                if !m.both.is_empty() {
                    said.push(line!("%s: changed by both, the mod's is taken: %s", &rel, m.both.join(", ")).bad());
                }
            }
            let mut was = if had { "disc" } else { "none" };
            if had && (orig(&p).exists() || added.contains(&rel.to_uppercase())) {
                let keep = before(data, &id, &rel);
                make_parent(&keep).and_then(|()| copy(&p, &keep)).map_err(|x| why_not(x, &p))?;
                was = "kept";
            }
            rec.files.push(Placed { path: rel, whole: sum == e.sha1, sha1: sum, before: was.into() });
        }
        // written first: a power cut in the next moment can still be undone
        let all: Vec<Installed> = mods.iter().cloned().chain([rec.clone()]).collect();
        save_installed(data, &all)?;
        commit(&mut ops)
    };
    if let Err(e) = put() {
        ops.iter().filter_map(|o| o.tmp.as_deref()).for_each(forget);
        if mods_list(data).exists() {
            let _ = save_installed(data, &mods);
        }
        let _ = fs::remove_dir_all(base_of(data).join("mods").join(&id));
        return Err(e);
    }
    rec.files.iter().for_each(|f| log(line!("installed %s", &f.path)));
    said.into_iter().for_each(log);
    Ok(rec)
}

/// A package's files that changed after it was installed (by you or a later mod).
pub fn changed_since(data: &Path, rec: &Installed) -> Res<Vec<String>> {
    let mut out = Vec::new();
    for f in &rec.files {
        let p = under(data, &f.path);
        if !p.exists() || sha1(&p)? != f.sha1 {
            out.push(f.path.clone());
        }
    }
    Ok(out)
}

/// The bytes that stood in a file's place before a mod came; none: there was no file, or it is not kept.
fn stood(data: &Path, id: &str, f: &Placed) -> Option<Vec<u8>> {
    match &f.before[..] {
        "kept" => fs::read(before(data, id, &f.path)).ok(),
        "disc" => fs::read(orig(&under(data, &f.path))).ok(),
        _ => None,
    }
}
/// A mod taken out from under the ones installed over it: the file now and what each of those keeps from before it, without
/// what this mod changed. None: they cannot be told apart, or none of it is left in them.
struct Without {
    /// None: it stays as it is, only what is kept differs.
    now: Option<Vec<u8>>,
    /// The mod, its file, what it is to keep and the sum of the file as it left it.
    later: Vec<(usize, usize, Option<Vec<u8>>, String)>,
}
/// The later mods go in again one after another, over the file as it stood before this one: what they bring too stays, and
/// so does what was changed by hand over them.
fn without(data: &Path, rec: &Installed, f: &Placed, mods: &[Installed], from: usize) -> Option<Without> {
    let over: Vec<(usize, usize)> = (from..mods.len())
        .filter_map(|m| Some((m, mods[m].files.iter().position(|g| g.path.eq_ignore_ascii_case(&f.path))?))).collect();
    let p = under(data, &f.path);
    let (old, sum) = (fs::read(&p).ok()?, sha1(&p).ok()?);
    let disc = fs::read(orig(&p)).ok();
    let index = f.path.eq_ignore_ascii_case("index.txt");
    // what the next one found there, and what it would have found
    let mut then = stood(data, &rec.id, f)?;
    let mut later: Vec<(usize, usize, Option<Vec<u8>>, String)> = Vec::new();
    let mut other = false;
    for (k, &(m, g)) in over.iter().enumerate() {
        let of = |(m, g): (usize, usize)| stood(data, &mods[m].id, &mods[m].files[g]);
        let had = of((m, g))?;
        let next = over.get(k + 1).map_or_else(|| Some(old.clone()), |n| of(*n))?;
        let after = if index {
            // (as many of them as were in by then)
            index_less(&next, rec, &mods[from..over.get(k + 1).map_or(mods.len(), |n| n.0)])
        } else if mods[m].files[g].whole || had == then {
            next
        } else if let (Some(disc), Ok(own)) = (&disc, fs::read(own(data, &mods[m].id, &f.path))) {
            let [was, now] = [&had, &then].map(|x| laid(disc, x, &own).map_or_else(|| own.clone(), |l| l.bytes));
            merge(&was, &now, &next, Wins::Theirs)?.bytes
        } else {
            // (put in by a program that did not keep its own copy: what both mods brought goes with this one)
            merge(&had, &next, &then, Wins::Mine)?.bytes
        };
        // (the first one keeps what this mod kept: that is handed over as it is)
        other |= k > 0 && had != then;
        later.push((m, g, (k > 0).then_some(then), mods[m].files[g].sha1.clone()));
        then = after;
    }
    if then == old && !other {
        return None;
    }
    for k in 0..later.len() {
        later[k].3 = match later.get(k + 1) {
            Some(n) => sum_of(n.2.as_deref()?),
            // (changed by hand since: it stays so)
            None if later[k].3 == sum => sum_of(&then),
            None => continue,
        };
    }
    Some(Without { now: (then != old).then_some(then), later })
}
fn sum_of(b: &[u8]) -> String {
    hash(b).unwrap_or_default()
}

/// Takes an installed package out: each of its files gets back the version it replaced (the disc's, the one kept at
/// installation, or no file). A file a later package took over stays that package's, which then has this one's earlier
/// version to put back; a file whose original is back already stays so. All of it or none.
pub fn remove(data: &Path, id: &str, log: &mut dyn FnMut(Line)) -> Res<Installed> {
    let mut mods = installed(data);
    let Some(at) = mods.iter().position(|m| m.id == id) else { bail!("no installed package %s", id) };
    let rec = mods.remove(at);
    let (mut ops, mut handed, mut said, mut apart) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for f in &rec.files {
        let p = under(data, &f.path);
        let same = |g: &Placed| g.path.eq_ignore_ascii_case(&f.path);
        let heir = (at..mods.len()).find_map(|m| mods[m].files.iter().position(same).map(|g| (m, g)));
        if let Some(h) = heir {
            handed.push((h, f));
            let (now, later) = without(data, &rec, f, &mods, at).map_or((None, Vec::new()), |w| (w.now, w.later));
            apart.push((f.path.clone(), later));
            let Some(now) = now else {
                said.push(line!("%s: stays as %s has it", &f.path, &mods[h.0].name));
                continue;
            };
            said.push(line!("%s: this mod's changes are out, the later ones stay", &f.path));
            ops.push(if self::same(&orig(&p), &now) {
                Op::new(What::Disc, &p, None, "unmod")
            } else {
                match lay(&p, &now) {
                    Ok(tmp) => Op::new(What::Put, &p, Some(tmp), "unmod"),
                    Err(e) => {
                        ops.iter().filter_map(|o: &Op| o.tmp.as_deref()).for_each(forget);
                        return Err(e);
                    }
                }
            });
            continue;
        }
        if !orig(&p).exists() && !(p.is_file() && is_added(&p)) {
            said.push(line!("%s: its original is back already", &f.path));
            continue;
        }
        let keep = before(data, id, &f.path);
        ops.push(if f.before == "none" {
            Op::new(What::Drop, &p, None, "unmod")
        } else if f.before == "kept" && keep.exists() {
            let tmp = with(&p, ".new");
            if let Err(e) = fs::copy(&keep, &tmp) {
                ops.iter().filter_map(|o: &Op| o.tmp.as_deref()).chain([tmp.as_path()]).for_each(forget);
                return Err(why_not(e, &p));
            }
            Op::new(What::Put, &p, Some(tmp), "unmod")
        } else {
            Op::new(What::Disc, &p, None, "unmod")
        });
        said.push(line!("restored %s", &f.path));
    }
    commit(&mut ops)?;
    for (rel, later) in apart {
        for (m, g, keeps, sum) in later {
            if let Some(b) = keeps.filter(|_| mods[m].files[g].before == "kept") {
                write_whole(&before(data, &mods[m].id, &rel), &b)?;
            }
            mods[m].files[g].sha1 = sum;
        }
    }
    for ((m, g), f) in handed {
        let (theirs, mine) = (before(data, &mods[m].id, &f.path), before(data, id, &f.path));
        mods[m].files[g].before = f.before.clone();
        if f.before == "kept" && mine.exists() {
            make_parent(&theirs)?;
            fs::rename(&mine, &theirs)?;
        } else {
            forget(&theirs);
        }
    }
    save_installed(data, &mods)?;
    let _ = fs::remove_dir_all(base_of(data).join("mods").join(id));
    said.into_iter().for_each(log);
    Ok(rec)
}
