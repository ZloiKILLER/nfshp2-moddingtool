//! The edits not saved yet: every page reads through them, and they go into the game together.

mod common;
use common::*;
use hp2::history as hist;
use hp2::line::Kind;
use hp2::stage::{self, Edit, Held, Laid, Stage};
use hp2::{fault, line};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};

/// The Stage is one for the program, so these tests go one at a time.
static ONE: Mutex<()> = Mutex::new(());

struct Case {
    g: Game,
    s: Arc<Stage>,
    runs: Arc<Mutex<Vec<String>>>,
    _one: MutexGuard<'static, ()>,
}
impl Drop for Case {
    fn drop(&mut self) {
        stage::use_stage(None);
    }
}

fn case() -> Case {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let s = Arc::new(Stage::default());
    stage::use_stage(Some(s.clone()));
    Case { g: Game::new(), s, runs: Default::default(), _one }
}

impl Case {
    /// An edit that adds text to the end of a file.
    fn edit(&self, key: &str, rel: &str, text: &str) -> Edit {
        let (p, runs, k, text) = (self.g.path(rel), self.runs.clone(), key.to_string(), text.to_string());
        Edit::new(key, line!("%s", key), [p.clone()], move || {
            runs.lock().unwrap().push(k.clone());
            Ok(vec![(p.clone(), [&stage::read(&p)?[..], text.as_bytes()].concat())])
        })
    }
    fn append(&self, key: &str, rel: &str, text: &str) -> Laid {
        self.s.put(self.edit(key, rel, text))
    }
    fn read(&self, rel: &str) -> String {
        String::from_utf8(stage::read(&self.g.path(rel)).unwrap().to_vec()).unwrap()
    }
    fn keys(&self) -> Vec<String> {
        self.s.edits().iter().map(|e| e.key.clone()).collect()
    }
    fn bad(&self, why: &'static str) -> Laid {
        self.s.put(Edit::new("x", line!("x"), [self.g.path(GLB)], move || Err(fault!(why))))
    }
}

#[test]
fn reads_show_the_edits_and_the_disk_stays() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("b", GLB, "+b");
    assert_eq!((c.read(GLB).as_str(), c.g.text(GLB).as_str()), ("disc globals+a+b", "disc globals"));
    c.append("a", GLB, "+A"); // put again: in its place
    assert_eq!(c.read(GLB), "disc globals+A+b");
    c.s.drop_keys(&["a"]);
    assert_eq!(c.read(GLB), "disc globals+b");
}

#[test]
fn an_edit_runs_once_while_nothing_under_it_changes() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("b", TEX, "+b");
    for _ in 0..3 {
        c.read(GLB);
        c.read(TEX);
    }
    c.append("c", GLB, "+c");
    c.read(GLB);
    assert_eq!(*c.runs.lock().unwrap(), ["a", "b", "c"]);
    c.g.put(GLB, b"another program's");
    assert_eq!(c.read(GLB), "another program's+a+c");
}

#[test]
fn an_edit_that_no_longer_fits_is_said_and_left_out() {
    let c = case();
    let p = c.g.path(GLB);
    c.s.put(Edit::new("x", line!("the car"), [p.clone()], move || {
        let b = stage::read(&p)?;
        if !b.ends_with(b"globals") {
            return Err(fault!("no such record"));
        }
        Ok(vec![(p.clone(), [&b[..], b"!"].concat())])
    }));
    assert_eq!(c.read(GLB), "disc globals!");
    c.g.put(GLB, b"other");
    assert_eq!(c.read(GLB), "other");
    let e = c.s.commit().unwrap_err();
    assert_eq!((e.kind, e.to_string().as_str()), (Kind::CantApply, "the car: no such record"));
    assert_eq!((c.g.text(GLB).as_str(), c.keys().len()), ("other", 1));
}

#[test]
fn an_edit_that_breaks_down_is_an_error_and_not_the_end_of_the_program() {
    let c = case();
    c.s.put(Edit::new("x", line!("x"), [c.g.path(GLB)], || {
        let v: Vec<u8> = Vec::new();
        Ok(vec![(Default::default(), vec![v[std::hint::black_box(3)]])])
    }));
    assert_eq!(c.read(GLB), "disc globals");
    assert!(c.s.commit().is_err());
}

