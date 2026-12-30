//! A car put together as the game draws it, and the car type records it is put together from.
//!
//! The parts of GEOMETRY.geo are in two kinds of space. The bodies, the mirrors and the plates are in the car's own space
//! and draw where they are. The tyres and the brakes are made round their own middle and are placed at the car type's four
//! wheels (CarTypeInfo.Wheels in GLOBALB's 0x34600 records): the left tyres are the right ones turned round, the left brakes
//! are the right ones mirrored in y, and a rear with no solid of its own draws the front's. The wipers and the wheel blur
//! only draw while they run, and the scuffs are damage, so the whole car leaves them out.
//!
//! A skin n puts <CAR>_SKINn in the place of <CAR>_SKIN1 (bodies A and B, the mirrors) and <CAR>_SKINnB in that of
//! <CAR>_SKIN1B (bodies C and D, which have SKIN1 renamed to SKIN1B). See docs car-render-info.md and car-type-info.md.

use crate::Res;
use crate::chunk::*;
use crate::geometry::{Geometry, Solid};
use crate::obj::Object;
use crate::vec3::Matrix;

const CAR_TYPES: u32 = 0x00034600;
pub const TYPE_SIZE: usize = 1376;
pub const LODS: &str = "ABCD";
/// Wheels[i] of CarTypeInfo: front left, front right, rear right, rear left (the y of 0 and 3 is positive, y is left).
pub const WHEEL_NAMES: [&str; 4] = ["FL", "FR", "RR", "RL"];

// The prototype of 7 March 2002 (A0.98) keeps 1408-byte records, its own program's .mdebug says how
// (CarTypeInfo:Tt1852=s1408): PrettyName (32) after BaseModelName, HighPerformance, NumAvailableSkins and CarClass as ints,
// no ConvertableFlag and padding, CarHudInfo of 80 bytes (retail 64), no BeACopLockStatus, AvailableSkins of 16, no
// DefaultSkinNumber. Everything from DriverRenderingOffset to the end of CameraInfo is the same bytes 32 further on (the
// Corvette's wheels, body, gearbox and engine read alike in both). So a prototype record is read in the retail record's
// shape (raw) and written back into its own (own), the bytes with no place in the retail one kept as they were.
const ALPHA_SIZE: usize = 1408;
/// Retail offset, prototype offset, bytes.
const ALPHA_SPANS: [(usize, usize, usize); 11] = [
    (0, 0, 64), (64, 96, 128), (192, 224, 16), (208, 240, 16), (224, 256, 4), (240, 272, 1008), (1312, 1360, 20), (1332, 1380, 4),
    (1336, 1384, 4), (1340, 1388, 4), (1348, 1392, 10),
];
/// Retail int8 <- prototype int32.
const ALPHA_BYTES: [(usize, usize); 3] = [(228, 260), (229, 264), (230, 268)];

