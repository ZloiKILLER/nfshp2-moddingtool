//! Car geometry: a GEOMETRY.geo's solids (eSolid with its strips), and the body's damage keys.

use std::borrow::Cow;
use std::sync::LazyLock;

use crate::chunk::*;
use crate::strip::{Strip, decode_strip};
use crate::{Res, bail, fault};

pub const SOLID_LIST: u32 = 0x80034000;
pub const SOLID_LIST_HEADER: u32 = 0x00034001;
pub const SOLID: u32 = 0x80034002;
pub const SOLID_HEADER: u32 = 0x00034003;
pub const STRIP_ENTRIES: u32 = 0x00034004;
pub const STRIP_DATA: u32 = 0x00034005;
pub const TEXTURE_TABLE: u32 = 0x00034006;
pub const LIGHT_MATERIALS: u32 = 0x0003401D;
pub const BODY_DAMAGE: u32 = 0x00034030;

/// A strip's 64 bytes in the solid's table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripEntry(pub [u8; 64]);

impl StripEntry {
    /// Its place in the solid's texture table.
    pub fn texture(&self) -> i32 {
        self.0[0] as i8 as i32
    }
    pub fn flags(&self) -> u16 {
        u16_at(&self.0, 0x0E)
    }
    pub fn group(&self) -> u8 {
        self.0[0x1C]
    }
    pub fn qwords(&self) -> usize {
        u16_at(&self.0, 0x0C) as usize
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Solid {
    /// The 192-byte eSolid.
    pub header: Vec<u8>,
    /// Name hashes of 0x34006 and of 0x3401d.
    pub textures: Vec<u32>,
    pub light_materials: Vec<u32>,
    pub entries: Vec<StripEntry>,
    pub strips: Vec<Strip>,
    /// The strips' packets as stored.
    pub packets: Vec<Vec<u8>>,
    /// Other leaves, in place.
    pub extra: Vec<(u32, Vec<u8>)>,
    /// The children's ids in file order.
    pub order: Vec<u32>,
    /// The two tables as stored; none: made from the hashes.
    pub raw_tex_table: Option<Vec<u8>>,
    pub raw_lm_table: Option<Vec<u8>>,
}

/// The endings a stored name can have lost: it stops at 23 characters.
static NAME_ENDS: LazyLock<Vec<String>> = LazyLock::new(|| {
    const WORDS: [&str; 24] = [
        "LEFT", "RIGHT", "FRONT", "REAR", "A", "B", "C", "D", "_A", "_B", "_C", "_D", "_LEFT", "_RIGHT", "_FRONT", "_REAR",
        "PLATE_REAR", "PLATE_FRONT", "MIRROR_LEFT", "MIRROR_RIGHT", "WIPER_LEFT", "WIPER_RIGHT", "BLUR_F", "BLUR_R",
    ];
    let mut ends: Vec<String> = WORDS.iter().flat_map(|w| (0..w.len()).map(|i| w[i..].to_string())).collect();
    ends.extend(["LEFT", "RIGHT", "FRONT", "REAR"].iter().flat_map(|w| ["_A", "_B", "_C", "_D"].map(|x| format!("{w}{x}"))));
    ends.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
    ends.dedup();
    ends
});

impl Solid {
    pub fn name(&self) -> String {
        name_at(&self.header, 0x10, 0x18)
    }
    pub fn name_hash(&self) -> u32 {
        u32_at(&self.header, 0x08)
    }
    /// The name its hash was made from: the stored one stops at 23 characters, and two mirrors of a car can come out the
    /// same (CORVETTECOP_SIDE_MIRROR_LEFT and _RIGHT). Unknown endings give NAME@hash.
    pub fn full_name(&self) -> String {
        let (n, h) = (self.name(), self.name_hash());
        if bhash(&n) == h {
            return n;
        }
        match NAME_ENDS.iter().map(|e| format!("{n}{e}")).find(|x| bhash(x) == h) {
            Some(x) => x,
            None => format!("{n}@{h:08X}"),
        }
    }
    /// Flags, StripFlags, strips, polys, verts, original verts.
    pub fn counts(&self) -> [i32; 6] {
        [0, 2, 4, 6, 8, 10].map(|i| {
            if i < 4 { u16_at(&self.header, 0x30 + i) as i32 } else { i16_at(&self.header, 0x30 + i) as i32 }
        })
    }
}

fn hash_table(payload: &[u8]) -> Vec<u32> {
    payload.chunks_exact(8).map(|c| u32_at(c, 0)).collect()
}
fn table_of(hashes: &[u32]) -> Vec<u8> {
    hashes.iter().flat_map(|h| [h.to_le_bytes(), [0; 4]].concat()).collect()
}

pub fn read_solid(buf: &[u8], c: Chunk) -> Res<Solid> {
    let mut s = Solid::default();
    let (mut ent, mut data): (&[u8], &[u8]) = (&[], &[]);
    for k in c.inside(buf)? {
        if k.id & 0x80000000 != 0 {
            bail!("a container inside a solid");
        }
        let p = k.payload(buf);
        s.order.push(k.id);
        match k.id {
            SOLID_HEADER => s.header = p.to_vec(),
            STRIP_ENTRIES => ent = p,
            STRIP_DATA => data = p,
            TEXTURE_TABLE => (s.textures, s.raw_tex_table) = (hash_table(p), Some(p.to_vec())),
            LIGHT_MATERIALS => (s.light_materials, s.raw_lm_table) = (hash_table(p), Some(p.to_vec())),
            _ => s.extra.push((k.id, p.to_vec())),
        }
    }
    if s.header.len() != 192 {
        bail!("eSolid of %d bytes", s.header.len());
    }
    let mut p = 0;
    for i in 0..i16_at(&s.header, 0x34).max(0) as usize {
        let cut = || fault!("%s: its strips are cut short", name_at(&buf[c.at..], 0, 0));
        let e = StripEntry(ent.get(i * 64..(i + 1) * 64).ok_or_else(cut)?.try_into().unwrap());
        let packet = data.get(p..p + e.qwords() * 16).ok_or_else(cut)?;
        p += packet.len();
        s.strips.push(decode_strip(packet)?);
        s.packets.push(packet.to_vec());
        s.entries.push(e);
    }
    Ok(s)
}

pub fn write_solid(w: &mut Writer, s: &Solid) {
    let usual = [SOLID_HEADER, TEXTURE_TABLE, LIGHT_MATERIALS, STRIP_ENTRIES, STRIP_DATA];
    let table = |raw: &Option<Vec<u8>>, h: &[u32]| raw.clone().unwrap_or_else(|| table_of(h));
    w.open(SOLID);
    for &id in if s.order.is_empty() { &usual[..] } else { &s.order } {
        let payload: Cow<[u8]> = match id {
            SOLID_HEADER => (&s.header).into(),
            TEXTURE_TABLE => table(&s.raw_tex_table, &s.textures).into(),
            LIGHT_MATERIALS => table(&s.raw_lm_table, &s.light_materials).into(),
            STRIP_ENTRIES => s.entries.iter().flat_map(|e| e.0).collect::<Vec<u8>>().into(),
            STRIP_DATA => s.packets.concat().into(),
            _ => (&s.extra.iter().rev().find(|e| e.0 == id).expect("a solid's leaf").1).into(),
        };
        w.leaf(id, &payload);
    }
    w.close();
}

/// The body's damage (0x34030): one u32 a key.
#[derive(Clone, Debug, PartialEq)]
pub struct DamageInfo {
    /// The 84-byte info as stored (its list node is the packer's garbage and is overwritten at load).
    pub raw: Vec<u8>,
    pub keys: Vec<u32>,
    pub tail: Vec<u8>,
    pub num_vertices: i32,
}

impl DamageInfo {
    pub fn read(payload: &[u8]) -> Res<DamageInfo> {
        let cut = || fault!("the body's damage keys are cut short");
        let raw = payload.get(..84).ok_or_else(cut)?.to_vec();
        let keys = i32_at(&raw, 72).max(0) as usize;
        let k = payload.get(84..84 + 4 * keys).ok_or_else(cut)?;
        Ok(DamageInfo {
            num_vertices: i32_at(&raw, 68),
            keys: k.chunks_exact(4).map(|c| u32_at(c, 0)).collect(),
            tail: payload[84 + 4 * keys..].to_vec(),
            raw,
        })
    }
    pub fn name(&self) -> String {
        name_at(&self.raw, 8, 32)
    }
    pub fn payload(&self) -> Vec<u8> {
        let mut out = self.raw.clone();
        put_u32(&mut out, 68, self.num_vertices as u32);
        put_u32(&mut out, 72, self.keys.len() as u32);
        self.keys.iter().for_each(|k| out.extend(k.to_le_bytes()));
        out.extend(&self.tail);
        out
    }
}

/// A part of a GEOMETRY.geo in file order. Everything but the damage and the solids is kept as bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Raw(Vec<u8>),
    Damage(DamageInfo),
    Solids(Vec<u8>, Vec<Solid>),
}

/// A GEOMETRY.geo (GEOMETRY.BIN unpacked).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Geometry {
    pub items: Vec<Item>,
}

