//! One page for a car: found by its name, its skins, model, physics, sound and menu names on tabs beside the 3D view.

use super::figures::{self, Physics};
use super::pictures::{Panel, Row, number};
use super::sounds::Engine;
use crate::app::{Bits, Core, Go, Mark, Page, Pick, pictures_filter};
use crate::lang::{say, tr};
use crate::theme::{SMALL, bold, font, p};
use crate::thumbs::{self, Thumbs, WHOLE};
use crate::ui::{self, Button, Chosen, col, number_col};
use crate::view::{Drawn, View};
use crate::{carview, outside, t};
use eframe::egui::{Align, Align2, Color32, Context, CursorIcon, Frame, Id, Layout, Margin, Modal, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
                   WidgetInfo, Role, vec2};
use hp2::assets::{self, CarExport, Skins};
use hp2::edits::{self, Of};
use hp2::geometry::Geometry;
use hp2::names::{self, Group};
use hp2::pic::Pic;
use hp2::scene;
use hp2::stats::Spec;
use hp2::{Line, Res, car, line, stage, tex};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Skins,
    Model,
    Physics,
    Sound,
    Menus,
}
const TABS: [(Tab, &str); 5] = [(Tab::Skins, "Skins"), (Tab::Model, "Model"), (Tab::Physics, "Physics"), (Tab::Sound, "Sound"), (Tab::Menus, "In menus")];
const GROUPS: [(Group, &str); 3] = [(Group::Race, "Racing"), (Group::Police, "Police"), (Group::Traffic, "Traffic")];
pub const HINT: &str = "Left drag: rotate   Right drag or wheel: zoom   Middle drag: pan";

/// A car put together for a view.
pub struct Built {
    key: u64,
    pub drawn: Drawn,
    pub triangles: usize,
    /// Of the body alone.
    pub body: usize,
}
/// The car as a race draws it at a level of detail, made again only when it is another.
pub fn build<'a>(kept: &'a mut Option<Built>, core: &mut Core, car: &str, geo: &Arc<Geometry>, b: &Bits, lod: char, skin: i32) -> &'a Built {
    let look = core.look();
    let key = number((core.turn, car, Arc::as_ptr(geo) as usize, lod, skin, core.advanced()));
    if kept.as_ref().is_none_or(|k| k.key != key) {
        let placed = car::assemble(geo, car, b.ctype.as_ref(), lod, true);
        let s = Arc::new(scene::of_car(&placed, &b.pics, car, skin));
        let is_body = |l: &str| !l.starts_with("WHEEL_") && !l.starts_with("BRAKE_");
        let body = placed.iter().find(|p| is_body(&p.label)).map_or(0, |p| p.solid.strips.iter().map(|s| s.triangles().count()).sum());
        let table = (!look.is_empty()).then(|| Arc::new(look.table(&s.materials, s.paint.as_ref())));
        *kept = Some(Built { key, triangles: s.triangles(), body, drawn: Drawn { table, ..Drawn::of(&s) } });
    }
    kept.as_ref().unwrap()
}

pub struct CarsPage {
    group: Group,
    tab: Tab,
    /// The car that was in view, with the camera set to it.
    was: String,
    view: View,
    built: Option<Built>,
    lod: char,
    /// The model of the original instead of the one now.
    original: bool,
    before: Option<(u64, Arc<Geometry>)>,
    note: Option<Vec<String>>,
    parts_open: bool,
    parts: Chosen,
    thumbs: Thumbs,
    /// Every picture of the car, instead of its skins.
    all: bool,
    panel: Panel,
    panel_of: u64,
    asked: Option<Export>,
    viewer: Option<carview::Viewer>,
    physics: Physics,
    engine: Engine,
}
impl Default for CarsPage {
    fn default() -> CarsPage {
        CarsPage {
            group: Group::Race, tab: Tab::Skins, was: String::new(), view: View::new("car"), built: None, lod: 'A', original: false,
            before: None, note: None, parts_open: false, parts: Chosen::default(), thumbs: Thumbs::default(), all: false,
            panel: Panel::new("car pictures"), panel_of: 0, asked: None, viewer: None, physics: Physics::default(), engine: Engine::default(),
        }
    }
}

