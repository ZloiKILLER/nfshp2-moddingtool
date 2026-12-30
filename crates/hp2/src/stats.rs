//! A car's characteristics as the menus show them, and the few physics numbers that make them.
//!
//! The car select screen's name and specs come from the game's CarLanguageInfo table in the ELF (SLUS_203.62, 0x30d578, 50
//! rows of 28 bytes: s32 car type, then the text ids of 0-60, top speed mph, top speed km/h, BHP, full name, short name).
//! The ids are texts of the language files, so changing them is changing texts (all six languages at once here). A car type
//! without a row of its own (the HP versions, traffic) shows the first row's. The physics side is physics' fields, with two
//! multipliers on top: power (the torque curve) and grip (the tyres' friction).

use std::collections::BTreeMap;
use std::path::Path;

use crate::car::CarType;
use crate::chunk::*;
use crate::history::under;
use crate::physics::{self, Changes, Values};
use crate::stage::{self, Bytes};
use crate::text::{self, LANGUAGES, Texts};
use crate::{Line, Res, assets, fault};

pub const ELF: &str = "SLUS_203.62";
const LANG_INFO: u32 = 0x30D578;
const ROWS: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Spec {
    ZeroToSixty,
    TopMph,
    TopKph,
    Bhp,
    FullName,
    ShortName,
}
impl Spec {
    pub const ALL: [Spec; 6] = [Spec::ZeroToSixty, Spec::TopMph, Spec::TopKph, Spec::Bhp, Spec::FullName, Spec::ShortName];
    pub fn title(self) -> &'static str {
        ["0-60 mph (s)", "Top speed (mph)", "Top speed (km/h)", "Power (BHP)", "Full name", "Short name"][self as usize]
    }
}

/// The disc a game was made from is the prototype of 7 March 2002 (A0.98): data\disc.txt says so.
pub fn is_alpha(data: &Path) -> bool {
    std::fs::read(data.join("disc.txt")).is_ok_and(|b| String::from_utf8_lossy(&b).contains("A0.98 prototype"))
}

/// Where an address of the program is in its file.
pub fn elf_offset(elf: &[u8], at: u32) -> Option<usize> {
    let (table, size, n) = (u32_at(elf.get(..52)?, 0x1C) as usize, u16_at(elf, 0x2A) as usize, u16_at(elf, 0x2C) as usize);
    (0..n).find_map(|i| {
        let h = elf.get(table + i * size..table + i * size + 24)?;
        let (kind, off, from, len) = (u32_at(h, 0), u32_at(h, 4), u32_at(h, 8), u32_at(h, 16));
        (kind == 1 && at >= from && at - from < len).then(|| (off + at - from) as usize)
    })
}

/// Text ids by car type, in Spec's order; type -1 is the fallback row. The prototype has no such table: its records carry
/// the car's name (PrettyName) and the menus no specs, so none.
pub type Rows = BTreeMap<i32, [i32; 6]>;
pub fn spec_rows(data: &Path) -> Res<Rows> {
    let p = data.join(ELF);
    if is_alpha(data) || !p.is_file() {
        return Ok(Rows::new());
    }
    let elf = stage::read(&p)?;
    let Some(t) = elf_offset(&elf, LANG_INFO).and_then(|o| elf.get(o..o + 28 * ROWS)) else { return Ok(Rows::new()) };
    let row = |r: &[u8]| (i32_at(r, 0), std::array::from_fn(|k| i32_at(r, 4 + 4 * k)));
    let rows: Vec<(i32, [i32; 6])> = t.chunks_exact(28).map(row).collect();
    // another link of the program (a disc of another region opened as it is) has something else there: no specs
    if !rows.iter().all(|(t, ids)| (-1..64).contains(t) && ids.iter().all(|i| (0..0x10000).contains(i))) {
        return Ok(Rows::new());
    }
    Ok(rows.into_iter().rev().collect()) // the first of a type's rows
}

