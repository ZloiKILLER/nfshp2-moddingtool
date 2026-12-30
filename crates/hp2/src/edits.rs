//! The edits the pages make: each a named change of the game, laid over the others (stage) and saved with them.
//!
//! An edit is kept as what the player asked for (these numbers of this car, this picture for that skin), not as a whole
//! file: when another edit of the same file is dropped or undone it is made again on what is left. A later edit wins over an
//! earlier one. A function here answers an error when the edit cannot be, and then nothing changed.
//!
//! An edit's key is its kind and what it is about, parted by '|': physics|BMWM5, pictures|CARS/TEXTURES.TEX|BMWM5_SKIN3.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha1::{Digest, Sha1};

use crate::assets::{self, CAR_TEXTURES, GLOBALB, Rebuilt};
use crate::car::CarType;
use crate::extra::Extra;
use crate::history::{base_name, norm, orig, under};
use crate::line::{Kind, repr};
use crate::mapcolour;
use crate::physics::{self, Values};
use crate::pic::Pic;
use crate::screens::{self, Object, Part, Val};
use crate::sound::{Sounds, Source};
use crate::stage::{self, Edit, Files, Held, Laid, Stage};
use crate::stats::{Spec, Stats};
use crate::text::{self, TABLES, Table, Texts};
use crate::tex::Texture;
use crate::{Fault, Line, Res, convert, extra, fault, line, obj, restore, sharp, tex, things};

mod colours;
pub use colours::*;

/// The window's stage: an edit needs one.
fn now() -> Arc<Stage> {
    stage::current().expect("the edits need a stage")
}

/// A file of the program's own, gone with the edit that needs it.
struct Kept(PathBuf);
impl Kept {
    fn place(name: &str) -> Res<PathBuf> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("nfshp2mt_{}_{n}", std::process::id()));
        fs::create_dir_all(&d)?;
        Ok(d.join(name))
    }
    /// A copy of the player's file: the edit lives on when the file is changed or deleted.
    fn copy(p: &Path) -> Res<Kept> {
        let to = Kept::place(&base_name(p))?;
        fs::copy(p, &to).map_err(|e| fault!("%s: cannot be read (%s)", base_name(p), e.to_string()))?;
        Ok(Kept(to))
    }
}
impl Drop for Kept {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
        let _ = self.0.parent().map(fs::remove_dir);
    }
}

type Sum = [u8; 20];
fn digest(p: &Path) -> Option<Sum> {
    if stage::exists(p) { stage::read(p).ok().map(|b| Sha1::digest(&b[..]).into()) } else { None }
}
fn cant(f: Fault) -> Fault {
    f.of(Kind::CantApply)
}

/// What the edits are about, and where they are shown.
#[derive(Clone, Debug, Default)]
pub struct Of {
    /// The thing's name as people know it.
    pub name: Option<Line>,
    pub page: &'static str,
}
impl Of {
    pub fn page(page: &'static str) -> Of {
        Of { name: None, page }
    }
    pub fn named(name: impl Into<Line>, page: &'static str) -> Of {
        Of { name: Some(name.into()), page }
    }
    fn or(&self, other: &str) -> Line {
        self.name.clone().unwrap_or_else(|| Line::plain(other))
    }
}

/// The edit laid last and made.
fn lay(e: Edit) -> Res<Laid> {
    let s = now();
    let e = s.put(e.last());
    s.settle(&e).inspect_err(|_| s.take_back(&e))?;
    Ok(e)
}
/// `make`, which takes a while, made now (the window goes on meanwhile), before it is laid as the edit of that key; the edit
/// makes it again only when one of the files it reads is another.
fn ahead(
    key: &str, reads: Vec<PathBuf>, make: impl Fn() -> Res<Files> + Send + Sync + 'static,
) -> Res<impl Fn() -> Res<Files> + Send + Sync + 'static> {
    let (was, made) = now().below(key, || -> Res<_> {
        let was: Vec<Option<Sum>> = reads.iter().map(|p| digest(p)).collect();
        Ok((was, crate::line::guarded(&make)?))
    }).map_err(cant)?;
    Ok(move || if reads.iter().zip(&was).all(|(p, w)| digest(p) == *w) { Ok(made.clone()) } else { make() })
}

/// A value of an edit, the same as another (a number: near enough).
pub trait Same {
    fn same(&self, other: &Self) -> bool;
}
impl Same for f64 {
    fn same(&self, other: &f64) -> bool {
        (self - other).abs() <= 1e-6
    }
}
impl Same for String {
    fn same(&self, other: &String) -> bool {
        self == other
    }
}

