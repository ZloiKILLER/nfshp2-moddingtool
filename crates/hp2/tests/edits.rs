//! The edits the pages make: laid over the game's files, read back by every page, saved together; and a car put back.

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use common::Game;
use hp2::assets::{self, CAR_TEXTURES as TEX, CarExport, GLOBALB as GLB};
use hp2::edits::{self, Numbers, Of, Scaled};
use hp2::history::{changed_files, under};
use hp2::line::Kind;
use hp2::names::{self, What};
use hp2::geometry::Geometry;
use hp2::pic::Pic;
use hp2::stage::{self, Edit, Stage};
use hp2::audio::Pcm;
use hp2::sound::{self, Key, Source};
use hp2::stats::{Spec, Stats};
use hp2::text::{LANGUAGES, TABLES};
use hp2::{car, line, restore, tex};
use real::{data, disc, golden, noise, none_differ, sha};

const FRONT: &str = "FRONTEND/FRONTB.BUN";
/// One stage at a time: the program has one.
static ONE: Mutex<()> = Mutex::new(());

struct Case {
    g: Game,
    s: Arc<Stage>,
    pngs: tempfile::TempDir,
    _one: MutexGuard<'static, ()>,
}
impl Drop for Case {
    fn drop(&mut self) {
        stage::use_stage(None);
    }
}
fn case(cars: &[&str]) -> Option<Case> {
    let from = data()?;
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let g = Game::new();
    let mut rels: Vec<String> = [GLB, TEX, FRONT, "GLOBAL/INGAMEB.BUN", "SLUS_203.62", "index.txt"].map(String::from).into();
    rels.extend(TABLES.iter().map(|l| format!("LANGUAGES/FE_{l}.lang")));
    rels.extend(cars.iter().map(|c| format!("CARS/{c}/GEOMETRY.geo")));
    rels.iter().for_each(|r| g.put(r, &disc(&from, r)));
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    Some(Case { g, s, pngs: tempfile::tempdir().unwrap(), _one: one })
}
impl Case {
    fn keys(&self) -> Vec<String> {
        self.s.edits().iter().map(|e| e.key.clone()).collect()
    }
    fn mass(&self, t: &str) -> f64 {
        edits::physics(&self.g.data, t).unwrap().get("Mass")
    }
    fn set(&self, t: &str, name: &str, v: &[(&str, f64)]) -> hp2::Res<()> {
        let v: Numbers = v.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        edits::set_physics(&self.g.data, t, &v, &Of::named(hp2::Line::plain(name), "Cars")).map(|_| ())
    }
    fn menu(&self, t: &str, v: &[(Spec, &str)]) -> Vec<hp2::Line> {
        edits::set_menu(&self.g.data, t, &v.iter().map(|(k, v)| (*k, v.to_string())).collect(), &Of::default()).unwrap()
    }
    fn png(&self, name: &str, rgba: [u8; 4], w: usize, h: usize) -> PathBuf {
        let p = self.pngs.path().join(format!("{name}.png"));
        Pic::plain(w, h, rgba).write_png(&p).unwrap();
        p
    }
    fn put_pictures(&self, files: &[PathBuf]) -> hp2::Res<Option<edits::Done>> {
        edits::pictures(&self.g.data, TEX, files, false, &|c| (c == "BMWM5").then(|| line!("BMW M5")), &Of::default())
    }
    /// (its size, how red it is) of a skin as it will be.
    fn red(&self, name: &str) -> ((usize, usize), f64) {
        let b = stage::read(&self.g.path(TEX)).unwrap();
        let t = tex::read_textures(&b).into_iter().find(|t| t.name == name).unwrap();
        let p = tex::decode(&t, &b).unwrap();
        ((p.w, p.h), p.pixels().map(|c| c[0] as f64).sum::<f64>() / (p.w * p.h) as f64)
    }
    fn back(&self, car: &str, types: &[&str]) -> bool {
        let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
        edits::car_back(&self.g.data, car, &types, &Of::named(line!("BMW M5"), "Cars"), &mut |_| ()).unwrap()
    }
}
const RED: [u8; 4] = [200, 10, 10, 255];

