//! The game's texts: LANGUAGES\FE_<LANGUAGE>.lang, one chunk 0x39000 each (the disc's FE_*.BIN).
//!
//! Layout (docs language-table.md, checked on the disc): +16 char[64] file name, +80 s32 language, +84 u32 entries in the
//! hash table, +88 u32 entries in the ID table (the same), +92 u32 size of the texts, +96..107 three pointers (0), +108 the
//! hash table {s32 key, u32 offset}, then the ID table {s32 id, u32 offset}, both sorted as signed numbers, then the texts,
//! NUL-terminated, Latin-1. A hash key is bStringHash of the English text the game had: the game finds some texts by that, so
//! the keys stay as they are when a text changes. The file is padded to 4 bytes; the chunk's size is the file's less 8.
//!
//! Texts here are Unicode; the bytes 0x80..0x9F (the pad's button pictures) go as \xNN, '@' is a new line in the game, and
//! %s %d %c are filled in by the game.
//!
//! The Russian disc (a rebuilt USA disc): its FE_ENGLISH is Russian, for a font that has the Cyrillic letters at their
//! Windows-1251 codes, 0xC0..0xFF, where the accented Latin ones were. Its texts take a Latin letter wherever one looks the
//! same. LangFile.cyrillic says a table is of that kind; to_text and from_text then show and take Russian as it is written,
//! and put the look-alike Latin letters back.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rustc_hash::FxHashMap;

use crate::chunk::*;
use crate::history::{base_name, under};
use crate::stage;
use crate::{Line, Res, bail, fault, line};

const LANG_CHUNK: u32 = 0x00039000;
pub const LANGUAGES: [&str; 6] = ["ENGLISH", "FRENCH", "GERMAN", "ITALIAN", "SPANISH", "SWEDISH"];
/// And the two the game's debug languages read: every text's number in its place (FE_ID), and for every text the longest of
/// its translations (FE_LONGEST, to see that the menus hold them).
pub const TABLES: [&str; 8] = ["ENGLISH", "FRENCH", "GERMAN", "ITALIAN", "SPANISH", "SWEDISH", "ID", "LONGEST"];
/// The Latin letters the Russian disc writes in place of Cyrillic ones.
const ALIKE: [(&str, &str); 2] = [("ABEKMHOPCTXaeopcx", "АВЕКМНОРСТХаеорсх"), ("Ee", "Ёё")];

#[derive(Clone, Debug)]
pub struct LangFile {
    head: Vec<u8>,
    hash_table: Vec<(i32, u32)>,
    id_table: Vec<(i32, u32)>,
    /// The prototype's tables leave the size of the texts 0: they run to the chunk's end.
    no_size: bool,
    pool: Vec<u8>,
    pub cyrillic: bool,
    pub texts: BTreeMap<i32, Vec<u8>>,
}
impl LangFile {
    pub fn read(buf: &[u8]) -> Res<LangFile> {
        if buf.len() < 108 || u32_at(buf, 0) != LANG_CHUNK {
            bail!("not a language file (chunk %08x)", buf.get(..4).map_or(0, |b| u32_at(b, 0)));
        }
        let size = |at| u32_at(buf, at) as usize;
        let table = |at: usize, n: usize| -> Res<Vec<(i32, u32)>> {
            let b = buf.get(at..at + 8 * n).ok_or_else(|| fault!("damaged file"))?;
            Ok(b.chunks_exact(8).map(|r| (i32_at(r, 0), u32_at(r, 4))).collect())
        };
        let (nh, ni) = (size(84), size(88));
        let (hash_table, id_table) = (table(108, nh)?, table(108 + 8 * nh, ni)?);
        let (p, no_size) = (108 + 8 * (nh + ni), size(92) == 0);
        let end = if no_size { 8 + size(4) } else { p + size(92) }.min(buf.len());
        let pool = buf.get(p..end).unwrap_or_default().to_vec();
        // most letters from 0xC0 up: Cyrillic (in the other languages the accented ones are a few in a hundred)
        let high = pool.iter().filter(|c| **c >= 0xC0).count();
        let letters = high + pool.iter().filter(|c| c.is_ascii_alphabetic()).count();
        let texts = id_table.iter().map(|&(i, off)| (i, till_nul(&pool, off as usize).to_vec())).collect();
        Ok(LangFile { head: buf[..108].to_vec(), hash_table, id_table, no_size, pool, cyrillic: letters > 1000 && high * 4 > letters, texts })
    }

