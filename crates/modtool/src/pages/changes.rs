//! My changes: what is not saved yet, edit by edit, and every file changed in the game with its earlier versions.

use super::cars::Tab;
use super::pictures::{number, what_is};
use super::tracks;
use crate::app::{Core, Go, Page, SECTIONS};
use crate::lang::{say, tr};
use crate::t;
use crate::theme::p;
use crate::ui::{self, Button, Chosen, Col, col, number_col};
use crate::win;
use eframe::egui::{Align, Frame, Label, Layout, Margin, RichText, ScrollArea, Stroke, Ui};
use hp2::edits::{self, Place, TextId};
use hp2::history::{self as hist, Version, base_name};
use hp2::screens::{self, Val};
use hp2::stage::{self, Edit};
use hp2::{hudmap, line, mapcolour};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const COLS: [Col; 5] = [col("FILE IN THE GAME", 0.0), col("WHAT IT IS", 190.0), col("CHANGED", 122.0), number_col("SIZE", 84.0), col("MOD", 110.0)];
/// Why a version was kept.
const WHY: [(&str, &str); 4] = [("write", "before a save"), ("restore", "before a restore"), ("mod", "before a mod"), ("unmod", "before a mod was removed")];

pub fn size_text(n: u64) -> String {
    let mut v = n as f64;
    for unit in ["bytes", "KB", "MB"] {
        if v < 1024.0 {
            return if unit == "bytes" { format!("{n} {}", tr(unit)) } else { t!("%.1f %s", v, tr(unit)) };
        }
        v /= 1024.0;
    }
    t!("%.1f %s", v, tr("GB"))
}

