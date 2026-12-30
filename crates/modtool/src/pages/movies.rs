//! The game's movies: seen, saved as AVI, and replaced with any video.

use super::pictures::number;
use crate::app::{Core, Page, Teller};
use crate::lang::tr;
use crate::play::{self, Playing};
use crate::theme::{BODY, font, p};
use crate::thumbs::{self, Thumbs, WHOLE};
use crate::ui::{self, Button, Chosen, Col, col, number_col};
use crate::t;
use eframe::egui::{Align, Align2, Color32, ColorImage, Context, Id, Key, Layout, Modifiers, Rect, RichText, Sense, TextureHandle, TextureOptions, Ui, vec2};
use hp2::audio::Pcm;
use hp2::edits;
use hp2::history::{base_name, orig};
use hp2::movie::{self, Avi, Fit, New};
use hp2::stage::{self, Stamp};
use hp2::{Line, Res, line};
use parking_lot::Mutex;
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::Instant;

const COLS: [Col; 4] = [col("MOVIE", 0.0), number_col("SIZE", 100.0), number_col("FRAMES", 100.0), col("SOUND", 90.0)];
/// What the file dialog offers and what may be dropped.
pub const VIDEO: [&str; 9] = ["mp4", "avi", "mkv", "mov", "wmv", "webm", "m4v", "mpg", "mpeg"];
const QUALITY: [(i32, &str); 3] = [(75, "Small file"), (88, "Good"), (95, "Best")];

