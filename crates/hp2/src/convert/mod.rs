//! A car of Underground made into an HP2 car, in the place of one of HP2's (the game has exactly 64 car types and no free one).
//!
//! What is made:
//! - the car's bodies A..D from the donor's stock parts at the same level of detail (or the nearest it has);
//! - its mirrors from the donor's (in the body at C and D, where HP2 draws none), its tyres and brakes from the donor's wheel
//!   and brake, the stock exhaust on the donor's exhaust markers, the number plate;
//! - its skin pictures SKIN1..9 (and the small SKINnB): an atlas of the donor's paint slot as Underground composes it at run
//!   time (the paint with its door line picture over it: panel gaps, the black plastic, grilles, trim, reflectors, lettering),
//!   its own pictures (badges laid over what is behind them, lamps) and swatches of colour; one paint a skin (HP2 has no
//!   paint, its skins are pictures);
//! - each part coloured as its light material says (the vertex colours carry it): INTERIOR and PLAINNOTHING black, WINDOWMASK
//!   (the frames round the glass) nearly black and solid, ALUMINUM 0.7; CHROME and the reflectors (black with a strong
//!   reflection) keep their picture, HP2 has no reflection to give them;
//! - the car's lamp pictures (HEADLIGHT, _ON, _DAMAGE; BRAKELIGHT, _ON, _DAMAGE) from the donor's, so the HP2 lamp slots light
//!   up and break as they did; a picture that on the disc shows another car's pixels gets pixels of its own;
//! - the windows on HP2's six window slots by where they face, the underside on CARBOTTOM;
//! - the position markers, and the volume the car is hit by, stretched with its body;
//! - in its real size the car type's wheels (position, radius) moved to the donor's; in "fit" the donor's body is scaled to the
//!   car's wheels and the physics stays as it was;
//! - with `physics` (real size only) Underground's stock car record as it is; with `engine` its engine sound; with `menu` its
//!   name and badge in the menus.
//!
//! The car's own GEOMETRY.geo starts from the game's original, so converting again does not build on the last conversion.
//! CARS/TEXTURES.tex, GLOBALB and the menus' files are shared by every car: they start from the files as they are now, and only
//! this car's parts are put back to the original first, so other cars' edits stay.
//!
//! What stays the car's: the horn, damage keys (taken from the nearest old vertex), wipers, scuffs.

mod atlas;
mod badges;
mod lamps;
mod markers;
mod menus;
pub(crate) mod model;
mod record;
pub(crate) mod wheels;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustc_hash::FxHashSet;

use crate::assets::{self, CAR_TEXTURES, GLOBALB, Pictures};
use crate::donor::{self, Car, Kind, Lamp, Solid, Specs};
use crate::geometry::Geometry;
use crate::history::under;
use crate::obj;
use crate::pic::Pic;
use crate::restore::{self, FRONTB};
use crate::stage::{self, Bytes, Files};
use crate::tex::{self, Texture};
use crate::vec3::{V3, bounds, cross, div, norm, sub, wide};
use crate::{Line, Res, bail, car, collide, colour, fault, line};
use atlas::{Atlas, Key, SkinParts, Swatch, grey, tiled};
use badges::Badges;
pub use menus::content;
pub(crate) use record::lab;
use model::{Corner, Faces, Mesh, Obj};
use wheels::{Wheel, brake_depth};

/// The paints the skins take when the game has fewer.
pub const PAINTS: [V3; 9] = [[0.62, 0.05, 0.05], [0.08, 0.16, 0.55], [0.85, 0.85, 0.82], [0.07, 0.07, 0.08], [0.75, 0.62, 0.05],
                             [0.55, 0.57, 0.6], [0.08, 0.38, 0.12], [0.85, 0.35, 0.03], [0.35, 0.05, 0.4]];
const LODS: [char; 4] = ['A', 'B', 'C', 'D'];

pub struct Options {
    /// Scaled to the replaced car's wheels; else its real size, and the wheels follow.
    pub fit: bool,
    pub wheels: bool,
    pub lights: bool,
    /// The donor's own physics (in its real size only).
    pub physics: bool,
    /// Its name in the menus: the car select's name picture, badge and texts.
    pub menu: bool,
    /// Its figures in the menus; none: they stay.
    pub specs: Option<Specs>,
    pub engine: bool,
}
impl Default for Options {
    fn default() -> Options {
        Options { fit: false, wheels: true, lights: true, physics: false, menu: true, specs: None, engine: true }
    }
}

/// The paints of the nine skins: the donor game's first, its stock gloss colours.
pub fn paints(root: &Path) -> Vec<V3> {
    let all: Vec<V3> = donor::paints(root).into_iter().map(|p| p.rgb).collect();
    if all.len() >= 9 { all[..9].to_vec() } else { PAINTS.to_vec() }
}

