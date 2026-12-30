//! The menus' screens drawn and changed as the old program draws and changes them (golden/screens.json).

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::collections::BTreeMap;
use std::sync::Arc;

use common::Game;
use hp2::edits::{self, Of};
use hp2::hudmap::{self, Map};
use hp2::mapcolour::{self, Pictures};
use hp2::pic::Pic;
use hp2::screens::{self, Library, Part, Screen, Shown, Val};
use hp2::stage::{self, Stage};
use rayon::prelude::*;
use real::{data, disc, golden, none_differ, sha};

#[derive(serde::Deserialize)]
struct Golden {
    drawn: Vec<Vec<String>>,
    edits: Vec<Vec<String>>,
    /// The port's dump, and the screens in it: the file, the name, what the port did with the objects, the picture.
    port: (String, Vec<Vec<String>>),
}

#[test]
fn every_screen_is_drawn_the_same() {
    let Some(d) = data() else { return };
    let lib = Library::read(&d, "ENGLISH").unwrap();
    let all: Vec<(&str, Screen)> = screens::FILES.iter().flat_map(|r| screens::read_screens(&disc(&d, r)).unwrap().into_iter().map(move |s| (*r, s))).collect();
    let got: Vec<Vec<String>> = all.par_iter().map(|(rel, s)| {
        let boxes: Vec<String> = s.objects.iter().flat_map(|o| screens::object_box(o, &lib)).map(|v| format!("{v:.4}")).collect();
        let texts: Vec<Vec<u8>> = s.objects.iter().filter(|o| matches!(o.shown, Shown::Text { .. })).map(|o| screens::text_of(o, &lib).to_vec()).collect();
        let shots = [(1.0, false), (1.0, true), (0.73, true)].map(|(k, hidden)| sha(&[&screens::render(s, &lib, k, hidden).px]));
        let mut out = vec![format!("{rel} {} {}", s.name(), s.objects.len()), sha(&[boxes.join(" ").as_bytes()]), sha(&[&texts.join(&b'|')])];
        out.extend(shots);
        out
    }).collect();
    let want = golden::<Golden>("screens").drawn;
    assert_eq!(got.len(), want.len());
    let what = ["its name", "the places", "the texts", "the picture", "the hidden ones", "the small picture"];
    let bad = got.iter().zip(&want).filter(|(g, w)| g != w).map(|(g, w)| {
        format!("{}: {}", w[0], what.iter().zip(g.iter().zip(w)).filter(|(_, (a, b))| a != b).map(|(n, _)| *n).collect::<Vec<_>>().join(", "))
    }).collect();
    none_differ("screens", want.len(), bad);
}

#[test]
fn the_ports_menus_are_read_from_its_dump() {
    let Some(d) = data() else { return };
    let lib = Library::read(&d, "ENGLISH").unwrap();
    let file = screens::read_screens(&disc(&d, screens::FILES[0])).unwrap();
    let (text, want) = golden::<Golden>("screens").port;
    let got: Vec<Vec<String>> = screens::read_dump(text.as_bytes()).iter().flat_map(|(name, all)| all.iter().map(|s| {
        let marks = screens::port_marks(s, &file).iter().map(|m| if m.is_empty() { "-" } else { m }).collect::<Vec<_>>().join(" ");
        vec![name.clone(), s.name(), marks, sha(&[&screens::render(s, &lib, 1.0, true).px])]
    }).collect::<Vec<_>>()).collect();
    assert_eq!(got, want);
}

/// The game's place in the next test: it writes its menus and goes on until it is closed.
#[test]
fn stand_in_for_the_game() {
    let Ok(to) = std::env::var("HP2_FLDUMP") else { return };
    std::fs::write(to, "project 255842fd\n screen ae0f8aa1 objects 0 at 0\n").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(40));
}
#[test]
fn the_game_is_closed_once_its_menus_are_there() {
    let (d, since) = (tempfile::tempdir().unwrap(), std::time::Instant::now());
    let game = |test: &str| {
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", test]).stdout(std::process::Stdio::null());
        c
    };
    let got = screens::dump_of(game("stand_in_for_the_game"), &d.path().join("a.txt")).unwrap();
    assert_eq!((got.len(), &got[0].0[..], got[0].1[0].name()), (1, screens::FILES[0], "NEW_MAIN_MENU".into()));
    assert!(since.elapsed().as_secs() < 20);
    assert!(screens::dump_of(game("no such test"), &d.path().join("b.txt")).is_err(), "one that writes nothing");
}