/// What the list says of a movie.
#[derive(Clone, Default)]
struct About {
    size: String,
    frames: String,
    sound: bool,
}
fn about(path: &Path) -> About {
    match Avi::open(path) {
        Ok(a) => About {
            size: format!("{}x{}", a.w, a.h),
            frames: if a.ours() { a.count().to_string() } else { format!("({})", a.codec()) },
            sound: a.has_sound,
        },
        Err(_) => About { size: "?".into(), ..About::default() },
    }
}
struct Row {
    rel: String,
    stamp: Stamp,
    changed: bool,
}
struct Form {
    rel: String,
    new: New,
    sound: bool,
}
#[derive(Default)]
pub struct MoviesPage {
    turn: u64,
    all: Vec<Row>,
    rows: Vec<usize>,
    shown: u64,
    chosen: Chosen,
    jump: Option<usize>,
    /// Filled by other threads.
    known: Arc<Mutex<FxHashMap<String, (Stamp, About)>>>,
    thumbs: Thumbs,
    form: Option<Form>,
    player: Option<Player>,
}
impl MoviesPage {
    pub fn go(&mut self, core: &mut Core, rel: &str) {
        core.filters.remove(&Page::Movies);
        self.fresh(core);
        if let Some(k) = self.rows.iter().position(|i| self.all[*i].rel.eq_ignore_ascii_case(rel)) {
            self.chosen.only(k);
            self.jump = Some(k);
        }
    }
    fn fresh(&mut self, core: &Core) {
        if self.turn != core.turn {
            let kept = self.names();
            (self.turn, self.shown) = (core.turn, 0);
            self.all = movie::list(&core.data).into_iter().map(|rel| {
                let p = core.path(&rel);
                Row { stamp: stage::stamp(&p), changed: stage::changed(&p), rel }
            }).collect();
            self.fill("", &kept);
            for r in &self.all {
                if self.known.lock().get(&r.rel).is_none_or(|k| k.0 != r.stamp) {
                    let (known, rel, stamp, path, ctx) = (self.known.clone(), r.rel.clone(), r.stamp, core.path(&r.rel), core.ctx.clone());
                    rayon::spawn(move || {
                        let a = about(&path);
                        known.lock().insert(rel, (stamp, a));
                        ctx.request_repaint();
                    });
                }
            }
        }
        let words = core.filters.get(&Page::Movies).map_or("", |s| s);
        let key = number((1, words));
        if self.shown != key {
            let kept = self.names();
            self.fill(words, &kept);
            self.shown = key;
        }
    }
    fn fill(&mut self, words: &str, keep: &FxHashSet<String>) {
        let words = words.trim().to_uppercase();
        self.rows = (0..self.all.len()).filter(|i| self.all[*i].rel.to_uppercase().contains(&words)).collect();
        self.chosen = Chosen::default();
        self.chosen.rows = (0..self.rows.len()).filter(|k| keep.contains(&self.all[self.rows[*k]].rel)).collect();
    }
    fn chosen(&self) -> impl Iterator<Item = &Row> {
        self.chosen.rows.iter().filter_map(|k| self.all.get(*self.rows.get(*k)?))
    }
    fn names(&self) -> FxHashSet<String> {
        self.chosen().map(|r| r.rel.clone()).collect()
    }
    /// The one chosen movie; asked for when it is not one.
    fn one(&self, core: &mut Core) -> Option<String> {
        let all: Vec<&Row> = self.chosen().collect();
        if let [r] = all[..] {
            return Some(r.rel.clone());
        }
        core.hint("Select one movie first.");
        None
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        (String::new(), self.chosen().next().map(|r| r.changed))
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        let mut back = false;
        ui::side(ui, "movies side", |ui| back = ui::danger(ui, "Restore original"), |ui| {
            self.picture(core, ui);
            if ui::button(ui, "Play") {
                self.play(core);
            }
            if ui::accent(ui, "Replace with a video…") && let Some(rel) = self.one(core) {
                let filters = vec![(tr("Video").into(), VIDEO.to_vec()), (tr("All files").into(), vec!["*"])];
                core.pick_file(t!("Video for %s", base_name(rel.as_ref())), filters, move |app, p| app.movies.ask(&mut app.core, rel, p));
            }
            if ui::button(ui, "Save as AVI…") {
                self.save(core, false);
            }
            if ui::button(ui, "Save all…") {
                self.save(core, true);
            }
            ui::note(ui, "Any video will do (MP4, AVI, MKV…): it is made the movie's size at 30 frames a second. A movie saved as AVI plays in any player.");
        });
        if back {
            self.restore(core);
        }
        let mut twice = false;
        ui::rest(ui, |ui| {
            let (all, rows, known) = (&self.all, &self.rows, self.known.lock());
            let hit = ui::table(ui, "movies table", &COLS, rows.len(), &self.chosen, self.jump.take(), &mut |i| {
                let r = &all[rows[i]];
                let a = known.get(&r.rel).map(|k| k.1.clone()).unwrap_or_default();
                let name = r.rel.split_once('/').map_or(&r.rel[..], |x| x.1);
                vec![format!("{name}{}", if r.changed { " ●" } else { "" }), a.size, a.frames, if a.sound { tr("yes").into() } else { String::new() }]
            });
            if let Some(h) = hit {
                self.chosen.press(h);
                twice = h.double;
            }
        });
        if twice {
            self.play(core);
        }
    }
    /// A frame a second and a half into the first of the chosen movies.
    fn picture(&mut self, core: &Core, ui: &mut Ui) {
        let Some((rel, stamp)) = self.chosen().next().map(|r| (r.rel.clone(), r.stamp)) else {
            ui::muted(ui, tr("Select a movie"));
            return;
        };
        let (key, stamp, path) = (number(&rel), number(stamp), core.path(&rel));
        let wide = ui.available_width() - 4.0;
        let make = || move || {
            let a = Arc::new(Avi::open(&path).ok()?);
            let last = if a.ours() { a.count().clamp(1, 46) } else { 46 };
            let frame = a.frames().ok()?.take(last).map_while(|f| f.ok()).last()?;
            let high = (frame.w as f64 / movie::screen_shape(&rel, a.w, a.h)).round().max(1.0) as usize;
            Some(movie::resized(&frame, frame.w, high).pic())
        };
        match self.thumbs.get(ui.ctx(), key, stamp, vec2(wide, 240.0), make) {
            Some(im) => {
                let (r, _) = ui.allocate_exact_size(thumbs::points(ui, &im), Sense::hover());
                ui.painter().image(im.id(), r, WHOLE, Color32::WHITE);
            }
            // it takes its room at once: the buttons under it do not move when it comes
            None => {
                let (r, _) = ui.allocate_exact_size(vec2(wide, (wide * 0.75).round()), Sense::hover());
                let text = if self.thumbs.none(key, stamp) { tr("(no picture)") } else { "…" };
                ui.painter().text(r.center(), Align2::CENTER_CENTER, text, font(BODY), p().muted);
            }
        }
        ui.add_space(4.0);
    }
    fn play(&mut self, core: &mut Core) {
        if let Some(rel) = self.one(core) {
            self.player = Some(Player::new(core, rel));
        }
    }
    fn save(&self, core: &mut Core, all: bool) {
        let rels: Vec<String> = if all { self.rows.iter().map(|i| self.all[*i].rel.clone()).collect() } else { self.chosen().map(|r| r.rel.clone()).collect() };
        if rels.is_empty() {
            return core.hint("Select movies first.");
        }
        core.pick_folder("Folder for the movies", move |app, out| {
            let (data, to, n) = (app.core.data.clone(), out.display().to_string(), rels.len());
            app.core.run(line!("save %d movies", n), move |tell| {
                let done = AtomicUsize::new(0);
                rels.par_iter().try_for_each(|rel| {
                    let name = rel.split_once('/').map_or(&rel[..], |x| x.1).replace('/', "_");
                    let a = Arc::new(Avi::open(&hp2::history::under(&data, rel))?);
                    movie::export(&a, &out.join(name), &mut |k, of| if n == 1 { tell.progress(k, of) }, &mut |l| tell.say(l))?;
                    if n > 1 {
                        tell.progress(done.fetch_add(1, Relaxed) + 1, n);
                    }
                    Ok(())
                })
            }, move |app, ()| app.core.say(line!("%d movies saved in %s", n, to)));
        });
    }
    fn restore(&self, core: &mut Core) {
        let rels: Vec<String> = self.chosen().filter(|r| r.changed).map(|r| r.rel.clone()).collect();
        if rels.is_empty() {
            return core.hint(if self.chosen.rows.is_empty() { "Select movies first." } else { "It is the original already." });
        }
        let mut names = rels.iter().take(6).map(|r| base_name(r.as_ref())).collect::<Vec<_>>().join(", ");
        if rels.len() > 6 {
            names += "…";
        }
        core.sure("Restore original", t!("Put the original %s back?", &names), move |app| {
            app.core.file_back(rels, line!("the original %s", names), "movies", Page::Movies);
        });
    }

