//! The menus' screens ("Flailer"): FRONTEND\FRONTB.BUN, GLOBAL\GLOBALB.BUN and GLOBAL\INGAMEB.BUN, chunk 0x80010200.
//!
//! A screen (0x80010201) is a header (0x10203: +8 name hash, +24/26 640x480, +28 the number of objects) and its objects:
//! pictures (0x10210, 144 bytes) and texts (0x10212, 100 bytes and MaxChars). Every object (docs flailer-ui.md "Retail"):
//! +8 name hash, +12 group hash, +16 char[24] name, +40 s8 type (1 text, 2 picture), +41 visible, +42 layer 0..28, +48 x,
//! +52 y (640x480), +56 scale x, +60 scale y, +64 rotation, +68 animation. A picture: +80 texture hash, +88 four corner
//! colours, +112 eight UV floats; it is drawn texture width x scale x by height x scale y. A text: +80 font hash,
//! +84 MaxChars, +88 format (1 right, 2 left, 4 centred, 8 dark box, 0x10 clip, 0x20 wrap, 0x40 fixed width), +92 colour,
//! +96 text id (0: the text at +100). Colours are bytes R, G, B, A with 0x80 as full. Layers draw back to front 24..20,
//! 15..0, 19..16, 28..25.
//!
//! Everything is changed in place: no field changes size, so the files keep theirs. Slides, blurbs and the drifting
//! background are the game's code; objects it moves are placed by the code whatever their numbers say.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;

use crate::assets::Pictures;
use crate::chunk::*;
use crate::history::under;
use crate::hudmap::Map;
use crate::pic::{Filter, Pic};
use crate::text::{self, LANGUAGES};
use crate::{Fault, Res, bail, fault, stage};

const FLAILER: u32 = 0x80010200;
const SCREEN: u32 = 0x80010201;
const SCREEN_HEAD: u32 = 0x00010203;
const BITMAP: u32 = 0x00010210;
const TEXT: u32 = 0x00010212;
const FONT: u32 = 0x00015010;

pub const FILES: [&str; 3] = ["FRONTEND/FRONTB.BUN", "GLOBAL/GLOBALB.BUN", "GLOBAL/INGAMEB.BUN"];
pub const PICTURE_FILES: [&str; 6] =
    ["FRONTEND/FRONTB.BUN", "GLOBAL/GLOBALB.BUN", "GLOBAL/INGAMEB.BUN", "FRONTEND/TSELECT.tex", "GLOBAL/DYNTEX.tex", "GLOBAL/HUDTEX.tex"];

