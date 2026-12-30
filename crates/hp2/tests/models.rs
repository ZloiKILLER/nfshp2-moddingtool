//! Cars and tracks out as OBJ and in again, and pictures by name, against what the Python tool makes of them.

#[path = "common/real.rs"]
mod real;
use hp2::assets::{self, CarExport, Skins};
use hp2::geometry::Geometry;
use hp2::track::{self, Direction, Ground};
use hp2::{car, history, obj, stage};
use rayon::prelude::*;
use real::*;
use std::collections::BTreeMap;
use std::path::Path;

/// As Python shows a list of floats.
fn floats(x: impl IntoIterator<Item = f64>) -> String {
    format!("[{}]", x.into_iter().map(hp2::line::repr).collect::<Vec<_>>().join(", "))
}

#[test]
fn a_car_is_put_together_the_same() {
    let Some(data) = data() else { return };
    let want: BTreeMap<String, Vec<String>> = golden("assembled");
    let recs = car::records(&disc(&data, assets::GLOBALB)).unwrap();
    let pics = assets::Pictures::of_cars(&data).unwrap();
    let mut bad = Vec::new();
    for (name, want) in &want {
        let geo = Geometry::read(&disc(&data, &format!("CARS/{name}/GEOMETRY.geo"))).unwrap();
        let ct = car::car_type(&recs, name);
        let mut got = Vec::new();
        for lod in "ABCD".chars() {
            for drawn in [false, true] {
                for p in car::assemble(&geo, name, ct, lod, drawn) {
                    let m = floats(p.matrix.rows.into_iter().flatten().chain(p.matrix.at));
                    got.push(format!("{lod}{} {} {m} {} {}", drawn as u8, p.label, p.mirrored as u8, p.small_skin as u8));
                }
            }
        }
        got.push(car::types_of(&recs, name).iter().map(|r| r.name()).collect::<Vec<_>>().join(" "));
        let word = |b: bool| if b { "True" } else { "False" };
        got.push(match ct {
            Some(c) => format!("{:?} {} {} {:?}", c.available_skins(), c.default_skin(), word(c.traffic()), pics.skins(name)),
            None => format!("None None None {:?}", pics.skins(name)),
        });
        if got != *want {
            bad.push(format!("{name}: {}", parted(&got.join("\n"), &want.join("\n"))));
        }
    }
    none_differ("cars put together", want.len(), bad);
}

fn exported(data: &Path, car: &str, how: &CarExport) -> (tempfile::TempDir, Vec<hp2::Line>) {
    let (d, mut said) = (tempfile::tempdir().unwrap(), Vec::new());
    assets::export_car(data, car, d.path(), how, &mut |l| said.push(l)).unwrap();
    (d, said)
}

#[test]
fn a_car_goes_out_and_in_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(String, String, serde_json::Value)> = golden("models");
    let bad = want
        .par_iter()
        .filter_map(|(name, how, want)| {
            if let Some(kind) = how.strip_prefix("export") {
                let how = CarExport {
                    bare: kind == " bare",
                    skins: if kind == " all" { Skins::All } else { Skins::Default },
                    lod: kind.strip_prefix(" -").and_then(|l| l.chars().next()).unwrap_or('A'),
                    only: None,
                };
                let (d, _) = exported(&data, name, &how);
                let got = tree(d.path());
                return (serde_json::json!(got) != *want).then(|| format!("{name} export{kind}: {got:?} {want}"));
            }
            let (d, _) = exported(&data, name, &CarExport { bare: true, ..Default::default() });
            let mut mesh = obj::read_obj(&d.path().join(name).join(format!("{name}.obj"))).unwrap();
            bent(&mut mesh, how);
            let r = assets::rebuild_car(&data, name, mesh, None).unwrap();
            let want: Vec<String> = serde_json::from_value(want.clone()).unwrap();
            let said = report(&r.lines);
            let ok = [sha(&[&r.new]) == want[0], r.changed.join(" ") == want[1], said == want[2]];
            (ok != [true; 3]).then(|| format!("{name} {how}: file, changed, report {ok:?} {}", parted(&said, &want[2])))
        })
        .collect();
    none_differ("cars out and in", want.len(), bad);
}

