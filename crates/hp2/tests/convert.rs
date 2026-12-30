//! Underground's cars in the place of the game's, as the Python tool puts them there.

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use common::Game;
use hp2::convert::{self, Options};
use hp2::donor::Car;
use hp2::edits::{self, Of, Paint};
use hp2::history::{rel_to, walk};
use hp2::stage::{self, Files, Stage};
use hp2::{Line, restore};
use rayon::prelude::*;
use real::{data, disc, golden, none_differ, sha, u1};

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Opts {
    fit: String,
    specs: bool,
    physics: bool,
    lights: Option<bool>,
    donor_wheels: Option<bool>,
    engine: Option<bool>,
    menu: Option<bool>,
}
impl Opts {
    fn of(&self, car: &Car) -> Options {
        let on = |x: Option<bool>| x.unwrap_or(true);
        Options {
            fit: self.fit == "fit", wheels: on(self.donor_wheels), lights: on(self.lights), physics: self.physics, menu: on(self.menu),
            specs: self.specs.then(|| car.specs().unwrap()), engine: on(self.engine),
        }
    }
}
type Sums = BTreeMap<String, String>;
#[derive(serde::Deserialize)]
struct Golden {
    /// The donor, the car it replaces, how; the model's OBJ, the files, what was said.
    cars: Vec<(String, String, Opts, String, Sums, Vec<String>)>,
    chain: Vec<(String, Sums, Vec<String>)>,
}

/// A copy of what a conversion reads, every file as the disc has it.
fn game() -> Option<Game> {
    let from = data()?;
    let g = Game::new();
    let named = ["CARS/TEXTURES.tex", "GLOBAL/GLOBALB.BUN", "FRONTEND/FRONTB.BUN", "GLOBAL/INGAMEB.BUN", "SLUS_203.62", "index.txt",
                 "SOUND/ENGINE.LTB", "SOUND/ENGINE.CTB"].map(String::from);
    let want = |p: &String| [".geo", ".lang", ".msh", ".msb"].iter().any(|e| p.to_lowercase().ends_with(e)) && !p.contains("U1E");
    let rels: Vec<String> = walk(&from).iter().map(|p| rel_to(p, &from)).filter(want).chain(named).collect();
    rels.par_iter().for_each(|r| g.put(&real::place_then(&from, r), &disc(&from, r)));
    g.put("index.txt", real::index_then().as_bytes());
    Some(g)
}
fn sums(data: &Path, files: &Files) -> Sums {
    files.iter().map(|(p, b)| (rel_to(p, data).to_uppercase(), sha(&[b]))).collect()
}
/// What differs of a conversion's files and words.
fn differ(what: &str, got: (Sums, &[Line]), want: (&Sums, &[String])) -> Vec<String> {
    let mut bad: Vec<String> = got.0.iter().filter(|(k, v)| want.0.get(*k) != Some(v)).map(|(k, _)| format!("{what}: {k}")).collect();
    bad.extend(want.0.keys().filter(|k| !got.0.contains_key(*k)).map(|k| format!("{what}: {k} is not made")));
    let said = |v: &[String]| v.join("\n");
    let lines: Vec<String> = got.1.iter().map(|l| l.to_string()).collect();
    if lines != want.1 {
        bad.push(format!("{what}: {}", real::parted(&said(&lines), &said(want.1))));
    }
    bad
}

#[test]
fn the_cars_come_out_the_same() {
    let (Some(root), Some(g)) = (u1(), game()) else { return };
    let want: Golden = golden("convert");
    let bad: Vec<String> = want.cars.par_iter().flat_map_iter(|(donor, target, opts, _, files, lines)| {
        let (car, mut said) = (Car::read(&root, donor).unwrap(), Vec::new());
        let what = format!("{donor} instead of {target}");
        match convert::convert(&g.data, target, &car, &opts.of(&car), &mut |l| said.push(l)) {
            Ok(made) => differ(&what, (sums(&g.data, &made), &said), (files, lines)),
            Err(e) => vec![format!("{what}: {e}")],
        }
    }).collect();
    none_differ("conversions", want.cars.len(), bad);
}

