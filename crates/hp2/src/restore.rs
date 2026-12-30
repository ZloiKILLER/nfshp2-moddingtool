//! A car put back as the game's originals have it, without touching the other cars.
//!
//! Its GEOMETRY.geo, its skins and lamps in CARS/TEXTURES.tex, its car types' records, colours and plate in GLOBALB, its
//! texts and pictures in the menus. CARS/TEXTURES.tex, GLOBALB and the menus' files are shared by every car, so the car's own
//! parts are put into the files as they are now, byte for byte where they still have the original's shape.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rustc_hash::FxHashMap;

use crate::assets::{self, CAR_TEXTURES, GLOBALB};
use crate::car::{self, CarType};
use crate::chunk::*;
use crate::colour;
use crate::history::{orig, under};
use crate::physics::Values;
use crate::stage::{self, Bytes, Files};
use crate::stats::Stats;
use crate::tex::{self, Texture};
use crate::text::{self, LangFile};
use crate::{Line, Res, extra, line, screens};

pub const FRONTB: &str = "FRONTEND/FRONTB.BUN";
/// GLOBALB: 64-byte records {car type's index, skin number, name[32], paint, material, swatch, ...} (GetSkinInfo 0x188180).
pub(crate) const SKIN_INFO: u32 = 0x34601;
pub const LAMPS: [&str; 2] = ["HEADLIGHT", "BRAKELIGHT"];
pub const OWN_KINDS: [&str; 3] = ["SKIN", LAMPS[0], LAMPS[1]];

/// The file's original, when it has one apart.
pub(crate) fn original(p: &Path) -> Res<Option<Bytes>> {
    let o = orig(p);
    if stage::exists(&o) { stage::read(&o).map(Some) } else { Ok(None) }
}
/// The file as the disc has it: its original, or itself when nothing changed it.
pub(crate) fn source(p: &Path) -> Res<Bytes> {
    original(p)?.map_or_else(|| stage::read(p), Ok)
}

/// What of the car differs from the originals: the files' new bytes.
pub fn restore_car(data: &Path, car: &str, log: &mut dyn FnMut(Line)) -> Res<Files> {
    let car = car.to_uppercase();
    let mut out = Files::new();
    let geo = assets::car_file(data, &car)?;
    if let Some(o) = original(&geo)?.filter(|o| stage::read(&geo).is_ok_and(|now| now != *o)) {
        out.push((geo, o.to_vec()));
    }
    let pack = under(data, CAR_TEXTURES);
    if let Some(was) = original(&pack)? {
        let mut buf = stage::read(&pack)?.to_vec();
        if own_pictures_back(&mut buf, &was, &car, &OWN_KINDS, log)? {
            out.push((pack, or_original(buf, &was)));
        }
    }
    let mut cars = vec![car.clone()];
    if assets::car_type_of(data, &car)?.is_some() {
        let path = under(data, GLOBALB);
        if let Some(was) = original(&path)? {
            let now = stage::read(&path)?;
            cars.extend(spoilt_namesake(data, &car, &now, &was, log)?);
            let added = colour::added(&now)?.len();
            let mut new = colour::without(&now, &car)?;
            if new != **now {
                log(line!("%s: %d added colours taken away", &car, added - colour::added(&new)?.len()));
            }
            for c in &cars {
                skins_back(&mut new, &was, c)?;
                records_back(&mut new, &was, c)?;
            }
            new = colour::tidy(&new)?;
            if plate_back(&mut new, &was, &car)? {
                log(line!("%s: number plate back to the game's own", &car));
            }
            if new != **now {
                out.push((path, new));
            }
        }
    }
    out.extend(menus_back(data, &cars, log)?);
    let port = extra::of(data);
    for c in port.of_model(&car) {
        out.extend(port.back(data, c)?);
    }
    Ok(out)
}

// ---- pictures --------------------------------------------------------------------------------------------------------------

/// The texture `now` of buf made to look as the original's t: byte for byte when it is still of that shape, else its picture
/// drawn at the size it has. Answers whether anything changed.
pub(crate) fn picture_back(buf: &mut [u8], now: &Texture, t: &Texture, was: &[u8]) -> Res<bool> {
    if now.same_shape(t) {
        return Ok(now.take_bytes(buf, t, was));
    }
    let Some(mut p) = tex::shown(t, was, 0) else { return Ok(false) };
    if (p.w, p.h) != (now.width, now.height) {
        p = p.scaled(now.width, now.height);
    }
    Ok(tex::encode_into(buf, now, &p, false)? != "unchanged")
}

