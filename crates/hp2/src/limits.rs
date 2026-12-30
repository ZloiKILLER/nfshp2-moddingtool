//! The room of the machine the mods are for, checked against the game's data (Settings > Mode: PS2 or PC port).
//!
//! The tool looks at the files it can change after every change and warns about what is over that room. The PS2's: pictures
//! wider or taller than the GS draws, pictures over the game's texture memory, engine banks over the sound memory's room, the
//! jukebox past the game's own counts, the cars' files grown past a race's free memory.
//!
//! The PC port draws pictures up to 2048 a side, lifts the jukebox's counts and gives the game 128 MB of memory (from 0.20 on:
//! the PS2's 28.7 MB heap and 100 MB past it, pcplatform.cpp, memory_128 in hp2.ini). It keeps the PS2's 2 MB of sound memory
//! and the game's own texture memory manager: an issue's `port` says that the port has that limit too.

use crate::assets::{CAR_TEXTURE_FILES, CAR_TEXTURES, GLOBALB};
use crate::history::{orig, rel_to, under};
use crate::sound::{self, MUSIC};
use crate::stage::{self, Stamp};
use crate::u1engine::{SPU_MARGIN, SPU_START, SPU_TOP, engine_room, is_made};
use crate::{Line, Res, line, tex};
use parking_lot::Mutex;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

/// The PS2's GS draws a picture at most this wide and high.
pub const GS_SIDE: usize = 1024;
/// A race's free main memory for all the cars together (about).
const RACE_CARS_FREE: u64 = 5 << 20;
/// The game's memory in the port, and what of it a race takes with the disc's own files (about: the PS2's heap of 28.7 MB
/// without the 5 MB it has free).
pub const PORT_MEMORY: u64 = 128 << 20;
const GAME_TAKES: u64 = 24 << 20;
const JUKEBOX_GENRES: usize = 6;
const JUKEBOX_PER_GENRE: usize = 20;
const JUKEBOX_ALL: usize = 32;

/// What the mods are for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Mode {
    #[default]
    Ps2,
    Port,
}
static MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The mode the reports of the imports speak of; check() and meters() are told theirs.
pub fn set_mode(m: Mode) {
    MODE.store(m == Mode::Port, std::sync::atomic::Ordering::Relaxed);
}
pub fn mode() -> Mode {
    if MODE.load(std::sync::atomic::Ordering::Relaxed) { Mode::Port } else { Mode::Ps2 }
}

/// Something over the room.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub path: String,
    pub what: Line,
    /// The PC port has this limit too.
    pub port: bool,
}
impl Issue {
    pub fn line(&self) -> Line {
        if self.port {
            line!("%s: %s", &self.path, &self.what)
        } else {
            line!("%s: %s%s", &self.path, &self.what, line!(" (PS2 only; the port takes it)"))
        }
    }
}

/// The files that may hold pictures.
pub fn texture_files(data: &Path) -> Vec<PathBuf> {
    let mut out = vec![under(data, CAR_TEXTURES)];
    for folder in ["GLOBAL", "FRONTEND", "TRACKS"] {
        out.extend(of_kind(&data.join(folder), &["tex", "BUN"]));
    }
    out.retain(|p| stage::exists(p));
    out
}
/// A folder's files of these kinds, kind by kind.
fn of_kind(folder: &Path, ends: &[&str]) -> Vec<PathBuf> {
    let mut names = stage::listdir(folder).unwrap_or_default();
    names.sort_by_key(|n| n.to_uppercase());
    ends.iter().flat_map(|end| {
        let of = |n: &&String| n.rsplit_once('.').is_some_and(|x| x.1.eq_ignore_ascii_case(end));
        names.iter().filter(of).map(|n| folder.join(n)).collect::<Vec<_>>()
    }).collect()
}
/// How much more a file takes than the original.
fn grown(p: &Path) -> u64 {
    let old = orig(p);
    let was = std::fs::metadata(if old.is_file() { &old } else { p }).map_or(0, |m| m.len());
    stage::size(p).unwrap_or(0).saturating_sub(was)
}

