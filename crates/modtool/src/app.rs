//! The window: what every page works with (the game, the edits not saved yet, one job at a time, the questions), and the pages.
//!
//! The pages change nothing on the disk: they lay edits (hp2::edits) on the window's Stage and read the game's files through
//! it. Save to game writes them all or none.

use crate::lang::{say, tr};
use crate::pages::changes::History;
use crate::pages::{cars, changes, disc, donor, files, home, mods, movies, music, pictures, prefs, screens, sounds, texts, things, tracks};
use crate::settings::Settings;
use crate::view::Gpu;
use crate::{t, theme, win};
use eframe::egui::{self, Context, Key, Modifiers};
use hp2::geometry::Geometry;
use hp2::line::Kind;
use hp2::look::Look;
use hp2::sound::Source;
use hp2::names::{self, What};
use hp2::stage::{self, Laid, Stage};
use hp2::stats::Stats;
use hp2::{Fault, Line, Res, assets, car, line};
use rustc_hash::FxHashMap;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

pub const NAME: &str = "NFSHP2 Mod Tool";

/// How large the window opens and how small it may be, at Windows' own scale: as the text is large, and never past the screen
/// less the taskbar and the title.
pub fn window_sizes(screen: [f32; 2], scale: f32) -> [[f32; 2]; 2] {
    let room = [(screen[0] - 40.0).max(400.0), (screen[1] - 80.0).max(300.0)];
    [[1360.0, 860.0], [960.0, 600.0]].map(|s| [(s[0] * scale).min(room[0]), (s[1] * scale).min(room[1])])
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Home, Cars, Donor, Tracks, Models, Texts, Screens, Pictures, Music, Sounds, Movies, Changes, Mods, Disc, Files,
}
impl Page {
    /// Its name in the settings and in the edits.
    pub fn name(self) -> &'static str {
        match self {
            Page::Home => "Home", Page::Cars => "Cars", Page::Donor => "Underground car", Page::Tracks => "Tracks",
            Page::Models => "Models", Page::Texts => "Texts", Page::Screens => "Menu screens", Page::Pictures => "Textures",
            Page::Music => "Music", Page::Sounds => "Sounds", Page::Movies => "Movies", Page::Changes => "Changes",
            Page::Mods => "Mod packages", Page::Disc => "Disc image", Page::Files => "All files",
        }
    }
    pub fn section(self) -> Option<&'static Section> {
        SECTIONS.iter().find(|s| s.pages.iter().any(|p| p.0 == self))
    }
}
pub struct Section {
    pub name: &'static str,
    pub icon: &'static str,
    /// Its pages and their tabs' names.
    pub pages: &'static [(Page, &'static str)],
}
pub static SECTIONS: [Section; 7] = [
    Section { name: "Home", icon: "\u{e80f}", pages: &[(Page::Home, "Home")] },
    Section { name: "Cars", icon: "\u{e804}", pages: &[(Page::Cars, "Cars"), (Page::Donor, "From Underground")] },
    Section { name: "Tracks", icon: "\u{e909}", pages: &[(Page::Tracks, "Tracks")] },
    Section { name: "People & things", icon: "\u{f158}", pages: &[(Page::Models, "People & things")] },
    Section { name: "Texts & menus", icon: "\u{e8d2}",
              pages: &[(Page::Texts, "Texts"), (Page::Screens, "Menu screens"), (Page::Pictures, "Pictures")] },
    Section { name: "Sound & movies", icon: "\u{e8d6}", pages: &[(Page::Music, "Music"), (Page::Sounds, "Sounds"), (Page::Movies, "Movies")] },
    Section { name: "Changes & mods", icon: "\u{e81c}",
              pages: &[(Page::Changes, "My changes"), (Page::Mods, "Mods"), (Page::Disc, "Disc image")] },
];