/// A picture of the car of one of these kinds.
fn is_own(t: &Texture, car: &str, kinds: &[&str]) -> bool {
    t.name.to_uppercase().strip_prefix(car).and_then(|r| r.strip_prefix('_')).is_some_and(|r| kinds.iter().any(|k| r.starts_with(k)))
}

/// The shared pack with nothing shared between the pictures a conversion of the car draws (its skins and lamps) and any other.
/// The disc saves room by textures that show another's pixels: ELISE_HEADLIGHT the BMWZ8's, BMWZ8_SKIN6 its own SKIN4's, all
/// the Murcielago's lamps its cop version's. Each such texture, the car's or one that shows the car's, gets pixels of its own;
/// the other cars' look as they do on the disc.
pub fn unshare(buf: &mut Vec<u8>, was: Option<&[u8]>, car: &str, log: &mut dyn FnMut(Line)) -> Res<()> {
    let all = tex::read_textures(buf);
    let mine: BTreeSet<u32> = all.iter().filter(|t| is_own(t, car, &OWN_KINDS)).map(|t| t.hash).collect();
    let shares = |t: &Texture| t.parent != 0 && t.palette_size != 0 && (mine.contains(&t.hash) || mine.contains(&t.parent));
    let todo: Vec<Texture> = all.into_iter().filter(shares).collect();
    if todo.is_empty() {
        return Ok(());
    }
    tex::own_pixels(buf, &todo)?;
    let others: BTreeSet<u32> = todo.iter().map(|t| t.hash).filter(|h| !mine.contains(h)).collect();
    if let Some(was) = was.filter(|_| !others.is_empty()) {
        // an earlier version of the tool changed the pixels under them
        let now: FxHashMap<u32, Texture> = tex::read_textures(buf).into_iter().map(|t| (t.hash, t)).collect();
        for t in tex::read_textures(was).iter().filter(|t| others.contains(&t.hash)) {
            picture_back(buf, &now[&t.hash], t, was)?;
        }
    }
    if todo.len() > others.len() {
        log(line!("%d of %s's pictures showed another's: they have pixels of their own now", todo.len() - others.len(), car));
    }
    if !others.is_empty() {
        log(line!("%d pictures of other cars showed %s's: they have pixels of their own now and look as they did", others.len(), car));
    }
    Ok(())
}

/// One skin of the car as the original pack has it.
pub(crate) fn skin_back(buf: &mut Vec<u8>, was: &[u8], car: &str, number: i32) -> Res<bool> {
    let car = car.to_uppercase();
    let names = [format!("{car}_SKIN{number}"), format!("{car}_SKIN{number}B")];
    let old = tex::read_textures(was).into_iter().filter(|t| names.contains(&t.name.to_uppercase())).collect();
    let back = pictures_back(buf, was, old)?;
    if !back.is_empty() {
        *buf = or_original(std::mem::take(buf), was);
    }
    Ok(!back.is_empty())
}
/// The car's pictures of these kinds as the original pack has them; the other cars' are not touched.
pub fn own_pictures_back(buf: &mut Vec<u8>, was: &[u8], car: &str, kinds: &[&str], log: &mut dyn FnMut(Line)) -> Res<bool> {
    let back = pictures_back(buf, was, tex::read_textures(was).into_iter().filter(|t| is_own(t, car, kinds)).collect())?;
    if !back.is_empty() {
        log(line!("put back as the game has them: %s", back.join(", ")));
    }
    Ok(!back.is_empty())
}
/// Pictures of the original pack put back into buf. Answers the names of those that were others.
fn pictures_back(buf: &mut Vec<u8>, was: &[u8], old: Vec<Texture>) -> Res<Vec<String>> {
    let read = |buf: &[u8]| -> FxHashMap<u32, Texture> { tex::read_textures(buf).into_iter().map(|t| (t.hash, t)).collect() };
    let mut now = read(buf);
    // one that still shows another's pixels, and those were changed: it needs its own first
    let lent = |t: &Texture| now.get(&t.hash).filter(|n| n.parent != 0 && tex::shown(t, was, 0) != tex::shown(n, buf, 0)).cloned();
    let lent: Vec<Texture> = old.iter().filter_map(lent).collect();
    if !lent.is_empty() {
        tex::own_pixels(buf, &lent)?;
        now = read(buf);
    }
    // one that was given another size: the original's again, before its pixels
    for t in &old {
        let Some(n) = now.get(&t.hash).filter(|n| n.parent == 0 && t.parent == 0) else { continue };
        if (n.width, n.height, n.bpp) != (t.width, t.height, t.bpp) {
            tex::resize(buf, &n.clone(), t.width, t.height, t.bpp)?;
            now = read(buf);
        }
    }
    let mut back = Vec::new();
    for t in &old {
        if let Some(n) = now.get(&t.hash).filter(|n| n.parent == 0) && picture_back(buf, n, t, was)? {
            back.push(n.name.clone());
        }
    }
    // what shows their pixels got its palette with them
    let ids: Vec<u32> = old.iter().map(|t| t.hash).collect();
    for t in tex::read_textures(was).iter().filter(|t| t.palette_size != 0 && ids.contains(&t.parent)) {
        let Some(n) = now.get(&t.hash).filter(|n| n.parent == t.parent && n.palette_size == t.palette_size) else { continue };
        let at = n.palette_place();
        buf[at].copy_from_slice(t.raw(was).1);
    }
    Ok(back)
}

