//! Cars of Underground read as the Python tool reads them.

#[path = "common/real.rs"]
mod real;
use std::collections::BTreeMap;
use std::sync::Arc;

use hp2::chunk::bhash;
use hp2::donor::{self, Car, Kind, Lamp, Solid, State};
use hp2::pic::Pic;
use rayon::prelude::*;
use real::{golden, none_differ, sha, u1};
use serde_json::{Value, json};

fn le(f: impl IntoIterator<Item = f32>) -> Vec<u8> {
    f.into_iter().flat_map(f32::to_le_bytes).collect()
}
fn solid_sum(s: &Solid) -> String {
    let mut b: Vec<Vec<u8>> = vec![
        s.name.bytes().collect(), s.hash.to_le_bytes().to_vec(), le(s.pos.iter().copied().flatten()), le(s.normal.iter().copied().flatten()),
        s.colour.concat(), le(s.uv.iter().copied().flatten()),
    ];
    for m in &s.materials {
        b.push([m.texture.unwrap_or(0), m.light.unwrap_or(0), m.flags].iter().flat_map(|x| x.to_le_bytes()).collect());
        b.push(m.tris.iter().flatten().flat_map(|x| x.to_le_bytes()).collect());
    }
    for (h, f) in &s.frames {
        b.push(h.to_le_bytes().to_vec());
        b.push(le(f.iter().copied().flatten()));
    }
    sha(&b.iter().map(|x| &x[..]).collect::<Vec<_>>())
}
fn pic_sum(p: Option<&Pic>) -> Value {
    p.map_or(Value::Null, |p| json!(format!("{}x{} {}", p.w, p.h, sha(&[&p.px]))))
}
fn shared(p: Option<Arc<Pic>>) -> Value {
    pic_sum(p.as_deref())
}
const LETTERS: [(&str, Option<char>); 5] = [("A", Some('A')), ("B", Some('B')), ("C", Some('C')), ("D", Some('D')), ("None", None)];

fn car(root: &std::path::Path, name: &str) -> Value {
    let c = Car::read(root, name).unwrap();
    let of = |v: Vec<(&str, Value)>| Value::Object(v.into_iter().map(|(k, v)| (k.into(), v)).collect());
    let sums: Vec<String> = c.solids.iter().map(solid_sum).collect();
    let own = donor::read_textures(&donor::car_file(root, name, "TEXTURES.BIN").unwrap()).unwrap();
    let textures: BTreeMap<String, Value> =
        own.iter().map(|t| (format!("{:08x}", t.hash), json!([t.name, t.blend, pic_sum(t.rgba().as_ref()), pic_sum(t.glass().as_ref())]))).collect();
    let mut lamps = BTreeMap::new();
    for (k, lamp) in [("HEADLIGHT", Lamp::Head), ("BRAKELIGHT", Lamp::Brake)] {
        for (s, state) in [("OF", State::Off), ("ON", State::On), ("DA", State::Broken)] {
            lamps.insert(format!("{k} {s}"), pic_sum(c.lamp_picture(lamp, state).as_ref()));
        }
    }
    let mut pictures = BTreeMap::new();
    for m in c.stock_parts(None).into_iter().chain(c.wheel('A')).chain(c.brake()).flat_map(|s| &s.materials) {
        let (pic, kind) = c.picture(m.texture);
        let kind = match kind {
            Kind::Paint => "paint",
            Kind::Slot => "slot",
            Kind::Glass => "glass",
            Kind::Texture => "texture",
            Kind::Unknown => "unknown",
        };
        let win = m.texture.and_then(|h| c.window_picture(h));
        pictures.insert(format!("{:08x}", m.texture.unwrap_or(0)), json!([kind, shared(pic), pic_sum(win.as_ref()), m.texture.and_then(|h| c.texture_name(h))]));
    }
    let skins = [[0.62, 0.05, 0.05], [16.0 / 255.0, 0.5, 1.0]].map(|p| shared(c.skin(p)));
    let (frame, plate) = (c.marker_frame("REAR_LICENSE_PLATE"), c.plate_model().unwrap());
    let corners: Vec<u8> = plate.tris.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
    let texts: BTreeMap<String, Value> = c.menu_texts().into_iter().map(|t| {
        let names = [("full_name", t.full), ("short_name", t.short)];
        (t.lang, of(names.into_iter().filter_map(|(k, v)| Some((k, json!(v?)))).collect()))
    }).collect();
    let physics: BTreeMap<String, f64> = donor::car_physics(root, name).unwrap_or_default().into_iter().collect();
    let menu = if c.specs().is_some() { let (a, b) = c.menu_pictures(); json!([pic_sum(a.as_ref()), pic_sum(b.as_ref())]) } else { json!([]) };
    of(vec![
        ("solids", json!(sha(&sums.iter().map(|s| s.as_bytes()).collect::<Vec<_>>()))),
        ("lods", json!(c.lods().iter().collect::<String>())),
        ("exhausts", json!(c.exhausts)),
        ("stock", of(LETTERS.map(|(n, l)| (n, json!(c.stock_parts(l).iter().map(|s| &s.name).collect::<Vec<_>>()))).into())),
        ("wheel", of(["A", "B", "C", "D"].map(|l| (l, json!(c.wheel(l.chars().next().unwrap()).map(|s| &s.name)))).into())),
        ("wheels", json!(donor::car_wheels(root, name))),
        ("faces", json!(donor::wheel_faces(root, name))),
        ("physics", json!(physics)),
        ("make", json!(c.make())),
        ("specs", c.specs().map_or(Value::Null, |s| json!({"bhp": s.bhp, "zero_to_60": s.zero_to_60, "top_mph": s.top_mph}))),
        ("texts", json!(texts)),
        ("menu", menu),
        ("textures", json!(textures)),
        ("lamps", json!(lamps)),
        ("pictures", json!(pictures)),
        ("skin", if c.has_skin() { json!(skins) } else { Value::Null }),
        ("markers", of(["LEFT_HEADLIGHT", "RIGHT_BRAKELIGHT", "REAR_LICENSE_PLATE", "LEFT_EXHAUST"].map(|n| (n, json!(c.markers(n)))).into())),
        ("plate", json!([frame.map(|f| sha(&[&le(f.into_iter().flatten())])),
                         sha(&[&le(plate.pos.iter().flatten().map(|x| *x as f32)), &le(plate.uv.iter().flatten().map(|x| *x as f32)), &corners]),
                         shared(c.plate_picture())])),
    ])
}