#[test]
fn undo_and_redo() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("b", GLB, "+b");
    c.s.undo();
    assert_eq!(c.read(GLB), "disc globals+a");
    c.s.undo();
    assert_eq!((c.read(GLB).as_str(), c.s.can_undo()), ("disc globals", false));
    c.s.redo();
    c.s.redo();
    assert_eq!(c.read(GLB), "disc globals+a+b");
    c.s.undo();
    c.append("c", GLB, "+c");
    assert!(!c.s.can_redo());
}

#[test]
fn a_large_edit_is_not_made_only_to_say_that_there_is_one() {
    let c = case();
    let made = Arc::new(AtomicUsize::new(0));
    let (m, p) = (made.clone(), c.g.path(GLB));
    c.s.put(Edit::new("music", line!("music"), [p.clone()], move || {
        m.fetch_add(1, SeqCst);
        Ok(vec![(p.clone(), b"new".to_vec())])
    }).large());
    assert!(stage::edited(&c.g.path(GLB)) && stage::changed(&c.g.path(GLB)));
    assert_eq!(made.load(SeqCst), 0);
    assert_eq!((c.read(GLB).as_str(), made.load(SeqCst)), ("new", 1));
}

#[test]
fn all_go_in_together_and_the_list_is_empty() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("b", GLB, "+b");
    c.append("c", TEX, "+c");
    c.s.commit().unwrap();
    assert_eq!((c.g.text(GLB).as_str(), c.g.text(TEX).as_str()), ("disc globals+a+b", "disc textures+c"));
    assert_eq!((c.keys().len(), c.read(GLB).as_str(), c.s.can_undo()), (0, "disc globals+a+b", false));
    assert_eq!(hist::changed_files(&c.g.data), [TEX, GLB]);
}

#[test]
fn a_save_that_fails_keeps_the_edits_and_the_game() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("c", TEX, "+c");
    let busy = held(&c.g.path(TEX));
    assert!(c.s.commit().is_err());
    drop(busy);
    assert_eq!((c.g.text(GLB).as_str(), c.g.text(TEX).as_str()), ("disc globals", "disc textures"));
    assert_eq!((c.read(GLB).as_str(), c.read(TEX).as_str()), ("disc globals+a", "disc textures+c"));
    c.s.commit().unwrap();
    assert_eq!(c.g.text(TEX), "disc textures+c");
}

#[test]
fn a_large_file_waits_on_disk() {
    let c = case();
    let (p, big) = (c.g.path(TEX), vec![7u8; stage::SPOOL + 1]);
    let (q, b) = (p.clone(), big.clone());
    c.s.put(Edit::new("m", line!("m"), [p.clone()], move || Ok(vec![(q.clone(), b.clone())])));
    assert!(*stage::read(&p).unwrap() == big);
    let real = stage::real_path(&p).unwrap();
    assert!(real != p && std::fs::read(&real).unwrap() == big);
    c.s.commit().unwrap();
    assert!(c.g.read(TEX).unwrap() == big);
    assert!(!real.exists(), "the copy is gone with its edit");
}

#[test]
fn told_what_changed_and_once_for_several() {
    let c = case();
    let heard: Arc<Mutex<Vec<Vec<&str>>>> = Default::default();
    let h = heard.clone();
    c.s.listen(move |kinds, _| h.lock().unwrap().push(kinds.iter().copied().collect()));
    c.s.put(c.edit("a", GLB, "+a").kind("physics"));
    c.s.drop_keys(&["a"]);
    c.s.together(|| {
        c.s.put(c.edit("a", GLB, "+a").kind("physics"));
        c.s.put(c.edit("b", TEX, "+b").kind("pictures"));
    });
    assert_eq!(*heard.lock().unwrap(), [vec!["physics"], vec!["physics"], vec!["physics", "pictures"]]);
    c.s.undo();
    assert!(c.keys().is_empty());
}

