//! Underground's engine sound made into an HP2 engine bank.
//!
//! Underground (Speed.exe, PC 1.4) plays a car's engine from two .abk files, Sound\CAR_<c>\ENG_UG_<u>\C<c>U<u>_M0_ENG_MB.abk
//! and ..._EXH_MB.abk: c is the car's sound class (CLASS below: the table at 0x6f8100 through the switch at 0x520320, by the
//! car's record number), u the engine upgrade (0 stock). Each file holds four looping 16-bit PCM samples at 22050 Hz (the PT
//! header's default, 0x655c19; class 1's at 32000 Hz, in the header), samples 0/1 the coast loops low/high, 2/3 the load loops
//! low/high, and a patch: x86 code from 0xa8 that each tick calls Speed.exe's node evaluators (table 0x6e9ae8) on a stream of
//! node descriptors and stores their results into later nodes. Run here (Patch): its inputs are the stream's 0x38 and 0x3c
//! (engine rpm * 0.1024 clamped 0..1024, written at 0x52bfc2 from the physics' rpm), 0x40/0x44 (throttle 0..1024), 0x48/0x4c
//! (master volumes 0..0x7fff); its outputs the four voices' pitch (1/4096 of the sample's rate) and volume (0..0x7fff).
//!
//! HP2 (PlayerEngineSound) plays twelve looping samples of the car's bank (CarType +816 the bank, +854 the samples' prefix):
//! load/coast x engine/exhaust x three rpm bands (NAMES). Their volumes come from SOUND\ENGINE.LTB (load) and ENGINE.CTB
//! (coast), one 0..127 curve per band over idx = min(440, 440 * rpm / MaxRPM); the camera chooses engine or exhaust. Pitch in
//! cents over the patch's rate = bias + detune[voice] + ((n - 64) * scale >> 6), n = idx * 127 / 440 (CarType +868 scale, +870
//! bias, +872 12 detunes, +896 12 gains).
//!
//! The bank made: each HP2 voice plays the Underground loop of its kind (ENG for engine, EXH for exhaust; low for lo/id, high
//! for hi, md the one Underground plays louder over md's window). The loops are in the bank once each (at most eight; the
//! voices that play the same loop point at the same data, as a patch is only an offset), at their own rate, rounded to whole
//! ADPCM frames round the loop; resampled lower only if they pass the sound memory's room. Scale and the detunes fitted
//! (weighted least squares, by HP2's own volume curves, over idle..MaxRPM) to Underground's pitch at the same rpm: what the
//! PS2 plays, HP2's line in cents against Underground's line in ratio (off by about a semitone). The port plays Underground's
//! own pitch: SOUND\<bank>.PIT, cents per voice every 10 rpm, taken by PlayerEngineSound::UpdateEngine
//! (recomp/runtime/enginepitch.cpp). The gains so each voice is as loud as the replaced car's voice in the same place; the
//! horn the replaced car's.

use std::collections::BTreeMap;
use std::path::Path;


use crate::chunk::{bhash, i16_at, i32_at, latin1, name_at, put_f32, put_u16, put_u32, to_latin1, u16_at, u32_at};
use crate::codec::{FRAME, SAMPLES};
use crate::num::{average, mean, sum};
use crate::sound::{self, Bank, encode_mono, loop_start, set_flags};
use crate::history::under;
use crate::stage;
use crate::{Line, Res, bail, fault, line};