/// The fields the edit of that key has to change so that what is shown becomes new. A field put back to what it is without
/// the edit leaves it, and so does one that a later edit took.
fn merged<K: Ord + Clone + Send + Sync + 'static, V: Same + Clone + Send + Sync + 'static>(
    key: &str, shown: impl Fn() -> Res<BTreeMap<K, V>>, new: &BTreeMap<K, V>,
) -> Res<BTreeMap<K, V>> {
    let is = |of: &BTreeMap<K, V>, k: &K, v: &V| of.get(k).is_some_and(|x| x.same(v));
    let (s, now_) = (now(), shown()?);
    let mut out: BTreeMap<K, V> = s.value_of::<BTreeMap<K, V>>(key).map(|o| (*o).clone()).unwrap_or_default();
    out.retain(|k, v| is(&now_, k, v));
    let beneath = if out.is_empty() { None } else { Some(s.below(key, &shown)?) };
    for (k, v) in new {
        let of = beneath.as_ref().filter(|_| out.contains_key(k)).unwrap_or(&now_);
        if is(of, k, v) {
            out.remove(k);
        } else {
            out.insert(k.clone(), v.clone());
        }
    }
    Ok(out)
}

// ---- physics ---------------------------------------------------------------------------------------------------------------

fn record(buf: &[u8], ctype: &str) -> Res<CarType> {
    let hit = physics::records(buf)?.into_iter().find(|r| r.name().eq_ignore_ascii_case(ctype));
    hit.ok_or_else(|| cant(fault!("the game has no car type %s", ctype)))
}
/// A car type's numbers as they will be.
pub fn physics(data: &Path, ctype: &str) -> Res<Values> {
    Ok(Values::read(&record(&stage::read(&under(data, GLOBALB))?, ctype)?.raw))
}
/// The same as the original has them.
pub fn original_physics(data: &Path, ctype: &str) -> Res<Values> {
    Ok(Values::read(&record(&stage::original(&under(data, GLOBALB))?, ctype)?.raw))
}
pub(crate) fn physics_key(ctype: &str) -> String {
    format!("physics|{ctype}")
}

pub type Numbers = BTreeMap<String, f64>;

/// Fields of a car type changed. Refused for a number the game cannot use.
pub fn set_physics(data: &Path, ctype: &str, values: &Numbers, of: &Of) -> Res<Option<Laid>> {
    let (path, key) = (under(data, GLOBALB), physics_key(ctype));
    let list = |v: &Numbers| v.iter().map(|(k, v)| (k.clone(), *v)).collect::<Vec<_>>();
    physics::check(&list(values), None)?;
    let was = physics(data, ctype)?;
    let mut diff = values.clone();
    diff.retain(|k, v| !v.same(&was.get(k)));
    physics::write_values(&record(&stage::read(&path)?, ctype)?.raw, &list(&diff))?;
    let fields = merged(&key, || {
        let v = physics(data, ctype)?;
        Ok(physics::FIELDS.iter().zip(v.0).map(|(f, v)| (f.name.clone(), v)).collect())
    }, values)?;
    if fields.is_empty() {
        now().drop_keys(&[&key]);
        return Ok(None);
    }
    let (p, car) = (path.clone(), ctype.to_string());
    let changes = vec![(car.clone(), fields.iter().map(|(k, v)| (k.clone(), repr(*v))).collect())];
    let make = move || {
        let (new, lines) = physics::apply(&stage::read(&p)?, &changes)?;
        if let Some(l) = lines.into_iter().find(|l| l.bad) {
            return Err(cant(Fault::new(l)));
        }
        Ok(vec![(p.clone(), own_inertia(new, &stage::original(&p)?, &car)?)])
    };
    let e = Edit::new(key, line!("physics of %s", of.or(ctype)), [path], make);
    lay(e.kind("physics").page(of.page).value(fields)).map(Some)
}

/// The original's inertia for a car that has its mass and size again: made anew it differs in the last bit, and the file
/// would never be the original's again.
fn own_inertia(mut buf: Vec<u8>, original: &[u8], ctype: &str) -> Res<Vec<u8>> {
    let (r, o) = (record(&buf, ctype)?, record(original, ctype)?);
    let (a, b) = (Values::read(&r.raw), Values::read(&o.raw));
    if physics::BODY.iter().all(|k| a.get(k) == b.get(k)) {
        let mut raw = r.raw.clone();
        physics::INERTIA.iter().for_each(|at| raw[*at..at + 4].copy_from_slice(&o.raw[*at..at + 4]));
        let raw = r.pack(&raw);
        buf[r.at..r.at + raw.len()].copy_from_slice(&raw);
    }
    Ok(buf)
}