    /// The file again: both tables pointing at the texts, laid out in the disc's order of the texts (not the ids'), so an
    /// unchanged file comes out byte for byte.
    pub fn build(&self) -> Vec<u8> {
        let mut order = self.id_table.clone();
        order.sort_by_key(|e| e.1);
        let (mut pool, mut at) = (Vec::with_capacity(self.pool.len()), FxHashMap::default());
        let mut moved = FxHashMap::default();
        for (k, &(i, off)) in order.iter().enumerate() {
            at.insert(i, pool.len() as u32);
            moved.insert(off, pool.len() as u32);
            pool.extend_from_slice(&self.texts[&i]);
            // what the disc has after the text up to the next one: its NUL, and a few strings no id points at
            let next = order.get(k + 1).map_or(self.pool.len(), |e| (e.1 as usize).min(self.pool.len()));
            let end = off as usize + till_nul(&self.pool, off as usize).len();
            if end < next {
                pool.extend_from_slice(&self.pool[end..next]);
            } else if k + 1 < order.len() {
                pool.push(0);
            }
        }
        let mut b = self.head.clone();
        for (o, v) in [(84, self.hash_table.len()), (88, self.id_table.len()), (92, if self.no_size { 0 } else { pool.len() })] {
            put_u32(&mut b, o, v as u32);
        }
        // the hash table in its own order (equal keys keep theirs), pointing at where each text went
        let hashes = self.hash_table.iter().map(|(k, o)| (*k, *moved.get(o).unwrap_or(o)));
        for (k, o) in hashes.chain(self.id_table.iter().map(|(i, _)| (*i, at[i]))) {
            b.extend(k.to_le_bytes());
            b.extend(o.to_le_bytes());
        }
        b.extend(pool);
        b.resize(b.len().next_multiple_of(4), 0);
        let size = b.len() as u32 - 8;
        put_u32(&mut b, 4, size);
        b
    }

    /// A text as it is shown.
    pub fn text(&self, id: i32) -> Option<String> {
        self.texts.get(&id).map(|b| to_text(b, self.cyrillic))
    }
}
fn till_nul(pool: &[u8], at: usize) -> &[u8] {
    pool.get(at..).unwrap_or_default().split(|c| *c == 0).next().unwrap_or_default()
}

/// Game bytes as a line for editing. cyrillic: a text of the Russian disc's table; in a word that has no Latin letter but the
/// look-alike ones, those are the Cyrillic letters they stand for.
pub fn to_text(b: &[u8], cyrillic: bool) -> String {
    let alike = |c: u8| ALIKE[0].0.find(c as char).map(|i| ALIKE[0].1.chars().nth(i).unwrap());
    let letter = |c: u8| c >= 0xC0 || c.is_ascii_alphabetic();
    let mixed = cyrillic && b.iter().any(|c| *c >= 0xC0);
    let mut out = String::with_capacity(b.len());
    for word in b.chunk_by(|a, b| letter(*a) == letter(*b)) {
        let ours = mixed && word.iter().all(|&c| c >= 0xC0 || alike(c).is_some());
        for &c in word {
            match c {
                b'\\' => out.push_str("\\\\"),
                0x80..=0x9F | 9 | 10 | 13 => out.push_str(&format!("\\x{c:02X}")),
                0xC0.. if cyrillic => out.push(char::from_u32(0x410 + c as u32 - 0xC0).unwrap()),
                _ => out.push(alike(c).filter(|_| ours).unwrap_or(c as char)),
            }
        }
    }
    out
}

/// And back; Err: a character the game's Latin-1 (or, cyrillic, the Russian disc's font) has not.
pub fn from_text(s: &str, cyrillic: bool) -> Result<Vec<u8>, char> {
    let s: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (Vec::with_capacity(s.len()), 0);
    while i < s.len() {
        let c = s[i];
        if c == '\\' && s.get(i + 1) == Some(&'\\') {
            out.push(b'\\');
            i += 2;
            continue;
        }
        if c == '\\' && matches!(s.get(i + 1), Some('x' | 'X')) {
            let hex: String = s[i + 2..].iter().take(2).collect();
            if let Ok(b) = u8::from_str_radix(&hex, 16) {
                out.push(b);
                i += 4;
                continue;
            }
        }
        let alike = |(l, r): &(&str, &str)| r.chars().position(|x| x == c).map(|k| l.as_bytes()[k]);
        out.push(match c as u32 {
            _ if cyrillic && ALIKE.iter().any(|a| alike(a).is_some()) => ALIKE.iter().find_map(alike).unwrap(),
            o @ 0x410..=0x44F if cyrillic => (0xC0 + o - 0x410) as u8,
            o if o > 0xFF || cyrillic && o >= 0xC0 => return Err(c),
            o => o as u8,
        });
        i += 1;
    }
    Ok(out)
}