/// The car's sound class by its record (GLOBALB 0x34600 order: the car's number the game switches on).
const CLASS: [(&str, u32); 20] = [
    ("GOLF", 2), ("FOCUS", 0), ("MIATA", 0), ("NEON", 0), ("CIVIC", 0), ("PEUGOT", 0), ("CELICA", 2), ("ECLIPSE", 2), ("RX7", 1),
    ("SUPRA", 3), ("S2000", 2), ("RSX", 2), ("IMPREZA", 3), ("LANCER", 2), ("INTEGRA", 2), ("TIBURON", 3), ("350Z", 1),
    ("SENTRA", 0), ("240SX", 2), ("SKYLINE", 1),
];
/// HP2's voices: load or coast, engine or exhaust, the band.
const NAMES: [&str; 12] = ["lelo", "lemd", "lehi", "lxlo", "lxmd", "lxhi", "ceid", "cemd", "cehi", "cxid", "cxmd", "cxhi"];
// the record's engine sound fields
const BANK: usize = 816;
const PREFIX: usize = 854;
const SCALE: usize = 868;
const DETUNE: usize = 872;
const GAINS: usize = 896;
/// Where they are in the record.
pub const FIELDS: std::ops::Range<usize> = BANK..GAINS + 48;
// The sound memory in a race (LoadSoundRegionsInGame 0x1ae798, bSnd_Debug_PrintMemoryMap 0x2664b0): two stream buffers of
// 128 KB at its top (0x1c0000..0x1fffff); from 0x5010 up the resident COMMON bank, INGAME, the track's bank (CurrentTrackInfo
// +132), then the players' engine banks, two in a split screen (one bank when both drive the same car). The port's sound
// memory is the same 2 MB.
pub(crate) const SPU_TOP: u64 = 0x1c0000;
pub(crate) const SPU_START: u64 = 0x5010;
pub(crate) const SPU_MARGIN: u64 = 32 << 10;
/// The port's pitch table: cents per voice every PIT_STEP rpm from 0 to 10000, Underground's own step.
const PIT_STEP: usize = 10;
const PIT_POINTS: usize = 1001;
/// The banks made here, and those of older conversions.
pub const MADE: [&str; 2] = ["NEWE", "U1E"];
pub(crate) fn is_made(name: &str) -> bool {
    MADE.iter().any(|m| name.starts_with(m))
}

/// Bytes an engine bank may take: half of what a race leaves on the largest track, less a margin.
pub(crate) fn engine_room(data: &Path) -> i64 {
    let engines: Vec<String> = sound::engine_banks(data).into_iter().map(|e| e.0).collect();
    let banks = sound::banks(data);
    let size = |b: &sound::BankFiles| std::fs::metadata(&b.msb).map_or(0, |m| m.len());
    let named = |n: &str| banks.iter().find(|b| b.name == n).map_or(0, size);
    let track = |b: &&sound::BankFiles| {
        !engines.contains(&b.name) && !["COMMON", "INGAME", "FRONTEND"].contains(&&b.name[..]) && !is_made(&b.name)
    };
    let used = SPU_START + named("COMMON") + named("INGAME") + banks.iter().filter(track).map(size).max().unwrap_or(0);
    (SPU_TOP as i64 - used as i64).div_euclid(2) - SPU_MARGIN as i64
}

// ---- the .abk ----------------------------------------------------------------------------------------------------------------

/// An EA PT header: its keys and values.
fn header(b: &[u8]) -> Option<BTreeMap<u8, usize>> {
    let (mut b, mut out) = (b.strip_prefix(b"PT\0\0")?.iter(), BTreeMap::new());
    loop {
        match *b.next()? {
            0xff => return Some(out),
            0xfc..=0xfe => {}
            key => {
                let n = *b.next()?;
                let v = (0..n).try_fold(0usize, |v, _| Some(v << 8 | *b.next()? as usize))?;
                out.entry(key).or_insert(v);
            }
        }
    }
}
struct Loop {
    pcm: Vec<i16>,
    rate: usize,
}
/// The bank's samples in order: its BNKl table's entries that are PT headers.
fn loops(b: &[u8]) -> Res<Vec<Loop>> {
    let o = b.windows(4).position(|w| w == b"BNKl").ok_or_else(|| fault!("damaged file"))?;
    let mut out = Vec::new();
    for at in (0..16).map(|i| o + 12 + 4 * i).take_while(|at| at + 4 <= b.len()) {
        let x = u32_at(b, at) as usize;
        match b.get(at + x..).filter(|_| x > 0).and_then(header) {
            Some(h) => {
                let key = |k: u8, or: usize| h.get(&k).copied().unwrap_or(or);
                if key(0xa0, 8) != 8 || key(0x83, 0) != 0 {
                    bail!("a sample not 16-bit PCM");
                }
                let from = o + key(0x88, 0);
                let raw = b.get(from..from + 2 * key(0x85, 0)).ok_or_else(|| fault!("damaged file"))?;
                let pcm = raw.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                out.push(Loop { pcm, rate: key(0x84, 22050) });
            }
            None if !out.is_empty() => break,
            None => {}
        }
    }
    Ok(out)
}

