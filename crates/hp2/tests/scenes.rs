//! What the 3D views draw, against the Python tool's batches: the same parts of the same triangles, as sums over their corners.

#[path = "common/real.rs"]
mod real;
use hp2::assets::Pictures;
use hp2::geometry::Geometry;
use hp2::look::Look;
use hp2::pic::Pic;
use hp2::scene::{self, Cut, Scene, Vert};
use hp2::track::Track;
use hp2::{assets, car, donorview, history, stage};
use rayon::prelude::*;
use real::*;
use serde_json::Value;
use std::sync::Arc;

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
/// A part's sums and what the Python batch has: pos, uv, colour, raw, normal, flags and material.
fn compare(s: &Scene, i: usize, sums: &[Value]) -> Result<(), String> {
    let p = &s.parts[i];
    let of = |f: &dyn Fn(&Vert) -> Vec<f64>| {
        let mut out: Vec<f64> = Vec::new();
        for c in &s.corners[p.at.start as usize..p.at.end as usize] {
            let v = f(&s.verts[*c as usize]);
            out.resize(v.len(), 0.0);
            out.iter_mut().zip(v).for_each(|(a, b)| *a += b);
        }
        out
    };
    let n = p.at.len() as f64;
    let (car, donor) = (p.semi.is_some() || p.donor.is_some(), p.donor.is_some());
    // how far a corner may be from the old one's on the average: the colours are bytes here and floats there
    let checks: [(&str, Vec<f64>, f64); 6] = [
        ("place", of(&|v| v.pos.map(f64::from).to_vec()), 2e-3),
        ("uv", of(&|v| v.uv.map(f64::from).to_vec()), 1e-3),
        ("colour", of(&|v| v.colour[..3].iter().map(|c| *c as f64 / 255.0).collect()), 2.1e-3),
        ("raw", of(&|v| if donor { vec![0.0; 4] } else { v.raw.map(f64::from).to_vec() }), 0.51),
        ("normal", of(&|v| if car { v.normal.map(f64::from).to_vec() } else { vec![0.0; 3] }), 1e-4),
        ("kind", of(&|v| if car { vec![v.kind[0] as f64 * 64.0, v.kind[1] as f64] } else { vec![0.0; 2] }), 1e-9),
    ];
    for ((what, got, room), want) in checks.into_iter().zip(sums) {
        let want = floats(want);
        if got.iter().zip(&want).any(|(a, b)| (a - b).abs() > room * n + 1e-3) {
            return Err(format!("{}: {what} {got:?}, wants {want:?}", p.name));
        }
    }
    Ok(())
}
fn parts(s: &Scene, want: &Value, more: &dyn Fn(&scene::Part) -> Vec<Value>, name: &dyn Fn(&scene::Part) -> String) -> Result<(), String> {
    let want = want.as_array().unwrap();
    if s.parts.len() != want.len() {
        return Err(format!("{} parts, wants {}", s.parts.len(), want.len()));
    }
    for (i, (p, w)) in s.parts.iter().zip(want).enumerate() {
        let w = w.as_array().unwrap();
        let k = more(p).len();
        let got: Vec<Value> = [name(p).into(), (p.at.len() / 3).into(), p.blend.into()].into_iter().chain(more(p)).collect();
        if got != w[..3 + k] {
            return Err(format!("{got:?}, wants {:?}", &w[..3 + k]));
        }
        compare(s, i, &w[3 + k..])?;
    }
    Ok(())
}

/// The Python tool's batches of a track, put together by their pictures: it parted them by a flag of the strips (0x4000) that has no say
/// in what the game leaves out, and `cut` (the fifth) is what it made of that flag. `same`: what else tells two parts apart.
fn by_picture(batches: &Value, same: &[usize]) -> Value {
    let mut out: Vec<Vec<Value>> = Vec::new();
    for b in batches.as_array().unwrap() {
        let b = b.as_array().unwrap();
        match out.iter_mut().find(|o| o[0] == b[0] && same.iter().all(|k| o[*k] == b[*k])) {
            None => out.push(b.clone()),
            Some(o) => {
                o[1] = (o[1].as_u64().unwrap() + b[1].as_u64().unwrap()).into();
                for k in 5 + same.len()..b.len() {
                    o[k] = floats(&o[k]).iter().zip(floats(&b[k])).map(|(x, y)| x + y).collect::<Vec<_>>().into();
                }
            }
        }
    }
    out.iter_mut().for_each(|o| _ = o.remove(4));
    out.into_iter().map(Value::from).collect::<Vec<_>>().into()
}

