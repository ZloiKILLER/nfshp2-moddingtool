//! One more colour for each of the 44 cars that take them, as the window adds them, all in one game.

#[path = "common/mod.rs"]
mod common;
#[path = "common/real.rs"]
mod real;
use std::sync::Arc;

use common::Game;
use hp2::assets::{CAR_TEXTURES as TEX, GLOBALB as GLB};
use hp2::colour::{self, RADIO};
use hp2::edits::{self, Of, Paint, unseen};
use hp2::stage::{self, Stage};
use hp2::{car, tex};
use real::{data, disc, none_differ};

#[test]
fn every_racing_car_takes_a_colour_of_the_radio() {
    let Some(from) = data() else { return };
    let g = Game::new();
    let was = disc(&from, GLB);
    let cars: Vec<_> = car::records(&was).unwrap().into_iter().filter(|r| colour::free(&was, &r.name()).unwrap() > 0).collect();
    assert_eq!(cars.len(), 44);
    [GLB, TEX].into_iter().for_each(|r| g.put(r, &disc(&from, r)));
    for r in &cars {
        let rel = format!("CARS/{}/GEOMETRY.geo", r.base_model().to_uppercase());
        g.put(&rel, &disc(&from, &rel));
    }
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    let mut made = Vec::new();
    for (r, c) in cars.iter().zip(RADIO.iter().cycle()) {
        let (t, m, like) = (r.name(), r.base_model().to_uppercase(), r.default_skin());
        let main = edits::skins(&g.data, &m).unwrap().mains(like)[0].rgb;
        let paint = Paint { to: vec![(main, unseen(c.rgb()))], gloss: None };
        made.push((t.clone(), m, edits::add_colour(&g.data, &t, like, &paint, &Of::default()).unwrap(), c));
    }
    assert_eq!(s.edits().len(), 44);
    let now = stage::read(&g.data.join(GLB)).unwrap();
    let names: std::collections::HashSet<String> = tex::read_textures(&now).iter().map(|t| t.name.clone()).collect();
    let mut bad = Vec::new();
    for (t, m, k, c) in &made {
        let skins = edits::skins(&g.data, m).unwrap();
        let main = skins.mains(*k)[0].rgb;
        let label = colour::label_of(&now, t, *k).unwrap().unwrap();
        let list = car::records(&now).unwrap().into_iter().find(|r| r.name() == *t).unwrap().available_skins();
        let ok = (0..3).all(|i| main[i].abs_diff(unseen(c.rgb())[i]) <= 2) && label.paint == c.paint && list.contains(&(*k as i8))
            && colour::square_picture(&now, label.square).is_some() && names.contains(&format!("{m}_SKIN{k}B"));
        if !ok {
            bad.push(format!("{t} {k} {}: {main:?}, {label:?}, {list:?}", c.name));
        }
    }
    none_differ("cars", 44, bad);
    // and the disc's file again
    for (t, _, k, _) in made.iter().rev() {
        edits::drop_colour(&g.data, t, *k, &Of::default()).unwrap();
    }
    assert!(s.is_empty() && *stage::read(&g.data.join(GLB)).unwrap() == *was);
    stage::use_stage(None);
}
