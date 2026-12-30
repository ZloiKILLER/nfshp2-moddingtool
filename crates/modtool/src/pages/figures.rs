//! The tabs of a car's numbers: how it drives, and what the menus say of it.

use super::pictures::number;
use crate::app::{Core, Page, Pick};
use crate::lang::{say, tr};
use crate::theme::{font, p};
use crate::ui::{self, Field};
use crate::t;
use eframe::egui::{Align, Align2, Grid, Layout, Rect, RichText, ScrollArea, Sense, Ui, pos2, vec2};
use hp2::edits::{self, Of};
use hp2::line::general;
use hp2::names::Car;
use hp2::numbers::{self, MAIN, Shown};
use hp2::stats::Spec;
use hp2::{Res, assets, line, physics, stage};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// What the page shows of a car type, read again when the game or the choice is another.
struct Seen {
    key: u64,
    now: Shown,
    /// The original's, or the compared car's.
    beside: Shown,
    head: String,
    changed: BTreeSet<String>,
}
#[derive(Default)]
pub struct Physics {
    /// Which of the car's types is shown: its own, or its HP version's.
    version: usize,
    /// The car compared with; none: the original.
    against: Option<String>,
    every: bool,
    /// Why the last number was not taken.
    note: String,
    seen: Option<Seen>,
}
const NAMES: f32 = 194.0;

fn g(v: f64) -> String {
    general(v, 6)
}
fn say_muted(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).color(p().muted));
}

