//! Car physics: the CarTypeInfo records of GLOBAL\GLOBALB.BUN (chunk 0x34600, 64 records of 1376 bytes), field by field.
//!
//! Fields from NFSHP2-3DS's docs/formats/car-type-info.md (the .mdebug layout) and reNFSHP2's carinfo.cpp
//! (github.com/Romalu86/reNFSHP2), checked against the disc. Only the numbers the physics reads are offered for editing;
//! names, paths, the type number and the skins stay as they are. The body's inertia tensor is made again from the mass and
//! the size when either changes (on the disc it is exactly Ixx = m(Y²+Z²)/12, Iyy = m(X²+Z²)/12, Izz = 2m(X²+Y²)/12). The
//! menus' spec lines (0-60, top speed, BHP) are texts, in the language files.

use std::sync::LazyLock;

use rustc_hash::FxHashMap;

use crate::car::{self, CarType};
use crate::chunk::*;
use crate::line::repr;
use crate::{Line, Res, bail, fault, line};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Byte,
    Int,
    Float,
}
#[derive(Clone, Debug)]
pub struct Field {
    pub at: usize,
    pub kind: Kind,
    pub name: String,
    pub group: &'static str,
    pub note: &'static str,
    /// The least and the most outside which a car does not work at all (divisions by zero, a car of 1350 tonnes); wild
    /// numbers within them are the player's own.
    pub limits: (f64, f64),
}
pub static FIELDS: LazyLock<Vec<Field>> = LazyLock::new(fields);
static BY_NAME: LazyLock<FxHashMap<&'static str, usize>> =
    LazyLock::new(|| FIELDS.iter().enumerate().map(|(i, f)| (&f.name[..], i)).collect());

fn fields() -> Vec<Field> {
    let mut out: Vec<Field> = Vec::new();
    let mut add = |at: usize, kind: Kind, name: String, group: &'static str, note: &'static str| {
        let limits = limits(&name);
        out.push(Field { at, kind, name, group, note, limits });
    };
    add(228, Kind::Byte, "HighPerformance".into(), "General", "1 on the HP versions");
    add(230, Kind::Byte, "CarClass".into(), "General", "class 0..9");
    let mut run = |at: usize, name: &str, group: &'static str, list: &[(&str, &'static str)]| {
        for (i, (n, note)) in list.iter().enumerate().filter(|(_, l)| !l.0.is_empty()) {
            let kind = if *n == "NumGears" { Kind::Int } else { Kind::Float };
            add(at + 4 * i, kind, format!("{name}{n}"), group, note);
        }
    };
    for (i, w) in ["FL", "FR", "RR", "RL"].iter().enumerate() {
        run(288 + 32 * i, &format!("Wheel{w}."), "Wheels",
            &[("X", "forward, m"), ("Y", "left, m"), ("Z", "up, m"), ("Radius", "m"), ("Width", "m"), ("", ""), ("DrawY", "the drawn wheel moved sideways, m")]);
    }
    run(272, "CenterOfGravity.", "Body", &[("X", "m"), ("Y", "m"), ("Z", "m")]);
    run(480, "", "Body", &[("Mass", "tonnes"), ("LengthX", "m, the box the physics uses"), ("WidthY", "m"), ("HeightZ", "m")]);
    for (i, e) in ["Front", "Rear"].iter().enumerate() {
        run(416 + 32 * i, &format!("Tire{e}."), "Tyres",
            &[("MaxSlipAngle", "degrees"), ("MaxLoad", ""), ("ForceScale", ""), ("StaticFriction", "grip"), ("DynamicFriction", "grip when sliding")]);
    }
    for (i, e) in ["Front", "Rear"].iter().enumerate() {
        run(560 + 32 * i, &format!("Susp{e}."), "Suspension",
            &[("Progression", ""), ("Stiffness", ""), ("DampingRebound", ""), ("DampingCompression", ""), ("SwayBar", ""), ("BumpStopUp", "m"),
              ("BumpStopDown", "m"), ("MaxRenderingCompression", "m, the wheel drawn")]);
    }
    run(624, "", "Gearbox",
        &[("ShiftUpPoint", "part of the red line"), ("ShiftDownRPM", ""), ("FinalDriveFront", ""), ("FinalDriveRear", ""),
          ("TorqueSplit", "rear's share: 1 rear drive, 0 front, between: four wheel"), ("ClutchStiffness", ""), ("NumGears", "1..6"), ("ShiftSpeed", "")]);
    let numbers = ["0", "1", "2", "3", "4", "5", "6", "7", "8"];
    run(656, "Gear", "Gearbox", &["Reverse", "Neutral", "1", "2", "3", "4", "5", "6"].map(|g| (g, "ratio")));
    run(688, "", "Engine", &[("IdleRPM", ""), ("RedLineRPM", ""), ("MaxRPM", "the limiter starts 100 below"), ("MomentOfInertia", "")]);
    run(704, "Torque", "Engine", &numbers.map(|n| (n, "torque curve, idle to max RPM evenly")));
    run(740, "EngineBraking", "Engine", &["0", "1", "2"].map(|n| (n, "")));
    run(752, "", "Aero", &["Drag", "FrontDownforce", "RearDownforce", "AutoBalanceDownforce"].map(|n| (n, "")));
    run(768, "", "Control",
        &[("Steering", ""), ("Brake", ""), ("EBrake", "hand brake"), ("BrakeBias", "front's share"), ("YawControl", ""), ("YawControlNFS", ""),
          ("MaxZMomentAcc", ""), ("MaxZMomentAccExtreme", ""), ("SpeedLimiter", "top speed, mph")]);
    out
}

