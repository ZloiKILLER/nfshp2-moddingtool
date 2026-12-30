//! The hood camera's eye on every car, against the Python tool's.

#[path = "common/real.rs"]
mod real;
use hp2::geometry::Geometry;
use hp2::hood;
use rayon::prelude::*;
use real::*;
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn the_eye_is_where_the_port_has_it() {
    let Some(data) = data() else { return };
    let want: BTreeMap<String, Vec<Vec<Value>>> = golden("hood");
    let bad = want.par_iter().filter_map(|(car, w)| {
        let geo = Geometry::read(&disc(&data, &format!("CARS/{car}/GEOMETRY.geo"))).unwrap();
        let (tops, s) = (hood::tops(&geo, car), hood::settings(car));
        let near = |a: f64, b: &Value| (a - b.as_f64().unwrap()).abs() < 1e-9;
        if ![s.back, s.up, s.down, s.lens].iter().zip(&w[0]).all(|(a, b)| near(*a, b)) {
            return Some(format!("{car}: {s:?}, wants {:?}", w[0]));
        }
        let ways = [(s.back, hood::lens_of(s.lens), s.down / 360.0 * 65536.0), (0.0, 9000.0, 0.0), (1.2, 16000.0, 3000.0)];
        ways.into_iter().zip(&w[1..]).find_map(|((back, lens, angle), w)| {
            let got = hood::place(&tops, back, lens, angle);
            let same = match &got {
                Ok(e) => near(e.lag, &w[0]) && near(e.height, &w[1]) && e.how.to_string() == w[2],
                Err(l) => w[0].is_null() && l.to_string() == w[2],
            };
            (!same).then(|| format!("{car}: {got:?}, wants {w:?}"))
        })
    }).collect();
    none_differ("hood cameras", want.len(), bad);
}