pub fn lang_path(data: &Path, lang: &str) -> PathBuf {
    under(data, &format!("LANGUAGES/FE_{lang}.lang"))
}

/// The language files that are there, each with its name.
pub type Texts = Vec<(&'static str, LangFile)>;
pub fn load_all(data: &Path, tables: &[&'static str], read: fn(&Path) -> Res<stage::Bytes>) -> Res<Texts> {
    let there = tables.iter().map(|l| (*l, lang_path(data, l))).filter(|(_, p)| p.is_file());
    there.map(|(l, p)| Ok((l, LangFile::read(&read(&p)?)?))).collect()
}
pub fn of<'a>(files: &'a Texts, lang: &str) -> Option<&'a LangFile> {
    files.iter().find(|f| f.0 == lang).map(|f| &f.1)
}

/// One row an id: id, then the languages. UTF-8 with a BOM, so Excel opens it right. How many rows.
pub fn export_tsv(data: &Path, path: &Path) -> Res<usize> {
    let files = load_all(data, &TABLES, stage::read)?;
    let mut out = String::from("\u{feff}id");
    files.iter().for_each(|f| out.extend(["\t", f.0]));
    out.push('\n');
    let Some(first) = files.first() else { bail!("no texts in this game") };
    for i in first.1.texts.keys() {
        out.push_str(&i.to_string());
        for (_, f) in &files {
            let t = f.text(*i).unwrap_or_default();
            out.push('\t');
            out.push_str(&if t.contains('"') { format!("\"{}\"", t.replace('"', "\"\"")) } else { t });
        }
        out.push('\n');
    }
    fs::write(path, out)?;
    Ok(first.1.texts.len())
}

/// Texts to put in: language, then id and text.
pub type Table = Vec<(String, Vec<(i32, String)>)>;

/// The rows of a table with tabs between its fields; a field in quotes may hold tabs, new lines and doubled quotes.
fn tab_rows(s: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut it = s.chars().peekable();
    let mut fresh = true; // nothing of this field yet
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => field.push(it.next().unwrap()),
            '"' if quoted => quoted = false,
            _ if quoted => field.push(c),
            '"' if fresh => {
                quoted = true;
                fresh = false;
            }
            '\t' | '\n' => {
                row.push(std::mem::take(&mut field));
                fresh = true;
                if c == '\n' {
                    rows.push(std::mem::take(&mut row));
                }
            }
            '\r' if it.peek() == Some(&'\n') => {}
            _ => {
                field.push(c);
                fresh = false;
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}
/// A table in export_tsv's form.
pub fn read_tsv(path: &Path) -> Res<Table> {
    let b = fs::read(path)?;
    // (one saved in another encoding would put wrong letters into the game)
    let s = std::str::from_utf8(&b).map_err(|_| fault!("%s is not a table of texts", base_name(path)))?;
    let rows = tab_rows(s.trim_start_matches('\u{feff}'));
    let Some((head, rows)) = rows.split_first() else { bail!("%s: the table is empty", base_name(path)) };
    let mut out: Table = head.iter().skip(1).map(|h| (h.trim().to_uppercase(), Vec::new())).collect();
    for r in rows.iter().filter(|r| !r[0].trim().is_empty()) {
        let Ok(i) = r[0].trim().parse() else {
            bail!("%s: %s is not the number of a text", base_name(path), r[0].chars().take(20).collect::<String>())
        };
        out.iter_mut().zip(&r[1..]).for_each(|(l, v)| l.1.push((i, v.clone())));
    }
    Ok(out)
}

/// What the game puts its numbers and names in for: %[-+0#]*\d*(\.\d+)?[hl]?[a-zA-Z%]
fn places(b: &[u8]) -> Vec<&[u8]> {
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let run = |mut k: usize, f: fn(&u8) -> bool| {
            while b.get(k).is_some_and(f) {
                k += 1;
            }
            k
        };
        if b[i] == b'%' {
            let mut k = run(run(i + 1, |c| b"-+0#".contains(c)), u8::is_ascii_digit);
            if b.get(k) == Some(&b'.') && b.get(k + 1).is_some_and(u8::is_ascii_digit) {
                k = run(k + 1, u8::is_ascii_digit);
            }
            let end = |k: usize| b.get(k).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'%');
            if matches!(b.get(k), Some(b'h' | b'l')) && end(k + 1) {
                k += 1;
            }
            if end(k) {
                out.push(&b[i..=k]);
                i = k;
            }
        }
        i += 1;
    }
    out
}
/// The game copies texts into places of 128 bytes; a longer one of the disc has a larger.
const ROOM: usize = 127;

