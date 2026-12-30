//! The game's sound: effects banks (SOUND\*.MSH + *.MSB), the music (SOUND\JUKEBOXM.JBC) and speech
//! (SOUND\SPEECH\<LANGUAGE>BAN.PCK + DAT.PCK). All of it is the SPU's ADPCM.
//!
//! Effects: the .MSH is u32 size, u32 pad, u32 count, then 52-byte records {char[32] name, s8 pan, u8 loop/channel (bit 0
//! loops, bit 4 the right half of a stereo pair), u16 rate, u16 volume, u16 effect volume, u32 offset in the .MSB, u32 ADSR,
//! u32 0}; the .MSH is padded to 64 bytes. A patch runs to the next one's offset. It starts with a frame of zeros; a patch that
//! loops has the flags 6, 2, ..., 3 (from its second frame to its last), one that does not ends with 1.
//!
//! Music: a 32-byte header (16, 2 channels, 32000 Hz, 1, 4096), an index of 4096 bytes at 32 (a 64-byte category with the
//! count, then 96-byte tunes {u32 offset of the tune's 48-byte VAG header, u32 size, u32 0, char[84] name}), each tune's audio
//! at offset + 48 on a 2048-byte boundary, stereo in 0x8000-byte blocks left then right; the last real frame of both channels
//! has the flag 1 and the next the flag 7, and the last pair is padded to its full size.
//!
//! Speech: the BAN's 16-byte entries {u32 count/handle, u32 the bank's offset in the BAN, u32 0, u32 the bank's base in the
//! DAT}; a bank: u16 id, u16 sub, u8 flags (low nibble: parameters a sample), u8 samples, u8 queue, u8 unit (U = (b+1)*256),
//! u16 end in units, u16; from +12 each sample's big-endian u16 offset in units and its parameters. A clip at base + offset*U is
//! a 48-byte VAG header and mono ADPCM at 24000 Hz. The game plays a clip to the next clip's offset (the VAG header is
//! skipped, its size not read), so a replaced clip gets a place of its own length: its bank is laid out anew and the DAT
//! rebuilt back to back (Speech::build).
//!
//! Files may change size: the port builds its archive from the files at start. Keep the names: the game finds patches by name.

use crate::audio::{self, Pcm, game_text};
use crate::chunk::{bhash, put_u32, u16_at, u32_at};
use crate::codec::{Adpcm, FRAME, SAMPLES};
use crate::history::{base_name, orig, under};
use crate::stage::{self, Bytes};
use crate::{Line, Res, bail, car, line};
use rayon::prelude::*;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::ops::{Deref, Range};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MUSIC: &str = "SOUND/JUKEBOXM.JBC";
pub const SPEECH_RATE: u32 = 24000;
pub const MUSIC_RATE: u32 = 32000;
/// A channel's block in a stereo stream.
pub const BLOCK: usize = 0x8000;

// ---- ADPCM with flags --------------------------------------------------------------------------------------------------------------

/// ADPCM frames to samples, stopping at an end flag (1: this frame counts, 7: it does not).
pub fn decode_mono(data: &[u8]) -> Vec<i16> {
    let end = data.chunks_exact(FRAME).position(|f| f[1] == 7 || f[1] == 1).map_or(data.len() / FRAME, |i| i + (data[i * FRAME + 1] == 1) as usize);
    Adpcm::default().decode(&data[..end * FRAME])
}

/// (the nibbles, the shift, the largest error) of a frame coded with filter 0: without the samples in front of it.
fn alone(x: &[i16]) -> ([i32; SAMPLES], u8, i32) {
    let (mut best, mut out) = (i64::MAX, ([0; SAMPLES], 0, 0));
    for s in 0..13u8 {
        let step = 1i32 << (12 - s);
        let q: [i32; SAMPLES] = std::array::from_fn(|i| ((x[i] as f64 / step as f64).round_ties_even() as i32).clamp(-8, 7));
        let far = |i: usize| (q[i] * step - x[i] as i32).abs();
        let err: i64 = (0..SAMPLES).map(|i| far(i) as i64 * far(i) as i64).sum();
        if err < best {
            (best, out) = (err, (q, s, (0..SAMPLES).map(far).max().unwrap()));
        }
    }
    out
}
/// Samples to ADPCM frames (flags 0), a frame of zeros first if `lead`, padded to whole frames. `round`: the first frame is
/// coded alone (filter 0). The chip goes on over a loop with the last two samples of its end, and a first frame coded from the
/// silence in front of it came out wrong from the second round on: a click on every round.
pub fn encode_mono(pcm: &[i16], lead: bool, round: bool) -> Vec<u8> {
    let pcm = Pcm::padded(pcm.to_vec());
    let (mut coder, mut out, mut rest) = (Adpcm::default(), vec![0; if lead { FRAME } else { 0 }], &pcm[..]);
    if round && !pcm.is_empty() {
        let (q, shift, _) = alone(&pcm[..SAMPLES]);
        let mut first = vec![shift, 0];
        first.extend(q.chunks_exact(2).map(|n| (n[0] & 15 | (n[1] & 15) << 4) as u8));
        coder.decode(&first);
        out.extend(first);
        rest = &pcm[SAMPLES..];
    }
    out.extend(coder.encode(rest));
    out
}
/// The sample a loop is best begun at (it is the same loop from any): its first frame, coded alone, comes out nearest there.
pub fn loop_start(pcm: &[i16]) -> usize {
    if pcm.len() < SAMPLES {
        return 0;
    }
    let worst = |at: usize| {
        let x: [i16; SAMPLES] = std::array::from_fn(|i| pcm[(at + i) % pcm.len()]);
        alone(&x).2
    };
    (0..pcm.len()).step_by(SAMPLES / 4).min_by_key(|at| worst(*at)).unwrap_or(0)
}
/// The effects' flags: looping 0, 6, 2.., 3 (at least three frames); not looping 0.., 1.
pub fn set_flags(mut b: Vec<u8>, round: bool) -> Vec<u8> {
    if round {
        b.resize(b.len().max(3 * FRAME), 0);
    }
    let n = b.len() / FRAME;
    for i in round as usize..n {
        b[i * FRAME + 1] = match (round, i + 1 == n) {
            (true, _) if i == 1 => 6,
            (true, true) => 3,
            (true, false) => 2,
            (false, last) => last as u8,
        };
    }
    b
}

/// Bytes of a file, or made ones.
#[derive(Clone)]
pub struct Part {
    of: Bytes,
    at: Range<usize>,
}
impl Part {
    fn of(b: &Bytes, from: usize, to: usize) -> Part {
        let to = to.min(b.len());
        Part { of: b.clone(), at: from.min(to)..to }
    }
}
impl From<Vec<u8>> for Part {
    fn from(b: Vec<u8>) -> Part {
        Part { at: 0..b.len(), of: Arc::new(b) }
    }
}
impl Deref for Part {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.of[self.at.clone()]
    }
}
/// The text of a field that ends with a zero.
fn text(b: &[u8]) -> String {
    b.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()
}

// ---- effects banks -----------------------------------------------------------------------------------------------------------------

