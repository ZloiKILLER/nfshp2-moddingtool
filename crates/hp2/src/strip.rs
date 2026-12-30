//! The strip packet: what a car's or a track's triangles are kept as, a VIF packet for the VU1's strip program.
//!
//! VU memory of a strip (quads): 0 header {NumVerts, NumLoops, 3 NumVerts, 4 LightMaterial} V4-8, 1 the ADC seeds V4-32,
//! 2.. XYZ transposed in fours (three quads to four vertices), 32.. ST two vertices to a quad, mirrored (S0 T0 T1 S1),
//! 52.. RGBA5551 one quad a vertex, 92.. normals V4-8 transposed like XYZ (optional). Then MSCAL 0 and NOPs to a quadword.

use crate::chunk::{u16_at, u32_at};
use crate::{Res, bail, fault};

pub const MAX_STRIP_VERTS: usize = 30;
const XYZ_AT: usize = 2;
const ST_AT: usize = 0x20;
const RGBA_AT: usize = 0x34;
const NORMAL_AT: usize = 0x5C;

fn lfsr(r: u32) -> u32 {
    (r << 1 | ((r >> 22 ^ r >> 4) & 1)) & 0x7FFFFF
}

/// How many vertices each call of the strip program takes, and from which seed: (seed word, steps since the seed) a vertex.
fn adc_segments(loops: usize, n: usize) -> Vec<(Option<usize>, u32)> {
    let (mut out, mut word, mut k) = (Vec::with_capacity(n), 0, 0);
    let first = 11usize.saturating_sub(loops);
    for call in first..12 {
        if call == 4 {
            (word, k) = (2, 0);
        }
        if call == 8 {
            (word, k) = (3, 0);
        }
        for _ in 0..if call == first { 7 } else { 4 } {
            if out.len() >= n {
                return out;
            }
            k += 1;
            out.push((Some(word), k));
        }
    }
    out.resize(n.max(out.len()), (None, 0)); // past the last call: drawn as restarts
    out
}

/// True for a vertex that does not kick a triangle.
pub fn adc_decode(words: [u32; 4], loops: usize, n: usize) -> Vec<bool> {
    let (mut r, mut out) = (words[0] & 0x7FFFFF, Vec::with_capacity(n));
    let first = 11usize.saturating_sub(loops);
    for call in first..12 {
        if call == 4 {
            r = words[2] & 0x7FFFFF;
        }
        if call == 8 {
            r = words[3] & 0x7FFFFF;
        }
        for _ in 0..if call == first { 7 } else { 4 } {
            if out.len() >= n {
                break;
            }
            r = lfsr(r);
            out.push(r >> 15 & 1 != 0);
        }
    }
    out.resize(n, true);
    out
}

/// Seeds that make the VU program suppress exactly the vertices in `dead`.
pub fn adc_encode(dead: &[bool], loops: usize) -> Res<[u32; 4]> {
    let n = dead.len();
    let mut seeds = [0u32; 4];
    for (v, (word, k)) in adc_segments(loops, n).into_iter().enumerate() {
        let Some(word) = word else {
            if !dead[v] {
                bail!("vertex %d is past the strip program's calls", v);
            }
            continue;
        };
        let (want, s) = (dead[v] as u32, seeds[word]);
        seeds[word] = if k <= 15 {
            s | want << (15 - k)
        } else {
            let j = k - 15; // the j-th feedback bit lands at bit 15 after k steps
            if j > 4 {
                bail!("too many vertices for one ADC seed");
            }
            let low = s >> (5 - j) & 1; // bit 4 of the register before step j, set by output 11 + j - 1
            s | (want ^ low) << (23 - j) // bit 22 of the register before step j
        };
    }
    if adc_decode(seeds, loops, n) != dead {
        bail!("ADC seeds do not reproduce the restarts");
    }
    Ok(seeds)
}

/// A vertex in the game's frame (x forward, y left, z up). The floats are kept wide: they are the file's until something
/// moves them, and what moves them reckons in doubles, as the Python tool did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f64; 3],
    /// S, T as the GS takes them (T = 0 at the image's top row).
    pub st: [f64; 2],
    /// The RGBA5551 halfword.
    pub rgba: u16,
    /// Signed bytes; none for a strip without normals.
    pub normal: Option<[i8; 3]>,
    /// The prototype's (A0.98): its normals are floats, kept as they are; `normal` comes from them.
    pub normal_f: Option<[f32; 3]>,
}

