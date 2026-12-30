//! Pictures to a palette: 16 colours by splitting, 256 by Pillow's fast octree (its C, step for step, so that the Python
//! tool's palettes come out).

use std::ffi::c_void;

use rayon::prelude::*;

use crate::eig::eigh;
use crate::num::sum;

pub type Rgba = [u8; 4];

/// The different colours in their order, which each pixel is, and how many pixels each has.
pub fn colours(px: &[Rgba]) -> (Vec<Rgba>, Vec<u32>, Vec<u32>) {
    let key = |p: &Rgba| u32::from_be_bytes(*p);
    let mut u: Vec<u32> = px.iter().map(key).collect();
    u.par_sort_unstable();
    u.dedup();
    let which: Vec<u32> = px.par_iter().with_min_len(4096).map(|p| u.binary_search(&key(p)).unwrap() as u32).collect();
    let mut n = vec![0; u.len()];
    which.iter().for_each(|&i| n[i as usize] += 1);
    (u.into_iter().map(u32::to_be_bytes).collect(), which, n)
}

/// The palette's nearest entry to each colour, by squared distance in RGBA; the first of equals.
pub fn nearest(px: &[Rgba], pal: &[Rgba]) -> Vec<u8> {
    let (u, which, _) = colours(px);
    let of = nearest_each(&u, pal);
    which.into_iter().map(|i| of[i as usize]).collect()
}
fn nearest_each(u: &[Rgba], pal: &[Rgba]) -> Vec<u8> {
    let p: [Vec<i32>; 4] = std::array::from_fn(|c| pal.iter().map(|x| x[c] as i32).collect());
    u.par_iter()
        .with_min_len(512)
        .map_init(
            || vec![0i32; pal.len()],
            |far, c| {
                far.fill(0);
                for (k, p) in p.iter().enumerate() {
                    let v = c[k] as i32;
                    far.iter_mut().zip(p).for_each(|(f, &x)| *f += (x - v) * (x - v));
                }
                let least = *far.iter().min().unwrap();
                far.iter().position(|&f| f == least).unwrap() as u8
            },
        )
        .collect()
}

/// A palette of `entries` colours for GS colours, and each pixel's index. keep_clear: fully clear texels (alpha 0) keep an
/// entry of their own, the rest share the others.
pub fn quantize(px: &[Rgba], entries: usize, keep_clear: bool) -> (Vec<Rgba>, Vec<u8>) {
    let (u, which, counts) = colours(px);
    if keep_clear && u.len() > entries && px.iter().any(|p| p[3] == 0) && px.iter().any(|p| p[3] != 0) {
        let solid: Vec<Rgba> = px.iter().filter(|p| p[3] != 0).copied().collect();
        let (mut pal, idx) = quantize(&solid, entries - 1, false);
        pal.truncate(entries - 1);
        pal.push([0; 4]);
        let mut it = idx.into_iter();
        return (pal, px.iter().map(|p| if p[3] == 0 { (entries - 1) as u8 } else { it.next().unwrap() }).collect());
    }
    if u.len() <= entries {
        let mut pal = u;
        pal.resize(entries, [0; 4]);
        return (pal, which.into_iter().map(|i| i as u8).collect());
    }
    let pal = if entries <= 16 {
        let (mut c, mut w): (Vec<[f64; 4]>, Vec<f64>) =
            (u.iter().map(|c| c.map(f64::from)).collect(), counts.iter().map(|&n| n as f64).collect());
        if u.len() > 32768 {
            (c, w) = by_upper_bits(&u, &counts); // a photo
        }
        few_colours(&c, &w, entries)
    } else {
        octree(px, entries)
    };
    let idx = nearest_each(&u, &pal);
    (pal, which.into_iter().map(|i| idx[i as usize]).collect())
}

/// Colours put together by their upper five bits: their means and how many pixels each has.
fn by_upper_bits(u: &[Rgba], counts: &[u32]) -> (Vec<[f64; 4]>, Vec<f64>) {
    let (near, which, _) = colours(&u.iter().map(|c| c.map(|x| x & 0xF8)).collect::<Vec<_>>());
    let (mut sum, mut n) = (vec![[0f64; 4]; near.len()], vec![0f64; near.len()]);
    for ((c, &g), &k) in u.iter().zip(&which).zip(counts) {
        n[g as usize] += k as f64;
        (0..4).for_each(|i| sum[g as usize][i] += c[i] as f64 * k as f64);
    }
    (sum.iter().zip(&n).map(|(s, n)| s.map(|x| x / n)).collect(), n)
}

fn mean(c: &[[f64; 4]], w: &[f64], of: impl Iterator<Item = usize>) -> [f64; 4] {
    let (mut s, mut n) = ([0f64; 4], 0.0);
    for i in of {
        n += w[i];
        (0..4).for_each(|k| s[k] += c[i][k] * w[i]);
    }
    s.map(|x| x / n)
}

