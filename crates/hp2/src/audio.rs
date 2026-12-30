//! Sounds as samples: made another rate, WAVs in and out, music files of any usual kind (MP3, OGG, FLAC, AIFF: libsndfile),
//! their tags, and what a Jukebox name can hold of them.

use crate::codec::SAMPLES;
use crate::dll::SNDFILE;
use crate::history::base_name;
use crate::{Fault, Res, bail, fault};
use realfft::RealFftPlanner;
use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub const EXTS: [&str; 8] = ["wav", "mp3", "ogg", "oga", "opus", "flac", "aif", "aiff"];
pub fn is_audio(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Samples, the channels' in turn.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pcm {
    pub ch: usize,
    pub rate: u32,
    pub data: Vec<i16>,
}
impl Pcm {
    pub fn new(ch: usize, rate: u32, data: Vec<i16>) -> Pcm {
        Pcm { ch, rate, data }
    }
    pub fn mono(rate: u32, data: Vec<i16>) -> Pcm {
        Pcm { ch: 1, rate, data }
    }
    /// Channels of any lengths, the shorter ones silent at the end.
    pub fn of(rate: u32, chans: &[Vec<i16>]) -> Pcm {
        let n = chans.iter().map(Vec::len).max().unwrap_or(0);
        let data = (0..n).flat_map(|i| chans.iter().map(move |c| c.get(i).copied().unwrap_or(0))).collect();
        Pcm { ch: chans.len(), rate, data }
    }
    /// Samples of a channel.
    pub fn len(&self) -> usize {
        self.data.len() / self.ch.max(1)
    }
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
    pub fn seconds(&self) -> f64 {
        self.len() as f64 / self.rate.max(1) as f64
    }
    pub fn channel(&self, c: usize) -> Vec<i16> {
        self.data.iter().skip(c).step_by(self.ch).copied().collect()
    }
    /// The channels as one.
    pub fn mixed(&self) -> Vec<i16> {
        if self.ch == 1 {
            return self.data.clone();
        }
        self.data.chunks_exact(self.ch).map(|f| (f.iter().map(|x| *x as i32).sum::<i32>() as f64 / self.ch as f64) as i16).collect()
    }
    /// One channel said on both sides.
    pub fn stereo(self) -> Pcm {
        if self.ch != 1 {
            return self;
        }
        Pcm { ch: 2, rate: self.rate, data: self.data.iter().flat_map(|x| [*x, *x]).collect() }
    }
    pub fn bytes(&self) -> Vec<u8> {
        self.data.iter().flat_map(|x| x.to_le_bytes()).collect()
    }
    pub fn wav(&self) -> Vec<u8> {
        let (body, block) = (self.data.len() * 2, self.ch * 2);
        let mut out = Vec::with_capacity(44 + body);
        out.extend(b"RIFF");
        out.extend((36 + body as u32).to_le_bytes());
        out.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        out.extend((self.ch as u16).to_le_bytes());
        out.extend(self.rate.to_le_bytes());
        out.extend((self.rate * block as u32).to_le_bytes());
        out.extend((block as u16).to_le_bytes());
        out.extend(b"\x10\0data");
        out.extend((body as u32).to_le_bytes());
        out.extend(self.bytes());
        out
    }
    /// At another rate, by its spectrum: what the new rate cannot hold is taken out (a plain line between samples folded it
    /// back as a whistle).
    pub fn at(self, rate: u32) -> Pcm {
        if self.is_empty() || self.rate == rate {
            return Pcm { rate, ..self };
        }
        let (src, dst) = (self.rate as usize, rate as usize);
        let g = gcd(src, dst);
        let (a, b) = (src / g, dst / g);
        // zeros after the end, so that it does not run into the start
        let m = smooth((self.len() + 2048).div_ceil(a));
        let take = (self.len() as f64 * dst as f64 / src as f64) as usize;
        self.turned(a * m, b * m, take, rate)
    }
    /// A sound that goes round (its end is what stands before its start) made this many samples.
    pub fn round(self, rate: u32, length: usize) -> Pcm {
        if self.is_empty() || (self.rate == rate && self.len() == length) {
            return Pcm { rate, ..self };
        }
        let n = self.len();
        self.turned(n, length, length, rate)
    }
    fn turned(self, size: usize, out: usize, take: usize, rate: u32) -> Pcm {
        let half = size.min(out) / 2;
        // the top sixteenth fades out: a sharp edge would ring
        let slope = (half / 16).max(1).min(half);
        let mut keep = vec![1.0; half + 1];
        if size != out && slope > 0 {
            let step = std::f64::consts::PI / slope as f64;
            for (i, k) in keep[half - slope..].iter_mut().enumerate() {
                *k = 0.5 + 0.5 * (if i == slope { std::f64::consts::PI } else { i as f64 * step }).cos();
            }
        }
        let mut plan = RealFftPlanner::<f64>::new();
        let (to, back) = (plan.plan_fft_forward(size), plan.plan_fft_inverse(out));
        let (by, up) = (1.0 / out as f64, out as f64 / size as f64);
        let mut data = vec![0i16; take * self.ch];
        for c in 0..self.ch {
            let mut x: Vec<f64> = self.data.iter().skip(c).step_by(self.ch).map(|v| *v as f64).collect();
            x.resize(size, 0.0);
            let mut spectrum = to.make_output_vec();
            to.process(&mut x, &mut spectrum).expect("the lengths are the plan's");
            let mut kept = back.make_input_vec();
            for ((k, s), w) in kept.iter_mut().zip(&spectrum).zip(&keep) {
                *k = s * w;
            }
            kept[0].im = 0.0;
            if out.is_multiple_of(2) {
                kept.last_mut().unwrap().im = 0.0;
            }
            let mut y = back.make_output_vec();
            back.process(&mut kept, &mut y).expect("the lengths are the plan's");
            for (d, v) in data.iter_mut().skip(c).step_by(self.ch).zip(&y) {
                *d = (v * by * up).round_ties_even().clamp(-32768.0, 32767.0) as i16;
            }
        }
        Pcm { ch: self.ch, rate, data }
    }
    /// Whole frames of the chip's, silence at the end.
    pub fn padded(mut x: Vec<i16>) -> Vec<i16> {
        x.resize(x.len().next_multiple_of(SAMPLES), 0);
        x
    }
}
fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}
/// The least number from n on with no factor but 2, 3 and 5: a fast length for the transform.
fn smooth(n: usize) -> usize {
    let mut best = n.max(2).next_power_of_two();
    let mut p5 = 1;
    while p5 < best {
        let mut p35 = p5;
        while p35 < best {
            best = best.min(p35 * n.div_ceil(p35).next_power_of_two());
            p35 *= 3;
        }
        p5 *= 5;
    }
    best
}

