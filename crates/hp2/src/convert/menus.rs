//! The car's name in the menus: its pictures and its texts.

use super::Out;
use crate::donor::{Car, MenuNames, Specs};
use crate::pic::Pic;
use crate::restore::{self, FRONTB};
use crate::stage;
use crate::stats::{Spec, Stats};
use crate::tex::{self, Texture};
use crate::text::{self, LangFile};
use crate::{Line, Res, car, line};

/// x, y, w, h.
type Rect = [usize; 4];
/// The car select's name picture (CARLOGO_<CAR>, 832x80: the maker small over the model, left-aligned) is drawn at most 200 of
/// 255 opaque on the disc; here the stock names lie (x 2..15, 60 to 75 high).
const LOGO: (Rect, u32) = ([6, 5, 820, 70], 200);
/// The maker's badge (<CAR>, 256x256) fills most of its square.
const BADGE: Rect = [16, 16, 224, 224];
/// The car select strip icon's picture inside its frame (64x40), less its cut corner: x + y below this is the frame.
const STRIP: (Rect, usize) = ([3, 3, 58, 34], 20);
/// What the badge lies on there: the game's own icon inside (THUMBNAIL_UNKNOWN's grey).
const GROUND: [u8; 4] = [75, 75, 75, 255];

/// The box of the texels that show (alpha over `than`): from and past the end.
fn shown(p: &Pic, than: u8) -> Option<([usize; 2], [usize; 2])> {
    let seen = p.pixels().enumerate().filter(|(_, c)| c[3] > than).map(|(i, _)| [i % p.w, i / p.w]);
    seen.fold(None, |b: Option<([usize; 2], [usize; 2])>, at| {
        let (lo, hi) = b.unwrap_or((at, at));
        Some(([lo[0].min(at[0]), lo[1].min(at[1])], [hi[0].max(at[0] + 1), hi[1].max(at[1] + 1)]))
    })
}
/// A part of the picture; what is outside it is clear.
fn cut(p: &Pic, x: i64, y: i64, w: usize, h: usize) -> Pic {
    let mut out = Pic::plain(w, h, [0; 4]);
    for v in 0..h {
        for u in 0..w {
            let (x, y) = (x + u as i64, y + v as i64);
            if x >= 0 && y >= 0 && (x as usize) < p.w && (y as usize) < p.h {
                out.px[(v * w + u) * 4..][..4].copy_from_slice(&p.at(x as usize, y as usize));
            }
        }
    }
    out
}
/// What shows of a picture, close cut.
pub fn content(p: &Pic) -> Pic {
    match shown(p, 8) {
        Some((lo, hi)) => cut(p, lo[0] as i64, lo[1] as i64, hi[0] - lo[0], hi[1] - lo[1]),
        None => p.clone(),
    }
}
fn even(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// A see-through picture with what shows of p scaled to fit the box, in its middle by height; `centre`: by width too.
fn fitted(p: &Pic, w: usize, h: usize, [x, y, bw, bh]: Rect, centre: bool, most: u32) -> Pic {
    let c = content(p);
    let k = (bw as f64 / c.w as f64).min(bh as f64 / c.h as f64);
    let (nw, nh) = (even(c.w as f64 * k).max(1) as usize, even(c.h as f64 * k).max(1) as usize);
    let c = c.scaled(nw, nh).map(|[r, g, b, a]| [r, g, b, (a as u32 * most / 255) as u8]);
    let (x, y) = (x + if centre { (bw - nw) / 2 } else { 0 }, y + (bh - nh) / 2);
    let mut out = Pic::plain(w, h, [0; 4]);
    for v in 0..nh {
        out.px[((y + v) * w + x) * 4..][..nw * 4].copy_from_slice(&c.px[v * nw * 4..][..nw * 4]);
    }
    out
}

/// CARLOGO_<CAR>HP made for a new name: the HP picture is the plain name with a decor to its right (a red line from the name to
/// the NFS letters at the end). That decor (the HP picture right of the plain name) goes over the new name where it stands; a
/// longer new name shortens the line from its left end, the letters stay.
fn with_decor(name: &Pic, base: &Pic, hp: &Pic) -> Pic {
    let end = |p: &Pic, gap: usize| shown(p, 8).map_or(0, |s| s.1[0] - 1 + gap);
    let start = end(base, 4).max(end(name, 12));
    let mut out = name.clone();
    for y in 0..out.h {
        for x in start..hp.w {
            out.px[(y * out.w + x) * 4..][..4].copy_from_slice(&hp.at(x, y));
        }
    }
    out
}

/// The strip icon: the game's own frame round the middle band of the maker's badge, cut as wide as the badge and as high as the
/// inside allows (as the game's own icons are close cuts of their makers' badges), on the game's grey.
fn strip_icon(frame: &Pic, badge: &Pic) -> Option<Pic> {
    let ([x0, y0, w, h], corner) = STRIP;
    let (lo, hi) = shown(badge, 16)?;
    let wide = hi[0] - lo[0];
    let (tall, mid) = ((wide * h) as f64 / w as f64, (lo[1] + hi[1]) as f64 / 2.0);
    let (top, end) = (even(mid - tall / 2.0), even(mid + tall / 2.0));
    let mut pic = Pic::plain(w, h, GROUND);
    pic.lay(&cut(badge, lo[0] as i64, top, wide, (end - top) as usize).scaled(w, h), 0, 0);
    let mut out = frame.clone();
    for (x, y) in (y0..y0 + h).flat_map(|y| (x0..x0 + w).map(move |x| (x, y))).filter(|(x, y)| x + y >= corner) {
        let c = pic.at(x - x0, y - y0);
        out.px[(y * frame.w + x) * 4..][..3].copy_from_slice(&c[..3]);
    }
    Some(out)
}

/// The car select's pictures made the donor's: CARLOGO_<car type> (and its HP version's, with its decor) from the donor game's
/// name picture, <CAR> (the maker's badge) from its maker's. A badge other cars show too (BMWZ8 shows BMWM5's pixels) stays: it
/// would change theirs.
pub fn pictures(out: &mut Out, car: &str, donor: &Car, log: &mut dyn FnMut(Line)) -> Res<()> {
    let path = out.path(FRONTB);
    if !path.is_file() {
        log(line!("menus: no %s, the name pictures stay", FRONTB));
        return Ok(());
    }
    let (logo, badge) = donor.menu_pictures();
    let (mut buf, was) = (out.now(FRONTB)?, restore::source(&path)?);
    let (now, old) = (tex::read_textures(&buf), tex::read_textures(&was));
    let find = |ts: &[Texture], n: &str| ts.iter().rfind(|t| t.name.eq_ignore_ascii_case(n)).cloned();
    let own = |n: &str| find(&now, n).filter(|t| t.parent == 0);
    let of_disc = |n: &str| find(&old, n).and_then(|t| tex::decode(&t, &was));
    let mut done: Vec<String> = Vec::new();
    let mut put = |buf: &mut Vec<u8>, t: &Texture, p: &Pic| -> Res<()> {
        tex::replace(buf, t, p, None, &now)?;
        done.push(t.name.clone());
        Ok(())
    };
    let shows = |who: &[String]| line!(if who.len() > 1 { "%s show it too" } else { "%s shows it too" }, who.join(", "));
    let types = restore::type_names(out.data, car)?;
    let main = format!("CARLOGO_{}", types[0]);
    match logo {
        Some(logo) => {
            if let Some(t) = own(&main) {
                let name = fitted(&logo, t.width, t.height, LOGO.0, false, LOGO.1);
                put(&mut buf, &t, &name)?;
                for hp in types[1..].iter().map(|t| format!("CARLOGO_{t}")) {
                    if let (Some(t), Some(base), Some(hp)) = (own(&hp), of_disc(&main), of_disc(&hp)) {
                        put(&mut buf, &t, &with_decor(&name, &base, &hp))?;
                    }
                }
            }
        }
        None => log(line!("menus: %s has no name picture in its game, %s stays", &donor.name, main)),
    }
    let Some(badge) = badge else {
        let make = Some(donor.make()).filter(|m| !m.is_empty()).unwrap_or("?".into());
        log(line!("menus: %s's maker (%s) has no badge in its game, %s stays", &donor.name, make, car));
        return finish(out, buf, done, donor, log);
    };
    if let Some(t) = own(car) {
        let sharing: Vec<String> = now.iter().filter(|k| k.parent == t.hash).map(|k| k.name.clone()).collect();
        if sharing.is_empty() {
            put(&mut buf, &t, &fitted(&badge, t.width, t.height, BADGE, true, 255))?;
        } else {
            log(line!("menus: the badge %s stays: %s", car, shows(&sharing)));
        }
    }
    if let Some((h, others)) = restore::thumbnail(&buf, &types)? {
        let icon = now.iter().find(|t| t.hash == h && t.parent == 0 && (t.width, t.height) == (64, 40));
        if let Some((t, frame)) = icon.and_then(|t| Some((t, of_disc(&t.name)?))) {
            if !others.is_empty() {
                log(line!("menus: the strip icon %s stays: %s", &t.name, shows(&others)));
            } else if let Some(p) = strip_icon(&frame, &badge) {
                put(&mut buf, t, &p)?;
            }
        }
    }
    finish(out, buf, done, donor, log)
}
fn finish(out: &mut Out, buf: Vec<u8>, done: Vec<String>, donor: &Car, log: &mut dyn FnMut(Line)) -> Res<()> {
    if !done.is_empty() {
        out.put(FRONTB, buf);
        log(line!("menus: %s from %s's", done.join(", "), &donor.name));
    }
    Ok(())
}

/// The figures as the language shows them: in English 0-60 mph and bhp; the others 0-100 km/h (a little longer), the French and
/// Swedish power in metric horsepower; the French decimal comma. As HP2's own rows.
fn figures(s: &Specs, lang: &str) -> [(Spec, String); 4] {
    let kph = if even(s.top_mph) == 155 { 250 } else { even(s.top_mph * 1.609344) };
    let mut time = format!("{:.1}", if lang == "ENGLISH" { s.zero_to_60 } else { s.zero_to_60 * 1.025 });
    if lang == "FRENCH" {
        time = time.replace('.', ",");
    } else if lang != "ENGLISH" {
        time = time.strip_suffix(".0").map(String::from).unwrap_or(time);
    }
    let power = if ["FRENCH", "SWEDISH"].contains(&lang) { s.bhp * 1.0139 } else { s.bhp };
    [(Spec::ZeroToSixty, time), (Spec::TopMph, even(s.top_mph).to_string()), (Spec::TopKph, kph.to_string()), (Spec::Bhp, even(power).to_string())]
}

/// Underground's names carry an article in some languages ("la Nissan 350Z"); HP2's never do ("BMW M5").
fn no_article(s: &str) -> &str {
    match s.split_once(' ') {
        Some((a, rest)) if a.chars().all(|c| c.is_alphabetic()) && a.to_lowercase() == a && !a.is_empty() => rest,
        _ => s,
    }
}
/// Every word with a capital.
pub fn title(s: &str) -> String {
    let mut inside = false;
    s.chars().map(|c| {
        let c = if inside { c.to_ascii_lowercase() } else { c.to_ascii_uppercase() };
        inside = c.is_alphabetic();
        c
    }).collect()
}

/// The full and short names of the car and its HP version made the donor's, from its game's own texts in each language (English
/// where a language has none or the game's letters cannot show it), and with specs its 0-60, top speed and power. Only rows of
/// the car's own: a shared one would change the others.
pub fn texts(out: &mut Out, car: &str, donor: &Car, names: bool, specs: Option<&Specs>, log: &mut dyn FnMut(Line)) -> Res<()> {
    let mut stats = Stats::load(out.data, stage::read)?;
    for (lang, f) in &mut stats.texts {
        if let Some(b) = out.made(&text::lang_path(out.data, lang)) {
            *f = LangFile::read(b)?;
        }
    }
    let (rows, kept) = restore::menu_rows(&stats, car);
    for (t, others) in &kept {
        let why = if others.is_empty() { "it shows another car's".into() } else { others.join(", ") };
        log(line!("menus: %s has no texts of its own (%s), they stay", t, why));
    }
    if rows.is_empty() {
        return Ok(());
    }
    let theirs = if names { donor.menu_texts() } else { Vec::new() };
    let said = |lang: &str| theirs.iter().find(|m| m.lang == lang);
    let short = said("ENGLISH").and_then(|m| m.short.clone()).unwrap_or_else(|| donor.name.clone());
    let make = donor.make();
    let made_up = if make.is_empty() || make == "GENERIC" { short.clone() } else { format!("{} {short}", title(&make)) };
    let full = said("ENGLISH").and_then(|m| m.full.clone()).unwrap_or(made_up);
    for (lang, f) in &mut stats.texts {
        let mut want: Vec<(Spec, Vec<u8>)> = Vec::new();
        if names {
            type Of = fn(&MenuNames) -> &Option<String>;
            for (key, of, english) in [(Spec::FullName, (|m| &m.full) as Of, &full), (Spec::ShortName, |m| &m.short, &short)] {
                let own = said(lang).and_then(|m| of(m).as_ref());
                let fits = |s: &String| text::from_text(no_article(s), f.cyrillic).ok();
                want.extend(own.into_iter().chain([english]).filter(|s| !s.is_empty()).find_map(fits).map(|b| (key, b)));
            }
        }
        for (key, s) in specs.iter().flat_map(|s| figures(s, lang)) {
            want.extend(text::from_text(&s, f.cyrillic).ok().map(|b| (key, b)));
        }
        let mut changed = false;
        for (ids, (key, b)) in rows.iter().flat_map(|r| want.iter().map(move |w| (r, w))) {
            if let Some(t) = f.texts.get_mut(&ids[*key as usize]).filter(|t| *t != b) {
                t.clone_from(b);
                changed = true;
            }
        }
        if changed {
            out.put_at(text::lang_path(out.data, lang), f.build());
        }
    }
    let mut done = Vec::new();
    if names {
        done.push(line!("names %s / %s", full, short));
    }
    if let Some(s) = specs {
        done.push(line!("specs %g bhp, 0-60 %s s, %g mph", s.bhp, crate::line::repr(s.zero_to_60), s.top_mph));
    }
    let group: Vec<String> = car::types_of(&stats.records, car).iter().map(|r| r.name()).filter(|n| !kept.iter().any(|k| k.0 == *n)).collect();
    let langs = out.files.iter().filter(|f| f.0.extension().is_some_and(|e| e == "lang")).count();
    log(line!("menus: %s now: %s, in %d languages", Line::joined(group.into_iter().map(Line::plain), " and "), Line::joined(done, "; "), langs));
    Ok(())
}
