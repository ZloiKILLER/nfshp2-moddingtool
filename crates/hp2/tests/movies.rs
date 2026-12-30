//! The movies seen, taken out and made of videos, against the Python tool.

#[path = "common/real.rs"]
mod real;
use hp2::codec::Rgb;
use hp2::history::{orig, under};
use hp2::movie::{self, Avi, Fit, New};
use rayon::prelude::*;
use real::*;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::path::Path;
use std::sync::Arc;

fn how(v: &Value) -> Fit {
    match v.as_str().unwrap() {
        "bars" => Fit::Bars,
        "crop" => Fit::Crop,
        _ => Fit::Stretch,
    }
}
fn hexed(h: Sha1) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
fn look(m: &Arc<Avi>, some: usize, size: u64) -> Value {
    let (mut h, mut k) = (Sha1::new(), 0);
    for f in m.frames().unwrap().take(some) {
        h.update(&f.unwrap().px);
        k += 1;
    }
    let sound = if size < 40000000 { m.sound() } else { None };
    json!([m.w, m.h, m.codec(), m.scale, m.rate, m.has_sound, m.count(), m.count(), k, hexed(h), sound.map_or(String::new(), |p| sha_pcm(&p.data))])
}

fn job(data: &Path, job: &Value, want: &Value) -> Option<String> {
    let n = |i: usize| job[i].as_u64().unwrap() as usize;
    let s = |i: usize| job[i].as_str().unwrap();
    let mut said = Vec::new();
    let mut log = |l: hp2::Line| said.push(l.to_string());
    let got = match s(0) {
        "fit" => {
            let p = noise(n(2), n(1), (n(2) + n(4)) as u32);
            let p = Rgb { w: p.w, h: p.h, px: p.pixels().flat_map(|c| [c[0], c[1], c[2]]).collect() };
            json!(sha(&[&movie::fitted(&p, n(3), n(4), job[5].as_f64().unwrap(), how(&job[6])).px]))
        }
        "read" => {
            let got = movie::read_video(&files("video").join(s(1)), n(2), n(3), job[4].as_f64().unwrap(), &mut log).unwrap();
            json!([got.len(), sha(&got.iter().map(|p| &p.px[..]).collect::<Vec<_>>()), said])
        }
        kind => {
            let p = under(data, &place(data, s(1)));
            let p = if orig(&p).is_file() { orig(&p) } else { p };
            let m = Arc::new(Avi::file(&p).unwrap());
            match kind {
                "look" => look(&m, n(2), p.metadata().unwrap().len()),
                "in" => {
                    let new = New { video: files("video").join(s(2)), wav: job[3].as_str().map(|w| files("video").join(w)), quality: n(4) as i32, how: how(&job[5]) };
                    let b = movie::import(&m, s(1), &new, &mut |_, _| (), &mut log).unwrap();
                    let name = hp2::history::base_name(s(1).as_ref());
                    json!([sha(&[&b]), said.iter().map(|l| l.replace(&name, "OUT.AVI")).collect::<Vec<_>>()])
                }
                _ => {
                    let d = tempfile::tempdir().unwrap();
                    let out = d.path().join("OUT.AVI");
                    movie::export(&m, &out, &mut |_, _| (), &mut log).unwrap();
                    let base = |rel: &str| hp2::history::base_name(rel.as_ref());
                    let said: Vec<String> = said.iter().map(|l| l.replace(&base(&place(data, s(1))), &base(s(1)))).collect();
                    return exported(&out, &said, want);
                }
            }
        }
    };
    (got != *want).then(|| format!("{job}: {got}, wants {want}"))
}
/// The JPEGs are another encoder's: their pictures are near the old ones; all the rest but the file's size is the same.
fn exported(out: &Path, said: &[String], want: &Value) -> Option<String> {
    let m = Arc::new(Avi::file(out).unwrap());
    let b = std::fs::read(out).unwrap();
    let tags = m.chunks.iter().map(|c| String::from_utf8_lossy(&c.0).into_owned()).collect::<Vec<_>>().join(" ");
    let sound: Vec<u8> = m.chunks.iter().filter(|c| &c.0 == b"01wb").flat_map(|c| b[c.1..c.1 + c.2].to_vec()).collect();
    let means: Vec<[f64; 3]> = m.frames().unwrap().map(|f| {
        let f = f.unwrap();
        std::array::from_fn(|c| f.px.iter().skip(c).step_by(3).map(|x| *x as f64).sum::<f64>() / (f.w * f.h) as f64)
    }).collect();
    let near = means.iter().step_by((means.len() / 20).max(1)).zip(want[3].as_array().unwrap())
        .all(|(a, b)| (0..3).all(|c| (a[c] - b[c].as_f64().unwrap()).abs() < 1.0));
    let said: Vec<&str> = said.iter().map(|l| l.split(" -> ").next().unwrap()).collect();
    let ok = [json!(sha(&[&b[..4], &b[8..m.movi]])) == want[0], json!(tags) == want[1], json!(sha(&[&sound])) == want[2], near, json!(means.len()) == want[4], json!(said) == want[5]];
    (ok != [true; 6]).then(|| format!("out: head, chunks, sound, pictures, count, report {ok:?} {said:?}"))
}

#[test]
fn movies_go_out_and_in_the_same() {
    let Some(data) = data() else { return };
    let want: Vec<(Value, Value)> = golden("movies");
    let bad = want.par_iter().filter_map(|(j, w)| job(&data, j, w)).collect();
    none_differ("movies", want.len(), bad);
}
#[test]
fn a_file_that_is_no_video_is_refused() {
    let p = files("video").join("words.mp4");
    assert_eq!(movie::read_video(&p, 64, 64, 30.0, &mut |_| ()).err().unwrap().to_string(), "words.mp4: this video cannot be opened");
    assert!(Avi::file(&p).is_err());
}
#[test]
fn the_movies_stand_a_folders_own_first() {
    let Some(data) = data() else { return };
    let want: Vec<(Value, Value)> = golden("movies");
    let want: Vec<String> = want.iter().filter(|(j, _)| j[0] == "look").map(|(j, _)| place(&data, j[1].as_str().unwrap())).collect();
    let got = movie::list(&data);
    assert_eq!(got.iter().collect::<std::collections::BTreeSet<_>>(), want.iter().collect());
    let deep = |r: &String| r.matches('/').count();
    assert!(got.is_sorted_by_key(deep), "{got:?}");
}
