//! Saving, the originals, the earlier versions and the packages: nothing of the game is ever lost.

mod common;
#[path = "common/real.rs"]
mod real;
use common::*;
use hp2::{pic::Pic, stage, tex};
use hp2::history::{self as hist, State};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

/// A package of these files; `stored`: what the zip really holds of one of them (a damaged package).
fn package(g: &Game, name: &str, files: &[(&str, &str)], disc: &[(&str, String)], stored: &[(&str, &str)]) -> PathBuf {
    let out = g.root().join(format!("{name}.hp2mod"));
    let tmp = g.root().join("one");
    let list: Vec<serde_json::Value> = files
        .iter()
        .map(|(rel, b)| {
            fs::write(&tmp, b).unwrap();
            let d = disc.iter().find(|d| d.0 == *rel).map(|d| d.1.clone());
            serde_json::json!({"path": rel, "size": b.len(), "sha1": hist::sha1(&tmp).unwrap(), "disc_sha1": d})
        })
        .collect();
    let mut z = zip::ZipWriter::new(fs::File::create(&out).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("manifest.json", o).unwrap();
    let man = serde_json::json!({"format": 1, "name": name, "version": "1", "author": "", "files": list});
    z.write_all(man.to_string().as_bytes()).unwrap();
    for (rel, b) in files {
        z.start_file(format!("files/{rel}"), o).unwrap();
        z.write_all(stored.iter().find(|s| s.0 == *rel).map_or(*b, |s| s.1).as_bytes()).unwrap();
    }
    z.finish().unwrap();
    out
}

fn install(g: &Game, name: &str, files: &[(&str, &str)]) -> String {
    hist::install(&g.data, &package(g, name, files, &[], &[]), &mut |_| {}).unwrap().id
}
fn remove(g: &Game, id: &str) {
    hist::remove(&g.data, id, &mut |_| {}).unwrap();
}
fn changed(g: &Game) -> Vec<String> {
    hist::changed_files(&g.data)
}

#[test]
fn the_first_save_keeps_the_original_and_a_second_one_the_version_it_replaces() {
    let g = Game::new();
    g.save(TEX, b"one").unwrap();
    assert_eq!((g.text(TEX), g.text("CARS/TEXTURES.tex.orig")), ("one".into(), "disc textures".into()));
    assert!(hist::versions(&g.path(TEX)).is_empty());
    g.save(TEX, b"two").unwrap();
    g.save(TEX, b"two").unwrap(); // the same again: no version
    let v = hist::versions(&g.path(TEX));
    assert_eq!((v.len(), v[0].why.as_str(), fs::read(&v[0].path).unwrap()), (1, "write", b"one".to_vec()));
}

#[test]
fn an_added_file_is_listed_and_taken_out_by_restore() {
    let g = Game::new();
    g.save("SOUND/NEW.MSH", b"bank").unwrap();
    assert_eq!(changed(&g), ["SOUND/NEW.MSH"]);
    hist::restore_files([g.path("SOUND/NEW.MSH")], "restore").unwrap();
    assert_eq!((g.read("SOUND/NEW.MSH"), changed(&g).len()), (None, 0));
}

#[test]
fn a_file_an_older_tool_added_is_found_by_the_index() {
    let g = Game::new();
    g.put("SOUND/OLD.MSH", b"bank");
    let idx = g.read("index.txt").unwrap();
    g.put("index.txt.orig", &idx);
    g.put("index.txt", &[&idx[..], b"12345678 SOUND/OLD.MSH\n"].concat());
    assert!(changed(&g).contains(&"SOUND/OLD.MSH".into()));
}

#[test]
fn all_the_files_of_a_save_or_none() {
    let g = Game::new();
    g.save(GEO, b"earlier").unwrap();
    let busy = held(&g.path(GLB));
    let files = [(TEX, "t"), (GEO, "g"), ("SOUND/N.MSH", "n"), (GLB, "b")].map(|(p, b)| (g.path(p), b.as_bytes().to_vec()));
    let e = hist::write_files(files, "write").unwrap_err();
    assert!(e.to_string().starts_with("GLOBALB.BUN can't be written: close the game"), "{e}");
    drop(busy);
    assert_eq!([TEX, GEO, GLB, "SOUND/N.MSH"].map(|p| g.text(p)), ["disc textures", "earlier", "disc globals", "-"]);
    assert_eq!((changed(&g), g.leftovers().len()), (vec![GEO.to_string()], 0));
}

#[test]
fn the_original_written_again_is_no_change() {
    let g = Game::new();
    g.save(TEX, b"mine").unwrap();
    g.save(TEX, b"disc textures").unwrap();
    assert_eq!((changed(&g).len(), g.text(TEX).as_str()), (0, "disc textures"));
}

#[test]
fn the_oldest_of_five_versions_comes_back() {
    let g = Game::new();
    for k in 0..7 {
        g.save(TEX, format!("v{k}").as_bytes()).unwrap();
    }
    let v = hist::versions(&g.path(TEX));
    assert_eq!(v.len(), hist::KEEP);
    hist::put_back(&g.path(TEX), &v[4].path).unwrap();
    assert_eq!(g.text(TEX), "v1");
}

#[test]
fn versions_are_reached_after_the_original_is_back() {
    let g = Game::new();
    g.save(TEX, b"mine").unwrap();
    hist::restore_files([g.path(TEX)], "restore").unwrap();
    assert_eq!((g.text(TEX).as_str(), hist::original_with_versions(&g.data)), ("disc textures", vec![TEX.to_string()]));
    hist::put_back(&g.path(TEX), &hist::versions(&g.path(TEX))[0].path).unwrap();
    assert_eq!((g.text(TEX), g.text("CARS/TEXTURES.tex.orig")), ("mine".into(), "disc textures".into()));
}

#[test]
fn mods_over_one_another_are_taken_out_in_any_order() {
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0], [1, 0, 2], [0, 2, 1], [2, 0, 1]] {
        let g = Game::new();
        let ids = ["A", "B", "C"].map(|n| install(&g, n, &[(TEX, n)]));
        let mut left = vec![0, 1, 2];
        for k in order {
            remove(&g, &ids[k]);
            left.retain(|x| *x != k);
            let want = left.last().map_or("disc textures", |k| ["A", "B", "C"][*k]);
            assert_eq!(g.text(TEX), want, "{order:?}");
        }
        assert_eq!((changed(&g).len(), hist::installed(&g.data).len()), (0, 0));
    }
}

