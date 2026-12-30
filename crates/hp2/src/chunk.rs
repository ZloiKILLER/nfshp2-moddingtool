//! bChunk trees: {u32 id, u32 size, payload}, a container when the id's top bit is set. And the names' hash.
//!
//! The layouts are those the Windows port's renderer and the game's own decompiled loaders read, and the format notes of
//! NFSHP2-3DS. `verify` writes every car of an install again and compares it with the disc's.

use crate::{Res, bail};

pub const FILLER: u8 = 0x11;

/// Leaves whose loader takes GetAlignedData(16): the packer puts 0x11 in front of the payload up to a 16-byte boundary of
/// the file. Measured over every car file of the disc; the rest are read where they start.
const ALIGNED16: [u32; 10] =
    [0x00034003, 0x0003401D, 0x00034004, 0x00034005, 0x00034012, 0x00034013, 0x00034023, 0x00034024, 0x00034025, 0x00034026];

pub fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}
pub fn i16_at(b: &[u8], at: usize) -> i16 {
    u16_at(b, at) as i16
}
pub fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
pub fn i32_at(b: &[u8], at: usize) -> i32 {
    u32_at(b, at) as i32
}
pub fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(b, at))
}
pub fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}
pub fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}
pub fn put_f32(b: &mut [u8], at: usize, v: f32) {
    put_u32(b, at, v.to_bits());
}

/// A name in a fixed field: up to its first zero, Latin-1.
pub fn name_at(b: &[u8], at: usize, len: usize) -> String {
    latin1(b[at..at + len].split(|&c| c == 0).next().unwrap())
}
pub fn latin1(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}
/// Latin-1 bytes; a letter it has not is '?'.
pub fn to_latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect()
}

/// bStringHash: h = h * 33 + c from 0xffffffff.
pub fn bhash(s: &str) -> u32 {
    s.chars().fold(0xFFFF_FFFF, |h: u32, c| h.wrapping_mul(33).wrapping_add(c as u32 & 0xFF))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub id: u32,
    /// Its header's place in the file.
    pub at: usize,
    /// Its payload's size.
    pub size: usize,
}

impl Chunk {
    pub fn body(&self) -> usize {
        self.at + 8
    }
    pub fn end(&self) -> usize {
        self.at + 8 + self.size
    }
    /// The chunks of a container.
    pub fn inside(&self, buf: &[u8]) -> Res<Vec<Chunk>> {
        chunks(buf, self.body(), self.end())
    }
    /// A leaf's payload without the packer's front filler.
    pub fn payload<'a>(&self, buf: &'a [u8]) -> &'a [u8] {
        let p = self.body();
        if ALIGNED16.contains(&self.id) {
            let pad = p.wrapping_neg() & 15;
            if pad <= self.size && buf[p..p + pad].iter().all(|&b| b == FILLER) {
                return &buf[p + pad..self.end()];
            }
        }
        &buf[p..self.end()]
    }
}

/// The chunks in [off, end).
pub fn chunks(buf: &[u8], mut off: usize, end: usize) -> Res<Vec<Chunk>> {
    let mut out = Vec::new();
    while off + 8 <= end {
        let (id, size) = (u32_at(buf, off), u32_at(buf, off + 4) as usize);
        if off + 8 + size > end {
            bail!("chunk %08x at 0x%x runs past its parent", id, off);
        }
        out.push(Chunk { id, at: off, size });
        off += 8 + size;
    }
    Ok(out)
}

pub fn all_chunks(buf: &[u8]) -> Res<Vec<Chunk>> {
    chunks(buf, 0, buf.len())
}

/// Chunks as the packer wrote them, at their place in the file.
#[derive(Default)]
pub struct Writer {
    pub out: Vec<u8>,
    /// The file offset of out[0].
    base: usize,
    stack: Vec<usize>,
}

impl Writer {
    pub fn new(base: usize) -> Writer {
        Writer { base, ..Default::default() }
    }
    pub fn tell(&self) -> usize {
        self.base + self.out.len()
    }
    pub fn raw(&mut self, data: &[u8]) {
        self.out.extend_from_slice(data);
    }
    pub fn leaf(&mut self, id: u32, payload: &[u8]) {
        self.open(id);
        if ALIGNED16.contains(&id) {
            let pad = self.tell().wrapping_neg() & 15;
            self.out.extend(std::iter::repeat_n(FILLER, pad));
        }
        self.raw(payload);
        self.close();
    }
    pub fn open(&mut self, id: u32) {
        self.raw(&id.to_le_bytes());
        self.raw(&[0; 4]);
        self.stack.push(self.out.len());
    }
    pub fn close(&mut self) {
        let at = self.stack.pop().expect("a chunk closed that was not open");
        let size = (self.out.len() - at) as u32;
        put_u32(&mut self.out, at - 4, size);
    }
}