// ---- files ----------------------------------------------------------------------------------------------------------------------

/// Why a WAV is not one for the plain reader.
enum Not {
    /// Another form: libsndfile may know it.
    Other,
    Short,
    Refused(Fault),
}
/// 16-bit samples of a plain WAV of 8 to 32 bits.
fn plain_wav(b: &[u8], name: &str) -> Result<Pcm, Not> {
    let chunk = |at: usize, end: usize| -> Option<(&[u8], usize)> {
        let h = b.get(at..at + 8).filter(|_| at + 8 <= end)?;
        Some((&h[..4], u32::from_le_bytes(h[4..].try_into().unwrap()) as usize))
    };
    let (id, size) = chunk(0, b.len()).ok_or(Not::Short)?;
    if id != b"RIFF" || size < 4 || b.get(8..12) != Some(b"WAVE") {
        return Err(Not::Other);
    }
    let end = b.len().min(8 + size);
    let (mut at, mut fmt) = (12, None);
    while let Some((id, size)) = chunk(at, end) {
        let body = &b[at + 8..end.min(at + 8 + size)];
        if id == b"fmt " {
            let u16_at = |i: usize| body.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]])).ok_or(Not::Short);
            let (tag, ch, bits) = (u16_at(0)?, u16_at(2)? as usize, u16_at(14)?);
            let rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            const PCM: [u8; 16] = [1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71];
            match tag {
                1 => {}
                0xFFFE if body.get(24..40).ok_or(Not::Short)? == PCM => {}
                _ => return Err(Not::Other),
            }
            if bits == 0 || ch == 0 {
                return Err(Not::Other);
            }
            fmt = Some((ch, rate, bits.div_ceil(8) as usize));
        } else if id == b"data" {
            let Some((ch, rate, width)) = fmt else { return Err(Not::Other) };
            let whole = body.len().min(size / (ch * width) * (ch * width));
            let body = &body[..whole];
            if body.is_empty() {
                return Err(Not::Refused(fault!("%s: no sound in it", name)));
            }
            let one: fn(&[u8]) -> i16 = match width {
                1 => |x| (x[0] as i16 - 128) * 256,
                2 => |x| i16::from_le_bytes([x[0], x[1]]),
                3 => |x| i16::from_le_bytes([x[1], x[2]]),
                4 => |x| i16::from_le_bytes([x[2], x[3]]),
                _ => return Err(Not::Refused(fault!("%s: %d-byte samples are not supported", name, width))),
            };
            let data = body.chunks_exact(ch * width).flat_map(|f| f.chunks_exact(width).take(2).map(one)).collect();
            return Ok(Pcm { ch: ch.min(2), rate, data });
        }
        at += 8 + size + (size & 1);
    }
    Err(Not::Other)
}

