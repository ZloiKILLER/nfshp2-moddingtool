//! Pictures: RGBA pixels, their files, and another size as Pillow makes it (the Python tool's results come out the same).

use std::path::Path;

use image::DynamicImage;

use crate::{Res, fault};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pic {
    pub w: usize,
    pub h: usize,
    /// RGBA, rows from the top.
    pub px: Vec<u8>,
}

impl Pic {
    pub fn new(w: usize, h: usize, px: Vec<u8>) -> Pic {
        assert_eq!(px.len(), w * h * 4, "a picture's size and its pixels");
        Pic { w, h, px }
    }
    pub fn plain(w: usize, h: usize, rgba: [u8; 4]) -> Pic {
        Pic { w, h, px: rgba.repeat(w * h) }
    }
    pub fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.w + x) * 4;
        self.px[i..i + 4].try_into().unwrap()
    }
    pub fn pixels(&self) -> impl ExactSizeIterator<Item = [u8; 4]> + '_ {
        self.px.chunks_exact(4).map(|p| p.try_into().unwrap())
    }
    /// Every pixel through f.
    pub fn map(&self, f: impl Fn([u8; 4]) -> [u8; 4]) -> Pic {
        Pic { w: self.w, h: self.h, px: self.pixels().flat_map(f).collect() }
    }
    /// With the alpha of another picture, at this one's size.
    pub fn alpha_of(&mut self, of: &Pic) {
        let alpha = of.map(|c| [c[3]; 4]).scaled(self.w, self.h);
        self.px.iter_mut().skip(3).step_by(4).zip(alpha.px.iter().skip(3).step_by(4)).for_each(|(a, b)| *a = *b);
    }
    pub fn min_alpha(&self) -> u8 {
        self.px.iter().skip(3).step_by(4).copied().min().unwrap_or(255)
    }

    pub fn write_png(&self, path: &Path) -> Res<()> {
        self.png(path, &self.px, image::ExtendedColorType::Rgba8)
    }
    /// A file that says nothing of transparency.
    pub fn write_opaque_png(&self, path: &Path) -> Res<()> {
        let rgb: Vec<u8> = self.px.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
        self.png(path, &rgb, image::ExtendedColorType::Rgb8)
    }
    pub fn png_bytes(&self) -> Res<Vec<u8>> {
        self.encoded(&self.px, image::ExtendedColorType::Rgba8)
    }
    fn png(&self, path: &Path, px: &[u8], kind: image::ExtendedColorType) -> Res<()> {
        Ok(std::fs::write(path, self.encoded(px, kind)?)?)
    }
    fn encoded(&self, px: &[u8], kind: image::ExtendedColorType) -> Res<Vec<u8>> {
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        let mut out = Vec::with_capacity(px.len() / 2);
        let e = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive);
        image::ImageEncoder::write_image(e, px, self.w as u32, self.h as u32, kind).map_err(|e| fault!("%s", e.to_string()))?;
        Ok(out)
    }

    /// A picture's file, and whether it says anything of transparency.
    pub fn read(path: &Path) -> Res<(Pic, bool)> {
        Pic::decode(&std::fs::read(path)?)
    }
    /// A picture file's width and height, without the rest of it.
    pub fn size_of(path: &Path) -> Option<(usize, usize)> {
        let (w, h) = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
        Some((w as usize, h as usize))
    }
    pub fn decode(b: &[u8]) -> Res<(Pic, bool)> {
        let none = || fault!("not a picture");
        let r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().map_err(|_| none())?;
        let format = r.format();
        // a TGA has no mark of its own: it is tried when nothing else fits
        let im = match format {
            Some(_) => r.decode(),
            None => image::load_from_memory_with_format(b, image::ImageFormat::Tga),
        };
        let im = im.map_err(|e| match e {
            image::ImageError::Unsupported(_) if format.is_none() => none(),
            _ if format.is_none() => none(),
            e => fault!("%s", e.to_string()),
        })?;
        let mut own = im.color().has_alpha();
        let (w, h) = (im.width() as usize, im.height() as usize);
        let hi = |x: u16| (x >> 8) as u8;
        let px: Vec<u8> = match im {
            DynamicImage::ImageLuma16(i) => {
                i.pixels().flat_map(|p| [(p.0[0] as f64 * 255.0 / 65535.0 + 0.5) as u8; 3].into_iter().chain([255])).collect()
            }
            DynamicImage::ImageLumaA16(i) => i.pixels().flat_map(|p| [hi(p.0[0]), hi(p.0[0]), hi(p.0[0]), hi(p.0[1])]).collect(),
            DynamicImage::ImageRgb16(i) => i.pixels().flat_map(|p| p.0.map(hi).into_iter().chain([255])).collect(),
            DynamicImage::ImageRgba16(i) => i.pixels().flat_map(|p| p.0.map(hi)).collect(),
            i => i.into_rgba8().into_raw(),
        };
        let p = Pic::new(w, h, px);
        if format == Some(image::ImageFormat::Gif) {
            own = p.min_alpha() < 255; // its reader always says it has some
        }
        Ok((p, own))
    }

    // ---- another size -----------------------------------------------------------------------------------------------

    /// Colours times their alpha, so that clear texels lend their colour to nobody.
    fn premultiplied(&self) -> Pic {
        let m = |c: u8, a: u8| {
            let t = c as u32 * a as u32 + 128;
            (((t >> 8) + t) >> 8) as u8
        };
        self.map(|[r, g, b, a]| [m(r, a), m(g, a), m(b, a), a])
    }
    fn unpremultiplied(&self) -> Pic {
        let d = |c: u8, a: u8| (255 * c as u32 / a as u32).min(255) as u8;
        self.map(|[r, g, b, a]| if a == 0 || a == 255 { [r, g, b, a] } else { [d(r, a), d(g, a), d(b, a), a] })
    }
    /// The picture made another size (Lanczos).
    pub fn scaled(&self, w: usize, h: usize) -> Pic {
        self.resized(w, h, Filter::Lanczos)
    }
    pub fn resized(&self, w: usize, h: usize, f: Filter) -> Pic {
        if (self.w, self.h) == (w, h) {
            return self.clone();
        }
        let p = self.premultiplied();
        Pic::new(w, h, resample(&p.px, 4, p.w, p.h, w, h, f)).unpremultiplied()
    }
}

