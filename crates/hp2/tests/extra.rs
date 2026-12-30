//! The cars the PC port adds: read from a speed.exe, painted, given a picture, put back. The first ones on a small program made
//! up here, the last on the installed one.

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;

use common::{Game, TEX};
use hp2::assets::{GLOBALB as GLB, Pictures};
use hp2::chunk::bhash;
use hp2::edits::{self, Of, Paint};
use hp2::extra::{self, Extra};
use hp2::pic::Pic;
use hp2::stage::{self, Stage};
use hp2::{history, sharp};
use real::{data, disc};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

/// (the stage is the program's one)
static ONE: Mutex<()> = Mutex::new(());
fn alone() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
fn put(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// A paint, its two pictures of 16 x 8 in one colour.
type One<'a> = (i32, i32, &'a str, &'a str, [u8; 4]);
/// The resource of these.
fn resource(all: &[One]) -> Vec<u8> {
    const PIC: usize = 128;
    let mut b = vec![0; 16 + 64 * all.len() + 328 * all.len()];
    b[..4].copy_from_slice(b"ALPC");
    put(&mut b, 4, all.len() as u32);
    put(&mut b, 8, 2 * all.len() as u32);
    let mut bytes: Vec<u8> = Vec::new();
    for (i, (ctype, number, name, model, colour)) in all.iter().enumerate() {
        let p = 16 + 64 * i;
        put(&mut b, p, *ctype as u32);
        put(&mut b, p + 4, *number as u32);
        b[p + 8..p + 8 + name.len()].copy_from_slice(name.as_bytes());
        put(&mut b, p + 44, 0xAB);
        for (k, end) in ["", "B"].iter().enumerate() {
            let (r, name) = (16 + 64 * all.len() + 164 * (2 * i + k), format!("{model}_SKIN{number}{end}"));
            b[r + 8..r + 8 + name.len()].copy_from_slice(name.as_bytes());
            put(&mut b, r + 0x20, bhash(&name));
            put(&mut b, r + 0x30, bytes.len() as u32);
            put(&mut b, r + 0x34, (bytes.len() + PIC) as u32);
            put(&mut b, r + 0x24, 8 << 16 | 16);
            b[r + 0x28] = 8;
            put(&mut b, r + 0x38, PIC as u32);
            put(&mut b, r + 0x3C, 1024);
            bytes.extend([0; PIC]);
            bytes.extend(colour.repeat(256));
        }
    }
    put(&mut b, 12, bytes.len() as u32);
    b.resize(b.len().next_multiple_of(128), 0);
    b.extend(bytes);
    b
}
/// A program with these resources of RT_RCDATA, in the order of their names.
fn program(all: &[(&str, Vec<u8>)]) -> Vec<u8> {
    const VA: u32 = 0x3000;
    let mut r = vec![0; 24 + 24 + 8 * all.len()];
    let ends = |r: &mut [u8], at: usize, names: u16, ids: u16| {
        r[at + 12..at + 14].copy_from_slice(&names.to_le_bytes());
        r[at + 14..at + 16].copy_from_slice(&ids.to_le_bytes());
    };
    let folder = |at: usize| 1 << 31 | at as u32;
    ends(&mut r, 0, 0, 1);
    put(&mut r, 16, 10);
    put(&mut r, 20, folder(24));
    ends(&mut r, 24, all.len() as u16, 0);
    for (i, (name, b)) in all.iter().enumerate() {
        let (at, text) = (r.len(), name.encode_utf16().collect::<Vec<_>>());
        r.extend((text.len() as u16).to_le_bytes());
        text.iter().for_each(|c| r.extend(c.to_le_bytes()));
        let one = r.len();
        r.resize(one + 24 + 16, 0);
        ends(&mut r, one, 0, 1);
        put(&mut r, one + 16, 1033);
        put(&mut r, one + 20, one as u32 + 24);
        let data = r.len() as u32;
        put(&mut r, one + 24, VA + data);
        put(&mut r, one + 28, b.len() as u32);
        r.extend(b);
        put(&mut r, 24 + 16 + 8 * i, folder(at));
        put(&mut r, 24 + 20 + 8 * i, folder(one));
    }
    let mut e = vec![0; 0x400];
    e[..2].copy_from_slice(b"MZ");
    put(&mut e, 0x3C, 0x80);
    e[0x80..0x84].copy_from_slice(b"PE\0\0");
    put(&mut e, 0x84, 1 << 16 | 0x8664);
    e[0x94] = 240;
    put(&mut e, 0x98, 0x20B);
    put(&mut e, 0x98 + 112 + 16, VA);
    let section = 0x98 + 240;
    put(&mut e, section + 8, r.len() as u32);
    put(&mut e, section + 12, VA);
    put(&mut e, section + 20, 0x400);
    e.extend(r);
    e
}
const RED: [u8; 4] = [200, 0, 0, 128];
const BLUE: [u8; 4] = [0, 0, 200, 128];
fn png(w: usize, h: usize, c: [u8; 4]) -> Vec<u8> {
    Pic::new(w, h, c.repeat(w * h)).png_bytes().unwrap()
}
fn small() -> Vec<u8> {
    let table = resource(&[(4, 60, "Green", "AAA", RED), (64, 61, "Red", "AAA", RED), (65, 60, "Blue", "BBB", BLUE)]);
    program(&[("ALPHA_CARS", table), ("CAR_AAA_SKIN61", png(64, 32, RED)), ("OTHER", vec![1; 9])])
}

#[test]
fn the_ports_cars_are_read_out_of_its_program() {
    let g = Game::new();
    assert!(extra::of(&g.data).colours.is_empty(), "no speed.exe beside data");
    let exe = g.data.parent().unwrap().join(extra::EXE);
    std::fs::write(&exe, small()).unwrap();
    let e = extra::of(&g.data);
    let said: Vec<_> = e.colours.iter().map(|c| (&c.model[..], c.number, &c.name[..], c.light, c.edition)).collect();
    // (the first is one more paint of the disc's own car)
    assert_eq!(said, [("AAA", 60, "Green", 0xAB, false), ("AAA", 61, "Red", 0xAB, true), ("BBB", 60, "Blue", 0xAB, true)]);
    let own = |n: &str| e.own(n).map(|p| (p.w, p.h, p.px[..3].to_vec()));
    assert_eq!(own("AAA_SKIN61"), Some((64, 32, vec![200, 0, 0])), "the sharper one");
    assert_eq!(own("AAA_SKIN61B"), Some((16, 8, vec![200, 0, 0])));
    assert_eq!(own("bbb_skin60"), Some((16, 8, vec![0, 0, 200])));
    assert_eq!(own("AAA_SKIN60"), Some((16, 8, vec![200, 0, 0])));
    assert_eq!(own("AAA_SKIN62"), None);
    // another program in its place
    std::fs::write(&exe, program(&[("OTHER", vec![0; 5])])).unwrap();
    assert!(extra::of(&g.data).colours.is_empty());
}

#[test]
fn a_spoilt_program_has_no_cars() {
    let g = Game::new();
    let (p, whole) = (g.root().join("x.exe"), small());
    let read = |b: &[u8]| {
        std::fs::write(&p, b).unwrap();
        Extra::read(&p)
    };
    assert_eq!(read(&whole).colours.len(), 3);
    assert!(Extra::read(Path::new("no such file")).colours.is_empty());
    for n in [0, 1, 0x40, 0x82, 0x98, 0x190, 0x3FF, 0x410, 0x440, whole.len() / 2] {
        assert!(read(&whole[..n]).colours.is_empty(), "{n} bytes of it");
    }
    // (none of these may break the program)
    for at in (0x3C..0x40).chain(0x80..0x1B0).step_by(3).chain((0x400..0x1000).step_by(5)) {
        let mut b = whole.clone();
        b[at] ^= 0xFF;
        read(&b);
    }
}

#[test]
fn a_picture_goes_into_the_replacements_and_out_again() {
    let _one = alone();
    let g = Game::new();
    std::fs::write(g.data.parent().unwrap().join(extra::EXE), small()).unwrap();
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let e = extra::of(&g.data);
    let rel = sharp::rel_of("AAA_SKIN61");
    let shown = || e.picture(&g.data, "AAA_SKIN61").map(|p| (p.w, p.h, p.px[2])).unwrap();
    let lay = |w: usize, h: usize| {
        let f = g.root().join("mine.png");
        std::fs::write(&f, png(w, h, [0, 0, 90, 255])).unwrap();
        edits::skin(&g.data, "aaa", 61, &f, &Of::default()).unwrap()
    };
    // (31 x 17 is about twice the picture's 16 x 8)
    assert_eq!(lay(31, 17).unwrap().changed, ["AAA_SKIN61", "AAA_SKIN61B"]);
    assert_eq!((shown(), sharp::read(&g.data, "AAA_SKIN61B").map(|p| (p.w, p.h))), ((32, 16, 90), Some((16, 8))));
    assert!(lay(32, 16).is_none(), "the same again");
    assert!(edits::colour_changed(&g.data, "AAA", 61).unwrap() && g.read(&rel).is_none());
    // not saved: nothing is left of it
    assert!(edits::colour_back(&g.data, "AAA", 61, &Of::default()).unwrap() && s.is_empty());
    assert_eq!(shown(), (64, 32, 0));
    // saved: the way back is an edit, and the files go with it
    lay(32, 16).unwrap();
    s.commit().unwrap();
    assert!(g.read(&rel).is_some() && history::added_files(&g.data).contains(&rel));
    assert!(edits::colour_back(&g.data, "AAA", 61, &Of::default()).unwrap());
    assert_eq!((shown(), s.edits().len(), sharp::path_of(&g.data, "AAA_SKIN61")), ((64, 32, 0), 1, None));
    // another picture after it, and that taken away too
    lay(16, 8).unwrap();
    assert_eq!(shown(), (16, 8, 90));
    edits::colour_back(&g.data, "AAA", 61, &Of::default()).unwrap();
    s.commit().unwrap();
    assert_eq!((g.read(&rel), g.text(TEX)), (None, "disc textures".into()));
    assert!(history::changed_files(&g.data).is_empty() && !edits::colour_back(&g.data, "AAA", 61, &Of::default()).unwrap());
    // (a kept version of the file can be put back)
    assert_eq!(history::original_with_versions(&g.data).len(), 2);
    stage::use_stage(None);
}

#[test]
fn a_file_of_the_players_own_is_their_original() {
    let _one = alone();
    let g = Game::new();
    std::fs::write(g.data.parent().unwrap().join(extra::EXE), small()).unwrap();
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let rel = sharp::rel_of("BBB_SKIN60");
    g.put(&rel, &png(16, 8, [9, 9, 9, 255]));
    let f = g.root().join("mine.png");
    std::fs::write(&f, png(16, 8, RED)).unwrap();
    assert!(!edits::colour_changed(&g.data, "BBB", 60).unwrap());
    edits::skin(&g.data, "BBB", 60, &f, &Of::default()).unwrap().unwrap();
    s.commit().unwrap();
    edits::colour_back(&g.data, "BBB", 60, &Of::default()).unwrap();
    s.commit().unwrap();
    assert_eq!(g.read(&rel), Some(png(16, 8, [9, 9, 9, 255])));
    stage::use_stage(None);
}

#[test]
fn the_installed_ports_bmws_are_painted_and_put_back() {
    let Some(from) = data() else { return };
    let e = extra::of(&from);
    if e.colours.is_empty() {
        return eprintln!("the port of this game has no cars of its own: skipped");
    }
    let _one = alone();
    let g = Game::new();
    std::fs::copy(from.parent().unwrap().join(extra::EXE), g.data.parent().unwrap().join(extra::EXE)).unwrap();
    [GLB, TEX, "CARS/BMWM5/GEOMETRY.geo", "CARS/BMWZ8/GEOMETRY.geo"].iter().for_each(|r| g.put(r, &disc(&from, r)));
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let e = extra::of(&g.data);
    let said: Vec<_> = e.colours.iter().filter(|c| c.edition).map(|c| (&c.model[..], c.number, &c.name[..])).collect();
    assert_eq!(said, [("BMWM5", 61, "Alpine White"), ("BMWM5", 62, "Gold"), ("BMWZ8", 60, "Classic Stripe")]);
    let more: Vec<_> = e.colours.iter().filter(|c| !c.edition).map(|c| format!("{} {}", c.model, c.number)).collect();
    assert_eq!(more.join(", "), "VIPERGTS 60, VIPERGTS 61, CORVETTE 60, CORVETTE 61, MCLARENLM 60, 911TURBO 60, 911TURBO 61, BMWM5 60, JAGUAR 60, DIABLO 60, DIABLO 61, MURCIELAGO 60, OPEL 60, VAUXHALL 60");
    let pics = Pictures::of_cars(&g.data).unwrap();
    assert_eq!((pics.skins("BMWM5"), pics.port_skins("BMWM5")), ((1..=9).collect(), vec![60, 61, 62]));
    assert_eq!((pics.skins("BMWZ8"), pics.port_skins("BMWZ8")), ((1..=6).collect(), vec![60]));
    let look = hp2::look::Look::read(&g.data);
    // (a plain white and a metallic; a paint nobody knows gets the table's first, that metallic)
    let shine = |model: &str, k: i32| look.table(&[Some(0xD6D6080A)], Some(&(model.to_string(), k)));
    assert!(shine("BMWM5", 61) != shine("BMWM5", 99) && shine("BMWZ8", 60) == shine("BMWM5", 61) && shine("BMWM5", 62) == shine("BMWM5", 99));
    for (model, n) in [("BMWM5", 60), ("BMWM5", 61), ("BMWM5", 62), ("BMWZ8", 60)] {
        let is = edits::colour(&g.data, model, n).unwrap();
        assert!(is.label.is_none() && !is.mains.is_empty(), "{model} {n}");
        let main = is.mains[0].rgb;
        let paint = Paint { to: vec![(main, [100, 10, 10])], gloss: None };
        edits::set_colour(&g.data, model, n, &paint, &Of::default()).unwrap().unwrap();
        let now = edits::colour(&g.data, model, n).unwrap();
        assert_eq!((now.paint, now.mains[0].rgb), (paint, main));
        let skins = &now.skins;
        let p = e.picture(&g.data, &format!("{model}_SKIN{n}")).unwrap();
        assert!(skins.share(&p, [100, 10, 10]) > 0.5, "{model} {n}");
        // the paint it had
        let same = Paint { to: vec![(main, main)], gloss: None };
        assert!(edits::set_colour(&g.data, model, n, &same, &Of::default()).unwrap().is_none() && s.is_empty());
    }
    // the whole car back takes the skins of the port's with it
    let paint = Paint { to: vec![(edits::colour(&g.data, "BMWM5", 62).unwrap().mains[0].rgb, [100, 10, 10])], gloss: None };
    edits::set_colour(&g.data, "BMWM5", 62, &paint, &Of::default()).unwrap().unwrap();
    s.commit().unwrap();
    let car = |f: &str| {
        let name = hp2::Line::plain(f);
        hp2::names::Car { folder: f.into(), short: name.clone(), name, group: hp2::names::Group::Race, types: vec![f.into()], own: true }
    };
    let changed = || hp2::names::changed(&g.data, &[car("BMWM5"), car("BMWZ8")]).unwrap().into_keys().collect::<Vec<_>>();
    assert_eq!(changed(), ["BMWM5"]);
    assert!(edits::car_back(&g.data, "BMWM5", &["BMWM5".into()], &Of::default(), &mut |_| ()).unwrap());
    assert!(changed().is_empty());
    s.commit().unwrap();
    assert!(history::changed_files(&g.data).is_empty());
    stage::use_stage(None);
}

/// A colour of the port's, and a skin that no car of the game has, copied into the game's own colours of the car.
#[test]
fn a_skin_that_is_not_in_the_game_is_copied_into_it() {
    let Some(from) = data().filter(|d| !extra::of(d).colours.is_empty()) else { return };
    let _one = alone();
    let g = Game::new();
    std::fs::copy(from.parent().unwrap().join(extra::EXE), g.data.parent().unwrap().join(extra::EXE)).unwrap();
    let cars = ["BMWM5", "BMWZ8", "SPIDER", "CHALLENGE", "JAGUAR", "VIPERGTS", "911TURBO", "DIABLO"];
    [GLB, TEX].iter().for_each(|r| g.put(r, &disc(&from, r)));
    cars.iter().map(|c| format!("CARS/{c}/GEOMETRY.geo")).for_each(|r| g.put(&r, &disc(&from, &r)));
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let same = Paint::default();
    let copied = |ctype: &str, model: &str, like: i32| {
        let n = edits::add_colour(&g.data, ctype, like, &same, &Of::default()).unwrap();
        let (is, was) = (edits::colour(&g.data, model, n).unwrap(), edits::skins_with(&g.data, model, Some(like)).unwrap());
        let (a, b) = (is.mains[0].rgb, was.mains(like)[0].rgb);
        assert!((0..3).all(|k| a[k].abs_diff(b[k]) <= 2), "{model} {like}: {a:?}, {b:?}");
        assert_eq!((is.of, &is.paint), (like, &same));
        let l = is.label.clone().unwrap();
        assert!(hp2::colour::square_picture(&stage::read(&g.path(GLB)).unwrap(), l.square).is_some());
        (n, l.name.clone(), is.named(&same), hp2::colour::material(l.light))
    };
    // the game's five: called by the word nearest to them, as the game's own cars are
    let said = [("BMWM5", "BMWM5", 9), ("BMWZ8", "BMWZ8", 6), ("SPIDER", "SPIDER", 6), ("SPIDERHP", "CHALLENGE", 6), ("JAGUARHP", "JAGUAR", 7)].map(|(t, m, k)| copied(t, m, k));
    assert_eq!(said.map(|s| (s.0, s.2.unwrap())), [(10, "Gold"), (7, "Blue"), (7, "Blue"), (7, "Silver"), (8, "Green")]);
    // the port's: with their names, their words and their shine
    let (n, name, word, light) = copied("VIPERGTS", "VIPERGTS", 60);
    assert_eq!((n, &name[..], word, light), (8, "Viper Blue", Some("Blue"), Some("METPAINTBLUE")));
    assert_eq!(copied("911TURBOHP", "911TURBO", 60).2, Some("Silver"));
    assert_eq!((copied("DIABLO", "DIABLO", 61).1, copied("BMWM5", "BMWM5", 62).2), ("Violet".into(), Some("Gold")));
    // a copy is painted as any other colour, made of the port's each time
    let main = edits::colour(&g.data, "VIPERGTS", n).unwrap().mains[0].rgb;
    let teal = Paint { to: vec![(main, [10, 90, 90])], gloss: None };
    edits::set_colour(&g.data, "VIPERGTS", n, &teal, &Of::default()).unwrap().unwrap();
    let is = edits::colour(&g.data, "VIPERGTS", n).unwrap();
    assert_eq!((is.of, is.mains[0].rgb, &is.paint, is.named(&teal)), (60, main, &teal, None));
    s.commit().unwrap();
    assert_eq!(history::changed_files(&g.data), [GLB]);
    stage::use_stage(None);
}

#[test]
fn a_car_put_in_the_place_of_the_m5_is_the_ports_too() {
    let Some(from) = data().filter(|d| !extra::of(d).colours.is_empty()) else { return };
    let _one = alone();
    let g = Game::new();
    std::fs::copy(from.parent().unwrap().join(extra::EXE), g.data.parent().unwrap().join(extra::EXE)).unwrap();
    [GLB, TEX].iter().for_each(|r| g.put(r, &disc(&from, r)));
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    // (the disc's files stand for those of a finished import)
    let made = vec![(g.path(TEX), g.read(TEX).unwrap())];
    edits::converted(&g.data, "BMWZ8", made, &hp2::Line::plain("A donor"), &Of::default()).unwrap();
    let pics = Pictures::of_cars(&g.data).unwrap();
    let of = |n: &str| pics.picture(pics.hashes[n]).unwrap();
    assert!(of("BMWZ8_SKIN60") == of("BMWZ8_SKIN1"));
    assert_eq!((of("BMWZ8_SKIN60B").w, of("BMWZ8_SKIN60B").h), (128, 80));
    stage::use_stage(None);
}
