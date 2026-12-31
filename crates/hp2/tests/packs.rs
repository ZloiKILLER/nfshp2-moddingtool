//! A mod that adds a texture pack of its own to a file others change too: both changes stay, and each can be taken out again.

mod common;
#[path = "common/real.rs"]
mod real;
use common::Game;
use hp2::assets::{CAR_TEXTURES as TEX, GLOBALB as GLB};
use hp2::chunk::{Writer, all_chunks};
use hp2::colour::{self, Label, New};
use hp2::history::{self as hist, State};
use hp2::merge::{Merged, Wins, merge};
use hp2::pic::Pic;
use hp2::tex::{self, Loose};
use std::path::PathBuf;

/// A file of two leaves, and an empty chunk at its end.
fn file(a: u8, b: u8, end: usize) -> Vec<u8> {
    let mut w = Writer::new(0);
    w.leaf(0x15010, &[a; 40]);
    w.leaf(0x34600, &[b; 200]);
    if end != 0 {
        w.leaf(0, &vec![0; end]);
    }
    w.out
}
/// With one more pack at its end, `v` tells its versions apart. An empty chunk puts it at a round place, or none does.
fn with(b: &[u8], name: &str, v: u8) -> Vec<u8> {
    let mut w = Writer::new(b.len());
    w.leaf(0, &vec![0; (b.len() + 8).next_multiple_of(128) - (b.len() + 8)]);
    w.raw(&tex::pack(name, &format!("Global\\{v}.tpk"), &[], w.tell()));
    [b, &w.out].concat()
}
fn put(base: &[u8], mine: &[u8], theirs: &[u8], wins: Wins) -> Vec<u8> {
    let Merged { bytes, both } = merge(base, mine, theirs, wins).expect("put together");
    assert!(both.is_empty(), "{both:?}");
    bytes
}

#[test]
fn a_pack_goes_in_beside_a_change_and_out_again() {
    // (the file's own end: none, an empty chunk, one that ends at a round place already)
    for end in [0, 40, 128 * 3 - 48 - 208 - 8] {
        let (disc, numbers) = (file(1, 1, end), file(1, 2, end));
        let (m5, both) = (with(&disc, "M5", 1), with(&numbers, "M5", 1));
        assert_eq!(put(&disc, &numbers, &m5, Wins::Theirs), both, "{end}");
        assert_eq!(put(&disc, &m5, &numbers, Wins::Theirs), both, "{end}");
        // either of them taken out
        assert_eq!(put(&m5, &both, &disc, Wins::Mine), numbers, "{end}");
        assert_eq!(put(&numbers, &both, &disc, Wins::Mine), m5, "{end}");
    }
}

#[test]
fn a_pack_that_lies_at_a_round_place_without_an_empty_chunk() {
    let (disc, numbers) = (file(1, 1, 128 * 3 - 48 - 208 - 8), file(1, 2, 128 * 3 - 48 - 208 - 8));
    assert_eq!(disc.len() % 128, 0);
    let m5 = [&disc[..], &tex::pack("M5", "", &[], disc.len())].concat();
    let m = put(&disc, &numbers, &m5, Wins::Theirs);
    assert!(m.starts_with(&numbers) && m.ends_with(&m5[disc.len()..]) && (m.len() - m5.len()) % 128 == 0);
}

#[test]
fn the_packs_of_several_mods() {
    let disc = file(1, 1, 0);
    let (a, b) = (with(&disc, "A", 1), with(&file(3, 1, 0), "B", 1));
    let both = with(&with(&file(3, 1, 0), "A", 1), "B", 1);
    assert_eq!(put(&disc, &a, &b, Wins::Theirs), both);
    let three = with(&both, "C", 1);
    // the first, the middle one and the last taken out: what each stood over is known
    assert_eq!(put(&a, &three, &disc, Wins::Mine), with(&with(&file(3, 1, 0), "B", 1), "C", 1));
    assert_eq!(put(&both, &three, &a, Wins::Mine), with(&with(&disc, "A", 1), "C", 1));
    assert_eq!(put(&three, &three, &both, Wins::Mine), both);
}

#[test]
fn another_version_of_the_same_pack() {
    let disc = file(1, 1, 0);
    let (old, new) = (with(&file(1, 2, 0), "M5", 1), with(&disc, "M5", 2));
    for (wins, v) in [(Wins::Theirs, 2), (Wins::Mine, 1)] {
        let m = merge(&disc, &old, &new, wins).unwrap();
        assert_eq!((m.bytes, m.both), (with(&file(1, 2, 0), "M5", v), vec!["M5".to_string()]));
    }
    // the same version twice is one
    assert_eq!(put(&disc, &old, &with(&disc, "M5", 1), Wins::Theirs), old);
    // the newer one lies over the older, and what stood under both is taken out: the newer stays
    assert_eq!(put(&with(&file(3, 1, 0), "M5", 1), &with(&file(3, 2, 0), "M5", 2), &with(&disc, "M5", 1), Wins::Mine), with(&file(1, 2, 0), "M5", 2));
}

#[test]
fn a_file_that_has_packs_at_its_end_itself() {
    let (disc, numbers) = (with(&file(1, 1, 0), "OWN", 1), with(&file(1, 2, 0), "OWN", 1));
    let m = put(&disc, &numbers, &with(&disc, "M5", 1), Wins::Theirs);
    assert_eq!(m, with(&numbers, "M5", 1));
    assert_eq!(all_chunks(&m).unwrap().len(), 6);
    // one that is nothing but packs
    let only = |v| tex::pack("OWN", &format!("{v}"), &[], 0);
    assert_eq!(put(&only(1), &only(1), &only(2), Wins::Theirs), only(2));
}

