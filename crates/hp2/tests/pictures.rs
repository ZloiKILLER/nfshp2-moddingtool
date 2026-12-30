//! Pictures and texture packs against what the Python tool makes of them.

#[path = "common/real.rs"]
mod real;
use hp2::geometry::Geometry;
use hp2::pic::{Filter, Pic, nearest_size};
use hp2::strip::{decode_strip, encode_strip};
use hp2::{quant, tex};
use rayon::prelude::*;
use real::*;
use std::collections::BTreeMap;

type Want = BTreeMap<String, String>;

#[test]
fn another_size_and_a_palette_come_out_as_pillows() {
    let want: Want = golden("pic");
    let mut got = Want::new();
    for (k, (w, h)) in [(64, 64), (37, 91), (128, 32), (8, 200)].into_iter().enumerate() {
        let p = noise(w, h, 100 + k as u32);
        got.insert(format!("noise {k}"), sha(&[&p.px]));
        for (ow, oh) in [(32, 32), (64, 64), (100, 40), (7, 13), (w, 2 * h), (256, 128)] {
            got.insert(format!("lanczos {k} {ow} {oh}"), sha(&[&p.scaled(ow, oh).px]));
            got.insert(format!("box {k} {ow} {oh}"), sha(&[&p.resized(ow, oh, Filter::Box).px]));
            let red: Vec<u8> = p.pixels().map(|c| c[0]).collect();
            got.insert(format!("nearest {k} {ow} {oh}"), sha(&[&nearest_size(&red, w, h, ow, oh)]));
        }
    }
    for (k, (w, h)) in [(64, 64), (128, 128), (200, 100), (256, 256)].into_iter().enumerate() {
        let px: Vec<quant::Rgba> = noise(w, h, 500 + k as u32).pixels().collect();
        for entries in [16, 14, 256, 200] {
            for (c, clear) in [(0, false), (1, true)] {
                let (pal, idx) = quant::quantize(&px, entries, clear);
                got.insert(format!("quant {k} {entries} {c}"), sha(&[pal.as_flattened(), &idx]));
            }
        }
    }
    let bad = want.iter().filter(|(k, v)| got.get(*k) != Some(v)).map(|(k, _)| k.clone()).collect();
    none_differ("sizes and palettes", want.len(), bad);
}

#[test]
fn every_texture_of_the_disc_is_read_as_the_python_tool_reads_it() {
    let Some(data) = data() else { return };
    let want: BTreeMap<String, (usize, String)> = golden("textures");
    let bad = want
        .par_iter()
        .filter_map(|(rel, (n, sum))| {
            let buf = disc(&data, rel);
            let ts = tex::read_textures(&buf);
            let mut parts: Vec<Vec<u8>> = Vec::new();
            for t in &ts {
                let head = format!("{:08x} {} {} {} {} {}", t.hash, t.width, t.height, t.bpp, t.levels, t.parent as i64);
                parts.push(hp2::chunk::to_latin1(&format!("{} {head}", t.name)));
                parts.push(tex::shown(t, &buf, 0).map_or(b"-".to_vec(), |p| p.px));
            }
            let got = sha(&parts.iter().map(|p| &p[..]).collect::<Vec<_>>());
            (ts.len() != *n || got != *sum).then(|| format!("{rel}: {} of {n}", ts.len()))
        })
        .collect();
    none_differ("texture files", want.len(), bad);
}

type Job = (String, String, usize, usize, Option<u8>, i64);

#[test]
fn a_picture_put_into_a_texture_gives_the_same_file() {
    let Some(data) = data() else { return };
    let want: Vec<(Job, String, String)> = golden("replace");
    assert!(want.len() > 100);
    let bad = want
        .par_iter()
        .filter_map(|((rel, name, w, h, bpp, seed), sum, how)| {
            let mut buf = disc(&data, rel).to_vec();
            let ts = tex::read_textures(&buf);
            let t = ts.iter().find(|x| x.name == *name && x.parent == 0).unwrap();
            let or = |a: usize, b: usize| if a == 0 { b } else { a };
            let (w, h) = (or(*w, t.width), or(*h, t.height));
            let p = match seed {
                0 => {
                    let o = ts.iter().find(|x| x.parent == 0 && x.name != *name && x.width >= 32).unwrap();
                    tex::decode(o, &buf).unwrap().scaled(w, h)
                }
                ..0 => {
                    let p = tex::decode(t, &buf).unwrap();
                    let turned = (0..p.h).flat_map(|y| (0..p.w).rev().map(move |x| (x, y))).flat_map(|(x, y)| p.at(x, y));
                    Pic::new(p.w, p.h, turned.collect())
                }
                _ => noise(w, h, *seed as u32),
            };
            let (got, said) = match tex::replace(&mut buf, t, &p, *bpp, &ts) {
                Ok(d) => (sha(&[&buf]), d.how.to_string()),
                Err(e) => ("refused".to_string(), e.to_string()),
            };
            (got != *sum || said != *how).then(|| format!("{rel} {name} {w}x{h} {bpp:?} {seed}: {said} / {how}"))
        })
        .collect();
    none_differ("pictures put in", want.len(), bad);
}

#[test]
fn every_car_of_the_disc_is_written_back_as_it_was() {
    let Some(data) = data() else { return };
    let cars: Vec<_> = std::fs::read_dir(data.join("CARS")).unwrap().flatten().filter(|d| d.path().join("GEOMETRY.geo").is_file()).collect();
    assert_eq!(cars.len(), 44);
    let bad = cars
        .par_iter()
        .filter_map(|d| {
            let car = d.file_name().to_string_lossy().into_owned();
            let buf = disc(&data, &format!("CARS/{car}/GEOMETRY.geo"));
            let geo = Geometry::read(&buf).unwrap();
            let mut why = Vec::new();
            if geo.write() != **buf {
                why.push("the file");
            }
            for s in geo.solids() {
                for (st, pk) in s.strips.iter().zip(&s.packets) {
                    if encode_strip(st, Some(st.raw_adc)).unwrap() != *pk {
                        why.push("a packet");
                    }
                    if decode_strip(&encode_strip(st, None).unwrap()).unwrap().dead != st.dead {
                        why.push("the restarts");
                    }
                }
            }
            (!why.is_empty()).then(|| format!("{car}: {}", why.join(", ")))
        })
        .collect();
    none_differ("cars", cars.len(), bad);
}