/// A page, and the thing on it.
#[derive(Clone, Debug)]
pub enum Go {
    To(Page),
    Section(&'static str),
    Car(Option<String>, Option<cars::Tab>),
    Track(String, Option<tracks::Tab>),
    /// A file of pictures, and one of them.
    Pictures(String, Option<String>),
    /// A text by its number.
    Text(i32),
    /// A file of menu screens, the screen in it and the object on that.
    Screen(String, usize, Option<usize>),
    /// A file of people and things.
    Things(String),
    /// The car Underground's takes the place of.
    Donor(String),
    Sound(Source),
    Movie(String),
}

pub type Then = Box<dyn FnOnce(&mut App) + Send>;
enum Msg {
    Say(Line),
    Call(Then),
    Progress(Done),
    /// The edits changed.
    Edited,
}
/// What a job's thread tells the window.
#[derive(Clone)]
pub struct Teller {
    tx: Sender<Msg>,
    ctx: Context,
}
impl Teller {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
    pub fn say(&self, l: impl Into<Line>) {
        self.send(Msg::Say(l.into()));
    }
    /// k of n done.
    pub fn progress(&self, k: usize, n: usize) {
        self.send(Msg::Progress(Done { k, n, percent: false }));
    }
    /// The same of what nobody counts: the window says how many percent.
    pub fn share(&self, k: u64, n: u64) {
        self.send(Msg::Progress(Done { k: (k * 100 / n.max(1)) as usize, n: 100, percent: true }));
    }
    /// On the window's thread.
    pub fn call(&self, f: impl FnOnce(&mut App) + Send + 'static) {
        self.send(Msg::Call(Box::new(f)));
    }
}

#[derive(Clone, Copy)]
pub struct Done {
    pub k: usize,
    pub n: usize,
    pub percent: bool,
}
pub struct Job {
    pub what: Line,
    pub since: Instant,
    pub done: Option<Done>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Light {
    Ok,
    Busy,
    Error,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Info,
    Warn,
    Error,
}
/// A question in the window. `then` gets the button's place; the last one is also what Escape answers.
pub struct Ask {
    pub title: String,
    pub text: String,
    pub mark: Mark,
    pub buttons: Vec<&'static str>,
    pub then: Option<Box<dyn FnOnce(&mut App, usize) + Send>>,
}
/// A file or a folder to choose.
#[derive(Default, Clone)]
pub struct Pick {
    pub title: String,
    pub filters: Vec<(String, Vec<&'static str>)>,
    pub many: bool,
    pub folder: bool,
    /// To save under, with this name.
    pub save: Option<String>,
}
pub fn pictures_filter() -> Vec<(String, Vec<&'static str>)> {
    vec![(tr("Pictures").into(), vec!["png", "jpg", "jpeg", "bmp", "tga", "webp"]), (tr("All files").into(), vec!["*"])]
}

/// What the views need of a car.
pub struct Bits {
    pub geo: Arc<Geometry>,
    pub pics: Arc<assets::Pictures>,
    pub ctype: Option<car::CarType>,
    /// Its skins, and the last `port` of them: those the PC port adds. Of these, the ones of its NFS Edition.
    pub skins: Vec<i32>,
    pub port: usize,
    pub editions: Vec<i32>,
}
/// What the window keeps of the game as it will be, read again after every edit.
#[derive(Default)]
struct Known {
    stats: Option<Option<Arc<Stats>>>,
    cars: Option<Arc<Vec<names::Car>>>,
    tracks: Option<Arc<BTreeMap<String, Line>>>,
    pics: Option<Arc<assets::Pictures>>,
    bits: FxHashMap<String, Arc<Bits>>,
    marks: Option<Arc<BTreeMap<String, BTreeSet<What>>>>,
    look: Option<Arc<Look>>,
    history: Option<Arc<History>>,
}

pub struct Core {
    pub ctx: Context,
    pub settings: Settings,
    pub stage: Arc<Stage>,
    pub gpu: Gpu,
    pub tell: Teller,
    rx: Receiver<Msg>,
    /// The game's folder and its data\ in it.
    pub game: PathBuf,
    pub data: PathBuf,
    /// A game is open.
    pub ready: bool,
    /// The folder that is no game any more.
    pub missing: String,
    /// Another number whenever the game's files are others.
    pub turn: u64,
    known: Known,
    pub page: Page,
    pub filters: FxHashMap<Page, String>,
    /// The car every page shows.
    pub car: String,
    /// The skin last looked at of each car.
    pub skin_of: FxHashMap<String, i32>,
    pub job: Option<Job>,
    pub log: Vec<String>,
    pub status: String,
    pub light: Light,
    pub asks: VecDeque<Ask>,
    pub goes: Vec<Go>,
    pub hwnd: isize,
    /// The game's sounds that are open.
    pub sounds: sounds::Store,
    /// Files given to the image editor.
    pub outside: crate::outside::Outside,
    /// For the checks: what the file dialogs answer.
    pub answers: VecDeque<Vec<PathBuf>>,
    dialog: bool,
    /// Ctrl+S was pressed: saved once the field in use has given its text.
    save_soon: u8,
    /// What was typed last could not be taken: a save pressed with it does not go on.
    refused: bool,
    system_seen: Instant,
    pub close: bool,
}

impl Core {
    // ---- the settings --------------------------------------------------------------------------------------------------------

    pub fn paint(&mut self) {
        theme::choose(self.settings.text("theme"), self.settings.text("accent"));
        theme::apply(&self.ctx);
        win::dark_title(self.hwnd, theme::p().dark);
    }
    /// The size of everything (Settings).
    pub fn scale(&self) -> f32 {
        self.settings.scale()
    }
    pub fn advanced(&self) -> bool {
        self.settings.text("graphics") == "advanced"
    }

    // ---- jobs and what they say ----------------------------------------------------------------------------------------------