const PATCH: usize = 52;
#[derive(Clone)]
pub struct Patch {
    pub raw: [u8; PATCH],
    pub audio: Part,
    /// Replaced since the bank was read.
    pub new: bool,
}
impl Patch {
    pub fn name(&self) -> String {
        text(&self.raw[..32])
    }
    pub fn loops(&self) -> bool {
        self.raw[33] & 1 != 0
    }
    fn right(&self) -> bool {
        self.raw[33] & 16 != 0
    }
    pub fn rate(&self) -> u32 {
        u16_at(&self.raw, 34) as u32
    }
}
#[derive(Clone)]
pub struct Bank {
    pub patches: Vec<Patch>,
}
impl Bank {
    pub fn read(msh: &[u8], msb: &Bytes) -> Res<Bank> {
        if msh.len() < 12 || msh.len() < 12 + PATCH * u32_at(msh, 8) as usize {
            bail!("it is not an effects bank");
        }
        let raws: Vec<[u8; PATCH]> = msh[12..].chunks_exact(PATCH).take(u32_at(msh, 8) as usize).map(|c| c.try_into().unwrap()).collect();
        let at = |i: usize| raws.get(i).map_or(msb.len(), |r| u32_at(r, 40) as usize);
        let patches = raws.iter().enumerate().map(|(i, r)| Patch { raw: *r, audio: Part::of(msb, at(i), at(i + 1)), new: false }).collect();
        Ok(Bank { patches })
    }
    /// The sounds: a name and its patches, one or the left and the right.
    pub fn sounds(&self) -> Vec<(String, Vec<usize>)> {
        let (mut out, mut i) = (Vec::new(), 0);
        while let Some(p) = self.patches.get(i) {
            let two = self.patches.get(i + 1).is_some_and(|q| q.right() && q.name() == p.name());
            out.push((p.name(), if two { vec![i, i + 1] } else { vec![i] }));
            i += 1 + two as usize;
        }
        out
    }
    /// The sound without the patch's frame of zeros in front.
    pub fn pcm(&self, idx: &[usize]) -> Pcm {
        let chans: Vec<Vec<i16>> = idx.iter().map(|i| decode_mono(&self.patches[*i].audio).split_off_at(SAMPLES)).collect();
        Pcm::of(self.patches[idx[0]].rate(), &chans)
    }
    /// A sound for these patches: made their rate and channels, with the flags they have.
    fn made(&self, idx: &[usize], pcm: Pcm) -> Vec<Vec<u8>> {
        let target = self.patches[idx[0]].rate();
        let loops: Vec<bool> = idx.iter().map(|i| self.patches[*i].loops()).collect();
        let pcm = if loops.iter().all(|l| *l) {
            // whole frames: a frame filled up with silence would be a click on every round
            let frames = (pcm.len() as f64 * target as f64 / pcm.rate as f64 / SAMPLES as f64).round_ties_even().max(3.0) as usize;
            pcm.round(target, frames * SAMPLES)
        } else {
            pcm.at(target)
        };
        let chan = |k: usize| if idx.len() == 1 { pcm.mixed() } else { pcm.channel(k.min(pcm.ch - 1)) };
        loops.iter().enumerate().map(|(k, l)| set_flags(encode_mono(&chan(k), true, *l), *l)).collect()
    }
    /// (msh, msb): the offsets made again from the patches' sizes.
    fn build(&self) -> [Vec<u8>; 2] {
        let (mut msb, mut recs) = (Vec::new(), Vec::new());
        for p in &self.patches {
            msb.resize(msb.len().next_multiple_of(16), 0);
            let mut r = p.raw;
            put_u32(&mut r, 40, msb.len() as u32);
            recs.extend(r);
            msb.extend_from_slice(&p.audio);
        }
        let n = 12 + recs.len();
        let all = n.next_multiple_of(64);
        let mut msh = Vec::with_capacity(all);
        [all, all - n, self.patches.len()].iter().for_each(|x| msh.extend((*x as u32).to_le_bytes()));
        msh.extend(recs);
        msh.resize(all, 0);
        [msh, msb]
    }
}
trait SplitOff {
    fn split_off_at(self, n: usize) -> Self;
}
impl SplitOff for Vec<i16> {
    fn split_off_at(mut self, n: usize) -> Self {
        self.split_off(n.min(self.len()))
    }
}

/// The engine banks as the game asks for them (NEWEDNF...) and the car types that use each, from the car records (GLOBALB
/// 0x34600, the engine's bank at +816).
pub fn engine_banks(data: &Path) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    let recs = stage::read(&under(data, crate::assets::GLOBALB)).and_then(|b| car::records(&b)).unwrap_or_default();
    for r in &recs {
        let e = engine_of(r);
        if !e.is_empty() {
            match out.iter_mut().find(|x| x.0 == e) {
                Some(x) => x.1.push(text(&r.raw[..32])),
                None => out.push((e, vec![text(&r.raw[..32])])),
            }
        }
    }
    out
}
/// The engine bank of a car type.
pub fn engine_of(r: &car::CarType) -> String {
    r.raw.get(816..848).map(text).unwrap_or_default().to_uppercase()
}

/// An effects bank's files.
#[derive(Clone, Debug)]
pub struct BankFiles {
    pub name: String,
    /// The files' own name, where the bank's is another.
    pub was: Option<String>,
    pub msh: PathBuf,
    pub msb: PathBuf,
}
/// The banks of SOUND. A bank the install keeps by its hash (unnamed_<hash of the .MSB>, as no name was known to the
/// installer up to 0.20) takes the name the game asks for, found among the cars' engine banks: unnamed_38aae9f9 is NEWETESTAROSA, the
/// F50's engine.
pub fn banks(data: &Path) -> Vec<BankFiles> {
    let d = data.join("SOUND");
    let mut files = stage::listdir(&d).unwrap_or_default();
    files.sort();
    let mut engines = None;
    files.iter().filter(|f| f.to_uppercase().ends_with(".MSH")).filter_map(|f| {
        let stem = &f[..f.len() - 4];
        let (msh, msb) = (d.join(f), d.join(format!("{stem}.MSB")));
        if !stage::exists(&msb) {
            return None;
        }
        let real = stem.to_lowercase().strip_prefix("unnamed_").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(|h| {
            let e = engines.get_or_insert_with(|| engine_banks(data));
            e.iter().find(|e| bhash(&format!("SOUND\\{}.MSB", e.0)) == h).map(|e| e.0.clone())
        });
        Some(match real {
            Some(name) => BankFiles { name, was: Some(stem.into()), msh, msb },
            None => BankFiles { name: stem.into(), was: None, msh, msb },
        })
    }).collect()
}

// ---- music -------------------------------------------------------------------------------------------------------------------------

/// A tune's name is its fields split on '-' (ExtractJukeboxTrackStrings, 0x1aed90): artist, title, album, genre, mode; "--" is
/// an empty field, a '-' at the very end starts none. The mode (digits) is where the tune plays by default, the player's choice
/// after; these are the game's names for them (a table of menus / races without cops / races with cops, 0x2b6300).
pub const MODES: [&str; 6] = ["Off", "World Racing", "Hot Pursuit", "Menu", "Menu/Racing", "Always"];
pub const MODE_NOTES: [&str; 6] = ["never", "races without cops", "races with cops", "the menus", "menus and races without cops", "menus and every race"];
/// A tune's entry has 84 bytes for the name and its 0.
pub const NAME_ROOM: usize = 83;
/// cJukeboxPlayer's room (AddTune, 0x27d220).
pub const MAX_TUNES: usize = 128;
const ENTRY: usize = 96;
const VAG: usize = 48;

/// A tune name's fields as the game splits them (16 at most).
fn name_fields(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut it = name.chars().peekable();
    while let Some(c) = it.next() {
        if c != '-' {
            out.last_mut().unwrap().push(c);
        } else if it.peek().is_some() {
            out.push(String::new());
        }
    }
    out.truncate(16);
    out
}
/// What a tune's name says, as the game reads it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Info {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub genre: String,
    /// Of MODES.
    pub mode: usize,
}
impl Info {
    pub(crate) fn of(name: &str) -> Info {
        let mut f = name_fields(name).into_iter();
        let mut next = || f.next().unwrap_or_default();
        let (artist, title, album, genre, mode) = (next(), next(), next(), next(), next());
        let digits: String = mode.chars().take_while(char::is_ascii_digit).collect();
        Info { artist, title, album, genre, mode: digits.parse().ok().filter(|m| *m < MODES.len()).unwrap_or(0) }
    }
    pub fn name(&self) -> String {
        format!("{}-{}-{}-{}-{}", self.artist, self.title, self.album, self.genre, self.mode)
    }
}

