//! Mods as one file: put one in, take it out again, make one of your own changes.

use super::changes::size_text;
use super::pictures::what_is;
use crate::app::{App, Core, Mark, NAME, Pick};
use crate::lang::tr;
use crate::t;
use crate::theme::p;
use crate::ui::{self, Button, Chosen, Col, Kind, col};
use eframe::egui::{Align, Id, Layout, Rect, RichText, TextEdit, Ui, UiBuilder, vec2};
use hp2::history::{self as hist, About, Installed, Manifest, State, base_name};
use hp2::{Line, Res, line};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const MODS: [Col; 4] = [col("NAME", 0.0), col("VERSION", 66.0), col("AUTHOR", 96.0), col("INSTALLED", 134.0)];
const FILES: [Col; 2] = [col("FILE", 0.0), col("WHAT IT IS", 170.0)];
const FIELDS: [(&str, &str); 3] = [("pkg_name", "Name"), ("pkg_author", "Author"), ("pkg_version", "Version")];

#[derive(Default)]
pub struct ModsPage {
    turn: u64,
    /// The chosen mod's id.
    id: String,
    chosen: Chosen,
    /// Name, author, version: from the settings the first time.
    fields: Option<[String; 3]>,
    about: String,
    /// The changed files that stay out of the mod.
    out: BTreeSet<String>,
}
fn filter() -> Vec<(String, Vec<&'static str>)> {
    vec![(tr("Modding suite package").into(), vec![hist::EXT])]
}
impl ModsPage {
    fn fresh(&mut self, core: &mut Core) {
        if self.turn != core.turn {
            self.turn = core.turn;
            self.chosen = Chosen::default();
            if let Some(k) = core.history().mods.iter().position(|m| m.id == self.id) {
                self.chosen.only(k);
            }
        }
    }
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        let (whole, gap) = (ui.available_rect_before_wrap(), 28.0);
        let half = vec2((whole.width() - gap) / 2.0, whole.height());
        let left = Rect::from_min_size(whole.min, half);
        ui.scope_builder(UiBuilder::new().max_rect(left).id_salt("installed"), |ui| self.installed(core, ui));
        ui.scope_builder(UiBuilder::new().max_rect(left.translate(vec2(half.x + gap, 0.0))).id_salt("make"), |ui| self.make(core, ui));
    }
    fn installed(&mut self, core: &mut Core, ui: &mut Ui) {
        let h = core.history();
        ui::head_line(ui, tr("INSTALLED MODS"));
        ui.add_space(2.0);
        ui::from_below(ui, |ui| {
            let mine = self.chosen.first().and_then(|k| h.mods.get(k));
            let row = vec2(ui.available_width(), 27.0);
            ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                if Button::new(tr("Install a mod…")).accent().show(ui).clicked() {
                    pick(core);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if Button::new(tr("Remove the mod…")).kind(Kind::Danger).enabled(mine.is_some()).show(ui).clicked() && let Some(m) = mine {
                        remove(core, m.clone());
                    }
                });
            });
            ui.add_space(4.0);
            ui::muted(ui, match mine {
                None => tr("A removed mod gives back what was in the game before it.").into(),
                Some(m) => {
                    let names: Vec<&str> = m.files.iter().take(12).map(|f| &f.path[..]).collect();
                    let more = if m.files.len() > 12 { t!("\n… and %d more", m.files.len() - 12) } else { String::new() };
                    names.join(", ") + &more
                }
            });
            ui.add_space(4.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let hit = ui::table(ui, "mods table", &MODS, h.mods.len(), &self.chosen, None, &mut |i| {
                    let m = &h.mods[i];
                    let name = if m.name.is_empty() { &m.id } else { &m.name };
                    vec![name.clone(), m.version.clone(), m.author.clone(), m.installed.replace('T', " ")]
                });
                if let Some(hit) = hit {
                    self.chosen.only(hit.row);
                    self.id = h.mods[hit.row].id.clone();
                }
            });
        });
    }
    fn make(&mut self, core: &mut Core, ui: &mut Ui) {
        let h = core.history();
        ui::head_line(ui, tr("MAKE A MOD OF YOUR CHANGES"));
        ui.add_space(2.0);
        let fields = self.fields.get_or_insert_with(|| FIELDS.map(|(key, _)| {
            let s = core.settings.text(key);
            if key == "pkg_version" && s.is_empty() { "1.0".into() } else { s.to_string() }
        }));
        let row = |ui: &mut Ui, name: &'static str, high: f32, edit: TextEdit| ui.horizontal(|ui| ui::named(ui, name, 78.0, high, 0.0, edit));
        for ((_, name), text) in FIELDS.iter().zip(fields.iter_mut()) {
            row(ui, name, 26.0, TextEdit::singleline(text).id(Id::unique(("mod", *name))));
        }
        row(ui, "Description", 62.0, TextEdit::multiline(&mut self.about).id(Id::unique("mod about")).desired_rows(3));
        ui.add_space(6.0);
        ui::muted(ui, tr("The files that go in: click one to leave it out or take it back."));
        ui.add_space(2.0);
        ui::from_below(ui, |ui| {
            let mut go = false;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 27.0), Layout::left_to_right(Align::Center), |ui| {
                go = Button::new(tr("Save as a mod…")).accent().show(ui).clicked();
                let (n, of) = (h.changed.iter().filter(|r| !self.out.contains(*r)).count(), h.changed.len());
                if of > 0 {
                    ui.add_space(6.0);
                    ui.label(RichText::new(t!("Files: %d of %d", n, of)).color(p().muted));
                }
            });
            ui.add_space(4.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let out = &self.out;
                let hit = ui::table(ui, "mod files", &FILES, h.changed.len(), &Chosen::default(), None, &mut |i| {
                    let rel = &h.changed[i];
                    vec![format!("{}  {rel}", if out.contains(rel) { "☐" } else { "☑" }), what_is(rel)]
                });
                if let Some(hit) = hit && ui.input(|i| i.pointer.primary_clicked()) {
                    let rel = &h.changed[hit.row];
                    if !self.out.remove(rel) {
                        self.out.insert(rel.clone());
                    }
                }
            });
            if go {
                self.save(core);
            }
        });
    }
    /// The mod as one file, of what is saved in the game.
    fn save(&mut self, core: &mut Core) {
        let [name, author, version] = self.fields.clone().unwrap_or_default().map(|s| s.trim().to_string());
        if name.is_empty() {
            return core.hint("Give the mod a name first.");
        }
        if !core.stage.is_empty() {
            return core.sure("Make a mod", tr("A mod is made of what is saved in the game. Save the changes now?"), |app| {
                app.core.save_game(Some(Box::new(|app| app.mods.save(&mut app.core))));
            });
        }
        let files: Vec<String> = core.history().changed.iter().filter(|r| !self.out.contains(*r)).cloned().collect();
        if files.is_empty() {
            return core.hint("Nothing is changed in the game, or every file is left out.");
        }
        for ((key, _), text) in FIELDS.iter().zip([&name, &author, &version]) {
            core.settings.set(key, text.clone());
        }
        let about = About {
            name: name.clone(), author, version, description: self.about.trim().into(), tool: format!("{NAME} {}", crate::VERSION), ..About::default()
        };
        // (Windows takes none of these in a name)
        let file: String = name.chars().map(|c| if c == ' ' || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
        let what = Pick { title: tr("Save the mod as").into(), filters: filter(), save: Some(format!("{file}.{}", hist::EXT)), ..Pick::default() };
        core.pick(what, move |app, mut to| {
            let (data, mut to) = (app.core.data.clone(), to.remove(0));
            if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case(hist::EXT)) {
                to = hist::with(&to, &format!(".{}", hist::EXT));
            }
            app.core.run(line!("make the mod %s", name), move |tell| {
                let man = hist::make_package(&data, &to, &files, &about, &mut |k, n| { tell.progress(k, n); true })?;
                Ok((man.files.len(), to.metadata()?.len(), to))
            }, |app, (n, size, to)| app.core.say(line!("mod saved: %s (%d files, %s)", to.display().to_string(), n, size_text(size))));
        });
    }
}