/// The newer version of a mod brings some of the older one's files again, just as they were.
#[test]
fn a_file_two_mods_bring_stays_until_both_are_out() {
    const NEW: &str = "SOUND/N.MSH";
    let (old, new) = ([(TEX, "v"), (NEW, "bank")], [(TEX, "v"), (NEW, "bank"), (GEO, "car")]);
    let there = |g: &Game| [TEX, NEW, GEO].map(|p| g.text(p));
    for (mine, bank) in [("", "-"), ("mine", "older bank")] {
        for older_first in [true, false] {
            let g = Game::new();
            if !mine.is_empty() {
                g.save(TEX, mine.as_bytes()).unwrap();
                install(&g, "Bank", &[(NEW, bank)]);
            }
            let was = there(&g);
            let ids = [install(&g, "M", &old), install(&g, "M", &new)];
            remove(&g, &ids[if older_first { 0 } else { 1 }]);
            assert_eq!(there(&g), ["v", "bank", if older_first { "car" } else { "disc car" }], "{mine} {older_first}");
            assert!(hist::changed_since(&g.data, hist::installed(&g.data).last().unwrap()).unwrap().is_empty());
            remove(&g, &ids[if older_first { 1 } else { 0 }]);
            assert_eq!(there(&g), was, "{mine} {older_first}");
        }
    }
}