#[test]
fn one_after_another_carried_over_and_back() {
    let (Some(root), Some(g)) = (u1(), game()) else { return };
    let want: Golden = golden("convert");
    let mut steps = want.chain.iter();
    let mut bad = Vec::new();
    let mut check = |made: &Files, said: &[Line]| {
        let (what, files, lines) = steps.next().unwrap();
        // a car goes back whole here: no words of every number
        let spoken = if what.starts_with("back") { Vec::new() } else { lines.clone() };
        bad.extend(differ(what, (sums(&g.data, made), if spoken.is_empty() { &[] } else { said }), (files, &spoken)));
    };
    let put = |donor: &str, target: &str, o: &dyn Fn(&mut Options), said: &mut Vec<Line>| {
        let car = Car::read(&root, donor).unwrap();
        let mut opts = Options::default();
        o(&mut opts);
        convert::convert(&g.data, target, &car, &opts, &mut |l| said.push(l)).unwrap()
    };
    let save = |files: &Files| hp2::history::write_files(files.clone(), "write").map(|_| ()).unwrap();

    let mut said = Vec::new();
    let first = put("350Z", "VANQUISH", &|o| o.physics = true, &mut said);
    check(&first, &said);
    let before = hp2::stage::read(&g.path("GLOBAL/GLOBALB.BUN")).unwrap();
    save(&put("SUPRA", "DIABLO", &|_| (), &mut Vec::new()));
    let mut said = Vec::new();
    let held = first.into_iter().map(|(p, b)| (p, Arc::new(b))).collect::<Vec<_>>();
    let over = convert::carried_over(&g.data, "VANQUISH", &held, &before, &mut |l| said.push(l)).unwrap();
    check(&over, &said);
    save(&over);
    let mut said = Vec::new();
    let again = put("CIVIC", "VANQUISH", &|o| (o.fit, o.lights, o.engine, o.menu) = (true, false, false, false), &mut said);
    check(&again, &said);
    save(&again);
    for car in ["VANQUISH", "DIABLO"] {
        let mut said = Vec::new();
        let back = restore::restore_car(&g.data, car, &mut |l| said.push(l)).unwrap();
        check(&back, &said);
        save(&back);
    }
    assert!(steps.next().is_none());
    none_differ("steps", want.chain.len(), bad);
}

/// The new car has skins of its own: the colours added to the one it replaces go, and the files are as without them.
#[test]
fn added_colours_of_the_replaced_car_go() {
    let (Some(root), Some(g)) = (u1(), game()) else { return };
    let car = Car::read(&root, "SUPRA").unwrap();
    let put = |said: &mut Vec<Line>| sums(&g.data, &convert::convert(&g.data, "CLK_GTR", &car, &Options::default(), &mut |l| said.push(l)).unwrap());
    let plain = put(&mut Vec::new());
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let main = edits::skins(&g.data, "CLK_GTR").unwrap().mains(1)[0].rgb;
    let k = edits::add_colour(&g.data, "CLK_GTR", 1, &Paint { to: vec![(main, [100, 0, 0])], gloss: None }, &Of::default()).unwrap();
    assert_eq!(k, 3);
    s.commit().unwrap();
    stage::use_stage(None);
    let mut said = Vec::new();
    assert!(put(&mut said) == plain);
    assert!(said.iter().any(|l| l.to_string() == "CLK_GTR: 1 added colours taken away"), "{said:?}");
}

#[test]
fn what_cannot_be_is_said() {
    let (Some(root), Some(g)) = (u1(), game()) else { return };
    let car = Car::read(&root, "SUPRA").unwrap();
    let no = |target: &str| convert::convert(&g.data, target, &car, &Options::default(), &mut |_| ()).unwrap_err().to_string();
    assert!(no("NOSUCH").contains("NOSUCH"));
}
