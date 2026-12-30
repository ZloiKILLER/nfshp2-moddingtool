//! Car models, tracks and pictures out of an installed game and back into it.
//!
//! The game is the folder speed.exe installed (or its data\ folder). What is made again here is not written: it is answered
//! as whole files, for the unsaved edits (stage) or for a write (history).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::car::{self, CarType};
use crate::chunk::bhash;
use crate::geometry::{Geometry, Solid};
use crate::history::{base_name, rel_to, under};
use crate::obj::{self, Hashes, Materials, Names, ObjMesh, Parts};
use crate::pic::Pic;
use crate::stage::{self, Bytes};
use crate::tex::{self, Texture};
use crate::track::{self, Track};
use crate::vec3::{V3, bounds};
use crate::extra::{self, Extra};
use crate::{Line, Res, bail, collide, fault, limits, line, screens};

pub const CAR_TEXTURES: &str = "CARS/TEXTURES.tex";
pub const GLOBALB: &str = "GLOBAL/GLOBALB.BUN";
pub(crate) const CAR_TEXTURE_FILES: [&str; 2] = [CAR_TEXTURES, GLOBALB];

/// The game's files: the folder that holds index.txt with CARS beside it.
pub fn data_dir(game: &Path) -> Res<PathBuf> {
    let is = |d: &PathBuf| d.join("index.txt").is_file() && d.join("CARS").is_dir();
    let hit = [game.join("data"), game.to_path_buf()].into_iter().find(is);
    hit.ok_or_else(|| fault!("%s: not an installed game (no data\\index.txt with CARS\\ beside it)", game.display().to_string()))
}

/// Why the game's files cannot be written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Locked {
    /// Windows does not let this program into the folder.
    Folder,
    /// The game runs: Windows holds a running program's file.
    Game,
}
pub fn locked_by(game: &Path) -> Option<Locked> {
    let try_file = |d: PathBuf| {
        let p = d.join(format!("modtool{}.tmp", std::process::id()));
        fs::File::create(&p).and_then(|_| fs::remove_file(&p))
    };
    if data_dir(game).map(try_file).is_ok_and(|r| r.is_ok()) {
        let exe = game.join("speed.exe");
        return (exe.is_file() && fs::OpenOptions::new().read(true).write(true).open(exe).is_err()).then_some(Locked::Game);
    }
    Some(Locked::Folder)
}

pub fn resolve(data: &Path, rel: &str) -> Res<PathBuf> {
    let p = if Path::new(rel).is_absolute() { rel.into() } else { under(data, rel) };
    if p.is_file() { Ok(p) } else { Err(fault!("%s: no such file", p.display().to_string())) }
}
pub fn car_file(data: &Path, car: &str) -> Res<PathBuf> {
    let p = under(data, &format!("CARS/{car}/GEOMETRY.geo"));
    if p.is_file() { Ok(p) } else { Err(fault!("no car %s (looked for %s)", car, p.display().to_string())) }
}
/// The cars that have a model: the folders of data\CARS.
pub fn car_folders(data: &Path) -> Vec<String> {
    let list = fs::read_dir(data.join("CARS")).into_iter().flatten().flatten();
    let mut out: Vec<String> = list.filter(|d| d.path().join("GEOMETRY.geo").is_file()).map(|d| d.file_name().to_string_lossy().into_owned()).collect();
    out.sort();
    out
}

// ---- the pictures things draw with ---------------------------------------------------------------------------------------

/// The place of the port's own pictures among the packs.
const PORT: usize = usize::MAX;