/// A mod that makes GLOBALB.BUN of the disc into b.
fn package(g: &Game, name: &str, disc: &[u8], b: &[u8]) -> PathBuf {
    let other = Game::new();
    other.put(GLB, disc);
    other.save(GLB, b).unwrap();
    let out = g.root().join(format!("{name}.hp2mod"));
    hist::make_package(&other.data, &out, &[GLB.into()], &hist::About { name: name.into(), ..Default::default() }, &mut |_, _| true).unwrap();
    out
}

#[test]
fn a_change_by_hand_over_the_mods_stays_when_one_of_them_goes() {
    let (g, disc) = (Game::new(), file(1, 1, 0));
    g.put(GLB, &disc);
    let mods = [with(&disc, "M5", 1), file(3, 1, 0), with(&file(1, 2, 0), "M5", 1)];
    let ids = [0, 1, 2].map(|k| hist::install(&g.data, &package(&g, &format!("Mod {k}"), &disc, &mods[k]), &mut |_| {}).unwrap().id);
    assert!(g.read(GLB).unwrap() == with(&file(3, 2, 0), "M5", 1));
    g.save(GLB, &with(&file(3, 5, 0), "M5", 1)).unwrap();
    hist::remove(&g.data, &ids[0], &mut |_| {}).unwrap();
    assert!(g.read(GLB).unwrap() == with(&file(3, 5, 0), "M5", 1), "the older M5 is out");
    hist::remove(&g.data, &ids[1], &mut |_| {}).unwrap();
    assert!(g.read(GLB).unwrap() == with(&file(1, 5, 0), "M5", 1), "the numbers are out");
    hist::remove(&g.data, &ids[2], &mut |_| {}).unwrap();
    assert!(g.read(GLB).unwrap() == disc);
}

// ---- the real file, as mods ---------------------------------------------------------------------------------------------------

#[test]
fn a_mod_s_own_pictures_with_another_s_numbers_and_colours() {
    in_and_out_in_any_order([&[0], &[1], &[2]]);
}

/// Two versions of one mod, or two mods that make the same change: it stays until the last that brings it is out.
#[test]
fn what_two_mods_bring_stays_until_both_are_out() {
    in_and_out_in_any_order([&[0], &[0, 1], &[1, 2]]);
}

/// Three mods, each of some of these changes: pictures of its own (0), numbers of a car (1), a colour (2).
fn in_and_out_in_any_order(brings: [&[usize]; 3]) {
    let Some(from) = real::data() else { return };
    let (disc, skins) = (real::disc(&from, GLB), real::disc(&from, TEX));
    let loose = |b: &[u8], name: &str| Loose::of(b, tex::read_textures(b).iter().find(|t| t.name == name).unwrap());
    let tread = {
        let t = loose(&disc, "TIRE");
        t.drawn(&Pic::plain(64, 64, [200, 100, 0, 255])).unwrap().named("BMWM5_TREAD")
    };
    let numbers = |b: &[u8]| {
        let mut b = b.to_vec();
        let at = hp2::car::records(&b).unwrap().iter().find(|r| r.name() == "ELISE").unwrap().at + 0x100;
        b[at..at + 8].copy_from_slice(&[7; 8]);
        b
    };
    let pictures = |b: &[u8]| {
        let mut w = Writer::new(b.len());
        w.leaf(0, &vec![0; (b.len() + 8).next_multiple_of(128) - (b.len() + 8)]);
        w.raw(&tex::pack("BMWM5NEW", "Global\\BmwM5New.tpk", &[tread.clone(), tread.clone().named("BMWM5_GLASS")], w.tell()));
        [b, &w.out].concat()
    };
    let yellow = |b: &[u8]| {
        let pics = ["", "B"].map(|x| loose(&skins, &format!("CLK_GTR_SKIN1{x}"))).to_vec();
        colour::add(b, &New { ctype: "CLK_GTR".into(), number: 3, label: Label::new(&[[254, 196, 48]], None), pictures: pics }).unwrap()
    };
    let g = Game::new();
    g.put(GLB, &disc);
    // what is there once these of them are in
    let want = |mods: &[usize]| {
        let mut b = disc.to_vec();
        for (n, make) in [(1, &numbers as &dyn Fn(&[u8]) -> Vec<u8>), (0, &pictures), (2, &yellow)] {
            if mods.iter().any(|k| brings[*k].contains(&n)) {
                b = make(&b);
            }
        }
        b
    };
    let mods = [0, 1, 2].map(|k| package(&g, &format!("Mod {k}"), &disc, &want(&[k])));
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        for out in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let mut ids = [const { String::new() }; 3];
            for (i, k) in order.into_iter().enumerate() {
                if i > 0 {
                    assert_eq!(hist::look_package(&g.data, &mods[k]).unwrap().1[0].1, State::Beside, "{order:?}");
                }
                ids[k] = hist::install(&g.data, &mods[k], &mut |l| assert!(!l.to_string().contains("changed by both"), "{l}")).unwrap().id;
                assert!(g.read(GLB).unwrap() == want(&order[..=i]), "{order:?} in, the first {}", i + 1);
            }
            for (i, k) in out.into_iter().enumerate() {
                hist::remove(&g.data, &ids[k], &mut |_| {}).unwrap();
                assert!(g.read(GLB).unwrap() == want(&out[i + 1..]), "{order:?} in, {out:?} out, {}", i + 1);
                assert!(hist::installed(&g.data).last().is_none_or(|m| hist::changed_since(&g.data, m).unwrap().is_empty()));
            }
            assert!(hist::changed_files(&g.data).is_empty());
        }
    }
}
