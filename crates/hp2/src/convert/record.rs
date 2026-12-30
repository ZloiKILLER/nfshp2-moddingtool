//! What a conversion changes in GLOBALB: the car types' records (wheels, physics, engine sound), the car select's colours, the
//! number plate's picture.

use rustc_hash::FxHashMap;

use super::menus::title;
use super::{Options, Out};
use crate::assets::GLOBALB;
use crate::chunk::{i32_at, put_u32, u32_at};
use crate::donor::{self, Car};
use crate::physics::{self, Changes, Values};
use crate::vec3::V3;
use crate::{Line, Res, car, colour, line, num, restore, tex, u1engine};

/// The physics the donor's own takes the place of (physics::FIELDS' groups).
const GROUPS: [&str; 7] = ["Body", "Tyres", "Suspension", "Gearbox", "Engine", "Aero", "Control"];
/// The wheels in the order of a record.
const WHEELS: [&str; 4] = ["FL", "FR", "RR", "RL"];

/// Where the donor's wheels are, as Underground's record of it has them.
pub struct Wheels {
    /// x, y, z, radius, width.
    pub at: [[f64; 5]; 4],
    /// Their outer faces' y.
    pub faces: [f64; 4],
    /// How wide HP2's tyre models of the front and the rear are drawn; none: the car keeps its own tyres.
    pub drawn: Option<[f64; 2]>,
}

/// The wheels moved to the donor's (in its real size), or the game's own put back, and the donor's physics.
pub fn wheels_and_physics(out: &mut Out, car: &str, name: &str, donor: &Car, opts: &Options, w: &Wheels, log: &mut dyn FnMut(Line)) -> Res<()> {
    let mut buf = out.now(GLOBALB)?;
    out.add(restore::namesake_back(out.data, car, &mut buf, log)?);
    let was = restore::source(&out.path(GLOBALB))?;
    if opts.fit {
        let mut n = 0;
        for r in car::types_of(&physics::records(&was)?, car) {
            let own = physics::FIELDS.iter().zip(Values::read(&r.raw).0).filter(|(f, _)| {
                f.name.starts_with("Wheel") && ["X", "Y", "Z", "Radius", "Width", "DrawY"].contains(&f.name.rsplit('.').next().unwrap())
            });
            let own = own.map(|(f, v)| (f.name.clone(), crate::line::repr(v))).collect();
            let (new, lines) = physics::apply(&buf, &vec![(r.name(), own)])?;
            (buf, n) = (new, n + lines.len());
        }
        if n > 0 {
            log(line!("%s: the wheels back to the game's own (%d values)", name, n));
        }
        if opts.physics {
            log(line!("physics: only with the original size, not taken"));
        }
        out.put(GLOBALB, buf);
        return Ok(());
    }
    let mut new: Vec<(String, f64)> = Vec::new();
    for (i, (wheel, at)) in WHEELS.iter().zip(&w.at).enumerate() {
        new.extend(["X", "Y", "Z", "Radius", "Width"].iter().zip(at).map(|(f, v)| (format!("Wheel{wheel}.{f}"), *v)));
        if let Some(drawn) = w.drawn {
            // HP2 moves the drawn wheel (and brake) sideways by DrawY: the tyre's outer face to Underground's
            let half = drawn[(i > 1) as usize] / 2.0;
            new.push((format!("Wheel{wheel}.DrawY"), at[1].signum() * (w.faces[i].abs() - half) - at[1]));
        }
    }
    if opts.physics {
        match donor::car_physics(&donor.root, &donor.name) {
            None => log(line!("physics: %s has no car record, %s's stays", &donor.name, car)),
            Some(theirs) => {
                // every value as Underground's stock car record has it: the two games' records read the same
                let taken = |n: &String| physics::field(n).is_some_and(|f| GROUPS.contains(&f.group));
                let theirs: Vec<(String, f64)> = physics::FIELDS.iter().filter(|f| taken(&f.name))
                    .filter_map(|f| theirs.iter().find(|t| t.0 == f.name).cloned()).collect();
                let of = |n: &str| theirs.iter().find(|t| t.0 == n).map_or(0.0, |t| t.1);
                let split = of("TorqueSplit");
                let drive = if split > 0.99 { "rear drive" } else if split < 0.01 { "front drive" } else { "four-wheel drive" };
                let peak = (0..9).map(|i| of(&format!("Torque{i}"))).fold(f64::MIN, f64::max);
                let limit = match of("SpeedLimiter") {
                    0.0 => line!("no speed limiter"),
                    mph => line!("speed limiter %.0f mph", mph),
                };
                log(line!("physics: %s's own, as U1 has it: tyres, mass, size, centre of gravity, suspension, gearbox (%s, %d gears), \
                           engine (%d-%d rpm, peak torque %.3f), drag and downforce, steering %.2f, brakes %.2f, %s",
                          &donor.name, line!(drive), of("NumGears"), of("IdleRPM"), of("MaxRPM"), peak, of("Steering"), of("Brake"), limit));
                new.extend(theirs);
            }
        }
    }
    // the HP version shows the same model: its wheels (and physics) go with it
    let group: Vec<String> = car::types_of(&physics::records(&buf)?, car).iter().map(|r| r.name()).collect();
    let new: Vec<(String, String)> = new.into_iter().map(|(n, v)| (n, crate::line::repr(v))).collect();
    let changes: Changes = group.iter().map(|g| (g.clone(), new.clone())).collect();
    let (buf, lines) = physics::apply(&buf, &changes)?;
    out.put(GLOBALB, buf);
    let with = if opts.physics { ", physics" } else { "" };
    log(line!("%s: %d values changed (the wheels moved to the donor's%s)", Line::joined(group.into_iter().map(Line::plain), " and "), lines.len(), with));
    Ok(())
}

