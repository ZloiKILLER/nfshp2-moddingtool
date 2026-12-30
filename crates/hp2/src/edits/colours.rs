//! The edits of a car's colours: one painted another, one more, one gone, one as the original has it.
//!
//! A paint is kept as which main colour of the skin becomes which: laid again with others it is made from the skin as it was
//! before, never from its own work, so any number of tries costs nothing.

use super::*;
use crate::{car, line};
use crate::colour::{self, Gloss, Label, New};
use crate::geometry::Geometry;
use crate::paint::{Main, Rgb, Skins};
use crate::tex::Loose;

/// What becomes of a skin's main colours.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Paint {
    /// Main colours of the skin as it was, and what they become: numbers of the picture, half of what is seen.
    pub to: Vec<(Rgb, Rgb)>,
    /// None: as the game's cars of that colour have it (and what it was while the colours stay).
    pub gloss: Option<Gloss>,
}
impl Paint {
    fn same_colours(&self) -> bool {
        self.to.iter().all(|t| t.0 == t.1)
    }
    fn nothing(&self) -> bool {
        self.gloss.is_none() && self.same_colours()
    }
    pub fn of(&self, c: Rgb) -> Rgb {
        self.to.iter().find(|t| t.0 == c).map_or(c, |t| t.1)
    }
}
/// A colour added here: the skin it is a copy of, and its paint.
#[derive(Clone)]
struct Added(i32, Paint);

pub fn seen(c: Rgb) -> Rgb {
    c.map(|x| x.saturating_mul(2))
}
/// A colour as it is seen as the picture has it.
pub fn unseen(c: Rgb) -> Rgb {
    c.map(|x| x / 2)
}

fn paint_key(model: &str, number: i32) -> String {
    format!("paint|{}|{number}", model.to_uppercase())
}
fn added_key(ctype: &str, number: i32) -> String {
    format!("colour|{}|{number}", ctype.to_uppercase())
}
fn back_key(model: &str, number: i32) -> String {
    format!("colourback|{}|{number}", model.to_uppercase())
}
fn paths(data: &Path, model: &str) -> Res<[PathBuf; 3]> {
    Ok([under(data, CAR_TEXTURES), under(data, GLOBALB), assets::car_file(data, model)?])
}
/// The car types that show a model.
fn types(b: &[u8], model: &str) -> Res<Vec<String>> {
    Ok(car::records(b)?.iter().filter(|r| r.base_model().eq_ignore_ascii_case(model)).map(CarType::name).collect())
}

/// The large pictures of a model's skins in the game's files.
pub fn skins(data: &Path, model: &str) -> Res<Skins> {
    skins_with(data, model, None)
}
/// `with`: when that is a colour the port adds to the model, it is among them.
pub fn skins_with(data: &Path, model: &str, with: Option<i32>) -> Res<Skins> {
    let [t, g, geo] = paths(data, model)?;
    let head = format!("{}_SKIN", model.to_uppercase());
    let mut all = Vec::new();
    for p in [t, g].iter().filter(|p| stage::exists(p)) {
        let b = stage::read(p)?;
        let ts = tex::read_textures(&b);
        for t in &ts {
            let Some(k) = t.name.to_uppercase().strip_prefix(&head).and_then(|n| n.parse().ok()) else { continue };
            all.extend(tex::shown(t, &b, 0).map(|p| (k, Arc::new(p))));
        }
    }
    let port = extra::of(data);
    if let Some(c) = with.and_then(|k| port.colour(model, k)) {
        all.extend(port.picture(data, &c.pictures()[0]).map(|p| (c.number, Arc::new(p))));
    }
    all.sort_by_key(|s| s.0);
    all.dedup_by_key(|s| s.0);
    Ok(Skins::new(&Geometry::read(&stage::read(&geo)?)?, model, all))
}