/// The same with whole numbers and fractions alike.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}
fn differing(at: &str, got: &Value, want: &Value, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Object(a), Value::Object(b)) => {
            for k in a.keys().chain(b.keys().filter(|k| !a.contains_key(*k))) {
                differing(&format!("{at} {k}"), a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null), out);
            }
        }
        _ if same(got, want) => {}
        _ => out.push(format!("{at}: {got} for {want}").chars().take(400).collect()),
    }
}

#[test]
fn the_cars_read_the_same() {
    let Some(root) = u1() else { return };
    let want: Value = golden("donor");
    let cars = want["cars"].as_object().unwrap();
    let bad: Vec<String> = cars.iter().collect::<Vec<_>>().into_par_iter().flat_map_iter(|(name, want)| {
        let mut out = Vec::new();
        differing(name, &car(&root, name), want, &mut out);
        out
    }).collect();
    none_differ("cars of Underground", cars.len(), bad);
}

#[test]
fn the_game_and_its_paints() {
    let Some(root) = u1() else { return };
    let want: Value = golden("donor");
    let light = |m: &donor::Light| json!([m.name, m.diffuse, m.reflection, m.raw.map(f64::from).to_vec()]);
    let lights: BTreeMap<String, Value> = donor::lights(&root).iter().map(|(h, m)| (format!("{h:08x}"), light(m))).collect();
    let paints = donor::paints(&root);
    let titles: BTreeMap<String, String> = donor::car_titles(&root).into_iter().collect();
    let got = json!({
        "list": donor::list_cars(&root), "titles": titles, "lights": lights,
        "paints": paints.iter().map(|p| json!([p.name, p.rgb])).collect::<Vec<_>>(),
    });
    let mut bad = Vec::new();
    for k in ["list", "titles", "paints", "lights"] {
        differing(k, &got[k], &want[k], &mut bad);
    }
    for p in want["paint lights"].as_array().unwrap() {
        let rgb: [f64; 3] = serde_json::from_value(p[0].clone()).unwrap();
        if donor::paint_light(&root, rgb).map(u64::from) != p[1].as_u64() {
            bad.push(format!("the light of {rgb:?}"));
        }
    }
    none_differ("facts of Underground", lights.len(), bad);
}

#[test]
fn a_folder_is_known_by_its_program_and_tracks() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    assert_eq!(donor::detect(p), None);
    std::fs::create_dir_all(p.join("games/nfsu/Tracks")).unwrap();
    std::fs::write(p.join("games/nfsu/Speed.exe"), "x").unwrap();
    assert_eq!(donor::find_root(p), None, "a speed.exe without tracks is any of them");
    std::fs::write(p.join("games/nfsu/Tracks/STREAML1RA.BUN"), "x").unwrap();
    assert_eq!(donor::find_root(p), Some((p.join("games").join("nfsu"), "Underground")));
    std::fs::write(p.join("games/nfsu/Tracks/STREAML2RA.BUN"), "x").unwrap();
    std::fs::write(p.join("games/nfsu/Tracks/L2RA.BUN"), "x").unwrap();
    assert_eq!(donor::detect(&p.join("games/nfsu")), Some("MostWanted"));
    assert!(donor::list_cars(p).is_empty());
}

#[test]
fn a_broken_file_is_an_error_and_not_a_crash() {
    let mut b = Vec::new();
    for x in [0x8013_4000u32, 40, 0x8013_4010, 32, 0x13_4011, 24, 0, 0, 0, 0, 0, 0] {
        b.extend(x.to_le_bytes());
    }
    assert!(donor::read_solids(&b).is_err());
    assert!(donor::read_textures(b"JDLZ").is_ok_and(|t| t.is_empty()));
    let _ = bhash("");
}