#[test]
fn cars_look_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(String, String, Value)> = golden("scenes");
    let (globalb, look) = (disc(&data, assets::GLOBALB), stage::originals(vec![], || Look::read(&data)));
    let recs = car::records(&globalb).unwrap();
    let pics = Pictures::of_cars(&data).unwrap();
    let cars: Vec<_> = want.iter().filter(|w| w.0 == "car").collect();
    let bad = cars.par_iter().flat_map(|(_, name, views)| {
        let geo = Geometry::read(&disc(&data, &format!("CARS/{name}/GEOMETRY.geo"))).unwrap();
        let ct = car::car_type(&recs, name);
        views.as_array().unwrap().iter().filter_map(|v| {
            let (lod, skin) = (v[0].as_str().unwrap().chars().next().unwrap(), v[1].as_i64().unwrap() as i32);
            let s = scene::of_car(&car::assemble(&geo, name, ct, lod, true), &pics, name, skin);
            let mut r = parts(&s, &v[3], &|p| vec![p.semi.unwrap().into(), p.gloss.into()], &|p| p.name.clone());
            if s.triangles() as i64 != v[2].as_i64().unwrap() {
                r = Err(format!("{} triangles, wants {}", s.triangles(), v[2]));
            }
            let mats = look.table(&s.materials, s.paint.as_ref());
            let far = |a: &[f32; 16], b: Vec<f64>| b.len() != 16 || a.iter().zip(b).any(|(a, b)| (*a as f64 - b).abs() > 6e-4 + b.abs() * 1e-6);
            if r.is_ok() && (mats.len() != v[4].as_array().unwrap().len() || mats.iter().zip(v[4].as_array().unwrap()).any(|(a, b)| far(a, floats(b)))) {
                r = Err(format!("materials {mats:?}, wants {}", v[4]));
            }
            r.err().map(|e| format!("{name} {lod}{skin}: {e}"))
        }).collect::<Vec<_>>()
    }).collect();
    none_differ("cars in the view", cars.len(), bad);
}

/// The game leaves out what is clear in a picture that is neither see-through nor has a gloss map in its alpha: the plate behind a
/// wheel (TIREBACK) is a square with a round picture.
#[test]
fn a_cars_clear_places_are_left_out_as_the_game_does() {
    let Some(data) = data() else { return };
    let want: Vec<(String, String, Value)> = golden("scenes");
    let recs = car::records(&disc(&data, assets::GLOBALB)).unwrap();
    let pics = Pictures::of_cars(&data).unwrap();
    let cars: Vec<_> = want.iter().filter(|w| w.0 == "car").map(|w| &w.1).collect();
    let shown: Vec<(String, scene::Part)> = cars.par_iter().flat_map(|name| {
        let geo = Geometry::read(&disc(&data, &format!("CARS/{name}/GEOMETRY.geo"))).unwrap();
        let ct = car::car_type(&recs, name);
        car::LODS.chars().flat_map(|lod| {
            let parts = scene::of_car(&car::assemble(&geo, name, ct, lod, true), &pics, name, 1).parts;
            parts.into_iter().map(move |p| (format!("{name} {lod} {}", p.name), p))
        }).collect::<Vec<_>>()
    }).collect();
    assert!(shown.iter().any(|(_, p)| p.name == "TIREBACK"), "no TIREBACK in view");
    let bad = shown.iter().filter_map(|(what, p)| {
        let want = if p.semi == Some(true) || p.gloss { Cut::Whole } else { Cut::Test };
        (p.cut != want).then(|| format!("{what}: {:?}, wants {want:?}", p.cut))
    }).collect();
    none_differ("parts of the cars", shown.len(), bad);
}

