//! The installed game for the checks that need a real one: read only, the originals where a file was changed. HP2_GAME names
//! its folder; without a game those checks are skipped. So they are without what golden/ holds of the game's own files: that is
//! not published.
#![allow(dead_code)]

use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What was taken from the game's files is here (and not in the public repository).
pub fn known() -> bool {
    let there = files("mini").is_dir();
    if !there {
        eprintln!("golden/ has nothing of the game's: skipped");
    }
    there
}
pub fn data() -> Option<PathBuf> {
    let game = std::env::var_os("HP2_GAME")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../recompwin"));
    let d = std::path::absolute(game.join("data")).unwrap();
    let there = d.join("index.txt").is_file();
    if !there {
        eprintln!("no game in {}: skipped", d.display());
    }
    (there && known()).then_some(d)
}
/// Underground 1, for the checks of its cars: read only. U1_GAME names its folder; without it those checks are skipped.
pub fn u1() -> Option<PathBuf> {
    let d = std::env::var_os("U1_GAME")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../work/donors/NFSU/game_info/data"));
    let there = hp2::donor::detect(&d) == Some("Underground");
    if !there {
        eprintln!("no Underground in {}: skipped", d.display());
    }
    (there && known()).then_some(d)
}
pub fn disc(data: &Path, rel: &str) -> Arc<Vec<u8>> {
    hp2::stage::original(&hp2::history::under(data, rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}
/// Where this install has a file: the port's installer up to 0.20 put the ones whose names it did not know under their hashes, and
/// golden/ was made on such a game.
pub fn place(data: &Path, rel: &str) -> String {
    let hash = hp2::history::base_name(rel.as_ref()).split('.').next().and_then(|s| u32::from_str_radix(s, 16).ok());
    let index = hp2::files::read_index(data).unwrap();
    index.into_iter().find(|x| Some(x.0) == hash).map_or(rel.into(), |x| x.1)
}
/// data\index.txt of that game.
pub fn index_then() -> String {
    golden::<serde_json::Value>("files")["index"].as_str().unwrap().into()
}
/// Where that game had a file of this install.
pub fn place_then(data: &Path, rel: &str) -> String {
    let hash = hp2::files::read_index(data).unwrap().into_iter().find(|x| x.1.eq_ignore_ascii_case(rel)).map(|x| format!("{:08x} ", x.0));
    hash.and_then(|h| index_then().lines().find_map(|l| l.strip_prefix(&h).map(String::from))).unwrap_or(rel.into())
}
/// What the Python tool made (tools/golden.py).
pub fn golden<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../golden/{name}.json"));
    serde_json::from_slice(&std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}
pub fn sha(parts: &[&[u8]]) -> String {
    let mut h = Sha1::new();
    parts.iter().for_each(|p| h.update(p));
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
/// All the differences of a comparison said together.
pub fn none_differ(what: &str, of: usize, bad: Vec<String>) {
    assert!(bad.is_empty(), "{what}: {} of {of} differ:\n{}", bad.len(), bad[..bad.len().min(25)].join("\n"));
}

/// tools/golden.py's noise().
pub fn noise(w: usize, h: usize, seed: u32) -> hp2::pic::Pic {
    let mut x = seed;
    let mut next = || {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        (x >> 24) as usize
    };
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for i in 0..w {
            let r: [usize; 4] = std::array::from_fn(|_| next());
            let a = if r[3] < 40 { 0 } else if r[3] < 90 { r[3] } else { 255 };
            px.extend([(i * 255 / (w - 1).max(1) * 3 + r[0]) / 4, (y * 255 / (h - 1).max(1) * 3 + r[1]) / 4,
                       ((i + y) % 256 + r[2]) / 2, a].map(|v| v as u8));
        }
    }
    hp2::pic::Pic::new(w, h, px)
}

/// tools/golden.py's signal().
pub fn signal(n: usize, ch: usize, seed: u32) -> Vec<i16> {
    let mut x = seed;
    (0..n * ch).map(|j| {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        let (i, c) = ((j / ch) as i64, (j % ch) as i64);
        let tri = (i * (37 + 11 * c + seed as i64 % 50) % 4096 - 2048).abs() * 14 - 14336;
        (tri + (x >> 24) as i64 * 16 - 2048) as i16
    }).collect()
}
pub fn sha_pcm(p: &[i16]) -> String {
    sha(&[&p.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>()])
}
/// The small input files golden.py leaves.
pub fn files(what: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../golden/files").join(what)
}

/// Lines as golden.py writes a report.
pub fn report(lines: &[hp2::Line]) -> String {
    lines.iter().map(|l| format!("{}{l}", if l.bad { "! " } else { "" })).collect::<Vec<_>>().join("\n")
}
/// Where two reports part.
pub fn parted(got: &str, want: &str) -> String {
    let (mut a, mut b) = (got.lines(), want.lines());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return "the same".into(),
            (x, y) if x != y => return format!("\n   made  {}\n   wants {}", x.unwrap_or("-"), y.unwrap_or("-")),
            _ => {}
        }
    }
}
/// golden.py's tree(): a folder's files as one hash, and how many.
pub fn tree(d: &Path) -> (String, usize) {
    let mut files = hp2::history::walk(d).into_iter().map(|p| (hp2::history::rel_to(&p, d), p)).collect::<Vec<_>>();
    files.sort();
    let one = |(rel, p): &(String, PathBuf)| {
        let b = std::fs::read(p).unwrap();
        let sum = if rel.ends_with(".png") {
            let p = hp2::pic::Pic::decode(&b).unwrap().0;
            sha(&[format!("{}x{}", p.w, p.h).as_bytes(), &p.px])
        } else {
            sha(&[&b])
        };
        format!("{rel} {sum}\n")
    };
    (sha(&[files.iter().map(one).collect::<String>().as_bytes()]), files.len())
}
/// golden.py's bent(): an OBJ as someone's editor could have left it.
pub fn bent(m: &mut hp2::obj::ObjMesh, how: &str) {
    match how {
        "cm" => m.v.iter_mut().for_each(|p| *p = p.map(|c| c * 100.0)),
        "plain" => {
            m.colour.iter_mut().for_each(|c| *c = None);
            for (n, faces) in &mut m.objects {
                n.push_str(".001");
                faces.iter_mut().flat_map(|f| &mut f.1).for_each(|c| c.2 = None);
            }
        }
        "wide" => m.v.iter_mut().for_each(|p| *p = [p[0] * 1.08, p[1], p[2] * 1.05 + 0.01]),
        "strange" => {
            let n = m.materials.len() as u32;
            m.materials.extend(["NONE", "strange", "WINDOW__f8080"].map(String::from));
            for (_, faces) in &mut m.objects {
                faces.reverse();
                for (i, (mat, tri)) in faces.iter_mut().enumerate() {
                    if i % 7 == 3 {
                        tri.iter_mut().for_each(|c| c.1 = None);
                    }
                    *mat = match i {
                        i if i % 5 == 2 => n,
                        i if i % 11 == 4 => n + 1,
                        i if i % 13 == 6 => n + 2,
                        _ => *mat,
                    };
                }
            }
        }
        _ => {}
    }
}
