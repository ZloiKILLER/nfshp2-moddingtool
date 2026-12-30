//! The models outside the cars and the tracks: the cars' dashboards (CARS\<CAR>\DASHGEOM.geo), the menus' (FRONTEND\FRONTB:
//! the platform, the car cover, the track select's small tracks), the race's (GLOBAL\INGAMEB: the spike belt, the smoke bomb,
//! the rocket, the roadblock barrel, the shaking bushes, the ticket book, the markers, the drivers and cops) and the
//! cut-scenes' people (GLOBAL\CHARACTERSA).
//!
//! Each of these files holds its solid lists at its top, as a track does, so it is read and rebuilt as one (every one rebuilds
//! byte for byte) and an OBJ goes in as it does for a car or a track. The pictures come from the packs the game has loaded when
//! it draws them: the file's own, the cars', the global ones and the drivers'.

use crate::assets::{self, Pictures, Rebuilt};
use crate::geometry::Solid;
use crate::history::{base_name, under};
use crate::obj::{self, Materials, ObjMesh, Parts, texture_label};
use crate::track::Track;
use crate::{Line, Res, line, stage};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const FIXED: [(&str, &str); 3] = [
    ("FRONTEND/FRONTB.BUN", "the menus: platform, car cover, the track select's tracks"),
    ("GLOBAL/INGAMEB.BUN", "the race: spikes, smoke bomb, rocket, barrel, bushes, ticket book, markers, drivers"),
    ("GLOBAL/CHARACTERSA.geo", "the cut-scenes' drivers and cops"),
];
const PICTURES: [&str; 8] = [
    "CARS/TEXTURES.tex", "GLOBAL/GLOBALB.BUN", "GLOBAL/INGAMEB.BUN", "GLOBAL/DRIVTEX.tex", "FRONTEND/FRONTB.BUN", "GLOBAL/HUDTEX.tex", "GLOBAL/DYNTEX.tex",
    // the shaking bushes draw the loaded track's own leaves (BRANCH01, ST_LEAVES6T): shown here with track 11's
    "TRACKS/TEX11LOCATION.tex",
];

/// The files with models, and what they are.
pub fn files(data: &Path) -> Vec<(String, Line)> {
    let mut out: Vec<(String, Line)> = FIXED.iter().filter(|f| under(data, f.0).is_file()).map(|f| (f.0.into(), Line::from(f.1))).collect();
    let mut cars: Vec<String> = fs::read_dir(data.join("CARS")).into_iter().flatten().flatten()
        .filter(|d| d.path().join("DASHGEOM.geo").is_file()).map(|d| d.file_name().to_string_lossy().into_owned()).collect();
    cars.sort();
    out.extend(cars.into_iter().map(|c| (format!("CARS/{c}/DASHGEOM.geo"), line!("the %s's dashboard in the cockpit view", c))));
    out
}
pub fn load(data: &Path, rel: &str) -> Res<Track> {
    Track::read(&stage::read(&under(data, rel))?)
}
/// The file's own packs first, then the ones the game has loaded.
pub fn pictures(data: &Path, rel: &str) -> Res<Pictures> {
    let mut all = vec![rel.to_string()];
    all.extend(PICTURES.iter().filter(|p| **p != rel).map(|p| p.to_string()));
    Pictures::of_files(data, &all)
}

/// What a list says of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub name: String,
    pub triangles: usize,
    pub points: usize,
    /// Its pictures, by the alphabet.
    pub pictures: String,
}
pub fn told(s: &Solid, pics: &Pictures) -> Told {
    let names: BTreeSet<String> = s.textures.iter().map(|h| texture_label(Some(*h), &pics.names)).collect();
    Told {
        name: s.full_name(),
        triangles: s.strips.iter().map(|st| st.triangles().count()).sum(),
        points: s.strips.iter().map(|st| st.verts.len()).sum(),
        pictures: names.into_iter().collect::<Vec<_>>().join(", "),
    }
}

/// A name for the folder it is saved in: BARCHETTA_DASHGEOM, FRONTB, INGAMEB, CHARACTERSA.
pub fn stem(rel: &str) -> String {
    let base = base_name(rel.as_ref());
    let base = base.rsplit_once('.').map_or(&base[..], |b| b.0);
    let mut parts = rel.split(['/', '\\']);
    match (parts.next(), parts.next()) {
        (Some(c), Some(car)) if c.eq_ignore_ascii_case("CARS") => format!("{car}_{base}"),
        _ => base.into(),
    }
}
/// OUT/<stem>/<stem>.obj (the models, or those named in `only`), .mtl and textures/*.png.
pub fn export(data: &Path, rel: &str, out: &Path, only: Option<&HashSet<String>>, bare: bool, log: &mut dyn FnMut(Line)) -> Res<PathBuf> {
    let (t, pics) = (load(data, rel)?, pictures(data, rel)?);
    let (name, all) = (stem(rel), t.solids());
    let list: Vec<&Solid> = all.into_iter().filter(|s| only.is_none_or(|o| o.contains(&s.full_name()))).collect();
    let out = out.join(&name);
    fs::create_dir_all(&out)?;
    let (mtl, mut mats) = (format!("{name}.mtl"), Materials::new());
    let to = out.join(format!("{name}.obj"));
    let count = list.len();
    assets::save(to.clone(), obj::obj_text(&obj::objects_of(list), &pics.names, &mtl, &mut mats))?;
    let used = assets::save_mtl(&out.join(&mtl), &mats, &pics, bare)?;
    let n = if bare { 0 } else { assets::save_pictures(&out, &used, &pics)? };
    log(line!("%s: %d models, %d pictures -> %s", rel, count, n, to.display().to_string()));
    Ok(to)
}

/// The models an OBJ names made again; nothing is written.
pub fn rebuild(data: &Path, rel: &str, file: &Path) -> Res<Rebuilt> {
    rebuild_from(data, rel, obj::read_obj(file)?)
}
pub fn rebuild_from(data: &Path, rel: &str, mesh: ObjMesh) -> Res<Rebuilt> {
    let path = under(data, rel);
    let (old, hashes) = (stage::read(&path)?, pictures(data, rel)?.hashes);
    let mut t = Track::read(&old)?;
    let before = assets::packets(&t);
    let lines = obj::import_obj(&mut t, mesh, &hashes, None)?;
    let changed: Vec<String> = assets::changed_names(&t, &before).into_iter().map(|c| c.0).collect();
    let mut new = old.to_vec();
    if !changed.is_empty() {
        new = t.build();
        Track::read(&new)?; // it has to read back
    }
    Ok(Rebuilt { path, old, new, changed, lines, hashes })
}