/// A music file's samples as they are, one or two channels (the front left and right of more).
pub fn read(path: &Path) -> Res<Pcm> {
    let name = base_name(path);
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        match plain_wav(&fs::read(path)?, &name) {
            Ok(p) => return Ok(p),
            Err(Not::Other) => {}
            Err(Not::Short) => bail!("%s: can't read it (%s)", name, crate::line!("cut short")),
            Err(Not::Refused(f)) => return Err(f),
        }
    }
    let f = Snd::open(path).map_err(|e| match e {
        Ok(why) => fault!("%s: can't read it (%s)", &name, why),
        Err(f) => f,
    })?;
    let ch = f.info.channels as usize;
    let mut all = vec![0f64; 1 << 16];
    let (mut data, room) = (Vec::new(), all.len() / ch);
    loop {
        let n = unsafe { (f.lib.read)(f.at, all.as_mut_ptr(), room as i64) }.max(0) as usize;
        if n == 0 {
            break;
        }
        data.extend(all[..n * ch].chunks_exact(ch).flat_map(|f| f.iter().take(2).copied()).map(|x| {
            if x.is_nan() { 0.0 } else { x.clamp(f64::MIN, f64::MAX) }
        }));
    }
    if data.is_empty() {
        bail!("%s: no sound in it", name);
    }
    let top = data.iter().fold(1.0f64, |t, x| t.max(x.abs()));
    let k = 32767.0 / top;
    Ok(Pcm { ch: ch.min(2), rate: f.info.rate as u32, data: data.iter().map(|x| (x * k).round_ties_even() as i16).collect() })
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SfInfo {
    frames: i64,
    rate: c_int,
    channels: c_int,
    format: c_int,
    sections: c_int,
    seekable: c_int,
}
#[derive(Clone, Copy)]
struct SndLib {
    open: unsafe extern "C" fn(*const u16, c_int, *mut SfInfo) -> *mut c_void,
    read: unsafe extern "C" fn(*mut c_void, *mut f64, i64) -> i64,
    text: unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char,
    why: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
}
/// A file open in libsndfile.
struct Snd {
    lib: SndLib,
    at: *mut c_void,
    info: SfInfo,
}
impl Snd {
    fn lib() -> Res<SndLib> {
        unsafe {
            Ok(SndLib {
                open: SNDFILE.get(c"sf_wchar_open")?, read: SNDFILE.get(c"sf_readf_double")?, text: SNDFILE.get(c"sf_get_string")?,
                why: SNDFILE.get(c"sf_strerror")?, close: SNDFILE.get(c"sf_close")?,
            })
        }
    }
    /// The error: libsndfile's words, or a fault of our own.
    fn open(path: &Path) -> Result<Snd, Result<String, Fault>> {
        let lib = Snd::lib().map_err(Err)?;
        fs::File::open(path).map_err(|e| Err(e.into()))?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut info = SfInfo::default();
        const READ: c_int = 0x10;
        let at = unsafe { (lib.open)(wide.as_ptr(), READ, &mut info) };
        if at.is_null() || info.channels < 1 {
            let why = unsafe { CStr::from_ptr((lib.why)(std::ptr::null_mut())) }.to_string_lossy().trim_end_matches('.').to_string();
            return Err(Ok(why));
        }
        Ok(Snd { lib, at, info })
    }
    fn text(&self, which: c_int) -> String {
        let p = unsafe { (self.lib.text)(self.at, which) };
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().trim().to_string() }
    }
}
impl Drop for Snd {
    fn drop(&mut self) {
        unsafe { (self.lib.close)(self.at) };
    }
}