/// The files as they are made one step after another.
pub(crate) struct Out<'a> {
    data: &'a Path,
    files: Files,
}
impl Out<'_> {
    fn path(&self, rel: &str) -> PathBuf {
        under(self.data, rel)
    }
    fn made(&self, p: &Path) -> Option<&[u8]> {
        self.files.iter().find(|f| f.0 == p).map(|f| &f.1[..])
    }
    /// The file as made so far, else the game's.
    fn now(&self, rel: &str) -> Res<Vec<u8>> {
        let p = self.path(rel);
        self.made(&p).map_or_else(|| Ok(stage::read(&p)?.to_vec()), |b| Ok(b.to_vec()))
    }
    fn put(&mut self, rel: &str, b: Vec<u8>) {
        self.put_at(self.path(rel), b);
    }
    fn put_at(&mut self, p: PathBuf, b: Vec<u8>) {
        match self.files.iter_mut().find(|f| f.0 == p) {
            Some(f) => f.1 = b,
            None => self.files.push((p, b)),
        }
    }
    fn add(&mut self, files: Files) {
        files.into_iter().for_each(|(p, b)| self.put_at(p, b));
    }
}

/// Where a point of the donor comes to stand.
pub(crate) struct Place {
    scale: f64,
    by: V3,
}
impl Place {
    fn of(&self, p: V3) -> V3 {
        std::array::from_fn(|k| p[k] * self.scale + self.by[k])
    }
}

/// Pictures that are no part of the skin.
fn special(name: &str) -> bool {
    name.starts_with("WINDOW") || name == "CARBOTTOM" || name == "DRIVER" || name.contains("ENGINE") || name.ends_with("_TIRE")
}
/// A light material of see-through glass.
pub fn is_glass(light: &str) -> bool {
    let n = light.to_uppercase();
    !n.contains("MASK") && ["WINDSHIELD", "GLASS", "WINDOW", "CLEAR"].iter().any(|k| n.contains(k))
}
/// HP2's window slot of a triangle that faces so. A windscreen leans back and faces up more than forward: whatever faces
/// forward or back more than sideways is the windscreen or the rear window, the rest the side windows.
fn window_slot(n: V3, middle: V3, half: f64) -> &'static str {
    match (n[0].abs() > n[1].abs(), n[0] > 0.0, middle[1] > 0.0, middle[0] > half) {
        (true, true, ..) => "WINDOW_FRONT",
        (true, false, ..) => "WINDOW_REAR",
        (_, _, true, true) => "WINDOW_LEFT_FRONT",
        (_, _, true, false) => "WINDOW_LEFT_REAR",
        (_, _, false, true) => "WINDOW_RIGHT_FRONT",
        (_, _, false, false) => "WINDOW_RIGHT_REAR",
    }
}