impl Physics {
    /// Another car is in view.
    pub fn renew(&mut self) {
        (self.version, self.note) = (0, String::new());
    }
    fn ctype<'a>(&self, info: &'a Car) -> Option<&'a String> {
        info.types.get(self.version.min(info.types.len().saturating_sub(1)))
    }
    fn see(&mut self, core: &mut Core, t: &str) -> Res<()> {
        let key = number((core.turn, t, &self.against));
        if self.seen.as_ref().is_some_and(|s| s.key == key) {
            return Ok(());
        }
        let other = self.against.as_ref().and_then(|a| core.car_info(a)).filter(|c| !c.types.is_empty());
        let (beside, head) = match other {
            Some(c) => (numbers::shown(&core.data, &c.types[0], false)?, say(&c.short).to_uppercase()),
            None => (numbers::shown(&core.data, t, true)?, tr("ORIGINAL").into()),
        };
        self.seen = Some(Seen { key, now: numbers::shown(&core.data, t, false)?, beside, head, changed: numbers::changed(t) });
        Ok(())
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui, info: &Car) {
        let Some(t) = self.ctype(info).cloned() else {
            ui::muted(ui, tr("The game has no physics of this car."));
            return;
        };
        if let Err(e) = self.see(core, &t) {
            ui::muted(ui, core.reason(&e));
            return;
        }
        ScrollArea::both().id_salt("physics").auto_shrink([false, false]).show(ui, |ui| {
            if !self.note.is_empty() {
                ui.add(eframe::egui::Label::new(RichText::new(&self.note).color(p().err)).wrap());
                ui.add_space(4.0);
            }
            let mut typed = None;
            let seen = self.seen.as_ref().unwrap();
            Grid::new("main numbers").spacing(vec2(8.0, 6.0)).min_col_width(10.0).show(ui, |ui| {
                ui.allocate_exact_size(vec2(NAMES - 16.0, 14.0), Sense::hover());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui::head_line(ui, tr("NOW")));
                ui.label("");
                ui::head_line(ui, &seen.head);
                ui.end_row();
                for (i, m) in MAIN.iter().enumerate() {
                    ui.label(tr(m.title));
                    let field = Field {
                        id: m.key, who: &t, now: &g(seen.now.main[i]), width: 88.0, right: true, enabled: true,
                        changed: m.fields().iter().any(|k| seen.changed.contains(k)),
                    };
                    if let Some(text) = field.show(ui) {
                        typed = Some((Ok(i), text));
                    }
                    ui.allocate_ui_with_layout(vec2(104.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(104.0);
                        say_muted(ui, tr(m.unit));
                    });
                    say_muted(ui, g(seen.beside.main[i]));
                    ui.end_row();
                }
            });
            ui::head(ui, "ENGINE TORQUE");
            torque(ui, &seen.now.every);
            if self.every {
                for group in physics::groups() {
                    ui.add_space(12.0);
                    ui::head_line(ui, &tr(group).to_uppercase());
                    Grid::new(group).spacing(vec2(8.0, 4.0)).min_col_width(10.0).show(ui, |ui| {
                        for (k, f) in physics::FIELDS.iter().enumerate().filter(|(_, f)| f.group == group) {
                            ui.allocate_ui_with_layout(vec2(NAMES - 16.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                                ui.set_min_width(NAMES - 16.0);
                                ui.label(&f.name);
                            });
                            let field = Field {
                                id: &f.name, who: &t, now: &g(seen.now.every.0[k]), width: 88.0, right: true, enabled: true,
                                changed: seen.changed.contains(&f.name),
                            };
                            if let Some(text) = field.show(ui) {
                                typed = Some((Err(&f.name[..]), text));
                            }
                            ui.allocate_ui_with_layout(vec2(76.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                                ui.set_min_width(76.0);
                                say_muted(ui, g(seen.beside.every.0[k]));
                            });
                            say_muted(ui, tr(f.note));
                            ui.end_row();
                        }
                    });
                }
            }
            if let Some((which, text)) = typed {
                let of = Of::named(numbers::type_name(info, &t), Page::Cars.name());
                let r = match which {
                    Ok(i) => numbers::set_main(&core.data, &t, i, &text, &of),
                    Err(name) => numbers::set_field(&core.data, &t, name, &text, &of),
                };
                self.note.clear();
                if let Err(e) = r {
                    self.note = core.reason(&e);
                    core.refuse();
                }
            }
        });
    }

    pub fn side(&mut self, core: &mut Core, ui: &mut Ui, info: &Car) {
        if info.types.len() > 1 {
            let w = (ui.available_width() - 2.0) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (k, name) in ["Normal", "HP version"].into_iter().enumerate() {
                    if ui::part(ui, tr(name), k == self.version, true, Some(w)).clicked() {
                        (self.version, self.note) = (k, String::new());
                    }
                }
            });
        }
        if hp2::extra::of(&core.data).of_model(&info.folder).any(|c| c.edition) {
            ui::note(ui, "The NFS Edition that the PC port adds drives by these numbers too, with a little more power at high revs.");
        }
        ui::head(ui, "COMPARE WITH");
        let cars: Vec<Car> = core.cars().iter().filter(|c| !c.types.is_empty() && c.folder != info.folder).cloned().collect();
        let mut at = self.against.as_ref().and_then(|a| cars.iter().position(|c| c.folder == *a)).map_or(0, |i| i + 1);
        if at == 0 {
            self.against = None;
        }
        let names: Vec<String> = [tr("Its original").to_string()].into_iter().chain(cars.iter().map(|c| say(&c.name))).collect();
        if ui::combo(ui, "compare", &mut at, &names) {
            self.against = at.checked_sub(1).map(|i| cars[i].folder.clone());
        }
        ui::head(ui, "ALL NUMBERS");
        if ui::button(ui, if self.every { "Hide them" } else { "Show every number" }) {
            self.every = !self.every;
        }
        let t = self.ctype(info).cloned();
        if ui::button(ui, "Original numbers") && let Some(t) = &t {
            self.note.clear();
            match numbers::originals(&core.data, t, &Of::named(numbers::type_name(info, t), Page::Cars.name())) {
                Ok(true) => {}
                Ok(false) => core.hint("It is the original already."),
                Err(e) => core.fail(None, &e),
            }
        }
        if ui::button(ui, "Save to a file…") && let Some(t) = &t {
            save(core, t);
        }
        if ui::button(ui, "Take from a file…") && let Some(t) = t {
            core.pick_file(tr("A file of car numbers").into(), vec![("JSON".into(), vec!["json"])], move |app, p| take(&mut app.core, t, p));
        }
        ui::note(ui, "Enter, or leaving the field, takes the number.");
    }
    /// A file of numbers dropped on the window.
    pub fn drop_file(&mut self, core: &mut Core, info: &Car, file: PathBuf) {
        match self.ctype(info) {
            Some(t) => take(core, t.clone(), file),
            None => core.hint("The game has no physics of this car."),
        }
    }
}
fn save(core: &mut Core, t: &str) {
    let what = Pick {
        title: tr("Save the numbers as").into(), filters: vec![("JSON".into(), vec!["json"])], save: Some(format!("{t}.json")), ..Pick::default()
    };
    let (glb, t) = (core.path(assets::GLOBALB), t.to_uppercase());
    core.pick(what, move |app, p| {
        let (path, said) = (p[0].clone(), line!("saved %s", p[0].display().to_string()));
        let work = move |_: &_| Ok(std::fs::write(&path, physics::export_json(&stage::read(&glb)?, Some(&[t]))?.0)?);
        app.core.run(line!("save %s", hp2::history::base_name(&p[0])), work, move |app, ()| app.core.say(said));
    });
}
fn take(core: &mut Core, t: String, file: PathBuf) {
    let (data, cars) = (core.data.clone(), core.cars());
    core.edit(line!("take %s", hp2::history::base_name(&file)), move |_| numbers::take(&data, &file, &t, &cars, Page::Cars.name()), |_| {});
}

