//! Every file of an install, the disc images opened and made: against the Python tool (golden/files.json, discs.json,
//! image.json).

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use common::Game;
use hp2::{Line, disc, files, iso};
use real::{data, disc as original, golden, none_differ, sha};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Files {
    index: String,
    there: Vec<(String, usize)>,
    extra: Vec<String>,
    survey: Vec<(String, u64, String, String, String, Option<String>)>,
    names: usize,
    sum: String,
}
#[test]
fn every_file_is_known_for_what_it_is() {
    let Some(from) = data() else { return };
    let want: Files = golden("files");
    let g = Game::new();
    std::fs::remove_dir_all(&g.data).unwrap();
    want.there.iter().for_each(|(rel, n)| g.put(rel, &vec![b'.'; *n]));
    want.extra.iter().for_each(|rel| g.put(rel, b"."));
    let (elf, glb) = (original(&from, "SLUS_203.62"), original(&from, "GLOBAL/GLOBALB.BUN"));
    g.put("SLUS_203.62", &elf);
    g.put("GLOBAL/GLOBALB.BUN", &glb);
    g.put("index.txt", &hp2::chunk::to_latin1(&want.index));
    let mut got: Vec<_> = files::survey(&g.data).unwrap().into_iter()
        .map(|e| (e.rel.clone(), e.size, e.status().to_string(), e.kind.to_string(), e.page.to_string(), e.real)).collect();
    got.sort();
    assert_eq!(got.len(), want.survey.len());
    none_differ("files", got.len(), got.iter().zip(&want.survey).filter(|(a, b)| a != b).map(|(a, b)| format!("{a:?}\n   wants {b:?}")).collect());
    // every name the game can ask for
    let every: BTreeMap<u32, String> = files::names_from(&elf, Some(&glb), &|_| true).into_iter().collect();
    assert_eq!(every.len(), want.names);
    assert_eq!(sha(&[every.iter().map(|(h, n)| format!("{h:08x} {n}\n")).collect::<String>().as_bytes()]), want.sum);
}

/// A game installed before 32 of the names were known and one installed since: the same files, said the same of.
#[test]
fn a_files_place_says_nothing_new_of_it() {
    let iso = images().join("Need for Speed - Hot Pursuit 2 (USA).iso");
    let Some(from) = data().filter(|_| iso.is_file()) else { return };
    let want: Files = golden("files");
    let plan = disc::Plan::read(&iso).unwrap();
    let new: BTreeMap<u32, &str> = plan.entries.iter().map(|e| (e.hash, &e.rel[..])).collect();
    let sizes: BTreeMap<&str, usize> = want.there.iter().map(|(rel, n)| (&rel[..], *n)).collect();
    let look = |moved: bool| {
        let g = Game::new();
        std::fs::remove_dir_all(&g.data).unwrap();
        let (mut index, mut by) = (String::new(), BTreeMap::new());
        for l in want.index.lines() {
            let (h, rel) = l.split_once(' ').unwrap();
            let h = u32::from_str_radix(h, 16).unwrap();
            let to = if moved { new[&h] } else { rel };
            g.put(to, &vec![b'.'; sizes.get(rel).copied().unwrap_or(1)]);
            index += &format!("{h:08x} {to}\n");
            by.insert(to.to_string(), h);
        }
        for rel in ["SLUS_203.62", "GLOBAL/GLOBALB.BUN"] {
            g.put(rel, &original(&from, rel));
        }
        g.put("index.txt", index.as_bytes());
        files::survey(&g.data).unwrap().into_iter()
            .filter_map(|e| Some((*by.get(&e.rel)?, (e.status().to_string(), e.kind.to_string(), e.page.to_string(), e.real.unwrap_or(e.rel).to_uppercase()))))
            .map(|(h, (status, kind, page, name))| (h, (status, kind, page, name.rsplit_once('.').unwrap().0.to_string())))
            .collect::<BTreeMap<u32, _>>()
    };
    let (old, now) = (look(false), look(true));
    assert!(old.len() == now.len() && old.len() > 340, "{} {}", old.len(), now.len());
    none_differ("files", old.len(), old.iter().filter(|(h, e)| now[h] != **e).map(|(h, e)| format!("{h:08x} {e:?}\n   is now {:?}", now[h])).collect());
}