    pub fn say(&mut self, l: impl Into<Line>) {
        self.say_text(say(&l.into()));
    }
    fn say_text(&mut self, s: String) {
        if let Some(last) = s.lines().rfind(|l| !l.trim().is_empty()) {
            self.status = last.trim().into();
        }
        self.log.extend(s.lines().map(String::from));
        let over = self.log.len().saturating_sub(5000);
        self.log.drain(..over);
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    /// work() on a thread; then(result) on the window's. When it fails the reason is shown in the window and then is not
    /// called. False: another job is running, which is said.
    pub fn run<T: Send + 'static>(
        &mut self, what: impl Into<Line>, work: impl FnOnce(&Teller) -> Res<T> + Send + 'static,
        then: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> bool {
        let what = what.into();
        if let Some(j) = &self.job {
            let text = t!("Another job is still running:\n%s\n\nTry again when it is done.", &j.what);
            self.tell_box(Mark::Info, tr("One moment"), text);
            return false;
        }
        self.job = Some(Job { what: what.clone(), since: Instant::now(), done: None });
        self.light = Light::Busy;
        self.say(line!("— %s", &what));
        let tell = self.tell.clone();
        std::thread::spawn(move || {
            let r = hp2::line::guarded(|| work(&tell));
            tell.call(move |app| {
                app.core.job = None;
                app.core.light = Light::Ok;
                match r {
                    Ok(x) => then(app, x),
                    Err(e) => app.core.fail(Some(&what), &e),
                }
            });
        });
        true
    }
    /// Why something failed, in words.
    pub fn reason(&self, e: &Fault) -> String {
        if let Kind::Io(code) = e.kind {
            let name = e.line.args.first().map(|a| t!("%s", a.clone())).unwrap_or_default();
            // access denied, write protected; sharing and lock violations
            if [5, 19, 32, 33].contains(&code) {
                return match assets::locked_by(&self.game) {
                    Some(assets::Locked::Game) => t!("%s cannot be written: the game is running. Close it and try again.", name),
                    Some(assets::Locked::Folder) => t!("%s cannot be written: Windows does not let this program write into the game's folder. Start the program as administrator, or move the game out of Program Files.", name),
                    None => t!("%s cannot be written: it is read-only, or another program has it open.", name),
                };
            }
            if [39, 112].contains(&code) {
                return tr("The disk is full.").into();
            }
        }
        say(&e.line)
    }
    pub fn fail(&mut self, what: Option<&Line>, e: &Fault) {
        let name = what.map(say).unwrap_or_default();
        self.say_text(format!("{}: {name}: {}", tr("error"), say(&e.line)));
        self.light = Light::Error;
        let mut head = name.chars();
        let head: String = head.next().into_iter().flat_map(char::to_uppercase).chain(head).collect();
        let text = if head.is_empty() { self.reason(e) } else { format!("{head}\n\n{}", self.reason(e)) };
        self.tell_box(Mark::Error, tr("Not done"), text);
    }

    // ---- questions -----------------------------------------------------------------------------------------------------------

    pub fn tell_box(&mut self, mark: Mark, title: &str, text: impl Into<String>) {
        self.asks.push_back(Ask { title: title.into(), text: text.into(), mark, buttons: vec!["OK"], then: None });
    }
    /// What to do first, for a button pressed too early.
    pub fn hint(&mut self, text: &'static str) {
        self.tell_box(Mark::Info, NAME, tr(text));
    }
    /// Yes: then().
    pub fn sure(&mut self, title: &'static str, text: impl Into<String>, then: impl FnOnce(&mut App) + Send + 'static) {
        self.ask(Mark::Warn, tr(title), text, &["Yes", "No"], |app, k| if k == 0 { then(app) });
    }
    pub fn ask(&mut self, mark: Mark, title: &str, text: impl Into<String>, buttons: &[&'static str], then: impl FnOnce(&mut App, usize) + Send + 'static) {
        self.asks.push_back(Ask { title: title.into(), text: text.into(), mark, buttons: buttons.to_vec(), then: Some(Box::new(then)) });
    }

    // ---- files to choose -----------------------------------------------------------------------------------------------------

    /// Windows' own window for a file, on a thread of its own; then() when something was chosen.
    pub fn pick(&mut self, what: Pick, then: impl FnOnce(&mut App, Vec<PathBuf>) + Send + 'static) {
        if self.dialog {
            return;
        }
        if let Some(a) = self.answers.pop_front() {
            self.tell.call(move |app| then(app, a));
            return;
        }
        self.dialog = true;
        let (tell, start, owner) = (self.tell.clone(), PathBuf::from(self.settings.text("out")), Owner(self.hwnd));
        std::thread::spawn(move || {
            let mut d = rfd::FileDialog::new().set_title(&what.title).set_parent(&owner);
            if start.is_dir() {
                d = d.set_directory(&start);
            }
            for (name, ends) in &what.filters {
                d = d.add_filter(name, ends);
            }
            let got = if let Some(name) = &what.save {
                d.set_file_name(name).save_file().map(|p| vec![p])
            } else if what.folder {
                d.pick_folder().map(|p| vec![p])
            } else if what.many {
                d.pick_files()
            } else {
                d.pick_file().map(|p| vec![p])
            };
            tell.call(move |app| {
                app.core.dialog = false;
                let Some(got) = got.filter(|g| !g.is_empty()) else { return };
                let at = if what.folder { Some(got[0].as_path()) } else { got[0].parent() };
                if let Some(d) = at {
                    app.core.settings.set("out", d.to_string_lossy());
                }
                then(app, got);
            });
        });
    }
    pub fn pick_folder(&mut self, title: &'static str, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
        self.pick(Pick { title: tr(title).into(), folder: true, ..Pick::default() }, |app, mut p| then(app, p.remove(0)));
    }
    pub fn pick_file(&mut self, title: String, filters: Vec<(String, Vec<&'static str>)>, then: impl FnOnce(&mut App, PathBuf) + Send + 'static) {
        self.pick(Pick { title, filters, ..Pick::default() }, |app, mut p| then(app, p.remove(0)));
    }

    // ---- the edits not saved yet ---------------------------------------------------------------------------------------------

    /// make() lays an edit on a job's thread: it answers the edit (none: nothing to change) and the lines that go with it.
    /// What came out otherwise than meant is shown, and the edit kept or not; then() after it.
    pub fn edit(
        &mut self, what: impl Into<Line>, make: impl FnOnce(&Teller) -> Res<(Option<Laid>, Vec<Line>)> + Send + 'static,
        then: impl FnOnce(&mut App) + Send + 'static,
    ) {
        let work = move |tell: &Teller| {
            let (e, lines) = make(tell)?;
            lines.iter().for_each(|l| tell.say(l.clone()));
            Ok((e, lines.into_iter().filter(|l| l.bad).collect::<Vec<_>>()))
        };
        self.run(what, work, |app, (e, bad)| {
            let mut text = bad.iter().take(8).map(|l| format!("• {}", say(l))).collect::<Vec<_>>().join("\n\n");
            if bad.len() > 8 {
                text += &t!("\n• … and %d more (in the log)", bad.len() - 8);
            }
            match e {
                None if bad.is_empty() => app.core.tell_box(Mark::Info, tr("Nothing changed"), tr("The game has it so already.")),
                None => app.core.tell_box(Mark::Warn, tr("Nothing changed"), text),
                Some(_) if bad.is_empty() => then(app),
                Some(e) => app.core.ask(Mark::Warn, tr("Look at this first"), text + tr("\n\nKeep the change?"), &["Yes", "No"], move |app, k| {
                    if k == 0 { then(app) } else { app.core.stage.take_back(&e) }
                }),
            }
        });
    }
    pub fn edit_done(&mut self, what: impl Into<Line>, make: impl FnOnce(&Teller) -> Res<Option<hp2::edits::Done>> + Send + 'static) {
        self.edit(what, |t| Ok(make(t)?.map_or((None, Vec::new()), |d| (Some(d.edit), d.lines))), |_| {});
    }
    pub fn discard(&mut self) {
        let list = self.edits_listed();
        if !list.is_empty() {
            self.ask(Mark::Warn, tr("Discard changes"), t!("Discard everything that is not saved?\n\n%s", list), &["Yes", "No"], |app, k| {
                if k == 0 {
                    app.core.stage.drop_all();
                }
            });
        }
    }
    /// What was typed into a field cannot be: Windows' sound, and the page says why.
    pub fn refuse(&mut self) {
        self.refused = true;
        win::beep();
    }
    /// Lines of a quick edit that came out otherwise than typed.
    pub fn warn(&mut self, lines: &[Line]) {
        let bad: Vec<String> = lines.iter().filter(|l| l.bad).take(8).map(say).collect();
        if !bad.is_empty() {
            self.tell_box(Mark::Warn, tr("Not as typed"), bad.join("\n\n"));
        }
    }
    fn edits_listed(&self) -> String {
        self.stage.edits().iter().take(15).map(|e| format!("• {}", say(&e.label))).collect::<Vec<_>>().join("\n")
    }
    /// Every edit into the game's files, all of them or none; then() after it.
    pub fn save_game(&mut self, then: Option<Then>) {
        if self.refused {
            return;
        }
        if self.stage.is_empty() {
            if let Some(f) = then {
                self.tell.call(f);
            }
            return;
        }
        let s = self.stage.clone();
        self.run("save to the game", move |_| s.commit(), |app, wrote| {
            app.core.say(line!("saved to the game: %d files", wrote.len()));
            match then {
                Some(f) => f(app),
                None if matches!(assets::locked_by(&app.core.game), Some(assets::Locked::Game)) =>
                    app.core.tell_box(Mark::Info, tr("Saved"), tr("The game is running: it shows the changes after you start it again.")),
                None => {}
            }
        });
    }
    /// then() once the edits not saved are saved or given up; Cancel leaves everything as it is.
    pub fn let_go(&mut self, question: &'static str, then: impl FnOnce(&mut App) + Send + 'static) {
        if let Some(j) = &self.job {
            let text = t!("Another job is still running:\n%s\n\nTry again when it is done.", &j.what);
            return self.tell_box(Mark::Info, tr("One moment"), text);
        }
        if self.stage.is_empty() {
            return self.tell.call(then);
        }
        let text = format!("{}\n\n{}", tr(question), self.edits_listed());
        self.ask(Mark::Warn, tr("Not saved"), text, &["Yes", "No", "Cancel"], |app, k| match k {
            0 => app.core.save_game(Some(Box::new(then))),
            1 => {
                app.core.stage.drop_all();
                then(app);
            }
            _ => {}
        });
    }
    /// A file, or a car's or track's files, back to the original.
    pub fn file_back(&mut self, rels: Vec<String>, label: Line, kind: &'static str, page: Page) {
        let data = self.data.clone();
        let l = label.clone();
        self.run(label, move |_| hp2::edits::file_back(&data, &rels, l, kind, page.name()), |app, any| {
            if !any {
                app.core.hint("It is the original already.");
            }
        });
    }

    // ---- the game ------------------------------------------------------------------------------------------------------------

    pub fn path(&self, rel: &str) -> PathBuf {
        hp2::history::under(&self.data, rel)
    }
    pub fn browse_game(&mut self) {
        let title = tr("Select the game folder (the one with speed.exe)");
        self.pick(Pick { title: title.into(), folder: true, ..Pick::default() }, |app, p| app.open_game(p[0].clone()));
    }
    /// The files are read anew.
    pub fn renew(&mut self) {
        self.turn += 1;
        self.known = Known::default();
    }
    pub fn stats(&mut self) -> Option<Arc<Stats>> {
        let data = &self.data;
        self.known.stats.get_or_insert_with(|| Stats::load(data, stage::read).ok().map(Arc::new)).clone()
    }
    /// Every car: its folder, its name, its group, its car types.
    pub fn cars(&mut self) -> Arc<Vec<names::Car>> {
        if !self.ready {
            return Arc::default();
        }
        if self.known.cars.is_none() {
            let stats = self.stats();
            self.known.cars = Some(Arc::new(names::cars(&self.data, stats.as_deref())));
        }
        self.known.cars.clone().unwrap()
    }
    pub fn car_info(&mut self, folder: &str) -> Option<names::Car> {
        self.cars().iter().find(|c| c.folder == folder).cloned()
    }
    /// {FOLDER: name}, for the edits' names.
    pub fn titles(&mut self) -> BTreeMap<String, Line> {
        self.cars().iter().map(|c| (c.folder.to_uppercase(), c.name.clone())).collect()
    }
    /// What differs from the original, by the car.
    pub fn marks(&mut self) -> Arc<BTreeMap<String, BTreeSet<What>>> {
        if self.known.marks.is_none() {
            let cars = self.cars();
            let m = names::changed(&self.data, &cars).unwrap_or_else(|e| {
                self.say(line!("cars: what is changed was not found (%s)", e));
                BTreeMap::new()
            });
            self.known.marks = Some(Arc::new(m));
        }
        self.known.marks.clone().unwrap()
    }
    /// The tracks by their folders' names, and their own.
    pub fn tracks(&mut self) -> Arc<BTreeMap<String, Line>> {
        let data = &self.data;
        self.known.tracks.get_or_insert_with(|| Arc::new(names::tracks(data))).clone()
    }
    pub fn track_title(&mut self, track: &str) -> Line {
        self.tracks().get(track).cloned().unwrap_or_else(|| Line::plain(track))
    }
    /// The cars' and the shared pictures.
    pub fn car_pictures(&mut self) -> Res<Arc<assets::Pictures>> {
        if self.known.pics.is_none() {
            self.known.pics = Some(Arc::new(assets::Pictures::of_cars(&self.data)?));
        }
        Ok(self.known.pics.clone().unwrap())
    }
    pub fn bits(&mut self, car: &str) -> Res<Arc<Bits>> {
        if let Some(b) = self.known.bits.get(car) {
            return Ok(b.clone());
        }
        let pics = self.car_pictures()?;
        let geo = Geometry::read(&stage::read(&assets::car_file(&self.data, car)?)?)?;
        let mut skins = pics.skins(car);
        if skins.is_empty() {
            skins.push(1);
        }
        let own = pics.port_skins(car);
        skins.extend(&own);
        let port = hp2::extra::of(&self.data);
        let editions = own.iter().copied().filter(|k| port.colour(car, *k).is_some_and(|c| c.edition)).collect();
        let b = Arc::new(Bits { geo: Arc::new(geo), pics, ctype: assets::car_type_of(&self.data, car)?, skins, port: own.len(), editions });
        self.known.bits.insert(car.into(), b.clone());
        Ok(b)
    }
    /// The skin a car is shown with.
    pub fn skin(&self, car: &str, b: &Bits) -> i32 {
        let start = b.ctype.as_ref().map(|c| c.default_skin()).filter(|s| b.skins.contains(s)).unwrap_or(b.skins[0]);
        self.skin_of.get(car).copied().filter(|s| b.skins.contains(s)).unwrap_or(start)
    }
    /// The game's own light for the views (Settings > Graphics > Advanced).
    pub fn look(&mut self) -> Arc<Look> {
        let (on, data) = (self.advanced() && self.ready, &self.data);
        if !on {
            return Arc::default();
        }
        self.known.look.get_or_insert_with(|| Arc::new(Look::read(data))).clone()
    }
    /// What was done to the game on the disk: the changed files, the mods.
    pub fn history(&mut self) -> Arc<History> {
        let data = &self.data;
        self.known.history.get_or_insert_with(|| History::of(data)).clone()
    }
    pub fn go(&mut self, to: Go) {
        self.goes.push(to);
    }
    /// The side menu is narrow: the player made it so, or never said and the window has no room for it.
    pub fn folded(&self) -> bool {
        match self.settings.text("side") {
            "" => self.ctx.content_rect().width() < 1000.0,
            side => side == "folded",
        }
    }
    pub fn fold(&mut self) {
        let side = if self.folded() { "open" } else { "folded" };
        self.settings.set("side", side);
    }
}
struct Owner(isize);
impl raw_window_handle::HasWindowHandle for Owner {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let h = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        let h = raw_window_handle::Win32WindowHandle::new(h);
        // SAFETY: the main window lives as long as the program
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(h.into()) })
    }
}
impl raw_window_handle::HasDisplayHandle for Owner {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}

pub struct App {
    pub core: Core,
    pub cars: cars::CarsPage,
    pub donor: donor::DonorPage,
    pub tracks: tracks::TracksPage,
    pub pictures: pictures::PicturesPage,
    pub texts: texts::TextsPage,
    pub screens: screens::ScreensPage,
    pub things: things::ThingsPage,
    pub music: music::MusicPage,
    pub sounds: sounds::SoundsPage,
    pub movies: movies::MoviesPage,
    pub changes: changes::ChangesPage,
    pub mods: mods::ModsPage,
    pub disc: disc::DiscPage,
    pub files: files::FilesPage,
    pub prefs: prefs::Prefs,
    pub search: crate::search::Search,
    pub help: crate::help::Help,
    pub limits: crate::rooms::Limits,
    #[cfg(feature = "check")]
    pub script: crate::script::Script,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, game: Option<PathBuf>) -> App {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let hwnd = match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        };
        let settings = Settings::load();
        crate::lang::set(settings.text("lang"));
        cc.egui_ctx.set_fonts(theme::fonts());
        cc.egui_ctx.options_mut(|o| {
            o.zoom_with_keyboard = false;
            o.quit_shortcuts.clear();
            // a field gives its text at the press, before what is pressed does its work
            o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses;
        });
        let (tx, rx) = channel();
        let tell = Teller { tx, ctx: cc.egui_ctx.clone() };
        let stage = Arc::new(Stage::default());
        stage::use_stage(Some(stage.clone()));
        let t = tell.clone();
        stage.listen(move |_, _| t.send(Msg::Edited));
        // the folder last open; one that is gone gives way to the installed game
        let is_game = |p: &str| !p.is_empty() && assets::data_dir(Path::new(p)).is_ok();
        let saved = settings.text("game").to_string();
        let missing = if saved.is_empty() || is_game(&saved) { String::new() } else { saved.clone() };
        let game = game.unwrap_or_else(|| if missing.is_empty() && !saved.is_empty() { saved } else { win::installed_game() }.into());
        let core = Core {
            ctx: cc.egui_ctx.clone(), settings, stage, gpu: Gpu::default(), tell, rx, game, data: PathBuf::new(), ready: false,
            missing, turn: 0, known: Known::default(), page: Page::Home, filters: FxHashMap::default(), car: String::new(),
            skin_of: FxHashMap::default(), job: None, log: Vec::new(), status: String::new(), light: Light::Ok, asks: VecDeque::new(),
            goes: Vec::new(), hwnd, sounds: Default::default(), outside: Default::default(), answers: VecDeque::new(), dialog: false, save_soon: 0, refused: false,
            system_seen: Instant::now(), close: false,
        };
        let mut app = App {
            core, cars: Default::default(), donor: Default::default(), tracks: Default::default(), pictures: Default::default(), texts: Default::default(), screens: Default::default(), things: Default::default(),
            music: Default::default(), sounds: Default::default(), movies: Default::default(), changes: Default::default(), mods: Default::default(), disc: Default::default(), files: Default::default(),
            prefs: Default::default(), search: Default::default(), help: Default::default(), limits: Default::default(),
            #[cfg(feature = "check")]
            script: Default::default(),
        };
        app.core.ctx.set_zoom_factor(app.core.scale());
        app.core.paint();
        app.load_game();
        app
    }