/// The textures of some packs, found by hash and by name.
#[derive(Clone, Default)]
pub struct Pictures {
    packs: Vec<(String, Bytes, Vec<Texture>)>,
    by_hash: FxHashMap<u32, (usize, usize)>,
    pub names: Names,
    /// By the names in capitals.
    pub hashes: Hashes,
    /// The cars of the PC port that is beside the game's files, whose pictures no file has (extra.rs); and that data folder.
    port: (PathBuf, Arc<Extra>),
    /// Those decoded already.
    seen: Arc<Mutex<FxHashMap<u32, Option<Arc<Pic>>>>>,
}
impl Pictures {
    /// Of the packs `rels`; `other` gives a pack as it would be after a change.
    fn read(data: &Path, rels: &[String], other: &FxHashMap<String, Bytes>) -> Res<Pictures> {
        let mut packs = Vec::new();
        for rel in rels {
            let p = under(data, rel);
            let buf = match other.get(rel) {
                Some(b) => b.clone(),
                None if p.is_file() => stage::read(&p)?,
                None => continue,
            };
            let ts = tex::read_textures(&buf);
            packs.push((rel.clone(), buf, ts));
        }
        let mut out = Pictures { packs, ..Default::default() };
        for (i, (_, _, ts)) in out.packs.iter().enumerate() {
            for (k, t) in ts.iter().enumerate() {
                out.by_hash.entry(t.hash).or_insert((i, k));
                out.names.entry(t.hash).or_insert_with(|| t.name.clone());
                out.hashes.entry(t.name.to_uppercase()).or_insert(t.hash);
            }
        }
        Ok(out)
    }
    /// What a car draws from: its own pack, and GLOBALB's shared ones (WINDOW, TIRE, ...). The geometry's texture tables also
    /// name slots that are in no pack: the names know them too.
    pub fn of_cars(data: &Path) -> Res<Pictures> {
        Pictures::of_cars_with(data, &FxHashMap::default())
    }
    pub fn of_cars_with(data: &Path, other: &FxHashMap<String, Bytes>) -> Res<Pictures> {
        let mut out = Pictures::read(data, &CAR_TEXTURE_FILES.map(String::from), other)?;
        out.port = (data.into(), extra::of(data));
        for (k, t) in out.port.1.textures.iter().enumerate() {
            out.by_hash.entry(t.hash).or_insert((PORT, k));
            out.names.entry(t.hash).or_insert_with(|| t.name.clone());
            out.hashes.entry(t.name.to_uppercase()).or_insert(t.hash);
        }
        for (h, n) in slot_names(&car_folders(data)) {
            // (also the whole name of a pack entry cut at 23 characters)
            if out.names.get(&h).is_none_or(|was| n.starts_with(was) && n.len() > was.len()) {
                out.names.insert(h, n);
            }
        }
        for (h, n) in &out.names {
            out.hashes.entry(n.to_uppercase()).or_insert(*h);
        }
        Ok(out)
    }
    pub fn of_files(data: &Path, rels: &[String]) -> Res<Pictures> {
        Pictures::read(data, rels, &FxHashMap::default())
    }
    /// What the menus draw from.
    pub fn of_menus(data: &Path) -> Res<Pictures> {
        Pictures::read(data, &crate::screens::PICTURE_FILES.map(String::from), &FxHashMap::default())
    }
    pub fn of_track(data: &Path, track: &str) -> Res<Pictures> {
        Pictures::read(data, &track::texture_files(data, track), &FxHashMap::default())
    }

    /// The files, and what is in each.
    pub fn packs(&self) -> impl Iterator<Item = (&str, &[Texture])> {
        self.packs.iter().map(|p| (&p.0[..], &p.2[..]))
    }
    pub fn get(&self, hash: u32) -> Option<(&Texture, &Bytes)> {
        let (i, k) = *self.by_hash.get(&hash)?;
        let (textures, buf) = if i == PORT { (&self.port.1.textures, &self.port.1.pack) } else { (&self.packs[i].2, &self.packs[i].1) };
        Some((&textures[k], buf))
    }
    /// A texture's picture; one that borrows its pixels shows its parent's, in its own palette when it has one.
    pub fn picture(&self, hash: u32) -> Option<Pic> {
        let (mut t, mut buf) = self.get(hash)?;
        if self.by_hash[&hash].0 == PORT {
            return self.port.1.picture(&self.port.0, &t.name);
        }
        if let Some(p) = Some(t.parent).filter(|p| *p != 0 && t.palette_size == 0).and_then(|p| self.get(p)) {
            (t, buf) = p;
        }
        tex::shown(t, buf, 0)
    }
    /// The same, decoded once and kept.
    pub fn shared(&self, hash: u32) -> Option<Arc<Pic>> {
        if let Some(p) = self.seen.lock().get(&hash) {
            return p.clone();
        }
        let p = self.picture(hash).map(Arc::new);
        self.seen.lock().entry(hash).or_insert(p).clone()
    }
    /// The texture the game binds for a car's material: its own, or for a slot what the game fills it with.
    pub fn slot(&self, label: &str, car: &str) -> Option<&Texture> {
        slot_pictures(label, &car.to_uppercase()).iter().find_map(|n| self.get(bhash(n))).map(|t| t.0)
    }
    /// The skins the game has of a car.
    pub fn skins(&self, car: &str) -> Vec<i32> {
        let port = self.port_skins(car);
        car::skins(car, self.names.values()).into_iter().filter(|k| !port.contains(k)).collect()
    }
    /// Those the port adds on that model.
    pub fn port_skins(&self, car: &str) -> Vec<i32> {
        let port = &self.port.1;
        let own = |c: &&extra::Colour| self.hashes.get(&c.pictures()[0]).and_then(|h| self.by_hash.get(h)).is_some_and(|at| at.0 == PORT);
        port.of_model(car).filter(own).map(|c| c.number).collect()
    }
    fn name_of(&self, t: &Texture) -> String {
        self.names.get(&t.hash).unwrap_or(&t.name).clone()
    }
}