#[test]
fn a_track_goes_out_and_in_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(String, String, serde_json::Value)> = golden("tracks");
    let bad = want
        .par_iter()
        .filter(|w| w.1 != "race")
        .filter_map(|(name, how, want)| {
            let d = tempfile::tempdir().unwrap();
            assets::export_track(&data, name, d.path(), how != "export", &mut |_| {}).unwrap();
            if how.starts_with("export") {
                let got = tree(d.path());
                return (serde_json::json!(got) != *want).then(|| format!("{name} {how}: {got:?} {want}"));
            }
            let mut mesh = obj::read_obj(&d.path().join(name).join(format!("{name}.obj"))).unwrap();
            bent(&mut mesh, how);
            let path = assets::track_file(&data, name).unwrap();
            let hashes = assets::Pictures::of_track(&data, name).unwrap().hashes;
            let r = assets::rebuild_track_from(path.clone(), stage::read(&path).unwrap(), name, mesh, "x.obj", hashes).unwrap();
            let want: Vec<String> = serde_json::from_value(want.clone()).unwrap();
            let ok = [sha(&[&r.new]) == want[0], r.changed.len().to_string() == want[1], sha(&[report(&r.lines).as_bytes()]) == want[2]];
            (ok != [true; 3]).then(|| format!("{name} {how}: file, changed, report {ok:?}"))
        })
        .collect();
    none_differ("tracks out and in", want.len(), bad);
}

#[test]
fn a_tracks_ground_routes_and_cameras_are_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(String, String, serde_json::Value)> = golden("tracks");
    let want: Vec<_> = want.into_iter().filter(|w| w.1 == "race").collect();
    let bad = want
        .par_iter()
        .filter_map(|(name, _, want)| {
            let buf = disc(&data, &format!("TRACKS/{name}.BUN"));
            let (g, routes, cams) = (Ground::read(&buf).unwrap(), track::read_routes(&buf).unwrap(), track::read_cameras(&buf).unwrap());
            let marks = track::read_markers(&buf).unwrap();
            let (o, m) = track::collision_obj("a.mtl", &g, &routes, &cams, &|_| [0.7; 3]);
            let mut names: Vec<String> = marks.iter().map(|(k, v)| format!("{k}:{}", v.len())).collect();
            names.sort();
            let mut say = Vec::new();
            for d in [Direction::Forward, Direction::Backward] {
                for [x, y, h] in track::start_places(&marks, d).into_iter().take(3) {
                    let e = g.elevation(x, y, None);
                    let say_e = e.map_or("None None".into(), |(z, t)| format!("{z:.3} {t}"));
                    say.push(format!("{x:.3} {y:.3} {h:.4} {say_e}"));
                    for k in 0..8 {
                        let (s, c) = (k as f64 * std::f64::consts::PI / 4.0).sin_cos();
                        let z = e.map_or(0.0, |e| e.0);
                        let w = g.wall_hit([x, y], [x + c * 20.0, y + s * 20.0], z + 0.2, z + 1.0);
                        say.push(w.map_or("-".into(), |w| format!("{:.4} {:.4}", w[0], w[1])));
                    }
                }
            }
            for c in &cams {
                say.push(format!("{} {} {:.3} {} {} {} {}", c.kind, c.name, c.fov, c.eye.len(), c.look.len(), c.faces.len(), c.area.len()));
            }
            let want: Vec<String> = serde_json::from_value(want.clone()).unwrap();
            let said = say.join("\n");
            let ok = [sha(&[o.as_bytes()]) == want[0], sha(&[m.as_bytes()]) == want[1], names.join(" ") == want[2], said == want[3]];
            (ok != [true; 4]).then(|| format!("{name}: obj, mtl, marks, rest {ok:?} {}", parted(&said, &want[3])))
        })
        .collect();
    none_differ("tracks' grounds", want.len(), bad);
}

type Job = (String, Vec<(String, usize, usize, bool)>, bool, bool);

#[test]
fn pictures_go_in_by_name_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(Job, String, String, String)> = golden("imported");
    let bad = want
        .par_iter()
        .filter_map(|((rel, pics, resize, deep), files, changed, lines)| {
            let d = tempfile::tempdir().unwrap();
            let paths = pics.iter().enumerate().map(|(i, (name, w, h, alpha))| {
                let (p, to) = (noise(*w, *h, 40 + i as u32), d.path().join(format!("{name}.png")));
                if *alpha {
                    p.write_png(&to).unwrap();
                } else {
                    let rgb: Vec<u8> = p.pixels().flat_map(|c| [c[0], c[1], c[2]]).collect();
                    image::RgbImage::from_raw(*w as u32, *h as u32, rgb).unwrap().save(&to).unwrap();
                }
                to
            });
            let g = assets::import_pictures(&data, rel, &paths.collect::<Vec<_>>(), *resize, *deep).unwrap();
            let mut made: Vec<String> = g.files.iter().map(|(p, b)| format!("{}:{}", history::rel_to(p, &data), sha(&[b]))).collect();
            made.sort();
            let said = report(&g.lines);
            let ok = [made.join(" ") == *files, g.changed.join(" ") == *changed, said == *lines];
            (ok != [true; 3]).then(|| format!("{rel} {pics:?}: files, changed, report {ok:?} {}", parted(&said, lines)))
        })
        .collect();
    none_differ("pictures by name", want.len(), bad);
}