fn alpha_to_retail(own: &[u8]) -> Vec<u8> {
    let mut raw = vec![0; TYPE_SIZE];
    ALPHA_SPANS.iter().for_each(|&(r, a, n)| raw[r..r + n].copy_from_slice(&own[a..a + n]));
    ALPHA_BYTES.iter().for_each(|&(r, a)| raw[r] = i32_at(own, a).clamp(-128, 127) as i8 as u8);
    raw[1344..1348].copy_from_slice(&own[1388..1392]); // BeACopLockStatus: the prototype has one lock status
    raw
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarType {
    /// The record's offset in GLOBALB.
    pub at: usize,
    /// In the retail record's shape (a prototype's made so).
    pub raw: Vec<u8>,
    /// A prototype's record as GLOBALB has it.
    pub own: Option<Vec<u8>>,
}
impl CarType {
    /// A changed raw (retail shape) as the bytes to put at `at` in GLOBALB.
    pub fn pack(&self, raw: &[u8]) -> Vec<u8> {
        let Some(own) = &self.own else { return raw.to_vec() };
        let mut out = own.clone();
        ALPHA_SPANS.iter().for_each(|&(r, a, n)| out[a..a + n].copy_from_slice(&raw[r..r + n]));
        ALPHA_BYTES.iter().for_each(|&(r, a)| put_u32(&mut out, a, raw[r] as i8 as i32 as u32));
        out
    }
    pub fn name(&self) -> String {
        name_at(&self.raw, 0, 32)
    }
    pub fn base_model(&self) -> String {
        name_at(&self.raw, 32, 32)
    }
    /// The prototype's name for the menus.
    pub fn pretty_name(&self) -> String {
        self.own.as_ref().map_or(String::new(), |o| name_at(o, 64, 32))
    }
    /// The number of its type, by which the program's tables know it.
    pub fn number(&self) -> i32 {
        i32_at(&self.raw, 1332)
    }
    pub fn available_skins(&self) -> Vec<i8> {
        let n = (self.raw[229] as i8).clamp(0, 10) as usize;
        self.raw[1348..1348 + n].iter().map(|b| *b as i8).collect()
    }
    pub fn default_skin(&self) -> i32 {
        i32_at(&self.raw, 1364)
    }
    /// UsageType 2 (0 racing, 1 cop): the car has no level D and no small skins.
    pub fn traffic(&self) -> bool {
        i32_at(&self.raw, 1336) == 2
    }
    /// x, y, z, radius and width of FL, FR, RR, RL.
    pub fn wheels(&self) -> [[f64; 5]; 4] {
        std::array::from_fn(|i| std::array::from_fn(|k| f32_at(&self.raw, 288 + 32 * i + 4 * k) as f64))
    }
}

/// GLOBALB's car type records (the packer's filler in front of them is skipped).
pub fn records(buf: &[u8]) -> Res<Vec<CarType>> {
    let Some(c) = all_chunks(buf)?.into_iter().find(|c| c.id == CAR_TYPES) else { return Ok(Vec::new()) };
    let (mut p, end) = (c.body(), c.end());
    while p < end && buf[p] == FILLER && p & 15 != 0 {
        p += 1;
    }
    // the prototype's: its first record's geometry path is at 96 (after PrettyName), the retail's at 64
    let path = |at: usize| buf.get(p + at..p + at + 5).is_some_and(|b| b.eq_ignore_ascii_case(b"CARS\\"));
    let alpha = path(96) && !path(64);
    let size = if alpha { ALPHA_SIZE } else { TYPE_SIZE };
    let one = |(i, b): (usize, &[u8])| CarType {
        at: p + i * size,
        raw: if alpha { alpha_to_retail(b) } else { b.to_vec() },
        own: alpha.then(|| b.to_vec()),
    };
    Ok(buf[p..end].chunks_exact(size).enumerate().map(one).collect())
}

/// The record whose geometry is CARS\<car>: the one named so, else the first whose base model is the car.
pub fn car_type<'a>(records: &'a [CarType], car: &str) -> Option<&'a CarType> {
    let is = |s: String| s.eq_ignore_ascii_case(car);
    records.iter().find(|r| is(r.name())).or_else(|| records.iter().find(|r| is(r.base_model())))
}

/// The records that show the model CARS\<car>: the car type of it and its HP version. By the model, not by the name:
/// SPIDERHP is no version of the SPIDER, its model is the CHALLENGE.
pub fn types_of<'a>(records: &'a [CarType], car: &str) -> Vec<&'a CarType> {
    let by = |f: fn(&CarType) -> String| records.iter().filter(|r| f(r).eq_ignore_ascii_case(car)).collect::<Vec<_>>();
    let mut found = by(CarType::base_model);
    if found.is_empty() {
        found = by(CarType::name);
    }
    found.sort_by_key(|r| !r.name().eq_ignore_ascii_case(car));
    found
}

// ---- the placed parts --------------------------------------------------------------------------------------------------------

pub struct Placed<'a> {
    /// Its name in the whole car's OBJ.
    pub label: String,
    pub solid: &'a Solid,
    pub matrix: Matrix,
    /// The matrix flips the winding.
    pub mirrored: bool,
    /// Drawn with <CAR>_SKINnB: the game renames the solid's SKIN1 to SKIN1B.
    pub small_skin: bool,
}
impl<'a> Placed<'a> {
    pub fn object(&self) -> Object<'a> {
        Object { name: self.label.clone(), solid: self.solid, matrix: Some(self.matrix), mirrored: self.mirrored }
    }
}