impl Geometry {
    pub fn read(buf: &[u8]) -> Res<Geometry> {
        let mut items = Vec::new();
        for c in all_chunks(buf)? {
            items.push(match c.id {
                BODY_DAMAGE => Item::Damage(DamageInfo::read(c.payload(buf))?),
                SOLID_LIST => {
                    let (mut head, mut solids) = (Vec::new(), Vec::new());
                    for k in c.inside(buf)? {
                        match k.id {
                            SOLID_LIST_HEADER => head = k.payload(buf).to_vec(),
                            SOLID => solids.push(read_solid(buf, k)?),
                            _ => bail!("chunk %08x in a solid list", k.id),
                        }
                    }
                    Item::Solids(head, solids)
                }
                _ => Item::Raw(buf[c.at..c.end()].to_vec()),
            });
        }
        Ok(Geometry { items })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        for it in &self.items {
            match it {
                Item::Raw(b) => w.raw(b),
                Item::Damage(d) => w.leaf(BODY_DAMAGE, &d.payload()),
                Item::Solids(head, solids) => {
                    w.open(SOLID_LIST);
                    w.leaf(SOLID_LIST_HEADER, head);
                    solids.iter().for_each(|s| write_solid(&mut w, s));
                    w.close();
                }
            }
        }
        w.out
    }

    pub fn solids(&self) -> &[Solid] {
        self.items.iter().find_map(|i| if let Item::Solids(_, s) = i { Some(&s[..]) } else { None }).unwrap_or(&[])
    }
    pub fn solids_mut(&mut self) -> Option<&mut Vec<Solid>> {
        self.items.iter_mut().find_map(|i| if let Item::Solids(_, s) = i { Some(s) } else { None })
    }
    pub fn damage(&self) -> impl Iterator<Item = &DamageInfo> {
        self.items.iter().filter_map(|i| if let Item::Damage(d) = i { Some(d) } else { None })
    }
    pub fn solid(&self, name: &str) -> Option<&Solid> {
        self.solids().iter().find(|s| s.name() == name)
    }
}
