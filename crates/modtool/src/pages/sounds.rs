//! The game's sounds: the effects banks and the speech; and what the Music page and a car's Sound tab share with them, the
//! sources opened (Store) and the list of one with the waveform of the chosen sound (Panel).

use super::pictures::number;
use crate::app::{Core, Mark, Page, Teller};
use crate::lang::{say, tr};
use crate::theme::p;
use crate::ui::{self, Chosen, Col, col};
use crate::wave::{Lane, Wave};
use crate::t;
use eframe::egui::{Frame, Id, Layout, Align, Margin, Panel as Bar, RichText, Ui, vec2};
use hp2::audio::{self, Pcm};
use hp2::edits::{self, Of};
use hp2::history::{base_name, rel_to};
use hp2::sound::{self, Info, Key, Kind, Sounds, Source};
use hp2::stage::{self, Stamp};
use hp2::{Line, Res, assets, car, line};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const COLS: [Col; 4] = [col("SOUND", 0.0), col("SECONDS", 90.0), col("RATE (HZ)", 100.0), col("CHANNELS", 120.0)];
const TUNES: [Col; 4] = [col("TRACK", 0.0), col("SECONDS", 90.0), col("GENRE", 140.0), col("PLAYS", 130.0)];
const BANKS: [(&str, &str); 8] = [
    ("COMMON", "Every race"), ("INGAME", "Effects of a race"), ("FRONTEND", "The menus"), ("ALPINE", "Alpine tracks"),
    ("DESERT", "Desert tracks"), ("GREECE", "Mediterranean tracks"), ("PARKLAND", "Parkland tracks"), ("TROPICAL", "Tropical tracks"),
];

pub fn audio_filter() -> Vec<(String, Vec<&'static str>)> {
    vec![(tr("Music files").into(), audio::EXTS.to_vec()), (tr("All files").into(), vec!["*"])]
}

// ---- the sources opened -------------------------------------------------------------------------------------------------------