// The slots the game fills at run time with the car's own picture (TIRE, WINDOW_FRONT, CARBOTTOM, <CAR>_HEADLIGHT_LEFT, ...):
// their names are only hashes on the disc; these words give 132 of the 140 the cars use. An import resolves a name by its
// hash either way.
const SLOT_WORDS: [&str; 18] = ["WINDOW", "HEADLIGHT", "BRAKELIGHT", "LEFT", "RIGHT", "FRONT", "REAR", "TIRE", "TIREBACK", "LICENSE", "PLATE",
                                "CARBOTTOM", "WIPER01", "SKIN1", "SKIN1B", "SCUFFS", "SHADOW", "DAMAGE"];

/// Names to try for the picture of a material: the label, then what the game fills that slot with.
fn slot_pictures(label: &str, car: &str) -> [String; 5] {
    let mut base = label;
    for end in ["_LEFT", "_RIGHT", "_FRONT", "_REAR"] {
        base = base.strip_suffix(end).unwrap_or(base);
    }
    if base.starts_with("WINDOW") {
        base = "WINDOW";
    }
    [label.into(), base.into(), format!("{car}_{base}"), format!("{car}HP_{base}"), format!("{car}_{label}")]
}

fn slot_names(cars: &[String]) -> FxHashMap<u32, String> {
    let mut out = FxHashMap::default();
    let mut put = |n: String| {
        out.entry(bhash(&n)).or_insert(n);
    };
    let w = SLOT_WORDS;
    w.iter().for_each(|a| put(a.to_string()));
    w.iter().for_each(|a| w.iter().for_each(|b| put(format!("{a}_{b}"))));
    w.iter().for_each(|a| w.iter().for_each(|b| w.iter().for_each(|c| put(format!("{a}_{b}_{c}")))));
    for car in cars {
        w.iter().for_each(|a| w.iter().for_each(|b| put(format!("{car}_{a}_{b}"))));
    }
    out
}

// ---- models out ------------------------------------------------------------------------------------------------------------

/// The car's record of GLOBALB.
pub fn car_type_of(data: &Path, car: &str) -> Res<Option<CarType>> {
    let p = under(data, GLOBALB);
    if !p.is_file() {
        return Ok(None);
    }
    Ok(car::car_type(&car::records(&stage::read(&p)?)?, car).cloned())
}

