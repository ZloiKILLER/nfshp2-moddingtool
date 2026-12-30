//! The commands without a window:
//!
//!     ModTool cars GAME                          the cars and their parts
//!     ModTool export-car GAME CAR OUT            OUT/CAR/CAR.obj (parts), CAR_whole.obj, .mtl, textures/*.png;
//!                                                --bare, --solids A,B, --skins 1,3|all, --lod A..D
//!     ModTool import-car GAME CAR FILE.obj       the parts the OBJ has, rebuilt; --solids A,B, --dry-run
//!     ModTool export-textures GAME FILE OUT      every picture of a file as PNG (FILE e.g. CARS/TEXTURES.tex)
//!     ModTool import-textures GAME FILE PNG...   PNGs (or folders of them) back by name, any size;
//!                                                --keep-size, --256 (16 colours made 256 with a new size), --dry-run
//!     ModTool export-sounds GAME OUT             every sound as WAV: OUT/Effects/<BANK>, Music, Speech/<LANGUAGE>
//!     ModTool import-sounds GAME FOLDER          such a tree (or any part of it) back, by name; --dry-run
//!     ModTool restore GAME FILE|CAR              the original back
//!     ModTool unpack-disc FILE.iso FOLDER       a PS2 disc image of the game as a game folder
//!     ModTool build-disc GAME FILE.iso NEW.iso   a disc image of the game as it is now; FILE.iso is its original
//!     ModTool verify GAME                        every car read, written and read again, and through OBJ and back

use crate::win;
use hp2::assets::{self, CarExport, Skins};
use hp2::geometry::{Geometry, Solid};
use hp2::obj::read_obj;
use hp2::{Line, Res, disc, fault, history, iso, sound, stage};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const COMMANDS: [&str; 11] = ["cars", "export-car", "import-car", "export-textures", "import-textures", "export-sounds", "import-sounds", "restore",
                              "unpack-disc", "build-disc", "verify"];