type Got = Result<Arc<Sounds>, Line>;
type Disc = Arc<Mutex<Option<(Vec<(PathBuf, bool)>, Arc<Sounds>)>>>;
#[derive(Default)]
struct Slot {
    files: Vec<PathBuf>,
    stamps: Vec<Stamp>,
    /// Empty while they are read.
    got: Arc<Mutex<Option<Got>>>,
}
#[derive(Clone)]
struct Known {
    source: Source,
    files: Vec<PathBuf>,
    name: Line,
    changed: bool,
    laid: Option<Arc<Sounds>>,
}
/// The sources of the game, each opened once for the whole window.
#[derive(Default)]
pub struct Store {
    turn: u64,
    all: Vec<Known>,
    open: FxHashMap<Source, Slot>,
    /// The cars' folders and their engines' banks.
    engines: Vec<(String, Source)>,
    /// The original looked at last, to compare with.
    disc: Disc,
}
impl Core {
    fn sources(&mut self) -> &[Known] {
        if self.sounds.turn != self.turn && self.ready {
            let data = self.data.clone();
            let (engines, cars) = (sound::engine_banks(&data), self.cars());
            let called = |types: &[String]| {
                let mut out: Vec<Line> = Vec::new();
                for t in types {
                    let n = cars.iter().find(|c| c.types.contains(t)).map_or_else(|| Line::plain(t), |c| c.short.clone());
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
                let more = if out.len() > 3 { "…" } else { "" };
                line!("Engine: %s", out.iter().take(3).map(say).collect::<Vec<_>>().join(", ") + more)
            };
            let banks = sound::banks(&data).into_iter().map(|b| {
                let up = b.name.to_uppercase();
                let name = match engines.iter().find(|e| e.0 == up) {
                    Some(e) => called(&e.1),
                    None => BANKS.iter().find(|x| x.0 == up).map_or_else(|| Line::plain(&b.name), |x| x.1.into()),
                };
                (Source { kind: Kind::Effects, name: b.name }, vec![b.msh, b.msb], name)
            });
            let others = sound::sources(&data).into_iter().filter(|s| s.kind != Kind::Effects).map(|s| {
                let name = if s.kind == Kind::Music { "the music".into() } else { line!("Speech: %s", named(&s.name)) };
                let files = s.files(&data).unwrap_or_default();
                (s, files, name)
            });
            self.sounds.all = banks.chain(others).map(|(source, files, name)| {
                let changed = files.iter().any(|p| stage::changed(p));
                Known { laid: edits::laid_sounds(&files, &source), source, files, name, changed }
            }).collect();
            let recs = stage::read(&self.path(assets::GLOBALB)).and_then(|b| car::records(&b)).unwrap_or_default();
            self.sounds.engines = cars.iter().filter_map(|c| {
                let e = sound::engine_of(car::car_type(&recs, &c.folder)?);
                let bank = self.sounds.all.iter().find(|k| k.source.kind == Kind::Effects && k.source.name.to_uppercase() == e)?;
                Some((c.folder.clone(), bank.source.clone()))
            }).collect();
            self.sounds.turn = self.turn;
        }
        &self.sounds.all
    }
    fn source(&mut self, src: &Source) -> Option<Known> {
        self.sources().iter().find(|k| k.source == *src).cloned()
    }
    /// A source's sounds as they will be; none while they are being read.
    fn opened(&mut self, src: &Source) -> Option<Got> {
        let Some(k) = self.source(src) else { return Some(Err(line!("There is no sound bank %s.", &src.name))) };
        if let Some(s) = k.laid {
            return Some(Ok(s));
        }
        let stamps: Vec<Stamp> = k.files.iter().map(|p| stage::stamp(p)).collect();
        let open = &mut self.sounds.open;
        if src.kind == Kind::Speech {
            open.retain(|s, _| s.kind != Kind::Speech || s == src);     // 300 MB each
        }
        let slot = open.entry(src.clone()).or_default();
        if slot.stamps != stamps || slot.files != k.files {
            *slot = Slot { files: k.files.clone(), stamps, got: Arc::default() };
            let (got, src, ctx) = (slot.got.clone(), src.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let read = || src.read(&k.files.iter().map(|p| stage::read(p)).collect::<Res<Vec<_>>>()?);
                *got.lock() = Some(hp2::line::guarded(read).map(Arc::new).map_err(|f| f.line));
                ctx.request_repaint();
            });
        }
        slot.got.lock().clone()
    }
    /// The effects' banks and the languages of speech, by the names the page gives them.
    pub fn sounds_named(&mut self) -> Vec<(String, Source)> {
        self.sources().iter().filter(|k| k.source.kind != Kind::Music).map(|k| (say(&k.name), k.source.clone())).collect()
    }
    /// The source an edit of its sounds is about.
    pub fn source_edited(&mut self, key: &str) -> Option<Source> {
        self.sources().iter().find(|k| edits::sound_key(&k.source) == key).map(|k| k.source.clone())
    }
    /// The bank of a car's engine.
    pub fn engine(&mut self, folder: &str) -> Option<Source> {
        self.sources();
        self.sounds.engines.iter().find(|e| e.0 == folder).map(|e| e.1.clone())
    }
}
/// The source as the original has it, kept for the next question.
fn original(disc: &Disc, src: &Source, files: &[PathBuf]) -> Res<Arc<Sounds>> {
    let key: Vec<(PathBuf, bool)> = files.iter().map(|p| (p.clone(), hp2::history::orig(p).is_file())).collect();
    let mut disc = disc.lock();
    if let Some((k, s)) = &*disc && *k == key {
        return Ok(s.clone());
    }
    *disc = None;
    let s = Arc::new(src.read(&files.iter().map(|p| stage::original(p)).collect::<Res<Vec<_>>>()?)?);
    *disc = Some((key, s.clone()));
    Ok(s)
}
/// ENGLISH: English.
fn named(lang: &str) -> String {
    let mut c = lang.chars();
    c.next().into_iter().chain(c.flat_map(char::to_lowercase)).collect()
}

// ---- the list of a source -------------------------------------------------------------------------------------------------------