pub(crate) fn save(p: PathBuf, text: impl AsRef<[u8]>) -> Res<()> {
    Ok(fs::write(p, text)?)
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Skins {
    /// The car's own first one.
    #[default]
    Default,
    /// Of the game's own files.
    All,
    These(Vec<i32>),
}
#[derive(Clone, Debug)]
pub struct CarExport {
    /// Just these parts.
    pub only: Option<Vec<String>>,
    /// No pictures (UV, normals and material names stay).
    pub bare: bool,
    pub skins: Skins,
    /// The body of the whole car.
    pub lod: char,
}
impl Default for CarExport {
    fn default() -> CarExport {
        CarExport { only: None, bare: false, skins: Skins::Default, lod: 'A' }
    }
}

/// OUT/<CAR>/: <CAR>.obj (every part, the file to edit and import back), <CAR>_whole.obj (the car put together as it stands:
/// body at `lod`, mirrors, plates, four tyres and brakes), their .mtl, and textures/*.png. More than one skin gives a folder
/// skin<n>/ for each, with the pictures shared in textures/.
pub fn export_car(data: &Path, car: &str, out: &Path, how: &CarExport, log: &mut dyn FnMut(Line)) -> Res<PathBuf> {
    let geo = Geometry::read(&stage::read(&car_file(data, car)?)?)?;
    let car = car.to_uppercase();
    let pics = Pictures::of_cars(data)?;
    let ctype = car_type_of(data, &car)?;
    let out = out.join(&car);
    let mut have = pics.skins(&car);
    let own = ctype.as_ref().map_or(1, CarType::default_skin);
    let mut skins = match &how.skins {
        Skins::All => have.clone(),
        Skins::These(s) if s.iter().any(|k| pics.port_skins(&car).contains(k)) => {
            have.extend(pics.port_skins(&car));
            s.clone()
        }
        Skins::These(s) if !s.is_empty() => s.clone(),
        _ if have.contains(&own) => vec![own],
        _ => have.iter().take(1).copied().collect(),
    };
    skins.retain(|k| have.contains(k));
    if skins.is_empty() {
        skins.push(1);
    }
    if how.bare {
        skins.truncate(1);
    }
    let placed = car::assemble(&geo, &car, ctype.as_ref(), how.lod, false);
    if ctype.is_none() {
        log(line!("note: %s has no car type record in GLOBALB; the whole car has no wheels", &car));
    }
    let wanted = |s: &&Solid| how.only.as_ref().is_none_or(|o| o.contains(&s.name()) || o.contains(&s.full_name()));
    let parts: Vec<&Solid> = geo.solids().iter().filter(wanted).collect();
    let mtl = format!("{car}.mtl");
    let mut mats = Materials::new();
    let own_space = obj::obj_text(&obj::objects_of(parts.iter().copied()), &pics.names, &mtl, &mut mats);
    let whole = obj::obj_text(&placed.iter().map(|p| p.object()).collect::<Vec<_>>(), &pics.names, &mtl, &mut mats);
    let shown = std::cell::RefCell::new(FxHashSet::default());
    let many = skins.len() > 1;
    for &skin in &skins {
        let dir = if many { out.join(format!("skin{skin}")) } else { out.clone() };
        fs::create_dir_all(&dir)?;
        let picture = |label: &str| {
            let t = pics.slot(&car::skin_label(label, &car, skin, false), &car)?;
            shown.borrow_mut().insert(t.hash);
            Some(pics.name_of(t))
        };
        let text = obj::mtl_text(&mats, if how.bare { None } else { Some(&picture) }, if many { "../textures" } else { "textures" });
        save(dir.join(&mtl), text)?;
        save(dir.join(format!("{car}.obj")), &own_space)?;
        save(dir.join(format!("{car}_whole.obj")), &whole)?;
    }
    let mut n = 0;
    if !how.bare {
        let dir = out.join("textures");
        fs::create_dir_all(&dir)?;
        // the textures the parts draw with, and the car's others (skins, the damaged lights and windows)
        let (shown, mine) = (shown.into_inner(), [format!("{car}_"), format!("{car}HP_")]);
        for (h, &(i, _)) in &pics.by_hash {
            let t = pics.get(*h).unwrap().0;
            let up = t.name.to_uppercase();
            if shown.contains(&t.hash) || i != PORT && mine.iter().any(|m| up.starts_with(m)) {
                if let Some(p) = pics.picture(t.hash) {
                    p.write_png(&dir.join(format!("{}.png", pics.name_of(t))))?;
                    n += 1;
                }
            }
        }
    }
    let list = skins.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(", ");
    let drawn = if how.bare { line!("no pictures") } else { line!("%d textures, skin %s", n, list) };
    log(line!("%s: %d parts, whole car of %d pieces, %s -> %s", &car, parts.len(), placed.len(), drawn, out.display().to_string()));
    Ok(out)
}

/// OUT/<TRACK>/<TRACK>.obj: every solid in its own space (those drawn where they are in world space): the file to edit and
/// import back; <TRACK>_world.obj: the whole track put together (export only); .mtl and textures/.
pub fn export_track(data: &Path, name: &str, out: &Path, bare: bool, log: &mut dyn FnMut(Line)) -> Res<PathBuf> {
    let t = Track::read(&stage::read(&track_file(data, name)?)?)?;
    let pics = Pictures::of_track(data, name)?;
    let out = out.join(name);
    fs::create_dir_all(&out)?;
    let (mtl, mut mats) = (format!("{name}.mtl"), Materials::new());
    let placed: Vec<_> = t.placed().iter().map(|p| p.object()).collect();
    save(out.join(format!("{name}.obj")), obj::obj_text(&obj::objects_of(t.solids()), &pics.names, &mtl, &mut mats))?;
    save(out.join(format!("{name}_world.obj")), obj::obj_text(&placed, &pics.names, &mtl, &mut mats))?;
    let used = save_mtl(&out.join(&mtl), &mats, &pics, bare)?;
    log(line!("%s: %d solids, %d placed, %d materials -> %s", name, t.solids().len(), placed.len(), mats.len(), out.display().to_string()));
    if !bare {
        log(line!("%d textures", save_pictures(&out, &used, &pics)?));
    }
    Ok(out)
}
/// The materials of an OBJ, with the pictures beside them unless it is bare; the pictures' hashes.
pub(crate) fn save_mtl(to: &Path, mats: &Materials, pics: &Pictures, bare: bool) -> Res<Vec<u32>> {
    let used = std::cell::RefCell::new(FxHashSet::default());
    let picture = |label: &str| {
        let h = *pics.hashes.get(&label.to_uppercase())?;
        used.borrow_mut().insert(h);
        pics.names.get(&h).cloned()
    };
    save(to.to_path_buf(), obj::mtl_text(mats, if bare { None } else { Some(&picture) }, "textures"))?;
    Ok(used.into_inner().into_iter().collect())
}
/// Pictures as OUT/textures/<NAME>.png; how many there were.
pub(crate) fn save_pictures(out: &Path, used: &[u32], pics: &Pictures) -> Res<usize> {
    use rayon::prelude::*;
    let dir = out.join("textures");
    fs::create_dir_all(&dir)?;
    let one = |h: &u32| -> Res<usize> {
        let Some(p) = pics.picture(*h) else { return Ok(0) };
        p.write_png(&dir.join(format!("{}.png", pics.names[h]))).map(|_| 1)
    };
    used.par_iter().map(one).try_reduce(|| 0, |a, b| Ok(a + b))
}
pub fn track_file(data: &Path, name: &str) -> Res<PathBuf> {
    let hit = track::track_files(data).into_iter().find(|t| t.0.eq_ignore_ascii_case(name));
    hit.map(|t| t.1).ok_or_else(|| fault!("no track %s", name))
}

// ---- models in -------------------------------------------------------------------------------------------------------------

/// A game file made again from an OBJ, nothing written.
#[derive(Clone)]
pub struct Rebuilt {
    pub path: PathBuf,
    pub old: Bytes,
    pub new: Vec<u8>,
    /// The names of the models that did.
    pub changed: Vec<String>,
    /// The report; a line that is bad: what came out otherwise than meant.
    pub lines: Vec<Line>,
    /// The pictures' names, to make it again on another copy of the file.
    pub hashes: Hashes,
}

fn places(s: Option<&Solid>) -> FxHashSet<[i64; 3]> {
    s.into_iter().flat_map(obj::solid_points).map(|p| p.map(|c| (c * 1000.0).round_ties_even() as i64)).collect()
}

/// The car from an OBJ with these bodies drawn from further away made of the near one.
pub fn rebuild_car_far(data: &Path, car: &str, mut mesh: ObjMesh, far: &[String]) -> Res<Rebuilt> {
    let (car, first) = (car.to_uppercase(), rebuild_car(data, car, mesh.clone(), None)?);
    let old = Geometry::read(&first.old)?;
    let mut made = Vec::new();
    for n in far {
        let Some(s) = old.solid(n) else { continue };
        if obj::far_copy(&mut mesh, &format!("{car}_A"), s, &first.hashes) {
            made.push(line!("%s: made of the near body, %d triangles", n, mesh.objects.last().map_or(0, |o| o.1.len())));
        }
    }
    if made.is_empty() {
        return Ok(first);
    }
    let mut r = rebuild_car(data, &car, mesh, None)?;
    r.lines.extend(made);
    Ok(r)
}
/// The bodies drawn from further away that kept their old shape while the near one took another.
pub fn still_old(r: &Rebuilt, car: &str) -> Vec<String> {
    let read = |b: &[u8]| Geometry::read(b).ok();
    let (Some(old), Some(new)) = (read(&r.old), read(&r.new)) else { return Vec::new() };
    old_far(&old, &new, &car.to_uppercase())
}
fn old_far(old: &Geometry, new: &Geometry, car: &str) -> Vec<String> {
    let a = format!("{car}_A");
    let (was, now) = (places(old.solid(&a)), places(new.solid(&a)));
    if now.difference(&was).count() as f64 <= 0.02 * now.len() as f64 {
        return Vec::new();
    }
    let same = |n: &String| old.solid(n).is_some() && places(old.solid(n)) == places(new.solid(n));
    ["B", "C", "D"].iter().map(|l| format!("{car}_{l}")).filter(same).collect()
}
/// A line when the near body took another shape and the ones drawn from further away did not.
fn far_bodies(old: &Geometry, new: &Geometry, car: &str) -> Option<Line> {
    let (a, far) = (format!("{car}_A"), old_far(old, new, car));
    (!far.is_empty()).then(|| {
        line!("Only the near body (%s) took the new shape: from further away the game draws %s, still the old ones. \
               Name copies of your body so in the OBJ, simpler ones if you like", a, far.join(", ")).bad()
    })
}

/// The volume the car is hit by, <CAR>_CV, stretched with its body when a side of the body's box moved by more than 2 cm.
/// The game tests that volume, not the drawn body.
pub fn fit_collision(old: &Geometry, new: &mut [u8], car: &str) -> Res<Option<Line>> {
    let car = car.to_uppercase();
    let body = format!("{car}_A");
    let of = |g: &Geometry| g.solid(&body).and_then(|s| bounds(obj::solid_points(s)));
    let (Some(a), Some(b)) = (of(old), of(&Geometry::read(new)?)) else { return Ok(None) };
    let moved = |p: V3, q: V3| (0..3).any(|k| (p[k] - q[k]).abs() > 0.02);
    if !moved(a.0, b.0) && !moved(a.1, b.1) {
        return Ok(None);
    }
    let Some(v) = collide::fit(new, &format!("{car}_CV"), a, b)? else { return Ok(None) };
    let size = |k: usize| {
        let c = v.vertices.iter().map(|v| v[k]);
        c.clone().fold(f32::MIN, f32::max) - c.fold(f32::MAX, f32::min)
    };
    Ok(Some(line!("the shape the car is hit by went with its body: %.2f x %.2f x %.2f m", size(0), size(1), size(2))))
}

pub(crate) fn packets(p: &dyn Parts) -> Vec<Vec<Vec<u8>>> {
    p.solids().iter().map(|s| s.packets.clone()).collect()
}
/// The names and name hashes of the solids that are not as they were (with any others of the same name).
pub(crate) fn changed_names(p: &dyn Parts, before: &[Vec<Vec<u8>>]) -> Vec<(String, u32)> {
    let hit: FxHashSet<u32> = p.solids().iter().zip(before).filter(|(s, b)| s.packets != **b).map(|(s, _)| s.name_hash()).collect();
    p.solids().iter().map(|s| (s.full_name(), s.name_hash())).filter(|s| hit.contains(&s.1)).collect()
}

/// The car made again from an OBJ; nothing is written.
pub fn rebuild_car(data: &Path, car: &str, mesh: ObjMesh, only: Option<&[String]>) -> Res<Rebuilt> {
    let path = car_file(data, car)?;
    let hashes = Pictures::of_cars(data)?.hashes;
    let old = stage::read(&path)?;
    rebuild_car_from(path, old, car, mesh, hashes, only)
}
/// The same on this copy of the car's file.
pub fn rebuild_car_from(path: PathBuf, old: Bytes, car: &str, mesh: ObjMesh, hashes: Hashes, only: Option<&[String]>) -> Res<Rebuilt> {
    let car = car.to_uppercase();
    let was = Geometry::read(&old)?;
    let mut geo = was.clone();
    let before = packets(&geo);
    let only = only.map(|o| o.iter().cloned().collect());
    let mut lines = obj::import_obj(&mut geo, mesh, &hashes, only.as_ref())?;
    let mut new = geo.write();
    lines.extend(fit_collision(&was, &mut new, &car)?);
    let changed = changed_names(&geo, &before).into_iter().map(|c| c.0).collect();
    // it has to read back; this is what the game decodes
    lines.extend(far_bodies(&was, &Geometry::read(&new)?, &car));
    if new.len() > old.len() + 512 * 1024 {
        let mb = (new.len() - old.len()) as f64 / 1048576.0;
        lines.push(if limits::mode() == limits::Mode::Port {
            line!("the car is %.1f MB larger; in the port the game has %d MB of memory", mb, limits::PORT_MEMORY >> 20)
        } else {
            line!("the car is %.1f MB larger; a race keeps about 5 MB of the game's memory free for everything", mb).bad()
        });
    }
    Ok(Rebuilt { path, old, new, changed, lines, hashes })
}

/// The track made again from an OBJ, the culling made to follow; nothing is written.
pub fn rebuild_track(data: &Path, name: &str, file: &Path) -> Res<Rebuilt> {
    let path = track_file(data, name)?;
    let hashes = Pictures::of_track(data, name)?.hashes;
    let old = stage::read(&path)?;
    rebuild_track_from(path, old, name, obj::read_obj(file)?, &base_name(file), hashes)
}
pub fn rebuild_track_from(path: PathBuf, old: Bytes, name: &str, mesh: ObjMesh, file: &str, hashes: Hashes) -> Res<Rebuilt> {
    let placed = |n: &str| {
        // S<section>_I<instance>_...
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let mut p = n.splitn(3, '_');
        let s = p.next().and_then(|s| s.strip_prefix('S')).map(|s| s.strip_prefix('-').unwrap_or(s)).is_some_and(digits);
        s && p.next().and_then(|s| s.strip_prefix('I')).is_some_and(digits) && p.next().is_some()
    };
    if mesh.objects.iter().filter(|o| placed(&o.0)).count() * 2 > mesh.objects.len() {
        bail!("%s is the whole track put together (export only); import %s.obj, the parts", file, name);
    }
    let mut t = Track::read(&old)?;
    let before = packets(&t);
    let mut lines = obj::import_obj(&mut t, mesh, &hashes, None)?;
    let changed = changed_names(&t, &before);
    let mut new = old.to_vec();
    lines.extend(t.update_culling(&changed.iter().map(|c| c.1).collect()));
    if !changed.is_empty() {
        lines.push(line!("the collision, the AI's routes and the cameras stay as they were: cars drive on the old ground"));
        new = t.build();
        Track::read(&new)?; // it has to read back
    }
    Ok(Rebuilt { path, old, new, changed: changed.into_iter().map(|c| c.0).collect(), lines, hashes })
}

// ---- pictures out and in -----------------------------------------------------------------------------------------------------

/// Every texture of a file as PNG; the files' names.
pub fn export_textures(file: &Path, out: &Path) -> Res<Vec<String>> {
    use rayon::prelude::*;
    let buf = stage::read(file)?;
    fs::create_dir_all(out)?;
    let ts = tex::read_textures(&buf);
    let pics: Vec<Option<Pic>> = ts.par_iter().map(|t| tex::decode(t, &buf)).collect();
    let mut first: FxHashMap<&str, &Pic> = FxHashMap::default();
    let mut list: Vec<(String, &Pic)> = Vec::new();
    for (t, p) in ts.iter().zip(&pics) {
        let Some(p) = p else { continue };
        let other = *first.entry(&t.name).or_insert(p) != p;
        list.push((if other { format!("{}@{:08x}", t.name, t.hash) } else { t.name.clone() }, p));
    }
    list.par_iter().try_for_each(|(n, p)| p.write_png(&out.join(format!("{n}.png"))))?;
    Ok(list.into_iter().map(|l| l.0).collect())
}

/// What import_pictures made (nothing written).
#[derive(Clone, Debug, Default)]
pub struct Imported {
    pub path: PathBuf,
    pub files: stage::Files,
    /// The textures' names.
    pub changed: Vec<String>,
    /// The report; bad: what came out otherwise than meant.
    pub lines: Vec<Line>,
}

// pictures the program puts on the screen itself, or in the place of another of their kind: they are drawn at their own size
// times a number that is not theirs alone, so a larger one would be drawn larger, not sharper
const OWN_SIZE_FILES: [&str; 4] = ["FRONTEND/TSELECT.TEX", "GLOBAL/DYNTEX.TEX", "GLOBAL/HUDTEX.TEX", "FRONTEND/FRONTB.BUN"];
fn swapped(name: &str) -> bool {
    let digit = |s: Option<&str>| s.is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()));
    let event = |s: &str| s.starts_with(|c: char| c.is_ascii_digit()) && s.trim_start_matches(|c: char| c.is_ascii_digit()).starts_with("BG");
    ["CARLOGO_", "LOGOTRACK", "TACH", "LOADING", "COLORSWATCH_", "CREDITS_BG"].iter().any(|s| name.starts_with(s))
        || digit(name.strip_prefix("TRACK"))
        || digit(name.strip_prefix("CONTROLLER"))
        || name.strip_prefix("EVENT").is_some_and(event)
        || name.ends_with("_BADGE")
}

