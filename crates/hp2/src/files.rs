//! Every file of the install, and whether the game asks for it.
//!
//! data\index.txt lists the disc's files as "<hash> <path>": the hash is bStringHash of the name the game asks the disc for
//! (GLOBAL\GLOBALB.LZC; the installer unpacked it to GLOBAL/GLOBALB.BUN), and the port finds a file by that hash. So a file
//! is used when some name the game can ask for hashes to its line. Those names come from the program's own strings
//! (SLUS_203.62: "TRACKS\TRACKB%d.LZC", "Sound\Speech\%sBAN.pck", "NIS\%s.cam", ...), filled with the numbers 0..999 and with
//! every word of the program and of the car records (car names, engine sound banks), and from the car records' geometry
//! paths. A file of the index that none of them hashes to is one the game never asks for (the demo disc's left-overs, test
//! files). Files beside the index are the port's own (data\lang read by the port, data\text written for reading, ...).

use crate::assets::GLOBALB;
use crate::chunk::{latin1, name_at};
use crate::history::{rel_to, under, walk};
use crate::{Line, Res, car, disc, line, stage};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::Path;

/// The kinds of files by their ends: what one is, and the page that changes it.
const KINDS: [(&str, &str, &str); 20] = [
    ("geo", "car geometry", "Cars"), ("tex", "texture pack", "Textures"), ("BUN", "bundle", "Textures"), ("lang", "texts", "Texts"),
    ("AVI", "movie", "Movies"), ("MSH", "sound bank index", "Sounds"), ("MSB", "sound bank", "Sounds"), ("JBC", "music", "Music"),
    ("PCK", "speech", "Sounds"), ("sndbank", "sound (unused build file)", ""), ("replay", "demo replay", ""), ("markers", "markers", ""),
    ("CAM", "cut-scene camera", ""), ("nis", "cut-scene", ""), ("CTB", "engine sound curves", ""), ("LTB", "engine sound curves", ""),
    ("EVT", "speech events", ""), ("IRX", "PS2 module", ""), ("62", "the game's program", ""), ("TAG", "disc tag", ""),
];
const MORE_KINDS: [(&str, &str, &str); 3] = [("ICO", "PS2 icon", ""), ("table", "speech table", ""), ("NAM", "speech table", "")];
const PORT_FILES: [(&str, &str); 4] = [
    ("index.txt", "the port: the game's file index"),
    ("lang", "the port: its translations and text overrides"),
    ("text", "written by the installer for reading; the game does not read it"),
    ("ui", "the port: its cursor"),
];
const NO_NAME: &str = "no name the game builds matches it";
const DEAD: [(&str, &str); 10] = [
    ("SOUND/JUKEBOX.JBC", "the program opens only JukeboxM.JBC (and the demo disc's)"),
    ("SOUND/SNDHDR.SNDBANK", "a build file, no reference in the program"),
    ("SOUND/SNDDATA.SNDBANK", "a build file, no reference in the program"),
    ("KEY.TXT", "a note of the disc"),
    ("NFS.TAG", "the program asks for PAL.TAG, not this"),
    ("MOVIES/PANEL.AVI", NO_NAME),
    ("MOVIES/PANEL2.AVI", NO_NAME),
    ("MOVIES/LARGEWORLDDEMOEVENT256.AVI", NO_NAME),
    ("MOVIES/INTRO/CREATION_EN.AVI", NO_NAME),
    ("SOUND/SPEECH/HOTPURSUIT2PS2.NAM", NO_NAME),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Used,
    Unused,
    NotSeen,
    Empty,
    Port,
    Backup,
    /// Not in the index and none of the port's: the game cannot see it.
    Unlisted,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub rel: String,
    pub size: u64,
    pub class: Class,
    /// Why it is so.
    pub why: &'static str,
    pub kind: &'static str,
    /// The page that changes it.
    pub page: &'static str,
    /// Its name on the disc, when the install keeps it by its hash.
    pub real: Option<String>,
}
impl Entry {
    pub fn status(&self) -> Line {
        if self.class == Class::Unused { line!("unused: %s", Line::from(self.why)) } else { self.why.into() }
    }
}
/// What a file is, and the page that changes it.
pub fn kind(rel: &str) -> Option<(&'static str, &'static str)> {
    let end = rel.rsplit('/').next()?.rsplit_once('.')?.1;
    KINDS.iter().chain(&MORE_KINDS).find(|k| k.0.eq_ignore_ascii_case(end)).map(|k| (k.1, k.2))
}

