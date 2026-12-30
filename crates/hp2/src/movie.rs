//! The game's movies (data\MOVIES\*.AVI, video MV30) out to a normal AVI and in from any video.
//!
//! Out: every frame decoded (key and inter frames), written as an MJPEG AVI with the sound as 16-bit PCM in the same file, so any
//! player shows it and any editor opens it.
//!
//! In: a video (anything FFmpeg reads: MP4, AVI, MKV, ...) is scaled to the movie's own size, taken at its frame rate, and written
//! as MV30 key frames with the original's layout (JUNK up to the data at 0x800, idx1 after it). A movie with sound (the INTRO
//! ones) takes a WAV for its sound, or keeps silence of the new length; the sound is the SPU's ADPCM, stereo, in 0x8000-byte
//! blocks left then right, at 43,617 Hz, as the originals. The size of the file is free: the port builds its archive from the
//! files as they are at start.

use crate::audio::{self, Pcm};
use crate::codec::{self, Adpcm, FRAME, Rgb, SAMPLES};
use crate::dll::FFMPEG;
use crate::history::{base_name, rel_to, under, walk};
use crate::sound::BLOCK;
use crate::stage;
use crate::{Line, Res, bail, line};
use rayon::prelude::*;
use std::ffi::{CString, c_char, c_int, c_void};
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The pitch the player asks the sound chip for (0xAA66).
pub const SOUND_RATE: u32 = 43617;

// ---- AVI ---------------------------------------------------------------------------------------------------------------------------

