//! Names, texts, the menus' numbers and physics against what the Python tool says.

#[path = "common/real.rs"]
mod real;
use hp2::line::repr;
use hp2::physics::{self, FIELDS, Values};
use hp2::stats::Stats;
use hp2::text::{self, LangFile, TABLES};
use hp2::{names, stage};
use real::*;
use std::collections::BTreeMap;

#[test]
fn names_texts_and_physics_are_the_same() {
    let Some(data) = data() else { return };
    let want: BTreeMap<String, String> = golden("facts");
    let mut got: BTreeMap<&str, String> = BTreeMap::new();
    let word = |b: bool| if b { "True" } else { "False" };
    let st = Stats::load(&data, stage::read).unwrap();
    let cars = names::cars(&data, Some(&st));
    let cars = cars.iter().map(|c| format!("{}|{}|{}|{:?}|{}|{}", c.folder, c.name, c.short, c.group, c.types.join(","), word(c.own)));
    got.insert("cars", cars.collect::<Vec<_>>().join("\n"));
    got.insert("tracks", names::tracks(&data).iter().map(|(n, l)| format!("{n} {l}")).collect::<Vec<_>>().join("\n"));
    let said = st.records.iter().map(|r| format!("{} {} {}", r.name(), st.said(r, "ENGLISH").0.join("|"), st.shared_with(r).join(",")));
    got.insert("stats", said.collect::<Vec<_>>().join("\n"));
    let vals: Vec<(String, Values)> = st.records.iter().map(|r| (r.name(), Values::read(&r.raw))).collect();
    let line = |(n, v): &(String, Values)| format!("{n} {}", FIELDS.iter().map(|f| format!("{}={}", f.name, v.text(&f.name))).collect::<Vec<_>>().join(" "));
    got.insert("values", sha(&[vals.iter().map(line).collect::<Vec<_>>().join("\n").as_bytes()]));
    let fields = FIELDS.iter().map(|f| format!("{} {} {} {} {} {}", f.at, f.name, f.group, f.note, repr(f.limits.0), repr(f.limits.1)));
    got.insert("fields", fields.collect::<Vec<_>>().join("\n"));

    let mut changes: physics::Changes = Vec::new();
    for (i, (n, v)) in vals.iter().enumerate() {
        let s = |k: &str, v: &str| (k.to_string(), v.to_string());
        changes.push((n.clone(), match i % 8 {
            0 => vec![s("Mass", "2.5"), s("TireFront.StaticFriction", "1.75")],
            1 => vec![s("Gear3", "0")],
            2 => vec![s("NumGears", "6")],
            3 => vec![s("MaxRPM", "3000")],
            4 => (0..9).map(|j| s(&format!("Torque{j}"), &repr(v.get(&format!("Torque{j}")) * 1.5))).collect(),
            5 => vec![s("Drag", "x")],
            6 => vec![s("Mass", "1350")],
            _ => vec![s("LengthX", &v.text("LengthX")), s("Nothing", "1"), s("CarClass", "3")],
        }));
    }
    changes.push(("NOSUCH".into(), vec![("Mass".into(), "1".into())]));
    let (new, lines) = physics::apply(&st.globalb, &changes).unwrap();
    got.insert("applied", sha(&[&new]));
    got.insert("applied lines", report(&lines));

    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("a.tsv");
    got.insert("rows", text::export_tsv(&data, &p).unwrap().to_string());
    got.insert("tsv", sha(&[&std::fs::read(&p).unwrap()]));
    let mut files = text::load_all(&data, &TABLES, stage::read).unwrap();
    let same = files.iter().all(|(l, f)| f.build() == **disc(&data, &format!("LANGUAGES/FE_{l}.lang")));
    got.insert("unchanged", word(same).into());
    let mut table = text::read_tsv(&p).unwrap();
    for (l, t) in &mut table {
        for (j, (_, s)) in t.iter_mut().enumerate() {
            *s = match j % 7 {
                0 => s.clone(),
                1 => s.to_uppercase(),
                2 => format!("{s} \\x85"),
                3 => s.replace('%', ""),
                4 => "Жук".into(),
                5 => s.repeat(9),
                _ => format!("%d %s {s}"),
            };
        }
        if l == "ENGLISH" {
            t.push((999999, "x".into()));
        }
    }
    table.push(("KLINGON".into(), vec![(1, "x".into())]));
    let (_, lines) = text::apply(&mut files, &table);
    got.insert("texts lines", report(&lines));
    let built: Vec<Vec<u8>> = files.iter().map(|f| f.1.build()).collect();
    got.insert("texts", sha(&built.iter().map(|b| &b[..]).collect::<Vec<_>>()));
    let ru = text::from_text("Вы полицейский 12% \\x81 Ёлка Quit АВС abc", true).unwrap();
    got.insert("russian", format!("{} {}", ru.iter().map(|b| format!("{b:02x}")).collect::<String>(), text::to_text(&ru, true)));

    let bad = want.iter().filter(|(k, v)| got[&k[..]] != **v).map(|(k, v)| format!("{k}: {}", parted(&got[&k[..]], v))).collect();
    none_differ("facts", want.len(), bad);
    assert!(LangFile::read(b"nonsense").is_err());
}