#[derive(Clone, Copy)]
enum Op {
    /// A node evaluator on a descriptor.
    Call(i32, usize),
    Store(usize),
    Load(usize),
    Add(usize),
}
/// The patch's x86 as its steps, their places from the node stream's start. Only the forms the patches use.
fn program(b: &[u8]) -> Res<Vec<Op>> {
    let (mut ops, mut esi, mut p) = (Vec::new(), 0i64, 0xa8);
    loop {
        let Some(c) = b.get(p..p + 6) else { bail!("damaged file") };
        let small = c[2] as i8 as i64;
        match (c[0], c[1]) {
            (0x56 | 0x5e, _) => p += 1,
            (0xc3, _) => return Ok(ops),
            (0x8b, 0x74) if c[2] == 0x24 => p += 4,
            (0x83, 0xc6 | 0xc4) => {
                esi += if c[1] == 0xc6 { small } else { 0 };
                p += 3;
            }
            (0xe8, _) => {
                ops.push(Op::Call(i32_at(b, p + 1), esi as usize));
                p += 5;
            }
            (0x89 | 0x8b | 0x03, m) if m & 0x3f == 6 && m >> 6 < 3 => {
                let (d, n) = match m >> 6 {
                    0 => (0, 2),
                    1 => (small, 3),
                    _ => (i32_at(b, p + 2) as i64, 6),
                };
                let at = (esi + d) as usize;
                ops.push(match c[0] {
                    0x89 => Op::Store(at),
                    0x8b => Op::Load(at),
                    _ => Op::Add(at),
                });
                p += n;
            }
            _ => bail!("patch code: %02x at %x", c[0], p),
        }
    }
}