/// Underground's cars, without their wheels: those stand here as their own game puts them, not as the Python tool's view did.
#[test]
fn undergrounds_cars_look_the_same() {
    use hp2::donor::{self, Car};
    let Some(root) = u1() else { return };
    type Shown = (char, usize, usize, Value);
    let want: Vec<(String, Vec<Shown>)> = golden("donorview");
    let paints = donor::paints(&root);
    let sum = |p: Option<&Arc<Pic>>| p.map_or(Value::Null, |p| format!("{}x{} {}", p.w, p.h, sha(&[&p.px])).into());
    let more = |p: &scene::Part| {
        let d = p.donor.as_ref().unwrap();
        let light = d.light.map(|l| l.map(|x| (x as f64 * 1e5).round_ties_even() / 1e5).to_vec());
        vec![(p.cut == Cut::Test).into(), d.flags.into(), light.into(), sum(p.pic.as_ref()), sum(d.pic.as_ref())]
    };
    let bad = want.par_iter().flat_map(|(name, views)| {
        let car = Car::read(&root, name).unwrap();
        views.iter().filter_map(|(lod, k, tris, parts_)| {
            let s = scene::of_meshes(&donorview::body(&car, *lod, paints[*k].rgb));
            let r = if s.triangles() == *tris { parts(&s, parts_, &more, &|p| p.name.clone()) } else { Err(format!("{} triangles, wants {tris}", s.triangles())) };
            r.err().map(|e| format!("{name} {lod}{k}: {e}"))
        }).collect::<Vec<_>>()
    }).collect();
    none_differ("Underground's cars in the view", want.len(), bad);
}
/// Each wheel on its record's place: the tyre as wide as the car's, its outer face out on both sides, the brake inside it.
#[test]
fn undergrounds_wheels_stand_where_the_game_puts_them() {
    use hp2::donor::{self, Car};
    let Some(root) = u1() else { return };
    let bad = donor::list_cars(&root).into_iter().filter(|c| !donor::lods_of(&root, c).unwrap().is_empty()).filter_map(|name| {
        let car = Car::read(&root, &name).unwrap();
        let (tyres, brakes): (Vec<_>, Vec<_>) = donorview::wheels(&car, 'A').into_iter().partition(|w| w.0);
        let at = donor::car_wheels(&root, &name).unwrap();
        if (tyres.len(), brakes.len()) != (4, 4) {
            return Some(format!("{name}: {} tyres, {} brakes", tyres.len(), brakes.len()));
        }
        let of = |m: &scene::Mesh, k: usize| hp2::vec3::bounds(m.pos.iter().copied()).map(|(lo, hi)| (lo[k], hi[k])).unwrap();
        (0..4).find_map(|i| {
            let ([x, y, z, _, width], (t, b)) = (at[i], (&tyres[i].1, &brakes[i].1));
            let ((x0, x1), (y0, y1), (z0, z1)) = (of(t, 0), of(t, 1), of(t, 2));
            let middle = ((x0 + x1) / 2.0 - x).hypot((z0 + z1) / 2.0 - z);
            // (the face a wheel shows is at its record's y and half its width out)
            let outer = if y > 0.0 { y1 - y } else { y - y0 };
            let inside = of(b, 1).0 > y0 - 0.02 && of(b, 1).1 < y1 + 0.02;
            let ok = middle < 0.02 && (outer - width / 2.0).abs() < 0.03 && inside;
            (!ok).then(|| format!("{name} {i}: {middle:.3} off its middle, its face {outer:.3} of {:.3} out, the brake inside: {inside}", width / 2.0))
        })
    }).collect();
    none_differ("Underground's wheels", 20, bad);
}