// ---- physics ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_field_changes_and_goes_back() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let was = c.mass("BMWM5");
    c.set("BMWM5", "BMW M5", &[("Mass", 1.9)]).unwrap();
    assert!((c.mass("BMWM5") - 1.9).abs() < 1e-5);
    assert_eq!(c.s.edits()[0].label.to_string(), "physics of BMW M5");
    c.set("BMWM5", "BMW M5", &[("Mass", was)]).unwrap();
    assert!(c.keys().is_empty());
}

#[test]
fn two_cars_are_two_edits() {
    let Some(c) = case(&["BMWM5", "ELISE"]) else { return };
    let was = c.mass("BMWM5");
    c.set("BMWM5", "BMW M5", &[("Mass", 1.9)]).unwrap();
    c.set("ELISE", "Lotus Elise", &[("Mass", 0.9)]).unwrap();
    c.s.drop_keys(&["physics|BMWM5"]);
    assert!((c.mass("ELISE") - 0.9).abs() < 1e-5);
    assert_eq!(c.mass("BMWM5"), was);
}

#[test]
fn a_number_the_game_cannot_use_changes_nothing() {
    let Some(c) = case(&["BMWM5"]) else { return };
    assert!(c.set("BMWM5", "BMW M5", &[("Mass", -3.0)]).is_err());
    assert!(c.keys().is_empty());
}

#[test]
fn power_and_grip_are_counted_from_the_original() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let d = &c.g.data;
    let was = edits::physics(d, "BMWM5").unwrap().get("Torque3");
    let put = |k: f64| edits::set_physics(d, "BMWM5", &edits::times(d, "BMWM5", Scaled::Power, k).unwrap(), &Of::default()).unwrap();
    put(1.5);
    assert!((edits::physics(d, "BMWM5").unwrap().get("Torque3") - was * 1.5).abs() < 1e-4);
    assert!((edits::ratio(d, "BMWM5", Scaled::Power).unwrap() - 1.5).abs() < 1e-4);
    assert_eq!(edits::ratio(d, "BMWM5", Scaled::Grip).unwrap(), 1.0);
    c.s.commit().unwrap();
    put(1.0);
    assert!((edits::physics(d, "BMWM5").unwrap().get("Torque3") - was).abs() < 1e-4);
}

// ---- texts -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_cars_names_go_into_every_language() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let said = |l: &str| {
        let s = Stats::load(&c.g.data, stage::read).unwrap();
        s.said(s.record("BMWM5").unwrap(), l).0[Spec::Bhp as usize].clone()
    };
    assert!(c.menu("BMWM5", &[(Spec::FullName, "My M5"), (Spec::Bhp, "500")]).is_empty());
    LANGUAGES.iter().for_each(|l| assert_eq!(said(l), "500", "{l}"));
    c.menu("BMWM5", &[(Spec::FullName, "BMW M5")]);
    let v = c.s.value_of::<BTreeMap<Spec, String>>("menu|BMWM5").unwrap();
    assert_eq!(v.keys().collect::<Vec<_>>(), [&Spec::Bhp]);
}

#[test]
fn letters_the_game_has_not_are_said_and_left() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let said = c.menu("BMWM5", &[(Spec::FullName, "汽車")]);
    assert!(said[0].bad && c.keys().is_empty());
}

#[test]
fn a_text_changes_and_a_later_edit_of_it_elsewhere_wins() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let d = &c.g.data;
    let put = |id: i32, t: &str| edits::set_texts(d, &BTreeMap::from([(("ENGLISH".to_string(), id), t.to_string())]), &Of::default()).unwrap();
    let s = Stats::load(d, stage::read).unwrap();
    let name = s.row_of(s.record("BMWM5").unwrap()).unwrap().0[Spec::FullName as usize];
    put(name, "First");
    assert_eq!((edits::text_of(d, "ENGLISH", name).unwrap().as_str(), c.s.edits()[0].label.to_string().as_str()), ("First", "1 text"));
    c.menu("BMWM5", &[(Spec::FullName, "Second")]);
    put(50009, "My Park");
    assert_eq!(edits::text_of(d, "ENGLISH", name).unwrap(), "Second");
    put(50010, "My Forest");
    assert_eq!(c.s.find("texts").unwrap().label.to_string(), "2 texts");
}