/// What the donor's parts are made into faces with.
struct Maker<'a> {
    donor: &'a Car,
    car: &'a str,
    /// <CAR>_SKIN1.
    skin: String,
    atlas: Atlas,
    badges: Badges,
    parts: SkinParts,
    place: Place,
    lights: bool,
    /// The lamps that have slots of their own on the body.
    lamps: Vec<Lamp>,
}
impl Maker<'_> {
    /// Parts of the body; `glass`: the windows' light material in the solid they go to.
    fn body(&mut self, parts: &[&Solid], glass: i32) -> Faces {
        let (mut out, mut windows) = (Faces::default(), Vec::new());
        let donor = self.donor;
        for part in parts {
            let n = part.pos.len();
            let shade = |c: &[u8; 4]| {
                let c = [c[0], c[1], c[2]].map(|c| c as f32 / 255.0);
                ((c[0] + c[1] + c[2]) / 3.0) as f64
            };
            let mesh = Mesh {
                pos: part.pos.iter().map(|p| self.place.of(wide(*p))).collect(),
                normal: if part.normal.is_empty() { vec![[0.0; 3]; n] } else { part.normal.iter().map(|n| wide(*n)).collect() },
                shade: if part.colour.is_empty() { vec![1.0; n] } else { part.colour.iter().map(shade).collect() },
            };
            let none = vec![[0f32; 2]; if part.uv.is_empty() { n } else { 0 }];
            let uv = if part.uv.is_empty() { &none } else { &part.uv };
            let own = |k: usize| [uv[k][0] as f64, (1.0 - uv[k][1]) as f64];
            let up = part.name.to_uppercase();
            let of_lamp = up.contains("HEADLIGHT") || up.contains("BRAKELIGHT");
            for m in part.materials.iter().filter(|m| !m.tris.is_empty()) {
                let (pic, kind) = donor.picture(m.texture);
                let name = m.texture.and_then(|h| donor.texture_name(h)).unwrap_or_default().to_uppercase();
                if name.starts_with("DRIVER") || name.contains("ENGINE") {
                    continue;
                }
                // the light material says how Underground draws the part: its colour multiplies the picture (DULLPLASTIC as it
                // is, ALUMINUM 0.7, INTERIOR and PLAINNOTHING black); a mirror-like one (CHROME, the reflectors: black with a
                // strong reflection) keeps its picture as it is, HP2 has no reflection to give it
                let light = donor.light(m.light);
                let tint = light.and_then(|l| l.tint());
                let texture = m.texture.unwrap_or(0);
                let mut tris = m.tris.clone();
                if kind == Kind::Texture {
                    // the badges not on the paint, each with a picture of its own; one that shows nothing is left out
                    let of: Vec<_> = tris.iter().map(|t| self.badges.get(texture, t, &part.pos)).collect();
                    let mut met: Vec<usize> = Vec::new();
                    of.iter().flatten().flatten().for_each(|b| if !met.contains(b) { met.push(*b) });
                    for b in met {
                        let mine: Vec<_> = tris.iter().zip(&of).filter(|(_, o)| **o == Some(Some(b))).map(|(t, _)| *t).collect();
                        let at = |k: usize| self.atlas.at(Key::Badge(b), self.badges.list[b].uv(uv[k]));
                        out.put(&self.skin, &mine, &mesh, at, true, tint);
                    }
                    tris = tris.into_iter().zip(of).filter(|(_, o)| o.is_none()).map(|(t, _)| t).collect();
                }
                let glassy = light.map(|l| is_glass(&l.name));
                match kind {
                    // the paint slot as Underground composes it; its vertex colour darkens (0 none, 1 black: the bonnet ~0,
                    // the sills ~0.3) and the part is lit like the paint
                    Kind::Paint => {
                        let lit = light.is_none_or(|l| !l.mirror());
                        for (tris, colour) in self.parts.one_texel(&tris, uv) {
                            // a part all on one texel of a trim's colour (the 240SX's mouldings: the skin's last row) takes a
                            // swatch: in the region, drawn smaller, the texel is mixed with the paint beside it
                            match colour {
                                None => tiled(&mut out, &self.atlas, Key::Skin, &tris, &mesh, uv, &self.skin, lit, tint),
                                Some(c) => {
                                    let t = tint.unwrap_or([1.0; 3]);
                                    let (key, rest) = grey(std::array::from_fn(|k| t[k] * c[k]));
                                    let at = self.atlas.swatch(key);
                                    out.put(&self.skin, &tris, &mesh, |_| at, lit, Some(rest));
                                }
                            }
                        }
                    }
                    Kind::Texture if self.atlas.has(Key::Own(texture)) => {
                        // a badge lies on the paint (its see-through part is the paint) and is lit like it
                        let lit = self.atlas.decals.contains(&texture);
                        tiled(&mut out, &self.atlas, Key::Own(texture), &tris, &mesh, uv, &self.skin, lit, tint);
                    }
                    _ if name == "CARBOTTOM" => out.put("CARBOTTOM", &tris, &mesh, own, false, None),
                    Kind::Glass => {
                        let (label, at) = lamps::glass(pic.as_deref(), glass);
                        out.put(&label, &tris, &mesh, |_| at, false, None);
                    }
                    Kind::Slot if self.lights => {
                        // HP2 has no centre slot; Underground draws the same picture on every side, so the left one's will do
                        let (lamp, side) = donor.slot_of(texture).unwrap();
                        let side = if side == "CENTRE" { "LEFT" } else { side };
                        out.put(&format!("{}_{}_{side}", self.car, lamp.name()), &tris, &mesh, own, false, None);
                        if !self.lamps.contains(&lamp) {
                            self.lamps.push(lamp);
                        }
                    }
                    Kind::Unknown if !of_lamp && glassy == Some(false) => {
                        // a solid part on the window pictures (WINDOWMASK: the black frames round the glass); another material
                        // (the Civic's black panel under its windscreen: DULLPLASTIC) shows the picture's texel
                        let mut tint = tint.unwrap_or([1.0; 3]);
                        let win = m.texture.and_then(|h| donor.window_picture(h));
                        if let Some(p) = win.filter(|_| light.is_some_and(|l| !l.name.to_uppercase().contains("MASK"))) {
                            let at = |k: usize, n: usize| {
                                let all = tris.iter().flatten().map(|&v| uv[v as usize][k].rem_euclid(1.0) as f64);
                                let mut all: Vec<f64> = all.collect();
                                all.sort_by(f64::total_cmp);
                                let (a, b) = (all[(all.len() - 1) / 2] as f32, all[all.len() / 2] as f32);
                                (((a + b) / 2.0) as f64 * n as f64) as usize
                            };
                            let c = p.at(at(0, p.w).min(p.w - 1), at(1, p.h).min(p.h - 1));
                            tint = std::array::from_fn(|k| tint[k] * c[k] as f64 / 255.0);
                        }
                        let (key, rest) = grey(tint);
                        let at = self.atlas.swatch(key);
                        out.put(&self.skin, &tris, &mesh, |_| at, false, Some(rest));
                    }
                    _ if name.starts_with("WINDOW") || kind == Kind::Unknown && !of_lamp => {
                        let corner = |k: u32| Corner { p: mesh.pos[k as usize], n: mesh.normal[k as usize], uv: own(k as usize), shade: None };
                        windows.extend(tris.iter().map(|t| t.map(corner)));
                    }
                    Kind::Unknown => {
                        // the lamps' clear glass
                        if glassy == Some(true) {
                            let (label, at) = lamps::glass(None, glass);
                            out.put(&label, &tris, &mesh, |_| at, false, None);
                        }
                    }
                    _ if pic.is_some() => {
                        let at = self.atlas.swatch(Swatch::Paint);
                        out.put(&self.skin, &tris, &mesh, |_| at, false, None);
                    }
                    _ => out.put(&self.skin, &tris, &mesh, own, false, None),
                }
            }
        }
        let middle = |c: &[Corner; 3]| div(crate::vec3::add(crate::vec3::add(c[0].p, c[1].p), c[2].p), 3.0);
        if let Some((lo, hi)) = bounds(windows.iter().map(middle)) {
            let half = (lo[0] + hi[0]) / 2.0;
            for c in windows {
                let n = cross(sub(c[1].p, c[0].p), sub(c[2].p, c[0].p));
                out.add(window_slot(n, middle(&c), half), (c, None));
            }
        }
        out
    }
    /// Triangles of a wheel or a brake, each with its own picture of the skin.
    fn turning(&self, w: &Wheel, mesh: &Mesh) -> Faces {
        let mut out = Faces::default();
        for m in &w.mats {
            if let Some(key) = m.texture.map(Key::Own).filter(|k| self.atlas.has(*k)) {
                let tint = self.donor.light(m.light).and_then(|l| l.tint());
                out.put(&self.skin, &m.tris, mesh, |k| self.atlas.at(key, w.uv[k]), false, tint);
            }
        }
        out
    }
}