/// a turned by its diagonal, times b, in the order numpy's library adds it up (runs of 128, each with one rounding a step): the
/// axis of a group of few colours turns round with the last bit, and the palette's order with it.
fn product(a: &[[f64; 4]], b: &[[f64; 4]]) -> [[f64; 4]; 4] {
    let (mut out, mut at) = ([[0f64; 4]; 4], 0);
    while at < a.len() {
        let run = match a.len() - at {
            left @ 129..256 => (left / 2).next_multiple_of(16),
            left => left.min(128),
        };
        let mut sum = [[0f64; 4]; 4];
        for (a, b) in a[at..at + run].iter().zip(&b[at..at + run]) {
            (0..4).for_each(|r| (0..4).for_each(|k| sum[r][k] = a[r].mul_add(b[k], sum[r][k])));
        }
        (0..4).for_each(|r| (0..4).for_each(|k| out[r][k] += sum[r][k]));
        at += run;
    }
    out
}

/// The place of the largest, the first of equals.
fn largest(a: &[f64]) -> usize {
    (0..a.len()).fold(0, |m, i| if a[i] > a[m] { i } else { m })
}

/// A small palette (16 colours: most car skins) for different colours that so many pixels have: the group of colours with
/// the largest error is split in two until there are enough, then every colour moves to the nearest entry and the entries to
/// their colours' mean. The octree spent its entries on near greys: a converted Focus lost the orange of its lamps.
fn few_colours(c: &[[f64; 4]], w: &[f64], entries: usize) -> Vec<Rgba> {
    let mut groups: Vec<Vec<usize>> = vec![(0..c.len()).collect()];
    let spread = |m: &[usize]| {
        let mid = mean(c, w, m.iter().copied());
        let all: Vec<f64> = m.iter().flat_map(|&i| (0..4).map(move |k| (i, k))).map(|(i, k)| w[i] * (c[i][k] - mid[k]) * (c[i][k] - mid[k])).collect();
        sum(&all)
    };
    let mut err = vec![spread(&groups[0])];
    while err.len() < entries && err.iter().any(|&e| e > 0.0) {
        let g = largest(&err);
        let m = std::mem::take(&mut groups[g]);
        let mid = mean(c, w, m.iter().copied());
        let d: Vec<[f64; 4]> = m.iter().map(|&i| std::array::from_fn(|k| c[i][k] - mid[k])).collect();
        let heavy: Vec<[f64; 4]> = d.iter().zip(&m).map(|(d, &i)| d.map(|x| x * w[i])).collect();
        let axis = eigh(product(&heavy, &d)).1.map(|r| r[3]);
        let along: Vec<f64> = d.iter().map(|d| d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2] + d[3] * axis[3]).collect();
        let mut order: Vec<usize> = (0..m.len()).collect();
        order.sort_by(|&a, &b| along[a].total_cmp(&along[b]));
        // where the cut leaves the least error along the axis
        let (mut n, mut t, mut run_n, mut run_t) = (Vec::new(), Vec::new(), 0.0, 0.0);
        for &o in &order {
            run_n += w[m[o]];
            run_t += w[m[o]] * along[o];
            n.push(run_n);
            t.push(run_t);
        }
        let (all_n, all_t, last) = (run_n, run_t, order.len() - 1);
        let gain: Vec<f64> = (0..last)
            .map(|i| {
                if along[order[i]] == along[order[i + 1]] {
                    -1.0
                } else {
                    t[i] * t[i] / n[i] + (all_t - t[i]) * (all_t - t[i]) / (all_n - n[i])
                }
            })
            .collect();
        let cut = largest(&gain) + 1;
        let (mut a, mut b): (Vec<usize>, Vec<usize>) =
            (order[..cut].iter().map(|&o| m[o]).collect(), order[cut..].iter().map(|&o| m[o]).collect());
        a.sort_unstable();
        b.sort_unstable();
        err[g] = spread(&a);
        err.push(spread(&b));
        groups[g] = a;
        groups.push(b);
    }
    let mut pal: Vec<[f64; 4]> = groups.iter().map(|m| mean(c, w, m.iter().copied())).collect();
    for _ in 0..12 {
        let near: Vec<usize> = c
            .par_iter()
            .with_min_len(1024)
            .map(|c| {
                let far = |p: &[f64; 4]| (0..4).fold(0.0, |s, k| s + (c[k] - p[k]) * (c[k] - p[k]));
                let mut best = (0, f64::INFINITY);
                for (i, p) in pal.iter().enumerate() {
                    let f = far(p);
                    if f < best.1 {
                        best = (i, f);
                    }
                }
                best.0
            })
            .collect();
        let new: Vec<[f64; 4]> = (0..pal.len())
            .map(|g| if near.contains(&g) { mean(c, w, (0..c.len()).filter(|&i| near[i] == g)) } else { pal[g] })
            .collect();
        let moved = new.iter().zip(&pal).flat_map(|(a, b)| (0..4).map(move |k| (a[k] - b[k]).abs())).fold(0.0, f64::max);
        if moved < 0.1 {
            break;
        }
        pal = new;
    }
    let mut out: Vec<Rgba> = pal.iter().map(|p| p.map(|x| (x + 0.5).clamp(0.0, 255.0) as u8)).collect();
    out.resize(entries, [0; 4]);
    out
}