#[test]
fn tracks_look_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(String, String, Value)> = golden("scenes");
    let tracks: Vec<_> = want.iter().filter(|w| w.0 == "track").collect();
    let files: std::collections::BTreeMap<_, _> = hp2::track::track_files(&data).into_iter().collect();
    let bad = tracks.iter().filter_map(|(_, name, v)| {
        let t = Track::read(&stage::original(&files[name]).unwrap()).unwrap();
        let pics = Pictures::of_track(&data, name).unwrap();
        let s = scene::of_track(&t, &pics);
        let hash = |p: &scene::Part| pics.hashes.get(&p.name.to_uppercase()).copied().or_else(|| u32::from_str_radix(p.name.strip_prefix('H')?, 16).ok());
        let more = |p: &scene::Part| vec![p.add.into(), p.excluded.into(), p.sky.into()];
        let mut r = parts(&s, &by_picture(&v[1], &[5, 6]), &more, &|p| hash(p).map_or("None".into(), |h| h.to_string()));
        let (at, far) = scene::over_track(&t);
        if at.iter().zip(floats(&v[2])).any(|(a, b)| (a - b).abs() > 1e-3) || (far - v[3].as_f64().unwrap()).abs() > 1e-3 {
            r = Err(format!("looked at from {at:?} {far}, wants {} {}", v[2], v[3]));
        }
        r.err().map(|e| format!("{name}: {e}"))
    }).collect();
    none_differ("tracks in the view", tracks.len(), bad);
}

/// The game (AttachSolidPolys) by the two flags of a picture's record: see-through (byte 79) and a gloss map in its alpha (116) are drawn
/// whole, of the others what is 48 of 128 or less is left out. A road's gloss map cut holes into it.
#[test]
fn a_tracks_clear_places_are_left_out_as_the_game_does() {
    let Some(data) = data() else { return };
    let files = hp2::track::track_files(&data);
    let shown: Vec<(String, bool, Cut, [bool; 2])> = files.par_iter().flat_map(|(name, path)| {
        let t = Track::read(&stage::original(path).unwrap()).unwrap();
        let pics = Pictures::of_track(&data, name).unwrap();
        let of = |p: scene::Part| {
            let (x, b) = pics.get(*pics.hashes.get(&p.name.to_uppercase())?)?;
            Some((format!("{name} {}", p.name), p.blend, p.cut, [79, 116].map(|at| b[x.rec_at + at] != 0)))
        };
        scene::of_track(&t, &pics).parts.into_iter().filter_map(of).collect::<Vec<_>>()
    }).collect();
    assert!(shown.iter().any(|(what, ..)| what.ends_with(" RDPAVE")), "no RDPAVE in view");
    let bad = shown.iter().filter_map(|(what, blend, cut, [through, gloss])| {
        let want = if *through || *gloss { Cut::Whole } else { Cut::Test };
        (cut != &want || blend != through).then(|| format!("{what}: {cut:?} blended {blend}, wants {want:?} {through}"))
    }).collect();
    none_differ("parts of the tracks", shown.len(), bad);
}

#[test]
fn a_mesh_is_split_by_its_pictures() {
    use hp2::scene::{How, Material, Mesh};
    let half = Arc::new(Pic::plain(1, 1, [9, 9, 9, 100]));
    let mat = |name: &str, how, corners: &[u32]| Material { name: name.into(), pic: Some(half.clone()), corners: corners.to_vec(), how, ..Material::default() };
    let mesh = Mesh {
        pos: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]],
        normal: vec![scene::sun(); 4],
        materials: vec![mat("glass", How::ByPicture, &[0, 1, 2]), mat("leaf", How::Cut, &[1, 2, 3, 0]), mat("glass", How::Blend, &[0, 2, 3])],
        ..Mesh::default()
    };
    let s = scene::of_meshes(&[mesh]);
    assert_eq!(s.parts.iter().map(|p| (p.name.as_str(), p.at.len(), p.blend, p.cut)).collect::<Vec<_>>(),
               [("glass", 6, true, Cut::Faint), ("leaf", 3, false, Cut::Test)]);
    assert_eq!(s.bounds, Some(([0.0; 3], [1.0, 1.0, 2.0])));
    assert_eq!(s.verts[0].colour, [255, 255, 255, 255], "in the sun's face");
}