/// What a multiplier of the Physics page changes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scaled {
    Power,
    Grip,
}
impl Scaled {
    pub fn fields(self) -> Vec<String> {
        match self {
            Scaled::Power => (0..9).map(|k| format!("Torque{k}")).collect(),
            Scaled::Grip => ["TireFront.StaticFriction", "TireFront.DynamicFriction", "TireRear.StaticFriction", "TireRear.DynamicFriction"].map(String::from).into(),
        }
    }
}
/// (The values a multiplier counts from, the multiplier now): the original's, or, when the curve is another one altogether
/// (another car's engine), what is there without the edit.
fn scale(data: &Path, ctype: &str, what: Scaled) -> Res<(Values, f64)> {
    let now_ = physics(data, ctype)?;
    let beneath = || now().below(&physics_key(ctype), || physics(data, ctype));
    for base in [original_physics(data, ctype)?, beneath()?] {
        let r: Vec<f64> = what.fields().iter().filter(|k| base.get(k).abs() > 1e-6).map(|k| now_.get(k) / base.get(k)).collect();
        let (lo, hi) = r.iter().fold((f64::MAX, f64::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        if !r.is_empty() && hi - lo < 2e-3 * hi {
            return Ok((base, r.iter().sum::<f64>() / r.len() as f64));
        }
    }
    Ok((now_, 1.0))
}
/// How many times the original's power or grip the car has.
pub fn ratio(data: &Path, ctype: &str, what: Scaled) -> Res<f64> {
    Ok(scale(data, ctype, what)?.1)
}
/// For set_physics: k times the original's power or grip.
pub fn times(data: &Path, ctype: &str, what: Scaled, k: f64) -> Res<Numbers> {
    let base = scale(data, ctype, what)?.0;
    Ok(what.fields().into_iter().map(|f| { let v = base.get(&f) * k; (f, v) }).collect())
}

// ---- texts -----------------------------------------------------------------------------------------------------------------

/// One text of the game: the table and the id.
pub type TextId = (String, i32);

fn lang_texts(data: &Path) -> Res<Texts> {
    text::load_all(data, &TABLES, stage::read)
}
pub fn text_of(data: &Path, lang: &str, id: i32) -> Res<String> {
    Ok(text::of(&lang_texts(data)?, lang).and_then(|f| f.text(id)).unwrap_or_default())
}
fn lay_texts(data: &Path, key: String, label: Line, table: Table, of: &Of, value: impl std::any::Any + Send + Sync) -> Res<Laid> {
    let paths: Vec<PathBuf> = table.iter().map(|t| text::lang_path(data, &t.0)).collect();
    let data = data.to_path_buf();
    let make = move || {
        let mut files = lang_texts(&data)?;
        let (changed, _) = text::apply(&mut files, &table);
        Ok(changed.iter().filter_map(|l| Some((text::lang_path(&data, l), text::of(&files, l)?.build()))).collect())
    };
    lay(Edit::new(key, label, paths, make).kind("texts").page(of.page).value(value))
}

/// Texts changed; answers the lines about the ones the game could not show (left as they were, a line that is bad) and the
/// ones it will show otherwise.
pub fn set_texts(data: &Path, texts: &BTreeMap<TextId, String>, of: &Of) -> Res<Vec<Line>> {
    let (key, files) = ("texts", lang_texts(data)?);
    let (mut said, mut good) = (Vec::new(), BTreeMap::new());
    for ((lang, id), t) in texts {
        let Some(is) = text::of(&files, lang).and_then(|f| f.text(*id)) else {
            said.push(line!("%s %d: no such text id, skipped (new ids are not possible)", lang, *id).bad());
            continue;
        };
        let mut fits = *t == is;
        if !fits {
            let (b, l) = text::check(&files, lang, *id, t);
            fits = b.is_some();
            said.extend(l);
        }
        if fits {
            good.insert((lang.clone(), *id), t.clone());
        }
    }
    if good.is_empty() {
        return Ok(said);
    }
    let mut want: Vec<TextId> = good.keys().cloned().collect();
    want.extend(now().value_of::<BTreeMap<TextId, String>>(key).iter().flat_map(|v| v.keys().cloned()));
    let shown = || {
        let fs = lang_texts(data)?;
        Ok(want.iter().filter_map(|k| Some((k.clone(), text::of(&fs, &k.0)?.text(k.1).unwrap_or_default()))).collect())
    };
    let value = merged(key, shown, &good)?;
    if value.is_empty() {
        now().drop_keys(&[key]);
        return Ok(said);
    }
    let mut table = Table::new();
    for ((lang, id), t) in &value {
        match table.last_mut().filter(|l| l.0 == *lang) {
            Some(l) => l.1.push((*id, t.clone())),
            None => table.push((lang.clone(), vec![(*id, t.clone())])),
        }
    }
    let label = if value.len() == 1 { line!("1 text") } else { line!("%d texts", value.len()) };
    lay_texts(data, key.into(), label, table, of, value)?;
    Ok(said)
}

/// A car type's lines in the menus changed, in every language; answers as set_texts does.
pub fn set_menu(data: &Path, ctype: &str, values: &BTreeMap<Spec, String>, of: &Of) -> Res<Vec<Line>> {
    let (key, stats) = (format!("menu|{ctype}"), Stats::load(data, stage::read)?);
    let r = stats.record(ctype)?;
    let Some((ids, _)) = stats.row_of(r) else { return Ok(Vec::new()) };
    let (is, _) = stats.said(r, "ENGLISH");
    let (mut said, mut good) = (Vec::new(), BTreeMap::new());
    for (&k, t) in values {
        let id = ids[k as usize];
        let mut fits = true;
        if *t != is[k as usize] {
            let has = stats.texts.iter().filter(|(_, f)| f.texts.contains_key(&id));
            let lines: Vec<_> = has.map(|(l, _)| text::check(&stats.texts, l, id, t)).collect();
            fits = lines.iter().all(|l| l.0.is_some());
            said.extend(lines.into_iter().find_map(|l| l.1));
        }
        if fits {
            good.insert(k, t.clone());
        }
    }
    if good.is_empty() {
        return Ok(said);
    }
    let shown = || {
        let s = Stats::load(data, stage::read)?;
        Ok(Spec::ALL.into_iter().zip(s.said(s.record(ctype)?, "ENGLISH").0).collect())
    };
    let value = merged(&key, shown, &good)?;
    if value.is_empty() {
        now().drop_keys(&[&key]);
        return Ok(said);
    }
    let row: Vec<(i32, String)> = value.iter().map(|(k, t)| (ids[*k as usize], t.clone())).collect();
    let table = stats.texts.iter().map(|(l, _)| (l.to_string(), row.clone())).collect();
    lay_texts(data, key, line!("menu texts of %s", of.or(ctype)), table, of, value)?;
    Ok(said)
}

// ---- pictures --------------------------------------------------------------------------------------------------------------

/// An edit that was laid, and what its maker should hear.
pub struct Done {
    pub edit: Laid,
    pub lines: Vec<Line>,
    /// The textures or models that changed.
    pub changed: Vec<String>,
}

/// <CAR>_SKINn or <CAR>_SKINnB: the car and the number.
fn skin_of(name: &str) -> Option<(String, u32)> {
    let up = name.to_uppercase();
    let (car, n) = up.rsplit_once("_SKIN")?;
    let n = n.strip_suffix('B').unwrap_or(n);
    (!car.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then(|| Some((car.into(), n.parse().ok()?)))?
}
fn pictures_label(rel: &str, changed: &[String], name_of: &dyn Fn(&str) -> Option<Line>) -> Line {
    let skins: Vec<_> = changed.iter().filter_map(|n| skin_of(n)).collect();
    let numbers = skins.iter().map(|s| s.1).collect::<std::collections::BTreeSet<_>>();
    match skins.first() {
        Some((car, n)) if skins.len() == changed.len() && skins.iter().all(|s| s.0 == *car) => {
            let car = name_of(car).unwrap_or_else(|| Line::plain(&car[..]));
            if numbers.len() == 1 { line!("skin %d of %s", *n, car) } else { line!("%d skins of %s", numbers.len(), car) }
        }
        _ if changed.len() == 1 => line!("picture %s", &changed[0]),
        _ => line!("%d pictures of %s", changed.len(), base_name(Path::new(rel))),
    }
}
/// The menus' own files: a picture of another size there keeps its place on the screens.
const MENUS: [&str; 3] = crate::screens::FILES;

/// Pictures (files, or folders of PNGs) put into the textures of their names in a game file; none when they are the ones the
/// game has already. name_of: a car folder's name as people know it.
pub fn pictures(data: &Path, rel: &str, files: &[PathBuf], deep: bool, name_of: &dyn Fn(&str) -> Option<Line>, of: &Of) -> Res<Option<Done>> {
    let list: Vec<PathBuf> = files.iter().flat_map(|p| assets::pictures_of(p)).collect();
    if list.is_empty() {
        return Err(cant(fault!("no PNG files there")));
    }
    lay_pictures(data, rel, list.iter().map(|p| Kept::copy(p)).collect::<Res<_>>()?, deep, name_of, of)
}
fn lay_pictures(data: &Path, rel: &str, kept: Vec<Kept>, deep: bool, name_of: &dyn Fn(&str) -> Option<Line>, of: &Of) -> Res<Option<Done>> {
    let path = assets::resolve(data, rel)?;
    let up = rel.replace('\\', "/").to_uppercase();
    let mut names: Vec<String> = kept.iter().map(|k| k.0.file_stem().unwrap_or_default().to_string_lossy().to_uppercase()).collect();
    names.sort();
    let key = format!("pictures|{up}|{}", names.join("|"));
    let mut reads = vec![path.clone()];
    if up.contains("FRONTEND") || MENUS.contains(&&up[..]) {
        reads.extend(MENUS.iter().map(|m| under(data, m)).filter(|m| norm(m) != norm(&path)));
    }
    type Last = Arc<Mutex<(Vec<Line>, Vec<String>)>>;
    let last = Last::default();
    let (told, d, r) = (last.clone(), data.to_path_buf(), rel.to_string());
    let make = move || {
        let pngs: Vec<PathBuf> = kept.iter().map(|k| k.0.clone()).collect();
        let got = assets::import_pictures(&d, &r, &pngs, true, deep)?;
        if got.files.is_empty() && let Some(l) = got.lines.iter().find(|l| l.bad) {
            return Err(cant(Fault::new(l.clone())));
        }
        *told.lock().unwrap() = (got.lines, got.changed);
        Ok(got.files)
    };
    let make = ahead(&key, reads, make)?;
    let (lines, changed) = last.lock().unwrap().clone();
    if changed.is_empty() {
        return Ok(None);
    }
    let label = pictures_label(rel, &changed, name_of);
    let edit = lay(Edit::new(key, label, [path], make).kind("pictures").page(of.page))?;
    Ok(Some(Done { edit, lines, changed }))
}

/// Pictures of the menus and the HUD for the PC port: the game's file stays, a sharper one of the name goes into data\\replace
/// (sharp.rs). all: one of the game's own size too, for a name that has a sharper one already.
pub fn sharper(data: &Path, rel: &str, files: &[PathBuf], of: &Of) -> Res<Option<Done>> {
    let buf = stage::read(&assets::resolve(data, rel)?)?;
    let ts = tex::read_textures(&buf);
    let (s, mut last, mut lines, mut changed) = (now(), None, Vec::new(), Vec::new());
    s.together(|| -> Res<()> {
        for f in files.iter().flat_map(|p| assets::pictures_of(p)) {
            let stem = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let name = stem.split('@').next().unwrap_or_default().to_string();
            let Some(t) = ts.iter().find(|t| t.name.eq_ignore_ascii_case(&name)) else {
                lines.push(line!("%s: no texture of that name in %s", base_name(&f), base_name(Path::new(rel))).bad());
                continue;
            };
            let (to, png, said) = match sharp::made(data, t, &buf, &f) {
                Ok(m) => m,
                Err(e) => {
                    lines.push(e.line.bad());
                    continue;
                }
            };
            let e = Edit::files(format!("sharp|{}", t.name.to_uppercase()), line!("sharper picture %s", &t.name), vec![(to.clone(), Held::new(png, &to)?)]);
            last = Some(lay(e.kind("pictures").page(of.page))?);
            lines.push(said);
            changed.push(t.name.clone());
        }
        Ok(())
    })?;
    Ok(last.map(|edit| Done { edit, lines, changed }))
}

/// A picture for a skin the port adds: it goes into data\\replace, as large as it comes.
fn port_skin(data: &Path, port: &Extra, c: &extra::Colour, mut pic: Pic, own_alpha: bool, of: &Of) -> Res<Option<Done>> {
    let names = c.pictures();
    if !own_alpha && let Some(was) = port.picture(data, &names[0]).filter(|w| w.min_alpha() < 250) {
        pic.alpha_of(&was);
    }
    let files = port.files(data, c, &pic)?;
    if files.iter().all(|(p, b)| stage::exists(p) && stage::read(p).is_ok_and(|now| *now == *b)) {
        return Ok(None);
    }
    let key = format!("pictures|{}|{}", extra::EXE.to_uppercase(), names.join("|"));
    let e = Edit::files(key, line!("colour %d of %s", c.number, of.or(&c.model)), held(files)?);
    Ok(Some(Done { edit: lay(e.kind("pictures").page(of.page).last())?, lines: Vec::new(), changed: names.into() }))
}

/// A picture for a car's skin, at the skin's own size, and for the small picture of it the game shows from further away.
pub fn skin(data: &Path, car: &str, number: i32, file: &Path, of: &Of) -> Res<Option<Done>> {
    let car = car.to_uppercase();
    let (pic, own_alpha) = Pic::read(file).map_err(|e| cant(fault!("%s: cannot be read (%s)", base_name(file), e)))?;
    let port = extra::of(data);
    if let Some(c) = port.colour(&car, number) {
        return port_skin(data, &port, c, pic, own_alpha, of);
    }
    // (the pictures of an added colour are in GLOBALB)
    for rel in [CAR_TEXTURES, GLOBALB] {
        let ts = tex::read_textures(&stage::read(&under(data, rel))?);
        let mut kept = Vec::new();
        for n in [format!("{car}_SKIN{number}"), format!("{car}_SKIN{number}B")] {
            let Some(t) = ts.iter().rfind(|t| t.name.eq_ignore_ascii_case(&n)) else { continue };
            let p = Kept(Kept::place(&format!("{n}.png"))?);
            let sized = if (pic.w, pic.h) == (t.width, t.height) { pic.clone() } else { pic.scaled(t.width, t.height) };
            if own_alpha { sized.write_png(&p.0)? } else { sized.write_opaque_png(&p.0)? }
            kept.push(p);
        }
        if !kept.is_empty() {
            return lay_pictures(data, rel, kept, false, &|c| if c == car { of.name.clone() } else { None }, of);
        }
    }
    Err(cant(fault!("%s has no skin %d", of.or(&car), number)))
}

/// The texts of a table (text::export_tsv's form). None: nothing in it is another.
pub fn take_texts(data: &Path, table: &Path, of: &Of) -> Res<(Option<Laid>, Vec<Line>)> {
    let texts = text::read_tsv(table)?.into_iter().flat_map(|(l, t)| t.into_iter().map(move |(i, s)| ((l.clone(), i), s))).collect();
    let said = set_texts(data, &texts, of)?;
    Ok((now().find("texts"), said))
}

// ---- menu screens ----------------------------------------------------------------------------------------------------------

impl Same for screens::Val {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (screens::Val::Number(a), screens::Val::Number(b)) => a.same(b),
            _ => self == other,
        }
    }
}
/// A field of an object by its place: the screen, the object on it, the field.
pub type Place = (usize, usize, Part);
/// Fields of one object of a menu screen changed. None: they are so already.
pub fn set_screen(data: &Path, rel: &str, screen: usize, obj: usize, fields: &BTreeMap<Part, Val>, of: &Of) -> Res<Option<Laid>> {
    let (path, key) = (under(data, rel), format!("screens|{rel}"));
    let read = |p: &Path| screens::read_screens(&stage::read(p)?);
    let there = |s: Option<&Object>| s.is_some().then_some(()).ok_or_else(|| cant(fault!("The number does not fit.")));
    let mut probe = read(&path)?.get(screen).and_then(|s| s.objects.get(obj)).cloned();
    there(probe.as_ref())?;
    fields.iter().try_for_each(|(f, v)| probe.as_mut().unwrap().set(*f, v))?;
    let new: BTreeMap<Place, Val> = fields.iter().map(|(f, v)| ((screen, obj, *f), v.clone())).collect();
    let mut want: Vec<Place> = new.keys().copied().collect();
    want.extend(now().value_of::<BTreeMap<Place, Val>>(&key).iter().flat_map(|v| v.keys().copied()));
    let value = merged(&key, || {
        let s = read(&path)?;
        Ok(want.iter().filter_map(|k| Some((*k, s.get(k.0)?.objects.get(k.1)?.get(k.2)))).collect())
    }, &new)?;
    if value.is_empty() {
        now().drop_keys(&[&key]);
        return Ok(None);
    }
    let (p, put) = (path.clone(), value.clone());
    let make = move || {
        let mut buf = stage::read(&p)?.to_vec();
        let mut all = screens::read_screens(&buf)?;
        for ((s, o, f), v) in &put {
            let o = all.get_mut(*s).and_then(|s| s.objects.get_mut(*o)).ok_or_else(|| cant(fault!("The number does not fit.")))?;
            o.set(*f, v)?;
            o.write(&mut buf);
        }
        Ok(vec![(p.clone(), buf)])
    };
    let e = Edit::new(key, line!("menu screens in %s", base_name(rel.as_ref())), [path], make);
    lay(e.kind("screens").page(of.page).value(value)).map(Some)
}

fn map_key(p: &mapcolour::Part) -> &'static str {
    match p {
        mapcolour::Part::Road(_) => "mapcolour|road",
        mapcolour::Part::Ground(_) => "mapcolour|ground",
        mapcolour::Part::Marks(_) => "mapcolour|marks",
    }
}
/// A colour of the race's minimap: the road's on every track, the ground's, or the marks'. None: it has it without an edit.
pub fn set_map_colour(data: &Path, part: mapcolour::Part, of: &Of) -> Res<Option<Laid>> {
    let (s, d, key) = (now(), data.to_path_buf(), map_key(&part));
    let make = move || mapcolour::files(&d, &part);
    let made = s.below(key, &make).map_err(cant)?;
    if made.is_empty() {
        s.drop_keys(&[key]);
        return Ok(None);
    }
    let label = match part {
        mapcolour::Part::Road(_) => line!("colour of the minimap's road"),
        mapcolour::Part::Ground(_) => line!("colour of the minimap's ground"),
        mapcolour::Part::Marks(_) => line!("colours of the minimap's marks"),
    };
    let e = Edit::new(key, label, made.into_iter().map(|f| f.0), make);
    lay(e.kind("screens").page(of.page).value(part)).map(Some)
}
/// The minimap in the game's own colours.
pub fn map_colours_back(data: &Path, of: &Of) -> Res<()> {
    let c = mapcolour::original(data).ok_or_else(|| cant(fault!("This game has no pictures of the minimap.")))?;
    now().together(|| {
        [mapcolour::Part::Road(c.road), mapcolour::Part::Ground(c.ground), mapcolour::Part::Marks(c.marks)]
            .into_iter().try_for_each(|p| set_map_colour(data, p, of).map(|_| ()))
    })
}