// ---- the pictures --------------------------------------------------------------------------------------------------------------

#[derive(Clone)]
struct Seen {
    name: String,
    w: usize,
    h: usize,
    bpp: u8,
    /// The GS blocks it takes with its levels.
    blocks: usize,
}
/// The pictures of a file with pixels of their own, kept as long as the file is the same.
fn pictures(p: &Path) -> Arc<Vec<Seen>> {
    type Kept = FxHashMap<PathBuf, (Stamp, Arc<Vec<Seen>>)>;
    static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);
    let stamp = stage::stamp(p);
    if let Some((s, v)) = KEPT.lock().get(p) && *s == stamp {
        return v.clone();
    }
    let ts = stage::read(p).map(|b| tex::read_textures(&b)).unwrap_or_default();
    let seen = ts.iter().filter(|t| t.parent == 0).map(|t| Seen {
        name: t.name.clone(), w: t.width, h: t.height, bpp: t.bpp, blocks: tex::blocks(t, t.width, t.height, t.bpp),
    });
    let seen = Arc::new(seen.collect::<Vec<_>>());
    KEPT.lock().insert(p.into(), (stamp, seen.clone()));
    seen
}
fn picture_issues(data: &Path, mode: Mode) -> Vec<Issue> {
    // (a file as the disc has it is as the PS2 has it)
    let files: Vec<PathBuf> = texture_files(data).into_iter().filter(|p| stage::changed(p)).collect();
    let mut out = Vec::new();
    for p in files {
        let path = rel_to(&p, data);
        for t in pictures(&p).iter() {
            if mode == Mode::Port && t.w.max(t.h) > tex::MAX_SIDE {
                let what = line!("%s is %dx%d; the port draws at most %d a side", &t.name, t.w, t.h, tex::MAX_SIDE);
                out.push(Issue { path: path.clone(), what, port: true });
            } else if mode == Mode::Ps2 && t.w.max(t.h) > GS_SIDE {
                let what = line!("%s is %dx%d; the PS2's GS draws at most %d a side", &t.name, t.w, t.h, GS_SIDE);
                out.push(Issue { path: path.clone(), what, port: false });
            }
            if t.blocks > tex::MAX_VRAM_BLOCKS {
                let what = line!("%s (%dx%d, %d-bit) is over the game's texture memory for one picture (%d blocks)", &t.name, t.w, t.h, t.bpp,
                                 tex::MAX_VRAM_BLOCKS);
                out.push(Issue { path: path.clone(), what, port: true });
            }
        }
    }
    out
}

// ---- the sounds ----------------------------------------------------------------------------------------------------------------

/// Engine banks past a race's room for them, and other banks grown past the disc's.
fn sound_issues(data: &Path) -> Vec<Issue> {
    let engines = sound::engine_banks(data);
    let room = engine_room(data);
    let mut out = Vec::new();
    for b in sound::banks(data) {
        let size = stage::size(&b.msb).unwrap_or(0);
        let up = b.name.to_uppercase();
        let what = if engines.iter().any(|e| e.0 == up) || is_made(&up) {
            (size as i64 > room).then(|| {
                line!("engine bank of %d KB, a race's sound memory has room for %d KB (two players on the largest track)", size / 1024,
                      room.div_euclid(1024))
            })
        } else {
            Some(grown(&b.msb)).filter(|g| *g > 0 && stage::changed(&b.msb)).map(|g| {
                line!("grew by %d KB; the 2 MB of sound memory holds the disc's banks with little to spare", g / 1024)
            })
        };
        out.extend(what.map(|what| Issue { path: rel_to(&b.msb, data), what, port: true }));
    }
    out
}

