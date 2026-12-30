//! The game's banks, music and speech, against the Python tool.

#[path = "common/real.rs"]
mod real;
use hp2::audio::Pcm;
use hp2::sound::{self, Info, Key, Kind, Sounds, Source};
use hp2::stage;
use rayon::prelude::*;
use real::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

fn pcm(n: usize, ch: usize, seed: u32, rate: u32) -> Pcm {
    Pcm::new(ch, rate, signal(n, ch, seed))
}
fn sums(s: &Sounds) -> Value {
    json!(s.build().iter().map(|b| sha(&[b])).collect::<Vec<_>>())
}
fn info(v: &Value) -> Info {
    let of = |i: usize| v[i].as_str().unwrap().to_string();
    Info { artist: of(0), title: of(1), album: of(2), genre: of(3), mode: v[4].as_u64().unwrap() as usize }
}
fn told(i: &Info) -> Value {
    json!([i.artist, i.title, i.album, i.genre, i.mode])
}

fn bank(s: &mut Sounds, want: &Value) -> Vec<bool> {
    let Sounds::Effects(b) = &*s else { panic!() };
    let list = b.sounds();
    let got = json!(list.iter().map(|(n, i)| json!([n, i, b.patches[i[0]].rate(), b.patches[i[0]].loops(), sha_pcm(&b.pcm(i).data)])).collect::<Vec<_>>());
    let mut ok = vec![got == want[2], sums(s) == want[3]];
    let new = list.into_iter().enumerate().filter(|(k, _)| k % 3 == 0)
        .map(|(k, (_, i))| (Key::Patches(i), pcm(3000 + 500 * k, 1 + k % 2, k as u32 + 1, [22050, 44100, 11025, 8000][k / 3 % 4]))).collect();
    s.replace(new).unwrap();
    ok.push(sums(s) == want[4]);
    ok
}
fn tunes(s: &mut Sounds, want: &Value) -> Vec<bool> {
    let mut k = s.clone();
    let same = sums(s);
    let Sounds::Music(j) = s else { panic!() };
    let some: Vec<String> = [0, 7, j.tunes.len() - 1].iter().map(|i| sha_pcm(&j.tunes[*i].pcm().data)).collect();
    let got = json!([
        j.tunes.iter().map(|t| t.name.clone()).collect::<Vec<_>>(), j.tunes.iter().map(|t| told(&t.info())).collect::<Vec<_>>(), j.genres(),
        some, same[0]
    ]);
    let mut asked = vec![json!(["A-B", "T", "", "Rock", 1]), json!(["", " ", "", "Rock", 1]), json!(["", "T", "", "", 1]), json!(["Я", "T", "", "Rock", 1]),
        json!(["a".repeat(30), "b".repeat(30), "c".repeat(30), "Rock", 2]), told(&j.tunes[3].info()), json!(["New", "One", "Album", "Trance", 5])];
    let checks: Vec<String> = asked.iter().map(|a| j.check(&info(a), None).unwrap_or_else(|e| format!("! {e}"))).collect();
    asked.extend([json!(["Группа", "Песня", "", "ROCK", 4]), json!(["a".repeat(60), "long title ".repeat(8), "album ".repeat(9), "hard house of the very long name", 3])]);
    let fits: Vec<Value> = asked.iter().map(|a| j.fit(&info(a)).map_or_else(|e| json!(format!("! {e}")), |i| told(&i))).collect();
    let ok = [got == want[2], json!(checks) == want[3][0], json!(fits) == want[3][1]];
    j.set_info(2, &info(&json!(["Me", "Mine", "", "Rock", 5]))).unwrap();
    j.add(pcm(40000, 1, 3, 22050), &info(&json!(["New", "One", "Album", "Trance", 1])), None).unwrap();
    j.add(pcm(90000, 2, 4, 44100), &info(&json!(["New", "Two", "", "Trance", 2])), Some(1)).unwrap();
    j.shift(0, true).unwrap();
    j.shift(0, false).unwrap();
    j.remove(4).unwrap();
    s.replace(vec![(Key::Tune(5), pcm(70000, 2, 5, 48000))]).unwrap();
    k.replace(vec![(Key::Tune(0), pcm(57344, 2, 6, 32000))]).unwrap();
    let made = [sums(s)[0] == want[4][0], sums(&k)[0] == want[4][1]];
    ok.into_iter().chain(made).collect()
}
fn speech(s: &mut Sounds, want: &Value) -> Vec<bool> {
    let Sounds::Speech(p) = &*s else { panic!() };
    let n = p.banks.len();
    let all = || (0..n).flat_map(|b| (0..p.banks[b].count()).map(move |i| (b, i)));
    let twins = (0..n).find(|b| p.twins(*b).len() > 1).unwrap();
    let got = json!([
        n, sha(&[(0..n).map(|b| p.name(b)).collect::<Vec<_>>().join("|").as_bytes()]),
        sha(&[all().map(|(b, i)| p.range(b, i)).map(|r| format!("{} {}", r.start, r.end)).collect::<Vec<_>>().join("|").as_bytes()]),
        all().filter(|(b, i)| b % 97 == 0 && *i < 2).map(|(b, i)| json!([b, i, sha_pcm(&p.pcm(b, i).data)])).collect::<Vec<_>>()
    ]);
    let ok = [got == want[2], json!(twins) == want[3]];
    let mut put = |new: Vec<(usize, usize, Pcm)>| s.replace(new.into_iter().map(|(b, i, p)| (Key::Clip(b, i), p)).collect()).unwrap();
    put(vec![(5, 0, pcm(30000, 1, 2, 24000))]);
    put(vec![(5, 1, pcm(9000, 2, 3, 44100)), (twins, 0, pcm(12000, 1, 4, 22050)), (n - 1, 0, pcm(200000, 1, 5, 24000))]);
    put(vec![(300, 0, pcm(100, 1, 6, 24000))]);
    put(vec![(5, 0, pcm(1000, 1, 7, 16000))]);
    ok.into_iter().chain([sums(s) == want[4]]).collect()
}

