//! The colours of the race's minimap: the road and the ground in the game's pictures, the marks in the PC port's file.

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::sync::{Arc, Mutex, MutexGuard};

use common::Game;
use hp2::edits::{self, Of};
use hp2::mapcolour::{self, Colours, MARKS, MARKS_FILE, Part};
use hp2::pic::Pic;
use hp2::stage::{self, Stage};
use hp2::{sharp, tex};
use real::{data, disc};

const HUD: &str = "GLOBAL/INGAMEB.BUN";
const TRACKS: [&str; 3] = ["TRACKS/TEX11TRACK.tex", "TRACKS/TEX14TRACK.tex", "TRACKS/TEX63TRACK.tex"];
const ORANGE: [u8; 3] = [255, 106, 0];

/// One stage at a time: the program has one.
static ONE: Mutex<()> = Mutex::new(());

struct Case {
    g: Game,
    s: Arc<Stage>,
    _one: MutexGuard<'static, ()>,
}
impl Drop for Case {
    fn drop(&mut self) {
        stage::use_stage(None);
    }
}
impl Case {
    fn new() -> Case {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let s = Arc::new(Stage::default());
        stage::use_stage(Some(s.clone()));
        Case { g: Game::new(), s, _one: one }
    }
    /// With the pictures of the map from the disc.
    fn real() -> Option<Case> {
        let (from, c) = (data()?, Case::new());
        TRACKS.iter().chain([&HUD]).for_each(|r| c.g.put(r, &disc(&from, r)));
        Some(c)
    }
    fn set(&self, part: Part) -> bool {
        edits::set_map_colour(&self.g.data, part, &Of::default()).unwrap().is_some()
    }
    fn now(&self) -> Colours {
        mapcolour::read(&self.g.data).unwrap()
    }
    fn b(&self, rel: &str) -> Vec<u8> {
        stage::read(&self.g.path(rel)).unwrap().to_vec()
    }
    /// The track's picture as it will be.
    fn map(&self, rel: &str) -> Pic {
        let b = self.b(rel);
        tex::shown(&map_of(&b), &b, 0).unwrap()
    }
}
fn map_of(b: &[u8]) -> tex::Texture {
    tex::read_textures(b).into_iter().find(|t| t.name.ends_with("_MAP")).unwrap()
}

#[test]
fn the_games_own_colours() {
    let Some(c) = Case::real() else { return };
    let is = c.now();
    assert_eq!((is.road, is.ground), ([255; 3], [49, 49, 49, 88]));
    let seen: Vec<(&str, [u8; 3])> = MARKS.iter().zip(is.marks).map(|(m, c)| (m.key, c)).collect();
    assert_eq!(seen, [("player1", [255, 106, 0]), ("player2", [149, 169, 255]), ("cop_player", [0, 0, 255]), ("rival", [0, 199, 0]), ("cop", [0, 0, 255]),
                      ("ghost", [255, 255, 0]), ("start", [176, 54, 0]), ("pursued", [0, 128, 243]), ("roadblock", [0, 0, 197])]);
    assert_eq!(mapcolour::original(&c.g.data), Some(is));
}

#[test]
fn every_tracks_road_is_painted_by_its_palette_alone() {
    let Some(c) = Case::real() else { return };
    let was = TRACKS.map(|r| (r, c.b(r), c.map(r)));
    assert!(c.set(Part::Road(ORANGE)));
    assert_eq!((c.now().road, c.s.edits().len()), (ORANGE, 1));
    for (r, b, p) in &was {
        let (new, t) = (c.b(r), map_of(b));
        let place = t.palette_place();
        assert!(new.len() == b.len() && new[..place.start] == b[..place.start] && new[place.end..] == b[place.end..], "{r}: more than the palette");
        for (a, b) in p.pixels().zip(c.map(r).pixels()) {
            let want: [u8; 4] = std::array::from_fn(|i| if i < 3 { (a[i] as f64 * ORANGE[i] as f64 / 255.0).round() as u8 } else { a[3] });
            assert_eq!(b, want, "{r}: {a:?}");
        }
    }
    c.s.commit().unwrap();
    // again, from the saved one: made of the disc's palette, not of the painted one. Black takes nothing away for good
    assert!(c.set(Part::Road([0; 3])));
    assert_eq!(c.now().road, [0; 3]);
    c.s.commit().unwrap();
    assert!(c.set(Part::Road([255; 3])));
    assert!(was.iter().all(|(r, b, _)| c.b(r) == *b), "white is the disc's again");
    c.s.commit().unwrap();
    assert!(TRACKS.iter().all(|r| !stage::changed(&c.g.path(r))));
    // the colour it has is no edit; one laid is dropped by it
    assert!(!c.set(Part::Road([255; 3])) && c.s.is_empty());
    assert!(c.set(Part::Road(ORANGE)) && !c.set(Part::Road([255; 3])) && c.s.is_empty());
}

