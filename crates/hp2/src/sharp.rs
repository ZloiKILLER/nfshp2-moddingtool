//! Pictures the PC port draws sharper than the game's: data\replace\<name>.png takes the place of the picture of that name
//! when it is a whole number of times its size. The menus and the HUD draw a picture as large as it is in the game's file, so
//! a larger one there comes out larger; one in data\replace keeps its place and only gets sharper. The disc has no such folder.

use crate::history::{base_name, rel_to, under};
use crate::pic::Pic;
use crate::stage;
use crate::tex::{self, Texture};
use crate::{Line, Res, fault, line};
use std::path::{Path, PathBuf};

const FOLDER: &str = "replace";
/// The port reads any size; past this a picture of the menus only takes memory.
const MOST: usize = 4096;

/// The name the port looks a picture up by: small letters, all but letters, digits and . _ - turned to _.
pub fn name_of(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c.to_ascii_lowercase() } else { '_' }).collect()
}
pub fn rel_of(name: &str) -> String {
    format!("{FOLDER}/{}.png", name_of(name))
}
/// The sharper picture of that name, when there is one.
pub fn path_of(data: &Path, name: &str) -> Option<PathBuf> {
    let p = under(data, &rel_of(name));
    stage::exists(&p).then_some(p)
}
pub fn read(data: &Path, name: &str) -> Option<Pic> {
    Pic::decode(&stage::read(&path_of(data, name)?).ok()?).ok().map(|p| p.0)
}
/// How many times the game's picture one of w by h is to be: a whole number, as the port takes it; 1: not a larger one.
pub fn times(t: &Texture, w: usize, h: usize) -> usize {
    let k = (w as f64 / t.width as f64).max(h as f64 / t.height as f64).round() as usize;
    k.min(MOST / t.width.max(t.height).max(1)).max(1)
}
/// The files whose pictures are drawn at the size they have in the file.
pub fn is_interface(rel: &str) -> bool {
    crate::screens::PICTURE_FILES.iter().any(|f| f.eq_ignore_ascii_case(rel))
}

/// The PNG for data\replace of a player's picture for texture t of a game file, and what to say of it.
pub fn made(data: &Path, t: &Texture, buf: &[u8], file: &Path) -> Res<(PathBuf, Vec<u8>, Line)> {
    let (pic, own_alpha) = Pic::read(file).map_err(|e| fault!("%s: cannot be read (%s)", base_name(file), e))?;
    let k = times(t, pic.w, pic.h);
    let mut p = pic.scaled(t.width * k, t.height * k);
    if let Some(was) = (!own_alpha).then(|| tex::decode(t, buf)).flatten().filter(|w| w.min_alpha() < 250) {
        let alpha = was.map(|c| [c[3]; 4]).scaled(p.w, p.h);
        p.px.iter_mut().skip(3).step_by(4).zip(alpha.px.iter().skip(3).step_by(4)).for_each(|(a, b)| *a = *b);
    }
    let to = under(data, &rel_of(&t.name));
    let said = line!("%s: %dx%d in the port, the game's picture stays %dx%d (%s)", &t.name, p.w, p.h, t.width, t.height, rel_to(&to, data));
    Ok((to, p.png_bytes()?, said))
}