/// The donor's pictures the skin has room for, and which of them lie over the paint.
fn pictures(donor: &Car, lods: &[char], paint: V3, badges: &Badges, wheels: bool) -> Res<(Vec<(Key, Arc<Pic>)>, FxHashSet<u32>)> {
    let (mut all, mut decals) = (Vec::<(Key, Arc<Pic>)>::new(), FxHashSet::default());
    let mut put = |k: Key, p: Arc<Pic>| if !all.iter().any(|a| a.0 == k) { all.push((k, p)) };
    for part in lods.iter().flat_map(|l| donor.stock_parts(Some(*l))) {
        for m in &part.materials {
            let (Some(h), (Some(p), Kind::Texture)) = (m.texture, donor.picture(m.texture)) else { continue };
            if special(&donor.texture_name(h).unwrap_or_default().to_uppercase()) {
                continue;
            }
            if donor.light(m.light).is_some_and(|l| l.name == "DECAL") && p.min_alpha() < 255 {
                decals.insert(h);
            }
            put(Key::Own(h), p);
        }
    }
    put(Key::Skin, donor.skin(paint).unwrap());
    badges.met().into_iter().for_each(|b| put(Key::Badge(b), badges.list[b].pic.clone()));
    if wheels {
        // the stock wheel (tyre, rim and hub in one part, all on <CAR>_TIRE): its picture goes into the skin. HP2's <CAR>_TIRE
        // pictures are shared between cars (VANQUISH_TIRE shows DIABLO_TIRE's pixels, as do the Elise's, the Holden's and the
        // TS50's), so changing one would change the others' wheels too. The stock brake (disc and calliper) shows through the
        // rim's spokes
        for m in lods.iter().filter_map(|l| donor.wheel(*l)).chain(donor.brake()).flat_map(|s| &s.materials) {
            if let (Some(h), Some(p)) = (m.texture, donor.picture(m.texture).0) {
                put(Key::Own(h), p);
            }
        }
    }
    Ok((all, decals))
}

/// The box of a car's body.
fn body_box(geo: &Geometry, car: &str) -> Res<(V3, V3)> {
    geo.solid(&format!("{car}_A")).and_then(|s| bounds(obj::solid_points(s))).ok_or_else(|| fault!("%s has no body", car))
}