struct File {
    rel: String,
    /// Empty: the original again, and only its earlier versions are here.
    when: String,
    size: Option<u64>,
    /// The installed mod it came with.
    of_mod: String,
    versions: Vec<(Version, u64)>,
}
#[derive(Clone, Copy)]
enum Row {
    File(usize),
    Version(usize, usize),
}
#[derive(Default)]
pub struct ChangesPage {
    turn: u64,
    files: Vec<File>,
    rows: Vec<Row>,
    shown: u64,
    /// The files whose versions are shown.
    open: BTreeSet<String>,
    chosen: Chosen,
}
impl ChangesPage {
    fn fresh(&mut self, core: &mut Core) {
        let words = core.filters.get(&Page::Changes).cloned().unwrap_or_default();
        if self.turn != core.turn {
            let h = core.history();
            let mods: BTreeMap<&str, String> = h.mods.iter().flat_map(|m| m.files.iter().map(|f| (&f.path[..], format!("{} {}", m.name, m.version)))).collect();
            self.files = h.changed.iter().map(|r| (r, true)).chain(h.back.iter().map(|r| (r, false))).map(|(rel, changed)| {
                let p = core.path(rel);
                let versions = hist::versions(&p).into_iter().map(|v| {
                    let n = v.path.metadata().map_or(0, |m| m.len());
                    (v, n)
                }).collect();
                File {
                    when: if changed { hist::written(&p).unwrap_or_default() } else { String::new() }, size: p.metadata().ok().map(|m| m.len()),
                    of_mod: mods.get(&rel[..]).cloned().unwrap_or_default(), rel: rel.clone(), versions,
                }
            }).collect();
            (self.turn, self.shown) = (core.turn, 0);
        }
        let key = number((&words, &self.open, crate::lang::now().code));
        if self.shown != key {
            let kept = self.picked().map(|(f, v)| (f.rel.clone(), v.map(|v| v.path.clone())));
            let words = words.trim().to_uppercase();
            self.rows.clear();
            for (i, f) in self.files.iter().enumerate() {
                if !f.rel.to_uppercase().contains(&words) && !what_is(&f.rel).to_uppercase().contains(&words) {
                    continue;
                }
                self.rows.push(Row::File(i));
                if self.open.contains(&f.rel) {
                    self.rows.extend((0..f.versions.len()).map(|k| Row::Version(i, k)));
                }
            }
            self.chosen = Chosen::default();
            if let Some((rel, version)) = kept && let Some(k) = self.rows.iter().position(|r| match *r {
                Row::File(i) => self.files[i].rel == rel && version.is_none(),
                Row::Version(i, k) => version.as_ref() == Some(&self.files[i].versions[k].0.path),
            }) {
                self.chosen.only(k);
            }
            self.shown = key;
        }
    }
    /// The file of the chosen row, and its version when the row is one.
    fn picked(&self) -> Option<(&File, Option<&Version>)> {
        match *self.rows.get(self.chosen.first()?)? {
            Row::File(i) => self.files.get(i).map(|f| (f, None)),
            Row::Version(i, k) => self.files.get(i).and_then(|f| Some((f, Some(&f.versions.get(k)?.0)))),
        }
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        Default::default()
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        unsaved(core, ui);
        let mut all = false;
        ui::side(ui, "changes", |ui| all = ui::danger(ui, "Restore all originals…"), |ui| self.side(core, ui));
        if all {
            put_all_back(core);
        }
        let n = core.history().changed.len();
        ui::rest(ui, |ui| {
            ui::head_line(ui, &if n > 0 { t!("CHANGED IN THE GAME: %d", n) } else { tr("NOTHING IS CHANGED IN THE GAME").into() });
            ui.add_space(2.0);
            let (files, rows, open) = (&self.files, &self.rows, &self.open);
            let hit = ui::table(ui, "changes table", &COLS, rows.len(), &self.chosen, None, &mut |i| match rows[i] {
                Row::File(i) => {
                    let f = &files[i];
                    let mark = if f.versions.is_empty() { "    " } else if open.contains(&f.rel) { "▾ " } else { "▸ " };
                    let when = if f.when.is_empty() { tr("the original").into() } else { f.when.clone() };
                    vec![format!("{mark}{}", f.rel), what_is(&f.rel), when, f.size.map(size_text).unwrap_or_default(), f.of_mod.clone()]
                }
                Row::Version(i, k) => {
                    let (v, size) = &files[i].versions[k];
                    let why = WHY.iter().find(|w| w.0 == v.why).map_or(v.why.clone(), |w| tr(w.1).into());
                    vec![format!("          {}", t!("earlier: %s", &v.when)), why, String::new(), size_text(*size), String::new()]
                }
            });
            let Some(h) = hit else { return };
            let again = self.chosen.first() == Some(h.row);
            self.chosen.only(h.row);
            if let Row::File(i) = self.rows[h.row] && ui.input(|i| i.pointer.primary_clicked()) {
                // its versions come with it, and go when it is pressed once more
                let rel = &self.files[i].rel;
                if !self.open.contains(rel) {
                    self.open.insert(rel.clone());
                } else if again {
                    self.open.remove(rel);
                }
            }
        });
    }
    fn side(&self, core: &mut Core, ui: &mut Ui) {
        let picked = self.picked();
        ui::muted(ui, match picked {
            None => tr("Choose a file, or open its row to see its earlier versions.").into(),
            Some((f, _)) => {
                let added = hist::is_added(&core.path(&f.rel));
                let more = if added { tr("The disc never had this file: it goes with the car or the mod that brought it.").into() } else { t!("Earlier versions: %d", f.versions.len()) };
                format!("{}\n{more}", f.rel)
            }
        });
        ui.add_space(2.0);
        let version = picked.and_then(|x| x.1);
        let file = picked.filter(|x| x.1.is_none()).map(|x| x.0).filter(|f| hist::orig(&core.path(&f.rel)).is_file());
        if Button::new(tr("Put this version back")).wide(ui).enabled(version.is_some()).show(ui).clicked() && let Some((f, Some(v))) = picked {
            put_version(core, &f.rel, v.clone());
        }
        if Button::new(tr("Restore original")).wide(ui).enabled(file.is_some()).show(ui).clicked() && let Some(f) = file {
            let rel = f.rel.clone();
            let text = t!("Put the original %s back?\n\nIt holds: %s. Everything changed in it goes back, on other pages too.", &rel, what_is(&rel));
            core.sure("Restore original", text, move |app| app.core.file_back(vec![rel.clone()], line!("the original %s", rel), "files", Page::Changes));
        }
        if Button::new(tr("Show in the folder")).wide(ui).enabled(picked.is_some()).show(ui).clicked() && let Some((f, v)) = picked {
            win::reveal(&v.map_or_else(|| core.path(&f.rel), |v| v.path.clone()));
        }
        ui::head(ui, "EARLIER VERSIONS");
        ui::muted(ui, t!("Every save keeps the file it replaces, the newest %d of each, and the original apart, so any save can be undone.", hist::KEEP));
        ui.add_space(2.0);
        ui::muted(ui, t!("They take %s now.", size_text(core.history().size)));
        if ui::button(ui, "Delete the earlier versions…") {
            forget_versions(core);
        }
    }
}

