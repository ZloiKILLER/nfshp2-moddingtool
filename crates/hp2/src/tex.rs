//! Texture packs (chunk 0xb0300001): every texture of a file as RGBA, and a picture written back into the pack in place.
//!
//! The layout is the GS's: PSMT4 / PSMT8 with a PSMCT32 CLUT, or PSMCT32; some levels are stored swizzled (uploaded as
//! PSMCT32 and read as PSMT8/PSMT4). The pixel and CLUT offsets count from the data chunk's payload rounded up to 128 bytes
//! (LoaderTexturePack, 0x00100830). Alpha is the GS's, 0x80 = opaque; the pictures have it doubled, as everyone else reads
//! a PNG. Field names and the swizzle are those of NFSHP2-3DS's docs/formats/texture-pack.md.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use parking_lot::Mutex;

use crate::chunk::*;
use crate::line::Kind;
use crate::pic::{Filter, Pic, nearest_size};
use crate::quant::{Rgba, colours, nearest, quantize};
use crate::{Line, Res, bail, fault, line};

pub const PACK: u32 = 0xB0300001;
pub const PACK_INFO: u32 = 0x30300003;
pub const PACK_DATA: u32 = 0x30300004;
const RECORD: usize = 164;
/// The prototype's (A0.98) TextureInfo is 160 bytes, its .mdebug says (TextureInfo:Tt241=s160): the same up to
/// PixelStorageMode, then TilableUV, ApplyAlphaSorting, TextureFx, IsAnySemitransparencyFlag, no bWriteZ, the ImageInfos at
/// 0x50 (retail 0x52), NumMipMapLevels at 0x6C, no GlossMapInAlpha and BiasLevel, AlphaBits at 0x74.
const ALPHA_RECORD: usize = 160;

/// The chunks up to the first one that runs past the end.
fn whole_chunks(buf: &[u8], mut off: usize, end: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    while off + 8 <= end {
        let c = Chunk { id: u32_at(buf, off), at: off, size: u32_at(buf, off + 4) as usize };
        if c.end() > end {
            break;
        }
        off = c.end();
        out.push(c);
    }
    out
}

/// Every texture pack, nested ones too.
pub fn find_packs(buf: &[u8]) -> Vec<Chunk> {
    fn within(buf: &[u8], off: usize, end: usize, out: &mut Vec<Chunk>) {
        for c in whole_chunks(buf, off, end) {
            if c.id == PACK {
                out.push(c);
            } else if c.id & 0x80000000 != 0 {
                within(buf, c.body(), c.end(), out);
            }
        }
    }
    let mut out = Vec::new();
    within(buf, 0, buf.len(), &mut out);
    out
}

/// The name a texture pack says it has.
pub fn pack_name(buf: &[u8], pack: &Chunk) -> Option<String> {
    let head = *pack.inside(buf).ok()?.first()?;
    Some(name_at(buf, head.body(), 16.min(head.size)))
}

/// A texture's record in its pack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Texture {
    /// Its record's place in the file, and the place its pixels are counted from.
    pub rec_at: usize,
    pub base: usize,
    infos_at: usize,
    levels_at: usize,
    pub alpha_bits_at: usize,
    pub name: String,
    pub hash: u32,
    pub width: usize,
    pub height: usize,
    pub bpp: u8,
    pub image_at: usize,
    pub palette_at: usize,
    pub image_size: usize,
    pub palette_size: usize,
    /// The hash of the texture whose pixels it shows; 0 for its own.
    pub parent: u32,
    pub levels: usize,
    /// The GS's TFX (0 MODULATE, 1 DECAL ...).
    pub texture_fx: i8,
    /// GlossMapInAlpha.
    pub gloss: bool,
    /// IsAnySemitransparencyFlag: the game draws it blended (RenderStrips' alpha list).
    pub semi: bool,
    swizzled: Vec<bool>,
}

/// A level's place: its size, and its bytes counted from `base`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mip {
    pub level: usize,
    pub w: usize,
    pub h: usize,
    off: usize,
    len: usize,
}

impl Texture {
    fn read(buf: &[u8], r: usize, base: usize, record: usize) -> Texture {
        // TextureFx, the semi-transparency flag, ImageInfos, NumMipMapLevels, GlossMapInAlpha, AlphaBits
        let (fx, semi, infos_at, levels_at, gloss, alpha_bits_at) = match record {
            RECORD => (0x4E, 0x4F, 0x52, 0x6E, Some(0x74), 0x76),
            _ => (0x4E, 0x4F, 0x50, 0x6C, None, 0x74),
        };
        let levels = (buf[r + levels_at] as i8 as i32 + 1).max(1) as usize;
        let n = |at| u32_at(buf, r + at) as usize;
        Texture {
            rec_at: r,
            base,
            infos_at,
            levels_at,
            alpha_bits_at,
            name: name_at(buf, r + 8, 0x18),
            hash: u32_at(buf, r + 0x20),
            width: u16_at(buf, r + 0x24) as usize,
            height: u16_at(buf, r + 0x26) as usize,
            bpp: buf[r + 0x28],
            image_at: n(0x30),
            palette_at: n(0x34),
            image_size: n(0x38),
            palette_size: n(0x3C),
            parent: u32_at(buf, r + 0x40),
            levels,
            texture_fx: buf[r + fx] as i8,
            gloss: gloss.is_some_and(|g| buf[r + g] != 0),
            semi: buf[r + semi] != 0,
            swizzled: (0..levels.min(7)).map(|i| buf[r + infos_at + 3 + 4 * i] == 1).collect(),
        }
    }