#[derive(Clone)]
pub struct Tune {
    /// A 48-byte VAG header, then the stereo ADPCM in blocks.
    pub data: Part,
    entry: [u8; ENTRY],
    pub name: String,
    /// Added, replaced or named anew since the music was read.
    pub new: bool,
}
impl Tune {
    /// The name it had when it was read; empty: it is a new one.
    pub fn read_as(&self) -> String {
        text(&self.entry[12..])
    }
    pub fn info(&self) -> Info {
        Info::of(&self.name)
    }
    fn seconds(&self) -> f64 {
        self.data.len().saturating_sub(VAG) as f64 / 2.0 / FRAME as f64 * SAMPLES as f64 / MUSIC_RATE as f64
    }
    pub fn pcm(&self) -> Pcm {
        let pairs = self.data.get(VAG..).unwrap_or_default().chunks_exact(2 * BLOCK);
        let side = |r: bool| decode_mono(&pairs.clone().flat_map(|p| &p[if r { BLOCK..2 * BLOCK } else { 0..BLOCK }]).copied().collect::<Vec<u8>>());
        let (mut l, mut r) = rayon::join(|| side(false), || side(true));
        let n = l.len().min(r.len());
        l.truncate(n);
        r.truncate(n);
        Pcm::of(MUSIC_RATE, &[l, r])
    }
}
/// The names of a jukebox's tunes, from its beginning (its head and its index).
pub(crate) fn tune_names(b: &[u8]) -> Vec<String> {
    let index = b.get(32..).unwrap_or_default();
    let n = if index.len() < 64 { 0 } else { u32_at(index, 0) as usize };
    index.get(64..).unwrap_or_default().chunks_exact(ENTRY).take(n).map(|e| text(&e[12..])).collect()
}

#[derive(Clone)]
pub struct Jukebox {
    head: [u8; 32],
    index: Part,
    pub tunes: Vec<Tune>,
    /// One category (the game's file: "InGame") can be edited; a file of more is left as it is but for the sounds.
    pub single: bool,
    /// Names or the list changed (a sound's own change is in its tune).
    changed: bool,
}
impl Jukebox {
    pub fn read(b: &Bytes) -> Res<Jukebox> {
        let size = b.get(16..20).map_or(0, |x| u32_at(x, 0) as usize);
        if b.len() < 32 + 64 || size < 64 || b.len() < 32 + size {
            bail!("it is not the jukebox's file");
        }
        let index = Part::of(b, 32, 32 + size);
        let n = u32_at(&index, 0) as usize;
        if index.len() < 64 + ENTRY * n {
            bail!("it is not the jukebox's file");
        }
        let tunes = index[64..].chunks_exact(ENTRY).take(n).map(|e| {
            let (off, size) = (u32_at(e, 0) as usize, u32_at(e, 4) as usize);
            Tune { data: Part::of(b, off, off + size), entry: e.try_into().unwrap(), name: text(&e[12..]), new: false }
        }).collect();
        Ok(Jukebox { head: b[..32].try_into().unwrap(), index, tunes, single: u32_at(b, 12) == 1, changed: false })
    }
    /// Where another reading of the music has this tune: by the name it was read by, or the one it has.
    fn same_in(&self, i: usize, other: &Jukebox) -> Option<usize> {
        let (read_as, name) = (self.tunes[i].read_as(), &self.tunes[i].name);
        other.tunes.iter().position(|t| t.name == read_as || t.name == *name)
    }
    /// The genres in the order the game makes them (the first tune of each).
    pub fn genres(&self) -> Vec<String> {
        let mut out = Vec::new();
        for g in self.tunes.iter().map(|t| t.info().genre) {
            if !g.is_empty() && !out.contains(&g) {
                out.push(g);
            }
        }
        out
    }
    fn need_single(&self) -> Res<()> {
        if !self.single {
            bail!("This music file has more than one category: only its sounds can be changed");
        }
        Ok(())
    }
    /// The name these fields make, or what is wrong with them.
    pub fn check(&self, x: &Info, skip: Option<usize>) -> Res<String> {
        self.need_single()?;
        for (what, v) in [("Artist", &x.artist), ("Title", &x.title), ("Album", &x.album), ("Genre", &x.genre)] {
            if v.contains('-') {
                bail!("%s: no '-' in it (the game splits the name on '-')", line!(what));
            }
            if v.chars().any(|c| c as u32 > 255) {
                bail!("%s: Latin letters only (the game's font has no others)", line!(what));
            }
        }
        if x.title.trim().is_empty() {
            bail!("A title is needed");
        }
        if x.genre.trim().is_empty() {
            bail!("A genre is needed: a tune without one is not on the Jukebox screen");
        }
        if x.mode >= MODES.len() {
            bail!("The mode is one of the six");
        }
        let name = x.name();
        let n = name.chars().count();
        if n > NAME_ROOM {
            bail!("The whole name is %d letters; the game has room for %d", n, NAME_ROOM);
        }
        if let Some(k) = (0..self.tunes.len()).find(|k| Some(*k) != skip && self.tunes[*k].name == name) {
            bail!("Track %d has this name already (the game takes two tracks of one name for one)", k + 1);
        }
        Ok(name)
    }
    /// The fields made to fit with nothing asked: in the game's letters, the genre spelled as a tune of the file spells it, the
    /// album then the artist then the title cut to the name's room, and " 2", " 3" put after a title whose name another tune has.
    pub fn fit(&self, x: &Info) -> Res<Info> {
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        let genre = game_text(&x.genre);
        let genre = match self.genres().into_iter().find(|g| g.to_lowercase() == genre.to_lowercase()) {
            Some(g) => g,
            // "trance" as the game's genres are written
            None if genre.chars().any(char::is_lowercase) && !genre.chars().any(char::is_uppercase) => titled(&genre),
            None => genre,
        };
        let base = game_text(&x.title);
        let mut out = Info { artist: String::new(), title: String::new(), album: String::new(), genre: cut(&genre, 24).trim().into(), mode: x.mode };
        for n in 1..1000 {
            out.artist = game_text(&x.artist);
            out.album = game_text(&x.album);
            out.title = if n == 1 { base.clone() } else { format!("{base} {n}") };
            let mut over = out.name().chars().count() as i64 - NAME_ROOM as i64;
            for (v, least) in [(&mut out.album, 0), (&mut out.artist, 0), (&mut out.title, 8)] {
                if over <= 0 {
                    break;
                }
                let long = v.chars().count() as i64;
                let short = cut(v, (long - over).max(least) as usize).trim_end().to_string();
                over -= long - short.chars().count() as i64;
                *v = short;
            }
            let name = out.name();
            if !self.tunes.iter().any(|t| t.name == name) {
                break;
            }
        }
        self.check(&out, None)?;
        Ok(out)
    }
    /// Another name; false: it is the one it has.
    pub fn set_info(&mut self, i: usize, x: &Info) -> Res<bool> {
        let name = self.check(x, Some(i))?;
        if name == self.tunes[i].name {
            return Ok(false);
        }
        (self.tunes[i].name, self.tunes[i].new, self.changed) = (name, true, true);
        Ok(true)
    }
    /// A tune's data of samples, for insert(). A new tune's header is the first tune's (the game's are all alike but for the size).
    pub fn made(&self, pcm: Pcm) -> Vec<u8> {
        let pcm = pcm.at(MUSIC_RATE).stereo();
        let side = |c: usize| {
            let mut b = encode_mono(&pcm.channel(c), false, false);
            // the end: flag 1 on the last real frame, then a frame with 7, in both channels at the same place
            if let Some(i) = b.len().checked_sub(FRAME) {
                b[i + 1] = 1;
            }
            b.extend([0, 7]);
            b.resize(b.len() + FRAME - 2, 0);
            b
        };
        let (l, r) = rayon::join(|| side(0), || side(1));
        let pairs = l.len().div_ceil(BLOCK);
        let mut out = vec![0; VAG + pairs * 2 * BLOCK];
        if let Some(h) = self.tunes.first().and_then(|t| t.data.get(..VAG)) {
            out[..VAG].copy_from_slice(h);
        }
        out[12..16].copy_from_slice(&(2 * l.len() as u32).to_be_bytes());
        for (side, from) in [(&l, VAG), (&r, VAG + BLOCK)] {
            for (k, b) in side.chunks(BLOCK).enumerate() {
                let at = from + k * 2 * BLOCK;
                out[at..at + b.len()].copy_from_slice(b);
            }
        }
        out
    }
    /// A new tune, at the end or before tune `at`; its number.
    pub fn add(&mut self, pcm: Pcm, x: &Info, at: Option<usize>) -> Res<usize> {
        self.need_single()?;
        let data = self.made(pcm);
        self.insert(data, x, at)
    }
    pub fn insert(&mut self, data: Vec<u8>, x: &Info, at: Option<usize>) -> Res<usize> {
        self.need_single()?;
        if self.tunes.len() >= MAX_TUNES {
            bail!("The game has room for %d tracks", MAX_TUNES);
        }
        let name = self.check(x, None)?;
        let at = at.unwrap_or(self.tunes.len());
        self.tunes.insert(at, Tune { data: data.into(), entry: [0; ENTRY], name, new: true });
        self.changed = true;
        Ok(at)
    }
    pub fn remove(&mut self, i: usize) -> Res<()> {
        self.need_single()?;
        if self.tunes.len() <= 1 {
            bail!("The jukebox needs at least one track.");
        }
        self.tunes.remove(i);
        self.changed = true;
        Ok(())
    }
    /// A tune one place up or down; its new number.
    pub fn shift(&mut self, i: usize, down: bool) -> Res<usize> {
        self.need_single()?;
        let j = if down { i + 1 } else { i.wrapping_sub(1) };
        if j >= self.tunes.len() {
            return Ok(i);
        }
        self.tunes.swap(i, j);
        self.changed = true;
        Ok(j)
    }
    fn put(&mut self, i: usize, mut data: Vec<u8>) {
        // the tune's own header but for the size
        let old = &self.tunes[i].data;
        if old.len() >= VAG {
            data[..12].copy_from_slice(&old[..12]);
            data[16..VAG].copy_from_slice(&old[16..VAG]);
        }
        (self.tunes[i].data, self.tunes[i].new) = (data.into(), true);
    }
    /// The index and header for the tunes as they are now: the category's count, then each tune's 96-byte entry (its own as read,
    /// its name set). The game reads as many bytes as the header says (LoadCartridge, 0x27dac8), so past 4096 it grows by 2048.
    fn index(&self) -> ([u8; 32], Vec<u8>) {
        if !self.changed {
            return (self.head, self.index.to_vec());
        }
        let n = self.tunes.len();
        let need = 64 + ENTRY * n;
        let least = self.index.len().max(4096);
        let mut idx = vec![0; least + need.saturating_sub(least).next_multiple_of(2048)];
        idx[..64].copy_from_slice(&self.index[..64]);
        put_u32(&mut idx, 0, n as u32);
        for (t, to) in self.tunes.iter().zip(idx[64..].chunks_exact_mut(ENTRY)) {
            to.copy_from_slice(&t.entry);
            if t.read_as() != t.name {
                to[12..].fill(0);
                to[12..].iter_mut().zip(t.name.chars().take(NAME_ROOM)).for_each(|(b, c)| *b = c as u8);
            }
        }
        let mut head = self.head;
        put_u32(&mut head, 16, idx.len() as u32);
        (head, idx)
    }
    fn build(&self) -> Vec<u8> {
        let (head, idx) = self.index();
        let mut out = Vec::with_capacity(32 + idx.len() + self.tunes.iter().map(|t| t.data.len() + 2 * 2048).sum::<usize>());
        out.extend(head);
        out.extend(idx);
        for (i, t) in self.tunes.iter().enumerate() {
            // the audio after the 48-byte header on a 2048-byte boundary, as the disc has it, and a sector of zeros after each tune
            out.resize((out.len() + VAG).next_multiple_of(2048) - VAG, 0);
            let off = out.len();
            out.extend_from_slice(&t.data);
            put_u32(&mut out, 96 + ENTRY * i, off as u32);
            put_u32(&mut out, 100 + ENTRY * i, t.data.len() as u32);
            out.resize(out.len() + 2048, 0);
        }
        out.resize(out.len().next_multiple_of(2048), 0);
        out
    }
}
/// The words' first letters large, the others small.
fn titled(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        if inside { out.extend(c.to_lowercase()) } else { out.extend(c.to_uppercase()) }
        inside = c.is_alphabetic();
    }
    out
}

