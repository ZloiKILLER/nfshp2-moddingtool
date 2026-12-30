//! Two changes of one game file put together: a mod holds whole files, and two skins of different cars are both a whole
//! CARS/TEXTURES.tex. What each changed is told from the original they were both made over: a picture by picture, a text by
//! text, the colours added to cars one by one, a texture pack one of them added as a whole, and the rest chunk by chunk.

use crate::chunk::*;
use crate::colour;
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
    // colours added to cars make a file longer: they are put aside, and laid into what comes out
    let lifted = [base, mine, theirs].map(colour::lift);
    if lifted.iter().any(Option::is_some) {
        let [base, mine, theirs] = std::array::from_fn(|i| lifted[i].clone().unwrap_or_else(|| colour::Lifted::none([base, mine, theirs][i])));
        let mut m = merge(&base.plain, &mine.plain, &theirs.plain, wins)?;
        let (bytes, lost) = colour::lay_back(m.bytes, &base, mine, theirs).ok()?;
        m.both.extend(lost);
        return Some(Merged { bytes, ..m });
    }
    if let Some(aside) = packs_aside([base, mine, theirs]) {
        let ([base, mine, theirs], packs) = aside?;
        let mut m = merge(base, mine, theirs, wins)?;
        lay_packs(&mut m, packs, wins);
        return Some(m);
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

// ---- texture packs a mod added -------------------------------------------------------------------------------------------------

/// Packs are laid at round places of a file: an empty chunk smaller than that before each.
const ROUND: usize = 128;
const EMPTY: u32 = 0;

/// A texture pack at the end of a file: its name, its place in a line of ROUND bytes, and all of it.
type AtEnd<'a> = (String, usize, &'a [u8]);

/// Three files without the packs at their ends that not all of them have (a mod's own pictures), and those packs. None: there
/// are no such packs. Some(None): there are, and they cannot be told from the rest.
#[allow(clippy::type_complexity)]
fn packs_aside<'a>(files: [&'a [u8]; 3]) -> Option<Option<([&'a [u8]; 3], [Vec<AtEnd<'a>>; 3])>> {
    // each file's chunks, and which of them are the packs at its end (a file of nothing but packs has none)
    let read = |b: &[u8]| {
        let all = all_chunks(b).ok().filter(|c| c.last().is_some_and(|c| c.end() == b.len()))?;
        let from = all.iter().rposition(|c| c.id != tex::PACK && c.id != EMPTY).map_or(all.len(), |i| i + 1);
        let ends: Vec<(usize, String)> = (from..all.len()).filter(|i| all[*i].id == tex::PACK).map(|i| Some((i, tex::pack_name(b, &all[i])?))).collect::<Option<_>>()?;
        Some((all, ends))
    };
    let read = [read(files[0])?, read(files[1])?, read(files[2])?];
    let in_all = |name: &str| read.iter().all(|r| r.1.iter().any(|e| e.1 == name));
    // where the first of those that go aside lies
    let first = read.each_ref().map(|r| r.1.iter().position(|e| !in_all(&e.1)));
    if first.iter().all(Option::is_none) {
        return None;
    }
    let mut packs = [const { Vec::new() }; 3];
    let mut left = read.each_ref().map(|r| r.0.len());
    for (k, (all, ends)) in read.iter().enumerate() {
        let Some(from) = first[k] else { continue };
        for (i, name) in &ends[from..] {
            if in_all(name) || packs[k].iter().any(|p: &AtEnd| p.0 == *name) {
                return Some(None);
            }
            packs[k].push((name.clone(), all[*i].at % ROUND, &files[k][all[*i].at..all[*i].end()]));
        }
        left[k] = ends[from].0;
    }
    // the empty chunk before the first of them is the packs' too, unless the file has it without them
    let filler = |k: usize| left[k] > 0 && first[k].is_some() && matches!(read[k].0[left[k] - 1], c if c.id == EMPTY && c.size < ROUND);
    let without = |k: usize| left[k] - filler(k) as usize;
    let own = (0..3).filter(|k| first[*k].is_none()).map(|k| left[k]).min().unwrap_or_else(|| (0..3).map(without).min().unwrap());
    let cut = std::array::from_fn(|k| {
        let n = if left[k] > own { without(k) } else { left[k] };
        &files[k][..n.checked_sub(1).map_or(0, |i| read[k].0[i].end())]
    });
    Some(Some((cut, packs)))
}

/// The packs that stay, laid at the end again: what one of the two added, changed or took away goes.
fn lay_packs(m: &mut Merged, [base, mine, theirs]: [Vec<AtEnd>; 3], wins: Wins) {
    let of = |all: &[AtEnd], name: &str| all.iter().position(|p| p.0 == name);
    let news = theirs.iter().filter(|p| of(&mine, &p.0).is_none());
    for (name, ..) in mine.iter().chain(news) {
        let [b, x, y] = [&base, &mine, &theirs].map(|all| of(all, name).map(|i| &all[i]));
        let same = |p: Option<&AtEnd>, q: Option<&AtEnd>| p.map(|p| p.2) == q.map(|q| q.2);
        let stays = if same(y, b) || same(x, y) {
            x
        } else if same(x, b) {
            y
        } else {
            m.both.push(name.clone());
            if wins == Wins::Mine { x } else { y }
        };
        if let Some((_, at, bytes)) = stays {
            let end = m.bytes.len() + 8;
            let mut w = Writer::new(m.bytes.len());
            w.leaf(EMPTY, &vec![0; (at + ROUND - end % ROUND) % ROUND]);
            w.raw(bytes);
            m.bytes.extend(w.out);
        }
    }
}

// ---- chunk by chunk ------------------------------------------------------------------------------------------------------------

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