#[test]
fn every_source_is_read_changed_and_built_the_same() {
    let Some(data) = data() else { return };
    let (engines, aliases, jobs): (Value, BTreeMap<String, String>, Vec<Value>) = golden("sounds");
    stage::originals(vec![], || {
        assert_eq!(json!(sound::engine_banks(&data).into_iter().collect::<BTreeMap<_, _>>()), engines);
        // a game installed before that bank's name was known has it under its hash: the list says the name all the same
        let was = |data: &Path| sound::banks(data).into_iter().filter_map(|b| Some((b.name, b.was?))).collect::<BTreeMap<_, _>>();
        let old = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(old.path().join("GLOBAL")).unwrap();
        std::fs::create_dir_all(old.path().join("SOUND")).unwrap();
        std::fs::write(old.path().join("GLOBAL/GLOBALB.BUN"), &*disc(&data, "GLOBAL/GLOBALB.BUN")).unwrap();
        for (name, file) in &aliases {
            ["MSH", "MSB"].iter().for_each(|e| std::fs::write(old.path().join(format!("SOUND/{file}.{e}")), b"").unwrap());
            assert!(sound::banks(&data).iter().any(|b| b.name == *name));
        }
        assert_eq!(was(old.path()), aliases);
        assert!(was(&data).is_empty() || was(&data) == aliases);
    });
    let bad = jobs.par_iter().filter_map(|want| {
        let (what, name) = (want[0].as_str().unwrap(), want[1].as_str().unwrap());
        let src = match what {
            "music" => Source::music(),
            "bank" => Source { kind: Kind::Effects, name: name.into() },
            _ => Source { kind: Kind::Speech, name: name.into() },
        };
        let mut s = stage::originals(vec![], || src.original(&data)).unwrap();
        let ok = match what {
            "music" => tunes(&mut s, want),
            "bank" => bank(&mut s, want),
            _ => speech(&mut s, want),
        };
        ok.contains(&false).then(|| format!("{what} {name}: {ok:?}"))
    }).collect();
    none_differ("sources", jobs.len(), bad);
}