/// The edits not saved, the newest first: to where each was made, or away with it.
fn unsaved(core: &mut Core, ui: &mut Ui) {
    let edits = core.stage.edits();
    if edits.is_empty() {
        return;
    }
    let p = p();
    ui::head_line(ui, tr("NOT SAVED"));
    ui.add_space(2.0);
    let (mut open, mut drop) = (None, None);
    ScrollArea::vertical().id_salt("unsaved edits").max_height(124.0).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        for e in edits.iter().rev() {
            let frame = Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0, p.border)).corner_radius(4).inner_margin(Margin { left: 12, right: 6, top: 4, bottom: 4 });
            frame.show(ui, |ui| ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Button::new(tr("Discard")).enabled(!core.busy()).show(ui).clicked() {
                    drop = Some(e.clone());
                }
                if ui::small(ui, "Open") {
                    open = Some(e.clone());
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = say(&e.label);
                    let mut c = name.chars();
                    let name: String = c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect();
                    if let Some(why) = e.error() {
                        ui.label(RichText::new(name).color(p.fg));
                        ui.add(Label::new(RichText::new(say(&why.line)).color(p.err)).truncate());
                    } else {
                        ui.add(Label::new(RichText::new(name).color(p.fg)).truncate());
                    }
                });
            })));
        }
    });
    ui.add_space(12.0);
    if let Some(e) = drop {
        core.stage.drop_keys(&[&e.key]);
    }
    if let Some(e) = open && let Some(to) = place(core, &e) {
        core.go(to);
    }
}
/// Where an edit was made: its page, and what it is about on it.
pub fn place(core: &mut Core, e: &Edit) -> Option<Go> {
    let page = SECTIONS.iter().flat_map(|s| s.pages.iter()).find(|p| p.0.name() == e.page)?.0;
    let mut key = e.key.split('|');
    let (kind, of) = (key.next().unwrap_or_default(), key.next().unwrap_or_default().to_string());
    let third = key.next().unwrap_or_default().to_string();
    let rel = e.paths().first().map(|p| hist::rel_to(p, &core.data)).unwrap_or_default();
    let cars = core.cars();
    let car = |tab| cars.iter().find(|c| c.folder.eq_ignore_ascii_case(&of) || c.types.contains(&of)).map(|c| Go::Car(Some(c.folder.clone()), tab));
    let there = match (page, kind) {
        (Page::Cars, "physics") => car(Some(Tab::Physics)),
        (Page::Cars, "menu") => car(Some(Tab::Menus)),
        (Page::Cars, "model") => car(Some(Tab::Model)),
        (Page::Cars, "sound") => {
            let src = core.source_edited(&e.key);
            let engine = src.and_then(|s| cars.iter().find(|c| core.engine(&c.folder).as_ref() == Some(&s)));
            engine.map(|c| Go::Car(Some(c.folder.clone()), Some(Tab::Sound)))
        }
        // (a skin is named after its car)
        (Page::Cars, "pictures") => cars.iter().filter(|c| third.starts_with(&format!("{}_", c.folder.to_uppercase()))).max_by_key(|c| c.folder.len())
            .map(|c| Go::Car(Some(c.folder.clone()), Some(Tab::Skins))),
        (Page::Cars, _) => car(None),
        (Page::Donor, _) => Some(Go::Donor(of)),
        (Page::Tracks, "pictures") => core.tracks().keys().find(|t| hp2::track::texture_files(&core.data, t).iter().any(|f| f.eq_ignore_ascii_case(&rel)))
            .map(|t| Go::Track(t.clone(), Some(tracks::Tab::Pictures))),
        (Page::Tracks, "track") => Some(Go::Track(of, Some(tracks::Tab::Track))),
        (Page::Pictures, "pictures") => Some(Go::Pictures(rel, (!third.is_empty()).then_some(third))),
        (Page::Pictures, _) => Some(Go::Pictures(rel, None)),
        (Page::Texts, _) => core.stage.value_of::<BTreeMap<TextId, String>>(&e.key).and_then(|v| v.keys().next().map(|k| Go::Text(k.1))),
        // (the minimap: the screen it is drawn on)
        (Page::Screens, "mapcolour") => {
            let all = stage::read(&core.path(mapcolour::HUD)).and_then(|b| screens::read_screens(&b)).unwrap_or_default();
            all.iter().position(|s| hudmap::goes_low(s.hash)).map(|k| Go::Screen(mapcolour::HUD.into(), k, None))
        }
        (Page::Screens, _) => core.stage.value_of::<BTreeMap<Place, Val>>(&e.key).and_then(|v| v.keys().next().map(|k| Go::Screen(of.clone(), k.0, Some(k.1))))
            .or(Some(Go::Screen(of, 0, None))),
        (Page::Models, _) => Some(Go::Things(rel)),
        (Page::Sounds, "sound") => core.source_edited(&e.key).map(Go::Sound),
        (Page::Movies, _) => Some(Go::Movie(rel)),
        _ => None,
    };
    Some(there.unwrap_or(Go::To(page)))
}