// ---- models ----------------------------------------------------------------------------------------------------------------

/// A car's model from an OBJ: the edit, or none when it is the model the car has; and the report. far: these of the bodies
/// drawn from further away are made of the near one (assets::still_old names those left as they were).
pub fn car_model(data: &Path, car: &str, file: &Path, far: &[String], of: &Of) -> Res<(Option<Laid>, Rebuilt)> {
    let mesh = obj::read_obj(file)?;
    let r = if far.is_empty() { assets::rebuild_car(data, car, mesh, None)? } else { assets::rebuild_car_far(data, car, mesh, far)? };
    if r.new == *r.old {
        return Ok((None, r));
    }
    let new = vec![(r.path.clone(), Held::new(r.new.clone(), &r.path)?)];
    let e = Edit::files(format!("model|{}", car.to_uppercase()), line!("model of %s", of.or(car)), new);
    Ok((Some(lay(e.kind("models").page(of.page))?), r))
}

/// Something made of an OBJ laid as an edit; it is made again when what lies under it changes.
fn rebuilt(
    key: String, label: Line, file: &Path, of: &Of, path: PathBuf, rebuild: impl Fn(&Path) -> Res<Rebuilt> + Send + Sync + 'static,
) -> Res<(Option<Laid>, Rebuilt)> {
    let (mine, last) = (Kept::copy(file)?, Arc::new(Mutex::new(None)));
    let told = last.clone();
    let make = ahead(&key, vec![path.clone()], move || {
        let r = rebuild(&mine.0)?;
        let out = if r.changed.is_empty() { Vec::new() } else { vec![(r.path.clone(), r.new.clone())] };
        *told.lock().unwrap() = Some(r);
        Ok(out)
    })?;
    let r = last.lock().unwrap().take().expect("made just now");
    if r.changed.is_empty() {
        return Ok((None, r));
    }
    Ok((Some(lay(Edit::new(key, label, [path], make).kind("models").page(of.page))?), r))
}
/// A track's parts from an OBJ.
pub fn track_model(data: &Path, track: &str, file: &Path, of: &Of) -> Res<(Option<Laid>, Rebuilt)> {
    let key = format!("track|{track}|{}", base_name(file).to_lowercase());
    let (d, t) = (data.to_path_buf(), track.to_string());
    rebuilt(key, line!("model of %s", of.or(track)), file, of, assets::track_file(data, track)?, move |f| assets::rebuild_track(&d, &t, f))
}

