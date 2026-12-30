//! The car's position markers: its lamps', their light sprites', the exhausts'.

use super::Place;
use crate::chunk::{FILLER, bhash, f32_at, put_f32, put_u32, u32_at};
use crate::donor::Car;
use crate::geometry::{Geometry, Item};
use crate::vec3::{V3, add, bounds, sub, wide};
use crate::{Line, line};

const MARKERS: u32 = 0x34013;
const LAMPS: [(&str, &str); 4] = [("HEADLIGHT_LEFT", "LEFT_HEADLIGHT"), ("HEADLIGHT_RIGHT", "RIGHT_HEADLIGHT"),
                                  ("BRAKELIGHT_LEFT", "LEFT_BRAKELIGHT"), ("BRAKELIGHT_RIGHT", "RIGHT_BRAKELIGHT")];
// the light sprites (glows) of a lamp, and the donor marker their group is centred on; the reverse lights' have no marker of
// their own in Underground and go with the brake lights of their side
const FLARES: [(&str, &str); 4] = [("FLARE_HEADLIGHT_LEFT", "LEFT_HEADLIGHT"), ("FLARE_HEADLIGHT_RIGHT", "RIGHT_HEADLIGHT"),
                                   ("FLARE_BRAKELIGHT_LEFT", "LEFT_BRAKELIGHT"), ("FLARE_BRAKELIGHT_RIGHT", "RIGHT_BRAKELIGHT")];
const FLARES_WITH: [(&str, &str); 2] =
    [("FLARE_REVERSELIGHT_LEFT", "FLARE_BRAKELIGHT_LEFT"), ("FLARE_REVERSELIGHT_RIGHT", "FLARE_BRAKELIGHT_RIGHT")];
const MIDDLE: &str = "FLARE_BRAKELIGHT_MIDDLE";

/// The middle of the donor's high centre brake lamp: of its stock body's brake light strips (a BRAKE picture or light
/// material) in the rear half, centred in y and narrower than a pair of lamps (0.9 m), the highest (the Skyline's bumper strip
/// and the Sentra's lower bar are lower).
fn centre_brakelight(donor: &Car, lod: char) -> Option<V3> {
    let mut best: Option<V3> = None;
    for part in donor.stock_parts(Some(lod)) {
        for m in &part.materials {
            let named = m.texture.and_then(|h| donor.texture_name(h)).is_some_and(|n| n.to_uppercase().contains("BRAKE"));
            if !named && donor.light(m.light).is_none_or(|l| !l.name.to_uppercase().contains("BRAKE")) {
                continue;
            }
            let Some((lo, hi)) = bounds(m.tris.iter().flatten().map(|&v| wide(part.pos[v as usize]))) else { continue };
            let c: V3 = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
            if c[0] < 0.0 && c[1].abs() < 0.05 && hi[1] - lo[1] < 0.9 && best.is_none_or(|b| c[2] > b[2]) {
                best = Some(c);
            }
        }
    }
    best
}

