//! A car of Underground for the 3D view, as its own game shows it: the stock parts painted, its wheels and brakes on the places
//! of its record.

use crate::convert::is_glass;
use crate::convert::wheels::{MODEL_WIDTH, Wheel, brake_depth};
use crate::donor::{self, Car, Kind};
use crate::pic::Pic;
use crate::scene::{self, Garage, How, Material, Mesh, Scene};
use crate::u1look::{REFLECTS, SHOWS};
use crate::vec3::{add, wide};
use std::sync::Arc;

/// What the car's materials show with one paint.
struct Paint<'a> {
    car: &'a Car,
    name: String,
    pic: Arc<Pic>,
    light: Option<[f32; 28]>,
    default: Option<[f32; 28]>,
    /// Glass whose picture is not known; a lamp's glass.
    blank: Arc<Pic>,
    sheen: Arc<Pic>,
}
impl Paint<'_> {
    fn of(car: &Car, rgb: [f64; 3]) -> Paint<'_> {
        let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
        let raw = |h: Option<u32>| car.light(h).map(|l| l.raw);
        Paint {
            car,
            name: format!("paint{r:02x}{g:02x}{b:02x}"),
            // the paint slot as the game composes it, else the paint alone
            pic: car.skin(rgb).unwrap_or_else(|| Arc::new(Pic::plain(4, 4, [r, g, b, 255]))),
            // the light material the paint's part names stands in the place of CARSKIN
            light: raw(donor::paint_light(&car.root, rgb)),
            default: raw(Some(crate::chunk::bhash("DEFAULT"))),
            blank: Arc::new(Pic::plain(2, 2, [40, 50, 60, 140])),
            // the game shows a lamp's glass by its reflection, which the tool's own look has not: a light sheen instead
            sheen: Arc::new(Pic::plain(2, 2, [215, 228, 240, 72])),
        }
    }
    /// Glass is see-through over what is behind it; every other picture is solid and cut by its alpha (what is clear in a
    /// wheel's or a grille's is a hole, not glass).
    fn material(&self, texture: Option<u32>, light: Option<u32>, flags: u32, corners: Vec<u32>) -> Material {
        let flags = flags & (REFLECTS | SHOWS);
        let (pic, kind) = self.car.picture(texture);
        let (own, h) = (self.car.light(light), texture.unwrap_or(0));
        let raw = own.map(|l| l.raw).or(self.default);
        let tint = own.and_then(|l| l.tint());
        let made = |name: String, pic: &Arc<Pic>, how, tint, light, shown: Option<Arc<Pic>>| Material {
            name: format!("{name}/{flags:03X}"), pic: Some(pic.clone()), corners, how, tint, donor: Some(Arc::new(Garage { light, flags, pic: shown })),
        };
        match (kind, pic) {
            (Kind::Paint, _) => made(self.name.clone(), &self.pic, How::Cut, tint, self.light.or(self.default), Some(self.pic.clone())),
            (Kind::Glass, pic) => made(format!("lampglass{h:08X}"), &self.sheen, How::Blend, None, raw, pic),
            (_, Some(pic)) => {
                let (word, how) = if own.is_some_and(|l| is_glass(&l.name)) { ("blend", How::Blend) } else { ("cut", How::Cut) };
                made(format!("{h:08X}/{word}/{:08X}", light.unwrap_or(0)), &pic, how, tint, raw, Some(pic.clone()))
            }
            // a window's slot (the Skyline's headlamp glass takes it too) gets the game's WINDOW or WINDOW2
            (_, None) => {
                let shown = texture.and_then(|h| self.car.window_picture(h)).map(Arc::new);
                let slot = donor::window_slot(h).filter(|_| shown.is_some()).map_or(String::new(), |s| format!("/{s}"));
                made(format!("glass{:08X}{slot}", light.unwrap_or(0)), &self.blank, How::Blend, tint, raw, shown)
            }
        }
    }
}

/// The stock parts at a level of detail (the car's first, when it has not that one).
pub fn body(car: &Car, lod: char, paint: [f64; 3]) -> Vec<Mesh> {
    let paint = Paint::of(car, paint);
    car.stock_parts(Some(level(car, lod))).iter().map(|s| Mesh {
        pos: s.pos.iter().map(|p| wide(*p)).collect(),
        normal: s.normal.iter().map(|n| wide(*n)).collect(),
        uv: s.uv.iter().map(|t| t.map(f64::from)).collect(),
        colour: Vec::new(),
        materials: s.materials.iter().map(|m| paint.material(m.texture, m.light, m.flags, m.tris.concat())).collect(),
    }).collect()
}
fn level(car: &Car, lod: char) -> char {
    let all = car.lods();
    if all.contains(&lod) { lod } else { all.first().copied().unwrap_or('A') }
}
/// Its wheels (true) and the brakes in them on their places: the record's.
pub fn wheels(car: &Car, lod: char) -> Vec<(bool, Mesh)> {
    let (lod, paint) = (level(car, lod), Paint::of(car, [0.0; 3]));
    let Some((wheel, at)) = car.wheel(lod).or_else(|| car.wheel(level(car, ' '))).zip(donor::car_wheels(&car.root, &car.name)) else { return Vec::new() };
    let (tyre, brake) = (Wheel::of(wheel, car, true), car.brake().map(|b| Wheel::of(b, car, false)));
    let mut out = Vec::new();
    for [x, y, z, _, width] in at {
        let width = if width > 0.0 { width } else { MODEL_WIDTH };
        // the model is a right wheel: on the left it is turned round, its brake mirrored
        let mut put = |is_tyre: bool, w: &Wheel, m: crate::convert::model::Mesh, turned: [f64; 2]| {
            let side = |v: [f64; 3]| if y > 0.0 { [v[0] * turned[0], v[1] * turned[1], v[2]] } else { v };
            out.push((is_tyre, Mesh {
                pos: m.pos.iter().map(|p| add(side(*p), [x, y, z])).collect(),
                normal: m.normal.iter().map(|n| side(*n)).collect(),
                uv: w.uv.clone(),
                colour: Vec::new(),
                materials: w.mats.iter().map(|m| paint.material(m.texture, m.light, m.flags, m.tris.concat())).collect(),
            }));
        };
        put(true, &tyre, tyre.tyre(width, 1.0), [-1.0, -1.0]);
        if let Some(b) = &brake {
            put(false, b, b.brake(brake_depth(wheel, width), width, 1.0), [1.0, -1.0]);
        }
    }
    out
}
/// The whole car, and where its tyres stand.
pub fn scene(car: &Car, lod: char, paint: [f64; 3]) -> (Scene, f64) {
    let mut all = body(car, lod, paint);
    all.extend(wheels(car, lod).into_iter().map(|w| w.1));
    let s = scene::of_meshes(&all);
    let low = s.bounds.map_or(0.0, |b| b.0[2]);
    let ground = donor::car_wheels(&car.root, &car.name).map_or(low, |at| at.iter().map(|w| w[2] - w[3]).fold(f64::INFINITY, f64::min));
    (s, ground)
}