// ---- tags -----------------------------------------------------------------------------------------------------------------------

/// ID3v1's genres by number (and Winamp's to 79), for "(17)" or "17" in a genre frame or v1's byte.
const ID3_GENRES: [&str; 80] = [
    "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip Hop", "Jazz", "Metal", "New Age", "Oldies", "Other", "Pop", "R&B",
    "Rap", "Reggae", "Rock", "Techno", "Industrial", "Alternative", "Ska", "Death Metal", "Pranks", "Soundtrack", "Euro Techno", "Ambient",
    "Trip Hop", "Vocal", "Jazz Funk", "Fusion", "Trance", "Classical", "Instrumental", "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise",
    "Alternative Rock", "Bass", "Soul", "Punk", "Space", "Meditative", "Instrumental Pop", "Instrumental Rock", "Ethnic", "Gothic", "Darkwave",
    "Techno Industrial", "Electronic", "Pop Folk", "Eurodance", "Dream", "Southern Rock", "Comedy", "Cult", "Gangsta", "Top 40", "Christian Rap",
    "Pop Funk", "Jungle", "Native American", "Cabaret", "New Wave", "Psychedelic", "Rave", "Showtunes", "Trailer", "Lo Fi", "Tribal", "Acid Punk",
    "Acid Jazz", "Polka", "Retro", "Musical", "Rock & Roll", "Hard Rock",
];

/// What a music file says of itself; empty: nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub genre: String,
}
type Found = BTreeMap<&'static str, String>;