/// index.txt says which files there are: the game does not start when it names one that is not there.
#[test]
fn index_txt_names_the_files_of_every_mod_and_of_no_other() {
    const INDEX: &str = "index.txt";
    let orders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    for order in orders {
        for out in orders {
            let g = Game::new();
            let disc = g.text(INDEX);
            let sum = hist::sha1(&g.path(INDEX)).unwrap();
            // (the second and the third bring one file both)
            let brings = [vec!["SOUND/A.MSH"], vec!["SOUND/B.MSH", "SOUND/BOTH.MSH"], vec!["SOUND/BOTH.MSH", "SOUND/C.MSH"]];
            let named = |g: &Game| -> Vec<String> { g.text(INDEX).lines().map(|l| l.split_once(' ').unwrap().1.to_string()).collect() };
            let mut ids = [const { String::new() }; 3];
            for k in order {
                let lines: String = brings[k].iter().map(|f| format!("{:08X} {f}\n", 0x1000 + f.bytes().map(u32::from).sum::<u32>())).collect();
                let index = disc.clone() + &lines;
                let files: Vec<(&str, &str)> = brings[k].iter().map(|f| (*f, "bank")).chain([(INDEX, &index[..])]).collect();
                let p = package(&g, &format!("Mod {k}"), &files, &[(INDEX, sum.clone())], &[]);
                ids[k] = hist::install(&g.data, &p, &mut |_| {}).unwrap().id;
            }
            assert_eq!(named(&g).len(), 2 + 4, "{order:?} in");
            for (n, k) in out.into_iter().enumerate() {
                remove(&g, &ids[k]);
                let names = named(&g);
                names.iter().for_each(|f| assert!(g.path(f).is_file(), "{order:?} in, {:?} out: index.txt names {f}", &out[..=n]));
                let left = out[n + 1..].iter().flat_map(|k| &brings[*k]);
                left.for_each(|f| assert!(g.path(f).is_file() && names.iter().any(|x| x == f), "{order:?} in, {:?} out: {f} is lost", &out[..=n]));
            }
            assert_eq!((g.text(INDEX), changed(&g).len()), (disc, 0));
        }
    }
}

#[test]
fn restore_all_then_uninstall_keeps_the_original() {
    let g = Game::new();
    g.save(TEX, b"mine").unwrap();
    let a = install(&g, "A", &[(TEX, "A")]);
    hist::restore_files([g.path(TEX)], "restore").unwrap();
    remove(&g, &a);
    assert_eq!(g.text(TEX), "disc textures");
}

#[test]
fn all_the_originals_leave_no_mod_behind() {
    let g = Game::new();
    g.save(GLB, b"mine").unwrap();
    install(&g, "A", &[(GLB, "A"), ("SOUND/NEW.MSH", "bank")]);
    g.save(GEO, b"mine too").unwrap();
    assert_eq!(hist::all_originals(&g.data).unwrap(), 3);
    assert_eq!([GLB, GEO, "SOUND/NEW.MSH"].map(|p| g.text(p)), ["disc globals", "disc car", "-"]);
    assert_eq!((changed(&g).len(), hist::installed(&g.data).len()), (0, 0));
    assert!(hist::versions(&g.path(GLB)).iter().any(|v| fs::read(&v.path).unwrap() == b"A"));
}

#[test]
fn a_new_file_goes_with_its_package() {
    let g = Game::new();
    let a = install(&g, "A", &[("SOUND/N.MSH", "bank")]);
    assert_eq!(changed(&g), ["SOUND/N.MSH"]);
    remove(&g, &a);
    assert_eq!((g.read("SOUND/N.MSH"), changed(&g).len()), (None, 0));
}