const NAMES: [(u32, &str); 53] = [
    // (the HUD of a race: for one player, and of each of two)
    (0xf1f1f8e5, "HUD"), (0xa8eb7af0, "HUD_PLAYER_1"), (0x6283be92, "HUD_PLAYER_2"),
    (0xae0f8aa1, "NEW_MAIN_MENU"), (0x5b35f533, "COPS_ON_MODE_SELECT"), (0x033e7771, "COPS_OFF_MODE_SELECT"), (0xb5074ab4, "SELECT_CAR"),
    (0x15417b53, "SELECT_TRACK"), (0x2d62cfe2, "CHALLENGE"), (0xb5761d00, "TITLE_SCREEN"), (0x95ad096b, "OPTIONS"), (0x8bc68340, "DISPLAY_OPTIONS"),
    (0xe116761c, "AUDIO_OPTIONS"), (0x617a4e0a, "USERNAME_OPTIONS"), (0x632b068e, "LANGUAGE_OPTIONS"), (0x8bd5060b, "JOYSTICK_PRECONFIG"),
    (0x037f3133, "POPUP"), (0x41c2fdc3, "SELECT_CAR_DIALOG"), (0xe55f1297, "CHALLENGE_BE_A_COP"), (0xd1eadbca, "RACE_SETUP"),
    (0x18dc8e52, "SELECT_CAR_2P"), (0x28891a22, "CUSTOMIZE_HUD"), (0xb6657464, "JOYSTICK_CONFIG"), (0xa4031ef6, "JOYSTICK_CALIBRATION"),
    (0xddf09124, "CALIBRATE_DISPLAY"), (0x7ab428c1, "CALIBRATE_DISPLAY_OFFSET"), (0x95b2b627, "JUKEBOX"),
    // the port's own pages (pcmenu.cpp: the page's name in capitals, spaces as _)
    (0x1589cfa8, "PC_LANGUAGES (port)"), (0xff14bf35, "PC_PROFILES (port)"), (0x90d06622, "PC_GRAPHICS (port)"), (0xa282ac05, "PC_RESOLUTION (port)"),
    (0x01862ce7, "PC_ADVANCED (port)"), (0x113f3365, "PC_ANTIALIASING (port)"), (0x177b6505, "PC_CONTROLS (port)"), (0x9024d262, "PC_KEYBOARD (port)"),
    (0x11e4d6af, "PC_PLAYER_2 (port)"), (0xc102edc3, "PC_KEYBOARD_P2 (port)"), (0xdd8ef420, "PC_GAMEPAD (port)"),
    (0x704bd6c8, "PC_EXTRAS (port)"), (0x6a777de9, "PC_CHEATS (port)"), (0x480c8c31, "PC_CHEATS_CARS (port)"), (0x88ed40d2, "PC_CHEATS_COP_CARS (port)"),
    (0xce2a8408, "PC_CHEATS_EFFECTS (port)"), (0xa6322330, "PC_CHEATS_TRACKS (port)"), (0x72942ffd, "PC_GPU (port)"), (0xec67e188, "PC_RENDERER (port)"),
    (0x496c8f7f, "PC_LAYOUT_1 (port)"), (0x496c8f80, "PC_LAYOUT_2 (port)"), (0x68fa8a36, "PC_PAD_1 (port)"), (0x68fa8a37, "PC_PAD_2 (port)"),
    (0xbcf60b56, "PC_WHEEL_1 (port)"), (0xbcf60b57, "PC_WHEEL_2 (port)"), (0x694ade54, "PC_TOUCH (port)"),
];

/// What an object shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Picture { texture: u32, colours: [u32; 4], uvs: [f32; 8] },
    /// `own`: the text at +100, for a text id of 0; the bytes it may be long.
    Text { font: u32, max_chars: u32, format: u32, colour: u32, text_id: i32, own: Vec<u8>, room: usize },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    /// Its payload's place in the file.
    pub at: usize,
    pub hash: u32,
    pub name: String,
    pub visible: i8,
    pub layer: i8,
    pub x: f32,
    pub y: f32,
    pub scale: [f32; 2],
    pub rotation: i32,
    pub animation: i32,
    pub shown: Shown,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub hash: u32,
    pub objects: Vec<Object>,
}

impl Screen {
    pub fn name(&self) -> String {
        NAMES.iter().find(|n| n.0 == self.hash).map_or_else(|| format!("SCREEN_{:08X}", self.hash), |n| n.1.into())
    }
}