/// index.txt's lines: the hash a file is asked for by, and its path.
pub fn read_index(data: &Path) -> Res<Vec<(u32, String)>> {
    let b = stage::read_disk(&data.join("index.txt"))?;
    Ok(latin1(&b).lines().filter_map(|l| {
        let (h, rel) = l.trim().split_once(' ')?;
        Some((u32::from_str_radix(h, 16).ok()?, rel.to_string()))
    }).collect())
}

// ---- the names the game can ask for ------------------------------------------------------------------------------------------

/// A part of a name: as it is, a number of so many digits, a word.
enum Piece {
    Text(String),
    Number(usize),
    Word,
}
/// bStringHash of what is there so far, and of it in capitals.
type Two = [u32; 2];
fn more(h: Two, s: &[u8]) -> Two {
    s.iter().fold(h, |h, c| [h[0].wrapping_mul(33).wrapping_add(*c as u32), h[1].wrapping_mul(33).wrapping_add(c.to_ascii_uppercase() as u32)])
}
/// The names found by their hashes. Two names of one hash: the first in the alphabet, as it is before in capitals.
type Found = FxHashMap<u32, (String, bool)>;
fn keep(found: &mut Found, h: u32, name: &str, capitals: bool) {
    let better = |old: &(String, bool)| (name, capitals) < (&old.0, old.1);
    if found.get(&h).is_none_or(better) {
        found.insert(h, (name.into(), capitals));
    }
}

/// Printable text of two letters and more.
fn strings(b: &[u8]) -> Vec<&str> {
    b.split(|c| !(b' '..=b'~').contains(c)).filter(|s| s.len() >= 2).map(|s| std::str::from_utf8(s).unwrap()).collect()
}
/// A string that names a file: it has a folder, or the end of a kind of file.
fn names_file(s: &str) -> bool {
    const ENDS: [&str; 12] = ["bin", "bun", "lzc", "avi", "msh", "msb", "jbc", "pck", "evt", "cam", "ctb", "ltb"];
    let word = |c: Option<&u8>| c.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    s.contains('\\') || s.match_indices('.').any(|(i, _)| {
        ENDS.iter().chain(&["tag"]).any(|e| s.get(i + 1..i + 4).is_some_and(|x| x.eq_ignore_ascii_case(e)) && !word(s.as_bytes().get(i + 4)))
    })
}
fn pieces(s: &str) -> Vec<Piece> {
    let (b, mut out, mut from, mut i) = (s.as_bytes(), Vec::new(), 0, 0);
    while i < b.len() {
        let to = i + 1 + b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if b[i] != b'%' || !matches!(b.get(to), Some(b's' | b'd')) {
            i += 1;
            continue;
        }
        out.push(Piece::Text(s[from..i].into()));
        out.push(if b[to] == b's' { Piece::Word } else { Piece::Number(s[i + 1..to].parse().unwrap_or(0)) });
        (i, from) = (to + 1, to + 1);
    }
    out.push(Piece::Text(s[from..].into()));
    out
}
fn fill(at: &[Piece], words: &[String], h: Two, text: &mut Vec<String>, hit: &mut dyn FnMut(Two, &[String])) {
    let Some((first, rest)) = at.split_first() else { return hit(h, text) };
    let mut one = |s: &str| {
        text.push(s.into());
        fill(rest, words, more(h, s.as_bytes()), text, hit);
        text.pop();
    };
    match first {
        Piece::Text(s) => one(s),
        Piece::Number(digits) => (0..1000).for_each(|k| one(&format!("{k:0digits$}"))),
        Piece::Word => words.iter().for_each(|w| one(w)),
    }
}