/// A skin and the paint laid on it.
pub struct Shown {
    /// The edit the paint is of; none: there is no paint yet.
    key: Option<String>,
    /// The skins as they are without it, and which of them is painted.
    pub skins: Skins,
    pub of: i32,
    pub mains: Vec<Main>,
    pub paint: Paint,
    /// What SkinInfo has of it now (none: no car type has that number).
    pub label: Option<Label>,
}
impl Shown {
    pub fn picture(&self, p: &Paint) -> Option<Pic> {
        self.skins.repainted(self.of, &p.to)
    }
    /// The main colours with a paint, as they are seen.
    pub fn colours(&self, p: &Paint) -> Vec<Rgb> {
        self.mains.iter().map(|m| seen(p.of(m.rgb))).collect()
    }
    fn label(&self, p: &Paint, was: &Label) -> Label {
        told(&self.mains, p, was)
    }
    /// What the police would call it: nothing for a colour of one's own, a car of theirs or of the traffic.
    pub fn named(&self, p: &Paint) -> Option<&'static str> {
        let l = self.label(p, self.label.as_ref()?);
        colour::RADIO.iter().find(|s| s.paint == l.paint).map(|s| s.name)
    }
    /// How a paint would be lit.
    pub fn gloss(&self, p: &Paint) -> Option<Gloss> {
        Gloss::of(self.label(p, &self.label.clone().unwrap_or_default()).light)
    }
}
/// The main colours a label is made of, as they are seen with a paint: the first, and another that is not a trifle.
fn main_two(mains: &[Main], p: &Paint) -> Vec<Rgb> {
    mains.iter().enumerate().filter(|(i, m)| *i == 0 || m.share > 0.1).map(|(_, m)| seen(p.of(m.rgb))).collect()
}
/// The label of a copy of a skin that is not in the game: with the paint it has it is the port's own, or called by the word
/// nearest to it, as the game's cars are.
fn copied(mains: &[Main], p: &Paint, port: Option<&extra::Colour>) -> Label {
    let two = main_two(mains, p);
    if two.is_empty() || p.of(mains[0].rgb) != mains[0].rgb {
        return told(mains, p, &Label::default());
    }
    let l = port.map_or_else(|| Label::new(&two, None).worded(two[0]), |c| c.label(&two));
    p.gloss.map_or(l.clone(), |g| l.lit(g, two[0]))
}
/// The label of a paint: the old one while the main colour stays.
fn told(mains: &[Main], p: &Paint, was: &Label) -> Label {
    if mains.first().is_some_and(|m| p.of(m.rgb) != m.rgb) || was.name.is_empty() {
        let two = main_two(mains, p);
        if !two.is_empty() {
            return Label::new(&two, p.gloss);
        }
    }
    let main = mains.first().map_or([0; 3], |m| seen(p.of(m.rgb)));
    p.gloss.map_or(was.clone(), |g| was.lit(g, main))
}
fn label(b: &[u8], model: &str, number: i32) -> Res<Option<Label>> {
    for t in types(b, model)? {
        if let Some(l) = colour::label_of(b, &t, number)? {
            return Ok(Some(l));
        }
    }
    Ok(None)
}

/// A skin of a model as it will be, with the paint an edit has laid on it: that edit's, unless another picture was put over it.
pub fn colour(data: &Path, model: &str, number: i32) -> Res<Shown> {
    let (now_, b) = (skins_with(data, model, Some(number))?, stage::read(&under(data, GLOBALB))?);
    let label = label(&b, model, number)?;
    let is = now_.picture(number).ok_or_else(|| cant(fault!("%s has no skin %d", model, number)))?;
    let s = now();
    let mut keys = vec![paint_key(model, number)];
    keys.extend(types(&b, model)?.iter().map(|t| added_key(t, number)));
    for key in keys {
        let paint = s.value_of::<Paint>(&key).map(|p| (number, (*p).clone()));
        let Some((of, paint)) = paint.or_else(|| s.value_of::<Added>(&key).map(|a| (a.0, a.1.clone()))) else { continue };
        let skins = s.below(&key, || skins_with(data, model, Some(of)))?;
        if skins.repainted(of, &paint.to).is_some_and(|p| p == *is) {
            return Ok(Shown { key: Some(key), mains: skins.mains(of), skins, of, paint, label });
        }
    }
    Ok(Shown { key: None, mains: now_.mains(number), skins: now_, of: number, paint: Paint::default(), label })
}