    /// The game read again from the disk, with the edits over it; without a game, the first page.
    pub fn load_game(&mut self) {
        self.limits.forget();
        let core = &mut self.core;
        core.renew();
        match assets::data_dir(&core.game) {
            Ok(d) if !core.game.as_os_str().is_empty() => {
                core.data = d;
                (core.ready, core.missing) = (true, String::new());
                core.settings.set("game", core.game.to_string_lossy());
                let n = core.cars().len();
                if core.car_info(&core.car.clone()).is_none() {
                    core.car.clear();
                }
                core.say(line!("game: %s (%d cars)", core.data.display().to_string(), n));
            }
            _ => {
                if core.missing.is_empty() {
                    core.missing = core.game.to_string_lossy().into();
                }
                core.ready = false;
                core.stage.forget();
                core.car.clear();
                core.page = Page::Home;
            }
        }
    }
    /// Another game folder; the edits of the one open are saved or given up first.
    pub fn open_game(&mut self, folder: PathBuf) {
        if let Err(e) = assets::data_dir(&folder) {
            return self.core.fail(Some(&line!("open the game in %s", folder.display().to_string())), &e);
        }
        if self.core.ready && hp2::history::norm(&folder) == hp2::history::norm(&self.core.game) {
            return self.load_game();
        }
        self.core.let_go("Save the changes to the game open now, before the other one is opened?", move |app| {
            app.core.stage.forget();
            app.core.outside.forget();      // pictures open in an editor were the other game's
            app.core.game = folder;
            app.load_game();
        });
    }

