//! A car type's numbers as people see and type them on the Physics page: the main ones in kilograms and in times the
//! original's, every one by its field's name; and files of them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::edits::{self, Numbers, Of, Scaled};
use crate::history::base_name;
use crate::names::Car;
use crate::physics::{self, Kind, Values};
use crate::stage::{self, Laid};
use crate::{Line, Res, bail, fault, line};

pub struct Main {
    pub key: &'static str,
    pub title: &'static str,
    pub unit: &'static str,
    /// The least and the most, in the unit shown.
    pub limits: Option<(f64, f64)>,
}
const fn main(key: &'static str, title: &'static str, unit: &'static str, limits: Option<(f64, f64)>) -> Main {
    Main { key, title, unit, limits }
}
/// The numbers that matter first.
pub static MAIN: [Main; 9] = [
    main("Mass", "Weight", "kg", Some((50.0, 60000.0))),
    main("power", "Engine power", "× original", Some((0.01, 100.0))),
    main("grip", "Tyre grip", "× original", Some((0.01, 100.0))),
    main("SpeedLimiter", "Speed limiter", "mph", Some((0.0, 2000.0))),
    main("Brake", "Brakes", "", None),
    main("Steering", "Steering", "", None),
    main("NumGears", "Gears", "", Some((1.0, 6.0))),
    main("final", "Final drive", "", Some((0.01, 100.0))),
    main("Drag", "Air drag", "", Some((0.0, 1.0))),
];
impl Main {
    /// The record's fields it changes.
    pub fn fields(&self) -> Vec<String> {
        match self.key {
            "power" => Scaled::Power.fields(),
            "grip" => Scaled::Grip.fields(),
            "final" => vec!["FinalDriveFront".into(), "FinalDriveRear".into()],
            k => vec![k.into()],
        }
    }
}

/// What was typed as a number; a comma is a point.
pub fn typed(text: &str) -> Option<f64> {
    let s: String = text.trim().chars().filter(|c| !matches!(c, ' ' | '\u{a0}')).map(|c| if c == ',' { '.' } else { c }).collect();
    s.parse().ok().filter(|v: &f64| v.is_finite())
}
fn rounded(x: f64, places: usize) -> f64 {
    format!("{x:.places$}").parse().unwrap()
}

pub struct Shown {
    /// In MAIN's order.
    pub main: [f64; 9],
    pub every: Values,
}
/// A car type's numbers as they will be, or as the original has them.
pub fn shown(data: &Path, ctype: &str, original: bool) -> Res<Shown> {
    let v = if original { edits::original_physics(data, ctype)? } else { edits::physics(data, ctype)? };
    let mut main = [0.0; 9];
    for (m, out) in MAIN.iter().zip(&mut main) {
        *out = match m.key {
            "Mass" => rounded(v.get("Mass") * 1000.0, 2),
            "final" => v.get(if v.get("TorqueSplit") > 0.0 { "FinalDriveRear" } else { "FinalDriveFront" }),
            "power" | "grip" if original => 1.0,
            "power" => rounded(edits::ratio(data, ctype, Scaled::Power)?, 4),
            "grip" => rounded(edits::ratio(data, ctype, Scaled::Grip)?, 4),
            k => v.get(k),
        };
    }
    Ok(Shown { main, every: v })
}
/// The fields an edit not saved yet changes.
pub fn changed(ctype: &str) -> BTreeSet<String> {
    let of = |s: std::sync::Arc<stage::Stage>| s.value_of::<Numbers>(&edits::physics_key(ctype));
    stage::current().and_then(of).map(|v| v.keys().cloned().collect()).unwrap_or_default()
}