fn latin(b: &[u8]) -> String {
    b.iter().map(|c| *c as char).collect()
}
fn syncsafe(b: &[u8]) -> usize {
    b.iter().fold(0, |n, x| n << 7 | *x as usize)
}
fn unsynced(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        out.push(b[i]);
        i += if b[i] == 0xFF && b.get(i + 1) == Some(&0) { 2 } else { 1 };
    }
    out
}
/// The first value of an ID3v2 text frame.
fn text_frame(data: &[u8]) -> String {
    let Some((enc, raw)) = data.split_first() else { return String::new() };
    let wide = |raw: &[u8], big: bool| -> Option<String> {
        if !raw.len().is_multiple_of(2) {
            return None;
        }
        String::from_utf16(&raw.chunks_exact(2).map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect::<Vec<_>>()).ok()
    };
    let s = match enc {
        0 => Some(latin(raw)),
        1 => match raw {
            [0xFF, 0xFE, r @ ..] => wide(r, false),
            [0xFE, 0xFF, r @ ..] => wide(r, true),
            r => wide(r, false),
        },
        2 => wide(raw, true),
        _ => Some(String::from_utf8_lossy(raw).into_owned()),
    };
    s.unwrap_or_else(|| latin(raw)).split('\0').next().unwrap_or_default().trim().to_string()
}
fn id3v2(b: &[u8]) -> Found {
    let mut out = Found::new();
    let Some(head) = b.get(..10).filter(|h| &h[..3] == b"ID3" && (2..=4).contains(&h[3])) else { return out };
    let (ver, flags) = (head[3], head[5]);
    let mut tag = b[10..b.len().min(10 + syncsafe(&head[6..10]))].to_vec();
    if flags & 0x80 != 0 && ver < 4 {
        tag = unsynced(&tag); // the whole of it unsynchronised
    }
    let mut p = 0;
    if flags & 0x40 != 0 && ver >= 3 && tag.len() >= 4 {
        // an extended header
        p = if ver == 3 { 4 + u32::from_be_bytes(tag[..4].try_into().unwrap()) as usize } else { syncsafe(&tag[..4]) };
    }
    let (id, head) = if ver == 2 { (3, 6) } else { (4, 10) };
    while let Some(h) = tag.get(p..p.saturating_add(head)) {
        let name = &h[..id];
        if !name.iter().all(u8::is_ascii_alphanumeric) {
            break;
        }
        let (size, fl) = match ver {
            2 => (h[3..6].iter().fold(0, |n, x| n << 8 | *x as usize), 0),
            3 => (u32::from_be_bytes(h[4..8].try_into().unwrap()) as usize, h[9]),
            _ => (syncsafe(&h[4..8]), h[9]),
        };
        let from = p + head;
        let mut data = tag[from.min(tag.len())..from.saturating_add(size).min(tag.len())].to_vec();
        p = from.saturating_add(size);
        let key = match name {
            b"TIT2" | b"TT2" => "title",
            b"TPE1" | b"TP1" => "artist",
            b"TALB" | b"TAL" => "album",
            b"TCON" | b"TCO" => "genre",
            b"TPE2" | b"TP2" => "albumartist",
            _ => continue,
        };
        // compressed or encrypted ones are left
        if out.contains_key(key) || (ver == 3 && fl & 0xC0 != 0) || (ver == 4 && fl & 0x0C != 0) {
            continue;
        }
        if ver == 4 {
            if fl & 1 != 0 {
                data.drain(..data.len().min(4)); // a data length before the text
            }
            if fl & 2 != 0 {
                data = unsynced(&data);
            }
        }
        let v = text_frame(&data);
        if !v.is_empty() {
            out.insert(key, v);
        }
    }
    out
}
fn id3v1(b: &[u8]) -> Found {
    let mut out = Found::new();
    let Some(t) = b.len().checked_sub(128).map(|i| &b[i..]).filter(|t| t.starts_with(b"TAG")) else { return out };
    for (k, r) in [("title", 3..33), ("artist", 33..63), ("album", 63..93)] {
        let s = latin(t[r].split(|c| *c == 0).next().unwrap()).trim().to_string();
        if !s.is_empty() {
            out.insert(k, s);
        }
    }
    if let Some(g) = ID3_GENRES.get(t[127] as usize) {
        out.insert("genre", g.to_string());
    }
    out
}
/// ID3's genre forms ("(17)", "(17)Rock", "17", "Rock") as a name.
fn genre(g: &str) -> String {
    let g = g.trim();
    let by = |n: &str| n.parse::<usize>().ok().and_then(|n| ID3_GENRES.get(n)).unwrap_or(&"").to_string();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if let Some((n, rest)) = g.strip_prefix('(').and_then(|r| r.split_once(')')).filter(|(n, _)| digits(n)) {
        return if rest.trim().is_empty() { by(n) } else { rest.trim().into() };
    }
    if digits(g) { by(g) } else { g.into() }
}
/// What a music file's tags say.
pub fn tags(path: &Path) -> Tags {
    let mut out = Found::new();
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3")) {
        let b = fs::read(path).unwrap_or_default();
        out = id3v2(&b);
        for (k, v) in id3v1(&b) {
            out.entry(k).or_insert(v);
        }
    }
    const THEIR: [(&str, c_int); 4] = [("title", 1), ("artist", 4), ("album", 7), ("genre", 16)];
    if THEIR.iter().any(|(k, _)| !out.contains_key(k)) {
        if let Ok(f) = Snd::open(path) {
            for (k, n) in THEIR {
                let v = f.text(n);
                if !v.is_empty() {
                    out.entry(k).or_insert(v);
                }
            }
        }
    }
    let mut get = |k: &str| out.remove(k).unwrap_or_default();
    let (artist, second) = (get("artist"), get("albumartist"));
    Tags { artist: if artist.is_empty() { second } else { artist }, title: get("title"), album: get("album"), genre: genre(&get("genre")) }
}