// ---- speech ------------------------------------------------------------------------------------------------------------------------

/// A bank of the BAN.
#[derive(Clone, Debug)]
pub struct SpeechBank {
    /// Its place in the BAN, its base in the DAT.
    at: usize,
    base: usize,
    unit: usize,
    params: usize,
    end: usize,
    offsets: Vec<u16>,
}
impl SpeechBank {
    fn read(ban: &[u8], entry: usize) -> Option<SpeechBank> {
        let e = ban.get(entry * 16..entry * 16 + 16)?;
        let (at, base) = (u32_at(e, 4) as usize, u32_at(e, 12) as usize);
        let h = ban.get(at..at.checked_add(12)?)?;
        let (params, count) = ((h[4] & 15) as usize, h[5] as usize);
        let list = ban.get(at + 12..at + 12 + count * (2 + params))?;
        let offsets = list.chunks_exact(2 + params).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        Some(SpeechBank { at, base, unit: (h[7] as usize + 1) * 256, params, end: u16_at(h, 8) as usize, offsets })
    }
    pub fn count(&self) -> usize {
        self.offsets.len()
    }
    /// The bytes of its description in the BAN.
    fn told(&self) -> Range<usize> {
        self.at..self.at + 12 + self.count() * (2 + self.params)
    }
    /// From where to where a clip is in the DAT.
    fn range(&self, i: usize) -> Range<usize> {
        let off = self.offsets[i] & 0x7FFF;
        let next = self.offsets.iter().map(|o| o & 0x7FFF).filter(|o| *o > off).min().map_or(self.end, usize::from);
        self.base + off as usize * self.unit..self.base + next * self.unit
    }
}
/// The DAT ends in the table its packer left: u32 count, then for each bank u32 n, n bytes (its file's name, a NUL, and what was
/// left of the path in the buffer), u32 size, u32 size, u32 offset; it starts where the last bank ends. The game goes by the
/// BAN; the table gives the banks their names ("19AddPrime", "CarDa"...), by offset.
#[derive(Clone)]
struct Row {
    block: Vec<u8>,
    size: [u32; 2],
    at: usize,
}
fn table_at(d: &[u8], start: usize) -> Option<Vec<Row>> {
    let word = |p: usize| d.get(p..p.checked_add(4)?).map(|b| u32_at(b, 0));
    let count = word(start)? as usize;
    if !(1..100000).contains(&count) {
        return None;
    }
    let (mut p, mut rows) = (start + 4, Vec::with_capacity(count));
    for _ in 0..count {
        let n = word(p)? as usize;
        let block = d.get(p + 4..p.checked_add(4 + n)?)?.to_vec();
        let q = p + 4 + n;
        rows.push(Row { block, size: [word(q)?, word(q + 4)?], at: word(q + 8)? as usize });
        p = q + 12;
    }
    (p == d.len()).then_some(rows)
}