    /// A page is shown.
    fn go(&mut self, to: Go) {
        let page = match &to {
            Go::To(p) => *p,
            Go::Section(s) => {
                let s = SECTIONS.iter().find(|x| x.name == *s).unwrap();
                let last = self.core.settings.of("tabs", s.name);
                s.pages.iter().find(|p| p.0.name() == last).unwrap_or(&s.pages[0]).0
            }
            Go::Car(..) => Page::Cars,
            Go::Track(..) => Page::Tracks,
            Go::Pictures(..) => Page::Pictures,
            Go::Text(_) => Page::Texts,
            Go::Screen(..) => Page::Screens,
            Go::Things(_) => Page::Models,
            Go::Donor(_) => Page::Donor,
            Go::Sound(_) => Page::Sounds,
            Go::Movie(_) => Page::Movies,
        };
        if !self.core.ready && page != Page::Home {
            self.core.page = Page::Home;
            return self.core.say("choose the game's folder first");
        }
        self.core.page = page;
        if let Some(s) = page.section() {
            self.core.settings.set_of("tabs", s.name, page.name());
        }
        match to {
            Go::Car(car, tab) => self.cars.go(&mut self.core, car, tab),
            Go::Track(t, tab) => self.tracks.go(t, tab),
            Go::Pictures(rel, name) => self.pictures.go(&mut self.core, rel, name),
            Go::Text(id) => self.texts.go(&mut self.core, id),
            Go::Things(rel) => self.things.go(&self.core, &rel),
            Go::Donor(car) => self.donor.choose(&car),
            Go::Sound(s) => self.sounds.go(s),
            Go::Movie(rel) => self.movies.go(&mut self.core, &rel),
            Go::Screen(rel, screen, object) => self.screens.go(&self.core, &rel, screen, object),
            _ => {}
        }
    }

