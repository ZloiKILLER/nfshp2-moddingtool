//! What is over the PS2's room and how full it is: against the Python tool (golden/limits.json).

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use common::Game;
use hp2::limits::{self, Level, Meter, Mode, Of};
use hp2::stage::{Edit, Held, Stage, use_stage};
use hp2::{iso, line, tex};
use real::{data, disc, golden, none_differ};
use serde::Deserialize;
use std::sync::Arc;

type Shown = (String, String, String, String, Vec<(String, u64)>, bool);
#[derive(Deserialize)]
struct Case {
    what: String,
    issues: Vec<(String, String, bool)>,
    meters: Vec<Shown>,
    warnings: Vec<String>,
}
#[derive(Deserialize)]
struct Golden {
    names: Vec<String>,
    cases: Vec<Case>,
    sizes: Vec<String>,
}

fn jukebox(names: &[String]) -> Vec<u8> {
    let size = 64 + 96 * names.len();
    let mut b = vec![0; 32 + size];
    b[16..20].copy_from_slice(&(size as u32).to_le_bytes());
    b[32..36].copy_from_slice(&(names.len() as u32).to_le_bytes());
    for (i, n) in names.iter().enumerate() {
        let at = 32 + 64 + 96 * i + 12;
        b[at..at + n.len()].copy_from_slice(n.as_bytes());
    }
    b
}
fn shown(page: &str, m: &Meter) -> Shown {
    let level = match m.level() {
        Level::Ok => "ok",
        Level::Warn => "warn",
        Level::Over => "over",
    };
    let parts = m.parts.iter().map(|(n, k)| (n.to_string(), *k)).collect();
    (page.into(), m.label.to_string(), m.text().to_string(), level.into(), parts, m.port)
}

#[test]
fn what_is_over_the_ps2s_room() {
    let Some(from) = data() else { return };
    let want: Golden = golden("limits");
    let g = Game::new();
    std::fs::remove_dir_all(&g.data).unwrap();
    let look = |want: &Case| {
        let got: Vec<_> = limits::check(&g.data, None, Mode::Ps2).into_iter().map(|i| (i.path, i.what.to_string(), i.port)).collect();
        assert_eq!(got, want.issues, "{}", want.what);
        let pages = [("Cars", Of::Cars(Some("911turbo".into()))), ("Cars", Of::Cars(None)), ("Textures", Of::Textures("GLOBAL/HUDTEX.tex".into())),
                     ("Menu screens", Of::Screens), ("Sounds", Of::Sounds), ("Music", Of::Music(None)),
                     ("Music", Of::Music(Some(golden::<Golden>("limits").names))), ("Underground car", Of::Donor)];
        let got: Vec<Shown> = pages.iter().flat_map(|(page, of)| limits::meters(&g.data, of, Mode::Ps2).iter().map(|m| shown(page, m)).collect::<Vec<_>>()).collect();
        assert_eq!(got.len(), want.meters.len());
        none_differ(&want.what, got.len(), got.iter().zip(&want.meters).filter(|(a, b)| a != b).map(|(a, b)| format!("{a:?}\n   wants {b:?}")).collect());
        let got: Vec<String> = iso::ps2_warnings(&g.data).unwrap().iter().map(|l| l.to_string()).collect();
        assert_eq!(got, want.warnings.iter().map(|w| w.replace('\\', "/")).collect::<Vec<_>>());
    };
    let (hud, common) = (disc(&from, "GLOBAL/HUDTEX.tex"), disc(&from, "SOUND/COMMON.MSH"));
    g.put("GLOBAL/GLOBALB.BUN", &disc(&from, "GLOBAL/GLOBALB.BUN"));
    g.put("GLOBAL/HUDTEX.tex", &hud);
    g.put("CARS/TEXTURES.tex", &hud);
    g.put("FRONTEND/TSELECT.tex", &disc(&from, "FRONTEND/TSELECT.tex"));
    g.put("CARS/AAA/GEOMETRY.geo", &[b'.'; 1000]);
    g.put("CARS/BBB/GEOMETRY.geo", &[b'.'; 1000]);
    g.put("SOUND/JUKEBOXM.JBC", &jukebox(&want.names[..3]));
    g.put("index.txt", b"");
    let mut com = 0;
    for f in std::fs::read_dir(from.join("SOUND")).unwrap() {
        let f = f.unwrap().file_name().to_string_lossy().into_owned();
        let up = f.to_uppercase();
        // (the F50's engine is in: the game this was made on had it under its hash)
        if (["U1E", "NEWE"].iter().any(|m| up.starts_with(m)) && !up.starts_with("NEWETESTAROSA.")) || !(up.ends_with(".MSH") || up.ends_with(".MSB")) {
            continue;
        }
        let b = disc(&from, &format!("SOUND/{f}"));
        if up == "COMMON.MSB" {
            com = b.len();
        }
        g.put(&format!("SOUND/{f}"), if up.ends_with("MSH") { b.to_vec() } else { vec![b'.'; b.len()] }.as_slice());
    }
    look(&want.cases[0]);

    let mut big = hud.to_vec();
    let own: Vec<_> = tex::read_textures(&hud).into_iter().filter(|t| t.parent == 0).take(3).collect();
    assert_eq!(own.iter().map(|t| t.name.clone()).collect::<Vec<_>>(), want.sizes);
    for (t, (w, h)) in own.iter().zip([(2048u16, 64u16), (1024, 1024), (64, 32)]) {
        big[t.rec_at + 0x24..t.rec_at + 0x28].copy_from_slice(&[w.to_le_bytes(), h.to_le_bytes()].concat());
    }
    for (rel, b) in [("GLOBAL/HUDTEX.tex", big), ("CARS/AAA/GEOMETRY.geo", vec![b'.'; 4 << 20]), ("CARS/BBB/GEOMETRY.geo", vec![b'.'; 3 << 20]),
                     ("SOUND/JUKEBOXM.JBC", jukebox(&want.names)), ("SOUND/COMMON.MSB", vec![b'.'; com + 5000])] {
        g.put(&format!("{rel}.orig"), &g.read(rel).unwrap());
        g.put(rel, &b);
    }
    g.put("SOUND/U1EAAA.MSB", &vec![b'.'; 700000]);
    g.put("SOUND/U1EAAA.MSH", &common);
    look(&want.cases[1]);
}

