//! Sounds read, made another rate and coded, against the Python tool.

#[path = "common/real.rs"]
mod real;
use hp2::audio::{self, Pcm, Tags};
use hp2::sound::{decode_mono, encode_mono, loop_start, set_flags};
use real::*;
use serde_json::{Value, json};
use std::path::Path;

type Turned = (usize, usize, u32, u32, bool, Option<usize>, usize, String);
type Coded = (usize, u32, bool, bool, String, String, String, usize);
type Golden = (Vec<(String, String, Value)>, Vec<(String, Value)>, Vec<Turned>, Vec<Coded>, Vec<(String, String)>, Vec<(String, String, String)>);

#[test]
fn sound_files_of_every_kind_are_read_the_same() {
    let want: Golden = golden("audio");
    let bad = want.0.iter().filter_map(|(f, _, want)| {
        let got = match audio::read(&files("audio").join(f)) {
            Ok(p) => json!([p.ch, p.rate, p.len(), sha_pcm(&p.data)]),
            Err(e) => {
                let s = e.to_string();
                json!(if s.contains("can't read it") { s.split(" (").next().unwrap() } else { &s })
            }
        };
        (got != *want).then(|| format!("{f}: {got}, wants {want}"))
    }).collect();
    none_differ("sound files", want.0.len(), bad);
}

#[test]
fn tags_say_the_same() {
    let want: Golden = golden("audio");
    let bad = want.1.iter().filter_map(|(f, w)| {
        let of = |k: &str| w[k].as_str().unwrap_or_default().to_string();
        let w = Tags { artist: of("artist"), title: of("title"), album: of("album"), genre: of("genre") };
        let got = audio::tags(&files("audio").join(f));
        (got != w).then(|| format!("{f}: {got:?}, wants {w:?}"))
    }).collect();
    none_differ("tags", want.1.len(), bad);
}

#[test]
fn another_rate_gives_the_same_samples() {
    let want: Golden = golden("audio");
    let bad = want.2.iter().filter_map(|(n, ch, src, dst, round, length, len, sum)| {
        let p = Pcm::new(*ch, *src, signal(*n, *ch, (*n % 97) as u32));
        let got = if *round { p.round(*dst, length.unwrap()) } else { p.at(*dst) };
        ((got.len(), sha_pcm(&got.data)) != (*len, sum.clone())).then(|| format!("{n}x{ch} {src} -> {dst}: {} samples, wants {len}", got.len()))
    }).collect();
    none_differ("rates", want.2.len(), bad);
}

#[test]
fn a_loop_too_short_for_the_new_rate_is_not_a_crash() {
    assert_eq!(Pcm::mono(44100, vec![100, -100]).round(11025, 1).len(), 1);
    assert_eq!(Pcm::mono(44100, vec![100]).at(8000).len(), 0);
}

#[test]
fn the_chips_coding_is_the_same() {
    let want: Golden = golden("audio");
    let bad = want.3.iter().filter_map(|(n, seed, lead, round, coded, flagged, back, start)| {
        let s = signal(*n, 1, *seed);
        let b = encode_mono(&s, *lead, *round);
        let f = set_flags(b.clone(), *round);
        let ok = [sha(&[&b]) == *coded, sha(&[&f]) == *flagged, sha_pcm(&decode_mono(&f)) == *back, loop_start(&s) == *start];
        (ok != [true; 4]).then(|| format!("{n} {seed}: coded, flags, decoded, loop {ok:?}"))
    }).collect();
    none_differ("ADPCM", want.3.len(), bad);
}

#[test]
fn names_for_the_jukebox_are_the_same() {
    let want: Golden = golden("audio");
    let bad: Vec<String> = want.4.iter().filter(|(t, w)| audio::game_text(t) != *w).map(|(t, w)| format!("{t:?}: {:?}, wants {w:?}", audio::game_text(t)))
        .chain(want.5.iter().filter(|(f, a, t)| audio::of_file_name(Path::new(f)) != (a.clone(), t.clone()))
            .map(|(f, a, t)| format!("{f}: {:?}, wants {a:?} {t:?}", audio::of_file_name(Path::new(f))))).collect();
    none_differ("names", want.4.len() + want.5.len(), bad);
}