#[test]
fn a_refused_text_leaves_the_others() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let two = BTreeMap::from([(("ENGLISH".to_string(), 50009), "x".repeat(300)), (("ENGLISH".to_string(), 50010), "Fine".to_string())]);
    assert_eq!(edits::set_texts(&c.g.data, &two, &Of::default()).unwrap().len(), 1);
    let v = c.s.value_of::<BTreeMap<edits::TextId, String>>("texts").unwrap();
    assert_eq!(*v, BTreeMap::from([(("ENGLISH".to_string(), 50010), "Fine".to_string())]));
}

// ---- pictures --------------------------------------------------------------------------------------------------------------

#[test]
fn a_skin_from_its_own_file() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let p = c.png("BMWM5_SKIN3", RED, 256, 256);
    let done = c.put_pictures(&[p.clone()]).unwrap().unwrap();
    assert_eq!(done.edit.label.to_string(), "skin 3 of BMW M5");
    std::fs::remove_file(p).unwrap(); // the edit has its own copy
    c.set("ELISE", "Lotus Elise", &[("Mass", 0.9)]).unwrap();
    c.s.drop_keys(&["physics|ELISE"]);
    assert!(c.red("BMWM5_SKIN3").1 > 150.0);
    assert_eq!(c.g.read(TEX).unwrap(), *disc(&data().unwrap(), TEX));
}

#[test]
fn a_picture_of_no_texture_is_refused_and_the_same_ones_again_are_the_same_edit() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let e = c.put_pictures(&[c.png("NOSUCH", [1, 2, 3, 255], 16, 16)]).err().unwrap();
    assert_eq!((e.kind, c.keys().len()), (Kind::CantApply, 0));
    for rgba in [RED, [10, 200, 10, 255]] {
        c.put_pictures(&[c.png("BMWM5_SKIN3", rgba, 64, 64)]).unwrap();
    }
    assert_eq!(c.keys().len(), 1);
}

#[test]
fn a_skin_from_a_photo_keeps_its_size_and_is_painted_on_the_far_picture_too() {
    let Some(c) = case(&["BMWM5"]) else { return };
    edits::skin(&c.g.data, "BMWM5", 3, &c.png("photo", RED, 900, 700), &Of::named(line!("BMW M5"), "Cars")).unwrap();
    assert_eq!(c.s.edits()[0].label.to_string(), "skin 3 of BMW M5");
    let (near, far) = (c.red("BMWM5_SKIN3"), c.red("BMWM5_SKIN3B"));
    assert_eq!((near.0, far.0), ((512, 320), (120, 80)));
    assert!(near.1 > 150.0 && far.1 > 150.0);
}

// ---- models ----------------------------------------------------------------------------------------------------------------

#[test]
fn a_model_and_its_report() {
    let Some(c) = case(&["ELISE"]) else { return };
    let how = CarExport { bare: true, ..Default::default() };
    assets::export_car(&c.g.data, "ELISE", c.pngs.path(), &how, &mut |_| ()).unwrap();
    let p = c.pngs.path().join("ELISE/ELISE.obj");
    let (e, r) = edits::car_model(&c.g.data, "ELISE", &p, &[], &Of::named(line!("Lotus Elise"), "Cars")).unwrap();
    let e = e.unwrap();
    assert_eq!((e.label.to_string().as_str(), r.lines.iter().any(|l| l.bad)), ("model of Lotus Elise", false));
    assert_eq!(*stage::read(&c.g.path("CARS/ELISE/GEOMETRY.geo")).unwrap(), r.new);
}

