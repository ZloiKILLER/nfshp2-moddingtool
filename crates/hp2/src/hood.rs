//! The port's Hood Camera: where its eye goes on a car, from the car's own body.
//!
//! The port's rule: the windscreen's foot is found on the body's top along its length; the eye goes `back` metres behind it,
//! over the glass, as low as the near plane lets the lens see the body whole (no part of it nearer than the near plane in the
//! picture). Lens: the port's units, 65536 a turn across a 4:3 picture; a wider one keeps the 4:3 height. Angle: down, 65536
//! a turn. Lag: metres behind the car's middle (ahead is negative). Height: metres up in the body's own space.

use crate::geometry::Geometry;
use crate::{Line, line};
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// The top's bins along x, metres.
const STEP: f64 = 0.05;
/// The port's near plane for the hood, with room.
const NEAR: f64 = 0.5 + 0.08;
const ANGLE: f64 = 700.0;
const LENS: f64 = 13020.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    /// Behind the windscreen's foot, metres.
    pub back: f64,
    /// Higher than the rule has it, metres.
    pub up: f64,
    /// Looking down, degrees.
    pub down: f64,
    /// Degrees across a 16:9 picture.
    pub lens: f64,
}
/// Each car's own numbers, as the port has them; the others have the rule's.
const OWN: [(&str, [f64; 4]); 17] = [
    ("VIPERGTS", [0.00, 0.00, 3.3, 105.0]), ("VAUXHALL", [0.40, 0.00, 3.8, 106.0]), ("OPEL", [0.40, 0.00, 3.8, 106.0]),
    ("TS50", [0.45, 0.02, 3.8, 100.0]), ("SPIDER", [0.30, 0.00, 9.3, 110.0]), ("MUSTANG", [0.20, 0.00, 3.8, 100.0]),
    ("MUSTANGCOP", [0.20, 0.00, 3.8, 100.0]), ("MURCIELAGO", [0.00, 0.00, 3.8, 116.0]), ("LAMBOCOP", [0.00, 0.00, 3.8, 116.0]),
    ("MCLAREN", [0.00, 0.00, 3.8, 108.0]), ("MCLARENLM", [0.00, 0.00, 3.8, 108.0]), ("JAGUAR", [0.30, 0.00, 7.8, 98.0]),
    ("HOLDEN", [0.30, 0.00, 3.8, 100.0]), ("BMWZ8", [0.30, 0.00, 3.8, 88.0]), ("BMWM5", [0.40, 0.00, 3.8, 92.0]),
    ("BMWM5COP", [0.40, 0.00, 3.8, 92.0]), ("911TURBO", [0.30, 0.00, 3.8, 95.0]),
];
pub fn settings(car: &str) -> Numbers {
    let own = OWN.iter().find(|o| o.0.eq_ignore_ascii_case(car)).map(|o| o.1);
    let [back, up, down, lens] = own.unwrap_or_else(|| [0.60, 0.0, ANGLE / 65536.0 * 360.0, across(LENS)]);
    Numbers { back, up, down, lens }
}
/// Half the picture's height (radians) for a lens across 4:3; the same on any wider picture.
pub fn half_height(lens: f64) -> f64 {
    ((lens / 65536.0 * PI).tan() * 0.75).atan()
}
const WIDE: f64 = 16.0 / 9.0;
fn across(lens: f64) -> f64 {
    (2.0 * (half_height(lens).tan() * WIDE).atan()).to_degrees()
}
/// The port's lens for so many degrees across a 16:9 picture.
pub fn lens_of(degrees: f64) -> f64 {
    ((degrees.to_radians() / 2.0).tan() / WIDE / 0.75).atan() / PI * 65536.0
}