/// The donor's car in the place of `target`: the files' new bytes, nothing written.
pub fn convert(data: &Path, target: &str, donor: &Car, opts: &Options, log: &mut dyn FnMut(Line)) -> Res<Files> {
    let car = &target.to_uppercase()[..];
    let mut out = Out { data, files: Files::new() };
    let geo_path = assets::car_file(data, car)?;
    let was = Geometry::read(&restore::source(&geo_path)?)?;
    let names = Pictures::of_cars(data)?;
    // the car's own wheels as the game has them: an earlier conversion may have moved them
    let disc = under(data, GLOBALB);
    let record = |b: Bytes| -> Res<Option<car::CarType>> { Ok(car::car_type(&car::records(&b)?, car).cloned()) };
    let record = match record(restore::source(&disc)?)? {
        Some(r) => r,
        None => record(stage::read(&disc)?)?.ok_or_else(|| fault!("%s has no car type record", car))?,
    };
    let pack = under(data, CAR_TEXTURES);
    let mut buf = stage::read(&pack)?.to_vec();
    let disc_pack = restore::original(&pack)?;
    restore::unshare(&mut buf, disc_pack.as_ref().map(|b| &b[..]), car, log)?;
    if let Some(b) = &disc_pack {
        restore::own_pictures_back(&mut buf, b, car, &restore::LAMPS, log)?;
    }
    let textures = tex::read_textures(&buf);
    let find = |n: String| textures.iter().rfind(|t| t.name.eq_ignore_ascii_case(&n));

    let Some(own) = donor::car_wheels(&donor.root, &donor.name) else { bail!("%s has no car record", &donor.name) };
    let faces = donor::wheel_faces(&donor.root, &donor.name).unwrap();
    let (xf, xr, z) = (own[0][0], own[2][0], (own[0][2] + own[2][2]) / 2.0);
    log(line!("donor %s: wheels from its car record: x %.3f and %.3f, half track %.3f, z %.3f, radius %.3f",
              &donor.name, xf, xr, own[0][1].abs(), z, own[0][3]));
    let paints = paints(&donor.root);
    log(line!("skins: the donor's first %d paints", paints.len()));
    let place = if opts.fit {
        let w = record.wheels();
        let (front, rear) = (w[0][0], w[2][0]);
        let k = (front - rear) / (xf - xr);
        log(line!("fit: the donor scaled %.3f to the target's wheelbase %.2f m", k, front - rear));
        Place { scale: k, by: [front - xf * k, 0.0, (w[0][2] + w[2][2]) / 2.0 - z * k] }
    } else {
        Place { scale: 1.0, by: [0.0; 3] }
    };

    // the skin's picture: the donor's own that the body parts show, and its paint slot as Underground composes it (the paint
    // with the door line picture: that is where the trim, grille, reflectors and lettering are drawn)
    let lods = donor.lods();
    let Some(near) = lods.first().copied() else { bail!("%s has no body", &donor.name) };
    let Some(parts) = SkinParts::of(donor) else { bail!("%s has no skin of its own", &donor.name) };
    let badges = Badges::of(donor, &lods, &parts);
    let (shown, decals) = pictures(donor, &lods, paints[0], &badges, opts.wheels)?;
    let Some(skin) = find(format!("{car}_SKIN1")) else { bail!("%s has no skin of its own to paint", car) };
    let atlas = Atlas::new(skin.width, skin.height, shown, decals);
    let as_u1 = atlas.region(Key::Skin).map(|r| line!("; the paint slot as U1 composes it (door lines, trim, grilles) at %dx%d", r.w, r.h));
    log(line!("skin atlas %dx%d: %d pictures, %d swatches%s", skin.width, skin.height, atlas.regions.len(), 6, as_u1.unwrap_or_default()));
    let mut make = Maker { donor, car, skin: format!("{car}_SKIN1"), atlas, badges, parts, place, lights: opts.lights, lamps: Vec::new() };

    let mut to = Obj::new();
    // the brake lamps lit as the car's own are: its stock lamp strips' vertex level (the Vanquish's 23 of 31, not the plain
    // 15), so their ON picture is as bright as its own
    if let Some(l) = was.solid(&format!("{car}_A")).and_then(|s| lamps::level(s, &names.names, car, Lamp::Brake)) {
        to.levels.extend(["LEFT", "RIGHT"].map(|side| (format!("{car}_BRAKELIGHT_{side}"), l)));
        log(line!("lamps: brake lights at the vertex level %d of 31, as %s's own", (l * 31.0).round_ties_even(), car));
    }
    // HP2 draws the mirrors as solids of their own at the levels A and B, at C and D not at all
    let mirrors: Vec<String> = was.solids().iter().map(|s| s.full_name()).filter(|n| n.contains("SIDE_MIRROR")).collect();
    let is_mirror = |s: &&Solid| s.name.to_uppercase().contains("SIDE_MIRROR");
    for (i, lod) in LODS.into_iter().enumerate() {
        let Some(solid) = was.solid(&format!("{car}_{lod}")) else { continue };
        let theirs = if lods.contains(&lod) { lod } else { lods[i.min(lods.len() - 1)] };
        let mut parts = donor.stock_parts(Some(theirs));
        if i < 2 && !mirrors.is_empty() {
            parts.retain(|p| !is_mirror(p));
        }
        to.put(&solid.name(), &make.body(&parts, lamps::window_light(solid)));
    }
    for side in ["LEFT", "RIGHT"] {
        let name = format!("{car}_SIDE_MIRROR_{side}");
        let start = format!("{}_KIT00_{side}_SIDE_MIRROR", donor.name);
        let mut parts = donor.stock_parts(Some(near));
        parts.retain(|p| p.name.to_uppercase().starts_with(&start));
        if mirrors.contains(&name) && !parts.is_empty() {
            to.put(&name, &make.body(&parts, -1));
        }
    }
    let s = make.place.scale;
    let drawn = opts.wheels.then(|| {
        // HP2 draws the front model on the rear wheels when the car has no rear one
        let rear = was.solid(&format!("{car}_TIRE_REAR_A")).is_some();
        [own[0][4], own[if rear { 2 } else { 0 }][4]]
    });
    let mut discs = false;
    if let (Some(drawn), Some(first)) = (drawn, donor.wheel(near)) {
        const ENDS: [&str; 2] = ["FRONT", "REAR"];
        // tyres as Underground draws them (Speed.exe 0x56f9b2): the model's own radius, its y (a right wheel: the outer face
        // at 0, inwards +y) stretched by the record's width / 0.184 and centred on the wheel; the outer face then goes to the
        // record's place by each wheel's DrawY
        for lod in ['A', 'B', 'C'] {
            let wheel = Wheel::of(donor.wheel(lod).unwrap_or(first), donor, true);
            for (end, width) in ENDS.into_iter().zip(drawn) {
                let name = format!("{car}_TIRE_{end}_{lod}");
                if was.solid(&name).is_some() {
                    to.put(&name, &make.turning(&wheel, &wheel.tyre(width, s)));
                    discs |= wheel.mats.iter().any(|m| m.disc && m.texture.is_some_and(|h| make.atlas.has(Key::Own(h))));
                }
            }
        }
        // the stock brake behind the rim's spokes where Underground draws it, its disc a real circle; HP2 draws the right one
        // and mirrors it in y for the left
        if let Some(brake) = donor.brake() {
            let brake = Wheel::of(brake, donor, false);
            for (i, (end, width)) in ENDS.into_iter().zip(drawn).enumerate() {
                let name = format!("{car}_BRAKE_{end}");
                if was.solid(&name).is_some() {
                    to.put(&name, &make.turning(&brake, &brake.brake(brake_depth(first, own[2 * i][4]), width, s)));
                }
            }
            log(line!("brake: the donor's stock disc and calliper where U1 puts them (its wheel's brake marker, %.1f cm in from the \
                       outer face), the disc a solid circle", 100.0 * brake_depth(first, own[0][4])));
        }
        let radius = first.pos.iter().map(|p| p[0].abs()).fold(0.0, f32::max) as f64 * s;
        let [front, rear] = [own[0][4], own[2][4]].map(|w| 1000.0 * w);
        let one = match was.solid(&format!("{car}_TIRE_REAR_A")) {
            Some(_) => Line::default(),
            None => line!(" (%s has one tyre model: the rear ones drawn %.0f mm wide too)", car, front),
        };
        log(line!("tyres: as U1 draws them: %.3f m radius, %.0f / %.0f mm wide, the outer faces at %.3f / %.3f m%s",
                  radius, front, rear, faces[0].abs(), faces[2].abs(), one));
    }
    if let Some((name, plate)) = plate(donor, &was, car, &names, &make.place, log) {
        to.put(&name, &plate);
    }

    let mut geo = was.clone();
    // (the lamps' and windows' slots the car's own geometry has not are known by their names: the game fills them in every car)
    for l in obj::import_obj(&mut geo, obj::parse_obj(&to.text)?, &names.hashes, None)? {
        let s = l.to_string();
        if s.contains("skipped") || s.contains("light material") {
            log(l);
        }
    }
    // the markers and the volume the car is hit by moved with the body's box, which has the mirrors only where the car's has
    // them
    let mut parts = donor.stock_parts(Some(near));
    parts.retain(|p| mirrors.is_empty() || !is_mirror(p));
    let new = bounds(parts.iter().flat_map(|p| &p.pos).map(|p| make.place.of(wide(*p)))).ok_or_else(|| fault!("%s has no body", &donor.name))?;
    let old = body_box(&was, car)?;
    markers::moved(&mut geo, old, new, donor, near, &make.place, log);
    let mut geo = geo.write();
    let volumes: Vec<String> = collide::volumes(&geo)?.into_iter().map(|v| v.name).collect();
    let own_volume = |n: &&String| n.eq_ignore_ascii_case(&format!("{car}_CV"));
    match volumes.iter().find(own_volume).or_else(|| volumes.iter().find(|n| n.to_uppercase().ends_with("_CV"))) {
        Some(name) => {
            let size = |v: &collide::Volume| {
                let b = bounds(v.vertices.iter().map(|v| wide(*v))).unwrap_or_default();
                sub(b.1, b.0)
            };
            let before = size(&collide::volume(&geo, name)?.unwrap());
            let after = size(&collide::fit(&mut geo, name, old, new)?.unwrap());
            log(line!("collision: %s from %.2f x %.2f x %.2f m to %.2f x %.2f x %.2f m, with the body's box",
                      name, before[0], before[1], before[2], after[0], after[1], after[2]));
        }
        None => log(line!("collision: %s has no collision volume, nothing to fit", car)),
    }
    Geometry::read(&geo)?;
    out.put_at(geo_path, geo);

    let mut changed = Vec::new();
    for k in 1..=9 {
        let mut whole = None;
        for t in [format!("{car}_SKIN{k}"), format!("{car}_SKIN{k}B")].into_iter().filter_map(find) {
            let p = whole.get_or_insert_with(|| make.atlas.picture(paints[(k - 1) % paints.len()], donor, &make.badges));
            tex::encode_into(&mut buf, t, &p.scaled(t.width, t.height), false)?;
            changed.push(t.name.clone());
        }
    }
    if opts.lights {
        let disc_pack = disc_pack.map_or_else(|| stage::read(&pack), Ok)?;
        changed.extend(lamp_pictures(&mut buf, &textures, &disc_pack, car, donor, &make.lamps, log)?);
    }
    if discs {
        log(line!("wheels: the donor's stock wheel in the skin; its see-through inner disc drawn as a solid circle"));
    }
    log(line!("pictures changed: %s", changed.join(", ")));
    out.put(CAR_TEXTURES, buf);

    let w = record::Wheels { at: own, faces, drawn };
    record::wheels_and_physics(&mut out, car, &record.name(), donor, opts, &w, log)?;
    record::plate(&mut out, car, donor, log)?;
    record::colours(&mut out, car, &paints, log)?;
    if opts.engine {
        record::engine(&mut out, car, donor, log)?;
    }
    if opts.menu {
        menus::pictures(&mut out, car, donor, log)?;
    }
    if opts.menu || opts.specs.is_some() {
        menus::texts(&mut out, car, donor, opts.menu, opts.specs.as_ref(), log)?;
    }
    Ok(out.files)
}