#[derive(Clone, PartialEq)]
enum Row {
    /// A bank of the speech, which opens to its clips.
    Bank(usize),
    Sound(Key),
}
type Seen = Arc<Mutex<Option<(u64, Vec<Lane>, Line)>>>;
pub struct Panel {
    id: &'static str,
    page: Page,
    pub source: Option<Source>,
    /// As people know it.
    name: Line,
    sounds: Option<Arc<Sounds>>,
    trouble: Option<Line>,
    rows: Vec<Row>,
    shown: u64,
    banks: BTreeSet<usize>,
    chosen: Chosen,
    /// To be chosen when it is there.
    pub want: Option<Key>,
    jump: Option<usize>,
    wave: Wave,
    /// What the waveform is of, and what comes for it from another thread.
    of: Option<(Arc<Sounds>, Key)>,
    turn: u64,
    seen: Seen,
    /// The lane to be heard as soon as it is there.
    hear: Option<usize>,
}
impl Panel {
    pub fn new(id: &'static str, page: Page) -> Panel {
        Panel {
            id, page, source: None, name: Line::plain(""), sounds: None, trouble: None, rows: Vec::new(), shown: 0, banks: BTreeSet::new(), chosen: Chosen::default(),
            want: None, jump: None, wave: Wave::default(), of: None, turn: 0, seen: Seen::default(), hear: None,
        }
    }
    fn music(&self) -> bool {
        self.source.as_ref().is_some_and(|s| s.kind == Kind::Music)
    }
    pub fn halt(&mut self) {
        self.wave.halt();
        self.hear = None;
    }
    pub fn tunes(&self) -> Option<&sound::Jukebox> {
        match self.sounds.as_deref() {
            Some(Sounds::Music(j)) => Some(j),
            _ => None,
        }
    }
    /// The music changed at once: make() answers the track to be chosen after it, or that nothing changed.
    pub fn change_tunes(&mut self, core: &Core, make: impl FnOnce(&mut sound::Jukebox) -> Res<Option<usize>>) -> Res<()> {
        let Some(mut j) = self.tunes().cloned() else { return Ok(()) };
        if let Some(i) = make(&mut j)? {
            edits::set_sounds(&core.data, &Source::music(), Sounds::Music(j), &self.of())?;
            self.want = Some(Key::Tune(i));
        }
        Ok(())
    }
    fn of(&self) -> Of {
        Of::named(self.name.clone(), self.page.name())
    }

    /// The source shown, as it is now; the same one keeps what is chosen in it.
    pub fn follow(&mut self, core: &mut Core, src: Option<&Source>, words: &str) {
        if self.source.as_ref() != src {
            self.halt();
            *self = Panel { source: src.cloned(), turn: self.turn + 1, ..Panel::new(self.id, self.page) };
        }
        let Some(src) = src else { return };
        if let Some(k) = core.source(src) {
            self.name = k.name;
        }
        match core.opened(src) {
            None if self.sounds.is_none() => self.trouble = Some(line!("reading %s…", self.name.clone())),
            None => {}
            Some(Err(e)) => (self.sounds, self.trouble) = (None, Some(e)),
            Some(Ok(s)) => {
                self.trouble = None;
                if self.sounds.as_ref().is_none_or(|x| !Arc::ptr_eq(x, &s)) {
                    (self.sounds, self.shown) = (Some(s), 0);
                }
            }
        }
        let key = number((1, words, &self.banks, self.sounds.is_some()));
        if self.shown != key {
            self.shown = key;
            self.fill(words);
        }
        if let Some(k) = self.want.clone() && let Some(i) = self.rows.iter().position(|r| *r == Row::Sound(k.clone())) {
            self.chosen.only(i);
            (self.want, self.jump) = (None, Some(i));
        }
        self.look(core);
    }
    fn fill(&mut self, words: &str) {
        let keep = self.keys();
        self.rows = match self.sounds.as_deref() {
            None => Vec::new(),
            Some(Sounds::Speech(s)) => {
                let words = words.trim().to_uppercase();
                let has = |b: &usize| format!("BANK {b}  {}", s.name(*b).to_uppercase()).contains(&words);
                (0..s.banks.len()).filter(has).flat_map(|b| {
                    let clips = if self.banks.contains(&b) { s.banks[b].count() } else { 0 };
                    std::iter::once(Row::Bank(b)).chain((0..clips).map(move |i| Row::Sound(Key::Clip(b, i))))
                }).collect()
            }
            Some(s) => {
                let words = words.trim().to_uppercase();
                s.items().into_iter().map(|i| i.0).filter(|k| title(s, k).to_uppercase().contains(&words)).map(Row::Sound).collect()
            }
        };
        self.chosen = Chosen::default();
        self.chosen.rows = (0..self.rows.len()).filter(|i| matches!(&self.rows[*i], Row::Sound(k) if keep.contains(k))).collect();
        self.jump = self.chosen.first();
    }
    pub fn keys(&self) -> HashSet<Key> {
        self.chosen.rows.iter().filter_map(|i| match self.rows.get(*i)? { Row::Sound(k) => Some(k.clone()), _ => None }).collect()
    }
    /// The one chosen sound; asked for when it is not one.
    pub fn one(&self, core: &mut Core) -> Option<Key> {
        let mut k = self.keys();
        if k.len() == 1 {
            return k.drain().next();
        }
        core.hint(if self.music() { "Select one track first." } else { "Select one sound first." });
        None
    }