/// The answer's code; none: these are no command, the window is wanted.
pub fn run(args: &[String]) -> Option<i32> {
    let first = args.first()?;
    let help = ["--help", "-h", "/?", "help"].contains(&first.as_str());
    if !help && !COMMANDS.contains(&first.as_str()) {
        return None;
    }
    win::attach_console();
    if help {
        print!("{}", include_str!("cli.rs").lines().take_while(|l| l.starts_with("//!")).map(|l| l[3..].to_string() + "\n").collect::<String>());
        return Some(0);
    }
    Some(match command(first, Words::read(&args[1..])) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}

/// What follows a command: its plain words, and its --names with their values.
#[derive(Debug, PartialEq)]
struct Words {
    plain: Vec<String>,
    named: BTreeMap<String, String>,
}
impl Words {
    fn read(args: &[String]) -> Words {
        let mut w = Words { plain: Vec::new(), named: BTreeMap::new() };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let Some(name) = a.strip_prefix("--") else {
                w.plain.push(a.clone());
                continue;
            };
            let (name, value) = match name.split_once('=') {
                Some((n, v)) => (n, v.to_string()),
                None if ["solids", "skins", "lod"].contains(&name) => (name, it.next().cloned().unwrap_or_default()),
                None => (name, String::new()),
            };
            w.named.insert(name.into(), value);
        }
        w
    }
    /// The plain words, as many as the command takes; `more`: or more.
    fn need(&self, names: &[&str], more: bool, known: &[&str]) -> Res<()> {
        if let Some(n) = self.named.keys().find(|n| !known.contains(&n.as_str())) {
            return Err(fault!("unknown option --%s", n));
        }
        let n = self.plain.len();
        if n < names.len() || (n > names.len() && !more) {
            return Err(fault!("this command needs: %s", names.join(" ")));
        }
        Ok(())
    }
    fn has(&self, name: &str) -> bool {
        self.named.contains_key(name)
    }
    fn list(&self, name: &str) -> Option<Vec<String>> {
        self.named.get(name).map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
    }
}
fn log(l: Line) {
    println!("{l}");
}
fn command(what: &str, w: Words) -> Res<i32> {
    let known: &[&str] = match what {
        "export-car" => &["solids", "bare", "skins", "lod"],
        "import-car" => &["solids", "dry-run"],
        "import-sounds" => &["dry-run"],
        "import-textures" => &["dry-run", "keep-size", "256"],
        _ => &[],
    };
    let names: &[&str] = match what {
        "cars" | "verify" => &["GAME"],
        "export-car" => &["GAME", "CAR", "OUT"],
        "import-car" => &["GAME", "CAR", "FILE.obj"],
        "export-textures" => &["GAME", "FILE", "OUT"],
        "import-textures" => &["GAME", "FILE", "PNG"],
        "export-sounds" => &["GAME", "OUT"],
        "import-sounds" => &["GAME", "FOLDER"],
        "unpack-disc" => &["FILE.iso", "FOLDER"],
        "build-disc" => &["GAME", "FILE.iso", "NEW.iso"],
        _ => &["GAME", "WHAT"],
    };
    w.need(names, what == "import-textures", known)?;
    let arg = |i: usize| w.plain[i].as_str();
    if what == "unpack-disc" {
        disc::unpack(Path::new(arg(0)), Path::new(arg(1)), &mut log, &|_, _| ())?;
        return Ok(0);
    }
    let data = assets::data_dir(Path::new(arg(0)))?;
    match what {
        "cars" => {
            for c in assets::car_folders(&data) {
                let g = Geometry::read(&stage::read(&assets::car_file(&data, &c)?)?)?;
                let solids = g.solids();
                let n: i32 = solids.iter().map(|s| s.counts()[3]).sum();
                println!("{c:<14} {:3} parts {n:6} triangles", solids.len());
            }
        }
        "export-car" => {
            let lod = w.named.get("lod").map_or("A", |s| s).to_uppercase();
            let lod = match lod.as_str() {
                "A" | "B" | "C" | "D" => lod.chars().next().unwrap(),
                _ => return Err(fault!("--lod is A, B, C or D")),
            };
            let skins = match w.named.get("skins").map(|s| s.trim().to_lowercase()) {
                None => Skins::Default,
                Some(s) if s == "all" => Skins::All,
                Some(s) => Skins::These(s.split(',').map(|n| n.trim().parse()).collect::<Result<_, _>>().map_err(|_| fault!("--skins is numbers with commas between them, or all"))?),
            };
            assets::export_car(&data, arg(1), Path::new(arg(2)), &CarExport { only: w.list("solids"), bare: w.has("bare"), skins, lod }, &mut log)?;
        }
        "import-car" => {
            let r = assets::rebuild_car(&data, arg(1), read_obj(Path::new(arg(2)))?, w.list("solids").as_deref())?;
            r.lines.iter().cloned().for_each(log);
            println!("{}: {} -> {} bytes, {} solids changed", arg(1), r.old.len(), r.new.len(), r.changed.len());
            write(&data, vec![(r.path, r.new)], w.has("dry-run"))?;
        }
        "export-textures" => {
            let all = assets::export_textures(&assets::resolve(&data, arg(1))?, Path::new(arg(2)))?;
            println!("{} pictures in {}", all.len(), arg(2));
        }
        "import-textures" => {
            let files: Vec<PathBuf> = w.plain[2..].iter().flat_map(|p| assets::pictures_of(Path::new(p))).collect();
            let r = assets::import_pictures(&data, arg(1), &files, !w.has("keep-size"), w.has("256"))?;
            r.lines.iter().cloned().for_each(log);
            write(&data, r.files, w.has("dry-run"))?;
        }
        "export-sounds" => _ = sound::export_all(&data, Path::new(arg(1)), &mut log)?,
        "import-sounds" => _ = sound::import_tree(&data, Path::new(arg(1)), &mut |f| write(&data, f, w.has("dry-run")), &mut log)?,
        "restore" => {
            let p = Path::new(arg(1));
            let path = if p.is_file() { p.to_path_buf() } else { assets::resolve(&data, arg(1)).or_else(|_| assets::car_file(&data, arg(1)))? };
            for p in history::restore_files([path], "restore")? {
                println!("{} is the original again", p.display());
            }
        }
        "build-disc" => {
            for l in iso::ps2_warnings(&data)? {
                println!("warning: {l}");
            }
            let new = Path::new(arg(2));
            iso::build(Path::new(arg(1)), &data, new, &mut log, &|_, _| ())?;
            return Ok((iso::check(new, &data, &mut log, &|_, _| ())? > 0) as i32);
        }
        _ => return verify(&data),
    }
    Ok(0)
}
fn write(data: &Path, files: Vec<(PathBuf, Vec<u8>)>, dry: bool) -> Res<()> {
    let names: Vec<String> = files.iter().map(|f| history::rel_to(&f.0, data)).collect();
    if dry {
        println!("dry run, nothing written: {}", names.join(", "));
        return Ok(());
    }
    let done = history::write_files(files, "import")?;
    println!("{}", if done.is_empty() { "nothing to change".into() } else { format!("written: {}", names.join(", ")) });
    Ok(())
}