type Tag = [u8; 4];
/// The game's AVI: size, frame rate, and the chunks of 'movi' in order.
pub struct Avi {
    file: File,
    size: usize,
    path: PathBuf,
    pub name: String,
    pub w: usize,
    pub h: usize,
    pub scale: u32,
    pub rate: u32,
    pub fourcc: Tag,
    pub has_sound: bool,
    /// (tag, offset, size)
    pub chunks: Vec<(Tag, usize, usize)>,
    pub movi: usize,
}
impl Avi {
    /// The game's movie as it will be.
    pub fn open(path: &Path) -> Res<Avi> {
        Ok(Avi { name: base_name(path), ..Avi::file(&stage::real_path(path)?)? })
    }
    pub fn file(path: &Path) -> Res<Avi> {
        let file = File::open(path)?;
        let size = file.metadata()?.len() as usize;
        let mut a = Avi { file, size, path: path.into(), name: base_name(path), w: 0, h: 0, scale: 1, rate: 30, fourcc: [0; 4], has_sound: false, chunks: Vec::new(), movi: 0 };
        let head = a.at(0, 12);
        if head.len() < 12 || &head[..4] != b"RIFF" || &head[8..] != b"AVI " {
            bail!("%s: not an AVI", a.name);
        }
        a.walk(12, size, 0);
        Ok(a)
    }
    /// n bytes from there, or what there is of them.
    fn at(&self, off: usize, n: usize) -> Vec<u8> {
        let (mut out, mut got) = (vec![0; n.min(self.size.saturating_sub(off))], 0);
        while got < out.len() {
            match self.file.seek_read(&mut out[got..], (off + got) as u64) {
                Ok(n) if n > 0 => got += n,
                _ => break,
            }
        }
        out.truncate(got);
        out
    }
    fn chunk(&self, at: usize) -> Option<(Tag, usize)> {
        let h = self.at(at, 8);
        (h.len() == 8).then(|| (h[..4].try_into().unwrap(), u32::from_le_bytes(h[4..8].try_into().unwrap()) as usize))
    }
    fn walk(&mut self, mut off: usize, end: usize, depth: u32) {
        let mut stream = [0; 4];
        while off + 8 <= end {
            let Some((tag, size)) = self.chunk(off) else { return };
            let body = off + 8;
            let word = |a: &Avi, at: usize| a.at(body + at, 4)[..].try_into().map_or(0, u32::from_le_bytes);
            match &tag {
                b"LIST" if self.at(body, 4) == b"movi" => {
                    self.movi = off;
                    let (mut p, e) = (body + 4, (body + size).min(self.size));
                    while p + 8 <= e {
                        let Some((t, s)) = self.chunk(p) else { break };
                        if &t == b"LIST" {
                            p += 12;
                            continue;
                        }
                        self.chunks.push((t, p + 8, s));
                        p += 8 + s + (s & 1);
                    }
                }
                b"LIST" if depth < 8 => self.walk(body + 4, body + size, depth + 1),
                b"strh" => {
                    stream = word(self, 0).to_le_bytes();
                    if &stream == b"vids" {
                        (self.fourcc, self.scale, self.rate) = (word(self, 4).to_le_bytes(), word(self, 20), word(self, 24));
                    } else if &stream == b"auds" {
                        self.has_sound = true;
                    }
                }
                b"strf" if &stream == b"vids" => {
                    (self.w, self.h) = (word(self, 4) as usize, (word(self, 8) as i32).unsigned_abs() as usize);
                }
                _ => {}
            }
            off = body + size + (size & 1);
        }
    }
    pub fn fps(&self) -> f64 {
        if self.scale == 0 || self.rate == 0 { 30.0 } else { self.rate as f64 / self.scale as f64 }
    }
    fn shown(&self) -> impl Iterator<Item = &(Tag, usize, usize)> {
        self.chunks.iter().filter(|c| matches!(&c.0[2..], b"db" | b"dc"))
    }
    /// The game's own codec; the disc's one other movie is MidiVid VQ.
    pub fn ours(&self) -> bool {
        self.fourcc.eq_ignore_ascii_case(b"mv30")
    }
    pub fn codec(&self) -> String {
        self.fourcc.iter().map(|c| *c as char).collect()
    }
    /// How many frames it has.
    pub fn count(&self) -> usize {
        self.shown().count()
    }
    fn stream(&self) -> Vec<u8> {
        self.chunks.iter().filter(|c| &c.0[2..] == b"wb").flat_map(|c| self.at(c.1, c.2)).collect()
    }
    /// Its sound, stereo at SOUND_RATE.
    pub fn sound(&self) -> Option<Pcm> {
        self.has_sound.then(|| decode_sound(&self.stream()))
    }
    /// The frames one after another; one that does not decode is said, and is the last.
    pub fn frames(self: &Arc<Avi>) -> Res<Box<dyn Iterator<Item = Res<Rgb>> + Send>> {
        if self.ours() {
            let (me, mut d, mut i, mut over) = (self.clone(), codec::Frames::new(self.w, self.h)?, 0, false);
            let list: Vec<(usize, usize)> = self.shown().map(|c| (c.1, c.2)).collect();
            return Ok(Box::new(std::iter::from_fn(move || {
                let (at, n) = *list.get(i).filter(|_| !over)?;
                i += 1;
                let frame = d.next(&me.at(at, n));
                over = frame.is_none();
                Some(frame.ok_or_else(|| crate::fault!("%s: frame %d does not decode", &me.name, i)))
            })));
        }
        let mut v = Video::open(&self.path)?;
        Ok(Box::new(std::iter::from_fn(move || v.next().map(Ok))))
    }
}
/// The movies' stereo stream to samples at SOUND_RATE.
fn decode_sound(data: &[u8]) -> Pcm {
    let pairs = data.chunks_exact(2 * BLOCK);
    let side = |r: bool| {
        let mut c = Adpcm::default();
        pairs.clone().flat_map(|p| c.decode(&p[if r { BLOCK..2 * BLOCK } else { 0..BLOCK }])).collect::<Vec<i16>>()
    };
    let (l, r) = rayon::join(|| side(false), || side(true));
    Pcm::of(SOUND_RATE, &[l, r])
}
/// Stereo samples at SOUND_RATE to the stream, padded with silence to whole pairs of blocks.
fn encode_sound(p: &Pcm) -> Vec<u8> {
    let per = BLOCK / FRAME * SAMPLES;
    let pairs = p.len().div_ceil(per).max(1);
    let side = |c: usize| {
        let mut x = p.channel(c);
        x.resize(pairs * per, 0);
        Adpcm::default().encode(&x)
    };
    let (l, r) = rayon::join(|| side(0), || side(1));
    l.chunks_exact(BLOCK).zip(r.chunks_exact(BLOCK)).flat_map(|(l, r)| [l, r].concat()).collect()
}

// ---- writing AVIs --------------------------------------------------------------------------------------------------------------------