/// The tunes' names as the file has them: from its beginning alone, it is 190 MB.
fn tune_names(data: &Path) -> Res<Option<Vec<String>>> {
    let p = under(data, MUSIC);
    if !stage::exists(&p) {
        return Ok(None);
    }
    if stage::edited(&p) {
        return Ok(Some(sound::tune_names(&stage::read(&p)?)));
    }
    let (mut f, mut b) = (std::fs::File::open(&p)?, Vec::new());
    f.by_ref().take(32).read_to_end(&mut b)?;
    let size = b.get(16..20).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()));
    f.take(size as u64).read_to_end(&mut b)?;
    Ok(Some(sound::tune_names(&b)))
}
/// The genres and how many tunes each has, in the tunes' order.
fn genres(names: &[String]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for g in names.iter().map(|n| sound::Info::of(n).genre).filter(|g| !g.is_empty()) {
        match out.iter_mut().find(|x| x.0 == g) {
            Some(x) => x.1 += 1,
            None => out.push((g, 1)),
        }
    }
    out
}
fn music_issues(data: &Path, names: Option<&[String]>) -> Res<Vec<Issue>> {
    let read = match names {
        None if stage::changed(&under(data, MUSIC)) => tune_names(data)?.unwrap_or_default(),
        _ => Vec::new(),
    };
    let names = names.unwrap_or(&read);
    let genres = genres(names);
    let mut out = Vec::new();
    if genres.len() > JUKEBOX_GENRES {
        out.push(line!("%d genres; the game has room for %d", genres.len(), JUKEBOX_GENRES));
    }
    for (g, k) in genres.iter().filter(|g| g.1 > JUKEBOX_PER_GENRE) {
        out.push(line!("%d tracks in %s; the game has room for %d a genre", *k, g, JUKEBOX_PER_GENRE));
    }
    if names.len() > JUKEBOX_ALL {
        out.push(line!("%d tracks; the game has room for %d in all", names.len(), JUKEBOX_ALL));
    }
    Ok(out.into_iter().map(|what| Issue { path: MUSIC.into(), what, port: false }).collect())
}

// ---- the cars ------------------------------------------------------------------------------------------------------------------

/// What the cars' files grew by, the most first: every car's GEOMETRY.geo, the shared CARS/TEXTURES.tex, and GLOBALB, where the
/// colours added to cars are (the game has it in memory whole).
fn cars_grown(data: &Path) -> Vec<(String, u64)> {
    let top = data.join("CARS");
    let mut folders = stage::listdir(&top).unwrap_or_default();
    folders.sort_by_key(|n| n.to_uppercase());
    let files = folders.iter().map(|c| top.join(c).join("GEOMETRY.geo")).chain([CAR_TEXTURES, GLOBALB].map(|f| under(data, f)));
    let mut out: Vec<(String, u64)> = files.filter(|p| stage::exists(p) && stage::changed(p)).map(|p| (rel_to(&p, data), grown(&p)))
        .filter(|g| g.1 > 0).collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.1));
    out
}
fn car_issues(data: &Path, mode: Mode) -> Vec<Issue> {
    let parts = cars_grown(data);
    let all: u64 = parts.iter().map(|p| p.1).sum();
    if all <= if mode == Mode::Port { PORT_MEMORY - GAME_TAKES } else { RACE_CARS_FREE } {
        return Vec::new();
    }
    let most = Line::joined(parts.iter().take(3).map(|(p, g)| line!("%s +%d KB", p, g / 1024)), ", ");
    let what = if mode == Mode::Port {
        line!("the car files grew by %.1f MB, the game has %d MB of memory in the port and takes about %d MB itself (most: %s)", mb(all), PORT_MEMORY >> 20,
              GAME_TAKES >> 20, most)
    } else {
        line!("the car files grew by %.1f MB, a race has about %d MB free for all the cars (most: %s)", mb(all), RACE_CARS_FREE >> 20, most)
    };
    vec![Issue { path: "CARS".into(), what, port: true }]
}
fn mb(n: u64) -> f64 {
    n as f64 / 1048576.0
}