impl Pic {
    /// `over` laid on it with its corner there; what is outside is cut. Pillow's alpha_composite.
    pub fn lay(&mut self, over: &Pic, x: i64, y: i64) {
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + over.w as i64).min(self.w as i64), (y + over.h as i64).min(self.h as i64));
        for v in y0..y1 {
            for u in x0..x1 {
                let s = over.at((u - x) as usize, (v - y) as usize);
                if s[3] != 0 {
                    let at = (v as usize * self.w + u as usize) * 4;
                    let d = &mut self.px[at..at + 4];
                    let by255 = |a: u32| ((a >> 8) + a) >> 8;
                    let whole = s[3] as u32 * 255 + d[3] as u32 * (255 - s[3] as u32);
                    let k = s[3] as u32 * 255 * 255 * 128 / whole;
                    (0..3).for_each(|c| d[c] = (by255(s[c] as u32 * k + d[c] as u32 * (255 * 128 - k) + (0x80 << 7)) >> 7) as u8);
                    d[3] = by255(whole + 0x80) as u8;
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    Box,
    Bicubic,
    Lanczos,
}

/// Pillow's ImagingResample for 8 bits a channel: its coefficients, its rounding, across and then down.
pub fn resample(src: &[u8], ch: usize, w: usize, h: usize, ow: usize, oh: usize, f: Filter) -> Vec<u8> {
    let across = if ow != w { pass(src, ch, w, h, &coefficients(w, ow, f), true) } else { src.to_vec() };
    if oh != h { pass(&across, ch, ow, h, &coefficients(h, oh, f), false) } else { across }
}

const BITS: u32 = 32 - 8 - 2;

/// For each output place: the first input one and the weights from there.
fn coefficients(size: usize, out: usize, f: Filter) -> Vec<(usize, Vec<i32>)> {
    let sinc = |x: f64| if x == 0.0 { 1.0 } else { (x * std::f64::consts::PI).sin() / (x * std::f64::consts::PI) };
    let (reach, weight): (f64, &dyn Fn(f64) -> f64) = match f {
        Filter::Box => (0.5, &|x| if x > -0.5 && x <= 0.5 { 1.0 } else { 0.0 }),
        Filter::Bicubic => (2.0, &|x| {
            let (x, a) = (x.abs(), -0.5);
            if x < 1.0 { ((a + 2.0) * x - (a + 3.0)) * x * x + 1.0 } else if x < 2.0 { (((x - 5.0) * x + 8.0) * x - 4.0) * a } else { 0.0 }
        }),
        Filter::Lanczos => (3.0, &|x| if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }),
    };
    let scale = size as f64 / out as f64;
    let filter_scale = scale.max(1.0);
    let (support, ss) = (reach * filter_scale, 1.0 / filter_scale);
    (0..out)
        .map(|xx| {
            let centre = (xx as f64 + 0.5) * scale;
            let first = ((centre - support + 0.5) as i64).max(0) as usize;
            let last = ((centre + support + 0.5) as i64).min(size as i64) as usize;
            let mut k: Vec<f64> = (first..last).map(|x| weight((x as f64 - centre + 0.5) * ss)).collect();
            let sum: f64 = k.iter().fold(0.0, |a, b| a + b);
            if sum != 0.0 {
                k.iter_mut().for_each(|x| *x /= sum);
            }
            let one = (1 << BITS) as f64;
            (first, k.iter().map(|&x| (x * one + if x < 0.0 { -0.5 } else { 0.5 }) as i32).collect())
        })
        .collect()
}

fn pass(src: &[u8], ch: usize, w: usize, h: usize, k: &[(usize, Vec<i32>)], across: bool) -> Vec<u8> {
    use rayon::prelude::*;
    let half = 1 << (BITS - 1);
    let clip = |x: i32| (x >> BITS).clamp(0, 255) as u8;
    let (ow, oh) = if across { (k.len(), h) } else { (w, k.len()) };
    let row = |y: usize, out: &mut [u8]| {
        if across {
            let line = &src[y * w * ch..(y + 1) * w * ch];
            for (o, (first, ks)) in out.chunks_exact_mut(ch).zip(k) {
                for (c, o) in o.iter_mut().enumerate() {
                    let from = line[first * ch + c..].iter().step_by(ch);
                    *o = clip(from.zip(ks).fold(half, |s, (&p, &k)| s.wrapping_add(p as i32 * k)));
                }
            }
        } else {
            let (first, ks) = &k[y];
            let mut sums = vec![half; w * ch];
            for (i, &k) in ks.iter().enumerate() {
                let line = &src[(first + i) * w * ch..][..w * ch];
                sums.iter_mut().zip(line).for_each(|(s, &p)| *s = s.wrapping_add(p as i32 * k));
            }
            out.iter_mut().zip(sums).for_each(|(o, s)| *o = clip(s));
        }
    };
    let mut out = vec![0; ow * oh * ch];
    if out.len() + src.len() > 1 << 18 {
        out.par_chunks_exact_mut(ow * ch).enumerate().for_each(|(y, o)| row(y, o));
    } else {
        out.chunks_exact_mut(ow * ch).enumerate().for_each(|(y, o)| row(y, o));
    }
    out
}

/// One value a pixel made another size, each the nearest one (Pillow's NEAREST).
pub fn nearest_size(src: &[u8], w: usize, h: usize, ow: usize, oh: usize) -> Vec<u8> {
    if (w, h) == (ow, oh) {
        return src.to_vec();
    }
    let places = |n: usize, out: usize| {
        let step = n as f64 / out as f64;
        let mut at = step * 0.5;
        (0..out)
            .map(|_| {
                let i = at as usize;
                at += step;
                i.min(n - 1)
            })
            .collect::<Vec<_>>()
    };
    let xs = places(w, ow);
    places(h, oh).into_iter().flat_map(|y| xs.iter().map(move |x| src[y * w + x])).collect()
}