const PTR: u32 = 0x4000_0000;
/// A tick in ms.
const DT: f64 = 1000.0 / 60.0;
#[derive(Clone, Copy, Default)]
struct Voice {
    pitch: i64,
    volume: i64,
}
/// A bank's patch: its steps and its memory (the file, its data pointers made PTR + the place in the file).
struct Patch {
    ops: Vec<Op>,
    mem: Vec<u8>,
    base: usize,
}
impl Patch {
    fn new(b: &[u8]) -> Res<Patch> {
        let damaged = || fault!("damaged file");
        let ops = program(b)?;
        let mut mem = b.to_vec();
        let at = |o: usize| b.get(o..o + 4).map(|c| u32_at(c, 0)).ok_or_else(damaged);
        let table = at(0x34)? as usize;
        for k in 0..at(table)? as usize {
            let o = at(table + 4 + 4 * k)? as usize;
            put_u32(&mut mem, o, at(o)?.wrapping_add(PTR));
        }
        let first = ops.iter().find_map(|o| if let Op::Call(0xf, d) = o { Some(*d) } else { None }).ok_or_else(damaged)?;
        let base = (at(table + 4)? as usize).checked_sub(first).ok_or_else(damaged)?;
        Ok(Patch { ops, mem, base })
    }
    /// The voices after so many ticks at rpm and throttle (0..1), begun anew.
    fn run(&self, input: i64, throttle: f64, ticks: usize) -> Res<BTreeMap<i64, Voice>> {
        let mut r = Running { mem: self.mem.clone(), base: self.base, voices: BTreeMap::new() };
        for _ in 0..ticks {
            for (o, x) in [(0x38, input), (0x40, (throttle * 1024.0).round_ties_even() as i64), (0x48, 0x7fff)] {
                r.set(o, x);
                r.set(o + 4, x);
            }
            let mut eax = 0;
            for op in &self.ops {
                match *op {
                    Op::Call(kind, d) => eax = r.node(kind, d)?,
                    Op::Store(o) => r.set(o, eax),
                    Op::Load(o) => eax = r.i(o),
                    Op::Add(o) => eax = (eax + r.i(o)) as i32 as i64,
                }
            }
        }
        Ok(r.voices)
    }
    /// Every sample's pitch (of its rate) at each rpm.
    fn pitches(&self, rpms: &[f64]) -> Res<BTreeMap<i64, Vec<f64>>> {
        let (mut out, mut done) = (BTreeMap::<i64, Vec<f64>>::new(), BTreeMap::new());
        for (k, r) in rpms.iter().enumerate() {
            let x = input(*r);
            if let std::collections::btree_map::Entry::Vacant(e) = done.entry(x) {
                e.insert(self.run(x, 1.0, 4)?);
            }
            for (s, v) in &done[&x] {
                out.entry(*s).or_insert_with(|| vec![0.0; rpms.len()])[k] = v.pitch as f64 / 4096.0;
            }
        }
        Ok(out)
    }
}
fn input(rpm: f64) -> i64 {
    ((rpm * 0.1024).round_ties_even() as i64).clamp(0, 1024)
}
struct Running {
    mem: Vec<u8>,
    base: usize,
    voices: BTreeMap<i64, Voice>,
}
impl Running {
    fn i(&self, o: usize) -> i64 {
        i32_at(&self.mem, self.base + o) as i64
    }
    fn f(&self, o: usize) -> f64 {
        crate::chunk::f32_at(&self.mem, self.base + o) as f64
    }
    fn byte(&self, o: usize) -> usize {
        self.mem[self.base + o] as usize
    }
    fn set(&mut self, o: usize, v: i64) {
        put_u32(&mut self.mem, self.base + o, v as u32);
    }
    fn set_f(&mut self, o: usize, v: f64) {
        put_f32(&mut self.mem, self.base + o, v as f32);
    }
    /// A curve read at x: between its points, or one a step.
    fn curve(&self, ptr: u32, x: i64) -> i64 {
        let t = (ptr - PTR) as usize;
        let (kind, count) = (self.mem[t], u16_at(&self.mem, t + 2) as i64);
        let (lo, hi, scale) = (i32_at(&self.mem, t + 4) as i64, i32_at(&self.mem, t + 8) as i64, crate::chunk::f32_at(&self.mem, t + 12) as f64);
        let at = |k: i64| {
            let k = k as usize;
            match kind {
                2 => i16_at(&self.mem, t + 16 + 2 * k) as i64,
                1 => self.mem[t + 16 + k] as i8 as i64,
                _ => i32_at(&self.mem, t + 16 + 4 * k) as i64,
            }
        };
        let x = x.max(lo).min(hi) - lo;
        if scale == 1.0 {
            return at(x);
        }
        let x = x as f64 * scale;
        let k = (x - 0.5).round_ties_even() as i64;
        let (a, b) = (at(k), at((k + 1).min(count - 1)));
        ((b - a) as f64 * (x - k as f64) + a as f64).round_ties_even() as i64
    }
    fn node(&mut self, kind: i32, d: usize) -> Res<i64> {
        let i = |o: usize| self.i(d + o);
        Ok(match kind {
            0x0 => {
                let v = i(0x10);
                self.set(d + 0x10, 0);
                v
            }
            0x1 => i(0x14),
            0x4 => 0,
            0xa => {
                let x = i(0x14);
                let outside = x < i(0) || i(4) < x;
                let (back, was) = ((i(8)..=i(12)).contains(&x), self.byte(d + 0x10));
                let at = self.base + d + 0x10;
                let fires = !outside && was == 0;
                if fires || outside && back {
                    self.mem[at] = fires as u8;
                }
                self.mem[at + 1] = fires as u8;
                fires as i64
            }
            0xd => (0..self.byte(d)).any(|k| i(4 + 4 * k) != 0) as i64,
            0xf => {
                let x = i(12);
                if x != i(4) {
                    let v = self.curve(i(0) as u32, x);
                    self.set(d + 4, x);
                    self.set(d + 8, v);
                }
                self.i(d + 8)
            }
            0x11 => {
                let k = i(4);
                if k > 0 && k <= self.byte(d) as i64 { i(4 + 4 * k as usize) } else { 0 }
            }
            0x19 => if i(4) == 0 { 0 } else { (i(0) as f64 / i(4) as f64) as i64 },
            0x1e => (0..self.byte(d)).map(|k| i(8 + 4 * k)).sum::<i64>().min(i(4)),
            0x1f => i(0).max(i(4) - i(8)),
            0x23 => (i(8) as f64 * i(4) as f64 * self.f(d)).round_ties_even() as i64,
            0x24 => i(0) + i(4),
            0x21 => i(0).min(i(4)),
            0x22 => i(0).max(i(4)),
            0x1d => {
                let (cur, to, time) = (self.f(d), i(0x18), i(0x10));
                let target = to as f64;
                if target == cur {
                    return Ok(to);
                }
                if to != i(8) || time != i(12) {
                    self.set(d + 8, to);
                    self.set(d + 12, time);
                    if time < 1 {
                        self.set_f(d, target);
                        return Ok(to);
                    }
                    self.set_f(d + 4, (target - cur) / time as f64 * DT * 0.000244140625);
                }
                let step = self.f(d + 4);
                let v = self.i(d + 0x14) as f64 * step + cur;
                let v = if step < 0.0 && v < target || step >= 0.0 && v > target { target } else { v };
                self.set_f(d, v);
                v.round_ties_even() as i64
            }
            0x1c => {
                let period = i(8);
                if period <= 0 {
                    return Ok(0);
                }
                let (amp, mode, phase) = (i(12) as f64, self.byte(d), self.f(d + 4));
                let phase = if phase >= 1.0 { phase.fract() } else { phase };
                let out = match mode {
                    0 => (2.0 * std::f64::consts::PI * phase).sin() * amp,
                    1 => if phase >= 0.5 { amp } else { 0.0 },
                    2 => amp * phase,
                    _ => 2.0 * amp * if phase >= 0.5 { 1.0 - phase } else { phase },
                };
                self.set_f(d + 4, phase + DT / period as f64);
                out.round_ties_even() as i64
            }
            0x1b => {
                // its parameters: the first of a kind counts
                let of = |kind: usize| (0..self.byte(d + 0xe)).find(|k| self.byte(d + 0x1c + 12 * k) == kind).map_or(0, |k| i(0x1c + 12 * k + 8));
                let (voice, v, s) = (i(0x14), Voice { pitch: of(0), volume: of(2) }, i(0x18));
                self.voices.insert(voice, v);
                s.clamp(0, 2)
            }
            _ => bail!("patch node type %x", kind),
        } as i32 as i64)
    }
}

