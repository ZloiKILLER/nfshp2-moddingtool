//! Underground's engine sound and its garage's light, as the Python tool makes them.

#[path = "common/real.rs"]
mod real;
use std::collections::BTreeMap;

use hp2::vec3::V3;
use hp2::{car, u1engine, u1look};
use rayon::prelude::*;
use real::{data, golden, none_differ, sha, u1};

type Row = (String, String, String, String, String, BTreeMap<String, String>, String, Vec<String>);

#[test]
fn the_engines_come_out_the_same() {
    let (Some(root), Some(data)) = (u1(), data()) else { return };
    let want: Vec<Row> = golden("engine");
    let bad: Vec<String> = want.par_iter().flat_map_iter(|(car, target, name, msh, msb, fields, pit, lines)| {
        let raw = car::records(&real::disc(&data, "GLOBAL/GLOBALB.BUN")).unwrap().into_iter().find(|r| r.name() == *target).unwrap().raw;
        let mut said = Vec::new();
        let e = u1engine::build(&data, &raw, &root, car, &mut |l| said.push(l.to_string())).unwrap().unwrap();
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let got: BTreeMap<String, String> = e.fields.iter().map(|(at, b)| (at.to_string(), hex(b))).collect();
        let mut bad = Vec::new();
        for (what, same) in [("name", e.name == *name), ("msh", sha(&[&e.msh]) == *msh), ("msb", sha(&[&e.msb]) == *msb), ("pitch", sha(&[&e.pit]) == *pit)] {
            if !same {
                bad.push(format!("{car} {what}"));
            }
        }
        bad.extend(got.iter().filter(|(k, v)| fields.get(*k) != Some(v)).map(|(k, v)| format!("{car} +{k}: {v} for {:?}", fields.get(k))));
        bad.extend(said.iter().zip(lines).filter(|(a, b)| a != b).map(|(a, b)| format!("{car}: {a}\n  for {b}")));
        if said.len() != lines.len() || got.len() != fields.len() {
            bad.push(format!("{car}: {} lines, {} fields", said.len(), got.len()));
        }
        bad
    }).collect();
    none_differ("engines", want.len(), bad);
}

#[test]
fn a_bank_is_listed_once() {
    let have = b"12345678 SOUND/COMMON.MSB".to_vec();
    let one = u1engine::index_lines(&have, "U1EX").unwrap();
    let text = String::from_utf8(one.clone()).unwrap();
    assert!(text.starts_with("12345678 SOUND/COMMON.MSB\n"));
    assert_eq!(text.lines().count(), 3);
    assert!(text.ends_with(" SOUND/U1EX.MSH\n"));
    assert_eq!(u1engine::index_lines(&one, "u1ex"), None);
}

#[derive(serde::Deserialize)]
struct Look {
    harmonics: Vec<(Vec<f64>, Vec<f64>)>,
    eye: Vec<(V3, Vec<f64>)>,
    material: BTreeMap<String, Vec<Vec<f64>>>,
}
fn near(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12)
}

#[test]
fn the_garage_lights_the_same() {
    let Some(root) = u1() else { return };
    let want: Look = golden("u1look");
    let mut bad = Vec::new();
    for (m, h) in &want.harmonics {
        let turn: [V3; 3] = std::array::from_fn(|r| std::array::from_fn(|c| m[3 * r + c]));
        if !near(&u1look::harmonics(turn).concat(), h) {
            bad.push(format!("the harmonics of {m:?}"));
        }
    }
    bad.extend(want.eye.iter().filter(|(at, eye)| !near(&u1look::eye(*at), &eye[..3])).map(|e| format!("the eye {e:?}")));
    for (_, l) in hp2::donor::lights(&root) {
        for ((flags, reflect), want) in [(0x180, true), (0x100, true), (0x80, true), (0x180, false)].into_iter().zip(&want.material[&l.name]) {
            let m = u1look::material(&l.raw, flags, reflect);
            let ends = [m.diffuse, m.specular, m.reflection].concat().concat();
            if !near(&[&ends[..], &[m.specular_power, m.reflection_power]].concat(), want) {
                bad.push(format!("{} {flags:x} {reflect}", l.name));
            }
        }
    }
    none_differ("lights", want.material.len(), bad);
}