impl Object {
    fn read(b: &[u8], c: &Chunk) -> Object {
        let p = c.body();
        let (u, f) = (|o: usize| u32_at(b, p + o), |o: usize| f32_at(b, p + o));
        let shown = if c.id == BITMAP {
            Shown::Picture { texture: u(80), colours: std::array::from_fn(|i| u(88 + 4 * i)), uvs: std::array::from_fn(|i| f(112 + 4 * i)) }
        } else {
            let room = (u(84) as usize).min(c.size.saturating_sub(100));
            let own = b[p + 100..p + 100 + room].split(|c| *c == 0).next().unwrap().to_vec();
            Shown::Text { font: u(80), max_chars: u(84), format: u(88), colour: u(92), text_id: u(96) as i32, own, room }
        };
        Object {
            at: p,
            hash: u(8),
            name: name_at(b, p + 16, 24),
            visible: b[p + 41] as i8,
            layer: b[p + 42] as i8,
            x: f(48),
            y: f(52),
            scale: [f(56), f(60)],
            rotation: u(64) as i32,
            animation: u(68) as i32,
            shown,
        }
    }
    pub fn texture(&self) -> Option<u32> {
        if let Shown::Picture { texture, .. } = self.shown { Some(texture) } else { None }
    }
    /// Its numbers back into the file (the names, the hashes and what a text may be long stay).
    pub fn write(&self, b: &mut [u8]) {
        let p = self.at;
        b[p + 41] = self.visible as u8;
        b[p + 42] = self.layer as u8;
        [self.x, self.y, self.scale[0], self.scale[1]].iter().enumerate().for_each(|(i, v)| put_f32(b, p + 48 + 4 * i, *v));
        put_u32(b, p + 64, self.rotation as u32);
        match &self.shown {
            Shown::Picture { texture, colours, uvs } => {
                put_u32(b, p + 80, *texture);
                colours.iter().enumerate().for_each(|(i, c)| put_u32(b, p + 88 + 4 * i, *c));
                uvs.iter().enumerate().for_each(|(i, v)| put_f32(b, p + 112 + 4 * i, *v));
            }
            Shown::Text { font, format, colour, text_id, own, room, .. } => {
                [(80, *font), (88, *format), (92, *colour), (96, *text_id as u32)].iter().for_each(|(o, v)| put_u32(b, p + o, *v));
                let was = b[p + 100..p + 100 + room].split(|c| *c == 0).next().unwrap();
                if was != &own[..] {
                    let n = own.len().min(room.saturating_sub(1));
                    b[p + 100..p + 100 + room].fill(0);
                    b[p + 100..p + 100 + n].copy_from_slice(&own[..n]);
                }
            }
        }
    }
}

/// The screens of a file.
pub fn read_screens(buf: &[u8]) -> Res<Vec<Screen>> {
    let mut out = Vec::new();
    for f in all_chunks(buf)?.iter().filter(|c| c.id == FLAILER) {
        for s in f.inside(buf)?.iter().filter(|c| c.id == SCREEN) {
            let mut screen = Screen { hash: 0, objects: Vec::new() };
            for c in s.inside(buf)? {
                match c.id {
                    SCREEN_HEAD => screen.hash = u32_at(buf, c.body() + 8),
                    BITMAP | TEXT => screen.objects.push(Object::read(buf, &c)),
                    _ => {}
                }
            }
            out.push(screen);
        }
    }
    Ok(out)
}

// ---- what the page changes -----------------------------------------------------------------------------------------------------

/// A field of an object.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Part {
    X,
    Y,
    ScaleX,
    ScaleY,
    Layer,
    Visible,
    /// A text's, or all four corners of a picture.
    Colour,
    /// A text's own words, for a text id of 0.
    Own,
    TextId,
    Texture,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Val {
    Number(f64),
    Corners([u32; 4]),
    Words(Vec<u8>),
}
pub const LAYERS: (i32, i32) = (0, 28);