/// Every car: the original read and written back, and once through OBJ. The game is only read.
fn verify(data: &Path) -> Res<i32> {
    let tmp = std::env::temp_dir().join(format!("modtool_verify_{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;
    let mut bad = 0;
    for car in assets::car_folders(data) {
        let r = one(data, &car, &tmp);
        let ok = matches!(&r, Ok(s) if s.is_empty());
        bad += !ok as i32;
        println!("{car:<12} {}", match r {
            Ok(s) if s.is_empty() => "ok".into(),
            Ok(s) => format!("FAIL  {s}"),
            Err(e) => format!("FAIL  {e}"),
        });
    }
    let _ = std::fs::remove_dir_all(&tmp);
    println!("{}", if bad == 0 { "all cars ok".into() } else { format!("{bad} cars FAIL") });
    Ok((bad > 0) as i32)
}
fn one(data: &Path, car: &str, tmp: &Path) -> Res<String> {
    let path = assets::car_file(data, car)?;
    let was = stage::original(&path)?;
    let geo = Geometry::read(&was)?;
    if geo.write() != **was {
        return Ok("the file written back differs".into());
    }
    let how = CarExport { only: None, bare: true, skins: Skins::Default, lod: 'A' };
    let out = stage::originals(vec![(path.clone(), was.clone())], || -> Res<Vec<u8>> {
        let dir = assets::export_car(data, car, tmp, &how, &mut |_| {})?;
        Ok(assets::rebuild_car(data, car, read_obj(&dir.join(format!("{}.obj", car.to_uppercase())))?, None)?.new)
    })?;
    let back = Geometry::read(&out)?;
    let n = geo.solids().iter().zip(back.solids()).filter(|(a, b)| triangles(a) != triangles(b)).count();
    Ok(if n > 0 { format!("{n} parts differ after OBJ and back") } else { String::new() })
}
/// A part's triangles with their materials, each begun at its least corner, in order.
fn triangles(s: &Solid) -> Vec<String> {
    let mut out = Vec::new();
    for (e, st) in s.entries.iter().zip(&s.strips) {
        for t in st.triangles() {
            let mut k = t.map(|i| format!("{:?}", st.verts[i]));
            if k[0] == k[1] || k[1] == k[2] || k[0] == k[2] {
                continue;       // it draws nothing, and the way back drops it
            }
            let least = (0..3).min_by(|a, b| k[*a].cmp(&k[*b])).unwrap();
            k.rotate_left(least);
            let picture = usize::try_from(e.texture()).ok().and_then(|i| s.textures.get(i));
            out.push(format!("{picture:?} {} {} {}", e.flags(), st.light_material, k.join(" ")));
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(s: &str) -> Words {
        Words::read(&s.split(' ').map(String::from).collect::<Vec<_>>())
    }
    #[test]
    fn options_stand_anywhere() {
        let w = words("--dry-run G FILE a.png --256 b.png");
        assert_eq!(w.plain, ["G", "FILE", "a.png", "b.png"]);
        assert!(w.has("dry-run") && w.has("256") && !w.has("keep-size"));
        assert_eq!(words("G CAR out --solids A,B, --lod=c").list("solids"), Some(vec!["A".into(), "B".into()]));
        assert_eq!(words("G CAR out --solids A --lod=c").named["lod"], "c");
    }
    #[test]
    fn a_wrong_option_is_refused() {
        assert!(words("G --dry").need(&["GAME"], false, &["dry-run"]).is_err());
        assert!(words("G A").need(&["GAME"], false, &[]).is_err());
        assert!(words("G A").need(&["GAME"], true, &[]).is_ok());
    }
    #[test]
    fn a_folder_is_no_command() {
        assert_eq!(run(&["D:\\Game".into()]), None);
        assert_eq!(run(&[]), None);
    }
    /// One car of the game beside the sources, when there is one.
    #[test]
    fn a_car_is_the_same_through_obj_and_back() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../recompwin/data");
        if !data.join("index.txt").is_file() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("modtool_one_{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let r = one(&data, "BMWM5", &tmp).map_err(|e| e.to_string());
        std::fs::remove_dir_all(&tmp).unwrap();
        assert_eq!(r, Ok(String::new()));
    }
}
