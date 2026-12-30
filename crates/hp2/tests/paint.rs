//! A skin's paint made another: what is told as paint, and that nothing else changes.
#[path = "common/real.rs"]
mod real;

use hp2::paint::{Body, Rgb, Skins, mains, repaint};
use hp2::pic::Pic;
use rayon::prelude::*;
use real::{data, none_differ};
use std::sync::Arc;

const RED: Rgb = [70, 0, 10];
const GREY: Rgb = [80, 80, 80];
const BLUE: Rgb = [10, 20, 90];

/// A made-up skin of 64x40: 48 columns the model paints, and 16 of its seats.
const W: usize = 64;
const H: usize = 40;
fn body() -> Body {
    let painted: Vec<bool> = (0..W * H).map(|i| i % W < 48).collect();
    let other = painted.iter().map(|p| !p).collect();
    Body::new(W, H, painted, other)
}
/// `paint` everywhere, a seam (two thirds of it), a red lamp, a dark grille, and grey seats with a patch of `paint`.
fn skin(paint: Rgb) -> Pic {
    let seam = paint.map(|c| (c as u32 * 2 / 3) as u8);
    let px = (0..W * H).flat_map(|i| {
        let (x, y) = (i % W, i / W);
        let c = match (x, y) {
            (48.., _) => if (52..56).contains(&x) && (10..14).contains(&y) { paint } else { [30, 30, 30] },
            (20, _) => seam,
            (30..36, 5..11) => [140, 0, 0],
            (5..15, 25..35) => [12, 12, 12],
            _ => paint,
        };
        [c[0], c[1], c[2], 254]
    });
    Pic::new(W, H, px.collect())
}
fn at(p: &Pic, x: usize, y: usize) -> Rgb {
    let c = p.at(x, y);
    [c[0], c[1], c[2]]
}
fn near(a: Rgb, b: Rgb, most: i32) -> bool {
    (0..3).all(|k| (a[k] as i32 - b[k] as i32).abs() <= most)
}

#[test]
fn the_paint_changes_and_its_seams_with_it() {
    for from in [RED, GREY, BLUE] {
        for to in [[20, 90, 30], [120, 120, 120], [8, 8, 8], [127, 100, 0]] {
            let p = repaint(&skin(from), &body(), &[(from, to)], 16);
            assert_eq!(at(&p, 2, 2), to);
            assert!(near(at(&p, 20, 20), to.map(|c| (c as u32 * 2 / 3) as u8), 2), "{from:?} -> {to:?}: the seam is {:?}", at(&p, 20, 20));
        }
    }
}
#[test]
fn lamps_grilles_and_seats_stay() {
    for from in [RED, GREY, BLUE] {
        let (was, p) = (skin(from), repaint(&skin(from), &body(), &[(from, [20, 90, 30])], 16));
        for (what, x, y) in [("lamp", 33, 8), ("grille", 10, 30), ("seat", 60, 30), ("a patch of a seat", 54, 12)] {
            assert_eq!(at(&p, x, y), at(&was, x, y), "{from:?}: {what}");
        }
        assert_eq!(p.at(33, 8)[3], 254);
    }
}
#[test]
fn a_paint_made_itself_changes_nothing() {
    for c in [RED, GREY, BLUE] {
        assert!(repaint(&skin(c), &body(), &[(c, c)], 16) == skin(c));
    }
}
#[test]
fn one_of_two_colours_changes_alone() {
    let mut p = skin(RED);
    for y in 0..20 {
        for x in 0..12 {
            p.px[(y * W + x) * 4..][..3].copy_from_slice(&GREY);
        }
    }
    let said: Vec<Rgb> = mains(&p, &body()).iter().map(|m| m.rgb).collect();
    assert_eq!(said, [RED, GREY]);
    let q = repaint(&p, &body(), &[(GREY, BLUE)], 16);
    assert_eq!((at(&q, 5, 5), at(&q, 40, 20)), (BLUE, RED));
    let q = repaint(&p, &body(), &[(RED, BLUE)], 16);
    assert_eq!((at(&q, 5, 5), at(&q, 40, 20)), (GREY, BLUE));
    // both at once, each the other's
    let q = repaint(&p, &body(), &[(RED, GREY), (GREY, RED)], 16);
    assert_eq!((at(&q, 5, 5), at(&q, 40, 20)), (RED, GREY));
}
#[test]
fn no_more_colours_than_the_picture_has_room_for() {
    let mut p = skin(GREY);
    for (i, c) in p.px.chunks_exact_mut(4).enumerate().filter(|(i, _)| i % W >= 48) {
        c[..3].copy_from_slice(&[(i % 13) as u8 * 9, 20, 20]);
    }
    let q = repaint(&p, &body(), &[(GREY, BLUE)], 16);
    let n: std::collections::BTreeSet<[u8; 4]> = q.pixels().collect();
    assert!(n.len() <= 16, "{}", n.len());
    assert_eq!(at(&q, 2, 2), BLUE);
}