pub fn pick(core: &mut Core) {
    core.pick_file(tr("Mod to install").into(), filter(), |app, p| install(&mut app.core, p));
}
/// A mod is read, what it would do is shown, and it goes in on a yes.
pub fn install(core: &mut Core, path: PathBuf) {
    let (data, file) = (core.data.clone(), path.clone());
    core.run(line!("read %s", base_name(&path)), move |_| look(&data, &file), move |app, (man, plan)| {
        let of = |s: State| plan.iter().filter(|x| x.1 == s).count();
        let (over, other) = (of(State::OverChange), of(State::AnotherGame));
        let mut text = question(&man, &plan);
        if of(State::Beside) > 0 {
            text += &t!("\n\nChanged already, and put together with the mod: %d. What the mod changed goes in, the rest of your changes and of the other mods stays.", of(State::Beside));
        }
        if over > 0 {
            text += &t!("\n\nChanged by you or by another mod already: %d. The mod replaces them; removing it brings them back as they are now.", over);
        }
        if other > 0 {
            text += &t!("\n\nMade for another version of the game: %d. They may not work here.", other);
        }
        if !app.core.stage.is_empty() {
            text += tr("\n\nWhat is not saved stays, over the mod.");
        }
        let mark = if over + other > 0 { Mark::Warn } else { Mark::Info };
        app.core.ask(mark, tr("Install a mod"), text + tr("\n\nInstall it?"), &["Yes", "No"], move |app, k| if k == 0 {
            let data = app.core.data.clone();
            app.core.run(line!("install %s", base_name(&path)), move |tell| hist::install(&data, &path, &mut |l| tell.say(l)), |app, m| {
                app.mods.id = m.id;
                app.load_game();
            });
        });
    });
}
fn look(data: &Path, file: &Path) -> Res<(Manifest, Vec<(String, State)>)> {
    hist::look_package(data, file)
}
fn question(man: &Manifest, plan: &[(String, State)]) -> String {
    let a = &man.about;
    let by = if a.author.is_empty() { String::new() } else { format!("{}{}", tr("  by "), a.author) };
    let mut text = format!("{} {}{by}", a.name, a.version);
    if !a.description.trim().is_empty() {
        text += &format!("\n{}", a.description.trim());
    }
    text += "\n\n";
    text += &plan.iter().take(14).map(|(p, how)| format!("{p}  —  {}", tr(how.text()))).collect::<Vec<_>>().join("\n");
    if plan.len() > 14 {
        text += &t!("\n… and %d more", plan.len() - 14);
    }
    text
}
fn remove(core: &mut Core, m: Installed) {
    // (every file of it is read for this: a job)
    let (data, name) = (core.data.clone(), if m.name.is_empty() { m.id.clone() } else { m.name.clone() });
    let rec = m.clone();
    core.run(line!("read %s", &name), move |_| hist::changed_since(&data, &rec), move |app, later| {
        let mut text = t!("Remove %s? Its %d files go back to what they were before it.", &name, m.files.len());
        if !later.is_empty() {
            text += &t!("\n\nChanged after it was installed, and those changes go too: %s. They stay among the earlier versions.", later.join(", "));
        }
        app.core.ask(if later.is_empty() { Mark::Info } else { Mark::Warn }, tr("Remove a mod"), text, &["Yes", "No"], move |app, k| if k == 0 {
            let data = app.core.data.clone();
            app.core.run(line!("remove %s", name), move |tell| hist::remove(&data, &m.id, &mut |l: Line| tell.say(l)), |app: &mut App, _| app.load_game());
        });
    });
}