/// The bytes text `id` of a language may become, and what is wrong with it.
pub fn check(files: &Texts, lang: &str, id: i32, s: &str) -> (Option<Vec<u8>>, Option<Line>) {
    let Some(lf) = of(files, lang) else { return (None, None) };
    let b = match from_text(s, lf.cyrillic) {
        Ok(b) => b,
        Err(c) => return (None, Some(line!("%s %d: the game's letters have no %s; left as it was", lang, id, c.to_string()).bad())),
    };
    let all: Vec<&[u8]> = files.iter().map(|f| f.1.texts.get(&id).map_or(&[][..], |t| t)).collect();
    let holes = all.iter().map(|t| places(t)).fold(Vec::new(), |m, p| if p.len() > m.len() { p } else { m });
    let (mine, was) = (places(&b), places(&lf.texts[&id]));
    let words = |p: &[&[u8]]| latin1(&p.join(&b' '));
    if !holes.starts_with(&mine) && mine != was {
        let what = if holes.is_empty() { line!("nothing") } else { Line::plain(words(&holes)) };
        return (None, Some(line!("%s %d: the game puts %s in there, in that order; left as it was", lang, id, what).bad()));
    }
    let room = all.iter().map(|t| t.len()).fold(ROOM, usize::max);
    if b.len() > room {
        return (None, Some(line!("%s %d: %d letters, the game has room for %d; left as it was", lang, id, b.len(), room).bad()));
    }
    let left_out = (mine.len() < holes.len() && mine.len() < was.len())
        .then(|| line!("%s %d: %s is left out: the game will not show it", lang, id, words(&holes[mine.len()..])).bad());
    drop(mine);
    (Some(b.clone()), left_out)
}

/// Puts the table's texts into the language files; answers the changed languages and the report. A text the game could not
/// show is left as it was and said (a line that is bad), the others go in.
pub fn apply(files: &mut Texts, table: &Table) -> (Vec<&'static str>, Vec<Line>) {
    let (mut changed, mut lines) = (Vec::new(), Vec::new());
    for (lang, texts) in table {
        let Some(at) = files.iter().position(|f| f.0 == lang) else {
            lines.push(line!("%s: no such language file, skipped", lang).bad());
            continue;
        };
        for (i, s) in texts {
            let Some(was) = files[at].1.text(*i) else {
                lines.push(line!("%s %d: no such text id, skipped (new ids are not possible)", lang, *i).bad());
                continue;
            };
            if *s == was {
                continue; // as it is shown: nothing to change (a Russian text need not come back to the same bytes)
            }
            let (b, wrong) = check(files, lang, *i, s);
            lines.extend(wrong);
            if let Some(b) = b.filter(|b| *b != files[at].1.texts[i]) {
                let cut = |s: &str| s.chars().take(40).collect::<String>();
                lines.push(line!("%s %d: %s -> %s", lang, *i, cut(&was), cut(s)));
                files[at].1.texts.insert(*i, b);
                if !changed.contains(&files[at].0) {
                    changed.push(files[at].0);
                }
            }
        }
    }
    (changed, lines)
}

/// The port's language files (data/lang/<LANGUAGE>.txt): the texts it shows in place of the game's when the language is
/// loaded, and its own strings' translations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortTexts {
    pub over: BTreeMap<i32, String>,
    pub own: Vec<(String, String)>,
}
pub fn port_texts(data: &Path) -> BTreeMap<String, PortTexts> {
    let mut out = BTreeMap::new();
    for d in fs::read_dir(data.join("lang")).into_iter().flatten().flatten() {
        let name = d.file_name().to_string_lossy().to_uppercase();
        let (Some(name), Ok(b)) = (name.strip_suffix(".TXT"), fs::read(d.path())) else { continue };
        let mut t = PortTexts::default();
        for l in String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').lines().filter(|l| !l.starts_with([';', '@'])) {
            let Some((a, b)) = l.split_once('\t') else { continue };
            match a.strip_prefix('#') {
                Some(n) => drop(n.trim().parse().map(|n| t.over.insert(n, b.into()))),
                None => t.own.push((a.into(), b.into())),
            }
        }
        out.insert(name.to_string(), t);
    }
    // the Russian disc's own file stands for its English slot, and only there (pclang.cpp)
    if let Some(ru) = out.remove("RUSSIAN_DISC") {
        let p = lang_path(data, "ENGLISH");
        if p.is_file() && stage::read(&p).and_then(|b| LangFile::read(&b)).is_ok_and(|f| f.cyrillic) {
            out.insert("ENGLISH".into(), ru);
        }
    }
    out
}