/// Everything over the room. `music`: the tunes' names as the Music page has them while they are not saved.
pub fn check(data: &Path, music: Option<&[String]>, mode: Mode) -> Vec<Issue> {
    let mut out = picture_issues(data, mode);
    out.extend(sound_issues(data));
    if mode == Mode::Ps2 {
        // (a file that cannot be read is no reason to stop the others)
        out.extend(music_issues(data, music).unwrap_or_else(|e| vec![Issue { path: MUSIC.into(), what: line!("not checked (%s)", e), port: true }]));
    }
    out.extend(car_issues(data, mode));
    out
}

// ---- how full each room is -----------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit {
    Mb,
    Kb,
    Blocks,
    Tracks,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Ok,
    /// Past the tool's own margin.
    Warn,
    /// Past the room.
    Over,
}
/// One room and how full it is: its parts in their order, the tool's own margin.
#[derive(Clone, Debug, PartialEq)]
pub struct Meter {
    pub label: Line,
    pub room: u64,
    unit: Unit,
    pub parts: Vec<(Line, u64)>,
    pub warn: Option<u64>,
    /// The PC port has this room too.
    pub port: bool,
    note: Line,
}
impl Meter {
    pub fn used(&self) -> u64 {
        self.parts.iter().map(|p| p.1).sum()
    }
    fn number(&self, n: u64) -> Line {
        match self.unit {
            Unit::Mb => line!("%.2f", mb(n)),
            Unit::Kb => line!("%d", n / 1024),
            _ => line!("%d", n),
        }
    }
    pub fn amount(&self, n: u64) -> Line {
        match self.unit {
            Unit::Mb => line!("%.2f MB", mb(n)),
            Unit::Kb => line!("%d KB", n / 1024),
            Unit::Blocks => line!("%d %s", n, line!("blocks")),
            Unit::Tracks => line!("%d %s", n, line!("tracks")),
        }
    }
    /// "1.41 of 1.75 MB", its note after it.
    pub fn text(&self) -> Line {
        line!("%s of %s%s", self.number(self.used()), self.amount(self.room), line!(" · %s", &self.note))
    }
    pub fn level(&self) -> Level {
        match self.used() {
            n if n > self.room => Level::Over,
            n if self.warn.is_some_and(|w| n > w) => Level::Warn,
            _ => Level::Ok,
        }
    }
}