/// A body moved by hand: the far ones are said to be old, and are made of it when they are wanted so.
#[test]
fn far_bodies_are_made_of_the_near_one() {
    let Some(c) = case(&["ELISE"]) else { return };
    let how = CarExport { bare: true, ..Default::default() };
    assets::export_car(&c.g.data, "ELISE", c.pngs.path(), &how, &mut |_| ()).unwrap();
    let p = c.pngs.path().join("ELISE/ELISE.obj");
    // the near body 20 % longer, the others as they are
    let (mut near, mut out) = (false, String::new());
    let text = std::fs::read_to_string(&p).unwrap();
    for l in text.lines() {
        near = l.strip_prefix("o ").map_or(near, |o| o == "ELISE_A");
        match l.strip_prefix("v ").filter(|_| near) {
            Some(v) => {
                let mut x: Vec<f64> = v.split(' ').map(|x| x.parse().unwrap()).collect();
                x[0] *= 1.2;
                out += &format!("v {}\n", x.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" "));
            }
            None => out += &format!("{l}\n"),
        }
    }
    std::fs::write(&p, out).unwrap();
    let long = |b: &[u8], l: &str| {
        let g = Geometry::read(b).unwrap();
        let s = g.solid(&format!("ELISE_{l}")).unwrap();
        let b = hp2::vec3::bounds(hp2::obj::solid_points(s)).unwrap();
        (b.1[0] - b.0[0], s.counts()[3])
    };
    let of = Of::named(line!("Lotus Elise"), "Cars");
    let (_, r) = edits::car_model(&c.g.data, "ELISE", &p, &[], &of).unwrap();
    let far = assets::still_old(&r, "ELISE");
    assert_eq!(far, ["ELISE_B", "ELISE_C", "ELISE_D"]);
    let was = r.old.clone();
    // (over the first edit, as the window does it)
    let (e, r) = edits::car_model(&c.g.data, "ELISE", &p, &far, &of).unwrap();
    assert!(e.is_some() && assets::still_old(&r, "ELISE").is_empty() && !r.lines.iter().any(|l| l.bad), "{:?}", r.lines);
    let near = long(&r.new, "A").0;
    for l in ["B", "C", "D"] {
        let ((_, old), (new, n)) = (long(&was, l), long(&r.new, l));
        assert!((new - near).abs() < 0.06 * near, "{l}: {new:.2} m long, the near one {near:.2}");
        assert!(n <= 2 * old && n > old / 3, "{l}: {n} triangles, {old} before");
    }
    // the shape it is hit by is as long as the body
    let hit = |b: &[u8]| hp2::vec3::bounds(hp2::collide::volume(b, "ELISE_CV").unwrap().unwrap().vertices.iter().map(|v| v.map(|x| x as f64))).unwrap();
    let ((a0, a1), (b0, b1)) = (hit(&was), hit(&r.new));
    assert!(((b1[0] - b0[0]) / (a1[0] - a0[0]) - 1.2).abs() < 0.01);
}

// ---- pictures the port draws sharper -----------------------------------------------------------------------------------------

#[test]
fn a_larger_menu_picture_is_a_sharper_one_for_the_port() {
    let Some(from) = data() else { return };
    let c = case(&[]).unwrap();
    const HUD: &str = "GLOBAL/HUDTEX.tex";
    c.g.put(HUD, &disc(&from, HUD));
    let b = stage::read(&c.g.path(HUD)).unwrap();
    let t = tex::read_textures(&b).into_iter().find(|t| t.parent == 0 && t.width >= 32).unwrap();
    let png = c.png(&t.name, RED, t.width * 4 - 3, t.height * 4 - 1);
    let d = edits::sharper(&c.g.data, HUD, &[png], &Of::default()).unwrap().unwrap();
    assert_eq!(d.changed, [t.name.clone()]);
    let p = hp2::sharp::read(&c.g.data, &t.name).unwrap();
    assert_eq!((p.w, p.h), (t.width * 4, t.height * 4), "a whole number of times");
    assert!(!stage::edited(&c.g.path(HUD)), "the game's own stays");
    let rel = hp2::sharp::rel_of(&t.name);
    let b = stage::read(&c.g.path(&rel)).unwrap();
    c.s.drop_all();
    c.g.save(&rel, &b).unwrap();
    assert!(c.g.path(&rel).is_file() && hp2::history::added_files(&c.g.data).contains(&rel));
    hp2::history::restore_files([c.g.path(&rel)], "restore").unwrap();
    assert!(!c.g.path(&rel).exists());
    assert_eq!(hp2::sharp::name_of("Button Bar@X"), "button_bar_x");
}