fn words(x: &[u32]) -> Vec<u8> {
    x.iter().flat_map(|w| w.to_le_bytes()).collect()
}
fn chunk(tag: &Tag, body: &[u8]) -> Vec<u8> {
    let mut out = [&tag[..], &(body.len() as u32).to_le_bytes(), body].concat();
    out.resize(out.len().next_multiple_of(2), 0);
    out
}
fn list_of(kind: &Tag, parts: &[Vec<u8>]) -> Vec<u8> {
    let body = parts.concat();
    [&b"LIST"[..], &(body.len() as u32 + 4).to_le_bytes(), kind, &body].concat()
}
struct Strh<'a> {
    kind: &'a Tag,
    handler: Tag,
    scale: u32,
    rate: u32,
    length: u32,
    suggested: u32,
    sample: u32,
    w: usize,
    h: usize,
}
impl Strh<'_> {
    fn chunk(&self) -> Vec<u8> {
        let size = [(self.w as u16).to_le_bytes(), (self.h as u16).to_le_bytes()].concat();
        let rest = words(&[0, 0, 0, self.scale, self.rate, 0, self.length, self.suggested, u32::MAX, self.sample, 0]);
        chunk(b"strh", &[&self.kind[..], &self.handler, &rest, &size].concat())
    }
}
/// The sound of an AVI to write.
struct Sound {
    strf: Vec<u8>,
    scale: u32,
    rate: u32,
    length: u32,
}
/// An AVI as it is written: video (and sound) chunks, then idx1.
struct Writer<W: Write + Seek> {
    f: W,
    index: Vec<u8>,
    movi: usize,
    pos: usize,
}
impl<W: Write + Seek> Writer<W> {
    fn new(mut f: W, of: &Avi, fourcc: &Tag, frames: usize, sound: Option<Sound>) -> Res<Writer<W>> {
        let (w, h, n) = (of.w, of.h, frames as u32);
        let handler = if fourcc == b"MV30" { *b"mv30" } else { *fourcc };
        let bih = [words(&[40, w as u32, h as u32, 1 | 24 << 16]), fourcc.to_vec(), words(&[(w * h * 3) as u32, 0, 0, 0, 0])].concat();
        let video = Strh { kind: b"vids", handler, scale: of.scale, rate: of.rate, length: n, suggested: 0x40000, sample: 0, w, h };
        let mut streams = vec![list_of(b"strl", &[video.chunk(), chunk(b"strf", &bih)])];
        if let Some(s) = sound {
            let sample = s.strf.get(12..14).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) as u32;
            let h = Strh { kind: b"auds", handler: [0; 4], scale: s.scale, rate: s.rate, length: s.length, suggested: 0x10000, sample, w: 0, h: 0 };
            streams.push(list_of(b"strl", &[h.chunk(), chunk(b"strf", &s.strf)]));
        }
        let us = (1e6 * of.scale as f64 / of.rate as f64) as u32;
        let avih = chunk(b"avih", &words(&[us, 0, 0, 0x10, n, 0, streams.len() as u32, 0x40000, w as u32, h as u32, 0, 0, 0, 0]));
        streams.insert(0, avih);
        let mut head = [&b"RIFF\0\0\0\0AVI "[..], &list_of(b"hdrl", &streams)].concat();
        // JUNK so that the movi list's data starts at 0x800
        let at = head.len() + 8 + 12;
        let pad = if at <= 0x800 { 0x800 - at } else { at.next_multiple_of(2048) - at };
        head.extend([&b"JUNK"[..], &(pad as u32).to_le_bytes()].concat());
        head.resize(head.len() + pad, 0);
        let movi = head.len();
        head.extend(b"LIST\0\0\0\0movi");
        f.write_all(&head)?;
        Ok(Writer { f, index: Vec::new(), movi, pos: movi + 12 })
    }
    fn chunk(&mut self, tag: &Tag, data: &[u8]) -> Res<()> {
        self.index.extend_from_slice(tag);
        self.index.extend(words(&[0x10, (self.pos - (self.movi + 8)) as u32, data.len() as u32]));
        let c = chunk(tag, data);
        self.f.write_all(&c)?;
        self.pos += c.len();
        Ok(())
    }
    fn close(mut self) -> Res<W> {
        let idx = [&b"idx1"[..], &(self.index.len() as u32).to_le_bytes(), &self.index].concat();
        self.f.write_all(&idx)?;
        let end = self.f.stream_position()?;
        self.f.seek(SeekFrom::Start(4))?;
        self.f.write_all(&(end as u32 - 8).to_le_bytes())?;
        self.f.seek(SeekFrom::Start(self.movi as u64 + 4))?;
        self.f.write_all(&((self.pos - (self.movi + 8)) as u32).to_le_bytes())?;
        self.f.flush()?;
        Ok(self.f)
    }
}