#[derive(Deserialize)]
struct Unpacked {
    index: String,
    files: usize,
    tree: String,
    note: String,
    said: Vec<String>,
}
fn images() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../foundation_images")
}
/// The images there are; `whole`: all their files too (gigabytes read).
fn compare(whole: bool) {
    if !real::known() {
        return;
    }
    let want: BTreeMap<String, Unpacked> = golden("discs");
    let mut bad = Vec::new();
    for (name, want) in &want {
        let iso = images().join(name);
        if !iso.is_file() {
            eprintln!("no {name}: skipped");
            continue;
        }
        assert!(disc::is_disc(&iso), "{name}");
        let plan = disc::Plan::read(&iso).unwrap();
        let said: Vec<String> = plan.said.iter().map(Line::to_string).collect();
        // what the index alone has is another entry's file
        let there: std::collections::BTreeSet<&str> = plan.entries.iter().filter(|e| !e.twin).map(|e| &e.rel[..]).collect();
        let lost: Vec<&str> = plan.entries.iter().map(|e| &e.rel[..]).filter(|r| !there.contains(r)).collect();
        assert!(lost.is_empty(), "{name}: never written: {lost:?}");
        let written = plan.entries.iter().filter(|e| !e.twin).count() + 1;
        if sha(&[plan.index().as_bytes()]) != want.index || written != want.files || said != want.said || plan.note() != want.note {
            bad.push(format!("{name}: {said:?} {} files {written}, wants {:?} {} files {}", plan.note(), want.said, want.note, want.files));
        }
        if whole {
            let sums = parking_lot::Mutex::new(Vec::new());
            plan.files(&|rel, b| {
                sums.lock().push(format!("{rel} {}\n", sha(&[b])));
                Ok(())
            }, &|_, _| ()).unwrap();
            let mut sums = sums.into_inner();
            sums.sort();
            if sha(&[sums.concat().as_bytes()]) != want.tree {
                bad.push(format!("{name}: its files are others"));
            }
        }
    }
    none_differ("discs", want.len(), bad);
}
#[test]
fn a_disc_is_laid_out_as_the_installer_does() {
    compare(false);
}
#[test]
#[ignore = "reads twenty gigabytes"]
fn a_discs_files_are_the_same_bytes() {
    compare(true);
}