/// The people and things of a file from an OBJ.
pub fn things(data: &Path, rel: &str, file: &Path, of: &Of) -> Res<(Option<Laid>, Rebuilt)> {
    let key = format!("models|{rel}|{}", base_name(file).to_lowercase());
    let (d, r) = (data.to_path_buf(), rel.to_string());
    rebuilt(key, line!("models of %s", of.or(&base_name(rel.as_ref()))), file, of, under(data, rel), move |f| things::rebuild(&d, &r, f))
}

// ---- sounds ----------------------------------------------------------------------------------------------------------------

pub fn sound_key(src: &Source) -> String {
    format!("sound|{src}")
}
/// The sounds of a source's own edit, while no other edit of its files was laid after it.
pub fn laid_sounds(files: &[PathBuf], src: &Source) -> Option<Arc<Sounds>> {
    let (s, key) = (stage::current()?, sound_key(src));
    let last = s.edits().into_iter().rfind(|e| e.paths().iter().any(|p| files.iter().any(|f| norm(f) == norm(p))))?;
    if last.key == key { s.value_of(&key) } else { None }
}
/// A source's sounds as they will be.
pub fn sounds(data: &Path, src: &Source) -> Res<Arc<Sounds>> {
    match laid_sounds(&src.files(data)?, src) {
        Some(s) => Ok(s),
        None => src.open(data).map(Arc::new),
    }
}
/// A source with some of its sounds others. of.name: the source's name as people know it.
pub fn set_sounds(data: &Path, src: &Source, new: Sounds, of: &Of) -> Res<Laid> {
    let files = src.files(data)?;
    let (put, to) = (new.clone(), files.clone());
    let make = move || Ok(to.iter().cloned().zip(put.build()).collect());
    let e = Edit::new(sound_key(src), of.or(&src.name), files, make);
    // (it always can be made: not now, when only its files are wanted)
    Ok(now().put(e.kind("sound").page(of.page).value(new).large().last()))
}
/// New files of whole sources, made of the sounds as they were with the edits: what was replaced one by one is in them.
pub fn sound_files(files: Vec<(PathBuf, Held)>, label: Line, page: &'static str) -> Res<Laid> {
    let s = now();
    let mine: Vec<String> = files.iter().map(|f| norm(&f.0)).collect();
    s.together(|| {
        let gone: Vec<Laid> = s.edits().into_iter().filter(|e| e.key.starts_with("sound|") && e.paths().iter().all(|p| mine.contains(&norm(p)))).collect();
        drop_these(&s, &gone);
        lay(Edit::files(format!("sounds|{}", mine.join("|")), label, files).kind("sound").page(page))
    })
}