impl CarsPage {
    pub fn go(&mut self, core: &mut Core, car: Option<String>, tab: Option<Tab>) {
        if let Some(c) = car.filter(|c| core.car_info(c).is_some()) {
            core.car = c;
        }
        if let Some(t) = tab {
            (self.tab, self.all) = (t, false);
        }
    }
    /// The car in view: the first racing one, when none was asked for.
    fn car(&mut self, core: &mut Core) -> Option<names::Car> {
        if core.car.is_empty() {
            core.car = core.cars().first()?.folder.clone();
        }
        let info = core.car_info(&core.car.clone())?;
        if self.was != info.folder {
            self.was = info.folder.clone();
            (self.all, self.original, self.note, self.parts) = (false, false, None, Chosen::default());
            self.physics.renew();
            if core.filters.get(&Page::Cars).is_none_or(|f| f.trim().is_empty()) {
                self.group = info.group;
            }
            if let Ok(b) = core.bits(&info.folder) {
                let placed = car::assemble(&b.geo, &info.folder, b.ctype.as_ref(), 'A', true);
                self.view.eye.whole(scene::of_car(&placed, &b.pics, &info.folder, core.skin(&info.folder, &b)).bounds);
                self.view.ground = b.ctype.as_ref().map_or(0.0, scene::ground_of);
            }
        }
        Some(info)
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        let changed = self.car(core).map(|c| core.marks().get(&c.folder).is_some_and(|m| !m.is_empty()));
        (String::new(), changed)
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        let Some(info) = self.car(core) else { return };
        self.list(core, ui, &info);
        ui::rest(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui::big(ui, &say(&info.name));
            ui::muted(ui, figures(core, &info));
            ui.add_space(2.0);
            let tabs: Vec<(&str, bool)> = TABS.iter().map(|(t, n)| (tr(n), *t == self.tab)).collect();
            if let Some(i) = ui::tabs(ui, &tabs) {
                (self.tab, self.all) = (TABS[i].0, false);
            }
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 5.0;
            if self.all {
                return self.pictures(core, ui, &info);
            }
            let mut back = false;
            let foot = |ui: &mut Ui| back = ui::danger(ui, "Restore the whole car");
            match self.tab {
                Tab::Skins | Tab::Model => match core.bits(&info.folder) {
                    Ok(b) => {
                        if self.tab == Tab::Skins {
                            ui::side(ui, "skins", foot, |ui| self.skins_side(core, ui, &info, &b));
                        } else {
                            ui::side(ui, "model", foot, |ui| self.model_side(core, ui, &info, &b));
                        }
                        ui::rest(ui, |ui| self.look(core, ui, &info, &b));
                    }
                    Err(e) => _ = ui::muted(ui, core.reason(&e)),
                },
                Tab::Physics => {
                    ui::side(ui, "physics", foot, |ui| self.physics.side(core, ui, &info));
                    ui::rest(ui, |ui| self.physics.ui(core, ui, &info));
                }
                Tab::Menus => {
                    ui::side(ui, "menus", foot, figures::menus_side);
                    ui::rest(ui, |ui| figures::menus(core, ui, &info));
                }
                Tab::Sound => {
                    self.engine.follow(core, &info.folder);
                    ui::side(ui, "engine side", foot, |ui| self.engine.side(core, ui));
                    ui::rest(ui, |ui| self.engine.ui(core, ui, &info.folder));
                }
            }
            if back {
                car_back(core, &info);
            }
        });
        if core.busy() {
            return;
        }
        if let Some(q) = &mut self.asked {
            match q.ask(ui.ctx()) {
                Some(true) => {
                    let q = self.asked.take().unwrap();
                    q.run(core);
                }
                Some(false) => self.asked = None,
                None => {}
            }
        }
    }

    fn list(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car) {
        let (cars, marks) = (core.cars(), core.marks());
        let filter = core.filters.get(&Page::Cars).map_or(String::new(), |f| f.trim().to_uppercase());
        let mut to = None;
        ui::list_column(ui, "cars", |ui| {
            let now: Vec<(&str, bool)> = GROUPS.iter().map(|(g, n)| (tr(n), *g == self.group && filter.is_empty())).collect();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                // as wide as their words, and what is left shared out
                let words: Vec<f32> = now.iter().map(|n| ui.painter().layout_no_wrap(n.0.into(), font(crate::theme::BODY), Color32::WHITE).size().x).collect();
                let more = ((ui.available_width() - 4.0 - words.iter().sum::<f32>()) / 3.0).max(4.0);
                for (i, (name, on)) in now.iter().enumerate() {
                    if ui::part(ui, name, *on, true, Some(words[i] + more)).clicked() {
                        self.group = GROUPS[i].0;
                        core.filters.remove(&Page::Cars);
                    }
                }
            });
            ui.add_space(2.0);
            ui::from_below(ui, |ui| {
                if Button::new(tr("+ From Underground…")).wide(ui).show(ui).clicked() {
                    core.go(Go::To(Page::Donor));
                }
                ui::legend(ui);
                let names: Vec<(&names::Car, String)> = cars.iter().map(|c| (c, say(&c.name))).filter(|(c, n)| {
                    if filter.is_empty() { c.group == self.group } else { n.to_uppercase().contains(&filter) || c.folder.to_uppercase().contains(&filter) }
                }).collect();
                let rows: Vec<ui::Row> = names.iter().map(|(c, n)| ui::Row { key: &c.folder, text: n, changed: marks.get(&c.folder).is_some_and(|m| !m.is_empty()) }).collect();
                to = ui::list(ui, "cars list", &rows, &info.folder);
            });
        });
        if let Some(c) = to {
            core.car = c;
            ui.ctx().request_repaint();
        }
    }

    // ---- the 3D view ---------------------------------------------------------------------------------------------------------

    fn look(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car, b: &Bits) {
        let model = self.tab == Tab::Model;
        if !model {
            (self.lod, self.view.wire) = ('A', false);
        }
        let geo = self.geometry(core, info, b);
        let (skin, lod) = (core.skin(&info.folder, b), self.lod);
        let built = build(&mut self.built, core, &info.folder, &geo, b, lod, skin);
        let (drawn, triangles) = (built.drawn.clone(), built.triangles);
        if model {
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Detail")).color(p().muted));
                for l in car::LODS.chars() {
                    if ui::part(ui, &l.to_string(), l == lod, true, Some(28.0)).clicked() {
                        self.lod = l;
                    }
                }
                ui.add_space(6.0);
                ui::check(ui, &mut self.view.wire, "Wireframe");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(t!("%d triangles", triangles)).color(p().muted));
                });
            });
        }
        ui::from_below(ui, |ui| {
            self.strip(core, ui, info, b, skin);
            ui.add_space(2.0);
            ui::cut_label(ui, tr(HINT));
            let look = core.look();
            let gpu = core.gpu.clone();
            self.view.show(ui, &gpu, &look, !look.is_empty(), Some(drawn));
        });
    }
    /// The model in view: the one now, or the original's.
    fn geometry(&mut self, core: &Core, info: &names::Car, b: &Bits) -> Arc<Geometry> {
        if self.tab != Tab::Model || !self.original {
            return b.geo.clone();
        }
        let key = number((core.turn, &info.folder));
        if self.before.as_ref().is_none_or(|b| b.0 != key) {
            let Ok(geo) = original_geometry(core, &info.folder) else { return b.geo.clone() };
            self.before = Some((key, Arc::new(geo)));
        }
        self.before.as_ref().unwrap().1.clone()
    }
    /// The car's skins as small pictures; the one in the view has the accent round it.
    fn strip(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car, b: &Bits, now: i32) {
        let p = p();
        let n = b.skins.len() as f32;
        let w = ((ui.available_width() - 5.0 * (n - 1.0)) / n - 4.0).min(64.0).max(24.0);
        let room = vec2(w, w * 0.625);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), room.y + 4.0), Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for &k in &b.skins {
                let (r, resp) = ui.allocate_exact_size(room + vec2(4.0, 4.0), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, k == now, t!("skin %d", k)));
                let line = if k == now { p.accent } else if resp.hovered() { p.muted } else { p.border };
                ui.painter().rect(r, 0.0, p.panel, Stroke::new(2.0, line), StrokeKind::Inside);
                let (pics, car) = (b.pics.clone(), info.folder.clone());
                let make = || move || skin_picture(&pics, &car, k);
                if let Some(im) = self.thumbs.get(ui.ctx(), number((&info.folder, k)), core.turn, vec2(64.0, 40.0), make) {
                    let size = thumbs::points(ui, &im);
                    let at = Rect::from_center_size(r.center(), size * (room.x / size.x).min(room.y / size.y).min(1.0));
                    ui.painter().rect_filled(at, 0.0, Color32::from_gray(128));
                    ui.painter().image(im.id(), at, WHOLE, Color32::WHITE);
                }
                let g = ui.painter().layout_no_wrap(k.to_string(), font(SMALL - 0.5), if k == now { p.accentfg } else { p.fg });
                let tag = Rect::from_min_max(r.max - g.size() - vec2(6.0, 2.0), r.max);
                ui.painter().rect_filled(tag, 0.0, if k == now { p.accent } else { p.border });
                ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(g.size(), tag).min, g, p.fg);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    core.skin_of.insert(info.folder.clone(), k);
                }
            }
        });
    }

    // ---- skins ---------------------------------------------------------------------------------------------------------------

    fn skins_side(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car, b: &Bits) {
        let n = core.skin(&info.folder, b);
        let wide = ui.available_width() - 6.0;
        let size = skin_texture(b, &info.folder, n).map(|t| (t.width, t.height));
        if let Some((w, h)) = size {
            let room = ui::fit(w, h, vec2(wide, wide), false);
            let (r, _) = ui.allocate_exact_size(room, Sense::hover());
            ui.painter().rect_filled(r, 0.0, Color32::from_gray(128));
            let (pics, car) = (b.pics.clone(), info.folder.clone());
            let make = || move || skin_picture(&pics, &car, n);
            if let Some(im) = self.thumbs.get(ui.ctx(), number(("big", &info.folder, n)), core.turn, room, make) {
                ui.painter().image(im.id(), r, WHOLE, Color32::WHITE);
            }
        } else {
            ui::muted(ui, tr("(no picture)"));
        }
        let place = b.skins.iter().position(|k| *k == n).unwrap_or(0) + 1;
        let size = size.map_or(String::new(), |(w, h)| format!(" · {w} x {h}"));
        ui::muted(ui, t!("Skin %d of %d", place, b.skins.len()) + &size);
        if ui::accent(ui, "Edit in an image editor") {
            match skin_picture(&b.pics, &info.folder, n) {
                Some(pic) => {
                    let car = info.folder.clone();
                    outside::edit(core, &format!("{}_SKIN{n}", car.to_uppercase()), &pic, move |app, p| lay_skin(&mut app.core, &car, n, p));
                }
                None => core.hint("This skin has no picture of its own."),
            }
        }
        if ui::button(ui, "Take from a file…") {
            let car = info.folder.clone();
            core.pick_file(t!("A picture for skin %d of %s", n, info.name.clone()), pictures_filter(), move |app, p| lay_skin(&mut app.core, &car, n, p));
        }
        if ui::button(ui, "Save as PNG…") {
            save_skin(core, info, b, n);
        }
        ui::note(ui, "Every save in the image editor comes here by itself. A picture of another size is scaled to the skin's.");
        ui.add_space(4.0);
        if ui::link(ui, tr("All pictures of this car…")) {
            self.all = true;
        }
    }
    /// Every picture of the car, with a way back to its skins.
    fn pictures(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car) {
        let turn = number((core.turn, &info.folder));
        if self.panel_of != turn {
            self.panel_of = turn;
            let folders: Vec<String> = core.cars().iter().map(|c| c.folder.to_uppercase()).collect();
            let me = info.folder.to_uppercase();
            let mut rows: Vec<Row> = Vec::new();
            for rel in [assets::CAR_TEXTURES, assets::GLOBALB] {
                rows.extend(super::pictures::rows_of(core, rel));
            }
            rows.retain(|r| names::owner(&r.tex.name, &folders) == Some(&me));
            self.panel.set(rows, turn);
        }
        let mut back = false;
        self.panel.ui(core, ui, Page::Cars, false, |_, ui| back = ui::small(ui, "← Back to the skins"));
        self.all = !back;
    }
    /// Pictures dropped on the page: one named as a skin goes to that skin; any other single one to the skin in view, if no
    /// picture has its name; the rest by their names.
    pub fn drop_pictures(&mut self, core: &mut Core, files: Vec<PathBuf>) {
        let Some(info) = self.car(core) else { return };
        let stem = files[0].file_stem().unwrap_or_default().to_string_lossy().to_uppercase();
        let name = stem.split('@').next().unwrap_or_default().to_string();
        if files.len() == 1 && files[0].is_file() {
            let skin = name.rsplit_once("_SKIN").and_then(|(c, n)| Some((c, n.strip_suffix('B').unwrap_or(n).parse::<i32>().ok()?)));
            if let Some((c, n)) = skin && let Some(c) = core.cars().iter().find(|x| x.folder.eq_ignore_ascii_case(c)) {
                return lay_skin(core, &c.folder, n, files[0].clone());
            }
            let known = core.car_pictures().is_ok_and(|p| p.hashes.contains_key(&name));
            if self.tab == Tab::Skins && !known && let Ok(b) = core.bits(&info.folder) {
                return lay_skin(core, &info.folder, core.skin(&info.folder, &b), files[0].clone());
            }
        }
        (self.tab, self.all, self.panel_of) = (Tab::Skins, true, 0);
        let rows: Vec<Row> = [assets::CAR_TEXTURES, assets::GLOBALB].iter().flat_map(|r| super::pictures::rows_of(core, r)).collect();
        let mut every = Panel::new("dropped");
        every.set(rows, 0);
        every.take(core, files, Page::Cars);
    }

    // ---- the model -----------------------------------------------------------------------------------------------------------

    fn model_side(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car, b: &Bits) {
        let other = core.marks().get(&info.folder).is_some_and(|m| m.contains(&names::What::Model));
        self.original &= other;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let w = (ui.available_width() - 2.0) / 2.0;
            if ui::part(ui, tr("Now"), !self.original, true, Some(w)).clicked() {
                self.original = false;
            }
            if ui::part(ui, tr("Original"), self.original, other, Some(w)).clicked() {
                self.original = true;
            }
        });
        ui.add_space(3.0);
        if ui::accent(ui, "Replace the model…") {
            let car = info.folder.clone();
            core.pick_file(t!("OBJ for %s", info.name.clone()), vec![("Wavefront OBJ".into(), vec!["obj"])], move |app, p| lay_model(&mut app.core, &car, p, Vec::new()));
        }
        if ui::button(ui, "Save as OBJ…") {
            self.asked = Some(Export::new(info, b, None));
        }
        if ui::button(ui, "Original model") {
            if other {
                let (rel, name) = (format!("CARS/{}/GEOMETRY.geo", info.folder), info.name.clone());
                let text = t!("Put the original model of %s back? Its skins and physics stay.", name.clone());
                core.sure("Original model", text, move |app| app.core.file_back(vec![rel], line!("the original model of %s", name), "models", Page::Cars));
            } else {
                core.hint("It is the original already.");
            }
        }
        if ui::button(ui, "Open in a window") {
            let mut scenes = vec![("in the game", b.geo.clone())];
            if other && let Ok(g) = original_geometry(core, &info.folder) {
                scenes.push(("original", Arc::new(g)));
            }
            self.viewer = Some(carview::Viewer::new(info, scenes, core.skin(&info.folder, b)));
        }
        match self.note.as_ref().filter(|_| other) {
            Some(lines) => lines.iter().for_each(|l| _ = ui::muted(ui, l)),
            None => ui::note(ui, "Save the car as OBJ, change it in Blender or another 3D program, and take the same OBJ back: parts go to the parts of their names."),
        }
        ui.add_space(4.0);
        if ui::link(ui, tr(if self.parts_open { "Details: the car's parts ▴" } else { "Details: the car's parts ▾" })) {
            self.parts_open = !self.parts_open;
        }
        if self.parts_open {
            const COLS: [ui::Col; 2] = [col("PART", 0.0), number_col("TRIANGLES", 92.0)];
            let solids = b.geo.solids();
            let hit = ui.allocate_ui(vec2(ui.available_width() - 6.0, 270.0), |ui| {
                ui::table(ui, "parts", &COLS, solids.len(), &self.parts, None, &mut |i| vec![solids[i].full_name(), solids[i].counts()[3].to_string()])
            }).inner;
            if let Some(h) = hit {
                self.parts.press(h);
            }
            if ui::button(ui, "Save selected parts…") {
                let only: Vec<String> = self.parts.rows.iter().filter_map(|i| solids.get(*i)).map(|s| s.full_name()).collect();
                if only.is_empty() {
                    core.hint("Select parts first.");
                } else {
                    self.asked = Some(Export::new(info, b, Some(only)));
                }
            }
        }
    }
    pub fn take_model(&mut self, core: &mut Core, file: PathBuf) {
        if let Some(info) = self.car(core) {
            lay_model(core, &info.folder, file, Vec::new());
        }
    }
    pub fn take_numbers(&mut self, core: &mut Core, file: PathBuf) {
        if let Some(info) = self.car(core) {
            self.physics.drop_file(core, &info, file);
        }
    }
    /// Its Sound tab is in view.
    pub fn hears(&self) -> bool {
        self.tab == Tab::Sound
    }
    pub fn take_sound(&mut self, core: &mut Core, file: PathBuf) {
        if let Some(info) = self.car(core) {
            self.engine.take_file(core, &info.folder, file);
        }
    }
    pub fn windows(&mut self, core: &mut Core, ctx: &Context) {
        self.panel.windows(ctx);
        if let Some(v) = &mut self.viewer && (!core.ready || !v.show(core, ctx)) {
            self.viewer = None;
        }
    }
}