fn small_image(name: &str) -> Vec<u8> {
    let mut b = Vec::new();
    let gz = std::fs::File::open(real::files("disc").join(format!("{name}.iso.gz"))).unwrap();
    flate2::read::GzDecoder::new(gz).read_to_end(&mut b).unwrap();
    b
}
type Row = (String, String, String, usize, u64, u64, usize, Vec<String>);
#[test]
fn an_image_of_the_game_as_it_is_now() {
    let want: Vec<Row> = golden("image");
    let g = Game::new();
    std::fs::remove_dir_all(&g.data).unwrap();
    let mut got: Vec<Row> = Vec::new();
    for name in ["one", "two"] {
        let (src, dst) = (g.root().join(format!("{name}.iso")), g.root().join(format!("{name} new.iso")));
        std::fs::write(&src, small_image(name)).unwrap();
        for what in ["grown", "missing", "another disc"] {
            match what {
                "grown" => {
                    g.put("A/ONE.BIN", &[b'1'; 9000]);
                    g.put("TWO.BIN", &[b'2'; 5]);
                    g.put("A/SAME.BIN", &[b'3'; 4097]);
                    g.put("EMPTY.TAG", b"");
                    g.put("index.txt", b"00000011 A/ONE.BIN\n00000022 TWO.BIN\n00000033 A/SAME.BIN\n00000044 A/SAME.BIN\n00000055 EMPTY.TAG\n");
                }
                "missing" => std::fs::remove_file(g.path("TWO.BIN")).unwrap(),
                _ => {
                    g.put("TWO.BIN", b"2");
                    g.put("index.txt", b"00000011 A/ONE.BIN\n00000022 TWO.BIN\n");
                }
            }
            let mut said = Vec::new();
            let mut log = |l: Line| said.push(l.to_string());
            match iso::build(&src, &g.data, &dst, &mut log, &|_, _| ()) {
                Ok(r) => {
                    let bad = iso::check(&dst, &g.data, &mut log, &|_, _| ()).unwrap();
                    assert!(!r.over_dvd5);
                    got.push((name.into(), what.into(), sha(&[&std::fs::read(&dst).unwrap()]), r.files, r.archive_sectors, r.sectors, bad, said));
                    g.put("TWO.BIN", b"other");
                    let mut said = Vec::new();
                    let bad = iso::check(&dst, &g.data, &mut |l| said.push(l.to_string()), &|_, _| ()).unwrap();
                    got.push((name.into(), "read back".into(), "".into(), 0, 0, 0, bad, said));
                }
                Err(e) => got.push((name.into(), what.into(), e.to_string().replace(&g.root().display().to_string(), ""), 0, 0, 0, 0, said)),
            }
        }
    }
    assert!(g.leftovers().is_empty());
    none_differ("images", want.len(), got.iter().zip(&want).filter(|(a, b)| a != b).map(|(a, b)| format!("{a:?}\n   wants {b:?}")).collect());
    assert_eq!(got.len(), want.len());
    let one = g.root().join("one.iso");
    assert!(iso::build(&one, &g.data, &one, &mut |_| (), &|_, _| ()).is_err(), "never over the original");
}
/// The European discs' PAL.TAG is in no game folder: the image keeps it.
#[test]
fn an_image_of_a_european_game() {
    let g = Game::new();
    let (src, dst) = (g.root().join("europe.iso"), g.root().join("new.iso"));
    let mut b = small_image("one");
    let at = b.windows(4).position(|w| w == [0x55, 0, 0, 0]).unwrap();
    b[at..at + 4].copy_from_slice(&0xbf0a6606u32.to_le_bytes());
    std::fs::write(&src, b).unwrap();
    let to = disc::folder_for(&src);
    let d = disc::unpack(&src, &to, &mut |_| (), &|_, _| ()).unwrap();
    assert_eq!(files::read_index(&d).unwrap().len(), 4);
    iso::build(&src, &d, &dst, &mut |_| (), &|_, _| ()).unwrap();
    assert_eq!(iso::check(&dst, &d, &mut |_| (), &|_, _| ()).unwrap(), 0);
    let hashes = |p: &Path| iso::directory(&iso::Image::open(p).unwrap().read(iso::DIRECTORY).unwrap()).iter().map(|e| e.0).collect::<Vec<_>>();
    assert_eq!(hashes(&dst), hashes(&src));
}
#[test]
fn an_image_is_unpacked_once() {
    let g = Game::new();
    let src = g.root().join("mine.iso");
    std::fs::write(&src, b"no image at all").unwrap();
    assert!(!disc::is_disc(&src));
    // retail's archive is not in it under the names of the small one: made so by its hashes
    std::fs::write(&src, small_image("one")).unwrap();
    assert!(disc::is_disc(&src));
    let to = disc::folder_for(&src);
    assert_eq!(hp2::history::base_name(&to), "mine (ModManager)");
    assert!(!disc::unpacked(&src, &to));
    let mut said = Vec::new();
    let d = disc::unpack(&src, &to, &mut |l| said.push(l.to_string()), &|_, _| ()).unwrap();
    assert_eq!(d, to.join("data"));
    assert!(disc::unpacked(&src, &to));
    assert_eq!(std::fs::read(d.join("SLUS_203.62")).unwrap(), b"\x7fELF program");
    assert_eq!(files::read_index(&d).unwrap().len(), 5);
    // another game there is never written over
    let e = disc::unpack(&src, g.root(), &mut |_| (), &|_, _| ()).unwrap_err();
    assert!(e.to_string().contains("already holds a game"), "{e}");
    // the same image changed is another one
    std::fs::write(&src, [small_image("one"), vec![0; 2048]].concat()).unwrap();
    assert!(!disc::unpacked(&src, &to));
}