// ---- whole files -----------------------------------------------------------------------------------------------------------

/// Files kept out of memory while they are large.
pub fn held(files: Files) -> Res<Vec<(PathBuf, Held)>> {
    files.into_iter().map(|(p, b)| Ok((p.clone(), Held::new(b, &p)?))).collect()
}
/// Files put into the game as they are, as one edit. key: another than their names.
pub fn whole_files(files: Files, label: Line, kind: &'static str, page: &'static str, key: Option<String>) -> Res<Laid> {
    let key = key.unwrap_or_else(|| format!("file|{}", files.iter().map(|f| f.0.to_string_lossy()).collect::<Vec<_>>().join("|")));
    lay(Edit::files(key, label, held(files)?).kind(kind).page(page))
}

/// The skins the port adds on a model that another car has taken the place of: some of that one's.
fn port_skins_too(data: &Path, car: &str, made: &Files) -> Res<Files> {
    let (port, mut out) = (extra::of(data), Files::new());
    let pack = made.iter().find(|f| norm(&f.0) == norm(&under(data, CAR_TEXTURES)));
    let Some((_, b)) = pack.filter(|_| port.of_model(car).next().is_some()) else { return Ok(out) };
    let ts = tex::read_textures(b);
    let skins: Vec<&Texture> = (1..=9).filter_map(|k| ts.iter().rfind(|t| t.name.eq_ignore_ascii_case(&format!("{car}_SKIN{k}")))).collect();
    for c in port.of_model(car) {
        if let Some(p) = skins.get(c.number as usize % skins.len().max(1)).and_then(|t| tex::shown(t, b, 0)) {
            out.extend(port.files(data, c, &p)?);
        }
    }
    Ok(out)
}

