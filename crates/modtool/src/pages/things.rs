//! People & things: the cars' dashboards, the menus' and the race's models, the cut-scenes' people.

use super::cars::HINT;
use super::pictures::{number, what_is};
use crate::app::{Core, Page};
use crate::lang::{say, tr};
use crate::theme::p;
use crate::ui::{self, Chosen, Col, col, number_col};
use crate::view::{Drawn, View};
use crate::t;
use eframe::egui::{Align, Context, Id, Layout, RichText, Ui, vec2};
use hp2::edits::{self, Of};
use hp2::history::base_name;
use hp2::obj::Parts;
use hp2::scene::{self, Scene};
use hp2::things::{self, Told};
use hp2::track::Track;
use hp2::{Line, line, stage};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

const COLS: [Col; 4] = [col("MODEL", 220.0), number_col("TRIANGLES", 116.0), number_col("POINTS", 90.0), col("PICTURES", 0.0)];

#[derive(Default)]
pub struct ThingsPage {
    turn: u64,
    files: Vec<(String, Line, bool)>,
    rel: String,
    all: Vec<Told>,
    /// Those under the filter, and what they were made for.
    rows: Vec<usize>,
    shown: u64,
    chosen: Chosen,
    viewer: Option<Viewer>,
}
impl ThingsPage {
    fn fresh(&mut self, core: &Core) {
        if self.turn == core.turn {
            return;
        }
        self.turn = core.turn;
        self.files = things::files(&core.data).into_iter().map(|(r, l)| {
            let changed = stage::changed(&core.path(&r));
            (r, l, changed)
        }).collect();
        if !self.files.iter().any(|f| f.0 == self.rel) {
            self.rel = self.files.first().map_or(String::new(), |f| f.0.clone());
        }
        self.open(core);
    }
    fn open(&mut self, core: &Core) {
        let read = || -> hp2::Res<Vec<Told>> {
            let (t, pics) = (things::load(&core.data, &self.rel)?, things::pictures(&core.data, &self.rel)?);
            Ok(t.solids().into_iter().map(|s| things::told(s, &pics)).collect())
        };
        let kept = self.names();
        self.all = if self.rel.is_empty() { Vec::new() } else { read().unwrap_or_default() };
        self.shown = 0;
        self.fill("", &kept);
    }
    fn names(&self) -> HashSet<String> {
        self.chosen.rows.iter().filter_map(|k| Some(self.all.get(*self.rows.get(*k)?)?.name.clone())).collect()
    }
    fn fill(&mut self, words: &str, keep: &HashSet<String>) {
        let words = words.trim().to_uppercase();
        let has = |t: &Told| t.name.to_uppercase().contains(&words) || t.pictures.to_uppercase().contains(&words);
        self.rows = (0..self.all.len()).filter(|k| has(&self.all[*k])).collect();
        self.chosen = Chosen::default();
        self.chosen.rows = (0..self.rows.len()).filter(|k| keep.contains(&self.all[self.rows[*k]].name)).collect();
    }
    pub fn go(&mut self, core: &Core, rel: &str) {
        self.fresh(core);
        if self.files.iter().any(|f| f.0 == rel) && self.rel != rel {
            self.rel = rel.into();
            self.chosen = Chosen::default();
            self.open(core);
        }
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        (base_name(self.rel.as_ref()), self.files.iter().find(|f| f.0 == self.rel).map(|f| f.2))
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        let words = core.filters.get(&Page::Models).cloned().unwrap_or_default();
        if self.shown != number((&words, 1)) {
            let kept = self.names();
            self.fill(&words, &kept);
            self.shown = number((&words, 1));
        }
        let mut back = false;
        ui::side(ui, "things", |ui| back = ui::danger(ui, "Restore original"), |ui| {
            if ui::accent(ui, "Look in 3D") {
                self.look(core);
            }
            ui::note(ui, "The chosen models, or all of them when none is chosen. A changed file shows the original beside it.");
            ui::head(ui, "MODEL");
            if ui::button(ui, "Replace from an OBJ…") && !self.rel.is_empty() {
                let rel = self.rel.clone();
                core.pick_file(t!("OBJ for %s", &rel), vec![("Wavefront OBJ".into(), vec!["obj"])], move |app, p| lay(&mut app.core, rel, p));
            }
            if ui::button(ui, "Save as OBJ…") && !self.rel.is_empty() {
                self.save(core);
            }
            ui::note(ui, "Only the models that are in the OBJ change, in any shape. Their pictures are on the Pictures page.");
        });
        if back {
            self.restore(core);
        }
        ui::rest(ui, |ui| {
            let mut k = self.files.iter().position(|f| f.0 == self.rel).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("File")).color(p().muted));
                let names: Vec<String> = self.files.iter().map(|(r, l, changed)| {
                    let what = say(l);
                    let mut c = what.chars();
                    let what: String = c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect();
                    format!("{what}  ·  {r}{}", if *changed { "  ●" } else { "" })
                }).collect();
                if ui::combo(ui, "things file", &mut k, &names) {
                    self.rel = self.files[k].0.clone();
                    self.chosen = Chosen::default();
                    self.open(core);
                }
            });
            ui.add_space(4.0);
            let (all, rows) = (&self.all, &self.rows);
            let hit = ui::table(ui, "things table", &COLS, rows.len(), &self.chosen, None, &mut |i| {
                let t = &all[rows[i]];
                vec![t.name.clone(), t.triangles.to_string(), t.points.to_string(), t.pictures.clone()]
            });
            if let Some(h) = hit {
                self.chosen.press(h);
                if h.double {
                    self.look(core);
                }
            }
        });
    }
    fn look(&mut self, core: &mut Core) {
        let (data, rel, only) = (core.data.clone(), self.rel.clone(), self.names());
        if rel.is_empty() {
            return;
        }
        let path = core.path(&rel);
        core.run(line!("build the view of %s", base_name(rel.as_ref())), move |_| {
            let pics = things::pictures(&data, &rel)?;
            let of = |t: Track| scene::of_solids(&t.solids().into_iter().filter(|s| only.is_empty() || only.contains(&s.full_name())).collect::<Vec<_>>(), &pics);
            let mut scenes = vec![("in the game", Arc::new(of(things::load(&data, &rel)?)))];
            if stage::changed(&path) {
                scenes.push(("original", Arc::new(of(Track::read(&stage::original(&path)?)?))));
            }
            Ok((base_name(rel.as_ref()), scenes))
        }, |app, (title, scenes)| {
            let mut view = View::new("things window");
            view.eye.whole(scenes.last().unwrap().1.bounds);
            app.things.viewer = Some(Viewer { title, which: scenes.len() - 1, scenes, view });
        });
    }
    fn save(&self, core: &mut Core) {
        let (rel, only) = (self.rel.clone(), self.names());
        core.pick_folder("Folder for the models", move |app, out| {
            let (data, to) = (app.core.data.clone(), out.display().to_string());
            app.core.run(line!("save the models of %s", &rel), move |tell| {
                things::export(&data, &rel, &out, (!only.is_empty()).then_some(&only), false, &mut |l| tell.say(l))
            }, move |app, _| app.core.say(line!("saved in %s", to)));
        });
    }
    pub fn take_model(&mut self, core: &mut Core, file: PathBuf) {
        self.fresh(core);
        if !self.rel.is_empty() {
            lay(core, self.rel.clone(), file);
        }
    }
    fn restore(&self, core: &mut Core) {
        let rel = self.rel.clone();
        if rel.is_empty() || !stage::changed(&core.path(&rel)) {
            return core.hint("It is the original already.");
        }
        let text = t!("Put the original %s back?\n\nIt holds: %s. Everything changed in it goes back, on other pages too.", &rel, what_is(&rel));
        core.sure("Restore original", text, move |app| app.core.file_back(vec![rel.clone()], line!("the original %s", rel), "models", Page::Models));
    }
    pub fn windows(&mut self, core: &mut Core, ctx: &Context) {
        if self.viewer.as_mut().is_some_and(|v| !v.show(core, ctx)) {
            self.viewer = None;
        }
    }
}
fn lay(core: &mut Core, rel: String, file: PathBuf) {
    let data = core.data.clone();
    core.edit(line!("read %s", base_name(&file)), move |tell| {
        let (e, r) = edits::things(&data, &rel, &file, &Of::page(Page::Models.name()))?;
        tell.say(line!("%s: %d models changed, %d -> %d bytes", rel, r.changed.len(), r.old.len(), r.new.len()));
        Ok((e, r.lines))
    }, |_| {});
}

struct Viewer {
    title: String,
    scenes: Vec<(&'static str, Arc<Scene>)>,
    which: usize,
    view: View,
}
impl Viewer {
    fn show(&mut self, core: &mut Core, ctx: &Context) -> bool {
        let title = self.title.clone();
        ui::window(ctx, Id::unique("things viewer"), &title, vec2(1000.0, 700.0), |ui| {
            ui.horizontal(|ui| {
                if self.scenes.len() > 1 {
                    for i in 0..self.scenes.len() {
                        if ui::part(ui, tr(self.scenes[i].0), i == self.which, true, None).clicked() {
                            self.which = i;
                        }
                    }
                    ui.add_space(10.0);
                }
                ui::check(ui, &mut self.view.wire, "Wireframe");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (name, s) = &self.scenes[self.which];
                    ui.label(RichText::new(t!("%s: %d triangles", line!(*name), s.triangles())).color(p().muted));
                });
            });
            ui::from_below(ui, |ui| {
                ui::cut_label(ui, tr(HINT));
                let (look, gpu) = (core.look(), core.gpu.clone());
                self.view.show(ui, &gpu, &look, !look.is_empty(), Some(Drawn::of(&self.scenes[self.which].1)));
            });
        })
    }
}