pub struct Stats {
    pub texts: Texts,
    pub rows: Rows,
    pub globalb: Bytes,
    pub records: Vec<CarType>,
}
impl Stats {
    /// read: stage::read, or stage::original for the characteristics as the original has them.
    pub fn load(data: &Path, read: fn(&Path) -> Res<Bytes>) -> Res<Stats> {
        let globalb = read(&under(data, assets::GLOBALB))?;
        let records = physics::records(&globalb)?;
        Ok(Stats { texts: text::load_all(data, &LANGUAGES, read)?, rows: spec_rows(data)?, globalb, records })
    }
    pub fn record(&self, car: &str) -> Res<&CarType> {
        self.records.iter().find(|r| r.name() == car).ok_or_else(|| fault!("%s: no such car type, skipped", car))
    }
    /// The text ids of a car type, and whether the row is its own.
    pub fn row_of(&self, r: &CarType) -> Option<(&[i32; 6], bool)> {
        self.rows.get(&r.number()).map(|ids| (ids, true)).or_else(|| Some((self.rows.get(&-1)?, false)))
    }
    /// What the menus say of a car type, in Spec's order, and whether that is its own.
    pub fn said(&self, r: &CarType, lang: &str) -> ([String; 6], bool) {
        let mut out: [String; 6] = Default::default();
        match self.row_of(r) {
            Some((ids, own)) => {
                let f = text::of(&self.texts, lang);
                (ids.map(|i| f.and_then(|f| f.text(i)).unwrap_or_default()), own)
            }
            None => {
                // the prototype: the name from its record, as its menus show it, and no specs
                out[Spec::FullName as usize] = r.pretty_name();
                (out, false)
            }
        }
    }
    /// Other car types showing the same texts (by the fallback, or a shared row).
    pub fn shared_with(&self, r: &CarType) -> Vec<String> {
        let ids = self.row_of(r).map(|x| x.0);
        self.records.iter().filter(|o| o.name() != r.name() && self.row_of(o).map(|x| x.0) == ids).map(|o| o.name()).collect()
    }
    /// The changed physics of a car type: the values, with the power and the grip multiplied on top.
    pub fn with_power_and_grip(r: &CarType, values: &[(String, String)], power: f64, grip: f64) -> Changes {
        let (now, mut out) = (Values::read(&r.raw), values.to_vec());
        let mut times = |name: String, k: f64| {
            let v = crate::line::repr(now.get(&name) * k);
            match out.iter_mut().find(|o| o.0 == name) {
                Some(o) => o.1 = v,
                None => out.push((name, v)),
            }
        };
        if (power - 1.0).abs() > 1e-9 {
            (0..9).for_each(|k| times(format!("Torque{k}"), power));
        }
        if (grip - 1.0).abs() > 1e-9 {
            for end in ["Front", "Rear"] {
                ["StaticFriction", "DynamicFriction"].iter().for_each(|f| times(format!("Tire{end}.{f}"), grip));
            }
        }
        vec![(r.name(), out)]
    }
}

/// Puts a car's menu texts into every language's file; answers the changed languages.
pub fn set_texts(texts: &mut Texts, ids: &[i32; 6], values: &[(Spec, String)]) -> Res<Vec<&'static str>> {
    let mut changed = Vec::new();
    for (key, s) in values {
        let id = ids[*key as usize];
        for (lang, f) in texts.iter_mut() {
            let b = text::from_text(s, f.cyrillic).map_err(|c| fault!("%s: the game's font has no %s", s, c.to_string()))?;
            if let Some(t) = f.texts.get_mut(&id).filter(|t| **t != b) {
                *t = b;
                if !changed.contains(lang) {
                    changed.push(*lang);
                }
            }
        }
    }
    Ok(changed)
}

/// Lines of a report that say something is wrong.
pub fn bad(lines: &[Line]) -> Vec<&Line> {
    lines.iter().filter(|l| l.bad).collect()
}