// ---- back to the original ----------------------------------------------------------------------------------------------------

#[test]
fn unsaved_edits_of_the_car_go_and_the_others_stay() {
    let Some(c) = case(&["BMWM5", "ELISE"]) else { return };
    c.set("BMWM5", "BMW M5", &[("Mass", 1.9)]).unwrap();
    c.set("ELISE", "Lotus Elise", &[("Mass", 0.9)]).unwrap();
    assert!(c.back("BMWM5", &["BMWM5"]));
    assert_eq!(c.keys(), ["physics|ELISE"]);
    c.s.undo();
    assert_eq!(c.keys().len(), 2);
}

#[test]
fn saved_changes_go_back_and_the_other_car_stays() {
    let Some(c) = case(&["BMWM5", "ELISE"]) else { return };
    c.set("BMWM5", "BMW M5", &[("Mass", 1.9), ("Drag", 0.9), ("CarClass", 1.0)]).unwrap();
    c.set("ELISE", "Lotus Elise", &[("Mass", 0.9)]).unwrap();
    c.menu("BMWM5", &[(Spec::FullName, "My M5")]);
    c.put_pictures(&[c.png("BMWM5_SKIN3", RED, 128, 128)]).unwrap();
    c.s.commit().unwrap();
    assert!(c.back("BMWM5", &["BMWM5"]));
    assert_eq!(c.s.edits()[0].label.to_string(), "BMW M5 as the original");
    c.s.commit().unwrap();
    let from = data().unwrap();
    let rec = |b: &[u8]| car::records(b).unwrap().into_iter().find(|r| r.name() == "BMWM5").unwrap().raw;
    assert_eq!(rec(&c.g.read(GLB).unwrap()), rec(&disc(&from, GLB)));
    assert!((c.mass("ELISE") - 0.9).abs() < 1e-5);
    assert_eq!(c.g.read(TEX).unwrap(), *disc(&from, TEX));
    assert_eq!(changed_files(&c.g.data), [GLB]);
    assert!(!c.back("BMWM5", &["BMWM5"]));
}

#[test]
fn a_file_as_the_original() {
    let Some(c) = case(&["BMWM5", "ELISE"]) else { return };
    let geo = "CARS/BMWM5/GEOMETRY.geo";
    c.g.save(geo, b"mine").unwrap();
    assert!(edits::file_back(&c.g.data, &[geo.into()], line!("model of %s", "BMW M5"), "files", "Changes").unwrap());
    c.s.commit().unwrap();
    assert!(changed_files(&c.g.data).is_empty());
    // one that is only edited loses its edits
    c.set("ELISE", "Lotus Elise", &[("Mass", 0.9)]).unwrap();
    assert!(edits::file_back(&c.g.data, &[GLB.into()], line!("x"), "files", "Changes").unwrap());
    assert!(c.keys().is_empty());
}

#[test]
fn each_changed_part_of_a_car_is_known() {
    let Some(c) = case(&["BMWM5", "ELISE"]) else { return };
    let changed = || names::changed(&c.g.data, &names::cars(&c.g.data, Stats::load(&c.g.data, stage::read).ok().as_ref())).unwrap();
    assert!(changed().is_empty());
    c.set("BMWM5", "BMW M5", &[("Mass", 1.7)]).unwrap();
    c.menu("ELISE", &[(Spec::FullName, "Lotus")]);
    edits::skin(&c.g.data, "BMWM5", 2, &c.png("X", [9, 200, 9, 255], 256, 256), &Of::default()).unwrap();
    let want: BTreeMap<String, BTreeSet<What>> =
        [("BMWM5".to_string(), [What::Physics, What::Pictures].into()), ("ELISE".to_string(), [What::Menus].into())].into();
    assert_eq!(changed(), want);
    c.s.commit().unwrap();
    assert_eq!(changed(), want);
    c.back("BMWM5", &["BMWM5", "BMWM5HP"]);
    assert_eq!(changed(), [("ELISE".to_string(), [What::Menus].into())].into());
}

