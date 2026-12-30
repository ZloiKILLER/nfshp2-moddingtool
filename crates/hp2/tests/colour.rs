//! Colours added to a car type: their pictures, squares and records in GLOBALB, and the file as it was without them.

#[path = "common/real.rs"]
mod real;
use hp2::assets::{CAR_TEXTURES as TEX, GLOBALB as GLB};
use hp2::chunk::{all_chunks, bhash, i32_at};
use hp2::colour::{self, Gloss, Label, New, RADIO, UNSPOKEN, spoken};
use hp2::pic::Pic;
use hp2::tex::{self, Loose};
use hp2::{car, restore};
use real::{data, disc};

struct Game {
    glb: Vec<u8>,
    tex: Vec<u8>,
}
fn game() -> Option<Game> {
    let d = data()?;
    Some(Game { glb: disc(&d, GLB).to_vec(), tex: disc(&d, TEX).to_vec() })
}
impl Game {
    fn loose(&self, name: &str) -> Loose {
        Loose::of(&self.tex, &tex::read_textures(&self.tex).into_iter().find(|t| t.name == name).unwrap())
    }
    /// A copy of a car's skin 1 as the new number of a type.
    fn new(&self, model: &str, ctype: &str, number: i32, rgb: [u8; 3]) -> New {
        let pics = ["", "B"].map(|b| self.loose(&format!("{model}_SKIN1{b}"))).to_vec();
        New { ctype: ctype.into(), number, label: Label::new(&[rgb], None), pictures: pics }
    }
}
fn list(b: &[u8], t: &str) -> Vec<i8> {
    car::records(b).unwrap().iter().find(|r| r.name() == t).unwrap().available_skins()
}
fn decoded(b: &[u8], name: &str) -> Pic {
    tex::decode(tex::read_textures(b).iter().find(|t| t.name == name).unwrap(), b).unwrap()
}

#[test]
fn an_added_colour_reads_back() {
    let Some(g) = game() else { return };
    let b = colour::add(&g.glb, &g.new("CLK_GTR", "CLK_GTR", 3, [200, 20, 20])).unwrap();
    assert_eq!(list(&b, "CLK_GTR"), [1, 3]);
    assert_eq!(list(&b, "CLK_GTRHP"), [2]);
    assert_eq!(colour::added(&b).unwrap(), [("CLK_GTR".to_string(), 3)]);
    for (new, was) in [("CLK_GTR_SKIN3", "CLK_GTR_SKIN1"), ("CLK_GTR_SKIN3B", "CLK_GTR_SKIN1B")] {
        assert_eq!(decoded(&b, new), decoded(&g.tex, was));
        assert_eq!(tex::read_textures(&b).iter().find(|t| t.name == new).unwrap().hash, bhash(new));
    }
    let l = colour::label_of(&b, "CLK_GTR", 3).unwrap().unwrap();
    assert_eq!((&l.name[..], l.paint), ("Red", UNSPOKEN));
    // its own square, all of the colour seen
    let square = tex::read_textures(&b).into_iter().find(|t| t.hash == l.square).unwrap();
    assert_eq!((square.width, square.height, square.parent), (16, 16, 0));
    assert!(tex::decode(&square, &b).unwrap().pixels().all(|c| c[..3] == [200, 20, 20]));
}

#[test]
fn everything_else_of_the_file_stays_at_round_places() {
    let Some(g) = game() else { return };
    let mut b = g.glb.clone();
    for n in 3..12 {
        b = colour::add(&b, &g.new("CLK_GTR", "CLK_GTR", n, [n as u8 * 9, 20, 20])).unwrap();
    }
    let (was, now) = (all_chunks(&g.glb).unwrap(), all_chunks(&b).unwrap());
    assert_eq!(now.last().unwrap().end(), b.len());
    // the same chunks, then ours
    assert_eq!(was.iter().map(|c| c.id).collect::<Vec<_>>(), now[..was.len()].iter().map(|c| c.id).collect::<Vec<_>>());
    assert_eq!(now[was.len()..].iter().map(|c| c.id).collect::<Vec<_>>(), [0, tex::PACK]);
    assert_eq!(now.last().unwrap().at % 128, 0);
    for (a, c) in was.iter().zip(&now) {
        assert!(a.id == 0 || a.at % 128 == c.at % 128, "{:08x}", a.id);
        if ![0, 0x34600, 0x34601].contains(&a.id) {
            assert_eq!(g.glb[a.at..a.end()], b[c.at..c.end()], "{:08x}", a.id);
        }
    }
    // the pixels lie at round places too
    let own: Vec<_> = tex::read_textures(&b).into_iter().filter(|t| t.rec_at > now.last().unwrap().at).collect();
    assert_eq!(own.len(), 9 * 3);
    assert!(own.iter().all(|t| t.base % 128 == 0 && t.image_at % 128 == 0 && t.palette_at % 128 == 0));
}