impl Object {
    pub fn get(&self, part: Part) -> Val {
        let n = |v: f64| Val::Number(v);
        match (part, &self.shown) {
            (Part::X, _) => n(self.x as f64),
            (Part::Y, _) => n(self.y as f64),
            (Part::ScaleX, _) => n(self.scale[0] as f64),
            (Part::ScaleY, _) => n(self.scale[1] as f64),
            (Part::Layer, _) => n(self.layer as f64),
            (Part::Visible, _) => n(self.visible as f64),
            (Part::Colour, Shown::Text { colour, .. }) => n(*colour as f64),
            (Part::Colour, Shown::Picture { colours, .. }) => Val::Corners(*colours),
            (Part::Own, Shown::Text { own, .. }) => Val::Words(own.clone()),
            (Part::TextId, Shown::Text { text_id, .. }) => n(*text_id as f64),
            (Part::Texture, Shown::Picture { texture, .. }) => n(*texture as f64),
            _ => n(0.0),
        }
    }
    /// Refused when it does not fit.
    pub fn set(&mut self, part: Part, v: &Val) -> Res<()> {
        let unfit = || fault!("The number does not fit.");
        let float = |to: &mut f32, v: f64| {
            *to = v as f32;
            if to.is_finite() { Ok(()) } else { Err(unfit()) }
        };
        let name = self.name.clone();
        match (part, v, &mut self.shown) {
            (Part::X, Val::Number(v), _) => float(&mut self.x, *v)?,
            (Part::Y, Val::Number(v), _) => float(&mut self.y, *v)?,
            (Part::ScaleX, Val::Number(v), _) => float(&mut self.scale[0], *v)?,
            (Part::ScaleY, Val::Number(v), _) => float(&mut self.scale[1], *v)?,
            (Part::Layer, Val::Number(v), _) => {
                if !(LAYERS.0 as f64..=LAYERS.1 as f64).contains(v) {
                    bail!("the layer is a number from %d to %d", LAYERS.0, LAYERS.1);
                }
                self.layer = *v as i8;
            }
            (Part::Visible, Val::Number(v), _) => self.visible = *v as i8,
            (Part::Colour, Val::Number(v), Shown::Text { colour, .. }) => *colour = *v as u32,
            (Part::Colour, Val::Corners(v), Shown::Picture { colours, .. }) => *colours = *v,
            (Part::TextId, Val::Number(v), Shown::Text { text_id, .. }) => {
                if v.abs() > i32::MAX as f64 {
                    return Err(unfit());
                }
                *text_id = *v as i32;
            }
            (Part::Texture, Val::Number(v), Shown::Picture { texture, .. }) => *texture = *v as u32,
            (Part::Own, Val::Words(v), Shown::Text { own, room, .. }) => {
                if v.len() >= *room {
                    bail!("%s holds %d characters", name, room.saturating_sub(1));
                }
                *own = v.clone();
            }
            _ => return Err(unfit()),
        }
        Ok(())
    }
}
/// A stored colour (R in the lowest byte) as RRGGBBAA, and back: the same swap.
pub fn rgba_word(c: u32) -> u32 {
    c.swap_bytes()
}
/// What was typed for a field, as the field takes it.
pub fn typed(o: &Object, lib: &Library, part: Part, text: &str) -> Res<Val> {
    let cut = |n: usize| text.chars().take(n).collect::<String>();
    let need = || -> Fault { fault!("A number is needed, not %s.", cut(20)) };
    match part {
        Part::Own => {
            let b: Option<Vec<u8>> = text.chars().map(|c| u8::try_from(c as u32).ok()).collect();
            b.map(Val::Words).ok_or_else(|| fault!("The game's letters have no %s here.", cut(20)))
        }
        Part::Colour => {
            let v = Some(text).filter(|t| t.len() == 8 && t.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|t| u32::from_str_radix(t, 16).ok());
            let c = rgba_word(v.ok_or_else(|| fault!("A colour is eight signs, RRGGBBAA: FF000080 is a full red."))?);
            Ok(if o.texture().is_some() { Val::Corners([c; 4]) } else { Val::Number(c as f64) })
        }
        Part::Texture => {
            let hit = lib.pics.hashes.get(&text.to_uppercase());
            hit.map(|h| Val::Number(*h as f64)).ok_or_else(|| fault!("There is no picture %s.", cut(24)))
        }
        Part::Layer | Part::TextId | Part::Visible => text.trim().parse::<i64>().map(|v| Val::Number(v as f64)).map_err(|_| need()),
        _ => text.trim().replace(',', ".").parse().ok().filter(|v: &f64| !v.is_nan()).map(Val::Number).ok_or_else(need),
    }
}