#[test]
fn a_players_own_map_keeps_its_lines() {
    let Some(c) = Case::real() else { return };
    let mut b = c.b(TRACKS[0]);
    let t = map_of(&b);
    // a green road with a grey edge on nothing
    let mut own = Pic::plain(t.width, t.height, [0; 4]);
    for y in 20..200 {
        for x in 60..72 {
            let i = (y * own.w + x) * 4;
            own.px[i..i + 4].copy_from_slice(&if (62..70).contains(&x) { [0, 200, 0, 254] } else { [40, 40, 40, 254] });
        }
    }
    tex::encode_into(&mut b, &t, &own, false).unwrap();
    c.g.save(TRACKS[0], &b).unwrap();
    assert_eq!(c.now().road, [0, 200, 0]);
    let at = |x: usize| c.map(TRACKS[0]).at(x, 100);
    assert!(c.set(Part::Road([100, 100, 255])));
    assert_eq!((at(65), at(0)[3]), ([100, 100, 255, 254], 0));
    assert!(at(60)[..3].iter().all(|v| *v < 80) && at(60)[3] == 254, "{:?}", at(60));
    c.s.commit().unwrap();
    // painted black it can still be told from its edge
    assert!(c.set(Part::Road([0; 3])));
    c.s.commit().unwrap();
    assert!(c.set(Part::Road([255; 3])));
    assert!(at(65) == [255, 255, 255, 254] && at(60)[0] < 90, "{:?} {:?}", at(65), at(60));
}

#[test]
fn the_ground_and_how_much_it_hides() {
    let Some(c) = Case::real() else { return };
    let was = c.b(HUD);
    assert!(c.set(Part::Ground([0, 20, 90, 200])));
    assert_eq!(c.now().ground, [0, 20, 90, 200]);
    let (now, mut n) = (c.b(HUD), 0);
    for (a, b) in tex::read_textures(&was).iter().zip(tex::read_textures(&now)) {
        n += (a.raw(&was) != b.raw(&now)) as usize;
    }
    assert_eq!((n, now.len()), (1, was.len()), "that picture alone");
    c.s.commit().unwrap();
    assert!(c.set(Part::Ground([0, 0, 0, 0])));
    assert_eq!(c.now().ground[3], 0);
    c.s.commit().unwrap();
    assert!(c.set(Part::Ground([49, 49, 49, 88])));
    assert_eq!(c.b(HUD), was);
}

#[test]
fn a_sharper_map_of_the_port_is_painted_too() {
    let Some(c) = Case::real() else { return };
    let mut sharp = c.map(TRACKS[0]).resized(512, 512, hp2::pic::Filter::Box);
    let rel = sharp::rel_of("TRACK11_MAP");
    c.g.save(&rel, &sharp.png_bytes().unwrap()).unwrap();
    assert!(c.set(Part::Road(ORANGE)));
    let p = sharp::read(&c.g.data, "TRACK11_MAP").unwrap();
    assert_eq!((p.w, p.h), (512, 512));
    sharp.px.chunks_exact_mut(4).for_each(|q| (0..3).for_each(|i| q[i] = (q[i] as f64 * ORANGE[i] as f64 / 255.0).round() as u8));
    assert!(p == sharp);
}

#[test]
fn the_marks_are_in_the_ports_file() {
    let c = Case::new();
    let text = || c.g.text(MARKS_FILE);
    let was = mapcolour::read_marks(&c.g.data);
    assert!(!c.set(Part::Marks(was)) && c.s.is_empty());
    let mut m = was;
    (m[3], m[6]) = ([255, 0, 128], [255; 3]);
    assert!(c.set(Part::Marks(m)));
    assert_eq!(mapcolour::read_marks(&c.g.data), m);
    c.s.commit().unwrap();
    let lines: Vec<String> = text().lines().filter(|l| !l.starts_with(';')).map(String::from).collect();
    assert_eq!(lines, ["rival = #FF0080", "start = #FFFFFF"]);
    // the file goes with the last of them
    assert!(c.set(Part::Marks(was)));
    c.s.commit().unwrap();
    assert_eq!((text(), mapcolour::read_marks(&c.g.data)), ("-".into(), was));

    // as a person writes it
    c.g.put(MARKS_FILE, b"\xef\xbb\xbfPLAYER1=#0a0B0c\r\n # no\r\ncop = blue\r\n ghost\t= #010203 \r\nthing = #FFFFFF");
    let m = mapcolour::read_marks(&c.g.data);
    assert_eq!((m[0], m[4], m[5]), ([10, 11, 12], was[4], [1, 2, 3]));
}

#[test]
fn all_of_them_back_at_once() {
    let Some(c) = Case::real() else { return };
    let (first, mut m) = (c.now(), mapcolour::read_marks(&c.g.data));
    m[0] = [1, 2, 3];
    assert!(c.set(Part::Road(ORANGE)) && c.set(Part::Ground([1, 2, 3, 4])));
    c.s.commit().unwrap();
    assert!(c.set(Part::Marks(m)));
    assert_ne!(c.now(), first);
    edits::map_colours_back(&c.g.data, &Of::default()).unwrap();
    assert_eq!(c.now(), first);
    c.s.commit().unwrap();
    assert!(TRACKS.iter().chain([&HUD]).all(|r| !stage::changed(&c.g.path(r))) && c.g.text(MARKS_FILE) == "-");
}