// ---- HP2's side ----------------------------------------------------------------------------------------------------------------

/// Points of a volume curve.
const STEPS: usize = 441;
/// The twelve voices' volume curves (0..127), from SOUND\ENGINE.LTB and ENGINE.CTB; nothing for one not there.
fn crossfades(data: &Path) -> Res<[Vec<f64>; 12]> {
    let mut out: [Vec<f64>; 12] = Default::default();
    for f in ["ENGINE.LTB", "ENGINE.CTB"] {
        let b = stage::read(&data.join("SOUND").join(f))?;
        if !b.starts_with(b"CRDl") || b.len() < 0x148 {
            bail!("%s: not an engine table", f);
        }
        for slot in 0..8 {
            let (num, at) = (b[0x20 + slot] as i8, 0x128 + 4 * slot);
            let to = usize::try_from(num).ok().and_then(|n| out.get_mut(n));
            if let (Some(to), rel @ 1..) = (to, u32_at(&b, at) as usize) {
                *to = b.get(at + rel..at + rel + STEPS).ok_or_else(|| fault!("%s: not an engine table", f))?.iter().map(|x| *x as f64).collect();
            }
        }
    }
    Ok(out)
}
/// A loop resampled round to n samples (it still loops without a seam).
fn cyclic(pcm: &[i16], n: usize) -> Vec<i16> {
    let m = pcm.len();
    if n == m {
        return pcm.into();
    }
    let at = |i: usize| pcm[i % m] as f64;
    (0..n).map(|i| {
        let x = i as f64 * (m as f64 / n as f64);
        let k = x.floor() as usize;
        let y = (at(k + 1) - at(k)) * (x - k as f64) + at(k);
        y.round_ties_even().clamp(-32768.0, 32767.0) as i16
    }).collect()
}
fn rms(pcm: &[i16]) -> f64 {
    if pcm.is_empty() { 0.0 } else { mean(&pcm.iter().map(|x| (*x as f64).powi(2)).collect::<Vec<_>>()).sqrt() }
}

/// What a car of Underground sounds like in HP2.
pub struct Engine {
    /// The bank's name.
    pub name: String,
    pub msh: Vec<u8>,
    pub msb: Vec<u8>,
    /// What goes where in the car's record.
    pub fields: Vec<(usize, Vec<u8>)>,
    /// The port's pitch table.
    pub pit: Vec<u8>,
}
fn field(s: &str, len: usize) -> Vec<u8> {
    let mut b = to_latin1(s);
    b.resize(len, 0);
    b
}

