//! The names people know the game's things by: a car's from the menus' texts, a track's from the game's table of tracks. The
//! game's own names (BMWM5, TRACKB34) are its files'.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use rustc_hash::FxHashMap;
use sha1::{Digest, Sha1};

use crate::assets::{CAR_TEXTURES, GLOBALB, car_folders};
use crate::car::{self, CarType};
use crate::chunk::*;
use crate::history::{rel_to, under};
use crate::stage::{self, Bytes};
use crate::stats::{self, Spec, Stats};
use crate::text::{self, LANGUAGES, LangFile};
use crate::{colour, Line, Res, extra, line, tex, track};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Group {
    Race,
    Police,
    Traffic,
}
/// The traffic has no names in the game.
const TRAFFIC: [(&str, &str); 15] = [
    ("4DR_SEDAN", "Sedan"), ("4DR_SEDAN02", "Sedan 2"), ("AMBULANCE", "Ambulance"), ("BUS", "Bus"), ("COUPE", "Coupe"),
    ("FIRETRUCK", "Fire engine"), ("HATCHBACK", "Hatchback"), ("HATCHBACK02", "Hatchback 2"), ("MINIVAN", "Minivan"),
    ("PANELVAN", "Panel van"), ("PARCELVAN", "Parcel van"), ("PICKUP", "Pickup"), ("SUV", "SUV"), ("TAXI", "Taxi"), ("TAXI02", "Taxi 2"),
];
/// GLOBALB: TrackInfo[], the first is track 1.
const TRACK_TABLE: u32 = 0x34201;
const TRACK_SIZE: usize = 164;
/// After Name (32), Location (32) and flags: the light, then its name's text.
const LIGHT: usize = 68;

#[derive(Clone, Debug, PartialEq)]
pub struct Car {
    pub folder: String,
    pub name: Line,
    pub short: Line,
    pub group: Group,
    /// Its car types' names: its own first, then its HP version's.
    pub types: Vec<String>,
    /// It has names of its own in the menus.
    pub own: bool,
}

fn group(folder: &str, ctype: Option<&CarType>) -> Group {
    let up = folder.to_uppercase();
    // (the police cars' folders end in COP, but for this one)
    if up.ends_with("COP") || up == "CROWNVIC" {
        Group::Police
    } else if TRAFFIC.iter().any(|t| t.0 == up) || ctype.is_some_and(CarType::traffic) {
        Group::Traffic
    } else {
        Group::Race
    }
}

/// Every car, by group and name.
pub fn cars(data: &Path, stats: Option<&Stats>) -> Vec<Car> {
    let mut out: Vec<Car> = car_folders(data)
        .into_iter()
        .map(|f| {
            let ct = stats.and_then(|s| car::car_type(&s.records, &f));
            let (mut name, mut short, mut own) = (String::new(), String::new(), false);
            if let (Some(s), Some(ct)) = (stats, ct) {
                let (texts, mine) = s.said(ct, "ENGLISH");
                own = mine;
                if own || s.rows.is_empty() {
                    name = texts[Spec::FullName as usize].clone();
                    short = texts[Spec::ShortName as usize].clone();
                }
            }
            let up = f.to_uppercase();
            let name = match TRAFFIC.iter().find(|t| t.0 == up) {
                _ if !name.is_empty() => Line::plain(name),
                Some(t) => t.1.into(),
                None => Line::plain(&f),
            };
            let mut types: Vec<String> = stats.map_or(Vec::new(), |s| car::types_of(&s.records, &f).iter().map(|r| r.name()).collect());
            if types.is_empty() {
                types.extend(ct.map(CarType::name));
            }
            let short = if short.is_empty() { name.clone() } else { Line::plain(short) };
            Car { group: group(&f, ct), folder: f, name, short, types, own }
        })
        .collect();
    out.sort_by_cached_key(|c| (c.group, c.name.to_string().to_lowercase()));
    out
}

/// The car of `folders` (in capitals) a picture is of, by its name.
pub fn owner<'a>(picture: &str, folders: impl IntoIterator<Item = &'a String>) -> Option<&'a String> {
    let up = picture.to_uppercase();
    folders.into_iter().filter(|f| up.strip_prefix(&f[..]).is_some_and(|r| r.starts_with('_'))).max_by_key(|f| f.len())
}

/// The sizes and bytes of each car's pictures in a pack, as one hash.
fn signs<'a>(buf: &[u8], folders: &'a [String]) -> FxHashMap<&'a String, Vec<u8>> {
    let ts = tex::read_textures(buf);
    let by_hash: FxHashMap<u32, &tex::Texture> = ts.iter().map(|t| (t.hash, t)).collect();
    let mut out: FxHashMap<&String, Sha1> = FxHashMap::default();
    for t in &ts {
        let Some(car) = owner(&t.name, folders) else { continue };
        let src = by_hash.get(&t.parent).filter(|_| t.parent != 0).unwrap_or(&t);
        let h = out.entry(car).or_default();
        h.update(format!("{} {} {} {}", t.name.to_uppercase(), src.width, src.height, src.bpp));
        let (image, palette) = src.raw(buf);
        h.update(image);
        h.update(palette);
    }
    out.into_iter().map(|(c, h)| (c, h.finalize().to_vec())).collect()
}

/// What of a car can differ from the original's.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum What {
    Model,
    Pictures,
    Physics,
    Menus,
}