    // ---- a new video

    /// A video dropped on the page goes into the chosen movie.
    pub fn take_file(&mut self, core: &mut Core, video: PathBuf) {
        self.fresh(core);
        if let Some(rel) = self.one(core) {
            self.ask(core, rel, video);
        }
    }
    fn ask(&mut self, core: &mut Core, rel: String, video: PathBuf) {
        match Avi::file(&first(&core.path(&rel))) {
            Ok(a) => self.form = Some(Form { rel, new: New { video, wav: None, quality: 88, how: Fit::Bars }, sound: a.has_sound }),
            Err(e) => core.fail(None, &e),
        }
    }
    /// A form is open: the window's keys are its own.
    pub fn busy(&self) -> bool {
        self.form.is_some()
    }
    pub fn windows(&mut self, core: &mut Core, ctx: &Context) {
        if self.player.as_mut().is_some_and(|w| !w.show(core, ctx)) {
            self.player = None;
        }
        let Some(mut form) = self.form.take() else { return };
        let mut done = None;
        let stays = ui::form(ctx, "movie form", 420.0, &t!("New video for %s", base_name(form.rel.as_ref())), |ui| {
            ui::head_line(ui, tr("PICTURE"));
            for (how, text) in Fit::ALL {
                ui.radio_value(&mut form.new.how, how, tr(text));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Quality")).color(p().muted));
                ui::choice(ui, &mut form.new.quality, &QUALITY, false);
            });
            if form.sound {
                ui.add_space(12.0);
                ui::head_line(ui, tr("SOUND"));
                ui.horizontal(|ui| {
                    if ui::small(ui, "Choose a WAV…") {
                        core.pick_file(tr("Sound for the movie").into(), vec![("WAV".into(), vec!["wav"])], |app, p| if let Some(f) = &mut app.movies.form {
                            f.new.wav = Some(p);
                        });
                    }
                    ui::cut_label(ui, &form.new.wav.as_ref().map_or_else(|| tr("None: the movie is silent.").into(), |p| base_name(p)));
                });
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Button::new(tr("Cancel")).show(ui).clicked() {
                    done = Some(false);
                }
                if Button::new(tr("OK")).accent().show(ui).clicked() {
                    done = Some(true);
                }
            });
        });
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            done = Some(true);
        }
        match done {
            Some(true) => lay(core, form),
            None if stays => self.form = Some(form),
            _ => {}
        }
    }
}
/// The movie the disc has: a new one is made after its size, rate and sound.
fn first(p: &Path) -> PathBuf {
    let o = orig(p);
    if o.is_file() { o } else { p.into() }
}
fn lay(core: &mut Core, form: Form) {
    let (path, name) = (core.path(&form.rel), base_name(form.rel.as_ref()));
    let what = line!("new video for %s", &name);
    core.edit(what, move |tell| {
        let old = Avi::file(&first(&path))?;
        let made = movie::import(&old, &form.rel, &form.new, &mut |k, n| tell.progress(k, n), &mut |l| tell.say(l))?;
        let e = edits::whole_files(vec![(path, made)], line!("movie %s", name), "movies", Page::Movies.name(), Some(format!("file|{}", form.rel.to_uppercase())))?;
        Ok((Some(e), Vec::new()))
    }, |_| {});
}

