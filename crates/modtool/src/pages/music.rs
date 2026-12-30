//! The jukebox: its tracks, their names and where they play.

use super::sounds::{Panel, audio_filter};
use crate::app::{Core, Mark, Page, Pick, Teller};
use crate::lang::{say, tr};
use crate::t;
use crate::theme::p;
use crate::ui::{self, Button};
use eframe::egui::{Align, Context, Grid, Id, Key as Press, Label, Layout, Modifiers, Popup, RichText, TextEdit, Ui, vec2};
use hp2::audio;
use hp2::history::base_name;
use hp2::sound::{self, Info, Jukebox, Key, MAX_TUNES, MODE_NOTES, MODES, NAME_ROOM, Sounds, Source};
use hp2::{Line, Res, bail, line};
use rayon::prelude::*;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Where a new track plays: the menus and the races without cops.
const MODE: usize = 4;

enum To {
    Name(usize),
    New(PathBuf),
}
struct Form {
    title: String,
    to: To,
    info: Info,
    fresh: bool,
    trouble: String,
    /// The field Enter was pressed in: used again when the fields are refused.
    field: Option<Id>,
}
/// New tracks on their way: those that are ready, and those whose names are asked one after another.
#[derive(Default)]
struct Adding {
    ready: Vec<(PathBuf, Info)>,
    ask: VecDeque<(PathBuf, Info)>,
    of: usize,
}
pub struct MusicPage {
    panel: Panel,
    form: Option<Form>,
    adding: Option<Adding>,
}
impl Default for MusicPage {
    fn default() -> MusicPage {
        MusicPage { panel: Panel::new("music", Page::Music), form: None, adding: None }
    }
}
impl MusicPage {
    fn follow(&mut self, core: &mut Core) {
        let there = core.path(sound::MUSIC).is_file();
        let words = core.filters.get(&Page::Music).cloned().unwrap_or_default();
        self.panel.follow(core, there.then(Source::music).as_ref(), &words);
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.follow(core);
        (String::new(), self.panel.changed(core))
    }
    /// The jukebox, when it can be changed; said when it cannot.
    fn ready(&self, core: &mut Core) -> Option<&Jukebox> {
        if self.panel.source.is_none() {
            core.hint("This game has no JUKEBOXM.JBC.");
            return None;
        }
        let j = self.panel.tunes()?;
        if !j.single {
            core.hint("This game's jukebox is of another form: its tracks can be heard and saved, not changed.");
            return None;
        }
        Some(j)
    }
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.follow(core);
        let mut back = false;
        ui::side(ui, "music side", |ui| back = ui::danger(ui, "Restore original"), |ui| {
            ui::head(ui, "TRACKS");
            if ui::accent(ui, "Add music…") && self.ready(core).is_some() {
                let what = Pick { title: tr("Music files for new tracks").into(), filters: audio_filter(), many: true, ..Pick::default() };
                core.pick(what, |app, files| app.music.take_files(&mut app.core, files));
            }
            if ui::button(ui, "Name and where it plays…") {
                self.name(core);
            }
            if ui::button(ui, "Remove from the jukebox") {
                self.remove(core);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let each = vec2((ui.available_width() - 4.0) / 2.0, 26.0);
                for (text, down) in [("Move up", false), ("Move down", true)] {
                    ui.allocate_ui(each, |ui| if ui::button(ui, text) {
                        self.shift(core, down);
                    });
                }
            });
            ui::head(ui, "LISTEN");
            self.panel.listen(core, ui);
            ui::head(ui, "SOUND OF A TRACK");
            if ui::button(ui, "Replace with a file…") {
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
        });
        if back {
            self.panel.restore(core, "Restore original", Some("Put the original music back? Your tracks leave the jukebox."));
        }
        ui::rest(ui, |ui| {
            if self.panel.source.is_none() {
                ui::muted(ui, tr("This game has no JUKEBOXM.JBC."));
            } else if self.panel.ui(core, ui) {
                self.name(core);
            }
        });
    }
    fn tell(core: &mut Core, r: Res<()>) {
        if let Err(e) = r {
            core.fail(None, &e);
        }
    }
    fn name(&mut self, core: &mut Core) {
        if self.ready(core).is_none() {
            return;
        }
        let (Some(Key::Tune(i)), Some(j)) = (self.panel.one(core), self.panel.tunes()) else { return };
        self.form = Some(Form { title: t!("Track %d", i + 1), to: To::Name(i), info: j.tunes[i].info(), fresh: true, trouble: String::new(), field: None });
    }
    /// The numbers of the chosen tracks.
    fn chosen(&self) -> Vec<usize> {
        let mut all: Vec<usize> = self.panel.keys().iter().filter_map(|k| match k { Key::Tune(i) => Some(*i), _ => None }).collect();
        all.sort();
        all
    }
    fn remove(&mut self, core: &mut Core) {
        let Some(n) = self.ready(core).map(|j| j.tunes.len()) else { return };
        let all = self.chosen();
        if all.is_empty() {
            return core.hint("Select tracks first.");
        }
        if all.len() >= n {
            return core.hint("The jukebox needs at least one track.");
        }
        let r = self.panel.change_tunes(core, |j| {
            all.iter().rev().try_for_each(|i| j.remove(*i))?;
            Ok(Some(all[0].min(j.tunes.len() - 1)))
        });
        Self::tell(core, r);
    }
    fn shift(&mut self, core: &mut Core, down: bool) {
        if self.ready(core).is_none() {
            return;
        }
        if let Some(Key::Tune(i)) = self.panel.one(core) {
            let r = self.panel.change_tunes(core, |j| Ok(Some(j.shift(i, down)?).filter(|to| *to != i)));
            Self::tell(core, r);
        }
    }

    /// WAVs by the names saving them gives.
    pub fn take_folder(&mut self, core: &mut Core, folder: PathBuf) {
        self.follow(core);
        self.panel.handle().folder(core, folder);
    }

    // ---- new tracks

    /// Music files as new tracks at the end. One whose tags give a title and a genre goes in as they say; for the others the
    /// fields are asked.
    pub fn take_files(&mut self, core: &mut Core, files: Vec<PathBuf>) {
        self.follow(core);
        let Some(j) = self.ready(core) else { return };
        let room = MAX_TUNES.saturating_sub(j.tunes.len());
        let genre = self.chosen().first().map(|i| j.tunes[*i].info().genre).or_else(|| j.genres().first().cloned()).unwrap_or_default();
        let mut files: Vec<PathBuf> = files.into_iter().filter(|p| p.is_file()).collect();
        if room == 0 {
            return core.tell_box(Mark::Info, tr("Add music"), t!("The jukebox is full: the game has room for %d tracks.", MAX_TUNES));
        }
        if files.len() > room {
            core.tell_box(Mark::Info, tr("Add music"), t!("The game has room for %d more tracks: the first %d files are taken.", room, room));
            files.truncate(room);
        }
        let mut a = Adding::default();
        for f in files {
            let t = audio::tags(&f);
            let mut x = Info { artist: t.artist, title: t.title, album: t.album, genre: t.genre, mode: MODE };
            if !audio::game_text(&x.title).is_empty() && !audio::game_text(&x.genre).is_empty() {
                a.ready.push((f, x));
                continue;
            }
            if audio::game_text(&x.title).is_empty() {
                let (artist, title) = audio::of_file_name(&f);
                x.title = title;
                if x.artist.is_empty() {
                    x.artist = artist;
                }
            }
            if x.genre.is_empty() {
                x.genre = genre.clone();
            }
            [&mut x.artist, &mut x.title, &mut x.album, &mut x.genre].into_iter().for_each(|v| *v = audio::game_text(v));
            a.ask.push_back((f, x));
        }
        a.of = a.ask.len();
        self.adding = Some(a);
        self.next(core);
    }
    /// The next file whose name is asked; after the last one all of them go in.
    fn next(&mut self, core: &mut Core) {
        let Some(a) = &mut self.adding else { return };
        if let Some((file, info)) = a.ask.pop_front() {
            let mut title = t!("New track: %s", base_name(&file));
            if a.of > 1 {
                title += &t!(" (%d of %d)", a.of - a.ask.len(), a.of);
            }
            self.form = Some(Form { title, to: To::New(file), info, fresh: true, trouble: String::new(), field: None });
            return;
        }
        let ready = self.adding.take().unwrap().ready;
        if ready.is_empty() {
            return;
        }
        let what = if ready.len() == 1 { line!("add %s", base_name(&ready[0].0)) } else { line!("add %d tracks", ready.len()) };
        self.panel.handle().change(core, what, move |tell, s| add(tell, s, &ready), |app, (last, bad)| {
            app.music.panel.want = last.map(Key::Tune);
            if !bad.is_empty() {
                let list = bad.iter().take(10).map(say).collect::<Vec<_>>().join("\n");
                app.core.tell_box(Mark::Warn, tr("Add music"), t!("Not added:\n\n%s", list));
            }
        });
    }

    // ---- the fields of a track

    /// A form is open: the window's keys are its own.
    pub fn busy(&self) -> bool {
        self.form.is_some()
    }
    pub fn windows(&mut self, core: &mut Core, ctx: &Context) {
        // (a question over it is answered first)
        if !core.asks.is_empty() {
            return;
        }
        let Some(mut form) = self.form.take() else { return };
        let genres = self.panel.tunes().map(Jukebox::genres).unwrap_or_default();
        let mut done = None;
        let stays = ui::form(ctx, "track form", 520.0, &form.title, |ui| {
            let wide = ui.available_width() - 90.0;
            let x = &mut form.info;
            Grid::new("track").spacing([10.0, 6.0]).show(ui, |ui| {
                for (name, text) in [("Artist", &mut x.artist), ("Title", &mut x.title), ("Album", &mut x.album), ("Genre", &mut x.genre)] {
                    ui.label(RichText::new(tr(name)).color(p().muted));
                    let list = name == "Genre" && !genres.is_empty();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let r = ui.add_sized([wide - if list { 34.0 } else { 0.0 }, 26.0], TextEdit::singleline(text).margin([6, 4]));
                        if name == "Artist" && std::mem::take(&mut form.fresh) {
                            r.request_focus();
                        }
                        if r.lost_focus() {
                            form.field = Some(r.id);
                        }
                        if list {
                            let b = Button::new("▾").show(ui);
                            Popup::menu(&b).show(|ui| for g in &genres {
                                if ui.selectable_label(g == text, g).clicked() {
                                    *text = g.clone();
                                }
                            });
                        }
                    });
                    ui.end_row();
                }
                ui.label(RichText::new(tr("Plays")).color(p().muted));
                let modes: Vec<String> = MODES.iter().map(|m| tr(m).into()).collect();
                ui.allocate_ui(vec2(220.0, 26.0), |ui| ui::combo(ui, "track mode", &mut x.mode, &modes));
                ui.end_row();
            });
            ui.add_space(8.0);
            ui::muted(ui, t!("Plays: %s (each player can change it on the Jukebox screen).\nThe game has room for %d letters of all the fields together, these take %d.",
                             line!(MODE_NOTES[x.mode]), NAME_ROOM, x.name().chars().count()));
            if !form.trouble.is_empty() {
                ui.add_space(4.0);
                ui.add(Label::new(RichText::new(&form.trouble).color(p().err)).wrap());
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
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Press::Enter)) {
            done = Some(true);
        }
        match done {
            Some(true) => {
                [&mut form.info.artist, &mut form.info.title, &mut form.info.album, &mut form.info.genre].into_iter().for_each(|v| *v = v.trim().into());
                match self.taken(core, &form) {
                    Ok(()) => self.next(core),
                    Err(e) => {
                        if let Some(id) = form.field {
                            ctx.memory_mut(|m| m.request_focus(id));
                        }
                        self.form = Some(Form { trouble: say(&e.line), ..form });
                    }
                }
            }
            None if stays => self.form = Some(form),
            // this one is left out, the others go on
            _ => self.next(core),
        }
    }
    fn taken(&mut self, core: &Core, form: &Form) -> Res<()> {
        match &form.to {
            To::Name(i) => self.panel.change_tunes(core, |j| Ok(j.set_info(*i, &form.info)?.then_some(*i))),
            To::New(file) => {
                let Some(j) = self.panel.tunes() else { return Ok(()) };
                j.check(&form.info, None)?;
                if let Some(a) = &mut self.adding {
                    a.ready.push((file.clone(), form.info.clone()));
                }
                Ok(())
            }
        }
    }
}
type Added = (Option<usize>, Vec<Line>);
/// The files made tracks, all at once, and put in one after another; one that will not read is said, the others go in.
fn add(tell: &Teller, s: &mut Sounds, ready: &[(PathBuf, Info)]) -> Res<(bool, Added)> {
    let Sounds::Music(j) = s else { bail!("it is not the jukebox's file") };
    let done = AtomicUsize::new(0);
    let made: Vec<Res<Vec<u8>>> = ready.par_iter().map(|(file, _)| {
        let r = hp2::line::guarded(|| Ok(j.made(audio::read(file)?)));
        tell.progress(done.fetch_add(1, Relaxed) + 1, ready.len());
        r
    }).collect();
    let (mut last, mut bad) = (None, Vec::new());
    for ((file, x), data) in ready.iter().zip(made) {
        let name = base_name(file);
        match data.and_then(|d| { let x = j.fit(x)?; j.insert(d, &x, None) }) {
            Ok(i) => {
                tell.say(line!("track %d: %s (%s)", i + 1, &j.tunes[i].name, name));
                last = Some(i);
            }
            Err(e) => bad.push(line!("%s: %s", name, e.line)),
        }
    }
    Ok((last.is_some(), (last, bad)))
}
