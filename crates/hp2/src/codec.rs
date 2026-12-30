//! codec/hp2codec.c: the movies' pictures (MV30), the PS2 sound chip's ADPCM, the games' compressions.

use crate::pic::Pic;
use crate::{Res, bail, fault};
use std::ffi::{c_int, c_void};

unsafe extern "C" {
    fn mv3_decoder_new(w: c_int, h: c_int) -> *mut c_void;
    fn mv3_decoder_free(d: *mut c_void);
    fn mv3_decode(d: *mut c_void, chunk: *const u8, size: c_int, rgb: *mut u8) -> c_int;
    fn mv3_encode_key(rgb: *const u8, w: c_int, h: c_int, quality: c_int, out: *mut u8, cap: c_int) -> c_int;
    fn adpcm_decode(data: *const u8, frames: c_int, out: *mut i16, hist: *mut c_int) -> c_int;
    fn adpcm_encode(data: *const i16, samples: c_int, out: *mut u8, hist: *mut c_int) -> c_int;
    fn comp_decompress(data: *const u8, len: c_int, out: *mut u8, outlen: c_int) -> c_int;
    fn jdlz_decompress(data: *const u8, len: c_int, out: *mut u8, outlen: c_int) -> c_int;
}

/// The clamping table is made on the first call and not guarded there.
fn ready() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let grey = [128u8; 16 * 16 * 3];
        let mut out = [0u8; 4096];
        // (the encoder's own table of cosines is made here too)
        unsafe { mv3_encode_key(grey.as_ptr(), 16, 16, 90, out.as_mut_ptr(), out.len() as c_int) };
    });
}

/// 24-bit colours, the top row first.
#[derive(Clone, PartialEq)]
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
impl Rgb {
    pub fn new(w: usize, h: usize) -> Rgb {
        Rgb { w, h, px: vec![0; w * h * 3] }
    }
    pub fn pic(&self) -> Pic {
        Pic::new(self.w, self.h, self.px.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect())
    }
}

/// The decoder of one movie: its frames in their order.
pub struct Frames {
    d: *mut c_void,
    w: usize,
    h: usize,
}
unsafe impl Send for Frames {}
impl Frames {
    pub fn new(w: usize, h: usize) -> Res<Frames> {
        if w == 0 || h == 0 || !w.is_multiple_of(16) || !h.is_multiple_of(16) || w * h > 1 << 24 {
            bail!("%dx%d is not in macroblocks", w, h);
        }
        ready();
        Ok(Frames { d: unsafe { mv3_decoder_new(w as c_int, h as c_int) }, w, h })
    }
    pub fn next(&mut self, chunk: &[u8]) -> Option<Rgb> {
        let mut out = Rgb::new(self.w, self.h);
        let r = unsafe { mv3_decode(self.d, chunk.as_ptr(), chunk.len() as c_int, out.px.as_mut_ptr()) };
        (r == 0).then_some(out)
    }
}
impl Drop for Frames {
    fn drop(&mut self) {
        unsafe { mv3_decoder_free(self.d) }
    }
}
/// A picture as a key frame.
pub fn key_frame(p: &Rgb, quality: i32) -> Res<Vec<u8>> {
    ready();
    let mut out = vec![0; p.w * p.h * 4 + 4096];
    let n = unsafe { mv3_encode_key(p.px.as_ptr(), p.w as c_int, p.h as c_int, quality, out.as_mut_ptr(), out.len() as c_int) };
    out.truncate(usize::try_from(n).map_err(|_| fault!("a frame does not fit (%d bytes)", -n))?);
    Ok(out)
}

pub const FRAME: usize = 16;
pub const SAMPLES: usize = 28;
/// A channel's decoder or encoder; what came before goes on from call to call.
#[derive(Clone, Copy, Default)]
pub struct Adpcm([c_int; 2]);
impl Adpcm {
    pub fn decode(&mut self, data: &[u8]) -> Vec<i16> {
        let n = data.len() / FRAME;
        let mut out = vec![0; n * SAMPLES];
        unsafe { adpcm_decode(data.as_ptr(), n as c_int, out.as_mut_ptr(), self.0.as_mut_ptr()) };
        out
    }
    /// Whole frames of 28 samples.
    pub fn encode(&mut self, samples: &[i16]) -> Vec<u8> {
        let n = samples.len() / SAMPLES;
        let mut out = vec![0; n * FRAME];
        unsafe { adpcm_encode(samples.as_ptr(), (n * SAMPLES) as c_int, out.as_mut_ptr(), self.0.as_mut_ptr()) };
        out
    }
}

type Unpack = unsafe extern "C" fn(*const u8, c_int, *mut u8, c_int) -> c_int;
fn unpacked(f: Unpack, data: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = vec![0; size];
    let n = unsafe { f(data.as_ptr(), c_int::try_from(data.len()).ok()?, out.as_mut_ptr(), c_int::try_from(size).ok()?) };
    out.truncate(usize::try_from(n).ok()?);
    Some(out)
}
/// The PS2 game's .LZC files; none: a broken one.
pub fn comp(data: &[u8]) -> Option<Vec<u8>> {
    let size = u32::from_le_bytes(data.get(8..12)?.try_into().unwrap()) as usize;
    unpacked(comp_decompress, data, size)
}
/// The PC games' JDLZ.
pub fn jdlz(data: &[u8]) -> Option<Vec<u8>> {
    let size = u32::from_le_bytes(data.get(8..12)?.try_into().unwrap()) as usize;
    unpacked(jdlz_decompress, data, size)
}
