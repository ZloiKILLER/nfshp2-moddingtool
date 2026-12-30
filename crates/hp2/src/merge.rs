//! Two changes of one game file put together: a mod holds whole files, and two skins of different cars are both a whole
//! CARS/TEXTURES.tex. What each changed is told from the original they were both made over: a picture by picture, a text by
//! text, and the rest chunk by chunk.

use crate::chunk::*;
use crate::restore::picture_back;
use crate::tex::{self, Texture};
use crate::text::LangFile;
use rustc_hash::FxHashMap;

/// Whose change stays where both changed the same.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wins {
    Mine,
    Theirs,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub bytes: Vec<u8>,
    /// What both changed, by name.
    pub both: Vec<String>,
}

/// `mine` with what `theirs` changed against `base`. None: these files cannot be put together, one of them has to be whole.
pub fn merge(base: &[u8], mine: &[u8], theirs: &[u8], wins: Wins) -> Option<Merged> {
    let one = |b: &[u8]| Some(Merged { bytes: b.to_vec(), both: Vec::new() });
    if theirs == base || mine == theirs {
        return one(mine);
    }
    if mine == base {
        return one(theirs);
    }
    if let (Ok(b), Ok(m), Ok(t)) = (LangFile::read(base), LangFile::read(mine), LangFile::read(theirs)) {
        return Some(texts(&b, m, &t, wins));
    }
    let mut both = Vec::new();
    let mut out = Vec::with_capacity(mine.len());
    chunks_of(&mut Sides { base, mine, theirs, wins, both: &mut both }, [(0, base.len()), (0, mine.len()), (0, theirs.len())], &mut out)?;
    pictures(base, &mut out, theirs, wins, &mut both)?;
    // (it has to read as the ones it was made of do)
    (tex::read_textures(&out).len() == tex::read_textures(mine).len() && all_chunks(&out).is_ok()).then_some(Merged { bytes: out, both })
}

fn texts(base: &LangFile, mut mine: LangFile, theirs: &LangFile, wins: Wins) -> Merged {
    let mut both = Vec::new();
    for (id, t) in &theirs.texts {
        let was = base.texts.get(id);
        let Some(m) = mine.texts.get_mut(id).filter(|m| was != Some(t) && *m != t) else { continue };
        if Some(&*m) != was {
            both.push(format!("text {id}"));
            if wins == Wins::Mine {
                continue;
            }
        }
        *m = t.clone();
    }
    Merged { bytes: mine.build(), both }
}

struct Sides<'a> {
    base: &'a [u8],
    mine: &'a [u8],
    theirs: &'a [u8],
    wins: Wins,
    both: &'a mut Vec<String>,
}
/// The chunks of three containers of the same make, written one after another; the texture packs as mine has them.
fn chunks_of(s: &mut Sides, at: [(usize, usize); 3], out: &mut Vec<u8>) -> Option<()> {
    let list = |b: &[u8], (from, to): (usize, usize)| chunks(b, from, to).ok().filter(|c| c.last().map_or(from == to, |c| c.end() == to));
    let (b, m, t) = (list(s.base, at[0])?, list(s.mine, at[1])?, list(s.theirs, at[2])?);
    let ids = |c: &[Chunk]| c.iter().map(|c| c.id).collect::<Vec<_>>();
    if ids(&b) != ids(&m) || ids(&b) != ids(&t) {
        return None;
    }
    for ((b, m), t) in b.iter().zip(&m).zip(&t) {
        let (x, y, z) = (&s.base[b.at..b.end()], &s.mine[m.at..m.end()], &s.theirs[t.at..t.end()]);
        let (from, c) = if x == z || y == z || b.id == tex::PACK { (y, m) } else if x == y { (z, t) } else if b.id & 0x80000000 != 0 {
            let head = out.len();
            out.extend_from_slice(&y[..8]);
            chunks_of(s, [(b.body(), b.end()), (m.body(), m.end()), (t.body(), t.end())], out)?;
            let size = (out.len() - head - 8) as u32;
            put_u32(out, head + 4, size);
            continue;
        } else if x.len() == y.len() && x.len() == z.len() {
            let head = out.len();
            out.extend_from_slice(y);
            let mut met = false;
            for k in (0..x.len()).step_by(4) {
                let r = k..(k + 4).min(x.len());
                if x[r.clone()] == z[r.clone()] || y[r.clone()] == z[r.clone()] {
                    continue;
                }
                let mine_too = x[r.clone()] != y[r.clone()];
                met |= mine_too;
                if !mine_too || s.wins == Wins::Theirs {
                    out[head + r.start..head + r.end].copy_from_slice(&z[r]);
                }
            }
            if met {
                s.both.push(format!("part {:08x}", b.id));
            }
            continue;
        } else {
            return None;
        };
        // (pixels and vertices lie at round places of the file: a part that would lie otherwise spoils them)
        if out.len() % 128 != c.at % 128 {
            return None;
        }
        out.extend_from_slice(from);
    }
    Some(())
}

type Shape = (usize, usize, u8);
fn shape(t: &Texture) -> Shape {
    (t.width, t.height, t.bpp)
}
/// The pictures theirs changed, put into buf.
fn pictures(base: &[u8], buf: &mut Vec<u8>, theirs: &[u8], wins: Wins, both: &mut Vec<String>) -> Option<()> {
    let read = |b: &[u8]| -> FxHashMap<(u32, usize), Texture> {
        let mut seen: FxHashMap<u32, usize> = FxHashMap::default();
        tex::read_textures(b).into_iter().map(|t| {
            let n = seen.entry(t.hash).or_default();
            *n += 1;
            ((t.hash, *n), t)
        }).collect()
    };
    let (was, mut now) = (read(base), read(buf));
    let mut new: Vec<((u32, usize), Texture)> = read(theirs).into_iter().collect();
    // (a picture before those that show its pixels)
    new.sort_by_key(|(k, t)| (t.parent != 0, t.rec_at, *k));
    let differ = |a: &Texture, x: &[u8], b: &Texture, y: &[u8]| {
        let (p, q) = (a.raw(x), b.raw(y));
        a.parent != b.parent || shape(a) != shape(b) || p.1 != q.1 || a.parent == 0 && p.0 != q.0
    };
    for (key, t) in new {
        let (Some(b), Some(m)) = (was.get(&key), now.get(&key).cloned()) else { return None };
        if !differ(b, base, &t, theirs) || !differ(&m, buf, &t, theirs) {
            continue;
        }
        // (one whose only difference is that its parent took another size follows it by itself)
        let mine_too = differ(b, base, &m, buf) && (m.parent == 0 || b.raw(base).1 != m.raw(buf).1);
        if mine_too {
            both.push(t.name.clone());
            if wins == Wins::Mine {
                continue;
            }
        }
        let mut m = m;
        if t.parent != 0 {
            let at = m.palette_at + m.base;
            let (p, room) = (t.raw(theirs).1, m.palette_size);
            if m.parent != 0 && p.len() == room {
                buf[at..at + room].copy_from_slice(p);
            }
            continue;
        }
        if m.parent != 0 {
            tex::own_pixels(buf, &[m]).ok()?;
            now = read(buf);
            m = now[&key].clone();
        }
        if shape(&m) != shape(&t) {
            tex::resize(buf, &m, t.width, t.height, t.bpp.max(m.bpp)).ok()?;
            now = read(buf);
            m = now[&key].clone();
        }
        picture_back(buf, &m, &t, theirs).ok()?;
    }
    Some(())
}