#[test]
fn a_damaged_package_changes_nothing() {
    let g = Game::new();
    let p = package(&g, "A", &[(TEX, "A"), (GLB, "B")], &[], &[(GLB, "broken")]);
    assert!(hist::install(&g.data, &p, &mut |_| {}).is_err());
    let mut half = fs::read(&p).unwrap();
    half.truncate(half.len() / 2);
    fs::write(&p, half).unwrap();
    let e = hist::install(&g.data, &p, &mut |_| {}).unwrap_err();
    assert_eq!(e.to_string(), "A.hp2mod is not a mod package, or it is damaged.");
    assert_eq!((g.text(TEX).as_str(), g.text(GLB).as_str()), ("disc textures", "disc globals"));
    assert_eq!((changed(&g).len(), hist::installed(&g.data).len(), g.leftovers().len()), (0, 0, 0));
}

#[test]
fn paths_outside_the_game_or_over_the_originals_are_refused() {
    let g = Game::new();
    for rel in ["..\\..\\x.txt", "CARS\\..\\..\\x", "/x", "C:/x", "../x", "CARS/TEXTURES.tex.orig", "SLUS_203.62", "a.exe",
                "CARS/x.new", "CARS//x", "CARS/x. ", "", "CARS/nul.tex", "CARS/a?b"] {
        assert!(hist::read_package(&package(&g, "bad", &[(rel, "x")], &[], &[])).is_err(), "{rel:?}");
    }
}

#[test]
fn another_regions_file_is_told_apart_from_a_change() {
    let g = Game::new();
    let sum = |rel: &str| hist::sha1(&g.path(rel)).unwrap();
    let p = package(&g, "A", &[(TEX, "A"), (GLB, "B")], &[(TEX, "0".repeat(40)), (GLB, sum(GLB))], &[]);
    let got = hist::check_package(&g.data, &hist::read_package(&p).unwrap()).unwrap();
    assert_eq!(got, [(TEX.into(), State::AnotherGame), (GLB.into(), State::OverOriginal)]);
    g.save(GLB, b"mine").unwrap();
    let p = package(&g, "B", &[(GLB, "B")], &[(GLB, sum("GLOBAL/GLOBALB.BUN.orig"))], &[]);
    let got = hist::check_package(&g.data, &hist::read_package(&p).unwrap()).unwrap();
    assert_eq!(got, [(GLB.into(), State::OverChange)]);
}

#[test]
fn a_package_made_here_brings_the_changes_into_another_game() {
    let (g, h) = (Game::new(), Game::new());
    g.save("SOUND/NEW.MSH", b"bank").unwrap();
    g.save(TEX, b"mine").unwrap();
    let out = g.root().join("Мой мод.hp2mod");
    let about = hist::About { name: "Мой мод".into(), author: "я".into(), ..Default::default() };
    hist::make_package(&g.data, &out, &changed(&g), &about, &mut |_, _| true).unwrap();
    let rec = hist::install(&h.data, &out, &mut |_| {}).unwrap();
    assert_eq!((rec.name.as_str(), h.text(TEX), h.text("SOUND/NEW.MSH")), ("Мой мод", "mine".into(), "bank".into()));
    assert!(hist::changed_since(&h.data, &rec).unwrap().is_empty());
    h.save(TEX, b"later").unwrap();
    assert_eq!(hist::changed_since(&h.data, &rec).unwrap(), [TEX]);
}