/// The map the game's code draws: at its place on the HUD of a race, under what lies over it, and on no other screen.
#[test]
fn the_hud_has_its_map() {
    let Some(d) = data() else { return };
    let lib = Library::read(&d, "ENGLISH").unwrap();
    let all: Vec<Screen> = screens::FILES.iter().flat_map(|r| screens::read_screens(&disc(&d, r)).unwrap()).collect();
    let have = |n: usize| all.iter().filter(|s| hudmap::kinds(s.hash).len() == n).map(|s| s.name()).collect::<Vec<_>>();
    assert_eq!((have(3), have(1)), (vec!["HUD".to_string()], vec!["HUD_PLAYER_1".to_string(), "HUD_PLAYER_2".to_string()]));
    let hud = all.iter().find(|s| s.name() == "HUD").unwrap();
    let pictures = Pictures::read(&d).unwrap();
    let marks = mapcolour::read_marks(&d);
    assert_eq!((pictures.track.w, pictures.track.h), (256, 256));
    let bare = screens::render(hud, &lib, 1.0, false);
    let changed = |p: &Pic| {
        let at: Vec<(usize, usize)> = (0..480).flat_map(|y| (0..640).map(move |x| (x, y))).filter(|(x, y)| p.at(*x, *y) != bare.at(*x, *y)).collect();
        let (x, y) = (at.iter().map(|a| a.0), at.iter().map(|a| a.1));
        ([x.clone().min().unwrap(), y.clone().min().unwrap(), x.max().unwrap() + 1, y.max().unwrap() + 1], at.len())
    };
    let white = |p: &Pic, b: [usize; 4]| (b[1]..b[3]).flat_map(|y| (b[0]..b[2]).map(move |x| (x, y))).filter(|(x, y)| p.at(*x, *y)[..3].iter().all(|c| *c > 180)).count();
    for (k, kind) in hudmap::kinds(hud.hash).iter().enumerate() {
        for low in [false, true] {
            let map = Map { kind, pictures: pictures.clone(), marks, cop: false, low };
            let p = screens::render_with(hud, &lib, 1.0, false, Some(&map));
            let ((is, n), place) = (changed(&p), map.place());
            assert!(is.iter().zip(place).enumerate().all(|(i, (a, b))| if i < 2 { *a as f64 >= b - 1.0 } else { *a as f64 <= b + 1.0 }), "{k} {low}: {is:?} {place:?}");
            // (a map with a ground is seen whole; the whole track is lines only)
            assert!(if k < 2 { n > 7000 } else { (1000..9000).contains(&n) }, "{k}: {n}");
            assert!(white(&p, is) > white(&bare, is) + 100, "{k}: the road");
            let red = (is[1]..is[3]).flat_map(|y| (is[0]..is[2]).map(move |x| (x, y))).filter(|(x, y)| { let c = p.at(*x, *y); c[0] > 180 && c[1] < 130 && c[2] < 40 });
            assert!(red.count() > 15, "{k}: the player");
        }
    }
    // the ground of the 2D map dims what lies under it, and an object of the layers over it is drawn on it
    let over = |layer: i8| {
        let mut s = hud.clone();
        s.objects.retain(|o| o.name == "P1_POSITION");
        s.objects[0].layer = layer;
        let pictures = Pictures { track: Arc::new(Pic::plain(8, 8, [0; 4])), ..pictures.clone() };
        let map = Map { kind: &hudmap::kinds(s.hash)[1], pictures, marks, cop: false, low: false };
        let p = screens::render_with(&s, &lib, 1.0, false, Some(&map));
        white(&p, [22, 262, 122, 290])
    };
    assert!(over(0) > 50 && over(15) == 0, "{} {}", over(0), over(15));
}