/// The line under the name: what the menus say of the car, and its folder.
fn figures(core: &mut Core, info: &names::Car) -> String {
    let mut bits = Vec::new();
    if info.own && let Some(s) = core.stats() && let Ok(r) = s.record(&info.types[0]) {
        let (said, _) = s.said(r, "ENGLISH");
        for (k, form) in [(Spec::Bhp, "%s BHP"), (Spec::TopMph, "%s mph"), (Spec::ZeroToSixty, "0-60 in %s s")] {
            if !said[k as usize].is_empty() {
                bits.push(say(&Line::new(form, vec![said[k as usize].clone().into()])));
            }
        }
    }
    bits.push(t!("folder %s", &info.folder));
    bits.join(" · ")
}
fn original_geometry(core: &Core, car: &str) -> Res<Geometry> {
    Geometry::read(&stage::original(&assets::car_file(&core.data, car)?)?)
}
fn skin_texture<'a>(b: &'a Bits, car: &str, n: i32) -> Option<&'a tex::Texture> {
    b.pics.get(*b.pics.hashes.get(&format!("{}_SKIN{n}", car.to_uppercase()))?).map(|t| t.0)
}
pub fn skin_picture(pics: &assets::Pictures, car: &str, n: i32) -> Option<Pic> {
    pics.shared(*pics.hashes.get(&format!("{}_SKIN{n}", car.to_uppercase()))?).map(|p| (*p).clone())
}
fn lay_skin(core: &mut Core, car: &str, n: i32, file: PathBuf) {
    let Some(info) = core.car_info(car) else { return };
    let (data, car, of) = (core.data.clone(), info.folder, Of::named(info.name.clone(), Page::Cars.name()));
    core.skin_of.insert(car.clone(), n);
    core.edit_done(line!("skin %d of %s", n, info.name), move |_| edits::skin(&data, &car, n, &file, &of));
}
fn save_skin(core: &mut Core, info: &names::Car, b: &Bits, n: i32) {
    let Some(pic) = skin_picture(&b.pics, &info.folder, n) else { return core.hint("This skin has no picture of its own.") };
    let what = Pick {
        title: tr("Save the skin as").into(), filters: vec![("PNG".into(), vec!["png"])],
        save: Some(format!("{}_SKIN{n}.png", info.folder.to_uppercase())), ..Pick::default()
    };
    core.pick(what, move |app, p| {
        let (path, said) = (p[0].clone(), line!("saved %s", p[0].display().to_string()));
        app.core.run(line!("save %s", hp2::history::base_name(&path)), move |_| pic.write_png(&path), move |app, ()| app.core.say(said));
    });
}
/// far: these of the bodies drawn from further away are made of the near one.
fn lay_model(core: &mut Core, car: &str, file: PathBuf, far: Vec<String>) {
    let Some(info) = core.car_info(car) else { return };
    let (data, car, of) = (core.data.clone(), info.folder, Of::named(info.name, Page::Cars.name()));
    let what = line!("read %s", hp2::history::base_name(&file));
    let (again, old) = ((car.clone(), file.clone()), Arc::new(parking_lot::Mutex::new(Vec::new())));
    let still = old.clone();
    let note = Arc::new(parking_lot::Mutex::new(Vec::new()));
    let mine = note.clone();
    let make = move |_: &crate::app::Teller| {
        let (e, mut r) = edits::car_model(&data, &car, &file, &far, &of)?;
        let old = hp2::assets::still_old(&r, &car);
        if !old.is_empty() {
            // (asked about below)
            r.lines.retain(|l| !l.fmt.starts_with("Only the near body"));
        }
        *still.lock() = old;
        let mut said = vec![line!("Changed parts: %d", r.changed.len())];
        let good: Vec<&Line> = r.lines.iter().filter(|l| !l.bad && !l.fmt.starts_with("%s: %d triangles")).collect();
        said.extend(good[good.len().saturating_sub(2)..].iter().map(|l| (*l).clone()));
        *mine.lock() = said;
        Ok((e, r.lines))
    };
    core.edit(what, make, move |app| {
        app.cars.original = false;
        app.cars.note = Some(note.lock().iter().map(|l| say(l).trim_start().to_string()).collect());
        let old = std::mem::take(&mut *old.lock());
        if !old.is_empty() {
            let text = t!("Your body is in the near view only. From further away the game still draws the old one: %s.\n\nMake the far bodies of yours? They get about as many triangles as the old ones had.", old.join(", "));
            app.core.ask(Mark::Info, tr("Far bodies"), text, &["Yes", "No"], move |app, k| if k == 0 {
                lay_model(&mut app.core, &again.0, again.1, old);
            });
        }
    });
}
fn car_back(core: &mut Core, info: &names::Car) {
    let text = t!("Put the original %s back: its model, skins, physics, engine and names in the menus?\n\nThe other cars stay as they are.", info.name.clone());
    let (info, what) = (info.clone(), line!("the original %s", info.name.clone()));
    core.sure("Restore the whole car", text, move |app| {
        let (data, of) = (app.core.data.clone(), Of::named(info.name.clone(), Page::Cars.name()));
        app.core.run(what, move |tell| edits::car_back(&data, &info.folder, &info.types, &of, &mut |l| tell.say(l)), |app, any| if !any {
            app.core.hint("It is the original already.");
        });
    });
}