/// The two files a skin's pictures are in, as they are being changed.
struct Work {
    files: [(PathBuf, Vec<u8>, bool); 2],
}
impl Work {
    fn new(data: &Path) -> Res<Work> {
        let read = |rel: &str| -> Res<_> { let p = under(data, rel); let b = stage::read(&p)?.to_vec(); Ok((p, b, false)) };
        Ok(Work { files: [read(CAR_TEXTURES)?, read(GLOBALB)?] })
    }
    fn glb(&mut self, b: Vec<u8>) {
        self.files[1].2 |= b != self.files[1].1;
        self.files[1].1 = b;
    }
    /// Where a texture is. What shows its pixels, or whose pixels it shows, has its own from then on, and looks as it did.
    fn find(&mut self, name: &str) -> Res<Option<(usize, Texture)>> {
        for (i, (_, b, changed)) in self.files.iter_mut().enumerate() {
            let ts = tex::read_textures(b);
            let Some(t) = ts.iter().rfind(|t| t.name.eq_ignore_ascii_case(name)) else { continue };
            let shared: Vec<Texture> = ts.iter().filter(|k| k.palette_size != 0 && (k.parent == t.hash || k.rec_at == t.rec_at && k.parent != 0)).cloned().collect();
            if shared.is_empty() {
                return Ok(Some((i, t.clone())));
            }
            tex::own_pixels(b, &shared)?;
            *changed = true;
            return Ok(tex::read_textures(b).into_iter().rfind(|t| t.name.eq_ignore_ascii_case(name)).map(|t| (i, t)));
        }
        Ok(None)
    }
    /// The skin's picture, and the small one of it.
    fn put(&mut self, model: &str, number: i32, p: &Pic) -> Res<()> {
        for end in ["", "B"] {
            let Some((i, t)) = self.find(&format!("{model}_SKIN{number}{end}"))? else { continue };
            let sized = if (p.w, p.h) == (t.width, t.height) { p.clone() } else { p.scaled(t.width, t.height) };
            self.files[i].2 |= tex::encode_into(&mut self.files[i].1, &t, &sized, false)? != "unchanged";
        }
        Ok(())
    }
    fn done(self) -> Files {
        self.files.into_iter().filter(|f| f.2).map(|f| (f.0, f.1)).collect()
    }
}