/// The car as it stands: the body at `lod`, mirrors and plates, four tyres and four brakes.
///
/// as_drawn: as a race draws that level (CarRenderInfo): from the third body on the small skin and no mirrors or brakes, at
/// the last one the body alone. Traffic has its three bodies at the game's levels A A B C and one skin.
pub fn assemble<'a>(geo: &'a Geometry, car: &str, ctype: Option<&CarType>, lod: char, as_drawn: bool) -> Vec<Placed<'a>> {
    let car = car.to_uppercase();
    let solid = |name: &str| geo.solids().iter().find(|s| s.full_name() == name || s.name() == name);
    let at = |lod: char| LODS.find(lod).unwrap_or(0);
    // a part with fewer levels than the body: falling back towards A
    let levels = |lod: char| LODS[..=at(lod)].chars().rev().collect::<Vec<_>>();
    let nearest = |base: &str, lod: char| levels(lod).into_iter().find_map(|l| solid(&format!("{base}_{l}")).map(|s| (s, l)));
    let still = |s: &'a Solid, small: bool| Placed { label: s.full_name(), solid: s, matrix: Matrix::ONE, mirrored: false, small_skin: small };
    let (mut out, mut lod, mut level) = (Vec::new(), lod, 0);
    if let Some((body, l)) = nearest(&car, lod) {
        let mut small = false;
        if as_drawn {
            lod = l; // the level shown, where the car has fewer
            let traffic = ctype.is_some_and(CarType::traffic);
            level = at(lod) + (traffic && lod != 'A') as usize; // the game's body level, 0 to 3
            small = level >= 2 && !traffic;
        }
        out.push(still(body, small));
    }
    let mut ends = Vec::new();
    if level < 2 {
        ends.extend(["SIDE_MIRROR_LEFT", "SIDE_MIRROR_RIGHT"]);
    }
    if level < 3 {
        ends.extend(["LICENSE_PLATE_FRONT", "LICENSE_PLATE_REAR"]);
    }
    out.extend(ends.iter().filter_map(|e| solid(&format!("{car}_{e}"))).map(|s| still(s, false)));
    let Some(ctype) = ctype.filter(|_| level < 3) else { return out };
    let tire_lod = if "ABC".contains(lod) { lod } else { 'C' };
    for (i, [x, y, z, ..]) in ctype.wheels().into_iter().enumerate() {
        let (front, left) = (i < 2, i == 0 || i == 3);
        let end = if front { "FRONT" } else { "REAR" };
        let mut tire = nearest(&format!("{car}_TIRE_{end}"), tire_lod).or_else(|| nearest(&format!("{car}_TIRE_FRONT"), tire_lod)).map(|t| t.0);
        if as_drawn && !front && solid(&format!("{car}_TIRE_REAR_{tire_lod}")).is_none() {
            // a rear tyre with no solid at this level is the front one of the same level
            tire = solid(&format!("{car}_TIRE_FRONT_{tire_lod}")).or(tire);
        }
        let brake = solid(&format!("{car}_BRAKE_{end}")).or_else(|| solid(&format!("{car}_BRAKE_FRONT"))).filter(|_| level < 2);
        let mut put = |kind: &str, s: Option<&'a Solid>, sx: f64, sy: f64, mirrored: bool| {
            if let Some(s) = s {
                let matrix = Matrix { rows: [[sx, 0.0, 0.0], [0.0, sy, 0.0], [0.0, 0.0, 1.0]], at: [x, y, z] };
                out.push(Placed { label: format!("{kind}_{}__{}", WHEEL_NAMES[i], s.full_name()), solid: s, matrix, mirrored, small_skin: false });
            }
        };
        // the left tyres are the right tyres turned round, the left brakes the right ones mirrored in y
        let side = if left { -1.0 } else { 1.0 };
        put("WHEEL", tire, side, side, false);
        put("BRAKE", brake, 1.0, side, left);
    }
    out
}

// ---- skins -------------------------------------------------------------------------------------------------------------------

/// The skin numbers whose <CAR>_SKINn picture is among the names, in order.
pub fn skins<'a>(car: &str, names: impl IntoIterator<Item = &'a String>) -> Vec<i32> {
    let head = format!("{}_SKIN", car.to_uppercase());
    let mut out: Vec<i32> = names.into_iter().filter_map(|n| n.to_uppercase().strip_prefix(&head)?.parse::<u16>().ok()).map(i32::from).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The texture a skin draws in the place of `label`; small: on a solid whose SKIN1 the game renames to SKIN1B.
pub fn skin_label(label: &str, car: &str, skin: i32, small: bool) -> String {
    let (car, up) = (car.to_uppercase(), label.to_uppercase());
    let (first, first_small) = (format!("{car}_SKIN1"), format!("{car}_SKIN1B"));
    let small = up == first_small || small && up == first;
    match skin {
        _ if !small && up != first => label.into(),
        0 | 1 if small => first_small,
        0 | 1 => label.into(),
        n => format!("{car}_SKIN{n}{}", if small { "B" } else { "" }),
    }
}