/// The donor's number plate on the car's own plate picture (<CAR>_LICENSE_PLATE, 64x32).
pub fn plate(out: &mut Out, car: &str, donor: &Car, log: &mut dyn FnMut(Line)) -> Res<()> {
    let Some(pic) = donor.plate_picture() else { return Ok(()) };
    let mut buf = out.now(GLOBALB)?;
    let name = format!("{car}_LICENSE_PLATE");
    let Some(t) = tex::read_textures(&buf).into_iter().find(|t| t.name.eq_ignore_ascii_case(&name)).filter(|t| t.parent == 0) else {
        log(line!("plate: %s has no plate picture of its own, it stays", car));
        return Ok(());
    };
    let how = tex::encode_into(&mut buf, &t, &pic.scaled(t.width, t.height), false)?;
    out.put(GLOBALB, buf);
    log(line!("plate: %s's number plate on %s (%s)", &donor.name, t.name, how));
    Ok(())
}

// ---- the car select's colours ----------------------------------------------------------------------------------------------

/// CIE L*a*b* of an sRGB colour (0..1).
pub(crate) fn lab(rgb: V3) -> V3 {
    let c = rgb.map(|c| if c > 0.04045 { ((c + 0.055) / 1.055).powf(2.4) } else { c / 12.92 });
    let of = |m: V3, white: f64| {
        let x = (c[0] * m[0] + c[1] * m[1] + c[2] * m[2]) / white;
        if x > 0.008856 { x.cbrt() } else { 7.787 * x + 16.0 / 116.0 }
    };
    let (x, y, z) = (of([0.4124, 0.3576, 0.1805], 0.9505), of([0.2126, 0.7152, 0.0722], 1.0), of([0.0193, 0.1192, 0.9505], 1.089));
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// A colour of the car select: its name, what it shows, and the paint type, light material and picture a skin with it has.
struct Swatch {
    name: String,
    lab: V3,
    skin: [u32; 3],
}
/// The plain colour swatches (COLORSWATCH_<colour>: not a car's own NFS one, the cops', a stripe or the frame) that some skin
/// of the game uses: the colour the car select shows (its 16x16 picture's middle; most share BLACK's pixels with a palette of
/// their own), and the paint type and light material the game's skins with it have most.
fn swatches(b: &[u8]) -> Res<Vec<Swatch>> {
    // of each picture: the paint types and light materials, how many skins have them
    let mut used: FxHashMap<u32, Vec<([u32; 2], usize)>> = FxHashMap::default();
    for r in restore::skin_info(b)? {
        let [paint, light, picture] = [40, 44, 48].map(|k| u32_at(b, r + k));
        let all = used.entry(picture).or_default();
        match all.iter_mut().find(|u| u.0 == [paint, light]) {
            Some(u) => u.1 += 1,
            None => all.push(([paint, light], 1)),
        }
    }
    let ts = tex::read_textures(b);
    let mut out = Vec::new();
    for t in &ts {
        let up = t.name.to_uppercase();
        let (Some(name), Some(used)) = (up.strip_prefix("COLORSWATCH_"), used.get(&t.hash)) else { continue };
        if name.starts_with("NFS") || name == "COP" || name == "FRAME" || name.contains("STRIP") {
            continue;
        }
        let src = ts.iter().rfind(|s| s.hash == t.parent).unwrap_or(t);
        let Some(idx) = tex::indices(src, b, 0).filter(|_| src.parent == 0 && [4, 8].contains(&src.bpp)) else { continue };
        let pal = tex::palette(t, b);
        let middle = (4..12).flat_map(|y| (4..12).map(move |x| (x, y))).map(|(x, y)| idx[y * src.width + x] as usize);
        let colours: Vec<[u8; 4]> = middle.map(|i| *pal.get(i).unwrap_or(&pal[0])).collect();
        let c = std::array::from_fn(|k| colours.iter().map(|c| c[k] as f64).sum::<f64>() / colours.len() as f64 / 255.0);
        let most = used.iter().rev().max_by_key(|u| u.1).unwrap().0;
        out.push(Swatch { name: name.into(), lab: lab(c), skin: [most[0], most[1], t.hash] });
    }
    Ok(out)
}
/// A swatch's colour as a skin's name: DARKSILVER -> Dark Silver, PURPLESILVE -> Purple Silver.
fn colour_name(swatch: &str) -> String {
    let n = if swatch.ends_with("SILVE") { format!("{swatch}R") } else { swatch.to_string() };
    let first = ["DARK", "DEEP", "DULL", "LIGHT", "MID", "FOREST", "SKY", "TAN", "BLUE", "GREEN", "PURPLE"];
    match first.iter().find_map(|f| n.strip_prefix(f).filter(|r| !r.is_empty()).map(|r| (f, r))) {
        Some((f, r)) => format!("{} {}", title(f), title(r)),
        None => title(&n),
    }
}

/// The car select's colour swatches of the car type and its HP version matched to the paints its skins now have (skin k:
/// paints[k-1]): each skin takes the nearest plain swatch (lightness at half), the paint type and light material the game's
/// skins with that swatch have (the light material is how CARSKIN is lit), and the swatch's colour as its name.
pub fn colours(out: &mut Out, car: &str, paints: &[V3], log: &mut dyn FnMut(Line)) -> Res<()> {
    let was = out.now(GLOBALB)?;
    // (those added to the car were painted on its own body)
    let mut b = colour::without(&was, car)?;
    let gone = colour::added(&was)?.len() - colour::added(&b)?.len();
    if gone > 0 {
        log(line!("%s: %d added colours taken away", car, gone));
        out.put(GLOBALB, b.clone());
    }
    let all = swatches(&*restore::source(&out.path(GLOBALB))?)?;
    let mut skins: Vec<usize> = restore::skin_records(&b, car)?.into_values().collect();
    skins.sort();
    if all.is_empty() || skins.is_empty() {
        log(line!("swatches: no SkinInfo for %s, the car select's colours stay", car));
        return Ok(());
    }
    let mut done = Vec::new();
    for r in skins {
        let n = i32_at(&b, r + 4);
        let want = lab(paints[(n - 1).rem_euclid(paints.len() as i32) as usize]);
        // lightness counts half (as CIE94 has it): a dark orange is an orange, not a red
        let far = |s: &Swatch| {
            let d: V3 = std::array::from_fn(|k| (s.lab[k] - want[k]) * if k == 0 { 0.5 } else { 1.0 });
            num::sum(&d.map(|x| x * x))
        };
        let s = all.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
        s.skin.iter().enumerate().for_each(|(k, v)| put_u32(&mut b, r + 40 + 4 * k, *v));
        let name = colour_name(&s.name);
        b[r + 8..r + 40].fill(0);
        let cut = &name.as_bytes()[..name.len().min(31)];
        b[r + 8..r + 8 + cut.len()].copy_from_slice(cut);
        done.push(format!("{n} {name}"));
    }
    out.put(GLOBALB, b);
    log(line!("swatches: %s", done.join(", ")));
    Ok(())
}

// ---- the engine sound ------------------------------------------------------------------------------------------------------

/// The donor's engine sound for the car type and its HP version: a bank of their own (SOUND\U1E<car>.MSB/.MSH, listed in
/// index.txt) and the records' sound fields; the fit by the car's rpm as the conversion leaves it. The replaced car's own bank,
/// horn and levels are read from the game's original record.
pub fn engine(out: &mut Out, car: &str, donor: &Car, log: &mut dyn FnMut(Line)) -> Res<()> {
    let mut b = out.now(GLOBALB)?;
    let (now, was) = (car::records(&b)?, car::records(&*restore::source(&out.path(GLOBALB))?)?);
    let (Some(own), Some(first)) = (car::car_type(&now, car), car::car_type(&was, car)) else {
        log(line!("engine sound: no %s record, not taken", car));
        return Ok(());
    };
    let mut raw = own.raw.clone();
    raw[u1engine::FIELDS].copy_from_slice(&first.raw[u1engine::FIELDS]);
    let made = match u1engine::build(out.data, &raw, &donor.root, &donor.name, log) {
        Ok(Some(e)) => e,
        Ok(None) => return Ok(()),
        Err(e) => {
            log(line!("engine sound: not taken (%s)", e));
            return Ok(());
        }
    };
    let group = car::types_of(&now, car);
    for r in &group {
        let mut raw = r.raw.clone();
        made.fields.iter().for_each(|(at, v)| raw[*at..at + v.len()].copy_from_slice(v));
        let new = r.pack(&raw);
        b[r.at..r.at + new.len()].copy_from_slice(&new);
    }
    out.put(GLOBALB, b);
    let bank = &made.name;
    out.put(&format!("SOUND/{bank}.MSH"), made.msh);
    out.put(&format!("SOUND/{bank}.MSB"), made.msb);
    out.put(&format!("SOUND/{bank}.PIT"), made.pit); // the port's pitch (the PS2 never reads it)
    if let Some(i) = u1engine::index_lines(&out.now("index.txt")?, bank) {
        out.put("index.txt", i);
    }
    let names: Vec<String> = group.iter().map(|r| r.name()).collect();
    log(line!("engine sound: %s -> SOUND\\%s for %s", &donor.name, bank, Line::joined(names.into_iter().map(Line::plain), " and ")));
    Ok(())
}