// ---- the screens drawn ---------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Glyph {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    advance: f64,
    offset: f64,
}
#[derive(Clone, Debug)]
pub struct Font {
    sheet: u32,
    glyphs: FxHashMap<u16, Glyph>,
    height: f64,
}
impl Font {
    fn advance(&self, c: u8) -> f64 {
        self.glyphs.get(&(c as u16)).map_or(8.0, |g| g.advance)
    }
    fn wide(&self, line: &[u8]) -> f64 {
        line.iter().fold(0.0, |w, c| w + self.advance(*c))
    }
}
fn read_fonts(buf: &[u8], out: &mut FxHashMap<u32, Font>) -> Res<()> {
    for c in all_chunks(buf)?.iter().filter(|c| c.id == FONT) {
        let (hash, n, first) = (u32_at(buf, c.body()), u32_at(buf, c.body() + 4) as usize, u32_at(buf, c.body() + 12) as usize);
        let one = |i: usize| {
            let g = c.at + first + 32 * i;
            let f = |k: usize| f32_at(buf, g + 4 + 4 * k) as f64;
            (u16_at(buf, g), Glyph { x: f(0), y: f(1), w: f(2), h: f(3), advance: f(4), offset: f(5) })
        };
        let glyphs: FxHashMap<u16, Glyph> = (0..n).map(one).collect();
        let height = glyphs.values().map(|g| g.h).reduce(f64::max).unwrap_or(16.0);
        out.insert(hash, Font { sheet: hash, glyphs, height });
    }
    Ok(())
}

/// The pictures, the fonts and the texts a screen draws with, from all the menu files.
pub struct Library {
    pub pics: Pictures,
    fonts: FxHashMap<u32, Font>,
    texts: std::collections::BTreeMap<i32, Vec<u8>>,
}
impl Library {
    pub fn read(data: &Path, lang: &str) -> Res<Library> {
        let mut fonts = FxHashMap::default();
        for rel in FILES {
            let p = under(data, rel);
            if p.is_file() {
                read_fonts(&stage::read(&p)?, &mut fonts)?;
            }
        }
        let texts = text::load_all(data, &LANGUAGES, stage::read).unwrap_or_default().into_iter().find(|t| t.0 == lang).map(|t| t.1.texts);
        Ok(Library { pics: Pictures::of_menus(data)?, fonts, texts: texts.unwrap_or_default() })
    }
    /// A picture's name, or its number.
    pub fn name(&self, hash: u32) -> String {
        self.pics.names.get(&hash).cloned().unwrap_or_else(|| format!("{hash:08X}"))
    }
}

pub fn text_of<'a>(o: &'a Object, lib: &'a Library) -> &'a [u8] {
    let Shown::Text { text_id, own, .. } = &o.shown else { return &[] };
    if *text_id != 0 && let Some(t) = lib.texts.get(text_id) { t } else { own }
}
/// Its left, top, right and bottom on the screen of 640 x 480, as near as the data says.
pub fn object_box(o: &Object, lib: &Library) -> [f64; 4] {
    let (x, y, sx, sy) = (o.x as f64, o.y as f64, o.scale[0] as f64, o.scale[1] as f64);
    let (font, format) = match &o.shown {
        Shown::Picture { texture, .. } => {
            let (w, h) = lib.pics.get(*texture).map_or((16, 16), |(t, _)| (t.width, t.height));
            return [x, y, x + w as f64 * sx, y + h as f64 * sy];
        }
        Shown::Text { font, format, .. } => (font, format),
    };
    let lines: Vec<&[u8]> = text_of(o, lib).split(|c| *c == b'@').collect();
    let (w, h) = match lib.fonts.get(font) {
        Some(f) => (lines.iter().map(|l| f.wide(l)).fold(0.0, f64::max) * sx, f.height * sy * lines.len() as f64),
        None => (lines.iter().map(|l| l.len()).max().unwrap_or(0) as f64 * 8.0 * sx, 12.0 * sy * lines.len() as f64),
    };
    let left = if format & 1 != 0 { x - w } else if format & 4 != 0 { x - w / 2.0 } else { x };
    [left, y, left + w, y + h]
}