/// The race's sound memory: the system's start, COMMON, INGAME, the largest track's bank and two players' engines (the
/// largest banks: a split screen), up to the stream buffers at SPU_TOP.
fn sound_meter(data: &Path) -> Meter {
    let engines = sound::engine_banks(data);
    let banks: Vec<(u64, String)> = sound::banks(data).into_iter().map(|b| (stage::size(&b.msb).unwrap_or(0), b.name)).collect();
    let is_engine = |n: &str| engines.iter().any(|e| e.0 == n) || is_made(n);
    let named = |n: &str| banks.iter().find(|b| b.1 == n).map_or(0, |b| b.0);
    let shared = ["COMMON", "INGAME", "FRONTEND"];
    let track = banks.iter().filter(|b| !is_engine(&b.1) && !shared.contains(&&b.1[..])).max().cloned().unwrap_or_default();
    let mut motors: Vec<&(u64, String)> = banks.iter().filter(|b| is_engine(&b.1.to_uppercase())).collect();
    motors.sort_by(|a, b| b.cmp(a));
    let mut parts = vec![(line!("system"), SPU_START), (Line::plain("COMMON"), named("COMMON")), (Line::plain("INGAME"), named("INGAME")),
                         (line!("track %s", &track.1), track.0)];
    parts.extend(motors.iter().take(2).map(|m| (line!("engine %s", &m.1), m.0)));
    Meter {
        label: line!("Sound memory"), room: SPU_TOP, unit: Unit::Kb, parts, warn: Some(SPU_TOP - 2 * SPU_MARGIN), port: true,
        note: line!("largest track, two players on the two largest engines"),
    }
}
fn music_meter(data: &Path, names: Option<&[String]>) -> Option<Meter> {
    let read = if names.is_none() { tune_names(data).ok()?? } else { Vec::new() };
    let names = names.unwrap_or(&read);
    let genres = genres(names);
    let most = genres.iter().map(|g| g.1).max().unwrap_or(0);
    Some(Meter {
        label: line!("Jukebox"), room: JUKEBOX_ALL as u64, unit: Unit::Tracks, parts: vec![(line!("tracks"), names.len() as u64)], warn: None,
        port: false,
        note: line!("%d of %d genres, at most %d of %d in a genre", genres.len(), JUKEBOX_GENRES, most, JUKEBOX_PER_GENRE),
    })
}
fn cars_meter(data: &Path, mode: Mode) -> Meter {
    let mut parts: Vec<(Line, u64)> = cars_grown(data).into_iter().map(|(p, n)| (Line::plain(p), n)).collect();
    if mode == Mode::Port {
        parts.insert(0, (line!("the game itself, about"), GAME_TAKES));
        return Meter { label: line!("Game memory"), room: PORT_MEMORY, unit: Unit::Mb, parts, warn: None, port: true, note: line!("the game itself and what the car files grew by") };
    }
    Meter { label: line!("Car files grown"), room: RACE_CARS_FREE, unit: Unit::Mb, parts, warn: None, port: true, note: line!("a race's free memory, about") }
}
/// The largest picture of these files (of those whose name begins so): its blocks of the most the game takes for one.
fn pictures_meter(files: &[PathBuf], label: Line, begins: &str, mode: Mode) -> Option<Meter> {
    let each: Vec<Arc<Vec<Seen>>> = files.par_iter().map(|p| pictures(p)).collect();
    let mut best: Option<&Seen> = None;
    for t in each.iter().flat_map(|e| e.iter()).filter(|t| t.name.to_uppercase().starts_with(begins)) {
        if best.is_none_or(|b| t.blocks > b.blocks) {
            best = Some(t);
        }
    }
    let t = best?;
    let side = if mode == Mode::Port { line!("sides up to %d", tex::MAX_SIDE) } else if t.w.max(t.h) > GS_SIDE { line!("PS2 only: over the GS's %d a side", GS_SIDE) } else { line!("sides up to %d", GS_SIDE) };
    Some(Meter {
        label, room: tex::MAX_VRAM_BLOCKS as u64, unit: Unit::Blocks, parts: vec![(Line::plain(&t.name[..]), t.blocks as u64)], warn: None,
        port: true, note: line!("largest %s %dx%d, %s", &t.name, t.w, t.h, side),
    })
}

/// What is looked at: its rooms are shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    /// All the cars, and the pictures of one.
    Cars(Option<String>),
    Donor,
    Textures(String),
    Screens,
    Sounds,
    /// The tunes' names as the page has them; none: the file's.
    Music(Option<Vec<String>>),
}
pub fn meters(data: &Path, of: &Of, mode: Mode) -> Vec<Meter> {
    match of {
        Of::Cars(None) => vec![cars_meter(data, mode)],
        Of::Cars(Some(car)) => {
            let files = CAR_TEXTURE_FILES.map(|f| under(data, f));
            let pics = pictures_meter(&files, line!("Pictures of %s", car), &format!("{}_", car.to_uppercase()), mode);
            [Some(cars_meter(data, mode)), pics].into_iter().flatten().collect()
        }
        Of::Donor => vec![cars_meter(data, mode), sound_meter(data)],
        Of::Textures(rel) => pictures_meter(&[under(data, rel)], line!("Pictures"), "", mode).into_iter().collect(),
        Of::Screens => pictures_meter(&of_kind(&data.join("FRONTEND"), &["tex", "BUN"]), line!("Menu pictures"), "", mode).into_iter().collect(),
        Of::Sounds => vec![sound_meter(data)],
        // (the port has no count of its own)
        Of::Music(_) if mode == Mode::Port => Vec::new(),
        Of::Music(names) => music_meter(data, names.as_deref()).into_iter().collect(),
    }
}