/// The original's bytes when every texture of buf looks as the original's (a picture that had another size and went back, or one
/// that got pixels of its own, leaves its old room in the file), otherwise buf.
fn or_original(buf: Vec<u8>, was: &[u8]) -> Vec<u8> {
    let (a, b) = (tex::read_textures(&buf), tex::read_textures(was));
    let kind = |t: &Texture| (t.name.clone(), t.hash, t.width, t.height, t.bpp, t.image_size, t.palette_size);
    fn image<'a>(t: &Texture, all: &[Texture], b: &'a [u8]) -> Option<&'a [u8]> {
        let of = if t.parent == 0 { Some(t) } else { all.iter().rfind(|p| p.hash == t.parent) };
        of.map(|t| t.raw(b).0)
    }
    let same = |(t, o): (&Texture, &Texture)| kind(t) == kind(o) && t.raw(&buf).1 == o.raw(was).1 && image(t, &a, &buf) == image(o, &b, was);
    if a.len() == b.len() && a.iter().zip(&b).all(same) { was.to_vec() } else { buf }
}

// ---- GLOBALB ---------------------------------------------------------------------------------------------------------------

fn indices_of(records: &[CarType], car: &str) -> BTreeMap<i32, String> {
    let mine: Vec<usize> = car::types_of(records, car).iter().map(|r| r.at).collect();
    records.iter().enumerate().filter(|(_, r)| mine.contains(&r.at)).map(|(i, r)| (i as i32, r.name())).collect()
}
/// The places of SkinInfo's records.
pub(crate) fn skin_info(b: &[u8]) -> Res<Vec<usize>> {
    let c = all_chunks(b)?.into_iter().find(|c| c.id == SKIN_INFO);
    Ok(c.iter().flat_map(|c| (0..c.size / 64).map(|i| c.body() + 64 * i)).collect())
}
/// Those of a car's types: (type's index, skin number) and the record's place.
pub(crate) fn skin_records(b: &[u8], car: &str) -> Res<BTreeMap<(i32, i32), usize>> {
    let types = indices_of(&car::records(b)?, car);
    let key = |r: usize| (i32_at(b, r), i32_at(b, r + 4));
    Ok(skin_info(b)?.into_iter().filter(|r| types.contains_key(&key(*r).0)).map(|r| (key(r), r)).collect())
}
/// The car select's colour swatches of the car's types.
pub fn skins_back(b: &mut [u8], was: &[u8], car: &str) -> Res<()> {
    let (now, old) = (skin_records(b, car)?, skin_records(was, car)?);
    now.iter().filter_map(|(k, r)| Some((*r, *old.get(k)?))).for_each(|(r, o)| b[r..r + 64].copy_from_slice(&was[o..o + 64]));
    Ok(())
}
/// The records of one skin of the car's types.
pub(crate) fn label_back(b: &mut [u8], was: &[u8], car: &str, number: i32) -> Res<()> {
    let (now, old) = (skin_records(b, car)?, skin_records(was, car)?);
    let of = now.iter().filter(|(k, _)| k.1 == number).filter_map(|(k, r)| Some((*r, *old.get(k)?)));
    of.for_each(|(r, o)| b[r..r + 64].copy_from_slice(&was[o..o + 64]));
    Ok(())
}
/// The records of the car's types, whole.
fn records_back(b: &mut [u8], was: &[u8], car: &str) -> Res<()> {
    let old: FxHashMap<String, Vec<u8>> = car::records(was)?.into_iter().map(|r| (r.name(), r.raw)).collect();
    for r in car::types_of(&car::records(b)?, car) {
        if let Some(raw) = old.get(&r.name()).filter(|o| **o != r.raw) {
            let raw = r.pack(raw);
            b[r.at..r.at + raw.len()].copy_from_slice(&raw);
        }
    }
    Ok(())
}
/// What a conversion changed in the car's records (`made` against `before`, word by word) put into b.
pub(crate) fn record_over(b: &mut [u8], made: &[u8], before: &[u8], car: &str) -> Res<()> {
    let of = |b: &[u8]| -> Res<FxHashMap<String, Vec<u8>>> { Ok(car::records(b)?.into_iter().map(|r| (r.name(), r.raw)).collect()) };
    let (new, was) = (of(made)?, of(before)?);
    for r in car::types_of(&car::records(b)?, car) {
        let (Some(new), Some(was)) = (new.get(&r.name()), was.get(&r.name())) else { continue };
        let mut raw = r.raw.clone();
        for ((to, new), was) in raw.chunks_mut(4).zip(new.chunks(4)).zip(was.chunks(4)) {
            if new != was {
                to.copy_from_slice(new);
            }
        }
        let raw = r.pack(&raw);
        b[r.at..r.at + raw.len()].copy_from_slice(&raw);
    }
    Ok(())
}
/// <CAR>_LICENSE_PLATE.
pub fn plate_back(b: &mut Vec<u8>, was: &[u8], car: &str) -> Res<bool> {
    let name = format!("{car}_LICENSE_PLATE");
    let find = |b: &[u8]| tex::read_textures(b).into_iter().find(|t| t.name.eq_ignore_ascii_case(&name) && t.parent == 0);
    let (Some(o), Some(t)) = (find(was), find(b)) else { return Ok(false) };
    if t.same_shape(&o) {
        return Ok(t.take_bytes(b, &o, was));
    }
    let Some(p) = tex::decode(&o, was) else { return Ok(false) };
    let all = tex::read_textures(b);
    Ok(tex::replace(b, &t, &p, None, &all)?.changed)
}