/// The topmost object there.
pub fn object_at(screen: &Screen, lib: &Library, x: f64, y: f64, hidden: bool) -> Option<usize> {
    let in_it = |o: &Object| {
        let b = object_box(o, lib);
        b[0] <= x && x < b[2] && b[1] <= y && y < b[3]
    };
    drawn(screen, hidden).into_iter().rev().find(|k| in_it(&screen.objects[*k]))
}
/// The objects in view, from the back to the front.
fn drawn(screen: &Screen, hidden: bool) -> Vec<usize> {
    let order: Vec<i8> = (20..=24).rev().chain((0..=15).rev()).chain((16..=19).rev()).chain((25..=28).rev()).collect();
    let mut all: Vec<usize> = (0..screen.objects.len()).filter(|k| hidden || screen.objects[*k].visible != 0).collect();
    all.sort_by_key(|k| order.iter().position(|l| *l == screen.objects[*k].layer).unwrap_or(99));
    all
}
/// The map on the HUD lies over it.
fn under_map(o: &Object) -> bool {
    matches!(o.layer, 15 | 20..=24)
}
/// A colour word as factors: 0x80 is 1.
fn factors(c: u32) -> [f32; 4] {
    c.to_le_bytes().map(|b| (b as f64 / 128.0) as f32)
}
/// A part of a picture times a colour; none when nothing is left of it.
fn cut(p: &Pic, x: (f64, f64), y: (f64, f64), k: [f32; 4]) -> Option<Pic> {
    // (as Python's slices: a place under 0 counts from the end)
    let at = |v: f64, n: usize| if (v as i64) < 0 { (n as i64 + v as i64).max(0) as usize } else { (v as usize).min(n) };
    let (x0, x1, y0, y1) = (at(x.0, p.w), at(x.1, p.w), at(y.0, p.h), at(y.1, p.h));
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut px = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for v in y0..y1 {
        for u in x0..x1 {
            let c = p.at(u, v);
            px.extend((0..4).map(|i| (c[i] as f32 * k[i]).clamp(0.0, 255.0) as u8));
        }
    }
    Some(Pic::new(x1 - x0, y1 - y0, px))
}
/// The screen at 640 x 480 times scale: the pictures with their places in the texture and their first corner's colour, the
/// texts with the game's fonts. Rotation and what the game's code moves are not drawn.
pub fn render(screen: &Screen, lib: &Library, scale: f64, hidden: bool) -> Pic {
    render_with(screen, lib, scale, hidden, None)
}
/// The same with the map the game's code draws on the HUD: over the layers 24..20 and 15, under the rest.
pub fn render_with(screen: &Screen, lib: &Library, scale: f64, hidden: bool, mut map: Option<&Map>) -> Pic {
    let mut canvas = Pic::plain((640.0 * scale) as usize, (480.0 * scale) as usize, [0, 0, 0, 255]);
    for o in drawn(screen, hidden).into_iter().map(|k| &screen.objects[k]) {
        if !under_map(o) && let Some(m) = map.take() {
            m.draw(&mut canvas, lib, scale);
        }
        match &o.shown {
            Shown::Picture { texture, colours, uvs } => _ = draw_picture(&mut canvas, o, lib, scale, *texture, colours[0], uvs),
            Shown::Text { font, format, colour, .. } => _ = draw_text(&mut canvas, o, lib, scale, *font, *format, *colour),
        }
    }
    if let Some(m) = map {
        m.draw(&mut canvas, lib, scale);
    }
    canvas
}
fn draw_picture(canvas: &mut Pic, o: &Object, lib: &Library, scale: f64, texture: u32, colour: u32, uvs: &[f32; 8]) -> Option<()> {
    let p = lib.pics.shared(texture)?;
    let (w, h) = (p.w as f64, p.h as f64);
    let span = |k: usize| {
        let v: [f64; 4] = std::array::from_fn(|i| uvs[2 * i + k] as f64);
        (v.iter().copied().fold(f64::MAX, f64::min).max(0.0), v.iter().copied().fold(f64::MIN, f64::max).min(1.0), v)
    };
    let ((u0, u1, us), (v0, v1, vs)) = (span(0), span(1));
    let edge = |a: f64, b: f64, n: f64| ((a * n).trunc(), ((a * n).trunc() + 1.0).max((b * n).round_ties_even()));
    let mut c = cut(&p, edge(u0, u1, w), edge(v0, v1, h), factors(colour))?;
    if us[0] > us[1] {
        c = Pic::new(c.w, c.h, (0..c.h).flat_map(|y| (0..c.w).rev().flat_map(move |x| [x, y])).collect::<Vec<_>>().chunks(2).flat_map(|q| c.at(q[0], q[1])).collect());
    }
    if vs[0] > vs[3] {
        c = Pic::new(c.w, c.h, c.px.chunks(c.w * 4).rev().flatten().copied().collect());
    }
    let (dw, dh) = ((w * o.scale[0] as f64 * scale) as i64, (h * o.scale[1] as f64 * scale) as i64);
    if !(1..=8000).contains(&dw) || !(1..=8000).contains(&dh) {
        return None;
    }
    canvas.lay(&c.resized(dw as usize, dh as usize, Filter::Bicubic), (o.x as f64 * scale) as i64, (o.y as f64 * scale) as i64);
    Some(())
}
fn draw_text(canvas: &mut Pic, o: &Object, lib: &Library, scale: f64, font: u32, format: u32, colour: u32) -> Option<()> {
    let s = Some(text_of(o, lib)).filter(|s| !s.is_empty())?;
    let b = object_box(o, lib);
    if format & 8 != 0 {
        let [x0, y0, x1, y1] = b.map(|v| (v * scale) as i64);
        for y in y0.max(0)..=y1.min(canvas.h as i64 - 1) {
            for x in x0.max(0)..=x1.min(canvas.w as i64 - 1) {
                let at = (y as usize * canvas.w + x as usize) * 4;
                canvas.px[at..at + 4].copy_from_slice(&[0, 0, 0, 160]);
            }
        }
    }
    let f = lib.fonts.get(&font)?;
    let sheet = lib.pics.shared(f.sheet)?;
    let (sx, sy, k) = (o.scale[0] as f64 * scale, o.scale[1] as f64 * scale, factors(colour));
    let (left, mut y) = (o.x as f64 * scale, b[1] * scale);
    for line in s.split(|c| *c == b'@') {
        let wide = f.wide(line) * sx;
        let mut x = if format & 1 != 0 { left - wide } else if format & 4 != 0 { left - wide / 2.0 } else { left };
        for c in line {
            let Some(g) = f.glyphs.get(&(*c as u16)) else {
                x += 8.0 * sx;
                continue;
            };
            if g.w > 0.0 && g.h > 0.0 {
                let p = cut(&sheet, (g.x, g.x + g.w), (g.y, g.y + g.h), k)?;
                let size = |v: f64| (v as i64).max(1) as usize;
                canvas.lay(&p.resized(size(g.w * sx), size(g.h * sy), Filter::Bicubic), (x + g.offset * sx) as i64, y as i64);
            }
            x += g.advance * sx;
        }
        y += f.height * sy;
    }
    Some(())
}