#[test]
fn without_its_colours_the_file_is_the_disc_s() {
    let Some(g) = game() else { return };
    let (a, c) = (g.new("CLK_GTR", "CLK_GTR", 3, [200, 20, 20]), g.new("BMWM5", "BMWM5", 9, [200, 20, 20]));
    let one = colour::add(&g.glb, &a).unwrap();
    let both = colour::add(&one, &c).unwrap();
    // in any order it is the same file, and one square does for the same colour
    assert!(both == colour::add(&colour::add(&g.glb, &c).unwrap(), &a).unwrap());
    assert_eq!(tex::read_textures(&both).len(), tex::read_textures(&g.glb).len() + 5);
    assert!(colour::remove(&both, "BMWM5", 9).unwrap() == one);
    assert!(colour::remove(&one, "CLK_GTR", 3).unwrap() == g.glb);
    assert!(colour::without(&both, "CLK_GTR").unwrap() == colour::add(&g.glb, &c).unwrap());
    assert!(colour::without(&g.glb, "CLK_GTR").unwrap() == g.glb);
}

#[test]
fn how_many_and_which_numbers() {
    let Some(g) = game() else { return };
    let mut b = g.glb.clone();
    assert_eq!((colour::free(&b, "CLK_GTR").unwrap(), colour::free(&b, "BMWM5").unwrap()), (9, 2));
    // the police and the traffic take no more
    assert_eq!((colour::free(&b, "CROWNVIC").unwrap(), colour::free(&b, "PARCELVAN").unwrap()), (0, 0));
    // the first number no car of the model has, nor a picture
    let next = |b: &[u8], m: &str| colour::next_number(b, &g.tex, m).unwrap();
    assert_eq!((next(&b, "CLK_GTR"), next(&b, "BMWM5"), next(&b, "BMWZ8"), next(&b, "SPIDER")), (3, 10, 7, 7));
    for k in 0..2 {
        assert_eq!(next(&b, "BMWM5"), 10 + k);
        b = colour::add(&b, &g.new("BMWM5", "BMWM5", 10 + k, [1, 2, 3])).unwrap();
    }
    assert_eq!(colour::free(&b, "BMWM5").unwrap(), 0);
    let said = colour::add(&b, &g.new("BMWM5", "BMWM5", 12, [1, 2, 3])).unwrap_err().to_string();
    assert_eq!(said, "BMWM5 has 10 colours, the most the game takes");
    assert!(colour::add(&b, &g.new("BMWM5COP", "BMWM5COP", 3, [1, 2, 3])).is_err());
    assert!(colour::add(&g.glb, &g.new("BMWM5", "BMWM5", 8, [1, 2, 3])).is_err());
    assert!(colour::remove(&b, "BMWM5", 1).is_err(), "the game's own");
}

#[test]
fn every_racing_car_filled_to_the_brim() {
    let Some(g) = game() else { return };
    let mut b = g.glb.clone();
    let types: Vec<(String, String)> = car::records(&b).unwrap().iter().map(|r| (r.name(), r.base_model())).collect();
    let mut n = 0;
    for (t, m) in &types {
        while colour::free(&b, t).unwrap() > 0 {
            let k = colour::next_number(&b, &g.tex, m).unwrap();
            b = colour::add(&b, &g.new(m, t, k, [k as u8 * 4, n as u8, 77])).unwrap();
            n += 1;
        }
    }
    assert_eq!(n, 291);
    let of = restore_infos(&b);
    // a record and two pictures for every number of every list
    for r in car::records(&b).unwrap() {
        for k in r.available_skins() {
            assert!(of.contains(&(r.number(), k as i32)), "{} {k}", r.name());
        }
    }
    assert_eq!(of.len(), 235 + 291);
    for (t, k) in colour::added(&b).unwrap() {
        b = colour::remove(&b, &t, k).unwrap();
    }
    assert!(b == g.glb);
}
fn restore_infos(b: &[u8]) -> Vec<(i32, i32)> {
    let c = all_chunks(b).unwrap().into_iter().find(|c| c.id == 0x34601).unwrap();
    let mut v: Vec<(i32, i32)> = b[c.body()..c.end()].chunks_exact(64).map(|r| (i32_at(r, 0), i32_at(r, 4))).collect();
    v.dedup();
    v
}