// ---- out ------------------------------------------------------------------------------------------------------------------------------

/// Frames looked after by all the processor's threads at once, a few at a time.
const BATCH: usize = 64;

fn jpeg(p: &Rgb) -> Res<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, 90);
    e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
    e.encode(&p.px, p.w as u16, p.h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| crate::fault!("%s", e.to_string()))?;
    Ok(out)
}
/// The game's movie as an MJPEG AVI, its sound as PCM in the same file. `done` hears how many frames of how many are.
pub fn export(m: &Arc<Avi>, out: &Path, done: &mut dyn FnMut(usize, usize), log: &mut dyn FnMut(Line)) -> Res<()> {
    let pcm = m.sound();
    let n = m.count();
    let rate = SOUND_RATE;
    let sound = pcm.as_ref().map(|p| Sound { strf: [words(&[1 | 2 << 16, rate, rate * 4]), words(&[4 | 16 << 16])].concat(), scale: 4, rate: rate * 4, length: p.len() as u32 });
    let mut w = Writer::new(std::io::BufWriter::new(File::create(out)?), m, b"MJPG", n, sound)?;
    let per = rate as f64 * m.scale as f64 / m.rate as f64;
    let (mut frames, mut i, mut said) = (m.frames()?, 0, 0);
    loop {
        let some: Vec<Rgb> = frames.by_ref().take(BATCH).collect::<Res<_>>()?;
        if some.is_empty() {
            break;
        }
        for j in some.par_iter().map(jpeg).collect::<Res<Vec<_>>>()? {
            if let Some(p) = &pcm {
                let upto = if i + 1 < n { (((i + 1) as f64 * per).round_ties_even() as usize).min(p.len()) } else { p.len() };
                if upto > said {
                    w.chunk(b"01wb", &p.data[said * 2..upto * 2].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
                    said = upto;
                }
            }
            w.chunk(b"00dc", &j)?;
            i += 1;
        }
        done(i, n);
    }
    w.close()?;
    let sound = pcm.map_or(Line::plain(""), |p| line!(", sound %.1f s", p.seconds()));
    log(line!("%s: %d frames %dx%d at %.3f fps%s -> %s", &m.name, n, m.w, m.h, m.fps(), sound, out.display().to_string()));
    Ok(())
}

// ---- any video ------------------------------------------------------------------------------------------------------------------------

type Handle = *mut c_void;
type Took = unsafe extern "C" fn(c_int, *const u8, c_int, c_int, c_int, c_int, *mut c_void) -> c_int;
/// OpenCV's plug-in interface of its FFmpeg library (OpenCV_VideoIO_Capture_Plugin_API).
#[repr(C)]
struct Api {
    valid_size: usize,
    versions: [u32; 5],
    told: [*const c_char; 2],
    id: c_int,
    open: unsafe extern "C" fn(*const c_char, c_int, *mut Handle) -> c_int,
    release: unsafe extern "C" fn(Handle) -> c_int,
    get: unsafe extern "C" fn(Handle, c_int, *mut f64) -> c_int,
    set: unsafe extern "C" fn(Handle, c_int, f64) -> c_int,
    grab: unsafe extern "C" fn(Handle) -> c_int,
    retrieve: unsafe extern "C" fn(Handle, c_int, Took, *mut c_void) -> c_int,
}
/// A video of any kind, its frames one after another.
pub struct Video {
    api: &'static Api,
    h: Handle,
    pub fps: f64,
    pub count: usize,
}
unsafe impl Send for Video {}
impl Video {
    fn open(path: &Path) -> Res<Video> {
        type Init = unsafe extern "C" fn(c_int, c_int, *mut c_void) -> *const Api;
        let init: Init = unsafe { FFMPEG.get(c"opencv_videoio_capture_plugin_init_v1")? };
        let api = [2, 1, 0].iter().map(|v| unsafe { init(1, *v, std::ptr::null_mut()) }).find(|p| !p.is_null());
        let Some(api) = api.map(|p| unsafe { &*p }) else { bail!("%s has no %s", "FFmpeg", "opencv_videoio_capture_plugin_init_v1") };
        let mut h = std::ptr::null_mut();
        let name = CString::new(path.to_string_lossy().as_bytes()).unwrap_or_default();
        if unsafe { (api.open)(name.as_ptr(), 0, &mut h) } != 0 || h.is_null() {
            bail!("%s: this video cannot be opened", base_name(path));
        }
        let mut v = Video { api, h, fps: 0.0, count: 0 };
        (v.fps, v.count) = (v.get(5), v.get(7).max(0.0) as usize);
        Ok(v)
    }
    fn get(&self, what: c_int) -> f64 {
        let mut x = 0.0;
        unsafe { (self.api.get)(self.h, what, &mut x) };
        if x.is_finite() { x } else { 0.0 }
    }
    fn next(&mut self) -> Option<Rgb> {
        unsafe extern "C" fn took(_: c_int, data: *const u8, step: c_int, w: c_int, h: c_int, _: c_int, to: *mut c_void) -> c_int {
            let (w, h, step) = (w as usize, h as usize, step as usize);
            let mut out = Rgb::new(w, h);
            for (y, row) in out.px.chunks_exact_mut(w * 3).enumerate() {
                let from = unsafe { std::slice::from_raw_parts(data.add(y * step), w * 3) };
                row.chunks_exact_mut(3).zip(from.chunks_exact(3)).for_each(|(o, c)| o.copy_from_slice(&[c[2], c[1], c[0]]));
            }
            unsafe { *to.cast::<Option<Rgb>>() = Some(out) };
            0
        }
        let mut out: Option<Rgb> = None;
        if unsafe { (self.api.grab)(self.h) } != 0 {
            return None;
        }
        let r = unsafe { (self.api.retrieve)(self.h, 0, took, (&raw mut out).cast()) };
        out.filter(|p| r == 0 && p.w > 0 && p.h > 0)
    }
}
impl Drop for Video {
    fn drop(&mut self) {
        unsafe { (self.api.release)(self.h) };
    }
}

// ---- in -------------------------------------------------------------------------------------------------------------------------------

/// How a movie of another shape goes into the game's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Fit {
    #[default]
    Bars,
    Crop,
    Stretch,
}
impl Fit {
    pub const ALL: [(Fit, &'static str); 3] = [(Fit::Bars, "Whole, with black bars"), (Fit::Crop, "Fill, edges cut"), (Fit::Stretch, "Stretch")];
}
/// The game's movies by their names under data.
pub fn list(data: &Path) -> Vec<String> {
    let mut all: Vec<String> = walk(&under(data, "MOVIES")).iter().map(|p| rel_to(p, data)).filter(|r| r.to_uppercase().ends_with(".AVI")).collect();
    // a folder's own before those of the folders in it
    all.sort_by_cached_key(|r| {
        let mut parts: Vec<(bool, String)> = r.split('/').map(|p| (true, p.to_string())).collect();
        parts.last_mut().unwrap().0 = false;
        parts
    });
    all
}
/// Width to height of a movie's picture as the game shows it on a 4:3 screen (FRONTB's objects; Frontend.cpp's table): the EA
/// logo over the whole screen, the other films in a band, the menus' in their panel.
pub fn screen_shape(name: &str, w: usize, h: usize) -> f64 {
    match (w, h) {
        (512, 256) if base_name(name.as_ref()).to_uppercase().starts_with("EALOGO") => 4.0 / 3.0,
        (512, 256) => 640.0 / 304.0,
        (256, 384) => 499.0 / 268.0,
        _ => w as f64 / h as f64,
    }
}
fn cut(p: &Rgb, x: usize, y: usize, w: usize, h: usize) -> Rgb {
    let row = |r: usize| &p.px[(r * p.w + x) * 3..(r * p.w + x + w) * 3];
    Rgb { w, h, px: (y..y + h).flat_map(row).copied().collect() }
}
/// A picture made w x h for a place on the screen `shape` times as wide as high: whole between black bars, filling it with its
/// edges cut, or stretched. One within 3 % of the shape just fills it.
pub fn fitted(p: &Rgb, w: usize, h: usize, shape: f64, how: Fit) -> Rgb {
    let k = p.w as f64 / p.h as f64 / shape;
    let near = |x: f64| x.round_ties_even() as usize;
    if how == Fit::Stretch || (k - 1.0).abs() < 0.03 {
        return resized(p, w, h);
    }
    if how == Fit::Crop {
        let (cw, ch) = if k > 1.0 { (near(p.w as f64 / k).max(1), p.h) } else { (p.w, near(p.h as f64 * k).max(1)) };
        return resized(&cut(p, (p.w - cw) / 2, (p.h - ch) / 2, cw, ch), w, h);
    }
    let (iw, ih) = if k > 1.0 { (w, near(h as f64 / k).max(2)) } else { (near(w as f64 * k).max(2), h) };
    let (x, y, small) = ((w - iw) / 2, (h - ih) / 2, resized(p, iw, ih));
    let mut out = Rgb::new(w, h);
    for (r, row) in small.px.chunks_exact(iw * 3).enumerate() {
        let at = ((y + r) * w + x) * 3;
        out.px[at..at + iw * 3].copy_from_slice(row);
    }
    out
}

/// OpenCV's INTER_AREA: every new point the mean of what it covers; made larger, a line between two.
pub fn resized(p: &Rgb, w: usize, h: usize) -> Rgb {
    if (p.w, p.h) == (w, h) {
        return p.clone();
    }
    let scale = |from: usize, to: usize| 1.0 / (to as f64 / from as f64);
    let (sx, sy) = (scale(p.w, w), scale(p.h, h));
    if sx < 1.0 || sy < 1.0 {
        return between(p, w, h, sx, sy);
    }
    let whole = |s: f64| (s - s.round_ties_even()).abs() < f64::EPSILON;
    if whole(sx) && whole(sy) {
        return squares(p, w, h, sx.round_ties_even() as usize, sy.round_ties_even() as usize);
    }
    covered(p, w, h, sx, sy)
}
fn squares(p: &Rgb, w: usize, h: usize, sx: usize, sy: usize) -> Rgb {
    let mut out = Rgb::new(w, h);
    let k = 1.0 / (sx * sy) as f32;
    for (y, row) in out.px.chunks_exact_mut(w * 3).enumerate() {
        for (x, o) in row.chunks_exact_mut(3).enumerate() {
            for (c, o) in o.iter_mut().enumerate() {
                let sum: u32 = (0..sy).flat_map(|j| (0..sx).map(move |i| (i, j))).map(|(i, j)| p.px[((y * sy + j) * p.w + x * sx + i) * 3 + c] as u32).sum();
                *o = if (sx, sy) == (2, 2) { ((sum + 2) >> 2) as u8 } else { (sum as f32 * k).round_ties_even() as u8 };
            }
        }
    }
    out
}
/// What of the old points each new one covers: (new, old, how much).
fn shares(from: usize, to: usize, scale: f64) -> Vec<(usize, usize, f32)> {
    let mut out = Vec::new();
    for d in 0..to {
        let a = d as f64 * scale;
        let b = a + scale;
        let cell = scale.min(from as f64 - a);
        let last = (b.floor() as usize).min(from - 1);
        let first = (a.ceil() as usize).min(last);
        if first as f64 - a > 1e-3 {
            out.push((d, first - 1, ((first as f64 - a) / cell) as f32));
        }
        out.extend((first..last).map(|s| (d, s, (1.0 / cell) as f32)));
        if b - last as f64 > 1e-3 {
            out.push((d, last, ((b - last as f64).min(1.0).min(cell) / cell) as f32));
        }
    }
    out
}
fn covered(p: &Rgb, w: usize, h: usize, sx: f64, sy: f64) -> Rgb {
    let (across, down) = (shares(p.w, w, sx), shares(p.h, h, sy));
    let mut out = Rgb::new(w, h);
    let (mut buf, mut sum) = (vec![0f32; w * 3], vec![0f32; w * 3]);
    let mut put = |y: usize, sum: &[f32]| {
        out.px[y * w * 3..(y + 1) * w * 3].iter_mut().zip(sum).for_each(|(o, s)| *o = s.round_ties_even().clamp(0.0, 255.0) as u8);
    };
    let mut at = 0;
    for (y, from, b) in down {
        let row = &p.px[from * p.w * 3..(from + 1) * p.w * 3];
        buf.fill(0.0);
        for (x, from, a) in &across {
            for c in 0..3 {
                buf[x * 3 + c] += row[from * 3 + c] as f32 * a;
            }
        }
        if y != at {
            put(at, &sum);
            sum.iter_mut().zip(&buf).for_each(|(s, v)| *s = b * v);
            at = y;
        } else {
            sum.iter_mut().zip(&buf).for_each(|(s, v)| *s += b * v);
        }
    }
    put(at, &sum);
    out
}
/// For each new point: the old one, and how much (of 2048) of it and of the next.
fn pairs(from: usize, to: usize, scale: f64) -> Vec<(usize, i32, i32)> {
    let back = to as f64 / from as f64;
    (0..to).map(|d| {
        let s = (d as f64 * scale).floor() as usize;
        let f = ((d + 1) as f64 - (s + 1) as f64 * back) as f32;
        let f = if f <= 0.0 { 0.0 } else { f - f.floor() };
        let (s, f) = if s + 1 >= from { (from - 1, 0.0) } else { (s, f) };
        (s, ((1.0 - f) * 2048.0).round_ties_even() as i32, (f * 2048.0).round_ties_even() as i32)
    }).collect()
}
fn between(p: &Rgb, w: usize, h: usize, sx: f64, sy: f64) -> Rgb {
    let across = pairs(p.w, w, sx);
    // (down the picture the last row is met by its own share: there is no next one)
    let down = {
        let back = h as f64 / p.h as f64;
        (0..h).map(move |d| {
            let s = (d as f64 * sy).floor() as usize;
            let f = ((d + 1) as f64 - (s + 1) as f64 * back) as f32;
            let f = if f <= 0.0 { 0.0 } else { f - f.floor() };
            (s, ((1.0 - f) * 2048.0).round_ties_even() as i32, (f * 2048.0).round_ties_even() as i32)
        })
    };
    let row_of = |y: usize| -> Vec<i32> {
        let row = &p.px[y * p.w * 3..(y + 1) * p.w * 3];
        across.iter().flat_map(|(s, a, b)| (0..3).map(move |c| row[s * 3 + c] as i32 * a + if s + 1 < p.w { row[s * 3 + 3 + c] as i32 * b } else { 0 })).collect()
    };
    let rows: Vec<Vec<i32>> = (0..p.h).map(row_of).collect();
    let mut out = Rgb::new(w, h);
    for ((s, a, b), to) in down.zip(out.px.chunks_exact_mut(w * 3)) {
        let (up, low) = (&rows[s.min(p.h - 1)], &rows[(s + 1).min(p.h - 1)]);
        for ((o, u), l) in to.iter_mut().zip(up).zip(low) {
            *o = ((((a * (u >> 4)) >> 16) + ((b * (l >> 4)) >> 16) + 2) >> 2) as u8;
        }
    }
    out
}

/// Frames of any video, taken at fps (the nearest in time) and each looked at once by `f`, on all the processor's threads.
fn each_frame<T: Send + Sync>(path: &Path, fps: f64, size: (usize, usize), f: &(dyn Fn(Rgb) -> Res<T> + Sync), done: &mut dyn FnMut(usize, usize), log: &mut dyn FnMut(Line)) -> Res<Vec<Arc<T>>> {
    let mut v = Video::open(path)?;
    let src = if v.fps > 0.0 { v.fps } else { fps };
    let (mut out, mut wanted, mut i) = (Vec::new(), 0.0, 0usize);
    loop {
        let mut some: Vec<(Rgb, usize)> = Vec::new();
        let mut over = false;
        while some.len() < BATCH {
            let Some(p) = v.next() else {
                over = true;
                break;
            };
            let near = i as f64 / src + 0.5 / src;
            i += 1;
            let mut times = 0;
            while near >= wanted {
                times += 1;
                wanted += 1.0 / fps;
            }
            if times > 0 {
                some.push((p, times));
            }
        }
        let made: Vec<(Arc<T>, usize)> = some.into_par_iter().map(|(p, times)| Ok((Arc::new(f(p)?), times))).collect::<Res<_>>()?;
        out.extend(made.into_iter().flat_map(|(t, times)| std::iter::repeat_n(t, times)));
        done(i, v.count.max(i));
        if over {
            break;
        }
    }
    log(line!("%s: %d frames at %.2f fps -> %d frames at %g fps, %dx%d", base_name(path), i, src, out.len(), fps, size.0, size.1));
    Ok(out)
}
/// A video's frames made w x h at fps (for a place of that very shape, with bars).
pub fn read_video(path: &Path, w: usize, h: usize, fps: f64, log: &mut dyn FnMut(Line)) -> Res<Vec<Arc<Rgb>>> {
    each_frame(path, fps, (w, h), &|p| Ok(fitted(&p, w, h, w as f64 / h as f64, Fit::Bars)), &mut |_, _| (), log)
}

/// What a movie is made of.
#[derive(Clone, Debug)]
pub struct New {
    pub video: PathBuf,
    /// The sound; none: silence.
    pub wav: Option<PathBuf>,
    pub quality: i32,
    pub how: Fit,
}
/// The game's movie (its size, rate and sound layout) with the pictures of a video. `name`: the movie's in the game.
pub fn import(old: &Avi, name: &str, new: &New, done: &mut dyn FnMut(usize, usize), log: &mut dyn FnMut(Line)) -> Res<Vec<u8>> {
    let (w, h, fps) = (old.w, old.h, old.fps());
    if w == 0 || h == 0 || !w.is_multiple_of(16) || !h.is_multiple_of(16) {
        bail!("%s: %dx%d is not in macroblocks", name, w, h);
    }
    let shape = screen_shape(name, w, h);
    let frames = each_frame(&new.video, fps, (w, h), &|p| codec::key_frame(&fitted(&p, w, h, shape, new.how), new.quality), done, log)?;
    if frames.is_empty() {
        bail!("%s: no frames", base_name(&new.video));
    }
    let mut stream = Vec::new();
    let mut sound = None;
    if old.has_sound {
        let pcm = match &new.wav {
            Some(p) => audio::read(p)?.stereo().at(SOUND_RATE),
            None => {
                log(line!("no WAV given: the movie's sound is silence"));
                Pcm::new(2, SOUND_RATE, vec![0; (frames.len() as f64 / fps * SOUND_RATE as f64) as usize * 2])
            }
        };
        stream = encode_sound(&pcm);
        // the originals' audio strf, as they have it (it says PCM, mono, 8-bit; the player ignores it)
        let head = old.at(0, old.movi);
        let find = |what: &[u8], from: usize| head[from..].windows(4).position(|x| x == what).map(|i| from + i);
        let strf = find(b"auds", 0).and_then(|p| find(b"strf", p)).and_then(|q| {
            let n = u32::from_le_bytes(head.get(q + 4..q + 8)?.try_into().ok()?) as usize;
            head.get(q + 8..q + 8 + n).map(<[u8]>::to_vec)
        });
        let rate = (stream.len() as u64 * old.rate as u64 / (frames.len() as u64 * old.scale as u64).max(1)).max(1);
        sound = Some(Sound { strf: strf.unwrap_or_default(), scale: 1, rate: rate as u32, length: stream.len() as u32 });
    }
    let mut out = Writer::new(std::io::Cursor::new(Vec::new()), old, b"MV30", frames.len(), sound)?;
    // the originals preload about three pairs before frame 0
    let mut at = stream.len().min(3 * 2 * BLOCK);
    if at > 0 {
        out.chunk(b"01wb", &stream[..at])?;
    }
    let per = (stream.len() - at).div_ceil(frames.len()).next_multiple_of(16);
    for (i, f) in frames.iter().enumerate() {
        out.chunk(b"00db", f)?;
        if at < stream.len() {
            let n = if i + 1 == frames.len() { stream.len() - at } else { per.min(stream.len() - at) };
            out.chunk(b"01wb", &stream[at..at + n])?;
            at += n;
        }
    }
    let total: usize = frames.iter().map(|f| f.len()).sum();
    let sound = if stream.is_empty() { Line::plain("") } else { line!(", sound %.1f s", stream.len() as f64 / 32.0 * 28.0 / SOUND_RATE as f64) };
    log(line!("%s: %d key frames, %.1f MB of picture%s", base_name(name.as_ref()), frames.len(), total as f64 / 1048576.0, sound));
    Ok(out.close()?.into_inner())
}