/// A finished conversion (convert::convert, made below this edit's key) as an edit; on other shared files than it was made from
/// only the car's own parts go in. donor: the name of the car that comes.
pub fn converted(data: &Path, car: &str, mut made: Files, donor: &Line, of: &Of) -> Res<Laid> {
    let (car, data) = (car.to_uppercase(), data.to_path_buf());
    made.extend(port_skins_too(&data, &car, &made)?);
    let key = converted_key(&car);
    // (its own geometry and sound bank are nobody else's)
    let own = |p: &Path| p.extension().is_some_and(|e| ["geo", "msh", "msb", "pit"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let (before, was) = now().below(&key, || -> Res<_> {
        let was: Vec<(PathBuf, Option<Sum>)> = made.iter().filter(|f| !own(&f.0)).map(|f| (f.0.clone(), digest(&f.0))).collect();
        Ok((stage::read(&under(&data, GLOBALB))?, was))
    })?;
    let label = line!("%s instead of %s", donor, of.or(&car));
    let paths = made.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    let made: Vec<(PathBuf, stage::Bytes)> = made.into_iter().map(|(p, b)| (p, Arc::new(b))).collect();
    let make = move || {
        if was.iter().all(|(p, d)| digest(p) == *d) {
            return Ok(made.iter().map(|(p, b)| (p.clone(), b.to_vec())).collect());
        }
        convert::carried_over(&data, &car, &made, &before, &mut |_| ())
    };
    lay(Edit::new(key, label, paths, make).kind("models").page(of.page))
}
/// The key of the conversion of that car.
pub fn converted_key(car: &str) -> String {
    format!("convert|{}", car.to_uppercase())
}

// ---- back to the original ----------------------------------------------------------------------------------------------------

/// The edit is about that car (its folder in capitals, its car types) and nothing else.
fn about(e: &Edit, car: &str, types: &[String]) -> bool {
    let mut k = e.key.split('|');
    let (kind, of) = (k.next().unwrap_or_default(), k.next().unwrap_or_default());
    match kind {
        "physics" | "menu" => types.iter().any(|t| t == of),
        "colour" => types.iter().any(|t| t.eq_ignore_ascii_case(of)),
        "model" | "convert" | "restore" | "engine" | "paint" | "colourback" => of == car,
        "pictures" => [CAR_TEXTURES, GLOBALB, extra::EXE].iter().any(|r| of.ends_with(&r.to_uppercase())) && k.all(|n| n.strip_prefix(car).is_some_and(|r| r.starts_with('_'))),
        _ => false,
    }
}
pub fn car_edits(car: &str, types: &[String]) -> Vec<Laid> {
    let car = car.to_uppercase();
    now().edits().into_iter().filter(|e| about(e, &car, types)).collect()
}
fn drop_these(s: &Stage, gone: &[Laid]) {
    s.drop_keys(&gone.iter().map(|e| &e.key[..]).collect::<Vec<_>>());
}

/// A car as the original has it: its edits dropped, and what was saved of it put back. False: there was nothing.
pub fn car_back(data: &Path, car: &str, types: &[String], of: &Of, log: &mut dyn FnMut(Line)) -> Res<bool> {
    let (s, up) = (now(), car.to_uppercase());
    s.together(|| {
        let gone = car_edits(car, types);
        drop_these(&s, &gone);
        let made = restore::restore_car(data, &up, log)?;
        if made.is_empty() {
            return Ok(!gone.is_empty());
        }
        let (paths, d, c) = (made.iter().map(|m| m.0.clone()).collect::<Vec<_>>(), data.to_path_buf(), up.clone());
        let e = Edit::new(format!("restore|{up}"), line!("%s as the original", of.or(car)), paths, move || restore::restore_car(&d, &c, &mut |_| ()));
        lay(e.kind("models").page(of.page))?;
        Ok(true)
    })
}

/// Game files as the original has them: the edits of only them dropped, the original's bytes over the rest. False: there was
/// nothing.
pub fn file_back(data: &Path, rels: &[String], label: Line, kind: &'static str, page: &'static str) -> Res<bool> {
    let s = now();
    let paths: Vec<PathBuf> = rels.iter().map(|r| under(data, r)).collect();
    let mine: Vec<String> = paths.iter().map(|p| norm(p)).collect();
    s.together(|| {
        let only = |e: &Laid| { let p = e.paths(); !p.is_empty() && p.iter().all(|p| mine.contains(&norm(p))) };
        let gone: Vec<Laid> = s.edits().into_iter().filter(only).collect();
        drop_these(&s, &gone);
        let mut disk = Files::new();
        for p in paths.iter().filter(|p| p.is_file() || orig(p).is_file()) {
            let b = stage::original(p)?;
            if b != stage::read(p)? {
                disk.push((p.clone(), b.to_vec()));
            }
        }
        if disk.is_empty() {
            return Ok(!gone.is_empty());
        }
        let mut names: Vec<String> = rels.iter().map(|r| r.replace('\\', "/").to_uppercase()).collect();
        names.sort();
        whole_files(disk, label, kind, page, Some(format!("file|{}", names.join("|"))))?;
        Ok(true)
    })
}