// ---- how to save a car as OBJ --------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Default,
    Chosen,
    All,
}
/// The questions before a car is saved as OBJ.
struct Export {
    info: names::Car,
    only: Option<Vec<String>>,
    skins: Vec<i32>,
    in_game: Vec<i8>,
    own: i32,
    bare: bool,
    which: Which,
    chosen: BTreeSet<i32>,
    lod: char,
}
impl Export {
    fn new(info: &names::Car, b: &Bits, only: Option<Vec<String>>) -> Export {
        let own = b.ctype.as_ref().map_or(b.skins[0], |c| c.default_skin());
        let in_game = b.ctype.as_ref().map_or(Vec::new(), |c| c.available_skins());
        Export { info: info.clone(), only, skins: b.skins.clone(), in_game, own, bare: false, which: Which::Default, chosen: [own].into(), lod: 'A' }
    }
    /// Some(true): Export was pressed.
    fn ask(&mut self, ctx: &Context) -> Option<bool> {
        let (p, mut out) = (p(), None);
        let frame = Frame::NONE.fill(p.panel).stroke(Stroke::new(1.0, p.border)).corner_radius(8).inner_margin(Margin::same(20));
        let m = Modal::new(Id::unique("export")).frame(frame).backdrop_color(Color32::from_black_alpha(110)).show(ctx, |ui| {
            ui.set_width(500.0);
            let car = self.info.folder.to_uppercase();
            ui.label(RichText::new(t!("Export %s", &car)).font(bold(16.0)).color(p.strong));
            ui.add_space(6.0);
            ui::muted(ui, t!("Each part is saved to %s.obj (the file to edit and import back),\nand the assembled car to %s_whole.obj.", &car, &car));
            ui.add_space(6.0);
            ui.radio_value(&mut self.bare, true, tr("Mesh only (UVs, normals, material names; no textures)"));
            ui.radio_value(&mut self.bare, false, tr("With textures"));
            let which = |ui: &mut Ui, s: &mut Which, v, text: String| ui.horizontal(|ui| { ui.add_space(20.0); ui.radio_value(s, v, text) });
            ui.add_enabled_ui(!self.bare, |ui| {
                which(ui, &mut self.which, Which::Default, t!("Default skin (%d)", self.own));
                which(ui, &mut self.which, Which::Chosen, tr("Selected skins:").into());
                ui.add_enabled_ui(self.which == Which::Chosen, |ui| ui.horizontal_wrapped(|ui| {
                    ui.add_space(40.0);
                    for &k in &self.skins {
                        let mut on = self.chosen.contains(&k);
                        let known = self.in_game.is_empty() || self.in_game.contains(&(k as i8));
                        if ui.checkbox(&mut on, format!("{k}{}", if known { "" } else { tr(" (not in game)") })).changed() {
                            if on { self.chosen.insert(k); } else { self.chosen.remove(&k); }
                        }
                    }
                }));
                which(ui, &mut self.which, Which::All, t!("All skins (%d), one folder each", self.skins.len()));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(tr("Level of detail for the whole car"));
                for l in car::LODS.chars() {
                    if ui::part(ui, &l.to_string(), l == self.lod, true, Some(28.0)).clicked() {
                        self.lod = l;
                    }
                }
            });
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::small(ui, "Cancel") {
                    out = Some(false);
                }
                if Button::new(tr("Export…")).accent().show(ui).clicked() {
                    out = Some(true);
                }
            });
        });
        if m.should_close() { Some(false) } else { out }
    }
    fn run(self, core: &mut Core) {
        let skins = match self.which {
            Which::All => Skins::All,
            Which::Chosen if !self.bare && !self.chosen.is_empty() => Skins::These(self.chosen.iter().copied().collect()),
            _ => Skins::Default,
        };
        let how = CarExport { only: self.only, bare: self.bare, skins, lod: self.lod };
        let info = self.info;
        core.pick_folder("Folder for the model", move |app, out| {
            let (data, to) = (app.core.data.clone(), out.join(info.folder.to_uppercase()).display().to_string());
            let work = move |tell: &crate::app::Teller| assets::export_car(&data, &info.folder, &out, &how, &mut |l| tell.say(l)).map(|_| ());
            app.core.run(line!("save the model of %s", info.name), work, move |app, ()| app.core.say(line!("saved in %s", to)));
        });
    }
}
