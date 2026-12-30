//! The Physics page's numbers against the old page's own code (golden/numbers.json).

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::sync::Arc;

use common::Game;
use hp2::assets::GLOBALB as GLB;
use hp2::edits::Of;
use hp2::line::general;
use hp2::names::{Car, Group};
use hp2::numbers::{self, MAIN};
use hp2::stage::{self, Stage};
use hp2::{Line, car, physics};
use real::{data, disc, golden, none_differ, sha};

const TYPED: [(&str, &str); 16] = [
    ("Mass", "1 234,5"), ("power", "1.5"), ("grip", "0,75"), ("final", "4.125"), ("NumGears", "5"), ("Drag", ".25"), ("NumGears", "4.5"),
    ("Mass", "20"), ("Brake", "fast"), ("Steering", "2e7"), ("power", "nan"), ("SpeedLimiter", "150"), ("grip", "1"),
    ("TireFront.MaxLoad!", "5.5"), ("CarClass!", "3.5"), ("CarClass!", "4"),
];

fn one(name: &str) -> Option<Vec<Vec<String>>> {
    let from = data()?;
    let (g, glb) = (Game::new(), disc(&from, GLB));
    g.put(GLB, &glb);
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let types: Vec<String> = car::types_of(&car::records(&glb).unwrap(), name).iter().map(|t| t.name()).collect();
    let t = types.last().unwrap().clone();
    let of = |folder: &str, name: &str, types: Vec<String>| Car { folder: folder.into(), name: Line::plain(name), short: Line::plain(name), group: Group::Race, types, own: true };
    let cars = [of(name, "My car", types), of("ELISE", "Lotus", vec!["ELISE".into()])];
    let (d, path, mut out) = (&g.data, g.path(GLB), Vec::new());
    let mut mark = |what: String| {
        let now = numbers::shown(d, &t, false).unwrap();
        let all = |v: &[f64]| v.iter().map(|x| general(*x, 6)).collect::<Vec<_>>().join(" ");
        let labels: Vec<String> = s.edits().iter().map(|e| e.label.to_string()).collect();
        let saved = if g.read(GLB).unwrap() == *glb { "" } else { "saved" };
        out.push(vec![name.into(), what, format!("{} | {}", all(&now.main), all(&now.every.0)), labels.join("; "), sha(&[&stage::read(&path).unwrap()]), saved.into()]);
    };
    mark("as it is".into());
    let about = Of::named(numbers::type_name(&cars[0], &t), "Cars");
    for (key, text) in TYPED {
        let r = match key.strip_suffix('!') {
            Some(k) => numbers::set_field(d, &t, k, text, &about),
            None => numbers::set_main(d, &t, MAIN.iter().position(|m| m.key == key).unwrap(), text, &about),
        };
        mark(format!("{key} = {text}: {} {}", if r.is_ok() { "taken" } else { "refused" }, r.err().map_or(String::new(), |e| e.to_string())));
    }
    let file = g.data.join("numbers.json");
    let (json, _) = physics::export_json(&stage::read(&path).unwrap(), Some(&[t.to_uppercase()])).unwrap();
    std::fs::write(&file, &json).unwrap();
    mark("written".into());
    assert!(numbers::originals(d, &t, &about).unwrap());
    assert!(!numbers::originals(d, &t, &about).unwrap(), "it is the original already");
    mark("the original's".into());
    let two = format!("{{\"elise\": {{\"Mass\": 0.9}}, \"{t}\": {{\"Body\": {{\"Mass\": 1.25}}}}, \"NONE\": {{\"Mass\": 1}}}}");
    for (what, text) in [("its own", ""), ("another's", r#"{"SOMECAR": {"Body": {"Mass": 1.5}, "Drag": 0.3, "Wrong": 2}}"#), ("two", &two),
                         ("a list", "[1, 2]"), ("no json", "Mass = 3"), ("empty", "{}"), ("not a table", r#"{"BMWM5": 3}"#)] {
        if !text.is_empty() {
            std::fs::write(&file, format!("\u{feff}{text}")).unwrap();
        }
        let lines = match numbers::take(d, &file, &t, &cars, "Cars") {
            Ok((e, lines)) => lines.iter().map(|l| l.to_string()).chain([if e.is_some() { "laid" } else { "" }.to_string()]).collect(),
            Err(e) => vec!["refused".to_string(), e.to_string()],
        };
        mark(format!("{what}: {}", lines.join("/")));
    }
    s.commit().unwrap();
    mark("saved".into());
    stage::use_stage(None);
    let at = out.iter().position(|x| x[1] == "written").unwrap();
    out[at] = vec![name.into(), "written".into(), sha(&[&json])];
    Some(out)
}

#[test]
fn the_physics_page_takes_and_shows_the_same_numbers() {
    if !real::known() {
        return;
    }
    let (want, mut bad): (Vec<Vec<String>>, _) = (golden("numbers"), Vec::new());
    let mut got = Vec::new();
    for name in ["BMWM5", "MURCIELAGO", "BUS", "VANQUISH"] {
        let Some(g) = one(name) else { return };
        got.extend(g);
    }
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(&want).filter(|(g, w)| g != w) {
        bad.push(format!("{} {}\n   made  {:?}\n   wants {:?}", w[0], w[1], &g[1..], &w[1..]));
    }
    none_differ("numbers", want.len(), bad);
}

#[test]
fn a_number_as_people_type_it() {
    assert_eq!(numbers::typed(" 1 234,5\u{a0}"), Some(1234.5));
    assert_eq!(numbers::typed("-3e2"), Some(-300.0));
    for no in ["", "fast", "nan", "inf", "-Infinity", "1.2.3", "1,234.5"] {
        assert_eq!(numbers::typed(no), None, "{no}");
    }
}