#[derive(Clone)]
pub struct Speech {
    ban: Bytes,
    dat: Bytes,
    pub banks: Arc<Vec<SpeechBank>>,
    names: Arc<BTreeMap<usize, String>>,
    table: Option<Arc<Vec<Row>>>,
    /// The banks with clips put in since it was read, by their place in the BAN: all their clips as they are now. Banks that are
    /// one and the same have one list.
    new: BTreeMap<usize, Arc<Vec<Part>>>,
    marks: HashSet<(usize, usize)>,
}
impl Speech {
    pub fn read(ban: &Bytes, dat: &Bytes) -> Res<Speech> {
        let n = ban.get(..4).map_or(0, |b| u32_at(b, 0) as usize);
        let banks: Option<Vec<SpeechBank>> = (1..=ban.len() / 16).contains(&n).then(|| (0..n).map(|e| SpeechBank::read(ban, e)).collect()).flatten();
        let Some(banks) = banks else { bail!("it is not a speech file") };
        if banks.iter().any(|b| b.base + b.end * b.unit > dat.len()) {
            bail!("the speech's two files do not go together");
        }
        let mut names = BTreeMap::new();
        let ends = banks.iter().map(|b| b.base + b.end * b.unit).max();
        // the first word says where the table is
        let table = ends.and_then(|end| table_at(dat, u32_at(dat.get(..4)?, 0) as usize).or_else(|| table_at(dat, end)));
        for r in table.iter().flatten() {
            let n = text(&r.block);
            let n = if n.to_lowercase().ends_with(".dat") { n[..n.len() - 4].to_string() } else { n };
            for (b, _) in banks.iter().enumerate().filter(|(_, b)| b.base == r.at) {
                names.insert(b, n.clone());
            }
        }
        Ok(Speech { ban: ban.clone(), dat: dat.clone(), banks: banks.into(), names: names.into(), table: table.map(Arc::new), new: BTreeMap::new(), marks: HashSet::new() })
    }
    pub fn name(&self, b: usize) -> &str {
        self.names.get(&b).map_or("", |s| s)
    }
    /// From where to where a clip is in the DAT, as it was read.
    pub fn range(&self, b: usize, i: usize) -> Range<usize> {
        self.banks[b].range(i)
    }
    pub fn is_new(&self, b: usize, i: usize) -> bool {
        self.marks.contains(&(b, i))
    }
    /// A clip's bytes: its 48-byte VAG header, the ADPCM, and what is left of its place.
    pub fn clip(&self, b: usize, i: usize) -> Part {
        let bk = &self.banks[b];
        match self.new.get(&bk.at) {
            Some(l) => l[i].clone(),
            None => {
                let r = bk.range(i);
                Part::of(&self.dat, r.start, r.end)
            }
        }
    }
    /// A clip's place filled up as the DAT has it.
    fn placed(&self, b: usize, i: usize) -> Vec<u8> {
        let mut c = self.clip(b, i).to_vec();
        if let Some(l) = self.new.get(&self.banks[b].at) {
            let unit = laid(l, self.banks[b].unit).map_or(256, |l| l.0);
            c.resize(c.len().next_multiple_of(unit), 0);
        }
        c
    }
    fn seconds(&self, b: usize, i: usize) -> f64 {
        let bk = &self.banks[b];
        let n = if self.new.contains_key(&bk.at) { self.placed(b, i).len() } else { bk.range(i).len() };
        n.saturating_sub(VAG) as f64 / FRAME as f64 * SAMPLES as f64 / SPEECH_RATE as f64
    }
    pub fn pcm(&self, b: usize, i: usize) -> Pcm {
        let c = self.clip(b, i);
        if c.len() < VAG || !c.starts_with(b"VAGp") {
            return Pcm::mono(SPEECH_RATE, Vec::new());
        }
        let size = u32::from_be_bytes(c[12..16].try_into().unwrap()) as usize;
        Pcm::mono(SPEECH_RATE, decode_mono(&c[VAG..VAG + size.min(c.len() - VAG)]))
    }
    fn made(&self, b: usize, i: usize, pcm: Pcm) -> Vec<u8> {
        let data = encode_mono(&pcm.at(SPEECH_RATE).mixed(), true, false);
        let old = self.clip(b, i);
        let mut out = match old.get(..VAG).filter(|h| h.starts_with(b"VAGp")) {
            Some(h) => h.to_vec(),
            None => [&b"VAGp"[..], &[0; 44]].concat(),
        };
        out[12..16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend(data);
        out
    }
    /// b and the banks that are the same bank under another BAN entry: the same place in the DAT and the same description, byte
    /// for byte (Boulderturnout twice in English, 672 such in French). A clip put into one goes into all of them, or the game,
    /// which may take either, would sometimes say the old one.
    pub fn twins(&self, b: usize) -> Vec<usize> {
        let bk = &self.banks[b];
        let same = |o: &SpeechBank| o.base == bk.base && self.ban[o.told()] == self.ban[bk.told()];
        (0..self.banks.len()).filter(|t| *t == b || same(&self.banks[*t])).collect()
    }
    /// Clips in, each at its own length. The game plays a clip from its offset in the BAN to the next clip's
    /// (iSPCH_UnPackSample, cSEDWedge::PlaySentence), so a clip left in a longer place would end in a pause and one in a shorter
    /// place would be cut: its bank is laid out anew (build).
    fn put(&mut self, new: Vec<((usize, usize), Vec<u8>)>) -> Res<()> {
        let mut by: BTreeMap<usize, Vec<(usize, Vec<u8>)>> = BTreeMap::new();
        for ((b, i), c) in new {
            by.entry(b).or_default().push((i, c));
        }
        for b in by.keys() {
            let bk = &self.banks[*b];
            if bk.offsets.iter().any(|o| o & 0x8000 != 0) {
                bail!("bank at %d: a clip of it stands for another one (not supported)", bk.at);
            }
        }
        for (b, clips) in by {
            let twins = self.twins(b);
            let mut list: Vec<Part> = (0..self.banks[b].count()).map(|i| self.clip(b, i)).collect();
            for (i, c) in clips {
                list[i] = c.into();
                self.marks.extend(twins.iter().map(|t| (*t, i)));
            }
            if laid(&list, self.banks[b].unit).is_none() {
                bail!("bank at %d would be too long", self.banks[b].at);
            }
            let list = Arc::new(list);
            for t in twins {
                self.new.insert(self.banks[t].at, list.clone());
            }
        }
        Ok(())
    }
    /// (BAN, DAT). With clips put in, the DAT is laid out anew, everything back to back as the game's packer left it: its first
    /// 256 bytes (the table's offset in the first word), then the banks in their order, then the name table. The banks with new
    /// clips are laid out from their clips (each padded to the bank's unit) next to where they were. What no bank and no table
    /// row points at (the copies left behind by moving banks, as the tool did up to 0.14) is dropped. Several BAN entries may
    /// share one bank (the same place in the BAN and the DAT): they move together.
    fn build(&self) -> [Vec<u8>; 2] {
        if self.new.is_empty() {
            return [self.ban.to_vec(), self.dat.to_vec()];
        }
        let (mut ban, d) = (self.ban.to_vec(), &self.dat[..]);
        let long = |b: &SpeechBank| b.end * b.unit;
        let mut rows: Vec<Row> = self.table.as_deref().cloned().unwrap_or_default();
        let is_new = |b: &&SpeechBank| self.new.contains_key(&b.at);
        let moved: HashSet<usize> = self.banks.iter().filter(is_new).map(|b| b.base).collect();
        let kept: HashSet<usize> = self.banks.iter().filter(|b| !is_new(b)).map(|b| b.base).collect();
        let goes = |at: usize| moved.contains(&at) && !kept.contains(&at);
        let mut spans: Vec<(usize, usize)> = self.banks.iter().filter(|b| !is_new(b)).map(|b| (b.base, b.base + long(b)))
            .chain(rows.iter().filter(|r| !goes(r.at)).map(|r| (r.at, r.at + r.size[0] as usize))).collect();
        spans.sort_unstable();
        let mut regions: Vec<(usize, usize)> = Vec::new();
        for (s, e) in spans {
            match regions.last_mut().filter(|r| s <= r.1) {
                Some(r) => r.1 = r.1.max(e),
                None => regions.push((s, e)),
            }
        }
        let inside = |a: usize| regions.partition_point(|r| r.0 <= a).checked_sub(1).filter(|k| a < regions[*k].1);
        // a new bank goes right after the region its old place was in (or where that place was, if nothing is left); BAN entries
        // given the same list of clips (twins) get one copy of it
        enum Piece<'a> {
            Old(usize, usize),
            New(&'a Arc<Vec<Part>>, Vec<&'a SpeechBank>),
        }
        let mut pieces: Vec<((usize, i32), Piece)> = regions.iter().map(|r| ((r.0, 0), Piece::Old(r.0, r.1))).collect();
        let mut groups: Vec<(&Arc<Vec<Part>>, Vec<&SpeechBank>)> = Vec::new();
        for (at, list) in &self.new {
            let bk = self.banks.iter().find(|b| b.at == *at).unwrap();
            match groups.iter_mut().find(|g| Arc::ptr_eq(g.0, list)) {
                Some(g) => g.1.push(bk),
                None => groups.push((list, vec![bk])),
            }
        }
        for (list, of) in groups {
            let base = of[0].base;
            pieces.push(((inside(base).map_or(base, |k| regions[k].1), -1), Piece::New(list, of)));
        }
        pieces.sort_by_key(|p| p.0);
        let head = regions.iter().map(|r| r.0).chain(moved.iter().copied()).chain([256, d.len()]).min().unwrap();
        let mut out = d[..head].to_vec();
        out.reserve(d.len());
        let mut start = Vec::new();
        let mut place: HashMap<usize, (usize, usize)> = HashMap::new();
        for (_, piece) in pieces {
            match piece {
                Piece::Old(s, e) => {
                    start.push(out.len());
                    out.extend_from_slice(&d[s.min(d.len())..e.min(d.len())]);
                }
                Piece::New(list, of) => {
                    let (unit, sizes) = laid(list, of[0].unit).expect("looked at when they were put in");
                    let from = out.len();
                    let mut offs = Vec::new();
                    for (c, size) in list.iter().zip(&sizes) {
                        offs.push(((out.len() - from) / unit) as u16);
                        out.extend_from_slice(c);
                        out.resize(out.len() + size - c.len(), 0);
                    }
                    let size = out.len() - from;
                    for b in of {
                        ban[b.at + 7] = (unit / 256 - 1) as u8;
                        for (k, o) in offs.iter().enumerate() {
                            let p = b.at + 12 + k * (2 + b.params);
                            ban[p..p + 2].copy_from_slice(&o.to_be_bytes());
                        }
                        ban[b.at + 8..b.at + 10].copy_from_slice(&((size / unit) as u16).to_le_bytes());
                        place.insert(b.at, (from, size));
                    }
                }
            }
        }
        let now_at = |a: usize| inside(a).map_or(a, |k| a - regions[k].0 + start[k]);
        for (e, b) in self.banks.iter().enumerate() {
            put_u32(&mut ban, e * 16 + 12, place.get(&b.at).map_or_else(|| now_at(b.base), |p| p.0) as u32);
        }
        for r in &mut rows {
            if goes(r.at) {
                let bk = self.banks.iter().filter(is_new).min_by_key(|b| (b.base != r.at, b.at)).unwrap();
                let (at, size) = place[&bk.at];
                r.size = r.size.map(|s| if s as usize == long(bk) { size as u32 } else { s });
                r.at = at;
            } else {
                r.at = now_at(r.at);
            }
        }
        if self.table.is_some() {
            let at = out.len();
            out.extend((rows.len() as u32).to_le_bytes());
            for r in &rows {
                out.extend((r.block.len() as u32).to_le_bytes());
                out.extend(&r.block);
                [r.size[0], r.size[1], r.at as u32].iter().for_each(|x| out.extend(x.to_le_bytes()));
            }
            if head >= 4 {
                put_u32(&mut out, 0, at as u32);
            }
        }
        [ban, out]
    }
}
/// How clips lie in a bank: its unit (the one it has, or the least larger one they fit in) and their sizes; none: they are too long.
fn laid(clips: &[Part], unit: usize) -> Option<(usize, Vec<usize>)> {
    (unit / 256..=256).map(|u| u * 256).find_map(|unit| {
        let sizes: Vec<usize> = clips.iter().map(|c| c.len().next_multiple_of(unit)).collect();
        let all: usize = sizes.iter().sum();
        let last = all - sizes.last().copied().unwrap_or(0);
        (last / unit < 0x8000 && all / unit <= 0xFFFF).then_some((unit, sizes))
    })
}