#[test]
fn a_dropped_edit_leaves_the_others_made_again() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let p = c.g.path(TEX);
    let q = p.clone();
    c.s.put(Edit::new("other", line!("other"), [p.clone()], move || {
        let mut b = stage::read(&q)?.to_vec();
        b.extend([0; 16]);
        Ok(vec![(q.clone(), b)])
    }));
    c.put_pictures(&[c.png("BMWM5_SKIN3", RED, 64, 64)]).unwrap();
    let with = stage::read(&p).unwrap().len();
    c.s.drop_keys(&["other"]);
    assert_eq!(stage::read(&p).unwrap().len(), with - 16);
    assert!(c.red("BMWM5_SKIN3").1 > 150.0);
}

// ---- against the Python tool -------------------------------------------------------------------------------------------------

const CARS: [&str; 7] = ["BMWM5", "ELISE", "MURCIELAGO", "BMWZ8", "VANQUISH", "CHALLENGE", "BUS"];

#[test]
fn a_cars_edits_and_the_car_put_back_are_the_same_bytes() {
    if !real::known() {
        return;
    }
    let want: BTreeMap<String, String> = golden::<Vec<(String, String)>>("edits").into_iter().collect();
    let mut got = BTreeMap::new();
    for (i, name) in CARS.iter().enumerate() {
        let Some(c) = case(&[name]) else { return };
        let (d, i) = (&c.g.data, i as u32);
        let mut seed = 200 + 20 * i;
        let mut png = |name: &str, w: usize, h: usize, alpha: bool| {
            seed += 1;
            let p = c.pngs.path().join(format!("{name}.png"));
            let n = noise(w, h, seed);
            if alpha { n.write_png(&p) } else { n.write_opaque_png(&p) }.unwrap();
            p
        };
        let mut mark = |what: &str| {
            c.s.commit().unwrap();
            let files = [GLB, TEX, FRONT, "LANGUAGES/FE_ENGLISH.lang", "LANGUAGES/FE_SWEDISH.lang", "LANGUAGES/FE_ID.lang"];
            let now: Vec<String> = files.iter().map(|r| format!("{r}:{}", sha(&[&c.g.read(r).unwrap()]))).collect();
            got.insert(format!("{name} {what}"), now.join(" "));
        };
        let glb = c.g.read(GLB).unwrap();
        let t = car::types_of(&car::records(&glb).unwrap(), name)[0].name();
        let v = edits::physics(d, &t).unwrap();
        c.set(&t, name, &[("Mass", v.get("Mass") * 1.1), ("LengthX", v.get("LengthX") + 0.25), ("CarClass", 3.0), ("Drag", 0.5), ("WheelFL.X", 1.5)]).unwrap();
        for (what, k) in [(Scaled::Power, 1.25), (Scaled::Grip, 0.8)] {
            edits::set_physics(d, &t, &edits::times(d, &t, what, k).unwrap(), &Of::default()).unwrap();
        }
        c.menu(&t, &[(Spec::FullName, &format!("My {name}")), (Spec::Bhp, &format!("{}", 500 + i)), (Spec::ZeroToSixty, "1.5")]);
        mark("numbers");
        let pack = tex::read_textures(&c.g.read(TEX).unwrap());
        if pack.iter().any(|x| x.parent == 0 && x.name.to_uppercase() == format!("{name}_SKIN2")) {
            edits::skin(d, name, 2, &png("photo", 300 + 10 * i as usize, 200, i % 2 == 0), &Of::default()).unwrap();
        }
        let lamp = |x: &&tex::Texture| x.parent == 0 && ["HEADLIGHT", "BRAKELIGHT"].iter().any(|k| x.name.to_uppercase().starts_with(&format!("{name}_{k}")));
        let files: Vec<PathBuf> = pack.iter().filter(lamp).take(4).enumerate().map(|(k, x)| {
            let m = if (k as u32 + i) % 3 == 0 { 2 } else { 1 };
            png(&x.name, x.width * m, x.height * m, true)
        }).collect();
        if !files.is_empty() {
            c.put_pictures(&files).unwrap();
        }
        for (rel, n, k) in [(GLB, format!("{name}_LICENSE_PLATE"), 1), (FRONT, format!("CARLOGO_{name}"), 1), (FRONT, name.to_string(), 2)] {
            let from = data().unwrap();
            let hit = tex::read_textures(&disc(&from, rel)).into_iter().find(|x| x.parent == 0 && x.name.to_uppercase() == n);
            if let Some(x) = hit {
                edits::pictures(d, rel, &[png(&x.name, x.width / k, x.height / k, true)], false, &|_| None, &Of::default()).unwrap();
            }
        }
        mark("pictures");
        c.back(name, &[&t]);
        mark("back");
    }
    // a car another game's took the place of (read only)
    let conv = std::path::absolute(data().unwrap().join("../../work/u1game/data")).unwrap();
    if conv.is_dir() {
        for name in ["VANQUISH", "BMWM5"] {
            let mut files: Vec<(String, String)> = restore::restore_car(&conv, name, &mut |_| ()).unwrap().into_iter()
                .map(|(p, b)| (names::rel_upper(&p, &conv), sha(&[&b]))).collect();
            files.sort();
            got.insert(format!("converted {name}"), files.iter().map(|(r, s)| format!("{r}:{s}")).collect::<Vec<_>>().join(" "));
        }
    }
    let parts = |s: &String| s.split(' ').map(String::from).collect::<BTreeSet<_>>();
    let bad: Vec<String> = want.iter().filter_map(|(k, w)| {
        let g = got.get(k).cloned().unwrap_or_default();
        let other: Vec<String> = parts(w).symmetric_difference(&parts(&g)).cloned().collect();
        (!other.is_empty()).then(|| format!("{k}: {}", other.join(" ")))
    }).collect();
    none_differ("edits", want.len(), bad);
    let _ = under(&conv, GLB);
}