    pub fn mips(&self) -> Vec<Mip> {
        let mut off = self.image_at;
        (0..self.levels)
            .map(|level| {
                let (w, h) = ((self.width >> level).max(1), (self.height >> level).max(1));
                let len = w * h * self.bpp as usize / 8;
                off += len;
                Mip { level, w, h, off: off - len, len }
            })
            .collect()
    }
    fn swizzle(&self, m: &Mip) -> Option<Arc<Vec<u32>>> {
        let on = self.swizzled.get(m.level).copied().unwrap_or(false) && swizzle_closes(m.w, m.h, self.bpp);
        on.then(|| swizzle_map(self.bpp, m.w, m.h))
    }
    fn paletted(&self) -> bool {
        matches!(self.bpp, 4 | 8)
    }
    fn at(&self, off: usize, len: usize) -> Range<usize> {
        self.base + off..self.base + off + len
    }
    /// Another texture's bytes fit in the place of this one's.
    pub fn same_shape(&self, o: &Texture) -> bool {
        let of = |t: &Texture| (t.width, t.height, t.bpp, t.levels, t.image_size, t.palette_size, t.swizzled.clone());
        of(self) == of(o)
    }
    /// The bytes of a texture of the same shape, from another file, in the place of this one's; answers whether they differed.
    pub fn take_bytes(&self, buf: &mut [u8], o: &Texture, from: &[u8]) -> bool {
        let same = self.raw(buf) == o.raw(from);
        if !same {
            let (image, palette) = o.raw(from);
            buf[self.at(self.image_at, self.image_size)].copy_from_slice(image);
            buf[self.at(self.palette_at, self.palette_size)].copy_from_slice(palette);
        }
        !same
    }
    /// The texture's own pixels as the file holds them, and its palette.
    pub fn raw<'a>(&self, buf: &'a [u8]) -> (&'a [u8], &'a [u8]) {
        let get = |r: Range<usize>| buf.get(r).unwrap_or(&[][..]);
        (get(self.at(self.image_at, self.image_size)), get(self.at(self.palette_at, self.palette_size)))
    }
}

impl Texture {
    /// Where its palette lies in the file.
    pub fn palette_place(&self) -> Range<usize> {
        self.at(self.palette_at, self.palette_size)
    }
}

/// Every texture of every pack in a file.
pub fn read_textures(buf: &[u8]) -> Vec<Texture> {
    let mut out = Vec::new();
    for p in find_packs(buf) {
        let (mut info, mut base) = (None, None);
        for c in whole_chunks(buf, p.body(), p.end()) {
            match c.id {
                PACK_INFO => info = Some(c),
                PACK_DATA => base = Some((c.body() + 127) & !127),
                _ => {}
            }
        }
        if let (Some(i), Some(base)) = (info, base) {
            let record = record_size(buf, i);
            out.extend((0..i.size / record).map(|k| Texture::read(buf, i.body() + k * record, base, record)));
        }
    }
    out
}

/// The pack's TextureInfo size: the retail's, or the prototype's when its records are the ones whose names and hashes read
/// (a name of 23 characters or less hashes to the record's NameHash).
fn record_size(buf: &[u8], c: Chunk) -> usize {
    let score = |record: usize| {
        (0..(c.size / record).min(64))
            .filter(|k| {
                let r = c.body() + k * record;
                let name = name_at(buf, r + 8, 0x18);
                !name.is_empty()
                    && name.chars().count() < 23
                    && name.chars().all(|c| c > ' ' && c < '\x7f')
                    && bhash(&name) == u32_at(buf, r + 0x20)
            })
            .count()
    };
    if c.size % ALPHA_RECORD == 0 && (c.size % RECORD != 0 || score(ALPHA_RECORD) > score(RECORD)) { ALPHA_RECORD } else { RECORD }
}

// ---- the swizzle -------------------------------------------------------------------------------------------------------------

type Maps = HashMap<(u8, usize, usize), Arc<Vec<u32>>>;
static MAPS: LazyLock<Mutex<Maps>> = LazyLock::new(Default::default);