/// The donor's engine for the target's record (its MaxRPM, IdleRPM, bank and gains as they are in it); None where there is
/// none to take.
pub fn build(data: &Path, target: &[u8], root: &Path, car: &str, log: &mut dyn FnMut(Line)) -> Res<Option<Engine>> {
    let class = CLASS.iter().find(|c| c.0.eq_ignore_ascii_case(car)).map(|c| c.1);
    let paths = class.map(|c| ["ENG", "EXH"].map(|k| under(root, &format!("Sound/CAR_{c}/ENG_UG_0/C{c}U0_M0_{k}_MB.abk"))));
    let (Some(class), Some(paths)) = (class, paths.filter(|p| p.iter().all(|p| p.is_file()))) else {
        log(line!("engine sound: %s has no Underground engine bank, %s's stays", car, name_at(target, 0, 32)));
        return Ok(None);
    };
    // engine, exhaust
    let (mut patches, mut samples) = (Vec::new(), Vec::new());
    for p in &paths {
        let b = std::fs::read(p)?;
        samples.push(loops(&b)?);
        patches.push(Patch::new(&b)?);
    }
    if samples.iter().any(|s| s.len() < 4) {
        log(line!("engine sound: %s's bank has fewer than four loops, not taken", car));
        return Ok(None);
    }
    let of = |at: usize| crate::chunk::f32_at(target, at) as f64;
    let (idle, max_rpm) = (of(688), of(696));
    let fades = crossfades(data)?;
    let rpm: Vec<f64> = (0..STEPS).map(|i| i as f64 / 440.0 * max_rpm).collect();
    let n: Vec<i64> = (0..STEPS).map(|i| ((i * 127) as f64 * 0.0022727272007614374) as i64).collect();
    let weights: Vec<Vec<f64>> = fades.iter().map(|f| f.iter().zip(&rpm).map(|(w, r)| if *r >= idle * 0.9 { *w } else { 0.0 }).collect()).collect();

    // which Underground loop each HP2 voice plays: engine or exhaust, and the sample
    let mut choice = Vec::new();
    for (name, w) in NAMES.iter().zip(&weights) {
        let (load, exhaust) = (name.starts_with('l'), name.as_bytes()[1] == b'x');
        let (low, high) = if load { (2, 3) } else { (0, 1) };
        let sample = match &name[2..] {
            "lo" | "id" => low,
            "hi" => high,
            _ => {
                let centre = if sum(w) > 0.0 { average(rpm.iter().copied(), w) } else { max_rpm / 2.0 };
                let settled = patches[exhaust as usize].run(input(centre), load as u8 as f64, 200)?;
                let volume = |s: i64| settled.get(&s).map_or(0, |v| v.volume);
                if volume(low) >= volume(high) { low } else { high }
            }
        };
        choice.push((exhaust as usize, sample));
    }

    // pitch: scale and the twelve detunes by weighted least squares over the reachable rpm
    let curves: Vec<_> = patches.iter().map(|p| p.pitches(&rpm)).collect::<Res<_>>()?;
    let mut lines = Vec::new();
    for (v, (kind, s)) in choice.iter().enumerate() {
        let ratio = curves[*kind].get(s).ok_or_else(|| fault!("%s: no voice plays sample %d", car, *s))?;
        let mine = (0..weights[v].len()).filter(|k| weights[v][*k] > 0.0);
        // where on the line, the cents there, their weight, and whether there is a pitch
        lines.push(mine.map(|k| (n[k], 1200.0 * ratio[k].max(1e-6).log2(), weights[v][k], ratio[k] > 0.0)).collect::<Vec<_>>());
    }
    // (each voice's own detune is its mean's, so only the slope is left to find)
    let slope = |n: i64| (n - 64) as f64 / 64.0;
    let means: Vec<(f64, f64)> = lines.iter().map(|l| {
        let l: Vec<_> = l.iter().filter(|p| p.3).collect();
        let w: f64 = l.iter().map(|p| p.2).sum();
        if w == 0.0 { (0.0, 0.0) } else { (l.iter().map(|p| p.2 * slope(p.0)).sum::<f64>() / w, l.iter().map(|p| p.2 * p.1).sum::<f64>() / w) }
    }).collect();
    let (mut both, mut own) = (0.0, 0.0);
    for (l, m) in lines.iter().zip(&means) {
        for (n, cents, w, _) in l.iter().filter(|p| p.3) {
            both += w * (slope(*n) - m.0) * (cents - m.1);
            own += w * (slope(*n) - m.0).powi(2);
        }
    }
    let fitted = if own > 0.0 { both / own } else { 0.0 };
    let scale = fitted.round_ties_even() as i64;
    let detunes: Vec<i64> = means.iter().map(|m| (m.1 - fitted * m.0).round_ties_even() as i64).collect();
    let errs: Vec<f64> = lines.iter().zip(&detunes).map(|(l, d)| {
        let w: Vec<f64> = l.iter().map(|p| p.2).collect();
        if l.is_empty() { 0.0 } else { average(l.iter().map(|p| ((d + ((p.0 - 64) * scale >> 6)) as f64 - p.1).abs()), &w) }
    }).collect();

    // the bank: the replaced car's bank for names, levels and its horn
    let (their_bank, their_prefix) = (name_at(target, BANK, 32).to_uppercase(), name_at(target, PREFIX, 8));
    let files = sound::banks(data).into_iter().find(|b| b.name.eq_ignore_ascii_case(&their_bank)).ok_or_else(|| fault!("no bank %s", &their_bank))?;
    let theirs = Bank::read(&stage::read(&files.msh)?, &stage::read(&files.msb)?)?;
    let named = |n: &str| {
        let n = format!("{their_prefix}{n}");
        theirs.patches.iter().rposition(|p| p.name().eq_ignore_ascii_case(&n))
    };
    let horn = named("Horn").map(|i| &theirs.patches[i]);

    // each loop once, at its own rate; all of them resampled lower by one factor if they pass the room
    let mut keys = choice.clone();
    keys.sort();
    keys.dedup();
    let room = engine_room(data);
    let bytes = |n: usize| n.div_ceil(SAMPLES) * FRAME + 2 * FRAME; // the lead-in frame and the alignment
    let whole: usize = keys.iter().map(|(k, s)| bytes(samples[*k][*s as usize].pcm.len())).sum();
    let horn_bytes = horn.map_or(0, |h| h.audio.len() + FRAME);
    let factor = if whole > 0 { ((room - horn_bytes as i64) as f64 / whole as f64).min(1.0) } else { 1.0 };
    let (mut msb, mut made) = (Vec::new(), BTreeMap::new());
    for key in &keys {
        let src = &samples[key.0][key.1 as usize];
        let len = src.pcm.len();
        let size = ((len as f64 * factor / SAMPLES as f64).round_ties_even() as usize * SAMPLES).max(SAMPLES);
        let mut pcm = cyclic(&src.pcm, size);
        let start = loop_start(&pcm);
        pcm.rotate_left(start);
        msb.resize(Vec::len(&msb).next_multiple_of(16), 0);
        let rate = ((src.rate * size) as f64 / len as f64).round_ties_even() as u16;
        made.insert(*key, (msb.len(), rate, rms(&pcm)));
        msb.extend(set_flags(encode_mono(&pcm, true, true), true));
    }

    let prefix = format!("U{class}0");
    let renamed = |raw: &[u8; 52], name: String, at: usize| {
        let mut raw = *raw;
        raw[..32].copy_from_slice(&field(&format!("{prefix}{}", &name[their_prefix.len()..]), 32));
        put_u32(&mut raw, 40, at as u32);
        raw
    };
    let (mut recs, mut gains) = (Vec::new(), Vec::new());
    for (v, name) in NAMES.iter().enumerate() {
        let (at, rate, ours) = made[&choice[v]];
        let i = named(name).ok_or_else(|| fault!("%s has no %s%s", &their_bank, &their_prefix, *name))?;
        let p = &theirs.patches[i];
        let mut raw = renamed(&p.raw, p.name(), at);
        put_u16(&mut raw, 34, rate);
        recs.push(raw);
        let gain = of(GAINS + 4 * v);
        gains.push(if ours > 0.0 { (gain * rms(&theirs.pcm(&[i]).channel(0)) / ours).clamp(0.1, 8.0) } else { gain });
    }
    if let Some(h) = horn {
        msb.resize(msb.len().next_multiple_of(16), 0);
        recs.push(renamed(&h.raw, h.name(), msb.len()));
        msb.extend_from_slice(&h.audio);
    }
    let used = 12 + recs.len() * 52;
    let all = used.next_multiple_of(64);
    let mut msh: Vec<u8> = [all, all - used, recs.len()].iter().flat_map(|x| (*x as u32).to_le_bytes()).chain(recs.concat()).collect();
    msh.resize(all, 0);

    // the port's table: Underground's own pitch of each voice, every PIT_STEP rpm
    let grid: Vec<f64> = (0..PIT_POINTS).map(|i| (i * PIT_STEP) as f64).collect();
    let on_grid: Vec<_> = patches.iter().map(|p| p.pitches(&grid)).collect::<Res<_>>()?;
    let mut pit = b"HP2P".to_vec();
    [1, 12, PIT_POINTS, PIT_STEP].iter().for_each(|x| pit.extend((*x as u16).to_le_bytes()));
    for (name, (kind, s)) in NAMES.iter().zip(&choice) {
        let ratio = on_grid[*kind].get(s).map_or(&[][..], |r| r);
        let sounding: Vec<(usize, f64)> = ratio.iter().enumerate().filter(|r| *r.1 > 0.0).map(|(k, r)| (k, 1200.0 * r.max(1e-6).log2())).collect();
        if sounding.is_empty() {
            bail!("%s: no pitch for %s", car, *name);
        }
        for x in 0..PIT_POINTS {
            // silent stretches: between the neighbours' pitch
            let k = sounding.partition_point(|p| p.0 <= x);
            let cents = match (k.checked_sub(1).map(|k| sounding[k]), sounding.get(k)) {
                (Some(a), Some(b)) if a.0 < x => (b.1 - a.1) / (b.0 - a.0) as f64 * (x - a.0) as f64 + a.1,
                (Some(a), _) => a.1,
                (None, b) => b.expect("one of them").1,
            };
            pit.extend((cents.round_ties_even().clamp(-32768.0, 32767.0) as i16).to_le_bytes());
        }
    }

    let name: String = format!("U1E{}", name_at(target, 0, 32)).to_uppercase().chars().take(31).collect();
    let short = |x: i64| x.clamp(-32768, 32767) as i16;
    let fields = vec![
        (BANK, field(&name, 32)),
        (PREFIX, field(&prefix, 8)),
        (SCALE, [short(scale), 0].iter().flat_map(|x| x.to_le_bytes()).collect()),
        (DETUNE, detunes.iter().flat_map(|d| short(*d).to_le_bytes()).collect()),
        (GAINS, gains.iter().flat_map(|g| (*g as f32).to_le_bytes()).collect()),
    ];
    let mut rates: Vec<u16> = made.values().map(|m| m.1).collect();
    rates.sort();
    rates.dedup();
    let rates = if factor >= 1.0 {
        line!("at their own rate (%s Hz)", rates.iter().map(u16::to_string).collect::<Vec<_>>().join("/"))
    } else {
        line!("resampled to %d..%d Hz to fit the sound memory", rates[0] as i64, rates[rates.len() - 1] as i64)
    };
    let file = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    log(line!("engine sound: %s's (C%dU%d, %s and %s), %d loops, %d bytes of %d room, %s", car, class, 0, file(&paths[0]), file(&paths[1]),
              keys.len(), msb.len(), room, rates));
    let worst = (0..12).fold(0, |m, v| if errs[v] > errs[m] { v } else { m });
    let detuned = NAMES.iter().zip(&detunes).map(|(n, d)| format!("{n} {d}")).collect::<Vec<_>>().join(" ");
    let gained = gains.iter().map(|g| format!("{g:.2}")).collect::<Vec<_>>().join(" ");
    log(line!("engine sound: the port plays Underground's own pitch (SOUND\\%s.PIT); the PS2's line in cents is off it by \
               %.0f cents on average (worst voice %s %.0f): scale %d, detunes %s; gains %s",
              &name, mean(&errs), NAMES[worst], errs[worst], scale, detuned, gained));
    let middle = NAMES.iter().zip(&choice).filter(|(n, _)| n.ends_with("md")).map(|(n, c)| line!(if c.1 % 2 == 0 { "%s the low loop" } else { "%s the high loop" }, *n));
    log(line!("engine sound: the middle bands play %s", Line::joined(middle, ", ")));
    Ok(Some(Engine { name, msh, msb, fields, pit }))
}

/// data\index.txt with the bank's two files listed; None where they are.
pub fn index_lines(text: &[u8], name: &str) -> Option<Vec<u8>> {
    let has = latin1(text).to_uppercase();
    let new = ["MSB", "MSH"].iter().filter(|ext| !has.contains(&format!("SOUND/{name}.{ext}").to_uppercase()));
    let new: String = new.map(|ext| format!("{:08x} SOUND/{name}.{ext}\n", bhash(&format!("SOUND\\{name}.{ext}")))).collect();
    if new.is_empty() {
        return None;
    }
    let mut out = text.to_vec();
    if out.last().is_some_and(|c| *c != b'\n') {
        out.push(b'\n');
    }
    out.extend(to_latin1(&new));
    Some(out)
}