impl Vertex {
    /// The same for the packer: what the file would hold.
    pub fn key(&self) -> ([u32; 5], u16, Option<[i8; 3]>) {
        let b = |x: f64| (x as f32).to_bits();
        ([b(self.pos[0]), b(self.pos[1]), b(self.pos[2]), b(self.st[0]), b(self.st[1])], self.rgba, self.normal)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    pub verts: Vec<Vertex>,
    /// Per vertex: no triangle kicked.
    pub dead: Vec<bool>,
    /// -1 none.
    pub light_material: i32,
    pub raw_adc: [u32; 4],
    /// The prototype's packets: the ADC seeds as three words, the ones the retail program takes from x, z and w; `raw_adc`
    /// is kept in the retail's four either way.
    pub v3_adc: bool,
    /// The prototype's: normals as V4-32 floats.
    pub float_normals: bool,
}

impl Strip {
    /// The strip's triangles, indices into verts, wound as its normals face.
    ///
    /// The winding's parity counts from the first vertex of each restart pair (from 0 for the first sub-strip): checked
    /// against the vertex normals on the whole disc (NFSHP2-3DS, docs/formats/solid-geometry.md, "Winding"). The PS2 culls
    /// no triangle by its winding, so the order only matters to an editor.
    pub fn triangles(&self) -> impl Iterator<Item = [usize; 3]> + '_ {
        let mut from = 0;
        (0..self.verts.len()).filter_map(move |v| {
            if self.dead[v] {
                if v == 0 || !self.dead[v - 1] {
                    from = v;
                }
                return None;
            }
            (v >= 2).then(|| if (v - from) & 1 == 1 { [v - 2, v, v - 1] } else { [v - 2, v - 1, v] })
        })
    }
}

/// The VU's memory after a strip's UNPACKs: four lanes a quadword, and how many of them were written.
struct Unpacked {
    mem: [[u32; 4]; 256],
    lanes: [u8; 256],
    float_normals: bool,
}

fn vif_unpack(data: &[u8]) -> Res<Unpacked> {
    let mut u = Unpacked { mem: [[0; 4]; 256], lanes: [0; 256], float_normals: false };
    let short = || fault!("strip without its header");
    let mut p = 0;
    while p + 4 <= data.len() {
        let code = u32_at(data, p);
        p += 4;
        let (cmd, num, imm) = (code >> 24 & 0x7F, code >> 16 & 0xFF, code & 0xFFFF);
        if cmd & 0x60 != 0x60 {
            if matches!(cmd, 0x14 | 0x15 | 0x17) {
                break;
            }
            continue;
        }
        let (elems, vl) = ((cmd >> 2 & 3) as usize + 1, cmd & 3);
        let n = if num == 0 { 256 } else { num as usize };
        let (unsigned, at) = (imm >> 14 & 1 == 1, (imm & 0x3FF) as usize);
        let bytes = if vl == 3 { (n * 2 + 3) & !3 } else { (n * elems * (32 >> vl)).div_ceil(32) * 4 };
        if cmd == 0x6C && at == NORMAL_AT {
            u.float_normals = true;
        }
        for i in 0..n {
            let mut q = [0u32; 4];
            let get = |at: usize, len: usize| data.get(at..at + len).ok_or_else(short);
            let lanes = match vl {
                3 => {
                    q[0] = u16_at(get(p + i * 2, 2)?, 0) as u32;
                    1
                }
                0 => {
                    for (l, x) in q.iter_mut().enumerate().take(elems) {
                        *x = u32_at(get(p + (i * elems + l) * 4, 4)?, 0);
                    }
                    elems
                }
                1 => {
                    for (l, x) in q.iter_mut().enumerate().take(elems) {
                        let h = u16_at(get(p + (i * elems + l) * 2, 2)?, 0);
                        *x = if unsigned { h as u32 } else { h as i16 as i32 as u32 };
                    }
                    elems
                }
                _ => {
                    for (l, x) in q.iter_mut().enumerate().take(elems) {
                        let b = get(p + i * elems + l, 1)?[0];
                        *x = if unsigned { b as u32 } else { b as i8 as i32 as u32 };
                    }
                    elems
                }
            };
            if at + i < 256 {
                (u.mem[at + i], u.lanes[at + i]) = (q, lanes as u8);
            }
        }
        p += bytes;
    }
    Ok(u)
}

pub fn decode_strip(data: &[u8]) -> Res<Strip> {
    let u = vif_unpack(data)?;
    if u.lanes[0] == 0 || u.lanes[1] == 0 {
        bail!("strip without its header");
    }
    let (m, f) = (&u.mem, |x: u32| f32::from_bits(x) as f64);
    let (n, loops, lm4) = ((m[0][0] & 0xFF) as usize, (m[0][1] & 0xFF) as usize, m[0][3] as i32);
    if !(3..=MAX_STRIP_VERTS).contains(&n) {
        bail!("strip of %d vertices", n);
    }
    let v3 = u.lanes[1] == 3;
    let adc = if v3 { [m[1][0], 0, m[1][1], m[1][2]] } else { m[1] };
    let has_n = u.lanes[NORMAL_AT] != 0;
    let float_n = has_n && u.float_normals;
    let verts = (0..n)
        .map(|v| {
            let (g, l) = (3 * (v / 4), v % 4);
            let q = m[ST_AT + (v >> 1)];
            let raw = [0, 1, 2].map(|c| m[NORMAL_AT + g + c][l]);
            let normal_f = float_n.then(|| raw.map(f32::from_bits));
            Vertex {
                pos: [0, 1, 2].map(|c| f(m[XYZ_AT + g + c][l])),
                st: if v & 1 == 1 { [f(q[3]), f(q[2])] } else { [f(q[0]), f(q[1])] },
                rgba: if u.lanes[RGBA_AT + v] != 0 { m[RGBA_AT + v][0] as u16 } else { 0xFFFF },
                normal: has_n.then(|| match normal_f {
                    Some(nf) => nf.map(|x| (x as f64 * 127.0).round_ties_even().clamp(-127.0, 127.0) as i8),
                    None => raw.map(|x| x as i8),
                }),
                normal_f,
            }
        })
        .collect();
    // the light material's place in the VU's table: 4 quadwords each, the prototype's 3 (-3 none)
    let lm = if lm4 > 127 { lm4 - 256 } else { lm4 };
    Ok(Strip {
        verts,
        dead: adc_decode(adc, loops, n),
        light_material: lm.div_euclid(if v3 { 3 } else { 4 }),
        raw_adc: adc,
        v3_adc: v3,
        float_normals: float_n,
    })
}