pub fn languages(data: &Path) -> Vec<String> {
    let d = data.join("SOUND").join("SPEECH");
    let mut files: Vec<String> = fs::read_dir(&d).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    files.sort();
    files.iter().filter(|f| f.to_uppercase().ends_with("BAN.PCK")).map(|f| f[..f.len() - 7].to_string()).filter(|l| d.join(format!("{l}DAT.PCK")).is_file()).collect()
}

// ---- a source: one bank, the music, one language's speech ------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Effects,
    Music,
    Speech,
}
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Source {
    pub kind: Kind,
    /// The bank, the language; the music's is JUKEBOXM.
    pub name: String,
}
/// A sound of a source.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// One patch, or the left and the right.
    Patches(Vec<usize>),
    Tune(usize),
    /// Bank and clip.
    Clip(usize, usize),
}
#[derive(Clone)]
pub enum Sounds {
    Effects(Bank),
    Music(Jukebox),
    Speech(Speech),
}
/// What a list says of a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts {
    pub seconds: f64,
    pub rate: u32,
    pub stereo: bool,
    pub loops: bool,
}
/// The sounds of the game.
pub fn sources(data: &Path) -> Vec<Source> {
    let of = |kind, name: String| Source { kind, name };
    let mut out: Vec<Source> = banks(data).into_iter().map(|b| of(Kind::Effects, b.name)).collect();
    if under(data, MUSIC).is_file() {
        out.push(Source::music());
    }
    out.extend(languages(data).into_iter().map(|l| of(Kind::Speech, l)));
    out
}
impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.name)
    }
}
impl Source {
    pub fn music() -> Source {
        Source { kind: Kind::Music, name: "JUKEBOXM".into() }
    }
    pub fn files(&self, data: &Path) -> Res<Vec<PathBuf>> {
        Ok(match self.kind {
            Kind::Effects => match banks(data).into_iter().find(|b| b.name == self.name) {
                Some(b) => vec![b.msh, b.msb],
                None => bail!("There is no sound bank %s.", &self.name),
            },
            Kind::Music => vec![under(data, MUSIC)],
            Kind::Speech => ["BAN", "DAT"].iter().map(|x| data.join("SOUND").join("SPEECH").join(format!("{}{x}.PCK", self.name))).collect(),
        })
    }
    pub fn read(&self, files: &[Bytes]) -> Res<Sounds> {
        Ok(match self.kind {
            Kind::Effects => Sounds::Effects(Bank::read(&files[0], &files[1])?),
            Kind::Music => Sounds::Music(Jukebox::read(&files[0])?),
            Kind::Speech => Sounds::Speech(Speech::read(&files[0], &files[1])?),
        })
    }
    pub fn open(&self, data: &Path) -> Res<Sounds> {
        self.read(&self.files(data)?.iter().map(|p| stage::read(p)).collect::<Res<Vec<_>>>()?)
    }
    pub fn original(&self, data: &Path) -> Res<Sounds> {
        self.read(&self.files(data)?.iter().map(|p| stage::original(p)).collect::<Res<Vec<_>>>()?)
    }
    /// Its folder in a tree of WAVs.
    pub fn folder(&self) -> String {
        match self.kind {
            Kind::Effects => format!("Effects\\{}", self.name),
            Kind::Music => "Music".into(),
            Kind::Speech => format!("Speech\\{}", self.name),
        }
    }
}
fn safe(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() || "-_ ().".contains(c) { c } else { '_' }).collect()
}
impl Sounds {
    /// The sounds and the names their WAVs have, without .wav.
    pub fn items(&self) -> Vec<(Key, String)> {
        match self {
            Sounds::Effects(b) => b.sounds().into_iter().map(|(n, idx)| (Key::Patches(idx), safe(&n))).collect(),
            Sounds::Music(j) => j.tunes.iter().enumerate().map(|(i, t)| (Key::Tune(i), safe(&format!("{i:02} {}", t.name.split('-').nth(1).unwrap_or(&t.name))))).collect(),
            Sounds::Speech(s) => (0..s.banks.len()).flat_map(|b| (0..s.banks[b].count()).map(move |i| (b, i))).map(|(b, i)| {
                let n = safe(s.name(b)).replace('_', "-");
                (Key::Clip(b, i), if n.is_empty() { format!("bank{b:04}_clip{i:02}") } else { format!("bank{b:04}_{n}_clip{i:02}") })
            }).collect(),
        }
    }
    pub fn pcm(&self, key: &Key) -> Pcm {
        match (self, key) {
            (Sounds::Effects(b), Key::Patches(idx)) => b.pcm(idx),
            (Sounds::Music(j), Key::Tune(i)) => j.tunes[*i].pcm(),
            (Sounds::Speech(s), Key::Clip(b, i)) => s.pcm(*b, *i),
            _ => unreachable!("a key of another kind"),
        }
    }
    pub fn facts(&self, key: &Key) -> Facts {
        match (self, key) {
            (Sounds::Effects(b), Key::Patches(idx)) => {
                let p = &b.patches[idx[0]];
                let n = (p.audio.len() / FRAME).saturating_sub(1) * SAMPLES;
                Facts { seconds: n as f64 / p.rate().max(1) as f64, rate: p.rate(), stereo: idx.len() > 1, loops: p.loops() }
            }
            (Sounds::Music(j), Key::Tune(i)) => Facts { seconds: j.tunes[*i].seconds(), rate: MUSIC_RATE, stereo: true, loops: false },
            (Sounds::Speech(s), Key::Clip(b, i)) => Facts { seconds: s.seconds(*b, *i), rate: SPEECH_RATE, stereo: false, loops: false },
            _ => unreachable!("a key of another kind"),
        }
    }
    /// The sound of the original that this one stands in for; none: it has no such tune.
    pub fn same_in(&self, key: &Key, original: &Sounds) -> Option<Key> {
        match (self, original, key) {
            (Sounds::Music(j), Sounds::Music(o), Key::Tune(i)) => j.same_in(*i, o).map(Key::Tune),
            _ => Some(key.clone()),
        }
    }
    /// Replaced since it was read.
    pub fn is_new(&self, key: &Key) -> bool {
        match (self, key) {
            (Sounds::Effects(b), Key::Patches(idx)) => b.patches[idx[0]].new,
            (Sounds::Music(j), Key::Tune(i)) => j.tunes[*i].new,
            (Sounds::Speech(s), Key::Clip(b, i)) => s.is_new(*b, *i),
            _ => false,
        }
    }
    /// Sounds in, at their places' rates and channels.
    pub fn replace(&mut self, new: Vec<(Key, Pcm)>) -> Res<()> {
        match self {
            Sounds::Effects(b) => {
                let made: Vec<_> = new.into_par_iter().map(|(k, pcm)| match k {
                    Key::Patches(idx) => (b.made(&idx, pcm), idx),
                    _ => unreachable!("a key of another kind"),
                }).collect();
                for (chans, idx) in made {
                    for (audio, i) in chans.into_iter().zip(idx) {
                        (b.patches[i].audio, b.patches[i].new) = (audio.into(), true);
                    }
                }
            }
            Sounds::Music(j) => {
                let made: Vec<_> = new.into_par_iter().map(|(k, pcm)| match k {
                    Key::Tune(i) => (i, j.made(pcm)),
                    _ => unreachable!("a key of another kind"),
                }).collect();
                made.into_iter().for_each(|(i, data)| j.put(i, data));
            }
            Sounds::Speech(s) => {
                let made: Vec<_> = new.into_par_iter().map(|(k, pcm)| match k {
                    Key::Clip(b, i) => ((b, i), s.made(b, i, pcm)),
                    _ => unreachable!("a key of another kind"),
                }).collect();
                s.put(made)?;
            }
        }
        Ok(())
    }
    /// The files' new bytes, in the order of Source::files.
    pub fn build(&self) -> Vec<Vec<u8>> {
        match self {
            Sounds::Effects(b) => b.build().into(),
            Sounds::Music(j) => vec![j.build()],
            Sounds::Speech(s) => s.build().into(),
        }
    }
    /// The sum of what the game has for a sound (its ADPCM and what sets how it plays): equal sums, equal sounds.
    fn sum(&self, key: &Key) -> String {
        let mut h = Sha1::new();
        match (self, key) {
            (Sounds::Effects(b), Key::Patches(idx)) => idx.iter().for_each(|i| {
                h.update(&*b.patches[*i].audio);
                h.update((b.patches[*i].rate() as u16).to_le_bytes());
            }),
            (Sounds::Music(j), Key::Tune(i)) => h.update(&*j.tunes[*i].data),
            (Sounds::Speech(s), Key::Clip(b, i)) => h.update(s.placed(*b, *i)),
            _ => {}
        }
        hex(h)
    }
}
fn hex(h: Sha1) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---- many sounds at once -----------------------------------------------------------------------------------------------------------
//
// A folder of WAVs goes into one source by the names the export gives them; a tree of such folders (Effects\<BANK>\, Music\,
// Speech\<LANGUAGE>\) goes into the whole game. A WAV that is the sound as it is (an exported file left alone) is passed over:
// the ADPCM loses a little each time it is made again.