/// The car an earlier version of the tool changed with this one: it took <CAR>HP for the car's HP version by its name, and
/// SPIDERHP is the CHALLENGE (its own model): the Challenge got the donor's wheels, physics, sound, name and colours. Told by
/// its wheels: the car's to the last digit, and not the original's.
fn spoilt_namesake(data: &Path, car: &str, now: &[u8], was: &[u8], log: &mut dyn FnMut(Line)) -> Res<Option<String>> {
    let hp = format!("{car}HP");
    let (recs, old) = (crate::physics::records(now)?, crate::physics::records(was)?);
    let named = |rs: &[CarType], n: &str| rs.iter().find(|r| r.name().eq_ignore_ascii_case(n)).cloned();
    let (Some(own), Some(r), Some(before)) = (named(&recs, car), named(&recs, &hp), named(&old, &hp)) else { return Ok(None) };
    if r.base_model().is_empty() || r.base_model().eq_ignore_ascii_case(&own.base_model()) {
        return Ok(None);
    }
    let wheels = |c: &CarType| -> Vec<f64> {
        crate::physics::FIELDS.iter().zip(Values::read(&c.raw).0).filter(|(f, _)| f.name.starts_with("Wheel")).map(|(_, v)| v).collect()
    };
    if wheels(&r) != wheels(&own) || wheels(&r) == wheels(&before) {
        return Ok(None);
    }
    let other = r.base_model().to_uppercase();
    let geo = assets::car_file(data, &other)?;
    if original(&geo)?.is_some_and(|o| stage::read(&geo).is_ok_and(|n| n != o)) {
        log(line!("%s: an earlier version of this tool gave it %s's wheels, physics and sound; it is a converted car itself: convert it again", other, car));
        return Ok(None);
    }
    log(line!("%s: an earlier version of this tool changed it with %s; it goes back to the game's own", &other, car));
    Ok(Some(other))
}

/// The car spoilt_namesake() finds put back in GLOBALB; the menus' files with its name put back.
pub(crate) fn namesake_back(data: &Path, car: &str, b: &mut [u8], log: &mut dyn FnMut(Line)) -> Res<Files> {
    let Some(was) = original(&under(data, GLOBALB))? else { return Ok(Files::new()) };
    let Some(other) = spoilt_namesake(data, car, b, &was, log)? else { return Ok(Files::new()) };
    skins_back(b, &was, &other)?;
    records_back(b, &was, &other)?;
    menus_back(data, &[other], log)
}

// ---- the menus -------------------------------------------------------------------------------------------------------------

/// A car's types, as the menus' pictures are named by them.
pub fn type_names(data: &Path, car: &str) -> Res<Vec<String>> {
    let records = car::records(&stage::read(&under(data, GLOBALB))?)?;
    let names: Vec<String> = car::types_of(&records, car).iter().map(|r| r.name().to_uppercase()).collect();
    Ok(if names.is_empty() { vec![car.into()] } else { names })
}