/// 32 files of the disc lie elsewhere in the games installed before their names were known: a mod finds them either way.
#[test]
fn a_mod_finds_the_files_whose_names_were_not_known() {
    let places = [("38aae9f9", "SOUND/unnamed_38aae9f9.MSB", "SOUND/NEWETESTAROSA.MSB"), ("38aae9ff", "SOUND/unnamed_38aae9f9.MSH", "SOUND/NEWETESTAROSA.MSH"),
                  ("cea9f930", "SOUND/SPEECH/unnamed_cea9f930.table", "SOUND/SPEECH/HOTPURSUIT2PS2.NAM"),
                  ("5d50ec33", "MOVIES/unnamed/5d50ec33.avi", "MOVIES/LARGEWORLDDEMOEVENT256.AVI"),
                  ("74bf07b7", "REPLAY/DEMO/william_74bf07b7.replay", "REPLAY/DEMODISC/BLACKSPIDER.replay")];
    let of = |new: bool| {
        let g = Game::new();
        let rel = |p: &(&str, &'static str, &'static str)| if new { p.2 } else { p.1 };
        places.iter().for_each(|p| g.put(rel(p), format!("disc {}", p.0).as_bytes()));
        let index: String = places.iter().map(|p| format!("{} {}\n", p.0, rel(p))).collect();
        g.put("index.txt", format!("00000001 {TEX}\n{index}").as_bytes());
        (g, places.map(|p| rel(&p)))
    };
    for new in [false, true] {
        let ((made, theirs), (g, ours)) = (of(new), of(!new));
        // the mod: each of the files changed, and one the disc never had, which the index names
        theirs.iter().for_each(|rel| made.save(rel, format!("mod {rel}").as_bytes()).unwrap());
        made.save("SOUND/NEW.MSH", b"bank").unwrap();
        made.save("index.txt", format!("{}0000abcd SOUND/NEW.MSH\n", made.text("index.txt")).as_bytes()).unwrap();
        let out = g.root().join("mod.hp2mod");
        hist::make_package(&made.data, &out, &changed(&made), &hist::About { name: "mod".into(), ..Default::default() }, &mut |_, _| true).unwrap();
        let index = g.text("index.txt");
        let look = hist::look_package(&g.data, &out).unwrap().1;
        assert!(ours.iter().all(|rel| look.contains(&(rel.to_string(), State::OverOriginal))), "{look:?}");
        let id = hist::install(&g.data, &out, &mut |_| {}).unwrap().id;
        for (a, b) in ours.iter().zip(&theirs) {
            assert_eq!((g.text(a), g.text(b)), (format!("mod {b}"), "-".into()));
        }
        // the index stays this game's, with the mod's own line
        assert_eq!(g.text("index.txt"), format!("{index}0000abcd SOUND/NEW.MSH\n"));
        assert!(hist::changed_since(&g.data, &hist::installed(&g.data)[0]).unwrap().is_empty());
        remove(&g, &id);
        assert!(changed(&g).is_empty() && g.text("index.txt") == index);
        assert!(places.iter().zip(&ours).all(|(p, rel)| g.text(rel) == format!("disc {}", p.0)));
        assert_eq!(g.text("SOUND/NEW.MSH"), "-");
    }
}

#[test]
fn a_damaged_list_of_mods_is_kept_aside() {
    let g = Game::new();
    install(&g, "A", &[(TEX, "A")]);
    let list = g.root().join("modsuite").join("mods.json");
    fs::write(&list, "[{\"id\": ").unwrap();
    assert!(hist::installed(&g.data).is_empty());
    assert!(g.root().join("modsuite").join("mods.json.damaged").is_file());
}

#[test]
fn a_file_tells_when_it_was_written() {
    let g = Game::new();
    g.save(TEX, b"one").unwrap();
    let t = hist::written(&g.path(TEX)).unwrap();
    assert_eq!((t.len(), &t[..2], &t[4..5], &t[10..11], &t[13..14]), (16, "20", "-", " ", ":"), "{t}");
    assert_eq!(hist::written(&g.path("CARS/NONE.TEX")), None);
}
/// Cyrillic letters, spaces, an ampersand, and more than Windows' old 260 letters.
#[test]
fn a_game_in_an_odd_folder() {
    let g = Game::within(&["Игры и всё прочее", "Need for Speed & Ко (копия) 'новая' ёЁ№", &"очень длинное имя ".repeat(9).trim(), &"ещё длиннее ".repeat(9).trim()].join("\\"));
    assert!(g.path(GEO).as_os_str().len() > 300);
    g.save(GEO, b"mine").unwrap();
    g.save(GEO, b"mine again").unwrap();
    assert_eq!(changed(&g), [GEO]);
    let v = hist::versions(&g.path(GEO));
    assert_eq!(v.len(), 1);
    install(&g, "Мод", &[(GEO, "of the mod")]);
    assert_eq!(g.text(GEO), "of the mod");
    hist::put_back(&g.path(GEO), &v[0].path).unwrap();
    assert_eq!(g.text(GEO), "mine");
    hist::restore_files([g.path(GEO)], "restore").unwrap();
    assert_eq!((g.text(GEO), g.leftovers()), ("disc car".into(), vec![]));
}