/// A skin of a model painted: by the edit that painted it already, or by a new one. None: the paint changes nothing.
pub fn set_colour(data: &Path, model: &str, number: i32, paint: &Paint, of: &Of) -> Res<Option<Laid>> {
    let is = colour(data, model, number)?;
    if let Some(ctype) = is.key.as_ref().and_then(|k| k.strip_prefix("colour|")).and_then(|k| k.split('|').next()) {
        return lay_added(data, model, ctype, number, is.of, paint, of, false).map(Some);
    }
    let (key, port) = (paint_key(model, number), extra::of(data));
    let port = port.colour(model, number).map(|c| (c.clone(), port.clone()));
    if paint.nothing() || port.is_some() && paint.same_colours() {
        now().drop_keys(&[&key]);
        return Ok(None);
    }
    let mut reads = paths(data, model)?.to_vec();
    let files: Vec<PathBuf> = match &port {
        Some((c, _)) => c.pictures().iter().map(|n| under(data, &sharp::rel_of(n))).collect(),
        None => reads.iter().take(2).skip(paint.same_colours() as usize).cloned().collect(),
    };
    reads.extend(port.is_some().then(|| files.clone()).into_iter().flatten());
    let (d, m, p) = (data.to_path_buf(), model.to_uppercase(), paint.clone());
    let make = move || {
        let s = skins_with(&d, &m, Some(number))?;
        if let Some((c, port)) = &port {
            let pic = s.repainted(number, &p.to).ok_or_else(|| cant(fault!("%s has no skin %d", &m, number)))?;
            return port.files(&d, c, &pic);
        }
        let mut w = Work::new(&d)?;
        if !p.same_colours() {
            let pic = s.repainted(number, &p.to).ok_or_else(|| cant(fault!("%s has no skin %d", &m, number)))?;
            w.put(&m, number, &pic)?;
        }
        let glb = &w.files[1].1;
        if let Some(was) = label(glb, &m, number)? {
            let new = colour::relabel(glb, &m, number, &told(&s.mains(number), &p, &was))?;
            w.glb(new);
        }
        Ok(w.done())
    };
    let s = now();
    s.together(|| {
        // (another picture lies over the one this key's edit painted: that work is not seen)
        if is.key.is_none() {
            s.drop_keys(&[&key]);
        }
        let make = ahead(&key, reads, make)?;
        let e = Edit::new(key, line!("colour %d of %s", number, of.or(model)), files, make);
        lay(e.kind("pictures").page(of.page).value(paint.clone())).map(Some)
    })
}

/// One more colour of a car type: a copy of a skin of its model, or of one the port adds, with a paint of its own. Answers its
/// number.
pub fn add_colour(data: &Path, ctype: &str, like: i32, paint: &Paint, of: &Of) -> Res<i32> {
    let (b, t) = (stage::read(&under(data, GLOBALB))?, stage::read(&under(data, CAR_TEXTURES))?);
    let model = record(&b, ctype)?.base_model().to_uppercase();
    let number = colour::next_number(&b, &t, &model).map_err(cant)?;
    lay_added(data, &model, ctype, number, like, paint, of, true)?;
    Ok(number)
}
#[allow(clippy::too_many_arguments)]
fn lay_added(data: &Path, model: &str, ctype: &str, number: i32, like: i32, paint: &Paint, of: &Of, new: bool) -> Res<Laid> {
    let (key, port) = (added_key(ctype, number), extra::of(data));
    let port = port.colour(model, like).cloned();
    let mut reads = paths(data, model)?.to_vec();
    reads.extend(port.iter().flat_map(|c| c.pictures()).map(|n| under(data, &sharp::rel_of(&n))));
    let (d, m, t, p) = (data.to_path_buf(), model.to_uppercase(), ctype.to_string(), paint.clone());
    let make = move || {
        let s = skins_with(&d, &m, Some(like))?;
        let pic = s.repainted(like, &p.to).ok_or_else(|| cant(fault!("%s has no skin %d", &m, like)))?;
        let mut w = Work::new(&d)?;
        let mut pictures = Vec::new();
        for end in ["", "B"] {
            // (in the shape of the skin it is a copy of, or of the car's first)
            for n in [like, 1] {
                let Some((i, t)) = w.find(&format!("{m}_SKIN{n}{end}"))? else { continue };
                let sized = if (pic.w, pic.h) == (t.width, t.height) { pic.clone() } else { pic.scaled(t.width, t.height) };
                pictures.push(Loose::of(&w.files[i].1, &t).drawn(&sized)?);
                break;
            }
        }
        // (the skins it is made after are only read)
        let b = stage::read(&under(&d, GLOBALB))?;
        let mains = s.mains(like);
        let l = label(&b, &m, like)?.map_or_else(|| copied(&mains, &p, port.as_ref()), |was| told(&mains, &p, &was));
        let b = colour::add(&b, &New { ctype: t.clone(), number, label: l, pictures }).map_err(cant)?;
        Ok(vec![(under(&d, GLOBALB), b)])
    };
    let s = now();
    let make = ahead(&key, reads, make)?;
    let e = Edit::new(key, line!("new colour %d of %s", number, of.or(ctype)), [under(data, GLOBALB)], make);
    let e = e.kind("pictures").page(of.page).value(Added(like, paint.clone()));
    if new {
        return lay(e);
    }
    // where it was: other edits may be about it
    let e = s.put(e);
    s.settle(&e).inspect_err(|_| s.take_back(&e))?;
    Ok(e)
}