// ---- the game's own cars ---------------------------------------------------------------------------------------------------

fn skins(car: &str) -> Option<Skins> {
    let d = data()?;
    let geo = hp2::geometry::Geometry::read(&real::disc(&d, &format!("CARS/{car}/GEOMETRY.geo"))).unwrap();
    let pics = hp2::assets::Pictures::of_cars(&d).unwrap();
    let all = pics.skins(car).into_iter().filter_map(|k| {
        let p = pics.shared(hp2::chunk::bhash(&format!("{car}_SKIN{k}")))?;
        Some((k, p))
    });
    Some(Skins::new(&geo, car, all.collect::<Vec<(i32, Arc<Pic>)>>()))
}
fn said(car: &str, k: i32) -> Option<Vec<Rgb>> {
    Some(skins(car)?.mains(k).iter().map(|m| m.rgb).collect())
}

#[test]
fn a_cars_main_colours() {
    if data().is_none() {
        return;
    }
    let of = |car, k| said(car, k).unwrap();
    assert_eq!(of("CLK_GTR", 1), [[65, 65, 65]]);
    assert_eq!(of("CLK_GTR", 2)[..3], [[8, 8, 24], [106, 41, 0], [156, 156, 156]]);
    assert_eq!(of("CORVETTE", 6)[..2], [[148, 98, 24], [131, 131, 131]]);
    assert_eq!(of("CORVETTECOP", 1), [[10, 10, 11], [131, 131, 131]]);
    // four shades of one paint; a dark grille that every colour of the car has is no paint
    assert_eq!(of("BMWM5", 1).len(), 1);
    assert_eq!(of("CHALLENGE", 3), [[75, 0, 12]]);
    assert_eq!(of("DIABLO", 1), [[118, 91, 20]]);
}
#[test]
fn a_silver_car_is_painted_as_its_red_one_is() {
    let Some(s) = skins("911TURBO") else { return };
    let red = s.mains(4)[0].rgb;
    let made = s.repainted(1, &[(s.mains(1)[0].rgb, red)]).unwrap();
    // the picture the game itself has for that colour
    let game = s.picture(4).unwrap();
    let off = made.pixels().zip(game.pixels()).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 24)).count();
    assert!(off * 100 < made.w * made.h, "{off} texels are another colour");
}
/// The seats of this car are the paint's colour in all of its skins, black ones too.
#[test]
fn seats_in_the_paint_s_colour_follow_it() {
    let Some(s) = skins("HOLDEN") else { return };
    // yellow, black and green as its silver and its red one
    for (from, to) in [(1, 5), (4, 5), (3, 2), (5, 1), (6, 2)] {
        let made = s.repainted(from, &[(s.mains(from)[0].rgb, s.mains(to)[0].rgb)]).unwrap();
        let game = s.picture(to).unwrap();
        // the seats, the bench and a door: x 0..120, y 215..320
        let seats = (215..320).flat_map(|y| (0..140).map(move |x| (x, y)));
        let off = seats.filter(|(x, y)| (0..3).any(|k| at(&made, *x, *y)[k].abs_diff(at(&game, *x, *y)[k]) > 24)).count();
        println!("{from} as {to}: {off}");
        assert!(off < 120 * 105 / 20, "{from} as {to}: {off} texels of the seats are another colour");
    }
}
/// Every skin of every car, given five colours: the paint is the colour asked for, and what the model has under other lights
/// (seats, glass, lamps) stays as it was.
#[test]
fn every_skin_of_the_game() {
    let Some(d) = data() else { return };
    let one = |car: &String| {
        let (mut bad, s) = (Vec::new(), skins(car).unwrap());
        let least = s.numbers().iter().filter_map(|k| Some(s.mains(*k).first()?.share)).fold(1.0, f64::min);
        for k in s.numbers() {
            let (was, main) = (s.picture(k).unwrap(), s.mains(k));
            let Some(m) = main.first() else {
                bad.push(format!("{car} {k}: no paint"));
                continue;
            };
            for to in [[90, 0, 8], [8, 24, 100], [120, 96, 0], [127, 127, 127], [6, 6, 6]] {
                let p = s.repainted(k, &[(m.rgb, to)]).unwrap();
                let share = s.share(&p, to);
                // (a black car's grille has the paint's colour, the same car's in another colour has not)
                if share + 0.02 < m.share.min(least) {
                    bad.push(format!("{car} {k} -> {to:?}: {:.2} of the body, {:.2} was the paint's", share, m.share));
                }
                let moved = s.moved_elsewhere(&was, &p) - s.elsewhere(&was, m.rgb);
                if moved > 0.07 {
                    bad.push(format!("{car} {k} -> {to:?}: {:.1} % of what is no paint changed", moved * 100.0));
                }
            }
        }
        bad
    };
    let cars = hp2::assets::car_folders(&d);
    let bad: Vec<String> = cars.par_iter().flat_map_iter(one).collect();
    none_differ("skins", 5 * 238, bad);
}