// ---- mods of different cars in one file ---------------------------------------------------------------------------------------

/// The skins of the real game with these pictures plain red, green...; what a tool makes that puts one car's skins in.
fn painted(b: &[u8], what: &[(&str, [u8; 4], usize)]) -> Vec<u8> {
    let mut buf = b.to_vec();
    for (name, c, k) in what {
        let all = tex::read_textures(&buf);
        let t = all.iter().find(|t| t.name.eq_ignore_ascii_case(name)).unwrap();
        tex::replace(&mut buf, t, &Pic::plain(t.width * k, t.height * k, *c), None, &all).unwrap();
    }
    buf
}
fn colour(g: &Game, name: &str) -> ([u8; 4], usize) {
    let b = g.read(TEX).unwrap();
    let t = tex::read_textures(&b).into_iter().find(|t| t.name.eq_ignore_ascii_case(name)).unwrap();
    (tex::decode(&t, &b).unwrap().pixels().next().unwrap(), t.width)
}
const RED: [u8; 4] = [200, 0, 0, 255];
const GREEN: [u8; 4] = [0, 200, 0, 255];
const BLUE: [u8; 4] = [0, 0, 200, 255];

/// Two skins of two cars, the second of them larger than the original's.
fn two_skins() -> Option<(Game, Vec<u8>, [PathBuf; 3])> {
    let from = real::data()?;
    let g = Game::new();
    let disc = real::disc(&from, TEX);
    g.put(TEX, &disc);
    let of = |name: &str, what: &[(&str, [u8; 4], usize)]| {
        let other = Game::new();
        other.put(TEX, &disc);
        other.save(TEX, &painted(&disc, what)).unwrap();
        let out = g.root().join(format!("{name}.hp2mod"));
        let about = hist::About { name: name.into(), ..Default::default() };
        hist::make_package(&other.data, &out, &[TEX.into()], &about, &mut |_, _| true).unwrap();
        out
    };
    let mods = [of("M5", &[("BMWM5_SKIN1", RED, 1)]), of("Elise", &[("ELISE_SKIN1", GREEN, 2)]), of("Both", &[("BMWM5_SKIN1", BLUE, 1), ("ELISE_SKIN2", BLUE, 1)])];
    Some((g, disc.to_vec(), mods))
}

#[test]
fn skins_of_two_cars_go_in_together_and_out_in_any_order() {
    let Some((g, disc, mods)) = two_skins() else { return };
    let was = (colour(&g, "BMWM5_SKIN1"), colour(&g, "ELISE_SKIN1"));
    let put = |k: usize| hist::install(&g.data, &mods[k], &mut |_| ()).unwrap().id;
    for order in [[0, 1], [1, 0]] {
        let ids = [put(0), {
            assert_eq!(hist::look_package(&g.data, &mods[1]).unwrap().1, [(TEX.to_string(), State::Beside)]);
            put(1)
        }];
        assert_eq!((colour(&g, "BMWM5_SKIN1"), colour(&g, "ELISE_SKIN1")), ((RED, was.0.1), (GREEN, 2 * was.1.1)));
        assert!(hist::installed(&g.data).iter().all(|m| hist::changed_since(&g.data, m).unwrap().is_empty() || m.id == ids[0]));
        remove(&g, &ids[order[0]]);
        let left = (colour(&g, "BMWM5_SKIN1"), colour(&g, "ELISE_SKIN1"));
        assert_eq!(left, if order[0] == 0 { (was.0, (GREEN, 2 * was.1.1)) } else { ((RED, was.0.1), was.1) }, "{order:?}");
        let rest = &hist::installed(&g.data)[0];
        assert!(hist::changed_since(&g.data, rest).unwrap().is_empty(), "the one that stays is whole");
        remove(&g, &ids[order[1]]);
        assert!(g.read(TEX).unwrap() == disc && changed(&g).is_empty(), "{order:?}");
    }
}