/// The packet for a strip, as the disc's packer lays it out. `adc`: the seeds to write, reckoned when there are none.
pub fn encode_strip(strip: &Strip, adc: Option<[u32; 4]>) -> Res<Vec<u8>> {
    let (verts, n) = (&strip.verts, strip.verts.len());
    if !(3..=MAX_STRIP_VERTS).contains(&n) {
        bail!("a strip holds 3 to %d vertices, not %d", MAX_STRIP_VERTS, n);
    }
    if !strip.dead[0] || !strip.dead[1] {
        bail!("a strip starts with two suppressed vertices");
    }
    let loops = (n - 1) >> 2;
    let words = match adc {
        Some(w) => w,
        None => adc_encode(&strip.dead, loops)?,
    };
    let lm = (if strip.v3_adc { 3 } else { 4 }) * strip.light_material;
    let Ok(lm) = i8::try_from(lm) else { bail!("light material %d does not fit a strip", strip.light_material) };
    let mut o: Vec<u8> = Vec::with_capacity(16 + n * 40);
    let code = |o: &mut Vec<u8>, cmd: u32, num: usize, imm: usize| {
        o.extend((cmd << 24 | (num as u32 & 0xFF) << 16 | imm as u32).to_le_bytes())
    };
    let f = |o: &mut Vec<u8>, x: f64| o.extend((x as f32).to_le_bytes());
    code(&mut o, 0x6E, 1, 0x8000);
    o.extend([n as u8, loops as u8, (3 * n) as u8, lm as u8]);
    if strip.v3_adc {
        code(&mut o, 0x68, 1, 0xC001);
        [words[0], words[2], words[3]].iter().for_each(|w| o.extend(w.to_le_bytes()));
    } else {
        code(&mut o, 0x6C, 1, 0xC001);
        words.iter().for_each(|w| o.extend(w.to_le_bytes()));
    }
    let (full, rem) = (n / 4, n % 4);
    if full > 0 {
        code(&mut o, 0x6C, 3 * full, 0xC000 | XYZ_AT);
        for g in 0..full {
            for c in 0..3 {
                (0..4).for_each(|l| f(&mut o, verts[4 * g + l].pos[c]));
            }
        }
    }
    if rem > 0 {
        code(&mut o, [0x60, 0x64, 0x68][rem - 1], 3, 0xC000 | (XYZ_AT + 3 * full));
        for c in 0..3 {
            (0..rem).for_each(|l| f(&mut o, verts[4 * full + l].pos[c]));
        }
    }
    let pairs = n >> 1;
    code(&mut o, 0x6C, pairs, 0xC000 | ST_AT);
    for p in verts.chunks_exact(2) {
        [p[0].st[0], p[0].st[1], p[1].st[1], p[1].st[0]].into_iter().for_each(|x| f(&mut o, x));
    }
    if n & 1 == 1 {
        code(&mut o, 0x64, 1, 0xC000 | (ST_AT + pairs));
        verts[n - 1].st.into_iter().for_each(|x| f(&mut o, x));
    }
    code(&mut o, 0x6F, n, 0xC000 | RGBA_AT);
    verts.iter().for_each(|v| o.extend(v.rgba.to_le_bytes()));
    o.resize(o.len().next_multiple_of(4), 0);
    if verts[0].normal.is_some() {
        let groups = n.div_ceil(4);
        code(&mut o, if strip.float_normals { 0x6C } else { 0x6E }, 3 * groups, 0x8000 | NORMAL_AT);
        for g in 0..groups {
            for c in 0..3 {
                for l in 0..4 {
                    let v = verts.get(4 * g + l);
                    let small = v.and_then(|v| v.normal).map_or(0, |x| x[c]);
                    if strip.float_normals {
                        let x = match v.and_then(|v| v.normal_f) {
                            Some(nf) => nf[c],
                            None => (small as f64 / 127.0) as f32,
                        };
                        o.extend(x.to_le_bytes());
                    } else {
                        o.push(small as u8);
                    }
                }
            }
        }
    }
    code(&mut o, 0x14, 0, 0);
    o.resize(o.len().next_multiple_of(16), 0);
    Ok(o)
}