fn limits(name: &str) -> (f64, f64) {
    let (head, end) = name.split_once('.').unwrap_or((name, ""));
    match name {
        "HighPerformance" | "Drag" | "TorqueSplit" | "BrakeBias" => (0.0, 1.0),
        "CarClass" => (0.0, 9.0),
        "Mass" => (0.05, 60.0),
        "NumGears" => (1.0, 6.0),
        "GearReverse" => (-100.0, -0.01),
        "IdleRPM" => (50.0, 50000.0),
        "RedLineRPM" | "MaxRPM" => (100.0, 50000.0),
        "SpeedLimiter" => (0.0, 2000.0),
        "LengthX" | "WidthY" | "HeightZ" => (0.2, 40.0),
        "FinalDriveFront" | "FinalDriveRear" => (0.01, 100.0),
        "ClutchStiffness" | "MomentOfInertia" | "ShiftSpeed" => (1e-7, 1e6),
        _ if head.starts_with("Wheel") && (end == "Radius" || end == "Width") => (0.02, 5.0),
        _ if head.starts_with("Wheel") && end.len() == 1 => (-40.0, 40.0),
        _ if ["MaxSlipAngle", "MaxLoad", "ForceScale", "Stiffness"].contains(&end) => (1e-6, 1e6),
        _ => (-1e6, 1e6),
    }
}

/// The groups, in order.
pub fn groups() -> Vec<&'static str> {
    let mut out: Vec<&str> = FIELDS.iter().map(|f| f.group).collect();
    out.dedup();
    out
}
pub fn field(name: &str) -> Option<&'static Field> {
    BY_NAME.get(name).map(|i| &FIELDS[*i])
}

/// A record's numbers, in the order of FIELDS.
#[derive(Clone, Debug, PartialEq)]
pub struct Values(pub Vec<f64>);
impl Values {
    pub fn read(rec: &[u8]) -> Values {
        Values(FIELDS.iter().map(|f| match f.kind {
            Kind::Byte => rec[f.at] as i8 as f64,
            Kind::Int => i32_at(rec, f.at) as f64,
            Kind::Float => format!("{:.7}", f32_at(rec, f.at) as f64).parse().unwrap(),
        }).collect())
    }
    /// (The name of one of the fields.)
    pub fn get(&self, name: &str) -> f64 {
        self.0[BY_NAME[name]]
    }
    pub fn text(&self, name: &str) -> String {
        shown(field(name).unwrap(), self.get(name))
    }
}
/// A field's number as text.
pub fn shown(f: &Field, v: f64) -> String {
    if f.kind == Kind::Float { repr(v) } else { format!("{v}") }
}

fn number(name: &str, text: &str) -> Res<f64> {
    let cut = || text.chars().take(20).collect::<String>();
    text.trim().parse().map_err(|_| fault!("%s: a number is needed, not %s", name, cut()))
}

/// Refuses the first number the game cannot use; `new`: the whole record's with them put in, for the ones that go together.
pub fn check(values: &[(String, f64)], new: Option<&Values>) -> Res<()> {
    for (name, v) in values {
        let f = field(name).ok_or_else(|| fault!("no field %s", name))?;
        let (lo, hi) = f.limits;
        if !(*v >= lo && *v <= hi) {
            if name == "Mass" {
                bail!("Mass: from %g to %g tonnes (1.35 is a car of 1350 kg)", lo, hi);
            }
            bail!("%s: from %g to %g", name, lo, hi);
        }
    }
    let Some(new) = new else { return Ok(()) };
    if values.iter().any(|(k, _)| k.starts_with("Gear") || k == "NumGears") {
        let n = new.get("NumGears") as i32;
        if let Some(g) = (1..=n).find(|g| !(0.01..=100.0).contains(&new.get(&format!("Gear{g}")))) {
            bail!("Gear%d: from %g to %g (the car has %d gears)", g, 0.01, 100.0, n);
        }
    }
    let rpm = ["IdleRPM", "RedLineRPM", "MaxRPM"];
    let [idle, red, most] = rpm.map(|n| new.get(n));
    if values.iter().any(|(k, _)| rpm.contains(&&k[..])) && !(idle < red && red <= most) {
        bail!("IdleRPM, RedLineRPM and MaxRPM: each larger than the one before");
    }
    Ok(())
}

/// What the inertia is made from, and where it is in the record (its diagonal).
pub const BODY: [&str; 4] = ["Mass", "LengthX", "WidthY", "HeightZ"];
pub const INERTIA: [usize; 3] = [496, 496 + 20, 496 + 40];