/// The donor's own plate as Underground lays it: its quad (US size, 0.30 x 0.14 m, the whole picture) hung from the marker by
/// its top edge, tilted as the marker is (up, side, facing), on the car's own plate material. Answers the solid it goes to.
fn plate(donor: &Car, was: &Geometry, car: &str, names: &Pictures, place: &Place, log: &mut dyn FnMut(Line)) -> Option<(String, Faces)> {
    let name = format!("{car}_LICENSE_PLATE_REAR");
    let solid = was.solid(&name).or_else(|| was.solids().iter().find(|s| s.full_name() == name))?;
    let texture = solid.entries.first().and_then(|e| solid.textures.get(e.texture() as usize))?;
    let (frame, quad) = (donor.marker_frame("REAR_LICENSE_PLATE")?, donor.plate_model()?);
    let [up, side, facing, at] = frame.map(|r| wide([r[0], r[1], r[2]]));
    let hung = |q: &V3| place.of(std::array::from_fn(|k| at[k] + q[2] * up[k] + q[1] * side[k] - q[0] * facing[k]));
    let mesh = Mesh { pos: quad.pos.iter().map(hung).collect(), normal: vec![div(facing, norm(facing)); quad.pos.len()], shade: Vec::new() };
    let mut out = Faces::default();
    out.put(&obj::texture_label(Some(*texture), &names.names), &quad.tris, &mesh, |k| [quad.uv[k][0], 1.0 - quad.uv[k][1]], false, None);
    let (lo, hi) = bounds(quad.pos.iter().copied())?;
    log(line!("plate: %s's own plate (%.2f x %.2f m) on the marker, tilted %.0f degrees back",
              &donor.name, hi[1] - lo[1], hi[2] - lo[2], up[0].atan2(up[2]).to_degrees()));
    Some((solid.full_name(), out))
}