/// For each texel in raster order, where the GS keeps it: a byte offset (8 bpp) or a nibble offset (4 bpp).
fn swizzle_map(bpp: u8, w: usize, h: usize) -> Arc<Vec<u32>> {
    if let Some(m) = MAPS.lock().get(&(bpp, w, h)) {
        return m.clone();
    }
    let of8 = |x: usize, y: usize| {
        let (py, px) = (y & 63, x & 127);
        let (cy, cx) = (py & 15, px & 15);
        let col = cy >> 2;
        let swap = ((cy >> 1) & 1) ^ (col & 1);
        (y >> 6) * 64 * w + (py >> 4) * 16 * w + col * 4 * w + (cy & 1) * 2 * w + ((cy >> 1) & 1)
            + (x >> 7) * 256 + (px >> 4) * 32 + ((cx >> 3) & 1) * 2 + (cx & 1) * 4 + ((cx >> 1) & 1) * 8
            + (((cx >> 2) & 1) ^ swap) * 16
    };
    let of4 = |x: usize, y: usize| {
        let (py, px) = (y & 127, x & 127);
        let (cy, cx) = (py & 15, px & 31);
        let col = cy >> 2;
        let swap = ((cy >> 1) & 1) ^ (col & 1);
        (y >> 7) * 128 * w + col * 8 * w + (cy & 1) * 4 * w + (py >> 4) * 64 + ((cy >> 1) & 1)
            + (x >> 7) * 512 + (px >> 5) * 32 * w + ((cx >> 3) & 1) * 2 + ((cx >> 4) & 1) * 4 + (cx & 1) * 8
            + ((cx >> 1) & 1) * 16 + (((cx >> 2) & 1) ^ swap) * 32
    };
    let m: Vec<u32> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| if bpp == 8 { of8(x, y) } else { of4(x, y) } as u32)
        .collect();
    MAPS.lock().entry((bpp, w, h)).or_insert(Arc::new(m)).clone()
}
fn swizzle_closes(w: usize, h: usize, bpp: u8) -> bool {
    w % 128 == 0 && h % (if bpp == 8 { 64 } else { 128 }) == 0
}

/// The stored place of a palette index: PSMT8 CLUTs are in CSM1 order (8..15 and 16..23 of each 32 swapped).
fn clut_place(i: usize, entries: usize, bpp: u8) -> usize {
    let j = if bpp == 8 && matches!(i & 0x18, 0x08 | 0x10) { i ^ 0x18 } else { i };
    if j < entries { j } else { i }
}

// ---- decode ------------------------------------------------------------------------------------------------------------------

/// A colour of the game's as pictures have it.
pub fn twice(c: Rgba) -> Rgba {
    [c[0], c[1], c[2], c[3].saturating_mul(2)]
}
/// The CLUT in palette order, GS bytes.
pub fn palette(t: &Texture, buf: &[u8]) -> Vec<Rgba> {
    let raw: Vec<Rgba> = t.raw(buf).1.chunks_exact(4).map(|c| c.try_into().unwrap()).collect();
    (0..raw.len()).map(|i| raw[clut_place(i, raw.len(), t.bpp)]).collect()
}

/// A level's palette indices in raster order.
pub fn indices(t: &Texture, buf: &[u8], level: usize) -> Option<Vec<u8>> {
    let m = *t.mips().get(level)?;
    let px = buf.get(t.at(m.off, m.len))?;
    let flat = |i: usize| if t.bpp == 8 { px[i] } else { px[i >> 1] >> (4 * (i & 1)) & 15 };
    Some(match t.swizzle(&m) {
        Some(map) => map.iter().map(|&i| flat(i as usize)).collect(),
        None => (0..m.w * m.h).map(flat).collect(),
    })
}

/// The picture with the alpha doubled; none for a texture that borrows its pixels.
pub fn decode(t: &Texture, buf: &[u8]) -> Option<Pic> {
    if t.parent != 0 { None } else { shown(t, buf, 0) }
}
/// A level as the game shows it: one that borrows its pixels too (its record names the same pixels as its parent's, the
/// palette is its own).
pub fn shown(t: &Texture, buf: &[u8], level: usize) -> Option<Pic> {
    if t.width == 0 || t.height == 0 {
        return None;
    }
    let m = *t.mips().get(level)?;
    let px: Vec<u8> = match t.bpp {
        32 => buf.get(t.at(m.off, m.len))?.chunks_exact(4).flat_map(|c| twice(c.try_into().unwrap())).collect(),
        4 | 8 => {
            let mut table = [[0u8; 4]; 256];
            let pal = palette(t, buf);
            table.fill(twice(*pal.first()?));
            table.iter_mut().zip(&pal).for_each(|(t, p)| *t = twice(*p));
            indices(t, buf, level)?.into_iter().flat_map(|i| table[i as usize]).collect()
        }
        _ => return None,
    };
    Some(Pic::new(m.w, m.h, px))
}

// ---- encode ------------------------------------------------------------------------------------------------------------------

/// A colour as the game's pictures have it: half of the alpha.
pub fn gs_alpha(c: Rgba) -> Rgba {
    [c[0], c[1], c[2], if c[3] == 255 { 128 } else { c[3] / 2 }]
}
fn gs(p: &Pic) -> Vec<Rgba> {
    p.pixels().map(gs_alpha).collect()
}
fn levels_of(p: &Pic, t: &Texture) -> Vec<Pic> {
    t.mips().iter().map(|m| if m.level == 0 { p.clone() } else { p.resized(m.w, m.h, Filter::Box) }).collect()
}
fn borrows(t: &Texture) -> crate::Fault {
    fault!("%s borrows its pixels from another texture (hash %08x): change that one", &t.name, t.parent)
}
/// The picture is made only of the palette's colours.
fn fits_palette(px: &[Rgba], pal: &[Rgba]) -> bool {
    let kept: HashSet<&Rgba> = pal.iter().collect();
    px.iter().all(|c| kept.contains(c))
}