/// {car folder: what of it is not the original's}, for the ones that differ.
pub fn changed(data: &Path, all: &[Car]) -> Res<BTreeMap<String, BTreeSet<What>>> {
    let mut out: BTreeMap<String, BTreeSet<What>> = BTreeMap::new();
    // now and the original of a file that may differ
    let both = |p: &Path| -> Res<Option<(Bytes, Bytes)>> {
        if !stage::changed(p) || !stage::exists(p) {
            return Ok(None);
        }
        let (now, was) = (stage::read(p)?, stage::original(p)?);
        Ok((now != was).then_some((now, was)))
    };
    let mut say = |folder: &str, what: What| _ = out.entry(folder.into()).or_default().insert(what);
    for c in all {
        if both(&under(data, &format!("CARS/{}/GEOMETRY.geo", c.folder)))?.is_some() {
            say(&c.folder, What::Model);
        }
    }
    if let Some((now, was)) = both(&under(data, CAR_TEXTURES))? {
        let ups: Vec<String> = all.iter().map(|c| c.folder.to_uppercase()).collect();
        let (now, was) = (signs(&now, &ups), signs(&was, &ups));
        all.iter().zip(&ups).filter(|(_, u)| now.get(u) != was.get(u)).for_each(|(c, _)| say(&c.folder, What::Pictures));
    }
    let port = extra::of(data);
    for c in &port.colours {
        if !port.back(data, c)?.is_empty() {
            all.iter().filter(|a| a.folder.eq_ignore_ascii_case(&c.model)).for_each(|a| say(&a.folder, What::Pictures));
        }
    }
    let globalb = under(data, GLOBALB);
    if let Some((now, was)) = both(&globalb)? {
        // (the numbers of its colours in a car type's record are no physics)
        let by_name = |b: &[u8]| -> Res<FxHashMap<String, Vec<u8>>> {
            Ok(car::records(b)?.into_iter().map(|r| (r.name(), [&r.raw[..229], &r.raw[230..1348], &r.raw[1358..]].concat())).collect())
        };
        let (rec_now, rec_was) = (by_name(&now)?, by_name(&was)?);
        all.iter().filter(|c| c.types.iter().any(|t| rec_now.get(t) != rec_was.get(t))).for_each(|c| say(&c.folder, What::Physics));
        let (now, was) = (colour::signs(&now)?, colour::signs(&was)?);
        all.iter().filter(|c| c.types.iter().any(|t| now.get(t) != was.get(t))).for_each(|c| say(&c.folder, What::Pictures));
    }
    let rows = stats::spec_rows(data)?;
    let mut diff = BTreeSet::new();
    for lang in LANGUAGES.iter().filter(|_| !rows.is_empty()) {
        if let Some((now, was)) = both(&text::lang_path(data, lang))? {
            let (now, was) = (LangFile::read(&now)?.texts, LangFile::read(&was)?.texts);
            diff.extend(now.iter().filter(|(i, t)| was.get(i) != Some(t)).map(|(i, _)| *i));
        }
    }
    if !diff.is_empty() {
        let records = car::records(&stage::read(&globalb)?)?;
        let number = |t: &String| records.iter().rfind(|r| r.name() == *t).map(CarType::number);
        let hit = |t: &String| number(t).and_then(|n| rows.get(&n)).is_some_and(|ids| ids.iter().any(|i| diff.contains(i)));
        all.iter().filter(|c| c.types.iter().any(hit)).for_each(|c| say(&c.folder, What::Menus));
    }
    Ok(out)
}
/// The page of My changes a file belongs to is asked by its name under data, in capitals.
pub fn rel_upper(path: &Path, data: &Path) -> String {
    rel_to(path, data).to_uppercase()
}

/// {TRACKB34: its name in the menus, with the light it is driven in when that is all that tells two apart}.
pub fn tracks(data: &Path) -> BTreeMap<String, Line> {
    let mut out: BTreeMap<String, Line> = track::track_files(data).into_iter().map(|(n, _)| (n.clone(), line!("Track %s", &n[6..]))).collect();
    let more = || -> Res<Vec<(String, Line)>> {
        let gb = stage::read(&under(data, GLOBALB))?;
        let texts = LangFile::read(&stage::read(&text::lang_path(data, "ENGLISH"))?)?;
        let table = all_chunks(&gb)?.into_iter().find(|c| c.id == TRACK_TABLE);
        let mut names = Vec::new();
        for (n, r) in table.iter().flat_map(|c| gb[c.body()..c.end()].chunks_exact(TRACK_SIZE)).enumerate() {
            let inner = name_at(r, 0, 32);
            if inner.is_empty() {
                continue;
            }
            let light = i32_at(r, LIGHT);
            let said = texts.text(i32_at(r, LIGHT + 4)).filter(|t| !t.is_empty());
            let name = said.unwrap_or_else(|| inner.rsplit_once(" T").map_or(&inner[..], |x| x.0).into());
            let word = inner.split_whitespace().find_map(|w| match w {
                "Sunrise" => Some("%s (sunrise)"),
                "Dawn" => Some("%s (dawn)"),
                _ => None,
            });
            let f = match light {
                0 => "%s",
                _ if word.is_some() => word.unwrap(),
                1 => "%s (overcast)",
                2 | 4 => "%s (sunset)",
                _ => "%s",
            };
            names.push((format!("TRACKB{}", n + 1), line!(f, name)));
        }
        Ok(names)
    };
    out.extend(more().unwrap_or_default());
    out
}