/// The markers (32 bytes: +8 name hash, +16 position) moved from the old body's box to the new one's; the lamps and exhausts to
/// the donor's own markers. A lamp's light sprites (one or more: the M5 has two a headlight) keep their spread, scaled with
/// the box, and their centre goes onto the donor's lamp; the reverse lights move with their side's brake lights; the middle
/// brake light's onto the donor's high centre brake lamp (Underground has no marker for it: the middle of its lamp strip), and
/// without one it is renamed so the game skips it (CreateCarLightFlares makes sprites of the names it knows only); the cop
/// lights stay scaled. A car without markers the donor has places for (the Corvette's headlights fold away: no light sprite of
/// theirs and nothing to break; the Viper GTS has no exhaust marker) gets them.
pub fn moved(geo: &mut Geometry, old: (V3, V3), new: (V3, V3), donor: &Car, lod: char, place: &Place, log: &mut dyn FnMut(Line)) {
    let scale: V3 = std::array::from_fn(|k| (new.1[k] - new.0[k]) / (old.1[k] - old.0[k]).max(1e-6));
    let middle = centre_brakelight(donor, lod).map(|m| place.of(m));
    let exhausts: Vec<V3> = donor.exhausts.iter().map(|p| place.of(*p)).collect();
    let on_donor = |name: &str| donor.markers(name).first().map(|p| place.of(*p));
    let is = |h: u32, n: &str| h == bhash(n);
    for it in &mut geo.items {
        let Item::Raw(raw) = it else { continue };
        if u32_at(raw, 0) != MARKERS {
            continue;
        }
        let mut p = 8;
        while p < raw.len() && raw[p] == FILLER && p % 16 != 0 {
            p += 1;
        }
        // the marker's place in the chunk, its name, its new position
        let mut rows: Vec<(usize, u32, V3)> = Vec::new();
        for r in (p..raw.len().saturating_sub(31)).step_by(32) {
            let h = u32_at(raw, r + 8);
            let pos = wide([0, 4, 8].map(|k| f32_at(raw, r + 16 + k)));
            let scaled = std::array::from_fn(|k| new.0[k] + (pos[k] - old.0[k]) * scale[k]);
            let to = if let Some((_, lamp)) = LAMPS.iter().find(|l| is(h, l.0)) {
                on_donor(lamp)
            } else if is(h, "EXHAUST") {
                exhausts.iter().copied().min_by(|a, b| (a[1] - pos[1]).abs().total_cmp(&(b[1] - pos[1]).abs()))
            } else {
                None
            };
            rows.push((r, h, to.unwrap_or(scaled)));
        }
        // how far the light sprites of a name go beyond that
        let onto = |name: &str, to: Option<V3>| -> Option<V3> {
            let mine: Vec<V3> = rows.iter().filter(|r| is(r.1, name)).map(|r| r.2).collect();
            let n = mine.len() as f64;
            let sum = mine.into_iter().reduce(add)?;
            Some(sub(to?, sum.map(|x| x / n)))
        };
        let mut shift: Vec<(&str, V3)> = FLARES.iter().filter_map(|(n, lamp)| Some((*n, onto(n, on_donor(lamp))?))).collect();
        for (n, other) in FLARES_WITH {
            if let Some(s) = shift.iter().find(|s| s.0 == other).map(|s| s.1) {
                shift.push((n, s));
            }
        }
        shift.extend(onto(MIDDLE, middle).map(|s| (MIDDLE, s)));
        let mut on_lamps = 0;
        for (r, h, to) in &rows {
            let mut to = *to;
            if let Some((_, s)) = shift.iter().find(|s| is(*h, s.0)) {
                to = add(to, *s);
                on_lamps += 1;
            } else if is(*h, MIDDLE) && middle.is_none() {
                put_u32(raw, r + 8, bhash(&format!("{MIDDLE}_NONE")));
            }
            (0..3).for_each(|k| put_f32(raw, r + 16 + 4 * k, to[k] as f32));
        }
        let mut added = Vec::new();
        if let Some(first) = rows.first() {
            let car = u32_at(raw, first.0 + 12);
            let mut want: Vec<(&str, V3)> = FLARES.iter().chain(&LAMPS).filter_map(|(n, lamp)| Some((*n, on_donor(lamp)?))).collect();
            want.extend(exhausts.iter().map(|e| ("EXHAUST", *e)));
            for (name, at) in want.into_iter().filter(|w| !rows.iter().any(|r| is(r.1, w.0))) {
                // its links, the name, the car's hash, the place, the parameter (a flare's direction in its second byte: 0
                // ahead, 1 behind)
                let to = raw.len();
                raw.resize(to + 32, 0);
                put_u32(raw, to + 8, bhash(name));
                put_u32(raw, to + 12, car);
                (0..3).for_each(|k| put_f32(raw, to + 16 + 4 * k, at[k] as f32));
                put_u32(raw, to + 28, if name.starts_with("FLARE_BRAKE") { 0x101 } else { 0 });
                added.push(name);
            }
        }
        if !added.is_empty() {
            let size = raw.len() - 8;
            put_u32(raw, 4, size as u32);
            log(line!("position markers the target has not, added: %s", added.join(", ")));
        }
        log(line!("%d position markers moved (%d light sprites onto the donor's lamps)", rows.len(), on_lamps));
        if rows.iter().any(|r| is(r.1, MIDDLE)) {
            log(match middle {
                Some([x, y, z]) => line!("middle brake light: its light sprite on %s's high centre brake lamp (%.2f, %.2f, %.2f)", &donor.name, x, y, z),
                None => line!("middle brake light: %s has no centre brake lamp, its light sprite left out", &donor.name),
            });
        }
    }
}
