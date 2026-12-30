//! The game's own look for the 3D views (Settings > Graphics > Advanced): what the car select screen draws a car with, read
//! from the game's files and from the retail code (SLUS_203.62).
//!
//! - The light materials (CARSKIN, CHROME, WINDOWS ...): GLOBAL/GLOBALB.BUN, chunk 0x3401e, a header {pad, pad, version 1,
//!   count} and then eLightMaterial records of 320 bytes from +16 of the payload's 16-aligned start: +8 the name hash, +12 the
//!   name, +32 the frontend's eLightMaterialData (20 floats), +112 the race's. eLightMaterial::BuildDmaData (0x116828) packs
//!   each into the four quads VU1's lighter reads; that packing is done here the same way. A strip names its material by its
//!   entry's byte 0x1f, an index into its solid's table; none or not found: the default, as LoaderLightList takes it.
//! - The paint: a car's body strips name CARSKIN, which CarRenderInfo's constructor (0x11ed20, 0x11f05c) replaces with the
//!   material of the car's skin: SkinInfo (GLOBALB chunk 0x34601; 64-byte records {CarType, SkinNumber, PrettyName[32],
//!   PaintType, LightMaterialNameHash, ColourSwatchHash, ...}), found by GetSkinInfo (0x188180; none: the table's first).
//! - The lights: SetSelectCarLighting (0x1157c0), with the numbers of the game's static initializer (0x117098): three lights
//!   and an ambient in the view's own space, so they turn with the camera.
//! - The reflection: CARSELECTENVMAP (FRONTEND/FRONTB.BUN) as a sphere map (vuiSphericalEnvMapper) added as Cs As + Cd.

use crate::assets::GLOBALB;
use crate::chunk::{all_chunks, f32_at, i32_at, name_at, u32_at, Chunk};
use crate::history::under;
use crate::pic::Pic;
use crate::{Res, car, extra, restore, stage, tex};
use rustc_hash::FxHashMap;
use std::path::Path;
use std::sync::Arc;

const MATERIALS: u32 = 0x3401E;
const SKIN_INFO: u32 = 0x34601;
const DEFAULT: u32 = 0x2C420D64;
const CARSKIN: u32 = 0xD6D6080A;
const RECORD: usize = 320;

/// The car select screen's lights: r, g, b of 255 and the way to each in the view's space (x right, y down, z ahead).
pub const LIGHTS: [([f32; 3], [f64; 3]); 3] =
    [([80.0; 3], [6.82, -6.1, -8.56]), ([64.0; 3], [-5.0, -1.0, 0.0]), ([128.0, 128.0, 180.0], [1.28, -1.17, 1.28])];
/// The ambient, with its alpha.
pub const AMBIENT: [f32; 4] = [32.0, 32.0, 32.0, 128.0];

const SPEC_MIN: f64 = 0.1; // BuildDmaData's third word (gp-32656)
const CBV_SCALE: f64 = 1.0 / 255.0; // its fourth: CBVMix times this (gp-32652)
const ONE_BITS: f64 = 1065353216.0; // the bits of 1.0 as a number

/// The 16 floats BuildDmaData makes of an eLightMaterialData: m0 (specular power, its magic, the floor, CBVMix), diffuse
/// (rgb, the reflection's base), specular (rgb, the reflection's slope), gloss (power, magic, alpha min, alpha range).
fn quads(d: [f64; 20]) -> [f32; 16] {
    let magic = |power: f64, top: f64| {
        let (power, top) = (power as f32 as f64, top as f32);
        if top == 0.0 { (0.0, 0.0) } else { (power, (top.to_bits() as i32 as f64 - power * ONE_BITS) as f32 as f64) }
    };
    let spec = magic(d[0] * d[2], d[1] * d[3]);
    let gloss = magic(d[12] * d[14], d[13] * d[15]);
    let half = (d[11] - d[7]) * 0.5;
    [spec.0, spec.1, SPEC_MIN, d[18] * CBV_SCALE, d[4], d[5], d[6], (d[7] + half) * 128.0, d[8], d[9], d[10], half * -128.0,
     gloss.0, gloss.1, d[16], d[17] - d[16]].map(|x| x as f32)
}

fn each_leaf(buf: &[u8], list: Vec<Chunk>, f: &mut dyn FnMut(&Chunk)) -> Res<()> {
    for c in list {
        if c.id & 0x8000_0000 != 0 { each_leaf(buf, c.inside(buf)?, f)? } else { f(&c) }
    }
    Ok(())
}

/// What the views read of a game.
#[derive(Default)]
pub struct Look {
    materials: FxHashMap<u32, (String, [f32; 16])>,
    skins: FxHashMap<(i32, i32), u32>,
    types: Vec<car::CarType>,
    first_skin: Option<u32>,
    /// The showroom's reflection.
    pub reflection: Option<Arc<Pic>>,
}
impl Look {
    /// What does not read is not there: the views then keep the tool's own light.
    pub fn read(data: &Path) -> Look {
        let mut out = Look::default();
        if let Ok(b) = stage::read(&under(data, GLOBALB)) {
            let _ = out.tables(&b);
            for c in &extra::of(data).colours {
                for t in car::types_of(&out.types, &c.model) {
                    out.skins.entry((t.number(), c.number)).or_insert(c.light);
                }
            }
        }
        out.reflection = stage::read(&under(data, restore::FRONTB)).ok().and_then(|b| {
            let t = tex::read_textures(&b).into_iter().find(|t| t.name.eq_ignore_ascii_case("CARSELECTENVMAP"))?;
            tex::decode(&t, &b).map(Arc::new)
        });
        out
    }
    fn tables(&mut self, b: &[u8]) -> Res<()> {
        let list = all_chunks(b)?;
        self.types = car::records(b)?;
        each_leaf(b, list, &mut |c| match c.id {
            MATERIALS => {
                let start = c.body().next_multiple_of(16);
                if start + 16 > c.end() || u32_at(b, start + 8) != 1 {
                    return;
                }
                for i in 0..u32_at(b, start + 12) as usize {
                    let r = start + 16 + RECORD * i;
                    if r + RECORD > c.end() {
                        break;
                    }
                    let data = quads(std::array::from_fn(|k| f32_at(b, r + 32 + 4 * k) as f64));
                    self.materials.insert(u32_at(b, r + 8), (name_at(b, r + 12, 20), data));
                }
            }
            SKIN_INFO => {
                for r in (c.body()..c.end().saturating_sub(63)).step_by(64) {
                    let h = u32_at(b, r + 44);
                    self.skins.entry((i32_at(b, r), i32_at(b, r + 4))).or_insert(h);
                    self.first_skin.get_or_insert(h);
                }
            }
            _ => {}
        })
    }
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }
    /// The four quads of each material of a scene; `paint`: whose skin CARSKIN takes.
    pub fn table(&self, materials: &[Option<u32>], paint: Option<&(String, i32)>) -> Vec<[f32; 16]> {
        let skin = paint.map(|(car, skin)| {
            // (a colour of its NFS Edition is that type's)
            let number = if *skin == 0 { 1 } else { *skin };
            car::types_of(&self.types, car).iter().find_map(|t| self.skins.get(&(t.number(), number))).copied().or(self.first_skin)
        });
        let of = |h: Option<u32>| {
            let h = if h == Some(CARSKIN) { skin.flatten().filter(|h| *h != 0).or(h) } else { h };
            h.and_then(|h| self.materials.get(&h)).or_else(|| self.materials.get(&DEFAULT)).map(|m| m.1).unwrap_or_default()
        };
        materials.iter().map(|h| of(*h)).collect()
    }
}