/// Beside the WAVs an export writes: {name: [sha1 of the WAV file, sha1 of the sound's data]}.
const SUMS: &str = "hp2sums.json";
type Sums = BTreeMap<String, [String; 2]>;
fn sums_of(folder: &Path) -> Sums {
    fs::read(folder.join(SUMS)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// A source's sounds (or these) as WAVs, named as import_folder reads them, and their sums: an import then knows a WAV left as
/// it was without decoding the game's sound to compare.
pub fn export(s: &Sounds, folder: &Path, only: Option<&HashSet<Key>>) -> Res<usize> {
    fs::create_dir_all(folder)?;
    let list: Vec<(Key, String)> = s.items().into_iter().filter(|(k, _)| only.is_none_or(|o| o.contains(k))).collect();
    let made: Vec<(String, [String; 2])> = list.par_iter().map(|(k, stem)| {
        let wav = s.pcm(k).wav();
        fs::write(folder.join(format!("{stem}.wav")), &wav)?;
        Ok((stem.clone(), [hex(Sha1::new_with_prefix(&wav)), s.sum(k)]))
    }).collect::<Res<_>>()?;
    let n = made.len();
    let mut sums = sums_of(folder);
    sums.extend(made);
    let mut out = Vec::new();
    let form = serde_json::ser::PrettyFormatter::with_indent(b"");
    serde::Serialize::serialize(&sums, &mut serde_json::Serializer::with_formatter(&mut out, form)).map_err(|e| crate::fault!("%s", e.to_string()))?;
    fs::write(folder.join(SUMS), out)?;
    Ok(n)
}

/// The sound a WAV's name stands for: the export's name, or for music its number, for speech its bank and clip.
fn key_of(s: &Sounds, stem: &str, by: &HashMap<String, Key>) -> Option<Key> {
    if let Some(k) = by.get(stem) {
        return Some(k.clone());
    }
    let key = match s {
        Sounds::Effects(_) => return None,
        Sounds::Music(_) => Key::Tune(stem.get(..2).filter(|d| d.bytes().all(|c| c.is_ascii_digit()))?.parse().ok()?),
        Sounds::Speech(_) => {
            // bank0003_clip00 (before the banks had names) or bank0003_19AddPrime_clip00: the numbers are what count
            let low = stem.to_lowercase();
            let mut parts = low.strip_prefix("bank")?.split('_');
            let number = |x: &str| x.bytes().all(|c| c.is_ascii_digit()).then(|| x.parse::<usize>().ok()).flatten();
            let (b, last) = (number(parts.next()?)?, parts.next_back()?);
            if parts.count() > 1 {
                return None;
            }
            Key::Clip(b, number(last.strip_prefix("clip")?)?)
        }
    };
    by.values().any(|k| *k == key).then_some(key)
}

#[derive(Debug, Default)]
pub struct Taken {
    pub changed: Vec<String>,
    pub same: Vec<String>,
    pub unknown: Vec<String>,
    pub bad: Vec<(String, Line)>,
}
/// The WAVs of a folder into a source, by name.
pub fn import(s: &mut Sounds, folder: &Path) -> Res<Taken> {
    let items = s.items();
    let by: HashMap<String, Key> = items.iter().map(|(k, stem)| (stem.clone(), k.clone())).collect();
    let name: HashMap<&Key, &String> = items.iter().map(|(k, stem)| (k, stem)).collect();
    let sums = sums_of(folder);
    let mut files: Vec<String> = fs::read_dir(folder)?.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f.to_lowercase().ends_with(".wav")).collect();
    files.sort();
    enum Is {
        New(Key, Pcm),
        Same(Key),
        Unknown,
        Bad(Line),
    }
    let one = |f: &String| -> Res<Is> {
        let stem = &f[..f.len() - 4];
        let Some(key) = key_of(s, stem, &by) else { return Ok(Is::Unknown) };
        let path = folder.join(f);
        // the WAV as the export wrote it, of the sound as it still is: the same, with nothing decoded
        if let Some([wav, sound]) = sums.get(stem) {
            if *sound == s.sum(&key) && *wav == hex(Sha1::new_with_prefix(fs::read(&path)?)) {
                return Ok(Is::Same(key));
            }
        }
        // a WAV the reader does not take is said, and the others go on
        Ok(match audio::read(&path) {
            Err(e) => Is::Bad(e.line),
            Ok(p) if p == s.pcm(&key) => Is::Same(key),
            Ok(p) => Is::New(key, p),
        })
    };
    let got: Vec<Is> = files.par_iter().map(one).collect::<Res<_>>()?;
    let (mut out, mut new) = (Taken::default(), Vec::new());
    for (f, is) in files.into_iter().zip(got) {
        match is {
            Is::Unknown => out.unknown.push(f),
            Is::Bad(why) => out.bad.push((f, why)),
            Is::Same(k) => out.same.push(name[&k].clone()),
            Is::New(k, p) => {
                out.changed.push(name[&k].clone());
                new.push((k, p));
            }
        }
    }
    s.replace(new)?;
    Ok(out)
}

/// Every sound of the game into a tree: Effects\<BANK>\, Music\, Speech\<LANGUAGE>\.
pub fn export_all(data: &Path, out: &Path, log: &mut dyn FnMut(Line)) -> Res<usize> {
    let mut total = 0;
    for src in sources(data) {
        let n = export(&src.open(data)?, &out.join(src.folder()), None)?;
        log(line!("%s: %d WAVs", src.folder(), n));
        total += n;
    }
    log(line!("%d WAVs -> %s", total, out.display().to_string()));
    Ok(total)
}
/// root/rel, in any case of its letters.
fn find_dir(root: &Path, rel: &str) -> Option<PathBuf> {
    rel.split('\\').try_fold(root.to_path_buf(), |here, part| {
        fs::read_dir(&here).ok()?.flatten().find(|d| d.path().is_dir() && d.file_name().to_string_lossy().to_uppercase() == part.to_uppercase()).map(|d| d.path())
    })
}
fn has_wavs(d: &Path) -> bool {
    fs::read_dir(d).into_iter().flatten().flatten().any(|f| f.file_name().to_string_lossy().to_lowercase().ends_with(".wav"))
}
/// The languages a folder holds WAVs of: its own (for `lang`), or Speech\<LANGUAGE> or <LANGUAGE> folders under it (an Export
/// all tree, or a folder per language).
pub fn speech_folders(data: &Path, folder: &Path, lang: Option<&str>) -> Vec<(String, PathBuf)> {
    if let Some(l) = lang.filter(|_| has_wavs(folder)) {
        return vec![(l.into(), folder.into())];
    }
    languages(data).into_iter().filter_map(|l| {
        let d = [format!("Speech\\{l}"), l.clone()].iter().find_map(|r| find_dir(folder, r).filter(|d| has_wavs(d)))?;
        Some((l, d))
    }).collect()
}
type Write<'a> = &'a mut dyn FnMut(stage::Files) -> Res<()>;
/// Speech put in anew, in one go: for each language the folder has WAVs for, the disc's speech with the folder's WAVs in, every
/// clip at its own length, written whole. What earlier imports left in the files (pauses after shorter clips, banks moved to the
/// end by 0.14 and before) is gone; a clip not in the folder is the disc's. Answers the number of clips put in.
pub fn speech_anew(data: &Path, folder: &Path, lang: Option<&str>, write: Write, log: &mut dyn FnMut(Line)) -> Res<usize> {
    let (mut total, pairs) = (0, speech_folders(data, folder, lang));
    if pairs.is_empty() {
        log(line!("no speech WAVs in %s (bankNNNN_..._clipNN.wav, or Speech\\<LANGUAGE> folders)", folder.display().to_string()));
    }
    for (name, d) in pairs {
        let src = Source { kind: Kind::Speech, name: name.clone() };
        let files = src.files(data)?;
        let copy = files.iter().any(|p| orig(p).is_file());
        let mut s = src.original(data)?;
        let r = import(&mut s, &d)?;
        r.unknown.iter().for_each(|f| log(line!("%s: %s is no clip of it", &name, f).bad()));
        r.bad.iter().for_each(|(f, why)| log(line!("%s: %s: %s", &name, f, why).bad()));
        let mut new: stage::Files = files.into_iter().zip(s.build()).collect();
        let mut wrote = Vec::new();
        for (p, b) in &new {
            if *stage::read(p)? != *b {
                wrote.push(base_name(p));
            }
        }
        if !wrote.is_empty() {
            write(std::mem::take(&mut new))?;
        }
        log(line!("%s: %d clips put in, %d as on the disc; from the disc's %s; %s", &name, r.changed.len(), r.same.len(),
            if copy { line!("copy (.orig)") } else { line!("files") },
            if wrote.is_empty() { line!("the files were that already") } else { line!("written %s", wrote.join(", ")) }));
        total += r.changed.len();
    }
    Ok(total)
}
/// A tree as export_all makes it (any part of it: one bank's folder is enough) into the game; write() puts a source's files in
/// together. Answers the number of sounds changed.
pub fn import_tree(data: &Path, root: &Path, write: Write, log: &mut dyn FnMut(Line)) -> Res<usize> {
    let (mut total, banks) = (0, banks(data));
    for src in sources(data) {
        let was = banks.iter().find(|b| src.kind == Kind::Effects && b.name == src.name).and_then(|b| b.was.clone());
        // (an export from before the bank had its name)
        let Some(folder) = find_dir(root, &src.folder()).or_else(|| find_dir(root, &format!("Effects\\{}", was?))) else { continue };
        let (rel, files, mut s) = (src.folder(), src.files(data)?, src.open(data)?);
        let r = import(&mut s, &folder)?;
        r.unknown.iter().for_each(|f| log(line!("%s: %s is no sound of it", &rel, f).bad()));
        r.bad.iter().for_each(|(f, why)| log(line!("%s: %s: %s", &rel, f, why).bad()));
        if r.changed.is_empty() {
            if !r.same.is_empty() {
                log(line!("%s: nothing changed (%d as they were)", rel, r.same.len()));
            }
            continue;
        }
        let new = s.build();
        let grew = if src.kind == Kind::Effects { new[1].len() as i64 - stage::size(&files[1])? as i64 } else { 0 };
        let grew = match grew.abs() / 1024 {
            0 => Line::plain(""),
            kb => line!("; the bank %s by %d KB (the sound chip has 2 MB for every bank loaded at once, and a race leaves about 270 KB of it free)",
                if grew > 0 { line!("grows") } else { line!("shrinks") }, kb),
        };
        log(line!("%s: %d changed, %d as they were%s", rel, r.changed.len(), r.same.len(), grew));
        write(files.into_iter().zip(new).collect())?;
        total += r.changed.len();
    }
    log(line!("%d sounds changed", total));
    Ok(total)
}