    /// The chosen sound's waveform and, when it was replaced, the original's; they are read on another thread.
    fn look(&mut self, core: &Core) {
        let seen = self.seen.lock().take();
        if let Some((turn, lanes, note)) = seen && turn == self.turn {
            self.wave.set(lanes, say(&note));
            if let Some(lane) = self.hear.take() {
                self.hear_lane(lane);
            }
        }
        let first = self.chosen.rows.iter().find_map(|i| match self.rows.get(*i)? { Row::Sound(k) => Some(k.clone()), _ => None });
        let of = self.sounds.clone().zip(first);
        if match (&self.of, &of) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0) && a.1 == b.1, _ => false } {
            return;
        }
        self.of = of.clone();
        self.turn += 1;
        let Some((s, key)) = of else { return self.wave.set(Vec::new(), String::new()) };
        self.wave.set(Vec::new(), t!("reading %s…", title(&s, &key)));
        let src = self.source.clone().unwrap();
        let known = core.sounds.all.iter().find(|k| k.source == src).cloned();
        let (disc, seen, turn, ctx) = (core.sounds.disc.clone(), self.seen.clone(), self.turn, core.ctx.clone());
        std::thread::spawn(move || {
            let lanes = || -> Res<(Vec<Lane>, Line)> {
                let pcm = s.pcm(&key);
                let was: Option<Option<Pcm>> = match known.filter(|k| k.changed) {
                    Some(k) => {
                        let o = original(&disc, &src, &k.files)?;
                        Some(s.same_in(&key, &o).map(|k| o.pcm(&k)))
                    }
                    None => None,
                };
                Ok(match was {
                    Some(None) => (vec![Lane::new("current", pcm)], "a track of its own: not in the original".into()),
                    Some(Some(o)) if o != pcm => (vec![Lane::new("current", pcm), Lane::new("original", o)],
                                                  "replaced: click a waveform to play it from there, or use Play / Play original".into()),
                    _ => (vec![Lane::new("current", pcm)], "same as original".into()),
                })
            };
            // a damaged sound: said, the page goes on
            let (lanes, note) = hp2::line::guarded(lanes).unwrap_or_else(|e| (Vec::new(), line!("can't read it: %s", e.line)));
            *seen.lock() = Some((turn, lanes, note));
            ctx.request_repaint();
        });
    }
    fn hear_lane(&mut self, lane: usize) -> bool {
        self.wave.play(lane, 0.0);
        lane < self.wave.lanes.len()
    }
    fn hear(&mut self, core: &mut Core, lane: usize) {
        if self.one(core).is_none() {
            return;
        }
        if self.wave.lanes.is_empty() {
            self.hear = Some(lane);
        } else if !self.hear_lane(lane) {
            core.say("it is the original already");
        }
    }
    pub fn listen(&mut self, core: &mut Core, ui: &mut Ui) {
        if ui::button(ui, "Play") {
            self.hear(core, 0);
        }
        if ui::button(ui, "Play original") {
            self.hear(core, 1);
        }
        if ui::button(ui, "Stop") {
            self.halt();
        }
    }
    /// The list over the waveform; true: a sound was pressed twice.
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) -> bool {
        let air = Frame::NONE.inner_margin(Margin { top: 8, ..Margin::ZERO });
        Bar::bottom(Id::unique((self.id, "wave"))).exact_size(self.wave.height() + 8.0).resizable(false).show_separator_line(false).frame(air).show(ui, |ui| self.wave.ui(ui));
        let mut twice = false;
        ui::rest(ui, |ui| {
            let Some(s) = self.sounds.clone() else {
                if let Some(l) = &self.trouble {
                    ui::muted(ui, say(l));
                }
                return;
            };
            let (rows, banks) = (&self.rows, &self.banks);
            let cols = if self.music() { &TUNES } else { &COLS };
            let hit = ui::table(ui, self.id, cols, rows.len(), &self.chosen, self.jump.take(), &mut |i| cells(&s, &rows[i], banks));
            let Some(h) = hit else { return };
            self.chosen.press(h);
            match &self.rows[h.row] {
                Row::Bank(b) if ui.input(|i| i.pointer.primary_clicked()) && !h.ctrl && !h.shift => {
                    let b = *b;
                    if !self.banks.remove(&b) {
                        self.banks.insert(b);
                    }
                }
                Row::Sound(_) => twice = h.double,
                _ => {}
            }
        });
        if twice && !self.music() {
            self.hear(core, 0);
        }
        twice
    }

    // ---- files in and out

    pub fn save(&self, core: &mut Core, all: bool) {
        let (Some(s), keys) = (self.sounds.clone(), self.keys()) else { return };
        if !all && keys.is_empty() {
            return core.hint(if self.music() { "Select tracks first." } else { "Select sounds first." });
        }
        core.pick_folder("Folder for the WAV files", move |app, out| {
            let to = out.display().to_string();
            app.core.run("save sounds as WAV", move |_| sound::export(&s, &out, (!all).then_some(&keys)), |app, n| app.core.say(line!("%d WAV files saved in %s", n, to)));
        });
    }
    pub fn replace(&self, core: &mut Core) {
        let (Some(k), Some(s)) = (self.one(core), &self.sounds) else { return };
        let (me, name) = (self.handle(), title(s, &k));
        core.pick_file(t!("Sound file for %s", name), audio_filter(), move |app, p| me.put(&mut app.core, k, p));
    }
    /// A file for the chosen sound.
    pub fn take_file(&self, core: &mut Core, file: PathBuf) {
        if let Some(k) = self.one(core) {
            self.handle().put(core, k, file);
        }
    }
    pub fn take_folder(&self, core: &mut Core) {
        let me = self.handle();
        core.pick_folder("Folder with the WAV files", move |app, d| me.folder(&mut app.core, d));
    }
    pub fn handle(&self) -> Handle {
        Handle { source: self.source.clone(), sounds: self.sounds.clone(), of: self.of() }
    }
    pub fn restore(&self, core: &mut Core, title: &'static str, question: Option<&'static str>) {
        let Some(k) = self.source.as_ref().and_then(|s| core.source(s)) else { return };
        if !k.changed {
            return core.hint("It is the original already.");
        }
        let (rels, page) = (k.files.iter().map(|p| rel_to(p, &core.data)).collect(), self.page);
        let text = question.map_or_else(|| t!("Put the original sounds back: %s?", k.name.clone()), |q| tr(q).into());
        core.sure(title, text, move |app| app.core.file_back(rels, line!("the original sounds: %s", k.name), "sound", page));
    }
    /// The chip at the head of the page.
    pub fn changed(&self, core: &mut Core) -> Option<bool> {
        core.source(self.source.as_ref()?).map(|k| k.changed)
    }
}
/// A source opened, for what is done to it later.
#[derive(Clone)]
pub struct Handle {
    source: Option<Source>,
    sounds: Option<Arc<Sounds>>,
    of: Of,
}
impl Handle {
    /// The source changed on a job's thread, as one edit; then() with what the change answered.
    pub fn change<T: Send + 'static>(
        self, core: &mut Core, what: Line, make: impl FnOnce(&Teller, &mut Sounds) -> Res<(bool, T)> + Send + 'static, then: impl FnOnce(&mut crate::app::App, T) + Send + 'static,
    ) {
        let (Some(src), Some(s)) = (self.source, self.sounds) else { return };
        let (data, of) = (core.data.clone(), self.of);
        core.run(what, move |tell| {
            let mut s = (*s).clone();
            let (changed, told) = make(tell, &mut s)?;
            if changed {
                edits::set_sounds(&data, &src, s, &of)?;
            }
            Ok(told)
        }, then);
    }
    fn put(self, core: &mut Core, key: Key, file: PathBuf) {
        self.change(core, line!("replace with %s", base_name(&file)), move |_, s| {
            s.replace(vec![(key, audio::read(&file)?)])?;
            Ok((true, ()))
        }, |_, ()| {});
    }
    /// WAVs into this source by the names saving them gives.
    pub fn folder(self, core: &mut Core, folder: PathBuf) {
        self.change(core, "take the WAV files of a folder".into(), move |_, s| {
            let r = sound::import(s, &folder)?;
            Ok((!r.changed.is_empty(), r))
        }, |app, r| {
            let mut wrong: Vec<String> = r.bad.iter().map(|(f, why)| t!("%s: %s", f, why.clone())).collect();
            wrong.extend(r.unknown.iter().map(|f| t!("%s: there is no sound of that name here", f)));
            let mut text = t!("%d replaced, %d are the same as they were.", r.changed.len(), r.same.len());
            if !wrong.is_empty() {
                text += &format!("\n\n{}\n{}", tr("Not taken:"), wrong.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
                if wrong.len() > 12 {
                    text += &t!("\n… and %d more", wrong.len() - 12);
                }
            }
            app.core.tell_box(if wrong.is_empty() { Mark::Info } else { Mark::Warn }, tr("WAV files"), text);
        });
    }
}
/// A sound's name in the list.
fn title(s: &Sounds, k: &Key) -> String {
    match (s, k) {
        (Sounds::Effects(b), Key::Patches(idx)) => b.patches[idx[0]].name(),
        (Sounds::Music(j), Key::Tune(i)) => {
            let Info { artist, title, .. } = j.tunes[*i].info();
            if !artist.is_empty() { format!("{artist} - {title}") } else if title.is_empty() { j.tunes[*i].name.clone() } else { title }
        }
        (_, Key::Clip(_, i)) => t!("clip %d", *i),
        _ => String::new(),
    }
}
fn cells(s: &Sounds, r: &Row, open: &BTreeSet<usize>) -> Vec<String> {
    let (k, sp) = match (r, s) {
        (Row::Sound(k), s) => (k, matches!(s, Sounds::Speech(_))),
        (Row::Bank(b), Sounds::Speech(s)) => {
            let mark = if open.contains(b) { "▾" } else { "▸" };
            return vec![format!("{mark} {}", t!("bank %d  %s", *b, s.name(*b)).trim()), String::new(), String::new(), t!("%d clips", s.banks[*b].count())];
        }
        _ => return vec![String::new(); 4],
    };
    let f = s.facts(k);
    let name = format!("{}{}{}", if sp { "        " } else { "" }, title(s, k), if s.is_new(k) { " ●" } else { "" });
    if let (Sounds::Music(j), Key::Tune(i)) = (s, k) {
        let info = j.tunes[*i].info();
        let secs = f.seconds.round_ties_even() as u32;
        return vec![name, format!("{}:{:02}", secs / 60, secs % 60), info.genre, tr(sound::MODES[info.mode]).into()];
    }
    let kind = format!("{}{}", tr(if f.stereo { "stereo" } else { "mono" }), if f.loops { tr(", loops") } else { "" });
    vec![name, format!("{:.2}", f.seconds), f.rate.to_string(), kind]
}