#[test]
fn a_change_not_saved_counts() {
    let g = Game::new();
    let stage = Arc::new(Stage::default());
    use_stage(Some(stage.clone()));
    assert_eq!(limits::check(&g.data, None, Mode::Ps2), []);
    let lay = |rel: &str, b: Vec<u8>| {
        let p = g.path(rel);
        stage.put(Edit::files(rel, line!("an edit"), vec![(p.clone(), Held::new(b, &p).unwrap())]));
    };
    lay(common::GEO, vec![b'.'; 6 << 20]);
    let all = ["Rock"; 33].iter().enumerate().map(|(i, g)| format!("a-{i}-b-{g}-1")).collect::<Vec<_>>();
    lay("SOUND/JUKEBOXM.JBC", jukebox(&all));
    let said: Vec<String> = limits::check(&g.data, None, Mode::Ps2).iter().map(|i| i.line().to_string()).collect();
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[0].starts_with("SOUND/JUKEBOXM.JBC: 33 tracks in Rock") && said[0].ends_with(" (PS2 only; the port takes it)"), "{}", said[0]);
    assert!(said[2].starts_with("CARS: the car files grew by 6.0 MB"), "{}", said[2]);
    // the names as a page has them count before the file's
    assert_eq!(limits::check(&g.data, Some(&all[..3]), Mode::Ps2).len(), 1);
    // the same for the port: 128 MB, and any number of tunes
    assert_eq!(limits::check(&g.data, None, Mode::Port), []);
    let m = limits::meters(&g.data, &Of::Cars(None), Mode::Port);
    assert_eq!((m[0].room, m[0].used(), m[0].level()), (128 << 20, (24 << 20) + (6 << 20) - 8, Level::Ok));
    assert_eq!(m[0].text().to_string(), "30.00 of 128.00 MB · the game itself and what the car files grew by");
    assert!(limits::meters(&g.data, &Of::Music(None), Mode::Port).is_empty());
    lay(common::GEO, vec![b'.'; 105 << 20]);
    let said: Vec<String> = limits::check(&g.data, None, Mode::Port).iter().map(|i| i.line().to_string()).collect();
    assert!(said.len() == 1 && said[0].starts_with("CARS: the car files grew by 105.0 MB, the game has 128 MB"), "{said:?}");
    assert_eq!(limits::meters(&g.data, &Of::Cars(None), Mode::Port)[0].level(), Level::Over);
    stage.drop_all();
    assert_eq!(limits::check(&g.data, None, Mode::Ps2), []);
    use_stage(None);
}
