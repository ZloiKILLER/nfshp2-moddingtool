//! The lamps: their pictures OFF, ON and broken, how bright they are, and their glass.

use crate::chunk::bhash;
use crate::donor::{Lamp, State};
use crate::geometry::Solid;
use crate::num;
use crate::obj::Names;
use crate::pic::Pic;

pub const STATES: [State; 3] = [State::Off, State::On, State::Broken];
/// The ends of a car's lamp pictures' names, and the state each shows.
const ENDS: [(&str, usize); 6] = [("", 0), ("_LEFT", 0), ("_RIGHT", 0), ("_ON", 1), ("_DAMAGE", 2), ("_DAMAGE0", 2)];

/// The lamp and the state (of STATES) a car's picture shows. By the hash: the pack keeps names cut at 23 characters
/// (MURCIELAGO_BRAKELIGHT_D).
pub fn lamp_of(car: &str, hash: u32) -> Option<(Lamp, usize)> {
    let of = |l: Lamp| ENDS.iter().find(|(e, _)| bhash(&format!("{car}_{}{e}", l.name())) == hash).map(|e| (l, e.1));
    Lamp::BOTH.into_iter().find_map(of)
}

/// The vertex level (0..1) of the car's own strips of that lamp in its stock body.
pub fn level(body: &Solid, names: &Names, car: &str, lamp: Lamp) -> Option<f64> {
    let start = format!("{car}_{}", lamp.name());
    let mut all = Vec::new();
    for (e, s) in body.entries.iter().zip(&body.strips) {
        let picture = usize::try_from(e.texture()).ok().and_then(|i| body.textures.get(i)).and_then(|h| names.get(h));
        if picture.is_some_and(|n| n.to_uppercase().starts_with(&start)) {
            all.extend(s.verts.iter().map(|v| v.rgba).map(|c| ((c & 31) + ((c >> 5) & 31) + ((c >> 10) & 31)) as f64 / 3.0));
        }
    }
    (!all.is_empty()).then(|| num::mean(&all) / 31.0)
}

/// How bright a lamp picture's lit part is: the 90th percentile of its pixels' brightest channel.
fn bright(p: &Pic) -> f64 {
    let lit = p.pixels().filter(|c| c[3] > 0).map(|c| c[0].max(c[1]).max(c[2]) as f64);
    num::percentile(lit, 0.9).unwrap_or(0.0)
}
/// How much the donor's OFF picture is darkened (1: not at all) so that OFF is as much darker than ON as the car's own pair is
/// (the Vanquish: 0.43). Underground's OFF brake light is the plain lit red, nearly as bright as its ON, and HP2 draws lamps
/// unlit: it looked always on.
pub fn off_dim(donor: &[Option<Pic>; 3], stock: &[Option<Pic>; 3]) -> f64 {
    let [Some(off), Some(on), _] = donor else { return 1.0 };
    let [Some(a), Some(b), _] = stock else { return 1.0 };
    let (b, off) = (bright(b), bright(off));
    if b <= 0.0 || off <= 0.0 { 1.0 } else { (bright(a) / b * bright(on) / off).min(1.0) }
}
/// How much darker the car's own broken lamp is than its OFF one, on the mean; 0.5 to 0.8 (it has to show).
pub fn broken_dim(stock: &[Option<Pic>; 3]) -> f64 {
    let mean = |p: &Pic| p.pixels().map(|c| c[0] as u64 + c[1] as u64 + c[2] as u64).sum::<u64>() as f64 / (p.w * p.h * 3) as f64;
    let [Some(off), _, Some(broken)] = stock else { return 0.6 };
    let off = mean(off);
    if off <= 0.0 { 0.6 } else { (mean(broken) / off).clamp(0.5, 0.8) }
}
pub fn dimmed(p: &Pic, k: f64) -> Pic {
    let of = |c: u8| (c as f64 * k + 0.5).clamp(0.0, 255.0) as u8;
    p.map(|[r, g, b, a]| [of(r), of(g), of(b), a])
}

// Underground draws the lamps' glass with a picture (<CAR>_KIT00_<KIND>_GLASS_OFF) that is added or laid over by its alpha,
// and a strong reflection (light materials HEADLIGHTGLASS, BRAKELIGHTGLASS): most are clear, some brake lights' dark (the
// Celica's, the RSX's, the Supra's). HP2's cars have no lamp glass, only windows: GLOBALB's WINDOW, black at 146, see-through,
// with the reflection pass of their light material. So a dark glass takes WINDOW's picture and a clear one a clear texel of
// GLOBALB's HEADLIGHTGLOW (its corners: alpha 0, one level), both pinned on one texel: the reflection is all that shows of a
// clear one. Its picture has to be one the game draws see-through (IsAnySemitransparencyFlag): on the skin it drew black.
/// The material of a lamp's glass and the place in its picture; blended as the windows are (flags 0xc180, after the body) with
/// their light material, the solid's `light`th.
pub fn glass(pic: Option<&Pic>, light: i32) -> (String, [f64; 2]) {
    let dark = pic.is_some_and(|p| {
        let most = |x: Option<f64>, than: f64| x.is_some_and(|x| x < than);
        let seen = p.pixels().filter(|c| c[3] >= 64).map(|c| c[0].max(c[1]).max(c[2]) as f64);
        !most(num::median(p.pixels().map(|c| c[3] as f64)), 64.0) && most(num::median(seen), 128.0)
    });
    let (name, at) = if dark { ("WINDOW", 64.5 / 128.0) } else { ("HEADLIGHTGLOW", 2.5 / 64.0) };
    (format!("{name}__fC180__l{light}__n1"), [at, 1.0 - at])
}

/// The side windows' light material on the stock cars.
const WINDOW_LIGHT: u32 = 0x09A915B2;
/// The place of the windows' light material in a solid's table (the side windows' one, else its glass strips' most common),
/// or -1.
pub fn window_light(s: &Solid) -> i32 {
    if let Some(i) = s.light_materials.iter().position(|l| *l == WINDOW_LIGHT) {
        return i as i32;
    }
    let glass = s.entries.iter().zip(&s.strips).filter(|(e, st)| e.flags() & 0x8000 != 0 && st.light_material >= 0);
    let mut all: Vec<i32> = glass.map(|(_, st)| st.light_material).collect();
    all.sort();
    all.chunk_by(|a, b| a == b).rev().max_by_key(|c| c.len()).map_or(-1, |c| c[0])
}