// ---- the player ------------------------------------------------------------------------------------------------------------------

enum Came {
    /// The clock starts: its frames, their rate, the sound.
    Start(usize, f64, Option<Pcm>),
    Frame(usize, ColorImage),
    End(usize),
    Bad(Line),
}
/// A movie in a window of its own: its frames at its rate, some left out to keep time, and its sound.
struct Player {
    title: String,
    rx: Receiver<Came>,
    gone: Arc<AtomicBool>,
    clock: Arc<Mutex<Option<Instant>>>,
    /// The frame that came too early.
    next: Option<(usize, ColorImage)>,
    picture: Option<TextureHandle>,
    sound: Option<Playing>,
    shape: f64,
    size: (f32, f32),
    of: usize,
    fps: f64,
    text: String,
    over: bool,
}
impl Drop for Player {
    fn drop(&mut self) {
        self.gone.store(true, Relaxed);
        if let Some(s) = &self.sound {
            s.stop();
        }
    }
}
impl Player {
    fn new(core: &Core, rel: String) -> Player {
        let (tx, rx) = sync_channel(4);
        let (gone, clock) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let (path, stop, time, tell) = (core.path(&rel), gone.clone(), clock.clone(), core.tell.clone());
        let head = Avi::open(&path).ok().map(|a| (a.w, a.h)).filter(|x| x.0 > 0 && x.1 > 0).unwrap_or((512, 384));
        let shape = movie::screen_shape(&rel, head.0, head.1);
        let wide = if head.0 < 400 { head.0 * 2 } else { head.0.max(640) } as f32;
        std::thread::spawn(move || {
            if let Err(e) = hp2::line::guarded(|| run(&path, &tx, &stop, &time, &tell)) {
                let _ = tx.send(Came::Bad(e.line));
            }
        });
        Player {
            title: base_name(rel.as_ref()), rx, gone, clock, next: None, picture: None, sound: None, shape, size: (wide, wide / shape as f32),
            of: 0, fps: 30.0, text: String::new(), over: false,
        }
    }
    fn show(&mut self, core: &Core, ctx: &Context) -> bool {
        if !core.ready {
            return false;
        }
        self.come(ctx);
        let id = Id::unique("movie player");
        let title = self.title.clone();
        ui::window(ctx, id, &title, vec2(self.size.0 + 20.0, self.size.1 + 46.0), |ui| ui::from_below(ui, |ui| {
            ui::muted(ui, &self.text);
            let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
            ui.painter().rect_filled(r, 0.0, Color32::BLACK);
            if let Some(im) = &self.picture {
                let size = ui::fit((1000.0 * self.shape) as usize, 1000, r.size(), true);
                let at = Align2::CENTER_CENTER.align_size_within_rect(size, r);
                ui.painter().image(im.id(), Rect::from_min_size(at.min, size), WHOLE, Color32::WHITE);
            }
            if !self.over {
                ui.ctx().request_repaint_after_secs(0.5 / self.fps.max(1.0) as f32);
            }
        }))
    }
    /// What its thread has made: the last frame whose time has come.
    fn come(&mut self, ctx: &Context) {
        let mut now = None;
        loop {
            let due = self.clock.lock().map_or(0, |t| (t.elapsed().as_secs_f64() * self.fps) as usize);
            match self.next.take() {
                Some((k, im)) if k <= due => now = Some((k, im)),
                Some(early) => {
                    self.next = Some(early);
                    break;
                }
                None => match self.rx.try_recv() {
                    Ok(Came::Start(n, fps, sound)) => {
                        (self.of, self.fps) = (n, fps);
                        self.sound = sound.map(|s| play::play(&s, 0.0));
                        *self.clock.lock() = Some(Instant::now());
                    }
                    Ok(Came::Frame(k, im)) => self.next = Some((k, im)),
                    Ok(Came::End(n)) => (self.text, self.over) = (t!("end (%d frames)", n), true),
                    Ok(Came::Bad(l)) => (self.text, self.over) = (crate::lang::say(&l), true),
                    Err(_) => break,
                },
            }
        }
        if let Some((k, im)) = now {
            if !self.over {
                self.text = t!("frame %d of %d, %.1f s", k + 1, self.of.max(k + 1), (k + 1) as f64 / self.fps);
            }
            match &mut self.picture {
                Some(t) => t.set(im, TextureOptions::LINEAR),
                None => self.picture = Some(ctx.load_texture("movie", im, TextureOptions::LINEAR)),
            }
        }
    }
}
/// Decodes the movie as fast as its window takes it; a frame whose time is past is not sent.
fn run(path: &Path, tx: &SyncSender<Came>, stop: &AtomicBool, clock: &Mutex<Option<Instant>>, tell: &Teller) -> Res<()> {
    let a = Arc::new(Avi::open(path)?);
    let fps = if a.fps() > 0.0 { a.fps() } else { 30.0 };
    // no sound is still a movie
    let sound = hp2::line::guarded(|| Ok(a.sound())).unwrap_or_else(|e| { tell.say(line!("sound: %s", e.line)); None });
    let _ = tx.send(Came::Start(if a.ours() { a.count() } else { 0 }, fps, sound));
    let mut n = 0;
    for f in a.frames()? {
        if stop.load(Relaxed) {
            return Ok(());
        }
        let f = f?;
        n += 1;
        let late = clock.lock().is_some_and(|t| (t.elapsed().as_secs_f64() * fps) as usize > n);
        if !late && tx.send(Came::Frame(n - 1, ColorImage::from_rgb([f.w, f.h], &f.px))).is_err() {
            return Ok(());
        }
    }
    let _ = tx.send(Came::End(n));
    Ok(())
}