/// Writes a picture into texture t of buf, its size and format unchanged. keep_clear: a palette keeps an entry for the fully
/// clear texels (a converted car's lamp glass in its skin). Answers what was done: "unchanged", "palette kept", "new
/// palette" or "new pixels".
pub fn encode_into(buf: &mut [u8], t: &Texture, p: &Pic, keep_clear: bool) -> Res<&'static str> {
    if t.parent != 0 {
        return Err(borrows(t));
    }
    if (p.w, p.h) != (t.width, t.height) {
        bail!("%s is %dx%d, the picture %dx%d", &t.name, t.width, t.height, p.w, p.h);
    }
    if decode(t, buf).as_ref() == Some(p) {
        return Ok("unchanged");
    }
    let levels: Vec<Vec<Rgba>> = levels_of(p, t).iter().map(gs).collect();
    if t.bpp == 32 {
        for (m, l) in t.mips().iter().zip(&levels) {
            buf[t.at(m.off, m.len)].copy_from_slice(l.as_flattened());
        }
        return Ok("new pixels");
    }
    // a picture made only of the palette's colours keeps the palette, so a touched-up export stays exact
    let old = palette(t, buf);
    let (pal, first, how) = if fits_palette(&levels[0], &old) {
        let idx = nearest(&levels[0], &old);
        (old, idx, "palette kept")
    } else {
        let (pal, idx) = quantize(&levels[0], old.len(), keep_clear);
        (pal, idx, "new palette")
    };
    let rest: Vec<Vec<u8>> = levels[1..].iter().map(|l| nearest(l, &pal)).collect();
    write_indexed(buf, t, &pal, std::iter::once(first).chain(rest));
    Ok(how)
}

/// A paletted texture's levels (palette indices in raster order) and its palette, written.
fn write_indexed(buf: &mut [u8], t: &Texture, pal: &[Rgba], levels: impl Iterator<Item = Vec<u8>>) {
    for (m, idx) in t.mips().iter().zip(levels) {
        let stored = match t.swizzle(m) {
            Some(map) => {
                let mut out = vec![0; idx.len()];
                map.iter().zip(&idx).for_each(|(&to, &i)| out[to as usize] = i);
                out
            }
            None => idx,
        };
        let to = &mut buf[t.base + m.off..t.base + m.off + m.len];
        if t.bpp == 8 {
            to.copy_from_slice(&stored);
        } else {
            to.iter_mut().zip(stored.chunks_exact(2)).for_each(|(b, n)| *b = n[0] & 15 | n[1] << 4);
        }
    }
    write_palette(buf, t, pal);
}
/// The CLUT of a texture written, GS bytes in palette order.
pub fn write_palette(buf: &mut [u8], t: &Texture, pal: &[Rgba]) {
    let n = t.palette_size / 4;
    for (i, c) in pal.iter().enumerate().take(n) {
        let at = t.base + t.palette_at + 4 * clut_place(i, n, t.bpp);
        buf[at..at + 4].copy_from_slice(c);
    }
}

// ---- a new size ----------------------------------------------------------------------------------------------------------
//
// A texture's pixels are a range of its pack's blob ([ImagePlacement, + ImageSize]), and that is all the game reads of them:
// LoaderTexturePack points at it, and the streamed packs (CARS\TEXTURES, GLOBAL\HUDTEX, GLOBAL\DYNTEX) read just that range
// from the file when a texture is asked for. So a texture of another size gets its pixels at the end of the blob, and its
// record the fields that follow from the size. The old pixels stay where they were, unread. The table does not move, and it
// stays inside the first 128 KB that LoadTextureTableFromFile reads.

// a 256-byte block's number in its page, by block row and column, as the GS arranges them
const B32: [[usize; 8]; 4] =
    [[0, 1, 4, 5, 16, 17, 20, 21], [2, 3, 6, 7, 18, 19, 22, 23], [8, 9, 12, 13, 24, 25, 28, 29], [10, 11, 14, 15, 26, 27, 30, 31]];
const B4: [[usize; 4]; 8] = [[0, 2, 8, 10], [1, 3, 9, 11], [4, 6, 12, 14], [5, 7, 13, 15], [16, 18, 24, 26], [17, 19, 25, 27],
                             [20, 22, 28, 30], [21, 23, 29, 31]];

/// What the port's renderer takes; the PS2's GS took 1024.
pub const MAX_SIDE: usize = 2048;
/// The most GS memory one texture may take, in 256-byte blocks (ImageVramBlocksRequired): the disc's largest, SPLASH_SCREEN
/// (512 x 256, 32-bit). Past it the game does not cope: a 911 skin made 1024 x 640 at 8 bits (2560 blocks) made the car
/// select build more than 64 MB of lists in one frame and stop, on the colour that shows it (2026-11-23). The game's
/// texture memory manager is where the limit is; the tool keeps to what the disc itself uses.
pub const MAX_VRAM_BLOCKS: usize = 2048;