// ---- the menus as the port draws them: HP2_FLDUMP ------------------------------------------------------------------------------

/// The screens as the game makes them, the game started for it: it is told to write them to that file, and closed once the
/// main menu's are there.
pub fn dump_of(mut game: Command, to: &Path) -> Res<Vec<(String, Vec<Screen>)>> {
    let _ = std::fs::remove_file(to);
    let mut run = game.env("HP2_FLDUMP", to).spawn()?;
    let since = Instant::now();
    let there = || std::fs::read(to).is_ok_and(|b| b.windows(16).any(|w| w == b"project 255842fd"));
    while since.elapsed() < Duration::from_secs(90) && matches!(run.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(500));
        if there() {
            // (the rest of that project)
            std::thread::sleep(Duration::from_secs(2));
            break;
        }
    }
    let _ = run.kill();
    let _ = run.wait();
    let b = std::fs::read(to).map_err(|_| fault!("the game gave nothing: this needs the port 0.11 or newer"))?;
    Ok(read_dump(&b))
}

fn dumped(line: &str) -> Option<Object> {
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let line = line.strip_prefix("  ")?;
    let (name, kind) = (line.get(9..33)?, line.get(34..40)?.trim());
    let mut rest = line.get(41..)?.strip_prefix("vis")?;
    let mut word = |lead: &str| -> Option<&str> {
        let s = rest.trim_start().strip_prefix(lead)?.trim_start();
        let (w, r) = s.split_once(' ').unwrap_or((s, ""));
        rest = r;
        Some(w)
    };
    let visible = word("")?.parse().ok()?;
    let layer = word("z")?.parse().ok()?;
    let mut float = |lead| word(lead)?.parse::<f32>().ok();
    let (x, y, sx, sy) = (float("")?, float("")?, float("x")?, float("y")?);
    word("grp")?;
    let (rest, _) = rest.rsplit_once('@')?;
    let mut shown = Shown::Picture { texture: 0, colours: [0x80808080; 4], uvs: [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0] };
    let words: Vec<&str> = rest.split_whitespace().collect();
    if kind == "text" {
        let own = rest.split_once('"').and_then(|t| t.1.rsplit_once('"')).map(|t| t.0.chars().map(|c| c as u8).collect());
        let n = |i: usize| words.get(i).copied().unwrap_or("");
        shown = Shown::Text {
            font: hex(n(1)).unwrap_or(0), max_chars: n(3).parse().unwrap_or(0), format: hex(n(5)).unwrap_or(0), colour: hex(n(7)).unwrap_or(0x80808080),
            text_id: n(9).parse::<u32>().unwrap_or(0) as i32, own: own.unwrap_or_default(), room: 0,
        };
    } else if let ["tex", t, "col", c] = words[..] && kind == "bitmap" {
        shown = Shown::Picture { texture: hex(t)?, colours: [hex(c)?; 4], uvs: [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0] };
    }
    Some(Object {
        at: 0, hash: hex(line.get(..8)?)?, name: name.trim().into(), visible, layer, x, y, scale: [sx, sy], rotation: 0, animation: 0, shown,
    })
}
/// The screens the port made of each menu file: the last load of each in its dump.
pub fn read_dump(b: &[u8]) -> Vec<(String, Vec<Screen>)> {
    let mut out: Vec<(String, Vec<Screen>)> = Vec::new();
    let text: String = b.iter().map(|c| *c as char).collect();
    let hash = |l: &str| l.split_whitespace().nth(1).and_then(|w| u32::from_str_radix(w, 16).ok()).unwrap_or(0);
    let mut at = None;
    for l in text.lines() {
        if l.starts_with("project ") {
            let name = match hash(l) {
                0x255842fd => FILES[0].to_string(),
                0xe3448a8e => FILES[1].to_string(),
                0xeca3270e => FILES[2].to_string(),
                h => format!("project {h:08x}"),
            };
            let k = out.iter().position(|o| o.0 == name).unwrap_or(out.len());
            if k == out.len() {
                out.push((name, Vec::new()));
            }
            out[k].1.clear();
            at = Some(k);
        } else if let Some(k) = at {
            if l.starts_with(" screen ") {
                out[k].1.push(Screen { hash: hash(l), objects: Vec::new() });
            } else if let (Some(s), Some(o)) = (out[k].1.last_mut(), dumped(l)) {
                s.objects.push(o);
            }
        }
    }
    out
}
/// What the port's code did with each object of a screen: "added", "moved" or nothing.
pub fn port_marks(of_port: &Screen, file: &[Screen]) -> Vec<&'static str> {
    let theirs = file.iter().rev().find(|s| s.hash == of_port.hash);
    let same = |o: &Object| -> Vec<&Object> { theirs.iter().flat_map(|s| &s.objects).filter(|x| x.hash == o.hash && x.name == o.name).collect() };
    let near = |a: f32, b: f32| (a as f64 - b as f64).abs() < 0.5;
    of_port.objects.iter().map(|o| match &same(o)[..] {
        [] => "added",
        all if all.iter().any(|c| near(c.x, o.x) && near(c.y, o.y)) => "",
        _ => "moved",
    }).collect()
}