/// The pictures the screens place, and the ones the file's own models draw.
fn screen_users(data: &Path, rel: &str, buf: &[u8]) -> Res<[FxHashSet<u32>; 2]> {
    let mut placed = FxHashSet::default();
    for f in screens::FILES {
        let p = under(data, f);
        let list = if f == rel {
            screens::read_screens(buf)?
        } else if p.is_file() {
            screens::read_screens(&stage::read(&p)?)?
        } else {
            continue;
        };
        placed.extend(list.iter().flat_map(|s| s.objects.iter().filter_map(|o| o.texture())));
    }
    let models = if rel.ends_with(".BUN") { Track::read(buf)?.solids().iter().flat_map(|s| s.textures.iter().copied()).collect() } else { FxHashSet::default() };
    Ok([placed, models])
}

/// The menus' objects that show the pictures of `sizes` (old w, h, new w, h) scaled so that each stays the size it was on
/// the screen: the game draws a picture its width times the object's scale wide.
fn keep_on_screen(data: &Path, files: &mut stage::Files, sizes: &FxHashMap<u32, [usize; 4]>) -> Res<()> {
    for f in screens::FILES {
        let p = under(data, f);
        let mine = files.iter().position(|q| rel_to(&q.0, data).eq_ignore_ascii_case(f));
        let mut b = match mine {
            Some(i) => files[i].1.clone(),
            None if p.is_file() => stage::read(&p)?.to_vec(),
            None => continue,
        };
        let mut any = false;
        for mut o in screens::read_screens(&b)?.into_iter().flat_map(|s| s.objects) {
            let Some([ow, oh, nw, nh]) = o.texture().and_then(|t| sizes.get(&t)) else { continue };
            let to = |s: f32, was: usize, now: usize| (s as f64 * was as f64 / now as f64) as f32;
            o.scale = [to(o.scale[0], *ow, *nw), to(o.scale[1], *oh, *nh)];
            o.write(&mut b);
            any = true;
        }
        match mine {
            Some(i) => files[i].1 = b,
            None if any => files.push((p, b)),
            None => {}
        }
    }
    Ok(())
}