#[test]
fn the_police_name_only_the_colours_they_have_a_word_for() {
    // the ones offered, every one of them
    for s in &RADIO {
        let l = Label::new(&[s.rgb(), [1, 2, 3]], None);
        assert_eq!((&l.name[..], l.paint), (s.name, s.paint));
        // a shade beside it is one's own: no word for it, and it shines as that one does
        let [r, g, b] = s.rgb();
        let own = Label::new(&[[r, g, b + 2]], None);
        assert_eq!((own.paint, own.light), (UNSPOKEN, l.light), "{}", s.name);
        // and so it does when only its shine is changed later
        assert_eq!(own.lit(Gloss::Metallic, [r, g, b + 2]).light, l.lit(Gloss::Metallic, s.rgb()).light);
    }
    // the game has that for its police cars and its traffic
    let Some(g) = game() else { return };
    for (t, n) in [("CROWNVIC", 1), ("PARCELVAN", 1)] {
        assert_eq!(colour::label_of(&g.glb, t, n).unwrap().unwrap().paint, UNSPOKEN, "{t}");
    }
}

#[test]
fn how_a_colour_is_called_and_how_it_shines() {
    let light = |rgb: [u8; 3], gloss: Option<Gloss>| {
        let l = Label::new(&[rgb], gloss);
        (l.name.clone(), spoken(rgb).0.paint, colour::material(l.light).unwrap_or("?"))
    };
    assert_eq!(light([20, 20, 20], None), ("Black".into(), 1, "REGPAINTBLACK"));
    assert_eq!(light([240, 180, 30], None), ("Yellow".into(), 8, "REGPAINTYELLOW"));
    assert_eq!(light([150, 150, 150], None), ("Silver".into(), 32, "METPAINTSILVER"));
    assert_eq!(light([20, 40, 200], Some(Gloss::Plain)).2, "REGPAINTBLUE");
    assert_eq!(light([20, 40, 200], Some(Gloss::Metallic)).2, "METPAINTBLUE");
    assert_eq!(light([20, 40, 200], Some(Gloss::Pearl)).2, "PEARL");
    assert_eq!(light([100, 60, 30], None).0, "Brown");
    // bright ones of the picker have the names people give them
    for (rgb, name) in [
        ([255, 0, 0], "Red"), ([255, 120, 0], "Orange"), ([255, 255, 0], "Yellow"), ([0, 128, 0], "Green"), ([0, 255, 0], "Light Green"),
        ([0, 0, 255], "Blue"), ([100, 180, 255], "Light Blue"), ([128, 0, 128], "Purple"), ([255, 255, 255], "White"), ([0, 0, 0], "Black"),
        ([139, 69, 19], "Brown"), ([190, 150, 60], "Gold"), ([0, 0, 80], "Blue"), ([90, 0, 0], "Red"),
    ] {
        assert_eq!(spoken(rgb).0.name, name, "{rgb:?}");
    }
    // the gloss a light is of, the way back
    assert_eq!(Gloss::of(Label::new(&[[9, 9, 9]], Some(Gloss::Metallic)).light), Some(Gloss::Metallic));
    assert_eq!(Gloss::of(0x12345), None);
    // the ones offered: every name once, and each is called so itself
    assert_eq!(RADIO.iter().map(|s| s.paint).sum::<u32>(), 8191);
    assert!(RADIO.iter().all(|s| spoken(s.rgb()).0.name == s.name && spoken(s.rgb()).1 == s.gloss()));
    // the square of a paint with a stripe has both
    assert_ne!(Label::new(&[[200, 0, 0], [240, 240, 240]], None).square, Label::new(&[[200, 0, 0]], None).square);
}

#[test]
fn the_game_s_own_cars_are_called_as_the_game_calls_them() {
    let (Some(g), Some(d)) = (game(), data()) else { return };
    let (types, infos) = (car::records(&g.glb).unwrap(), all_chunks(&g.glb).unwrap().into_iter().find(|c| c.id == 0x34601).unwrap());
    let ts = tex::read_textures(&g.tex);
    let (mut bad, mut all, mut lights) = (Vec::new(), 0, 0);
    for t in types.iter().filter(|t| i32_at(&t.raw, 1336) == 0) {
        let m = t.base_model();
        let geo = hp2::geometry::Geometry::read(&disc(&d, &format!("CARS/{m}/GEOMETRY.geo"))).unwrap();
        let pic = |k: i32| {
            let t = ts.iter().find(|t| t.name == format!("{m}_SKIN{k}"))?;
            tex::decode(ts.iter().find(|p| p.hash == t.parent).unwrap_or(t), &g.tex).map(std::sync::Arc::new)
        };
        let names: Vec<String> = ts.iter().map(|t| t.name.clone()).collect();
        let skins = hp2::paint::Skins::new(&geo, &m, car::skins(&m, &names).into_iter().filter_map(|k| Some((k, pic(k)?))).collect());
        for r in g.glb[infos.body()..infos.end()].chunks_exact(64).filter(|r| i32_at(r, 0) == t.number()) {
            let k = i32_at(r, 4);
            let seen = skins.mains(k)[0].rgb.map(|c| c.saturating_mul(2));
            let (l, paint, light) = (Label::new(&[seen], None), i32_at(r, 40) as u32, hp2::chunk::u32_at(r, 44));
            let word = spoken(seen).0.paint;
            all += 1;
            lights += (l.light == light) as usize;
            if word != paint {
                bad.push(format!("{} {k} {seen:?}: {} and not {paint}", t.name(), l.name));
            }
        }
    }
    println!("{} of {all} called otherwise, {lights} lit alike:\n{}", bad.len(), bad.join("\n"));
    assert!(all == 149 && bad.len() <= 14 && lights >= 115, "{} {lights} of {all}", bad.len());
}