/// {hash: name} of what the game can ask the disc for, as far as its program and its records say: from the program's bytes and
/// GLOBALB's (unpacked; none: the program alone), those `wanted`.
pub fn names_from(elf: &[u8], globalb: Option<&[u8]>, wanted: &(dyn Fn(u32) -> bool + Sync)) -> FxHashMap<u32, String> {
    let strs = strings(elf);
    let mut words: FxHashSet<String> = FxHashSet::default();
    for s in &strs {
        for run in s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ' ')) {
            words.extend(run.as_bytes().chunks(40).map(latin1));
        }
        if s.len() <= 40 {
            words.insert(s.to_string());
        }
    }
    let mut whole: FxHashSet<String> = FxHashSet::default();
    // the car records: names, base models, geometry paths, engine sound banks
    for r in globalb.and_then(|b| car::records(b).ok()).unwrap_or_default() {
        let at = |o: usize| if o + 32 <= r.raw.len() { name_at(&r.raw, o, 32) } else { String::new() };
        words.extend([0, 32, 816].map(at));
        whole.extend([64, 96, 128, 160].map(at));
    }
    for l in ["ENGLISH", "FRENCH", "GERMAN", "ITALIAN", "SPANISH", "SWEDISH", "English", "French", "German", "Italian", "Spanish", "Swedish"] {
        words.insert(l.into());
    }
    words.remove("");
    whole.remove("");
    let words: Vec<String> = words.into_iter().collect();
    let mut patterns: FxHashSet<&str> = FxHashSet::default();
    for s in strs.into_iter().filter(|s| names_file(s)) {
        let s = if s.starts_with("aATRACKS") { s.trim_start_matches(['a', 'A']) } else { s };
        if s.contains('%') { patterns.insert(s); } else { whole.insert(s.into()); }
    }
    let start: Two = [u32::MAX; 2];
    let look = |found: &mut Found, h: Two, name: &dyn Fn() -> String| {
        if wanted(h[0]) {
            keep(found, h[0], &name(), false);
        }
        if wanted(h[1]) {
            keep(found, h[1], &name(), true);
        }
    };
    let join = |mut a: Found, b: Found| {
        b.into_iter().for_each(|(h, (n, c))| keep(&mut a, h, &n, c));
        a
    };
    let of_patterns = patterns.into_par_iter().fold(Found::default, |mut found, s| {
        fill(&pieces(s), &words, start, &mut Vec::new(), &mut |h, text| look(&mut found, h, &|| text.concat()));
        found
    }).reduce(Found::default, join);
    // the sound banks, the cut-scenes and the replays by the names among the words
    let ends: [(&str, &[&str]); 3] = [("SOUND\\", &[".MSH", ".MSB", ".msh", ".msb"]), ("NIS\\", &[".bin", ".cam"]), ("REPLAY\\", &[""])];
    let plain = |w: &&String| (2..=20).contains(&w.len()) && w.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
    let of_words = words.par_iter().filter(plain).fold(Found::default, |mut found, w| {
        for (folder, ends) in ends {
            let h = more(more(start, folder.as_bytes()), w.as_bytes());
            ends.iter().for_each(|e| look(&mut found, more(h, e.as_bytes()), &|| format!("{folder}{w}{e}")));
        }
        found
    }).reduce(Found::default, join);
    let mut found = join(of_patterns, of_words);
    whole.iter().for_each(|s| look(&mut found, more(start, s.as_bytes()), &|| s.clone()));
    found.into_iter().map(|(h, (n, capitals))| (h, if capitals { n.to_ascii_uppercase() } else { n })).collect()
}