fn put_version(core: &mut Core, rel: &str, v: Version) {
    let (path, name, key) = (core.path(rel), base_name(rel.as_ref()), format!("file|{}", rel.to_uppercase()));
    core.edit(line!("an earlier %s", &name), move |_| {
        let label = line!("%s, %s", name, line!("earlier: %s", &v.when));
        let e = edits::whole_files(vec![(path, std::fs::read(&v.path)?)], label, "files", Page::Changes.name(), Some(key))?;
        Ok((Some(e), Vec::new()))
    }, |_| {});
}
/// The whole game as the disc has it, at once: the files that were added go too, and no edit can say that.
pub fn put_all_back(core: &mut Core) {
    let n = core.history().changed.len();
    if n == 0 && core.stage.is_empty() {
        return core.hint("Nothing is changed in the game.");
    }
    let text = t!("Put the originals of all %d changed files back, and drop what is not saved?\n\nThe installed mods go too. The files as they are now stay among the earlier versions.", n);
    core.sure("Restore all originals", text, |app| {
        let data = app.core.data.clone();
        app.core.run("all the originals", move |_| hist::all_originals(&data), |app, _| {
            app.core.stage.forget();
            app.load_game();
        });
    });
}
fn forget_versions(core: &mut Core) {
    let size = core.history().size;
    if size == 0 {
        return core.hint("There are no earlier versions.");
    }
    let place = hist::base_of(&core.data).join("history").display().to_string();
    let text = t!("Delete %s of earlier versions in %s?\n\nThis cannot be undone. The originals stay.", size_text(size), place);
    core.sure("Delete the earlier versions", text, |app| {
        hist::clear_history(&app.core.data);
        app.core.renew();
    });
}

/// What was done to the game on the disk.
pub struct History {
    pub changed: Vec<String>,
    /// The original again, with earlier versions kept.
    pub back: Vec<String>,
    pub mods: Vec<hist::Installed>,
    /// Of the earlier versions, in bytes.
    pub size: u64,
}
impl History {
    pub fn of(data: &std::path::Path) -> Arc<History> {
        Arc::new(History {
            changed: hist::changed_files(data), back: hist::original_with_versions(data), mods: hist::installed(data), size: hist::history_size(data),
        })
    }
}