/// The PNGs of a folder and of those in it, or the file itself.
pub fn pictures_of(p: &Path) -> Vec<PathBuf> {
    if !p.is_dir() {
        return vec![p.into()];
    }
    let mut out = crate::history::walk(p);
    out.retain(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")));
    out.sort();
    out
}

/// Pictures (files and folders of them) put into the textures of their names in a game file; nothing is written. A picture
/// of another size gives the texture that size, but for the menus' and the HUD's: one the screens place keeps its place and
/// size there, one the program draws keeps its size in pixels. resize: false refuses another size; deep: a 16-colour texture
/// given a new size becomes one of 256.
pub fn import_pictures(data: &Path, file: &str, pngs: &[PathBuf], resize: bool, deep: bool) -> Res<Imported> {
    let path = resolve(data, file)?;
    let rel = rel_to(&path, data).to_uppercase();
    let old = stage::read(&path)?;
    let mut buf = old.to_vec();
    let mut out = Imported { path: path.clone(), ..Default::default() };
    let mut textures = tex::read_textures(&buf);
    let mut by_name: FxHashMap<String, Vec<u32>> = FxHashMap::default();
    let mut own: FxHashSet<u32> = FxHashSet::default();
    for t in textures.iter().filter(|t| t.parent == 0) {
        by_name.entry(t.name.to_uppercase()).or_default().push(t.hash);
        own.insert(t.hash);
    }
    let own_size = OWN_SIZE_FILES.contains(&&rel[..]);
    let screen_file = own_size || ["GLOBAL/GLOBALB.BUN", "GLOBAL/INGAMEB.BUN"].contains(&&rel[..]);
    let (mut users, mut sizes): (Option<[FxHashSet<u32>; 2]>, FxHashMap<u32, [usize; 4]>) = Default::default();
    for p in pngs.iter().flat_map(|p| pictures_of(p)) {
        let short = base_name(&p);
        let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let (name, hash) = stem.split_once('@').unwrap_or((&stem, ""));
        let mut hits = by_name.get(&name.to_uppercase()).cloned().unwrap_or_default();
        hits.extend(Some(bhash(name)).filter(|h| own.contains(h)));
        hits.retain(|h| hash.is_empty() || format!("{h:08x}") == hash.to_lowercase());
        hits.sort_unstable();
        hits.dedup();
        if hits.is_empty() {
            out.lines.push(line!("%s: no texture of that name in %s", short, base_name(&path)).bad());
            continue;
        }
        let (picture, own_alpha) = match Pic::read(&p) {
            Ok(p) => p,
            Err(e) => {
                out.lines.push(line!("%s: cannot be read (%s)", short, e).bad());
                continue;
            }
        };
        for h in hits {
            let t = textures.iter().find(|x| x.hash == h && x.parent == 0).unwrap().clone();
            let mut pic = picture.clone();
            if (pic.w, pic.h) != (t.width, t.height) {
                if !resize {
                    out.lines.push(line!("%s: %s is %dx%d, the picture %dx%d (without --keep-size the texture takes the picture's size)",
                                         &short, &t.name, t.width, t.height, pic.w, pic.h).bad());
                    continue;
                }
                if screen_file {
                    if users.is_none() {
                        users = Some(screen_users(data, &rel, &buf)?);
                    }
                    let [placed, models] = users.as_ref().unwrap();
                    if placed.contains(&h) && !swapped(&t.name) && rel != "FRONTEND/TSELECT.TEX" && rel != "GLOBAL/HUDTEX.TEX" {
                        sizes.insert(h, [t.width, t.height, pic.w, pic.h]);
                    } else if (own_size || swapped(&t.name)) && !models.contains(&h) {
                        out.lines.push(line!("%s: the game draws it at its size in pixels, so it stays %dx%d (yours is %dx%d)",
                                             &t.name, t.width, t.height, pic.w, pic.h).bad());
                        pic = pic.scaled(t.width, t.height);
                    }
                }
            }
            if let Some(was) = (!own_alpha).then(|| tex::decode(&t, &buf)).flatten().filter(|w| w.min_alpha() < 250) {
                let mut alpha = was.map(|c| [c[3]; 4]);
                if (alpha.w, alpha.h) != (pic.w, pic.h) {
                    alpha = alpha.scaled(pic.w, pic.h);
                }
                pic.px.iter_mut().skip(3).step_by(4).zip(alpha.px.iter().skip(3).step_by(4)).for_each(|(a, b)| *a = *b);
                out.lines.push(line!("%s: the file has no transparency; the texture's own was kept", &t.name));
            }
            let mut want = (deep && t.bpp == 4 && (pic.w, pic.h) != (t.width, t.height)).then_some(8);
            if want.is_some_and(|b| !tex::fits(&t, pic.w, pic.h, b)) && tex::fits(&t, pic.w, pic.h, t.bpp) {
                out.lines.push(line!("%s: 256 colours at %dx%d would pass what the game's texture memory takes; kept at 16", &t.name, pic.w, pic.h));
                want = None;
            }
            match tex::replace(&mut buf, &t, &pic, want, &textures) {
                Ok(d) => {
                    // the table is read again only after a texture took a new size: that moves what follows its pack
                    if d.moved {
                        textures = tex::read_textures(&buf);
                    }
                    if d.changed {
                        out.lines.push(line!("%s: %s", &t.name, d.how));
                        out.changed.push(t.name);
                    }
                }
                Err(e) => {
                    sizes.remove(&h);
                    out.lines.push(line!("%s: %s", &short, e).bad());
                }
            }
        }
    }
    if !out.changed.is_empty() {
        let grown = buf.len() as i64 - old.len() as i64;
        out.files.push((path.clone(), buf));
        if !sizes.is_empty() {
            keep_on_screen(data, &mut out.files, &sizes)?;
        }
        if grown != 0 {
            out.lines.push(if limits::mode() == limits::Mode::Port {
                line!("%s grows by %d KB (in the port the game has %d MB of memory)", base_name(&path), grown.div_euclid(1024), limits::PORT_MEMORY >> 20)
            } else {
                line!("%s grows by %d KB (the game keeps the PS2's memory: a race has about 5 MB free for all the cars)",
                      base_name(&path), grown.div_euclid(1024))
            });
        }
    }
    Ok(out)
}