// ---- sounds ----------------------------------------------------------------------------------------------------------------

/// The small sound files (tools/golden.py) as a game of their own.
fn sounding() -> Option<Case> {
    if !real::known() {
        return None;
    }
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (g, from) = (Game::new(), real::files("mini").join("data"));
    for p in hp2::history::walk(&from) {
        g.put(&hp2::history::rel_to(&p, &from), &std::fs::read(&p).unwrap());
    }
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    Some(Case { g, s, pngs: tempfile::tempdir().unwrap(), _one: one })
}
fn first_replaced(c: &Case, src: &Source, seed: u32) -> (Key, Pcm) {
    let mut s = (*edits::sounds(&c.g.data, src).unwrap()).clone();
    let key = s.items()[0].0.clone();
    s.replace(vec![(key.clone(), Pcm::mono(22050, real::signal(9000, 1, seed)))]).unwrap();
    let pcm = s.pcm(&key);
    edits::set_sounds(&c.g.data, src, s, &Of::named(line!("Alpine tracks"), "Sounds")).unwrap();
    (key, pcm)
}

#[test]
fn a_replaced_sound_is_heard_undone_and_saved() {
    let Some(c) = sounding() else { return };
    for src in sound::sources(&c.g.data) {
        let was = edits::sounds(&c.g.data, &src).unwrap();
        let (key, new) = first_replaced(&c, &src, 5);
        let now = edits::sounds(&c.g.data, &src).unwrap();
        assert!(now.pcm(&key) == new && now.is_new(&key) && !was.is_new(&key), "{src:?}");
        assert_eq!(c.s.edits()[0].label.to_string(), "Alpine tracks");
        c.s.undo();
        let back = edits::sounds(&c.g.data, &src).unwrap();
        assert!(back.pcm(&key) == was.pcm(&key) && !back.is_new(&key));
        c.s.redo();
        // a second one goes to the same edit
        first_replaced(&c, &src, 6);
        assert_eq!(c.keys().len(), 1);
        c.s.undo();
        c.s.commit().unwrap();
        let saved = src.open(&c.g.data).unwrap();
        assert!(saved.pcm(&key) == new && !saved.is_new(&key), "{src:?}");
        assert!(src.original(&c.g.data).unwrap().pcm(&key) == was.pcm(&key));
    }
}