// ---- the page --------------------------------------------------------------------------------------------------------------------

pub struct SoundsPage {
    panel: Panel,
    source: Option<Source>,
}
impl Default for SoundsPage {
    fn default() -> SoundsPage {
        SoundsPage { panel: Panel::new("sounds", Page::Sounds), source: None }
    }
}
impl SoundsPage {
    pub fn go(&mut self, source: Source) {
        self.source = Some(source);
    }
    fn follow(&mut self, core: &mut Core) -> Vec<(Source, Line)> {
        let all: Vec<(Source, Line)> = core.sources().iter().filter(|k| k.source.kind != Kind::Music).map(|k| (k.source.clone(), k.name.clone())).collect();
        if !all.iter().any(|(s, _)| Some(s) == self.source.as_ref()) {
            self.source = all.first().map(|x| x.0.clone());
        }
        let words = core.filters.get(&Page::Sounds).cloned().unwrap_or_default();
        self.panel.follow(core, self.source.as_ref(), &words);
        all
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.follow(core);
        (say(&self.panel.name), self.panel.changed(core))
    }
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        let all = self.follow(core);
        let mut back = false;
        ui::side(ui, "sounds side", |ui| back = ui::danger(ui, "Restore original"), |ui| {
            ui::head(ui, "LISTEN");
            self.panel.listen(core, ui);
            ui::head(ui, "SOUND");
            if ui::accent(ui, "Replace with a file…") {
                self.panel.replace(core);
            }
            if ui::button(ui, "Save selected as WAV…") {
                self.panel.save(core, false);
            }
            ui::head(ui, "WHOLE LIST");
            if ui::button(ui, "Save all as WAV…") {
                self.panel.save(core, true);
            }
            if ui::button(ui, "Take a folder of WAVs…") {
                self.panel.take_folder(core);
            }
            ui::note(ui, "A WAV goes to the sound of its own name, as saving them names the files.");
            ui::head(ui, "ALL GAME SOUND");
            if ui::button(ui, "Save every sound…") {
                save_tree(core);
            }
            if ui::button(ui, "Take every sound…") {
                core.pick_folder("Folder with Effects, Music and Speech", |app, d| take_tree(&mut app.core, d));
            }
            if ui::button(ui, "BAN & DAT Rewrite…") {
                self.speech_anew(core);
            }
        });
        if back {
            self.panel.restore(core, "Restore original", None);
        }
        ui::rest(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Sounds of")).color(p().muted));
                let mut k = all.iter().position(|(s, _)| Some(s) == self.source.as_ref()).unwrap_or(0);
                let names: Vec<String> = all.iter().map(|(_, n)| say(n)).collect();
                let room = vec2((ui.available_width() * 0.6).min(400.0), 26.0);
                ui.allocate_ui_with_layout(room, Layout::left_to_right(Align::Center), |ui| if ui::combo(ui, "sound source", &mut k, &names) {
                    self.source = Some(all[k].0.clone());
                });
                let files = self.source.as_ref().and_then(|s| core.source(s)).map_or(Vec::new(), |k| k.files);
                ui.add_space(4.0);
                ui::cut_label(ui, &files.iter().map(|f| base_name(f)).collect::<Vec<_>>().join(", "));
            });
            ui.add_space(4.0);
            self.panel.ui(core, ui);
        });
    }
    /// A sound dropped on the page goes into the chosen one.
    pub fn take_file(&mut self, core: &mut Core, file: PathBuf) {
        self.follow(core);
        self.panel.take_file(core, file);
    }
    /// A folder dropped: every sound of the game, or this source's.
    pub fn take_dropped(&mut self, core: &mut Core, folder: PathBuf) {
        self.follow(core);
        if is_tree(&folder) { take_tree(core, folder) } else { self.panel.handle().folder(core, folder) }
    }
    /// The original speech with a folder's clips in, each at its own length.
    fn speech_anew(&self, core: &mut Core) {
        let lang = self.source.as_ref().filter(|s| s.kind == Kind::Speech).map(|s| s.name.clone());
        core.pick_folder("Folder with speech WAVs, or with Speech\\<LANGUAGE> in it", move |app, folder| {
            let (core, title) = (&mut app.core, "BAN & DAT Rewrite");
            let pairs = sound::speech_folders(&core.data, &folder, lang.as_deref());
            if pairs.is_empty() {
                let text = t!("There are no speech WAVs in %s.\n\nThey need the names saving them gives (bank0003_19AddPrime_clip00.wav), right in the folder with a speech chosen on this page, or in Speech\\<LANGUAGE> folders.",
                              folder.display().to_string());
                return core.tell_box(Mark::Info, tr(title), text);
            }
            let list = pairs.iter().map(|(l, d)| format!("{l}: {}", d.display())).collect::<Vec<_>>().join("\n");
            let text = t!("%s\n\nThe original speech is made again with these WAVs, each at its own length. What was replaced in it before goes: a clip that is not in the folder is the original one.", list);
            core.sure(title, text, move |app| {
                take_all(&mut app.core, line!("speech from %s", base_name(&folder)), move |data, write, log| sound::speech_anew(data, &folder, lang.as_deref(), write, log));
            });
        });
    }
}
/// A folder as saving every sound makes it, or a part of it.
fn is_tree(folder: &Path) -> bool {
    ["Effects", "Music", "Speech"].iter().any(|s| folder.join(s).is_dir())
}
fn save_tree(core: &mut Core) {
    core.pick_folder("Folder for all the game's sounds", |app, out| {
        let (data, to) = (app.core.data.clone(), out.display().to_string());
        app.core.run("save every sound of the game", move |tell| sound::export_all(&data, &out, &mut |l| tell.say(l)), |app, n| app.core.say(line!("%d WAV files saved in %s", n, to)));
    });
}
fn take_tree(core: &mut Core, folder: PathBuf) {
    take_all(core, line!("sounds from %s", base_name(&folder)), move |data, write, log| sound::import_tree(data, &folder, write, log));
}
type Write<'a> = &'a mut dyn FnMut(stage::Files) -> Res<()>;
/// Whole sources made anew, as one edit.
fn take_all(core: &mut Core, label: Line, make: impl FnOnce(&Path, Write, &mut dyn FnMut(Line)) -> Res<usize> + Send + 'static) {
    let data = core.data.clone();
    core.edit(label.clone(), move |tell| {
        let (mut files, mut bad) = (Vec::new(), Vec::new());
        let n = make(&data, &mut |f| { files.extend(edits::held(f)?); Ok(()) }, &mut |l| if l.bad { bad.push(l) } else { tell.say(l) })?;
        if files.is_empty() {
            return Ok((None, bad));
        }
        let e = edits::sound_files(files, label, Page::Sounds.name())?;
        tell.say(line!("%d sounds taken", n));
        Ok((Some(e), bad))
    }, |_| {});
}