/// The highest places of the nearest body by their bins: near the middle (0.3 m to each side), and across the fenders (0.7 m).
#[derive(Default)]
pub struct Tops {
    mid: BTreeMap<i32, f64>,
    wide: BTreeMap<i32, f64>,
}
fn bin(x: f64) -> i32 {
    (x / STEP).round_ties_even() as i32
}
pub fn tops(geo: &Geometry, car: &str) -> Tops {
    let name = format!("{}_A", car.to_uppercase());
    let mut out = Tops::default();
    let Some(body) = geo.solids().iter().find(|s| s.full_name() == name || s.name() == name) else { return out };
    let higher = |m: &mut BTreeMap<i32, f64>, k, z| {
        let had = m.get(&k).copied().unwrap_or(-9.0);
        if z > had {
            m.insert(k, z);
        }
    };
    for s in &body.strips {
        for t in s.triangles() {
            let [a, b, c] = t.map(|i| s.verts[i].pos.map(f64::from));
            for (i, j) in (0..=10).flat_map(|i| (0..=10 - i).map(move |j| (i, j))) {
                let (u, w) = (i as f64 / 10.0, j as f64 / 10.0);
                let t = 1.0 - u - w;
                let at = |k: usize| a[k] * t + b[k] * u + c[k] * w;
                let y = at(1).abs();
                if y < 0.7 {
                    higher(&mut out.wide, bin(at(0)), at(2));
                }
                if y < 0.3 {
                    higher(&mut out.mid, bin(at(0)), at(2));
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Eye {
    pub lag: f64,
    pub height: f64,
    pub how: Line,
}
fn milli(x: f64) -> f64 {
    format!("{x:.3}").parse().unwrap()
}
/// Where the eye goes; or why the car has no hood to see.
pub fn place(tops: &Tops, back: f64, lens: f64, angle: f64) -> Result<Eye, Line> {
    let mid = &tops.mid;
    let Some((&front, _)) = mid.last_key_value() else { return Err(line!("no body")) };
    let (pitch, half) = (angle / 65536.0 * 2.0 * PI, half_height(lens));
    let most = |i: &mut dyn Iterator<Item = f64>| i.fold(-9.0, f64::max);
    // the top's upper outline: a bin's highest with its neighbours' (gaps and seams in the mesh are filled)
    let z = |k: i32| most(&mut mid.range(k - 1..=k + 1).map(|m| *m.1));
    // The foot: going back from 0.6 m behind the nose to the middle (on every car the foot is ahead of it), the first place
    // where the top climbs at 0.4 m a metre or more (over 0.2 m) and goes on climbing (0.1 m over the next 0.3 m), on the
    // outer skin only (no lower than 90 % of the highest top ahead of it: an open car's seats are not it). A smooth car
    // (McLaren, Murcielago) has no bend between the hood and the glass, only the steeper slope.
    let start = front - bin(0.6);
    let foot = (0..=start).rev().find(|&k| {
        let zk = z(k);
        zk >= 0.9 * most(&mut (k..=start).map(z)) && (z(k - 2) - z(k + 2)) / (4.0 * STEP) >= 0.4 && z(k - 6) - zk >= 0.10
    });
    let roof = most(&mut mid.keys().map(|k| z(*k)));
    let Some(foot) = foot else { return Err(line!("no windscreen")) };
    if z(foot) > 0.85 * roof {
        // a bus, a van: the front is the windscreen
        return Err(line!("no hood (foot %.2f m up, roof %.2f m)", z(foot), roof));
    }
    let x = foot as f64 * STEP - 0.05 - back;
    let mut up = z(bin(x)).max(z(foot)) + 0.05;
    let (cp, sp) = (pitch.cos(), pitch.sin());
    let hidden = |up: f64| tops.wide.iter().any(|(k, top)| {
        let dx = *k as f64 * STEP - x;
        // how far below the horizon the point is seen, and how near
        dx > 0.0 && (up - top).atan2(dx) < pitch + half && dx * cp + (up - top) * sp < NEAR
    });
    while up < 3.0 && hidden(up) {
        up += 0.01;
    }
    Ok(Eye { lag: -milli(x), height: milli(up), how: line!("foot %.2f m ahead, %.2f m up", foot as f64 * STEP, z(foot)) })
}