// ---- Pillow's fast octree (QuantOctree.c) -------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Bucket {
    count: u32,
    sum: [u64; 4],
}
impl Bucket {
    fn mean(&self) -> Rgba {
        let n = self.count as f32;
        if self.count == 0 { [0; 4] } else { self.sum.map(|s| (s as f32 / n) as i32 as u8) }
    }
}

/// The buckets of colours with so many bits a channel.
struct Cube {
    bits: [u32; 4],
    b: Vec<Bucket>,
}
const FINE: [u32; 4] = [3, 4, 3, 3];
const COARSE: [u32; 4] = [2, 2, 2, 2];

impl Cube {
    fn new(bits: [u32; 4]) -> Cube {
        Cube { bits, b: vec![Bucket::default(); 1 << bits.iter().sum::<u32>()] }
    }
    fn place(&self, c: Rgba) -> usize {
        (0..4).fold(0, |p, k| p << self.bits[k] | (c[k] as usize) >> (8 - self.bits[k]))
    }
    fn at(&mut self, c: Rgba) -> &mut Bucket {
        let p = self.place(c);
        &mut self.b[p]
    }
    fn used(&self) -> usize {
        self.b.iter().filter(|b| b.count != 0).count()
    }
    /// The buckets by their number of pixels, the C library's qsort as Pillow calls it: it is not stable, and which of two
    /// equal buckets comes first tells which one gets into the palette.
    fn sorted(&self) -> Vec<Bucket> {
        extern "C" fn by_count(a: *const c_void, b: *const c_void) -> i32 {
            let (a, b) = unsafe { (&*(a as *const Bucket), &*(b as *const Bucket)) };
            b.count.wrapping_sub(a.count) as i32
        }
        unsafe extern "C" {
            fn qsort(base: *mut c_void, n: usize, size: usize, cmp: extern "C" fn(*const c_void, *const c_void) -> i32);
        }
        let mut out = self.b.clone();
        unsafe { qsort(out.as_mut_ptr().cast(), out.len(), size_of::<Bucket>(), by_count) };
        out
    }
    fn subtract(&mut self, from: &[Bucket]) {
        for s in from.iter().filter(|s| s.count != 0) {
            let b = self.at(s.mean());
            b.count = b.count.wrapping_sub(s.count);
            (0..4).for_each(|k| b.sum[k] = b.sum[k].wrapping_sub(s.sum[k]));
        }
    }
}

fn octree(px: &[Rgba], entries: usize) -> Vec<Rgba> {
    let mut fine = Cube::new(FINE);
    // clear pixels all count as the colour of the first of them
    let clear = px.iter().find(|p| p[3] == 0).copied().unwrap_or_default();
    for p in px.iter().map(|p| if p[3] == 0 { &clear } else { p }) {
        let b = fine.at(*p);
        b.count += 1;
        (0..4).for_each(|k| b.sum[k] += p[k] as u64);
    }
    // the coarse cube: the fine one's buckets put together
    let mut coarse = Cube::new(COARSE);
    for (i, b) in fine.b.iter().enumerate() {
        let (mut rest, mut at) = (i, [0; 4]);
        for k in (0..4).rev() {
            at[k] = rest & ((1 << FINE[k]) - 1);
            rest >>= FINE[k];
        }
        let to = (0..4).fold(0, |p, k| p << COARSE[k] | at[k] >> (FINE[k] - COARSE[k]));
        coarse.b[to].count += b.count;
        (0..4).for_each(|k| coarse.b[to].sum[k] += b.sum[k]);
    }
    let mut n_coarse = coarse.used().min(entries);
    let mut n_fine = entries - n_coarse;
    let by_count = fine.sorted();
    coarse.subtract(&by_count[..n_fine]);
    while n_coarse > coarse.used() {
        let done = n_fine;
        n_coarse = coarse.used();
        n_fine = entries - n_coarse;
        coarse.subtract(&by_count[done..n_fine]);
    }
    coarse.sorted()[..n_coarse].iter().chain(&by_count[..n_fine]).map(Bucket::mean).collect()
}