    fn messages(&mut self) {
        while let Ok(m) = self.core.rx.try_recv() {
            match m {
                Msg::Say(l) => self.core.say(l),
                Msg::Progress(done) => {
                    if let Some(j) = &mut self.core.job {
                        j.done = Some(done);
                    }
                }
                Msg::Call(f) => f(self),
                Msg::Edited => self.core.renew(),
            }
        }
    }
    /// A question or a form is over the window: the keys and the drops are not the page's.
    fn covered(&self) -> bool {
        !self.core.asks.is_empty() || self.prefs.open || self.help.open || self.search.open || self.texts.busy() || self.music.busy() || self.movies.busy()
    }
    fn keys(&mut self, ctx: &Context) {
        if ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))) {
            self.core.refused = false;
        }
        if self.covered() {
            return;
        }
        let ctrl = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if ctrl(Key::S) {
            // the field in use gives its text first
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            self.core.save_soon = 2;
            ctx.request_repaint();
        } else if self.core.save_soon > 0 {
            self.core.save_soon -= 1;
            if self.core.save_soon == 0 {
                self.core.save_game(None);
            } else {
                ctx.request_repaint();
            }
        }
        let typing = ctx.egui_wants_keyboard_input();
        if !typing && !self.core.busy() {
            if ctrl(Key::Z) {
                self.core.stage.undo();
            }
            if ctrl(Key::Y) {
                self.core.stage.redo();
            }
        }
        if ctrl(Key::B) {
            self.core.fold();
        }
        if ctrl(Key::K) {
            crate::search::open(self);
        }
        if ctrl(Key::F) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("filter")));
        }
        for (k, d) in [(Key::PageDown, 1), (Key::PageUp, -1)] {
            if ctrl(k) {
                let all: Vec<Page> = SECTIONS.iter().flat_map(|s| s.pages.iter().map(|p| p.0)).collect();
                let at = all.iter().position(|p| *p == self.core.page).unwrap_or(0) as i32;
                self.core.go(Go::To(all[(at + d).rem_euclid(all.len() as i32) as usize]));
            }
        }
    }
    /// Files dropped on the window go to what is in view.
    fn dropped(&mut self, ctx: &Context) {
        let files: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if files.is_empty() {
            return;
        }
        if self.covered() {
            return win::beep();
        }
        let ends = |p: &Path, e: &[&str]| p.extension().is_some_and(|x| e.contains(&&x.to_string_lossy().to_lowercase()[..]));
        if ends(&files[0], &["iso"]) {
            return disc::open(&mut self.core, files[0].clone());
        }
        if files[0].is_dir() && assets::data_dir(&files[0]).is_ok() {
            return self.open_game(files[0].clone());
        }
        if !self.core.ready {
            return self.core.hint("choose the game's folder first");
        }
        if ends(&files[0], &[hp2::history::EXT]) {
            self.go(Go::To(Page::Mods));
            return mods::install(&mut self.core, files[0].clone());
        }
        let holds = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| ends(&e.path(), &["png"]));
        let pics: Vec<PathBuf> = files.iter().filter(|p| ends(p, &["png", "jpg", "jpeg", "bmp", "tga", "webp"]) || holds(p)).cloned().collect();
        if pics.len() == files.len() {
            match self.core.page {
                Page::Tracks => self.tracks.drop_pictures(&mut self.core, pics),
                Page::Cars => self.cars.drop_pictures(&mut self.core, pics),
                _ => {
                    self.go(Go::To(Page::Pictures));
                    self.pictures.drop_pictures(&mut self.core, pics);
                }
            }
        } else if files[0].is_dir() {
            if self.core.page == Page::Music {
                return self.music.take_folder(&mut self.core, files[0].clone());
            }
            self.go(Go::To(Page::Sounds));
            self.sounds.take_dropped(&mut self.core, files[0].clone());
        } else if files.iter().all(|p| hp2::audio::is_audio(p)) {
            match self.core.page {
                Page::Sounds if files.len() == 1 => self.sounds.take_file(&mut self.core, files[0].clone()),
                Page::Cars if files.len() == 1 && self.cars.hears() => self.cars.take_sound(&mut self.core, files[0].clone()),
                _ => {
                    self.go(Go::To(Page::Music));
                    self.music.take_files(&mut self.core, files);
                }
            }
        } else if ends(&files[0], &movies::VIDEO) {
            self.go(Go::To(Page::Movies));
            self.movies.take_file(&mut self.core, files[0].clone());
        } else if ends(&files[0], &["obj"]) {
            match self.core.page {
                Page::Tracks => self.tracks.take_model(&mut self.core, files[0].clone()),
                Page::Models => self.things.take_model(&mut self.core, files[0].clone()),
                Page::Cars => {
                    self.go(Go::Car(None, Some(cars::Tab::Model)));
                    self.cars.take_model(&mut self.core, files[0].clone());
                }
                _ => self.core.hint("Open the car, the track or the model the OBJ is for, and drop it there."),
            }
        } else if ends(&files[0], &["json"]) {
            self.go(Go::Car(None, Some(cars::Tab::Physics)));
            self.cars.take_numbers(&mut self.core, files[0].clone());
        } else if ends(&files[0], &["tsv", "txt"]) {
            self.go(Go::To(Page::Texts));
            texts::take_table(&mut self.core, files[0].clone());
        } else {
            let text = t!("%s has no place here. What can be dropped: a model (OBJ), pictures (PNG), sounds, music, a video, a car's numbers (JSON), a table of texts (TSV), a mod (.hp2mod), a disc image (.iso) or a game's folder.", hp2::history::base_name(&files[0]));
            self.core.tell_box(Mark::Info, NAME, text);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.messages();
        // a field in use gives its text before its page is left or the window closed
        let closing = ctx.input(|i| i.viewport().close_requested()) && !self.core.close;
        let typing = ctx.memory(|m| m.focused()).filter(|_| closing || !self.core.goes.is_empty());
        if let Some(id) = typing {
            ctx.memory_mut(|m| m.surrender_focus(id));
            if closing {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            return ctx.request_repaint();
        }
        for g in std::mem::take(&mut self.core.goes) {
            self.go(g);
        }
        if self.core.ready && !self.core.busy() {
            for (then, path) in self.core.outside.look() {
                then(self, path);
            }
        }
        if self.core.outside.any() {
            ctx.request_repaint_after_secs(1.0);
        }
        // as Windows has it, while the setting says so
        if self.core.settings.text("theme") != "light" && self.core.settings.text("theme") != "dark" && self.core.system_seen.elapsed().as_secs() >= 3 {
            self.core.system_seen = Instant::now();
            if theme::choose("system", self.core.settings.text("accent")) {
                self.core.paint();
            }
            ctx.request_repaint_after_secs(3.0);
        }
        if closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.core.asks.is_empty() {
                self.core.let_go("Save the changes to the game before closing?", |app| {
                    app.core.close = true;
                    app.core.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            }
        }
        crate::rooms::follow(self);
        if self.core.job.is_some() {
            ctx.request_repaint_after_secs(0.1);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.keys(&ctx);
        self.dropped(&ctx);
        #[cfg(feature = "check")]
        crate::script::step(self, &ctx);
        crate::frame::side_menu(self, ui);
        crate::frame::head(self, ui);
        crate::frame::bottom(self, ui);
        crate::ui::page(ui, |ui| {
            let core = &mut self.core;
            match core.page {
                Page::Home => home::ui(core, ui),
                Page::Cars => self.cars.ui(core, ui),
                Page::Donor => self.donor.ui(core, ui),
                Page::Tracks => self.tracks.ui(core, ui),
                Page::Pictures => self.pictures.ui(core, ui),
                Page::Texts => self.texts.ui(core, ui),
                Page::Models => self.things.ui(core, ui),
                Page::Screens => self.screens.ui(core, ui),
                Page::Music => self.music.ui(core, ui),
                Page::Sounds => self.sounds.ui(core, ui),
                Page::Movies => self.movies.ui(core, ui),
                Page::Changes => self.changes.ui(core, ui),
                Page::Mods => self.mods.ui(core, ui),
                Page::Disc => self.disc.ui(core, ui),
                Page::Files => self.files.ui(core, ui),
            }
        });
        self.pictures.windows(&mut self.core, &ctx);
        self.cars.windows(&mut self.core, &ctx);
        self.tracks.windows(&mut self.core, &ctx);
        self.texts.windows(&mut self.core, &ctx);
        self.things.windows(&mut self.core, &ctx);
        self.music.windows(&mut self.core, &ctx);
        self.movies.windows(&mut self.core, &ctx);
        self.prefs.ui(&mut self.core, &ctx);
        self.help.ui(&ctx);
        crate::search::show(self, &ctx);
        crate::frame::questions(self, &ctx);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        theme::p().bg.to_normalized_gamma_f32()
    }

    #[cfg(feature = "check")]
    fn raw_input_hook(&mut self, _: &Context, raw: &mut egui::RawInput) {
        self.script.give(raw);
    }
    #[cfg(feature = "check")]
    fn output_hook(&mut self, _: &Context, out: &mut egui::FullOutput) {
        self.script.take(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_window_fits_its_screen() {
        assert_eq!(window_sizes([2560.0, 1440.0], 1.0), [[1360.0, 860.0], [960.0, 600.0]]);
        assert_eq!(window_sizes([1366.0, 768.0], 1.0), [[1326.0, 688.0], [960.0, 600.0]]);
        assert_eq!(window_sizes([1366.0, 768.0], 1.5), [[1326.0, 688.0], [1326.0, 688.0]]);
        assert_eq!(window_sizes([2560.0, 1440.0], 1.75), [[2380.0, 1360.0], [1680.0, 1050.0]]);
    }
}