/// The 256-byte GS blocks a level takes: whole pages but the last, and in the last page up to its highest block
/// (ImageVramBlocksRequired is their sum over the levels: so on 12314 of the disc's 12367 textures).
pub fn vram_blocks(bpp: u8, w: usize, h: usize) -> usize {
    let (pw, ph, bw, bh) = match bpp {
        32 => (64, 32, 8, 8),
        8 => (128, 64, 16, 16),
        _ => (128, 128, 32, 16),
    };
    let (npw, nph) = (w.div_ceil(pw), h.div_ceil(ph));
    let (lw, lh) = (w - (npw - 1) * pw, h - (nph - 1) * ph);
    let block = |r: usize, c: usize| if bpp == 4 { B4[r][c] } else { B32[r][c] };
    let top = (0..lh.div_ceil(bh)).flat_map(|r| (0..lw.div_ceil(bw)).map(move |c| block(r, c))).max().unwrap_or(0);
    (npw * nph - 1) * 32 + top + 1
}
/// TBW, the buffer width in 64s: even and at least 2 for the palette modes (every level on the disc has it so).
fn buffer_width(bpp: u8, w: usize) -> usize {
    let b = w.div_ceil(64);
    if bpp == 32 { b.max(1) } else { (b + (b & 1)).max(2) }
}
fn bits(n: usize) -> usize {
    (usize::BITS - n.leading_zeros()) as usize
}
fn level_sizes(t: &Texture, w: usize, h: usize) -> Vec<(usize, usize)> {
    (0..t.levels.min(bits(w.min(h))).max(1)).map(|l| ((w >> l).max(1), (h >> l).max(1))).collect()
}
/// The GS blocks texture t takes with its levels as w x h at that depth.
pub fn blocks(t: &Texture, w: usize, h: usize, bpp: u8) -> usize {
    level_sizes(t, w, h).iter().map(|&(w, h)| vram_blocks(bpp, w, h)).sum()
}
/// Whether texture t may become w x h at that depth without passing MAX_VRAM_BLOCKS.
pub fn fits(t: &Texture, w: usize, h: usize, bpp: u8) -> bool {
    blocks(t, w, h, bpp) <= MAX_VRAM_BLOCKS
}

/// The headers of the containers that hold the chunk at `at`, outermost first, and that chunk's own header.
fn containing(buf: &[u8], at: usize) -> Vec<usize> {
    let (mut out, mut off, mut end) = (Vec::new(), 0, buf.len());
    'down: loop {
        for c in whole_chunks(buf, off, end) {
            if c.at == at {
                out.push(c.at);
                return out;
            }
            if c.at < at && at < c.end() && c.id & 0x80000000 != 0 {
                out.push(c.at);
                (off, end) = (c.body(), c.end());
                continue 'down;
            }
        }
        return Vec::new();
    }
}
/// Bytes put at the end of a pack's blob; every chunk around it grows with it.
fn grow(buf: &mut Vec<u8>, data: Chunk, more: Vec<u8>) {
    for h in containing(buf, data.at) {
        let size = u32_at(buf, h + 4) + more.len() as u32;
        put_u32(buf, h + 4, size);
    }
    buf.splice(data.end()..data.end(), more);
}
fn blob_of(buf: &[u8], t: &Texture) -> Res<(Chunk, Chunk)> {
    find_packs(buf)
        .into_iter()
        .find(|p| p.at < t.rec_at && t.rec_at < p.end())
        .and_then(|p| Some((p, whole_chunks(buf, p.body(), p.end()).into_iter().find(|c| c.id == PACK_DATA)?)))
        .ok_or_else(|| fault!("%s is in no texture pack", &t.name))
}
fn psm(bpp: u8) -> u8 {
    [0x14, 0x13, 0x00][[4, 8, 32].iter().position(|&b| b == bpp).unwrap()]
}