#[test]
fn sounds_of_a_folder_take_the_place_of_single_ones() {
    let Some(c) = sounding() else { return };
    let all = sound::sources(&c.g.data);
    let bank = all.iter().find(|s| s.kind == sound::Kind::Effects).unwrap();
    first_replaced(&c, bank, 5);
    first_replaced(&c, &Source::music(), 6);
    let mut s = (*edits::sounds(&c.g.data, bank).unwrap()).clone();
    let key = s.items()[1].0.clone();
    s.replace(vec![(key.clone(), Pcm::mono(22050, real::signal(5000, 1, 9)))]).unwrap();
    let files = bank.files(&c.g.data).unwrap().into_iter().zip(s.build()).collect();
    edits::sound_files(edits::held(files).unwrap(), line!("sounds from %s", "x"), "Sounds").unwrap();
    assert_eq!(c.keys(), ["sound|Music: JUKEBOXM".to_string(), c.keys()[1].clone()]);
    let now = edits::sounds(&c.g.data, bank).unwrap();
    assert!(now.pcm(&key) == s.pcm(&key));
    // and a single one again on top of them
    first_replaced(&c, bank, 7);
    assert!(edits::sounds(&c.g.data, bank).unwrap().pcm(&key) == s.pcm(&key));
    assert_eq!(c.keys().len(), 3);
    let rels: Vec<String> = bank.files(&c.g.data).unwrap().iter().map(|p| hp2::history::rel_to(p, &c.g.data)).collect();
    assert!(edits::file_back(&c.g.data, &rels, line!("x"), "sound", "Sounds").unwrap());
    assert_eq!(c.keys(), ["sound|Music: JUKEBOXM"]);
}

/// A finished conversion laid as an edit: what was made, until a file it shares with other cars is another; then only the
/// car's own parts go in.
#[test]
fn a_conversion_is_what_was_made_until_the_shared_files_change() {
    let Some(c) = case(&["BMWM5"]) else { return };
    let (data, geo, gb) = (&c.g.data, c.g.path("CARS/BMWM5/GEOMETRY.geo"), c.g.path(GLB));
    let mut globals = stage::read(&gb).unwrap().to_vec();
    let heavy: Vec<(String, String)> = vec![("Mass".into(), "1.9".into())];
    globals = hp2::physics::apply(&globals, &vec![("BMWM5".to_string(), heavy)]).unwrap().0;
    let made = vec![(geo.clone(), b"new car".to_vec()), (c.g.path(TEX), stage::read(&c.g.path(TEX)).unwrap().to_vec()), (gb.clone(), globals)];
    let e = edits::converted(data, "BMWM5", made, &hp2::Line::plain("240SX"), &Of::named("BMW M5", "Donor")).unwrap();
    assert_eq!((e.key.as_str(), e.label.to_string().as_str()), ("convert|BMWM5", "240SX instead of BMW M5"));
    assert_eq!(&stage::read(&geo).unwrap()[..], b"new car");
    assert_eq!(c.mass("BMWM5"), 1.9);
    // a change of another car made before it, seen by it now
    let first = gb.clone();
    let light = move || {
        let v: Vec<(String, String)> = vec![("Mass".into(), "0.9".into())];
        Ok(vec![(first.clone(), hp2::physics::apply(&stage::read(&first)?, &vec![("ELISE".to_string(), v)])?.0)])
    };
    c.s.put(Edit::new("other", hp2::Line::plain("other"), vec![gb.clone()], light));
    c.set("ELISE", "Lotus Elise", &[("Drag", 0.5)]).unwrap();
    assert_eq!((c.mass("ELISE"), c.mass("BMWM5")), (0.9, 1.9));
    // and it goes with the car's other changes when the car is put back
    assert!(edits::car_back(data, "BMWM5", &["BMWM5".into()], &Of::default(), &mut |_| ()).unwrap());
    assert!(!c.keys().contains(&"convert|BMWM5".to_string()));
}