/// The torque at nine speeds of the engine, the most of it in the accent.
fn torque(ui: &mut Ui, v: &physics::Values) {
    let p = p();
    let q: Vec<f64> = (0..9).map(|k| v.get(&format!("Torque{k}"))).collect();
    let top = q.iter().fold(1e-6, |a: f64, b| a.max(*b));
    let (r, _) = ui.allocate_exact_size(vec2((ui.available_width() - 6.0).max(200.0), 96.0), Sense::hover());
    let w = (r.width() - 6.0 * 8.0) / 9.0;
    let [idle, red, most] = ["IdleRPM", "RedLineRPM", "MaxRPM"].map(|k| v.get(k));
    for (k, q) in q.iter().enumerate() {
        let (x, h) = (r.left() + k as f32 * (w + 6.0), ((r.height() - 16.0) * (q / top) as f32).max(2.0));
        let base = r.bottom() - 14.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x, base - h), pos2(x + w, base)), 0.0, if *q == top { p.accent } else { p.border });
        ui.painter().text(pos2(x + w / 2.0, r.bottom() - 6.0), Align2::CENTER_CENTER, format!("{:.0}", idle + (most - idle) * k as f64 / 8.0), font(9.5), p.muted);
    }
    say_muted(ui, t!("idle %g · red line %g · max %g rpm", idle, red, most));
}

// ---- in the menus ---------------------------------------------------------------------------------------------------------------

const MENU: [(Spec, &str); 6] = [
    (Spec::FullName, "Name"), (Spec::ShortName, "Short name"), (Spec::Bhp, "Power (BHP)"), (Spec::TopMph, "Top speed (mph)"),
    (Spec::TopKph, "Top speed (km/h)"), (Spec::ZeroToSixty, "0-60 mph (s)"),
];
pub fn menus(core: &mut Core, ui: &mut Ui, info: &Car) {
    let t = info.types.first();
    let (said, own) = match (core.stats(), t) {
        (Some(s), Some(t)) => s.record(t).map(|r| s.said(r, "ENGLISH")).unwrap_or_default(),
        _ => Default::default(),
    };
    let mine = t.and_then(|t| core.stage.value_of::<BTreeMap<Spec, String>>(&format!("menu|{t}")));
    let mut typed = None;
    let width = (ui.available_width() - NAMES - 20.0).clamp(90.0, 288.0);
    Grid::new("menu names").spacing(vec2(8.0, 6.0)).show(ui, |ui| {
        for (k, title) in MENU {
            ui.allocate_ui_with_layout(vec2(NAMES - 16.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(NAMES - 16.0);
                ui.label(tr(title));
            });
            let field = Field {
                id: title, who: &info.folder, now: if own { &said[k as usize] } else { "" }, width, right: false,
                changed: mine.as_ref().is_some_and(|m| m.contains_key(&k)), enabled: own,
            };
            if let Some(text) = field.show(ui) {
                typed = Some((k, text));
            }
            ui.end_row();
        }
    });
    if !own {
        ui.add_space(8.0);
        ui::muted(ui, tr("The menus have no line for this car: the player never chooses it."));
    }
    if let (Some((k, text)), Some(t)) = (typed, t) {
        match edits::set_menu(&core.data, t, &[(k, text)].into(), &Of::named(info.name.clone(), Page::Cars.name())) {
            Ok(lines) => {
                if lines.iter().any(|l| l.bad) {
                    core.refuse();
                }
                core.warn(&lines);
            }
            Err(e) => core.fail(None, &e),
        }
    }
}
pub fn menus_side(ui: &mut Ui) {
    ui::muted(ui, tr("What the car select screen shows, in every language of the game. These are only words: the car itself is on the Physics tab."));
}