// ---- what a Jukebox name can hold ------------------------------------------------------------------------------------------------

fn cyrillic(c: char) -> Option<&'static str> {
    const LETTERS: [&str; 33] = [
        "a", "b", "v", "g", "d", "e", "yo", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t", "u", "f", "kh", "ts", "ch", "sh", "shch",
        "", "y", "", "e", "yu", "ya",
    ];
    "абвгдеёжзийклмнопрстуфхцчшщъыьэюя".chars().position(|x| x == c).map(|i| LETTERS[i]).or(match c {
        'і' => Some("i"),
        'ї' => Some("yi"),
        'є' => Some("ye"),
        'ґ' => Some("g"),
        'ў' => Some("u"),
        _ => None,
    })
}
fn same(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{2032}' => "'",
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{2033}' | '«' | '»' => "\"",
        '\u{2010}'..='\u{2014}' | '\u{2212}' | '\u{a0}' | '-' => " ",
        '…' => "...",
        'ł' => "l",
        'Ł' => "L",
        'đ' => "d",
        'Đ' => "D",
        'ı' => "i",
        'œ' => "oe",
        'Œ' => "OE",
        _ => return None,
    })
}
/// As a Jukebox name's field holds it: Latin letters (Cyrillic ones by their sound, accents kept where the game's font has
/// them), no '-' (the game splits names on it), no control characters.
pub fn game_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if let Some(t) = same(c) {
            out.push_str(t);
            continue;
        }
        let mut low = c.to_lowercase();
        let low = (low.next().unwrap(), low.next());
        if let (l, None) = low {
            if let Some(t) = cyrillic(l) {
                match t.chars().next() {
                    Some(first) if l != c => {
                        out.push(first.to_ascii_uppercase());
                        out.push_str(&t[1..]);
                    }
                    _ => out.push_str(t),
                }
                continue;
            }
        }
        if (c as u32) < 32 {
            out.push(' ');
        } else if (c as u32) < 256 {
            out.push(c);
        } else {
            // the letter without its marks; one of no Latin form is left out
            let base: String = c.nfkd().filter(|c| !is_combining_mark(*c)).collect();
            if base.chars().all(|c| (c as u32) < 256) {
                out.push_str(&base);
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// An artist and a title from a file's name: "Artist - Title", or the name for the title.
pub fn of_file_name(path: &Path) -> (String, String) {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    // a leading track number
    let digits = stem.chars().take_while(char::is_ascii_digit).count();
    let rest = stem[digits..].trim_start_matches([' ', '.', '_', '-']);
    let stem = if (1..=3).contains(&digits) && rest.len() < stem.len() - digits { rest } else { &stem };
    let stem = stem.replace('_', " ").trim().to_string();
    match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().into(), t.trim().into()),
        None => (String::new(), stem),
    }
}