/// The file `buf` with texture t made w x h, and with bpp 8 a 4-bit texture made 8-bit (256 colours in place of 16): its
/// number of levels kept (as many as the new size has room for), its pixels at the end of its pack's blob, cleared, and with
/// a new depth its palette and those of the textures that borrow its pixels there too, cleared. Its record and those
/// textures' get the new size. Everything after the blob moves by a multiple of 2048 bytes, so every chunk after it keeps
/// its alignment. Write the picture with encode_into (or all of it with replace) after reading the textures again.
pub fn resize(buf: &mut Vec<u8>, t: &Texture, w: usize, h: usize, bpp: u8) -> Res<()> {
    if t.parent != 0 {
        return Err(borrows(t));
    }
    if !matches!(t.bpp, 4 | 8 | 32) {
        bail!("%s: %d bits a texel", &t.name, t.bpp);
    }
    let deeper = bpp != t.bpp;
    if deeper && (t.bpp, bpp) != (4, 8) {
        bail!("%s: %d bits a texel cannot become %d", &t.name, t.bpp, bpp);
    }
    if !(8..=MAX_SIDE).contains(&w) || !(8..=MAX_SIDE).contains(&h) || w % 2 != 0 {
        bail!("%dx%d: a side from 8 to %d, the width even", w, h, MAX_SIDE);
    }
    let (_, data) = blob_of(buf, t)?;
    let (blob_end, base) = (data.end(), t.base);
    // the levels and where the pixels go, and the palettes when the depth changes
    let sizes = level_sizes(t, w, h);
    let need: usize = sizes.iter().map(|&(w, h)| vram_blocks(bpp, w, h)).sum();
    if need > MAX_VRAM_BLOCKS {
        let f = if deeper {
            "%s at %dx%d, %d-bit takes %d blocks of the GS's memory; the game copes with %d at most (the disc's largest \
             texture). Make the picture smaller or keep 16 colours."
        } else {
            "%s at %dx%d, %d-bit takes %d blocks of the GS's memory; the game copes with %d at most (the disc's largest \
             texture). Make the picture smaller."
        };
        return Err(fault!(f, &t.name, w, h, bpp, need, MAX_VRAM_BLOCKS).of(Kind::TooBig));
    }
    let nbytes: usize = sizes.iter().map(|(w, h)| w * h * bpp as usize / 8).sum();
    let place = (blob_end - base).next_multiple_of(128);
    let mut end = place + nbytes;
    let kids: Vec<Texture> = read_textures(buf).into_iter().filter(|o| o.parent == t.hash).collect();
    let mut palettes = Vec::new();
    if deeper {
        for o in std::iter::once(t).chain(kids.iter().filter(|k| k.palette_size != 0)) {
            palettes.push((o.rec_at, end.next_multiple_of(128)));
            end = end.next_multiple_of(128) + 1024;
        }
    }
    let more = (base + end - blob_end).next_multiple_of(2048);
    grow(buf, data, vec![0; more]);
    // the record
    let r = t.rec_at;
    if deeper {
        buf[r + 0x28] = bpp;
        put_u16(buf, r + 0x2A, 256); // NumPaletteEntries, PaletteVramBlocksRequired
        put_u16(buf, r + 0x2C, 4);
        buf[r + 0x4A] = psm(bpp);
    }
    put_u16(buf, r + 0x24, w as u16);
    put_u16(buf, r + 0x26, h as u16);
    put_u16(buf, r + 0x2E, need as u16);
    put_u32(buf, r + 0x30, place as u32);
    put_u32(buf, r + 0x38, nbytes as u32);
    put_u32(buf, r + 0x44, nbytes as u32);
    buf[r + 0x48] = bits(w - 1) as u8;
    buf[r + 0x49] = bits(h - 1) as u8;
    let mut blocks = 0;
    for l in 0..7 {
        let e = r + t.infos_at + 4 * l;
        buf[e..e + 4].fill(0);
        if let Some(&(lw, lh)) = sizes.get(l) {
            put_u16(buf, e, blocks as u16);
            buf[e + 2] = buffer_width(bpp, lw) as u8;
            buf[e + 3] = (bpp != 32 && swizzle_closes(lw, lh, bpp)) as u8;
            blocks += vram_blocks(bpp, lw, lh);
        }
    }
    buf[r + t.levels_at] = (sizes.len() - 1) as u8;
    // the textures that show these pixels under another name take the same size
    for o in &kids {
        for part in [0x24..0x30, 0x38..0x3C, 0x44..0x4B, t.infos_at..t.levels_at + 1] {
            buf.copy_within(r + part.start..r + part.end, o.rec_at + part.start);
        }
        if o.palette_size == 0 {
            put_u32(buf, o.rec_at + 0x2A, 0);
        }
    }
    for (rec, at) in palettes {
        put_u32(buf, rec + 0x34, at as u32);
        put_u32(buf, rec + 0x3C, 1024);
        buf[rec + 0x4A] = psm(bpp);
    }
    Ok(())
}

/// Each of the textures that borrows another's pixels given a copy of them for its own, at the end of its pack's blob: it
/// looks as it did, and from then on it can be changed without the one it borrowed from. Its record is an ordinary
/// texture's then: the game takes a texture without a parent as its own (TexturePack::AttachTextureTable) and reads its
/// pixels and its palette from their two places (TexturePack::LoadTextureFromFile). The textures must be read again.
pub fn own_pixels(buf: &mut Vec<u8>, textures: &[Texture]) -> Res<()> {
    let todo: Vec<&Texture> = textures.iter().filter(|t| t.parent != 0 && t.palette_size != 0).collect();
    let Some(first) = todo.first() else { return Ok(()) };
    let (pack, data) = blob_of(buf, first)?;
    if !todo.iter().all(|t| pack.at < t.rec_at && t.rec_at < pack.end()) {
        bail!("textures of more than one pack");
    }
    let (base, mut end, mut more) = (first.base, data.end() - first.base, Vec::new());
    for t in todo {
        let place = end.next_multiple_of(128);
        more.resize(more.len() + place - end, 0);
        more.extend_from_slice(&buf[base + t.image_at..base + t.image_at + t.image_size]);
        end = place + t.image_size;
        put_u32(buf, t.rec_at + 0x30, place as u32);
        put_u32(buf, t.rec_at + 0x40, 0);
    }
    more.resize(more.len().next_multiple_of(2048), 0);
    grow(buf, data, more);
    Ok(())
}