#[test]
fn a_repainted_colour_of_the_game_has_its_own_square() {
    let Some(g) = game() else { return };
    let l = Label::new(&[[10, 200, 100]], Some(Gloss::Pearl));
    let b = colour::relabel(&g.glb, "DIABLO", 2, &l).unwrap();
    // the car and its NFS Edition show the same picture
    let is = |t: &str| colour::label_of(&b, t, 2).unwrap().unwrap();
    assert_eq!((is("DIABLO"), is("DIABLOHP")), (l.clone(), l.clone()));
    assert!(tex::read_textures(&b).iter().any(|t| t.hash == l.square && t.parent == 0));
    assert!(colour::added(&b).unwrap().is_empty());
    // the game's own records again: the square goes
    let mut b = b;
    restore::skins_back(&mut b, &g.glb, "DIABLO").unwrap();
    assert!(colour::tidy(&b).unwrap() == g.glb);
}

#[test]
fn a_label_is_read_as_it_was_written() {
    let Some(g) = game() else { return };
    let l: Label = colour::label_of(&g.glb, "BMWM5", 1).unwrap().unwrap();
    assert!(colour::relabel(&g.glb, "BMWM5", 1, &l).unwrap() == g.glb);
}

#[test]
fn colours_of_two_mods_in_one_file() {
    use hp2::merge::{Wins, merge};
    let Some(g) = game() else { return };
    let physics = |b: &[u8]| {
        let mut b = b.to_vec();
        let r = car::records(&b).unwrap().into_iter().find(|r| r.name() == "ELISE").unwrap();
        b[r.at + 512..r.at + 516].copy_from_slice(&9.5f32.to_le_bytes());
        b
    };
    let clk = |n, c| g.new("CLK_GTR", "CLK_GTR", n, c);
    let (m5, red, blue) = (g.new("BMWM5", "BMWM5", 10, [10, 200, 20]), clk(3, [200, 20, 20]), clk(3, [20, 20, 200]));
    let painted = Label::new(&[[10, 200, 100]], Some(Gloss::Pearl));
    let mine = physics(&colour::add(&colour::add(&g.glb, &m5).unwrap(), &red).unwrap());
    let theirs = colour::relabel(&colour::add(&g.glb, &blue).unwrap(), "DIABLO", 2, &painted).unwrap();
    let all = colour::relabel(&physics(&colour::add(&colour::add(&colour::add(&g.glb, &m5).unwrap(), &red).unwrap(), &clk(4, [20, 20, 200])).unwrap()), "DIABLO", 2, &painted).unwrap();
    let m = merge(&g.glb, &mine, &theirs, Wins::Mine).unwrap();
    assert!(m.bytes == all && m.both.is_empty(), "{:?}", m.both);
    // the same colour in both is one
    assert!(merge(&g.glb, &mine, &colour::add(&g.glb, &red).unwrap(), Wins::Theirs).unwrap().bytes == mine);
    // a mod taken out again (what it was made from is the version with it): its colour goes, the others stay
    assert!(merge(&mine, &m.bytes, &g.glb, Wins::Mine).unwrap().bytes == {
        let left = colour::add(&g.glb, &clk(4, [20, 20, 200])).unwrap();
        colour::relabel(&left, "DIABLO", 2, &painted).unwrap()
    });
    // one side has none
    assert!(merge(&g.glb, &physics(&g.glb), &colour::add(&g.glb, &red).unwrap(), Wins::Mine).unwrap().bytes == physics(&colour::add(&g.glb, &red).unwrap()));
    // ten at the most: what is over is told
    let fill = |from: i32, n: i32, c: u8| (from..from + n).fold(g.glb.clone(), |b, k| colour::add(&b, &clk(k, [k as u8 * 5, c, c])).unwrap());
    let m = merge(&g.glb, &fill(3, 6, 10), &fill(3, 5, 200), Wins::Mine).unwrap();
    assert_eq!((list(&m.bytes, "CLK_GTR"), m.both), ((1..=11).filter(|k| *k != 2).collect(), vec!["CLK_GTR 6".to_string(), "CLK_GTR 7".to_string()]));
}