#[test]
fn an_object_is_found_where_it_is_drawn() {
    let Some(d) = data() else { return };
    let lib = Library::read(&d, "ENGLISH").unwrap();
    let s = screens::read_screens(&disc(&d, screens::FILES[0])).unwrap().remove(0);
    let k = s.objects.iter().position(|o| o.name == "MENUITEM_2").unwrap();
    let b = screens::object_box(&s.objects[k], &lib);
    let hit = screens::object_at(&s, &lib, (b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0, false).unwrap();
    assert_eq!(s.objects[hit].name, "MENUITEM_2");
    assert_eq!(screens::object_at(&s, &lib, 5000.0, 5.0, true), None);
}

#[test]
fn what_is_typed_changes_the_same_bytes() {
    let Some(from) = data() else { return };
    let rel = screens::FILES[0];
    let g = Game::new();
    g.put(rel, &disc(&from, rel));
    // (the test game's own GLOBALB is a stand-in: the old program's game has none)
    screens::PICTURE_FILES[1..].iter().for_each(|r| _ = std::fs::remove_file(g.path(r)));
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let (d, p) = (&g.data, g.path(rel));
    let lib = Library::read(d, "ENGLISH").unwrap();
    let objs = screens::read_screens(&disc(&from, rel)).unwrap().remove(0).objects;
    let text = objs.iter().position(|o| matches!(o.shown, Shown::Text { max_chars, .. } if max_chars > 4)).unwrap();
    let pic = objs.iter().position(|o| o.texture().is_some()).unwrap();
    let first = hp2::tex::read_textures(&disc(&from, rel))[0].name.to_lowercase();
    let (long, x) = ("long ".repeat(60), hp2::line::general(objs[pic].x as f64, 6));
    let typed = [
        (pic, Part::X, "x", "12,5"), (pic, Part::Y, "y", "-40"), (text, Part::X, "x", "100.25"), (pic, Part::ScaleX, "scale_x", "1.5"),
        (text, Part::ScaleY, "scale_y", "0.3"), (pic, Part::Layer, "layer", "28"), (pic, Part::Layer, "layer", "29"), (pic, Part::Layer, "layer", "2.5"),
        (pic, Part::X, "x", "left"), (pic, Part::Colour, "colour", "FF000080"), (text, Part::Colour, "colour", "00ff0040"), (text, Part::Colour, "colour", "red"),
        (text, Part::Own, "text", "Hi"), (text, Part::Own, "text", "\u{416}"), (text, Part::Own, "text", &long), (text, Part::TextId, "text_id", "10002"),
        (pic, Part::Texture, "texture", "cursor"), (pic, Part::Texture, "texture", "nothing"), (pic, Part::Texture, "texture", &first), (pic, Part::X, "x", &x),
    ];
    let mut got = Vec::new();
    let labels = || s.edits().iter().map(|e| e.label.to_string()).collect::<Vec<_>>().join("; ");
    for (obj, part, key, text) in typed {
        let r = screens::typed(&objs[obj], &lib, part, text).and_then(|v| edits::set_screen(d, rel, 0, obj, &[(part, v)].into(), &Of::page("Menu screens")));
        let said = r.as_ref().err().map_or(String::new(), |e| e.to_string());
        got.push(vec![format!("{key} = {text}: {} {said}", if r.is_ok() { "taken" } else { "refused" }), sha(&[&stage::read(&p).unwrap()]), labels()]);
    }
    s.commit().unwrap();
    got.push(vec!["saved".into(), sha(&[&g.read(rel).unwrap()]), String::new()]);
    // shown or hidden again: nothing is left to change
    let hide = |v: f64| edits::set_screen(d, rel, 0, pic, &BTreeMap::from([(Part::Visible, Val::Number(v))]), &Of::page("Menu screens")).unwrap();
    let was = objs[pic].visible as f64;
    assert!(hide(1.0 - was).is_some());
    assert!(hide(was).is_none() && s.is_empty());
    stage::use_stage(None);
    let want = golden::<Golden>("screens").edits;
    let bad = got.iter().zip(&want).filter(|(g, w)| g != w).map(|(g, w)| format!("\n   made  {g:?}\n   wants {w:?}")).collect();
    none_differ("screen edits", want.len(), bad);
}

/// Each kind of mark is on the map, in the colour it is given.
#[test]
fn the_marks_on_the_map() {
    let Some(d) = data() else { return };
    let lib = Library::read(&d, "ENGLISH").unwrap();
    let all: Vec<Screen> = screens::FILES.iter().flat_map(|r| screens::read_screens(&disc(&d, r)).unwrap()).collect();
    let pictures = Pictures::read(&d).unwrap();
    // of colours of which no two are alike, and none is the road's or the ground's
    let marks: mapcolour::Marks = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0], [255, 0, 255], [0, 255, 255], [255, 128, 0], [128, 0, 255], [0, 255, 128]];
    let seen = |name: &str, k: usize, cop: bool, marks: mapcolour::Marks| {
        let s = all.iter().find(|s| s.name() == name).unwrap();
        let map = Map { kind: &hudmap::kinds(s.hash)[k], pictures: pictures.clone(), marks, cop, low: false };
        let mut s = s.clone();
        s.objects.clear();
        let p = screens::render_with(&s, &lib, 2.0, false, Some(&map));
        if let Ok(to) = std::env::var("HP2_SHOTS") {
            p.write_png(&std::path::Path::new(&to).join(format!("map_{name}_{k}_{cop}_{}.png", marks[0][1]))).unwrap();
        }
        let near = |a: [u8; 4], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 40);
        // (one half sees through a roadblock)
        let block = |c: [u8; 4]| c[0] < 40 && (60..160).contains(&c[1]) && c[1].abs_diff(c[2].saturating_mul(2)) < 40;
        (0..9).filter(|i| p.pixels().filter(|c| if *i == 8 { block(*c) } else { near(*c, marks[*i]) }).count() > 12).collect::<Vec<_>>()
    };
    (0..3).for_each(|k| _ = seen("HUD", k, false, mapcolour::read_marks(&d)));
    let got: Vec<Vec<usize>> = (0..6).map(|k| seen("HUD", k / 2, k % 2 == 1, marks)).chain([seen("HUD_PLAYER_1", 0, false, marks)]).collect();
    let (race, police) = (vec![0, 3, 4, 5, 6, 8], vec![2, 4, 6, 7, 8]);
    assert_eq!(got, [race.clone(), police.clone(), race.clone(), police.clone(), race, police, vec![0, 1, 3, 4, 6, 8]]);
}