#[test]
fn what_both_mods_change_is_the_later_ones_and_your_own_stays() {
    let Some((g, disc, mods)) = two_skins() else { return };
    // your own change of a third car
    g.save(TEX, &painted(&disc, &[("CORVETTE_SKIN1", GREEN, 1)])).unwrap();
    let mut said = Vec::new();
    let a = hist::install(&g.data, &mods[0], &mut |_| ()).unwrap().id;
    let b = hist::install(&g.data, &mods[2], &mut |l| said.push(l.to_string())).unwrap().id;
    assert!(said.iter().any(|l| l.contains("BMWM5_SKIN1") && l.contains("both")), "{said:?}");
    assert_eq!(["BMWM5_SKIN1", "ELISE_SKIN2", "CORVETTE_SKIN1"].map(|n| colour(&g, n).0), [BLUE, BLUE, GREEN]);
    remove(&g, &a);
    assert_eq!(["BMWM5_SKIN1", "ELISE_SKIN2", "CORVETTE_SKIN1"].map(|n| colour(&g, n).0), [BLUE, BLUE, GREEN]);
    remove(&g, &b);
    assert_eq!(colour(&g, "CORVETTE_SKIN1").0, GREEN);
    let (now, want) = (g.read(TEX).unwrap(), painted(&disc, &[("CORVETTE_SKIN1", GREEN, 1)]));
    assert!(now == want, "only your own is left");
}

/// Numbers of two cars, and texts: the shared GLOBALB.BUN and a language file.
#[test]
fn other_shared_files_are_put_together_too() {
    use hp2::merge::{Wins, merge};
    let Some(from) = real::data() else { return };
    let disc = real::disc(&from, GLB);
    let at: Vec<usize> = hp2::car::records(&disc).unwrap().iter().filter(|r| ["BMWM5", "ELISE"].contains(&&r.name()[..])).map(|r| r.at).collect();
    let with = |k: usize| {
        let mut b = disc.to_vec();
        b[at[k] + 0x100..at[k] + 0x108].copy_from_slice(&[7; 8]);
        b
    };
    let m = merge(&disc, &with(0), &with(1), Wins::Theirs).unwrap();
    let mut want = with(0);
    want[at[1] + 0x100..at[1] + 0x108].copy_from_slice(&[7; 8]);
    assert!(m.bytes == want && m.both.is_empty());
    let Ok(lang) = stage::original(&hp2::text::lang_path(&from, "ENGLISH")) else { panic!("no texts") };
    let file = hp2::text::LangFile::read(&lang).unwrap();
    let ids: Vec<i32> = file.texts.keys().copied().take(2).collect();
    let with = |k: usize| {
        let mut f = file.clone();
        f.texts.insert(ids[k], b"A longer text than there was before".to_vec());
        f.build()
    };
    let m = hp2::text::LangFile::read(&merge(&lang, &with(0), &with(1), Wins::Theirs).unwrap().bytes).unwrap();
    assert!(ids.iter().all(|i| m.texts[i] == b"A longer text than there was before"));
    // what is no such file goes in whole
    assert_eq!(merge(b"one", b"two", b"three", Wins::Theirs), None);
}