/// The edits of one skin of a model alone.
fn of_skin(model: &str, number: i32) -> Vec<Laid> {
    let (up, keys) = (model.to_uppercase(), [paint_key(model, number), back_key(model, number)]);
    let picture = |k: &str| {
        let mut k = k.split('|');
        k.next() == Some("pictures") && k.next().is_some() && k.all(|n| skin_of(n).is_some_and(|s| s.0 == up && s.1 as i32 == number))
    };
    now().edits().into_iter().filter(|e| keys.contains(&e.key) || picture(&e.key)).collect()
}
/// An added colour gone, whether it was saved or not.
pub fn drop_colour(data: &Path, ctype: &str, number: i32, of: &Of) -> Res<()> {
    let (s, glb, key) = (now(), under(data, GLOBALB), added_key(ctype, number));
    let model = record(&stage::read(&glb)?, ctype)?.base_model();
    s.together(|| {
        drop_these(&s, &of_skin(&model, number));
        s.drop_keys(&[&key]);
        let there = |b: &[u8]| -> Res<bool> { Ok(colour::added(b)?.iter().any(|a| a.0.eq_ignore_ascii_case(ctype) && a.1 == number)) };
        if !there(&stage::read(&glb)?)? {
            return Ok(());
        }
        let (p, t) = (glb.clone(), ctype.to_string());
        let make = move || Ok(vec![(p.clone(), colour::remove(&stage::read(&p)?, &t, number).map_err(cant)?)]);
        let e = Edit::new(key.clone(), line!("colour %d of %s taken away", number, of.or(ctype)), [glb.clone()], make);
        lay(e.kind("pictures").page(of.page)).map(|_| ())
    })
}

/// The skin's pictures and records differ from the original's.
pub fn colour_changed(data: &Path, model: &str, number: i32) -> Res<bool> {
    let files = back(data, model, number)?;
    Ok(!files.is_empty())
}
/// What of a skin of the game differs from the original: the files with it put back.
fn back(data: &Path, model: &str, number: i32) -> Res<Files> {
    let port = extra::of(data);
    if let Some(c) = port.colour(model, number) {
        return port.back(data, c);
    }
    let mut w = Work::new(data)?;
    for (i, rel) in [CAR_TEXTURES, GLOBALB].iter().enumerate() {
        let p = under(data, rel);
        let was = stage::original(&p)?;
        if *was == w.files[i].1 {
            continue;
        }
        if i == 0 {
            restore::skin_back(&mut w.files[0].1, &was, model, number).map(|c| w.files[0].2 |= c)?;
        } else {
            let mut b = w.files[1].1.clone();
            restore::label_back(&mut b, &was, model, number)?;
            w.glb(colour::tidy(&b)?);
        }
    }
    Ok(w.done())
}
/// A skin of the game as the original has it. False: it was so.
pub fn colour_back(data: &Path, model: &str, number: i32, of: &Of) -> Res<bool> {
    let s = now();
    s.together(|| {
        let gone = of_skin(model, number);
        drop_these(&s, &gone);
        let made = back(data, model, number)?;
        if made.is_empty() {
            return Ok(!gone.is_empty());
        }
        let (d, m) = (data.to_path_buf(), model.to_string());
        let e = Edit::new(back_key(model, number), line!("colour %d of %s as the original", number, of.or(model)), made.into_iter().map(|f| f.0), move || back(&d, &m, number));
        lay(e.kind("pictures").page(of.page))?;
        Ok(true)
    })
}