#[test]
fn what_lies_beneath_an_edit() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("b", GLB, "+b");
    assert_eq!(c.s.below("b", || c.read(GLB)), "disc globals+a");
    assert_eq!(c.s.below("nobody", || c.read(GLB)), "disc globals+a+b");
    assert_eq!(stage::disk_only(|| c.read(GLB)), "disc globals");
}

#[test]
fn the_page_finds_its_own_values_after_undo() {
    let c = case();
    c.s.put(c.edit("a", GLB, "+a").value(1i32));
    c.s.put(c.edit("a", GLB, "+a").value(2i32));
    assert_eq!(c.s.value_of::<i32>("a").as_deref(), Some(&2));
    c.s.undo();
    assert_eq!(c.s.value_of::<i32>("a").as_deref(), Some(&1));
    c.s.undo();
    assert_eq!(c.s.value_of::<i32>("a"), None);
}

#[test]
fn an_edit_not_wanted_after_all_gives_the_one_before_back() {
    let c = case();
    c.append("a", GLB, "+a");
    c.append("b", GLB, "+b");
    let e = c.s.put(c.edit("a", GLB, "+A").last());
    assert_eq!(c.read(GLB), "disc globals+b+A");
    c.s.take_back(&e);
    assert_eq!((c.read(GLB).as_str(), c.keys()), ("disc globals+a+b", vec!["a".to_string(), "b".into()]));
    c.s.undo();
    assert_eq!(c.read(GLB), "disc globals+a");
}

#[test]
fn settling_makes_it_now_and_says_when_it_cannot_be_made() {
    let c = case();
    c.s.settle(&c.append("a", GLB, "+a")).unwrap();
    assert_eq!(*c.runs.lock().unwrap(), ["a"]);
    let e = c.s.settle(&c.bad("a broken picture")).unwrap_err();
    assert_eq!((e.kind, e.line.fmt.as_ref()), (Kind::CantApply, "a broken picture"));
}

#[test]
fn other_originals_for_a_while() {
    let c = case();
    let orig = c.g.path("GLOBAL/GLOBALB.BUN.orig");
    assert!(!stage::exists(&orig));
    stage::originals(vec![(c.g.path(GLB), Arc::new(b"made".to_vec()))], || {
        assert!(stage::exists(&orig) && stage::read(&orig).unwrap()[..] == *b"made");
        assert!(!stage::exists(&c.g.path("CARS/TEXTURES.tex.orig")));
    });
    assert!(!stage::exists(&orig));
}

#[test]
fn a_folder_lists_what_an_edit_adds() {
    let c = case();
    let p = c.g.path("CARS/AAA/NEW.BIN");
    let q = p.clone();
    c.s.put(Edit::new("n", line!("n"), [p], move || Ok(vec![(q.clone(), vec![1])])));
    let mut names = stage::listdir(&c.g.path("CARS/AAA")).unwrap();
    names.sort();
    assert_eq!(names, ["GEOMETRY.geo", "NEW.BIN"]);
    assert!(stage::changed(&c.g.path("CARS/AAA/NEW.BIN")) && !stage::changed(&c.g.path(GLB)));
}

#[test]
fn whole_files_are_laid_as_they_are() {
    let c = case();
    c.append("a", GLB, "+a");
    let held = [(GLB, "one"), (TEX, "two")].map(|(r, b)| (c.g.path(r), Held::new(b.as_bytes().to_vec(), &c.g.path(r)).unwrap()));
    c.s.put(Edit::files("whole", line!("whole"), held.into()).kind("sound"));
    assert_eq!((c.read(GLB).as_str(), c.read(TEX).as_str()), ("one", "two"));
    c.append("a", GLB, "+b");
    assert_eq!(c.read(GLB), "one", "what lies under them does not show");
    c.append("z", GLB, "+z");
    c.s.commit().unwrap();
    assert_eq!((c.g.text(GLB).as_str(), c.g.text(TEX).as_str()), ("one+z", "two"));
}