/// The number typed for a field of that title; refused when it is none, or one the game cannot use.
fn taken(title: &'static str, field: &str, text: &str, limits: Option<(f64, f64)>) -> Res<f64> {
    let cut = || text.chars().take(20).collect::<String>();
    let title = || Line::from(title);
    let v = typed(text).ok_or_else(|| fault!("%s: a number is needed, not %s", title(), cut()))?;
    if let Some((lo, hi)) = limits.filter(|(lo, hi)| !(*lo..=*hi).contains(&v)) {
        bail!("%s: from %g to %g", title(), lo, hi);
    }
    if physics::field(field).is_some_and(|f| f.kind != Kind::Float) && v.fract() != 0.0 {
        bail!("%s: a whole number", title());
    }
    Ok(v)
}
/// What was typed for one of MAIN.
pub fn set_main(data: &Path, ctype: &str, which: usize, text: &str, of: &Of) -> Res<()> {
    let m = &MAIN[which];
    let v = taken(m.title, m.key, text, m.limits)?;
    let values = match m.key {
        "Mass" => [("Mass".to_string(), v / 1000.0)].into(),
        "power" => edits::times(data, ctype, Scaled::Power, v)?,
        "grip" => edits::times(data, ctype, Scaled::Grip, v)?,
        _ => m.fields().into_iter().map(|k| (k, v)).collect(),
    };
    edits::set_physics(data, ctype, &values, of).map(|_| ())
}
/// What was typed for a field of the record.
pub fn set_field(data: &Path, ctype: &str, name: &'static str, text: &str, of: &Of) -> Res<()> {
    let v = taken(name, name, text, None)?;
    edits::set_physics(data, ctype, &[(name.to_string(), v)].into(), of).map(|_| ())
}
/// Every number as the original has it; false: they are so already.
pub fn originals(data: &Path, ctype: &str, of: &Of) -> Res<bool> {
    let want = edits::original_physics(data, ctype)?;
    if edits::physics(data, ctype)? == want {
        return Ok(false);
    }
    let all = physics::FIELDS.iter().zip(want.0).map(|(f, v)| (f.name.clone(), v)).collect();
    edits::set_physics(data, ctype, &all, of)?;
    Ok(true)
}

/// A car type's name for the edits: the car's, or its HP version's.
pub fn type_name(car: &Car, ctype: &str) -> Line {
    if car.types.iter().position(|t| t == ctype).is_some_and(|i| i > 0) { line!("%s (HP version)", car.name.clone()) } else { car.name.clone() }
}

/// A file of numbers (physics::export_json): one car's go to that car type, several cars' each to its own. Answers the last
/// edit and what was left out.
pub fn take(data: &Path, file: &Path, ctype: &str, cars: &[Car], page: &'static str) -> Res<(Option<Laid>, Vec<Line>)> {
    let wrong = || fault!("%s is not a file of car numbers", base_name(file)).of(crate::line::Kind::CantApply);
    let b = stage::read_disk(file)?;
    let v: serde_json::Value = serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)).map_err(|_| wrong())?;
    if !v.as_object().is_some_and(|o| !o.is_empty() && o.values().all(|v| v.is_object())) {
        return Err(wrong());
    }
    let mut got = physics::read_json(&b)?;
    if got.len() == 1 {
        got[0].0 = ctype.into();
    }
    let types: BTreeMap<String, (&String, &Car)> = cars.iter().flat_map(|c| c.types.iter().map(move |t| (t.to_uppercase(), (t, c)))).collect();
    let (s, mut laid, mut said) = (stage::current().unwrap_or_default(), Vec::new(), Vec::new());
    let mut put = || -> Res<()> {
        for (name, fields) in &got {
            let Some((t, car)) = types.get(&name.to_uppercase()) else {
                said.push(line!("%s: no such car type, skipped", name).bad());
                continue;
            };
            let (known, strange): (Vec<_>, Vec<_>) = fields.iter().partition(|(k, _)| physics::field(k).is_some());
            said.extend(strange.iter().map(|(k, _)| line!("%s: no field %s, skipped", name, k).bad()));
            let number = |(k, t): &(String, String)| {
                Ok((k.clone(), t.trim().parse().map_err(|_| fault!("%s: a number is needed, not %s", k, t.chars().take(20).collect::<String>()))?))
            };
            let values = known.into_iter().map(number).collect::<Res<Numbers>>()?;
            laid.extend(edits::set_physics(data, t, &values, &Of::named(type_name(car, t), page))?);
        }
        Ok(())
    };
    let done = s.together(&mut put);
    if done.is_err() {
        laid.iter().rev().for_each(|e| s.take_back(e));
    }
    done.map(|()| (laid.pop(), said))
}