#[test]
fn the_collision_and_the_lanes_of_a_track() {
    let Some(data) = data() else { return };
    let (_, path) = hp2::track::track_files(&data).remove(0);
    let buf = stage::original(&path).unwrap();
    let g = hp2::track::Ground::read(&buf).unwrap();
    let c = scene::of_collision(&g);
    let of = |side| g.polygons.iter().filter(|p| (p.side() == hp2::track::Side::Wall) == side).map(|p| p.corners().len() - 2).sum::<usize>();
    assert_eq!((c.ground.triangles(), c.walls.triangles()), (of(false), of(true)));
    assert_eq!(c.glass.triangles(), of(false) + of(true));
    assert_eq!(c.edges.corners.len(), g.polygons.iter().map(|p| p.corners().len() * 2).sum::<usize>());
    let lanes = scene::of_lanes(&hp2::track::read_routes(&buf).unwrap());
    assert!(lanes.iter().zip(scene::LANES).all(|(l, k)| l.parts.iter().all(|p| p.lines && p.width == k.4 && p.blend == (k.3 < 1.0))));
    assert!(!lanes[0].verts.is_empty() && !lanes[1].verts.is_empty());
    let _ = history::KEEP;
}

type Thing = (String, String, Vec<String>, Vec<String>, ((String, usize), Vec<String>), (String, usize), [String; 4], [String; 4], (i64, Value));

#[test]
fn people_and_things_are_told_saved_taken_and_drawn_the_same() {
    use hp2::obj::Parts;
    use hp2::things;
    let Some(data) = data() else { return };
    let want: Vec<Thing> = golden("things");
    let files: Vec<(String, String)> = things::files(&data).into_iter().map(|(r, l)| (r, l.to_string())).collect();
    assert_eq!(files, want.iter().map(|w| (w.0.clone(), w.1.clone())).collect::<Vec<_>>());
    let bad = want.par_iter().filter_map(|(rel, _, rows, some, (whole, said), part, same, other, (tris, batches))| stage::originals(vec![], || {
        let (t, pics) = (things::load(&data, rel).unwrap(), things::pictures(&data, rel).unwrap());
        let mut wrong = Vec::new();
        let mut check = |what: &str, ok: bool| if !ok { wrong.push(what.to_string()) };
        let told: Vec<String> = t.solids().iter().map(|s| things::told(s, &pics)).map(|m| format!("{} {} {} {}", m.name, m.triangles, m.points, m.pictures)).collect();
        check("what is told", told == *rows);
        let (d, mut lines) = (tempfile::tempdir().unwrap(), Vec::new());
        things::export(&data, rel, d.path(), None, false, &mut |l| lines.push(l.to_string().replace(&*d.path().to_string_lossy(), "OUT").replace('\\', "/"))).unwrap();
        check("saved", tree(d.path()) == *whole && lines == *said);
        let (d, only) = (tempfile::tempdir().unwrap(), some.iter().cloned().collect());
        let obj = things::export(&data, rel, d.path(), (!some.is_empty()).then_some(&only), true, &mut |_| {}).unwrap();
        check("some saved", tree(d.path()) == *part);
        for [how, file, changed, report_] in [same, other] {
            let mut mesh = hp2::obj::read_obj(&obj).unwrap();
            bent(&mut mesh, how);
            let r = things::rebuild_from(&data, rel, mesh).unwrap();
            check(&format!("{how}: file"), sha(&[&r.new]) == *file);
            check(&format!("{how}: changed"), r.changed.join(" ") == *changed);
            check(&format!("{how}: report {}", parted(&report(&r.lines), report_)), report(&r.lines) == *report_);
        }
        let list: Vec<_> = t.solids().into_iter().filter(|s| some.is_empty() || only.contains(&s.full_name())).collect();
        let s = scene::of_solids(&list, &pics);
        let hash = |p: &scene::Part| pics.hashes.get(&p.name.to_uppercase()).copied().or_else(|| u32::from_str_radix(p.name.strip_prefix('H')?, 16).ok());
        let r = parts(&s, &by_picture(batches, &[]), &|p| vec![p.add.into()], &|p| hash(p).map_or("None".into(), |h| h.to_string()));
        check(&format!("drawn: {r:?}"), r.is_ok() && s.triangles() as i64 == *tris);
        (!wrong.is_empty()).then(|| format!("{rel}: {}", wrong.join("; ")))
    })).collect();
    none_differ("people and things", want.len(), bad);
}