/// The record with these numbers put in; the inertia made again if the mass or the size changed. Refused when the game could
/// not drive with them.
pub fn write_values(rec: &[u8], values: &[(String, f64)]) -> Res<Vec<u8>> {
    check(values, None)?;
    let (mut b, old) = (rec.to_vec(), Values::read(rec));
    for (name, v) in values {
        let f = field(name).unwrap();
        match f.kind {
            Kind::Byte => b[f.at] = *v as i8 as u8,
            Kind::Int => put_u32(&mut b, f.at, *v as i32 as u32),
            Kind::Float => put_f32(&mut b, f.at, *v as f32),
        }
    }
    let new = Values::read(&b);
    check(values, Some(&new))?;
    if BODY.iter().any(|k| (new.get(k) - old.get(k)).abs() > 1e-9) {
        let [m, x, y, z] = BODY.map(|k| new.get(k));
        let i = [m * (y * y + z * z) / 12.0, m * (x * x + z * z) / 12.0, 2.0 * m * (x * x + y * y) / 12.0];
        INERTIA.iter().zip(i).for_each(|(at, v)| put_f32(&mut b, *at, v as f32));
    }
    Ok(b)
}

pub fn records(buf: &[u8]) -> Res<Vec<CarType>> {
    let mut out = car::records(buf)?;
    out.retain(|r| !r.name().is_empty());
    Ok(out)
}

/// {car: {group: {field: value}}} for the cars (by their names in capitals; none: all).
pub fn export_json(buf: &[u8], cars: Option<&[String]>) -> Res<(Vec<u8>, usize)> {
    let mut out = serde_json::Map::new();
    for r in records(buf)?.iter().filter(|r| cars.is_none_or(|c| c.contains(&r.name().to_uppercase()))) {
        let (v, mut groups) = (Values::read(&r.raw), serde_json::Map::new());
        for (f, v) in FIELDS.iter().zip(&v.0) {
            let v = if f.kind == Kind::Float { serde_json::json!(v) } else { serde_json::json!(*v as i64) };
            groups.entry(f.group).or_insert_with(|| serde_json::json!({}))[&f.name] = v;
        }
        out.insert(r.name(), groups.into());
    }
    let n = out.len();
    Ok((crate::history::json_text(&out), n))
}

/// Numbers to put in, as they were typed or read: a car type's name, then fields and values.
pub type Changes = Vec<(String, Vec<(String, String)>)>;

/// A file export_json made, changed by hand (the groups may be left out).
pub fn read_json(b: &[u8]) -> Res<Changes> {
    use serde_json::Value;
    let v: Value = serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b)).map_err(|e| fault!("%s", e.to_string()))?;
    let Value::Object(cars) = v else { bail!("the file is not a table of cars") };
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let one = |(car, v): (String, Value)| {
        let mut out = Vec::new();
        for (k, v) in v.as_object().into_iter().flatten() {
            match v {
                Value::Object(g) => out.extend(g.iter().map(|(k, v)| (k.clone(), text(v)))),
                v => out.push((k.clone(), text(v))),
            }
        }
        (car, out)
    };
    Ok(cars.into_iter().map(one).collect())
}

/// GLOBALB with the changes put in, and what changed; a car with a number the game cannot use is left as it was and said (a
/// line that is bad).
pub fn apply(buf: &[u8], changes: &Changes) -> Res<(Vec<u8>, Vec<Line>)> {
    let (mut b, mut lines, recs) = (buf.to_vec(), Vec::new(), records(buf)?);
    for (car, fields) in changes {
        let Some(r) = recs.iter().rfind(|r| r.name().eq_ignore_ascii_case(car)) else {
            lines.push(line!("%s: no such car type, skipped", car).bad());
            continue;
        };
        let old = Values::read(&r.raw);
        let (known, strange): (Vec<_>, Vec<_>) = fields.iter().partition(|(k, _)| field(k).is_some());
        lines.extend(strange.iter().map(|(k, _)| line!("%s: no field %s, skipped", car, k).bad()));
        let put = || -> Res<Option<(Vec<u8>, Vec<Line>)>> {
            let new = known.iter().map(|(k, t)| Ok((k.clone(), number(k, t)?))).collect::<Res<Vec<_>>>()?;
            if new.iter().any(|(k, v)| *v != old.get(k)) {
                check(&new, None)?;
            }
            let (mut diff, mut said) = (Vec::new(), Vec::new());
            for ((k, v), (_, text)) in new.into_iter().zip(&known) {
                if (v - old.get(&k)).abs() > 1e-6 {
                    said.push(line!("%s.%s: %s -> %s", r.name(), &k, old.text(&k), text));
                    diff.push((k, v));
                }
            }
            if diff.is_empty() { Ok(None) } else { Ok(Some((write_values(&r.raw, &diff)?, said))) }
        };
        match put() {
            Ok(Some((raw, said))) => {
                let raw = r.pack(&raw);
                b[r.at..r.at + raw.len()].copy_from_slice(&raw);
                lines.extend(said);
            }
            Ok(None) => {}
            Err(e) => lines.push(line!("%s: left as it was: %s", r.name(), e).bad()),
        }
    }
    Ok((b, lines))
}