/// A texture that shows another's pixels, and its palette as it was.
struct Kid {
    hash: u32,
    /// Its palette is not just its parent's.
    own: bool,
    pal: Vec<Rgba>,
}

/// What replace() did.
#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub how: Line,
    pub changed: bool,
    /// It took a new size: the file's textures must be read again.
    pub moved: bool,
}

/// Texture t's picture made p, of any size (and with bpp 8 a 4-bit texture made 8-bit). The textures that show t's pixels
/// under another name keep their colours: a copy of t's palette becomes the new one, and a palette of their own (a dash or a
/// wheel in other colours) is laid on the new indices by the picture. textures: the file's.
pub fn replace(buf: &mut Vec<u8>, t: &Texture, p: &Pic, bpp: Option<u8>, textures: &[Texture]) -> Res<Done> {
    if t.parent != 0 {
        return Err(borrows(t));
    }
    let bpp = bpp.unwrap_or(t.bpp);
    let moved = (p.w, p.h) != (t.width, t.height) || bpp != t.bpp;
    // the picture as it is: nothing to do (a texture that others share was encoded again here, and lost a little)
    if !moved && decode(t, buf).as_ref() == Some(p) {
        return Ok(Done { how: line!("unchanged"), changed: false, moved });
    }
    let (old_idx, old_pal) =
        if t.paletted() { (indices(t, buf, 0).unwrap_or_default(), palette(t, buf)) } else { Default::default() };
    let kids: Vec<Kid> = textures
        .iter()
        .filter(|k| k.parent == t.hash && k.palette_size != 0 && t.paletted())
        .map(|k| {
            let pal = palette(k, buf);
            Kid { hash: k.hash, own: old_pal.get(..pal.len()) != Some(&pal[..]), pal }
        })
        .collect();
    let read;
    let (all, t2) = if moved {
        resize(buf, t, p.w, p.h, bpp)?;
        read = read_textures(buf);
        (&read[..], read.iter().find(|x| x.rec_at == t.rec_at).expect("the texture just made larger"))
    } else {
        (textures, t)
    };
    // made only of the palette's colours: the palette stays, each index means what it did, the others keep theirs
    if !kids.is_empty() && !moved && fits_palette(&gs(p), &old_pal) {
        return Ok(Done { how: encode_into(buf, t2, p, false)?.into(), changed: true, moved });
    }
    let mut how = if kids.is_empty() {
        encode_into(buf, t2, p, false)?.into()
    } else {
        encode_with_kids(buf, t2, p, (old_idx, t.width, t.height), &old_pal, &kids, all)
    };
    if moved {
        how = line!("now %dx%d, %d-bit: %s", p.w, p.h, t2.bpp, how);
    }
    let own = kids.iter().filter(|k| k.own).count();
    if own > 0 {
        how = line!("%s; %d textures sharing its pixels keep their colours (%d with colours of their own)", how, kids.len(), own);
    } else if !kids.is_empty() {
        how = line!("%s; %d textures sharing its pixels keep their colours", how, kids.len());
    }
    Ok(Done { how, changed: true, moved })
}

/// encode_into for a texture whose pixels others show with palettes of their own. The old indices where any of those
/// palettes differs from t's (a dash's colour patch, a wheel's tint) keep an entry each in the new palette, for the pixels
/// that had them, so every such texture keeps its own colour there; the rest of the picture takes the other entries. Then
/// every such palette is made again over the new indices.
fn encode_with_kids(
    buf: &mut [u8], t: &Texture, p: &Pic, (old, ow, oh): (Vec<u8>, usize, usize), old_pal: &[Rgba], kids: &[Kid], all: &[Texture],
) -> Line {
    let old = nearest_size(&old, ow, oh, p.w, p.h);
    let entries = palette(t, buf).len();
    let present: BTreeSet<u8> = old.iter().copied().collect();
    let differs = |o: usize| kids.iter().any(|k| k.own && k.pal.get(o).is_some_and(|c| old_pal.get(o).is_some_and(|p| p != c)));
    let keep: Vec<u8> = present.into_iter().filter(|&o| differs(o as usize)).take(entries / 2).collect();
    let rest = entries - keep.len();
    let mut slot = [None; 256];
    keep.iter().enumerate().for_each(|(j, &o)| slot[o as usize] = Some((rest + j) as u8));
    let levels: Vec<Vec<Rgba>> = levels_of(p, t).iter().map(gs).collect();
    let mut pal = vec![[0u8; 4]; entries];
    let others: Vec<Rgba> = levels[0].iter().zip(&old).filter(|(_, o)| slot[**o as usize].is_none()).map(|(c, _)| *c).collect();
    let mut of_rest = Vec::new().into_iter();
    if !others.is_empty() {
        let (q, idx) = quantize(&others, rest, false);
        pal[..rest].copy_from_slice(&q[..rest]);
        of_rest = idx.into_iter();
    }
    let first: Vec<u8> = old.iter().map(|&o| slot[o as usize].unwrap_or_else(|| of_rest.next().unwrap())).collect();
    for &o in &keep {
        let (mut sum, mut n) = ([0u64; 4], 0u64);
        for c in levels[0].iter().zip(&old).filter(|x| *x.1 == o).map(|x| x.0) {
            n += 1;
            (0..4).for_each(|k| sum[k] += c[k] as u64);
        }
        pal[slot[o as usize].unwrap() as usize] = sum.map(|s| (s as f64 / n as f64).round_ties_even() as u8);
    }
    let mut idxs = vec![first];
    for (l, m) in levels[1..].iter().zip(&t.mips()[1..]) {
        let o = nearest_size(&old, p.w, p.h, m.w, m.h);
        let near = nearest(l, &pal[..rest]);
        idxs.push(near.iter().zip(&o).map(|(&i, &o)| slot[o as usize].unwrap_or(i)).collect());
    }
    write_indexed(buf, t, &pal, idxs.into_iter());
    // every borrowing texture's palette over the new indices: the new palette, with its own colour at each kept index
    // (elsewhere its palette was t's own colours, and those are the picture's now)
    for k in kids {
        let mut kp = pal.clone();
        if k.own {
            for &o in &keep {
                if let Some(c) = k.pal.get(o as usize) {
                    kp[slot[o as usize].unwrap() as usize] = *c;
                }
            }
        }
        let rec = all.iter().rev().find(|x| x.hash == k.hash).expect("a texture that shares its pixels");
        write_palette(buf, rec, &kp);
    }
    if keep.is_empty() {
        line!("new palette")
    } else {
        line!("new palette, %d colours kept for the textures that share it", keep.len())
    }
}