/// The donor's lamps on the car's own lamp pictures; answers the names of those that took them. old: the pack with the game's
/// own pictures, not the last conversion's.
fn lamp_pictures(
    buf: &mut [u8], textures: &[Texture], old: &[u8], car: &str, donor: &Car, slots: &[Lamp], log: &mut dyn FnMut(Line),
) -> Res<Vec<String>> {
    let mut changed = Vec::new();
    let old_textures = tex::read_textures(old);
    for lamp in Lamp::BOTH {
        let what = match lamp {
            Lamp::Head => "headlights",
            Lamp::Brake => "brake lights",
        };
        if !slots.contains(&lamp) {
            // the Skyline's: pictures of its own on the body, not the slots a lamp's states go through
            log(line!("lamps: %s's %s are part of its body's picture, they do not change", &donor.name, line!(what)));
            continue;
        }
        let mut shown = lamps::STATES.map(|s| donor.lamp_picture(lamp, s));
        let Some(off) = shown[0].clone() else { continue };
        let is = |t: &&Texture, state: usize| lamps::lamp_of(car, t.hash) == Some((lamp, state));
        let stock = [0, 1, 2].map(|s| old_textures.iter().rfind(|t| is(t, s)).and_then(|t| tex::shown(t, old, 0)));
        let dim = if lamp == Lamp::Brake { lamps::off_dim(&shown, &stock) } else { 1.0 };
        if dim < 1.0 {
            log(line!("lamps: %s's brake lights OFF and broken at %.2f, so they are as much darker than ON as %s's own", &donor.name, dim, car));
        }
        let broken = shown[2].take().unwrap_or_else(|| {
            // none of its own (Underground's cars do not break): its OFF one, as much darker as the car's own broken lamp is
            let k = lamps::broken_dim(&stock);
            log(line!("lamps: no picture of broken %s for %s, its OFF one at %.2f", line!(what), &donor.name, k));
            lamps::dimmed(&off, k)
        });
        shown[0] = Some(lamps::dimmed(&off, dim));
        shown[2] = Some(lamps::dimmed(&broken, dim));
        for t in textures {
            let state = lamps::lamp_of(car, t.hash).filter(|l| l.0 == lamp).map(|l| l.1);
            if let Some(p) = state.and_then(|s| shown[s].as_ref()) {
                tex::encode_into(buf, t, &p.scaled(t.width, t.height), false)?;
                changed.push(t.name.clone());
            }
        }
    }
    Ok(changed)
}