// ---- the survey --------------------------------------------------------------------------------------------------------------

/// A numbered file's family: its numbers as one letter.
fn family(rel: &str) -> String {
    let mut out = String::new();
    for c in rel.chars() {
        match c {
            '0'..='9' if out.ends_with('#') => {}
            '0'..='9' => out.push('#'),
            c => out.push(c),
        }
    }
    out
}

/// Every file under data, and whether the game uses it.
pub fn survey(data: &Path) -> Res<Vec<Entry>> {
    let mut index: FxHashMap<String, Vec<u32>> = FxHashMap::default();
    for (h, rel) in read_index(data)? {
        index.entry(rel.replace('\\', "/").to_uppercase()).or_default().push(h);
    }
    let hashes: FxHashSet<u32> = index.values().flatten().copied().collect();
    let elf = stage::read(&data.join("SLUS_203.62"))?;
    let glb = under(data, GLOBALB);
    let globalb = if glb.is_file() { Some(stage::read(&glb)?) } else { None };
    let asked = names_from(&elf, globalb.as_deref().map(|b| &b[..]), &|h| hashes.contains(&h));
    // what the port read in its test runs (the five recorded demos, 2026-11-14, HP2_FILELOG)
    let seen: FxHashSet<String> = include_str!("seen_files.txt").lines().map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()).collect();
    let families: FxHashSet<String> = seen.iter().map(|s| family(s)).collect();
    let table = disc::table_names();
    let mut out = Vec::new();
    for p in walk(data) {
        let rel = rel_to(&p, data);
        let (top, up) = (rel.split('/').next().unwrap(), rel.to_uppercase());
        if top == "modsuite" {
            continue;       // the tool's own versions and mods (a game without data\)
        }
        let size = std::fs::metadata(&p).map_or(0, |m| m.len());
        let (kind, page) = kind(&rel).unwrap_or_default();
        let hs = index.get(&up);
        let real = |h: &u32| {
            let unnamed = up.contains("UNNAMED") || up.starts_with("UNKNOWN/") || up.starts_with("REPLAY/DEMO/");
            asked.get(h).or(table.get(h)).filter(|_| unnamed).map(|n| n.replace('\\', "/"))
        };
        let name = rel.rsplit('/').next().unwrap();
        let port = PORT_FILES.iter().find(|f| f.0 == top).or(PORT_FILES.iter().find(|f| f.0 == name));
        let dead = DEAD.iter().find(|d| d.0 == up);
        let (class, why) = match hs {
            _ if rel.ends_with(".orig") => (Class::Backup, "backup: the original, kept by the mod tool"),
            None => port.map_or((Class::Unlisted, "not in the game's index: the game can't see it"), |f| (Class::Port, f.1)),
            Some(_) if size == 0 => (Class::Empty, "empty in the original"),
            Some(hs) if hs.iter().any(|h| asked.contains_key(h)) => (Class::Used, "used: the game asks for it by name"),
            _ if seen.contains(&up) => (Class::Used, "used: read in the port's test runs"),
            // (a replay's numbers are its day and its track: the program has the names of a few, whole)
            _ if !up.starts_with("REPLAY/") && families.contains(&family(&up)) => (Class::Used, "used: its numbered family is read"),
            _ if up.contains("UNNAMED") || dead.is_some() => (Class::Unused, dead.map_or(NO_NAME, |d| d.1)),
            _ => (Class::NotSeen, "not seen in the port's test runs (may still be used: cut-scenes, regions, demos)"),
        };
        let real = hs.filter(|_| class != Class::Backup).and_then(|hs| hs.iter().find_map(real));
        let (kind, page) = if class == Class::Backup { ("backup", "") } else { (kind, page) };
        out.push(Entry { rel, size, class, why, kind, page, real });
    }
    Ok(out)
}