// ---- a pack made anew ----------------------------------------------------------------------------------------------------

const PACK_HEAD: u32 = 0x30300002;
/// Its payload: the pack's name (16) and its file's.
const HEAD: usize = 84;

/// A texture by itself, to be put into a pack: its record (the places in it are made anew) and its own pixels and palette.
#[derive(Clone, Debug, PartialEq)]
pub struct Loose {
    pub name: String,
    record: Vec<u8>,
    image: Vec<u8>,
    palette: Vec<u8>,
}
impl Loose {
    /// A retail texture with pixels of its own.
    pub fn of(buf: &[u8], t: &Texture) -> Loose {
        let (image, palette) = t.raw(buf);
        let mut record = buf[t.rec_at..t.rec_at + RECORD].to_vec();
        // (its places and whose pixels it shows are the pack's)
        record[0x30..0x38].fill(0);
        put_u32(&mut record, 0x40, 0);
        Loose { name: t.name.clone(), record, image: image.to_vec(), palette: palette.to_vec() }
    }
    /// The same under another name (23 letters at most).
    pub fn named(mut self, name: &str) -> Loose {
        self.record[8..0x20].fill(0);
        self.record[8..8 + name.len()].copy_from_slice(name.as_bytes());
        put_u32(&mut self.record, 0x20, bhash(name));
        self.name = name.into();
        self
    }
    /// The same with another picture of its size.
    pub fn drawn(&self, p: &Pic) -> Res<Loose> {
        let blank = Loose { image: vec![0; self.image.len()], palette: vec![0; self.palette.len()], ..self.clone() };
        let mut b = pack("", "", &[blank], 0);
        let t = read_textures(&b).remove(0);
        encode_into(&mut b, &t, p, false)?;
        let (image, palette) = t.raw(&b);
        Ok(Loose { image: image.to_vec(), palette: palette.to_vec(), ..self.clone() })
    }
    /// Its pixels and its palette.
    pub fn bytes(&self) -> impl Iterator<Item = u8> + '_ {
        self.image.iter().chain(&self.palette).copied()
    }
}

/// A texture pack for the place `at` of a file: its pixels lie at round places of the file.
pub fn pack(name: &str, file: &str, all: &[Loose], at: usize) -> Vec<u8> {
    const ROUND: usize = 128;
    let mut head = vec![0; HEAD];
    head[..name.len()].copy_from_slice(name.as_bytes());
    head[16..16 + file.len()].copy_from_slice(file.as_bytes());
    let (mut table, mut blob) = (Vec::new(), Vec::new());
    for t in all {
        let mut record = t.record.clone();
        for (field, bytes) in [(0x30, &t.image), (0x34, &t.palette)] {
            blob.resize(blob.len().next_multiple_of(ROUND), 0);
            put_u32(&mut record, field, blob.len() as u32);
            blob.extend_from_slice(bytes);
        }
        table.extend(record);
    }
    let mut w = Writer::new(at);
    w.open(PACK);
    w.leaf(PACK_HEAD, &head);
    w.leaf(PACK_INFO, &table);
    w.open(PACK_DATA);
    w.raw(&vec![FILLER; w.tell().next_multiple_of(ROUND) - w.tell()]);
    w.raw(&blob);
    w.close();
    w.close();
    w.out
}

/// How many different colours a picture has.
pub fn colour_count(p: &Pic) -> usize {
    colours(&p.pixels().collect::<Vec<_>>()).0.len()
}
