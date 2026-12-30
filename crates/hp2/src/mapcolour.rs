//! The colours of a race's minimap. The road and the ground under it are pictures of the game: TRACK<n>_MAP in each track's file,
//! white with a black edge, and MAPBACK in INGAMEB; they are painted by their palettes alone, so that the pictures stay to the last
//! pixel, and the game's own colours come back the same to the last byte. The colours of the marks (cars, the start line, roadblocks) are in the
//! game's code: only the PC port can have others, by the lines of data\replace\minimap.ini, "rival = #FF6900".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rayon::prelude::*;

use crate::history::under;
use crate::pic::Pic;
use crate::quant::Rgba;
use crate::stage::{self, Bytes, Files};
use crate::tex::{self, Texture};
use crate::{Res, sharp};

pub type Rgb = [u8; 3];

/// The file of the race's HUD.
pub const HUD: &str = "GLOBAL/INGAMEB.BUN";
const GROUND: &str = "MAPBACK";
pub const MARKS_FILE: &str = "replace/minimap.ini";

/// A mark on the map.
pub struct Mark {
    /// Its name in the port's file.
    pub key: &'static str,
    /// The game's colour of it: 128 is its picture as it is.
    word: Rgb,
    /// How light its picture is: the cars' are white, the start line's and the roadblocks' grey.
    light: u8,
}
const fn mark(key: &'static str, word: Rgb, light: u8) -> Mark {
    Mark { key, word, light }
}
/// In the game's order (TrackMapMarkerTypes, TrackMap::InitTrackMapModeInfo).
pub const MARKS: [Mark; 9] = [
    mark("player1", [172, 53, 0], 255), mark("player2", [75, 85, 255], 255), mark("cop_player", [0, 0, 255], 255),
    mark("rival", [0, 100, 0], 255), mark("cop", [0, 0, 128], 255), mark("ghost", [128, 128, 0], 255),
    mark("start", [172, 53, 0], 131), mark("pursued", [0, 64, 122], 255), mark("roadblock", [0, 0, 192], 131),
];
/// The marks' colours as they are seen.
pub type Marks = [Rgb; MARKS.len()];
impl Mark {
    fn seen(&self) -> Rgb {
        self.word.map(|w| (w as f64 * self.light as f64 / 128.0).round().min(255.0) as u8)
    }
    /// What its picture is multiplied by to be seen so.
    pub fn times(&self, seen: Rgb) -> [f64; 3] {
        if seen == self.seen() { self.word.map(|w| w as f64 / 128.0) } else { seen.map(|c| c as f64 / self.light as f64) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub struct Colours {
    pub road: Rgb,
    /// With how much it hides.
    pub ground: Rgba,
    pub marks: Marks,
}
/// Some of them, chosen anew.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Road(Rgb),
    Ground(Rgba),
    Marks(Marks),
}
impl Colours {
    pub fn with(mut self, p: Part) -> Colours {
        match p {
            Part::Road(c) => self.road = c,
            Part::Ground(c) => self.ground = c,
            Part::Marks(m) => self.marks = m,
        }
        self
    }
}

// ---- a picture and its colour ------------------------------------------------------------------------------------------------

/// The colour a picture goes by: the lightest of what is not seen through. So the port finds it too (native_tex.cpp).
fn main_of(px: impl Iterator<Item = Rgba>) -> Option<Rgba> {
    let light = |c: &Rgba| c[..3].iter().map(|v| *v as u32).sum::<u32>();
    px.max_by_key(|c| (c[3] >= 192, c[3] > 0, light(c), c[3]))
}
/// A colour of a picture that goes by `from` when it goes by `to`.
fn repaint(c: Rgba, from: Rgba, to: Rgba) -> Rgba {
    let most = |c: Rgba| c[..3].iter().copied().max().unwrap() as f64;
    std::array::from_fn(|i| {
        let much = if from[i] > 0 { c[i] as f64 / from[i] as f64 } else if i < 3 && most(from) > 0.0 { most(c) / most(from) } else { 1.0 };
        (much * to[i] as f64).round().min(255.0) as u8
    })
}
/// One's own picture painted so dark could not be told from its edge any more.
fn not_lost(to: Rgba) -> Rgba {
    const LEAST: u8 = 8;
    if to[..3].iter().all(|c| *c < LEAST) { [LEAST, LEAST, LEAST, to[3]] } else { to }
}
/// A picture painted so that it goes by `to`. (Of no use when the picture as the disc has it is at hand.)
pub fn painted(p: &Pic, to: Rgba) -> Pic {
    let Some(from) = main_of(p.pixels()) else { return p.clone() };
    if from == to { p.clone() } else { p.map(|c| repaint(c, from, to)) }
}

fn find(b: &[u8], name: &str) -> Option<Texture> {
    tex::read_textures(b).into_iter().find(|t| t.name.eq_ignore_ascii_case(name))
}
/// Half of the alpha is lost in the game's pictures.
fn tidy(c: Rgba) -> Rgba {
    tex::twice(tex::gs_alpha(c))
}
/// A file with a texture painted: with the disc's pixels by the disc's palette, whatever it was painted before. None: it is so.
/// alpha: `to` says how much it hides too.
fn paint(b: &[u8], disc: Option<&[u8]>, name: &str, to: Rgba, alpha: bool) -> Res<Option<Vec<u8>>> {
    let Some(t) = find(b, name) else { return Ok(None) };
    let mut new = b.to_vec();
    let whole = |from: Rgba| if alpha { to } else { [to[0], to[1], to[2], from[3]] };
    if !matches!(t.bpp, 4 | 8) {
        let Some(p) = tex::decode(&t, b) else { return Ok(None) };
        let to = whole(main_of(p.pixels()).unwrap_or_default());
        tex::encode_into(&mut new, &t, &painted(&p, not_lost(to)), false)?;
        return Ok((new != b).then_some(new));
    }
    let of_disc = disc.and_then(|d| Some((d, find(d, name)?))).filter(|(d, o)| o.same_shape(&t) && o.raw(d).0 == t.raw(b).0);
    let own = of_disc.is_none();
    let (base, of) = of_disc.unwrap_or((b, t.clone()));
    let pal: Vec<Rgba> = tex::palette(&of, base).into_iter().map(tex::twice).collect();
    let used = tex::indices(&of, base, 0).unwrap_or_default();
    let mut there = vec![false; pal.len()];
    used.iter().for_each(|i| if let Some(x) = there.get_mut(*i as usize) { *x = true });
    let Some(from) = main_of(pal.iter().zip(&there).filter(|x| *x.1).map(|x| *x.0)) else { return Ok(None) };
    let to = if own { not_lost(whole(from)) } else { whole(from) };
    let made: Vec<Rgba> = if from == to { tex::palette(&of, base) } else {
        // (what no pixel has stays)
        pal.iter().zip(&there).zip(tex::palette(&of, base)).map(|((c, there), was)| if *there { tex::gs_alpha(repaint(*c, from, to)) } else { was }).collect()
    };
    tex::write_palette(&mut new, &t, &made);
    Ok((new != b).then_some(new))
}

// ---- the game's files ----------------------------------------------------------------------------------------------------------

/// The tracks' files, and the picture in each.
fn tracks(data: &Path) -> impl Iterator<Item = (PathBuf, String)> {
    (11..=66).map(|n| (under(data, &format!("TRACKS/TEX{n}TRACK.tex")), format!("TRACK{n}_MAP"))).filter(|t| stage::exists(&t.0))
}

/// The pictures the map is drawn of: the first track's, as an example, and the ground.
#[derive(Clone)]
pub struct Pictures {
    pub track: Arc<Pic>,
    pub ground: Arc<Pic>,
}
impl Pictures {
    pub fn read(data: &Path) -> Option<Pictures> {
        Pictures::by(data, stage::read)
    }
    fn by(data: &Path, read: impl Fn(&Path) -> Res<Bytes>) -> Option<Pictures> {
        let shown = |p: &Path, name: &str| {
            let b = read(p).ok()?;
            tex::shown(&find(&b, name)?, &b, 0).map(Arc::new)
        };
        Some(Pictures { track: tracks(data).find_map(|t| shown(&t.0, &t.1))?, ground: shown(&under(data, HUD), GROUND)? })
    }
    pub fn road(&self) -> Rgba {
        main_of(self.track.pixels()).unwrap_or_default()
    }
    fn colours(&self, marks: Marks) -> Colours {
        let [r, g, b, _] = self.road();
        Colours { road: [r, g, b], ground: main_of(self.ground.pixels()).unwrap_or_default(), marks }
    }
    /// The same in other colours.
    pub fn painted(&self, c: &Colours) -> Pictures {
        let [r, g, b] = c.road;
        let again = |p: &Arc<Pic>, to: Rgba| if main_of(p.pixels()) == Some(to) { p.clone() } else { Arc::new(painted(p, to)) };
        Pictures { track: again(&self.track, [r, g, b, self.road()[3]]), ground: again(&self.ground, c.ground) }
    }
}

/// The colours as they will be. None: this game has no such pictures.
pub fn read(data: &Path) -> Option<Colours> {
    Some(Pictures::read(data)?.colours(read_marks(data)))
}
/// Those of the game.
pub fn original(data: &Path) -> Option<Colours> {
    Some(Pictures::by(data, stage::original)?.colours(MARKS.map(|m| m.seen())))
}
pub fn read_marks(data: &Path) -> Marks {
    let mut out = MARKS.map(|m| m.seen());
    let p = under(data, MARKS_FILE);
    let Some(b) = stage::exists(&p).then(|| stage::read(&p).ok()).flatten() else { return out };
    for line in String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').lines() {
        let Some((name, c)) = line.split_once('=') else { continue };
        let which = MARKS.iter().position(|m| m.key.eq_ignore_ascii_case(name.trim()));
        if let (Some(i), Some(c)) = (which, hex(c.trim())) {
            out[i] = c;
        }
    }
    out
}
/// #RRGGBB.
fn hex(s: &str) -> Option<Rgb> {
    let s = s.strip_prefix('#').filter(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
fn marks_text(m: &Marks) -> String {
    let own: Vec<String> = MARKS.iter().zip(m).filter(|(k, c)| k.seen() != **c).map(|(k, [r, g, b])| format!("{} = #{r:02X}{g:02X}{b:02X}\r\n", k.key)).collect();
    if own.is_empty() { String::new() } else { format!("; The colours of the marks on the minimap, for the PC port.\r\n{}", own.concat()) }
}

/// The files a choice changes, made of what they are now.
pub(crate) fn files(data: &Path, part: &Part) -> Res<Files> {
    let sharper = |name: &str, to: Rgba, alpha: bool| -> Res<Option<(PathBuf, Vec<u8>)>> {
        let (Some(at), Some(p)) = (sharp::path_of(data, name), sharp::read(data, name)) else { return Ok(None) };
        let is = main_of(p.pixels()).unwrap_or_default();
        let to = not_lost(if alpha { to } else { [to[0], to[1], to[2], is[3]] });
        Ok(if is == to { None } else { Some((at, painted(&p, to).png_bytes()?)) })
    };
    match part {
        Part::Road([r, g, b]) => {
            // (the stage is this thread's: what is read is read here)
            let to = [*r, *g, *b, 255];
            let all: Vec<_> = tracks(data).map(|(p, name)| Ok((stage::read(&p)?, stage::original(&p).ok(), p, name))).collect::<Res<_>>()?;
            let made: Vec<Option<(PathBuf, Vec<u8>)>> = all.par_iter()
                .map(|(b, disc, p, name)| Ok(paint(b, disc.as_ref().map(|d| &d[..]), name, to, false)?.map(|b| (p.clone(), b))))
                .collect::<Res<_>>()?;
            let mut out: Files = made.into_iter().flatten().collect();
            for (_, _, _, name) in &all {
                out.extend(sharper(name, to, false)?);
            }
            Ok(out)
        }
        Part::Ground(c) => {
            let (p, to) = (under(data, HUD), tidy(*c));
            let b = paint(&stage::read(&p)?, stage::original(&p).ok().as_ref().map(|d| &d[..]), GROUND, to, true)?;
            Ok(b.map(|b| (p, b)).into_iter().chain(sharper(GROUND, to, true)?).collect())
        }
        Part::Marks(m) => {
            let (p, new) = (under(data, MARKS_FILE), marks_text(m).into_bytes());
            let is = if stage::exists(&p) { stage::read(&p)?.to_vec() } else { Vec::new() };
            Ok(if read_marks(data) == *m || is == new { Files::new() } else { vec![(p, new)] })
        }
    }
}