fn copied(from: &Path, to: &Path) {
    for p in hp2::history::walk(from) {
        let q = to.join(p.strip_prefix(from).unwrap());
        std::fs::create_dir_all(q.parent().unwrap()).unwrap();
        std::fs::copy(p, q).unwrap();
    }
}
#[test]
fn a_tree_of_wavs_goes_out_and_in_the_same() {
    if !known() {
        return;
    }
    let want: Value = golden("soundtree");
    let (game, d) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    copied(&files("mini"), game.path());
    let (data, d) = (game.path().join("data"), d.path());
    let said = |f: &mut dyn FnMut(&mut dyn FnMut(hp2::Line))| {
        let mut out = Vec::new();
        f(&mut |l| {
            let l = l.to_string().replace(&*d.to_string_lossy(), "OUT").replace('\\', "/");
            out.push(if l.contains("can't read it") { l.split(" (").next().unwrap().to_string() } else { l })
        });
        json!(out)
    };
    let mut n = 0;
    let lines = said(&mut |log| n = sound::export_all(&data, d, log).unwrap());
    let sums: BTreeMap<String, String> = hp2::history::walk(d).into_iter().map(|p| (hp2::history::rel_to(&p, d), sha(&[&std::fs::read(&p).unwrap()]))).collect();
    assert_eq!(json!([n, lines]), json!([want[0], want[1]]));
    assert_eq!(json!(sums), want[2]);

    let mut made: BTreeMap<String, String> = BTreeMap::new();
    let lines = said(&mut |log| {
        sound::import_tree(&data, d, &mut |_| panic!("nothing changed"), log).unwrap();
    });
    assert_eq!(lines, want[3][0]);

    let change: Vec<String> = serde_json::from_value(want[4][0].clone()).unwrap();
    for (k, x) in change.iter().enumerate() {
        std::fs::write(d.join(x), pcm(7000 + 900 * k, 1 + k % 2, 70 + k as u32, [22050, 32000, 44100, 24000][k % 4]).wav()).unwrap();
    }
    let last = d.join(change.last().unwrap());
    std::fs::rename(&last, last.with_file_name("BANK4_clip01.WAV")).unwrap();
    std::fs::write(d.join("Effects/ALPINE/nosuch.wav"), b"x").unwrap();
    std::fs::write(d.join(want[4][1].as_str().unwrap()), b"not a sound of any kind").unwrap();
    std::fs::write(d.join("Speech/ENGLISH/bank0099_clip00.wav"), b"x").unwrap();
    let keep = |made: &mut BTreeMap<String, String>, f: stage::Files| made.extend(f.into_iter().map(|(p, b)| (hp2::history::rel_to(&p, &data), sha(&[&b]))));
    let lines = said(&mut |log| {
        sound::import_tree(&data, d, &mut |f| { keep(&mut made, f); Ok(()) }, log).unwrap();
    });
    assert_eq!(json!([lines, made]), json!([want[4][2], want[4][3]]));
    made.clear();
    let lines = said(&mut |log| {
        sound::speech_anew(&data, d, None, &mut |f| { keep(&mut made, f); Ok(()) }, log).unwrap();
    });
    assert_eq!(json!([lines, made]), want[5]);
}

#[test]
fn a_file_of_something_else_is_refused() {
    let b = |n: usize| std::sync::Arc::new(vec![0xFFu8; n]);
    for (kind, files) in [(Kind::Effects, vec![b(5), b(9)]), (Kind::Effects, vec![b(400), b(9)]), (Kind::Music, vec![b(10)]), (Kind::Music, vec![b(9000)]),
                          (Kind::Speech, vec![b(3), b(9)]), (Kind::Speech, vec![b(4000), b(9)])] {
        let src = Source { kind, name: "X".into() };
        assert!(src.read(&files).is_err(), "{kind:?}");
    }
}