// ---- a car's engine --------------------------------------------------------------------------------------------------------------

pub struct Engine {
    panel: Panel,
}
impl Default for Engine {
    fn default() -> Engine {
        Engine { panel: Panel::new("engine", Page::Cars) }
    }
}
impl Engine {
    pub fn side(&mut self, core: &mut Core, ui: &mut Ui) {
        self.panel.listen(core, ui);
        ui::head(ui, "ENGINE SOUND");
        if ui::accent(ui, "Replace with a file…") {
            self.panel.replace(core);
        }
        if ui::button(ui, "Save selected as WAV…") {
            self.panel.save(core, false);
        }
        if ui::button(ui, "Save all as WAV…") {
            self.panel.save(core, true);
        }
        if ui::button(ui, "Take a folder of WAVs…") {
            self.panel.take_folder(core);
        }
        if ui::button(ui, "Original sound") {
            self.panel.restore(core, "Original sound", None);
        }
        ui::note(ui, "Double-click a sound to hear it.");
    }
    pub fn follow(&mut self, core: &mut Core, folder: &str) {
        let src = core.engine(folder);
        self.panel.follow(core, src.as_ref(), "");
    }
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui, folder: &str) {
        let Some(src) = self.panel.source.clone() else {
            ui::muted(ui, tr("This car has no engine sound of its own."));
            return;
        };
        let cars: Vec<String> = core.cars().iter().filter(|c| c.folder != folder && core.engine(&c.folder).as_ref() == Some(&src)).map(|c| say(&c.name)).collect();
        ui::muted(ui, if cars.is_empty() { tr("Only this car has this sound.").into() } else { t!("The same sound is in: %s. A change is heard in all of them.", cars.join(", ")) });
        ui.add_space(3.0);
        self.panel.ui(core, ui);
    }
    pub fn take_file(&mut self, core: &mut Core, folder: &str, file: PathBuf) {
        self.follow(core, folder);
        self.panel.take_file(core, file);
    }
}