/// The picture the car select strip shows for the car types, and the other cars' icons that show it too: the screens'
/// THUMBNAIL_<car type> objects name their picture (SetupThumbnails, 0x196040, shows THUMBNAIL_<the car type's name>); the
/// Vanquish's THUMBNAIL_ASTON is its own, BMWM5's THUMBNAIL_BMW_4 is the cop M5's too.
pub fn thumbnail(buf: &[u8], types: &[String]) -> Res<Option<(u32, Vec<String>)>> {
    let mut uses: BTreeMap<u32, BTreeSet<String>> = BTreeMap::new();
    for o in screens::read_screens(buf)?.into_iter().flat_map(|s| s.objects) {
        if let (Some(h), Some(n)) = (o.texture(), o.name.to_uppercase().strip_prefix("THUMBNAIL_")) {
            uses.entry(h).or_default().insert(n.into());
        }
    }
    let mut mine = uses.into_iter().filter(|(_, n)| types.iter().any(|t| n.contains(t)));
    let (Some((h, names)), None) = (mine.next(), mine.next()) else { return Ok(None) };
    Ok(Some((h, names.into_iter().filter(|n| !types.contains(n)).collect())))
}

/// The text ids of the car's types, as far as a row is the car's own: a row shared with another car would change that car's
/// texts too; and the types that leave theirs, with the cars they share it with.
pub fn menu_rows(stats: &Stats, car: &str) -> (Vec<[i32; 6]>, Vec<(String, Vec<String>)>) {
    let group = car::types_of(&stats.records, car);
    let names: Vec<String> = group.iter().map(|r| r.name()).collect();
    let (mut rows, mut kept) = (Vec::new(), Vec::new());
    for r in group {
        let others: Vec<String> = stats.shared_with(r).into_iter().filter(|o| !names.contains(o)).collect();
        match stats.row_of(r) {
            Some((ids, true)) if others.is_empty() => rows.push(*ids),
            _ => kept.push((r.name(), others)),
        }
    }
    (rows, kept)
}

/// The cars' name pictures and texts as the originals have them (the others untouched).
pub fn menus_back(data: &Path, cars: &[String], log: &mut dyn FnMut(Line)) -> Res<Files> {
    let mut out = Files::new();
    let path = under(data, FRONTB);
    if let Some(was) = original(&path)? {
        let mut buf = stage::read(&path)?.to_vec();
        let (mut now, old) = (tex::read_textures(&buf), tex::read_textures(&was));
        let mut names: Vec<String> = Vec::new();
        for c in cars {
            let types = type_names(data, c)?;
            let strip = thumbnail(&buf, &types)?.map(|t| t.0);
            names.extend(types.iter().map(|t| format!("CARLOGO_{t}")));
            names.push(c.clone());
            names.extend(now.iter().filter(|t| Some(t.hash) == strip).map(|t| t.name.to_uppercase()));
        }
        let mut seen = BTreeSet::new();
        names.retain(|n| seen.insert(n.clone()));
        let mut back = Vec::new();
        for name in names {
            let find = |ts: &[Texture]| ts.iter().rfind(|t| t.name.to_uppercase() == name).cloned();
            let (Some(t), Some(o)) = (find(&now).filter(|t| t.parent == 0), find(&old)) else { continue };
            let changed = if t.same_shape(&o) {
                t.take_bytes(&mut buf, &o, &was) // exact, not encoded again
            } else if let Some(p) = tex::decode(&o, &was) {
                let done = tex::replace(&mut buf, &t, &p, None, &now)?;
                if done.moved {
                    now = tex::read_textures(&buf);
                }
                done.changed
            } else {
                false
            };
            if changed {
                back.push(t.name);
            }
        }
        if !back.is_empty() {
            log(line!("menus: %s put back", back.join(", ")));
            out.push((path, buf));
        }
    }
    let Ok(stats) = Stats::load(data, stage::read) else { return Ok(out) };
    let rows: Vec<[i32; 6]> = cars.iter().flat_map(|c| menu_rows(&stats, c).0).collect();
    for (lang, f) in &stats.texts {
        let p: PathBuf = text::lang_path(data, lang);
        let Some(o) = original(&p)? else { continue };
        let (old, mut new) = (LangFile::read(&o)?, f.clone());
        for id in rows.iter().flatten() {
            if let (Some(t), Some(o)) = (new.texts.get_mut(id), old.texts.get(id)) {
                t.clone_from(o);
            }
        }
        if new.texts != f.texts {
            out.push((p, new.build()));
        }
    }
    Ok(out)
}