/// A conversion made before on the game's files as they are now (before: GLOBALB as it was then). Only the car's own parts go
/// in: what changed in the shared files since (another car, a text) stays.
pub fn carried_over(data: &Path, target: &str, made: &[(PathBuf, Bytes)], before: &[u8], log: &mut dyn FnMut(Line)) -> Res<Files> {
    let car = &target.to_uppercase()[..];
    let mut out = Out { data, files: made.iter().map(|(p, b)| (p.clone(), b.to_vec())).collect() };
    let of = |rel: &str| made.iter().find(|m| m.0 == under(data, rel)).map(|m| &m.1);
    let now = |rel: &str| Ok::<_, crate::Fault>(stage::read(&under(data, rel))?.to_vec());
    if let Some(b) = of(CAR_TEXTURES) {
        let mut buf = now(CAR_TEXTURES)?;
        restore::unshare(&mut buf, Some(b), car, log)?;
        restore::own_pictures_back(&mut buf, b, car, &restore::OWN_KINDS, log)?;
        out.put(CAR_TEXTURES, buf);
    }
    if let Some(b) = of(GLOBALB) {
        let mut buf = colour::without(&now(GLOBALB)?, car)?;
        restore::record_over(&mut buf, b, before, car)?;
        restore::skins_back(&mut buf, b, car)?;
        restore::plate_back(&mut buf, b, car)?;
        out.put(GLOBALB, buf);
    }
    let back = stage::originals(made.to_vec(), || restore::menus_back(data, &[car.into()], log))?;
    let front = under(data, FRONTB);
    for (p, _) in made.iter().filter(|m| m.0 == front || m.0.extension().is_some_and(|e| e == "lang")) {
        let new = back.iter().find(|b| b.0 == *p).map(|b| b.1.clone());
        out.put_at(p.clone(), new.map_or_else(|| Ok::<_, crate::Fault>(stage::read(p)?.to_vec()), Ok)?);
    }
    if let Some(b) = of("index.txt") {
        let mut text = now("index.txt")?;
        let lines = |b: &[u8]| b.split(|c| *c == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l).to_vec()).collect::<Vec<_>>();
        let have = lines(&text);
        for l in lines(b).into_iter().filter(|l| !l.is_empty() && !have.contains(l)) {
            text.extend(l);
            text.push(b'\n');
        }
        out.put("index.txt", text);
    }
    Ok(out.files)
}
