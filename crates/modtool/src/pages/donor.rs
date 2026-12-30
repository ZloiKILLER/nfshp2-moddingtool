//! From Underground: a car of the first Need for Speed Underground in the place of one of the game's (the game has exactly 64
//! car types and no free one). That game's cars on a strip, the chosen one in 3D under its name, and one view that switches
//! between it, the car it replaces and what the game has there now. A conversion is an edit like any other: it waits in the
//! window's bar, and several cars can wait there.

use super::cars::{Built, HINT, build};
use super::pictures::number;
use crate::app::{App, Bits, Core, Page};
use crate::lang::{say, tr};
use crate::t;
use crate::theme::{SMALL, bold, font, p};
use crate::thumbs::{self, Thumbs, WHOLE};
use crate::ui::{self, Button};
use crate::view::{Drawn, View};
use eframe::egui::{Align, Align2, Color32, CornerRadius, CursorIcon, Id, Layout, Margin, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
                   TextEdit, Ui, WidgetInfo, vec2};
use hp2::assets::{CAR_TEXTURES, GLOBALB};
use hp2::convert::{self, Options};
use hp2::donor::{self, Specs};
use hp2::edits::{self, Of};
use hp2::geometry::Geometry;
use hp2::names;
use hp2::pic::Pic;
use hp2::stage::{self, Laid};
use hp2::stats::Stats;
use hp2::vec3::V3;
use hp2::{Line, Res, assets, car, donorview, fault, line, scene};
use parking_lot::Mutex;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Nothing in the game asks for this car by name.
const SAFE: &str = "BMWM5";
/// An HP2 car's skins: the converted car's are the other game's first nine paints.
const SKINS: i32 = 9;
/// The figures' names, their units and what they may be.
const FIGURES: [(&str, &str, f64, f64); 3] = [("Power, bhp", "bhp", 20.0, 2000.0), ("0-60 mph, s", "s", 1.0, 30.0), ("Top speed, mph", "mph", 50.0, 400.0)];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Donor,
    Before,
    After,
}
/// Why there are no cars to show.
enum Trouble {
    NoFolder,
    NoGame(PathBuf),
    /// Another game of the series.
    Other(&'static str),
}
/// The other game's folder once it is read.
struct Found {
    /// Its cars and their names, by the names.
    cars: Vec<(String, String)>,
    paints: Vec<V3>,
}
/// Underground's car for the view.
struct Own {
    /// Which car, paint and detail.
    of: u64,
    drawn: Drawn,
    triangles: usize,
    /// Where its tyres stand.
    ground: f64,
}
/// A conversion made here.
struct Made {
    edit: Laid,
    /// Its name as the car select will show it.
    logo: Option<Arc<Pic>>,
}
/// The game's cars under their own names: one that gave its place before has the other's in the menus now.
struct Targets {
    of: PathBuf,
    cars: Vec<names::Car>,
    pictures: Option<Arc<assets::Pictures>>,
    bits: HashMap<String, Option<Arc<Bits>>>,
}

pub struct DonorPage {
    /// The folder of the settings was looked at.
    opened: bool,
    trouble: Option<Trouble>,
    root: PathBuf,
    /// Another number for every folder and every car asked for: what comes late is not wanted.
    turn: u64,
    found: Option<Found>,
    /// The car asked for, and the one read.
    picked: String,
    donor: Option<Arc<donor::Car>>,
    targets: Targets,
    target: String,
    mode: Mode,
    skin: i32,
    lod: char,
    view: View,
    /// Underground's car drawn.
    own: Option<Own>,
    built: Option<Built>,
    made: BTreeMap<String, Made>,
    converting: bool,
    changed: (u64, bool),
    fit: bool,
    wheels: bool,
    lights: bool,
    engine: bool,
    menu: bool,
    physics: bool,
    figures: bool,
    specs: [String; 3],
    thumbs: Thumbs,
    /// The strip is to be moved to the car chosen.
    to_car: bool,
}
impl Default for DonorPage {
    fn default() -> DonorPage {
        DonorPage {
            opened: false, trouble: None, root: PathBuf::new(), turn: 0, found: None, picked: String::new(), donor: None,
            targets: Targets { of: PathBuf::new(), cars: Vec::new(), pictures: None, bits: HashMap::new() }, target: SAFE.into(),
            mode: Mode::Donor, skin: 1, lod: 'A', view: View::new("donor"), own: None, built: None, made: BTreeMap::new(), converting: false,
            changed: (0, false), fit: false, wheels: true, lights: true, engine: true, menu: true, physics: false, figures: true,
            specs: Default::default(), thumbs: Thumbs::default(), to_car: false,
        }
    }
}

impl DonorPage {
    // ---- the other game ------------------------------------------------------------------------------------------------------

    fn browse(&self, core: &mut Core) {
        core.pick_folder("The folder of Need for Speed Underground (the one with speed.exe)", |app, d| app.donor.open(&mut app.core, &d));
    }
    /// The other game in that folder or in one under it: its cars are on the strip once they are read.
    pub fn open(&mut self, core: &mut Core, folder: &Path) {
        self.opened = true;
        self.turn += 1;
        (self.found, self.donor, self.own, self.trouble) = (None, None, None, None);
        self.picked.clear();
        let known = if folder.is_dir() { donor::find_root(folder) } else { None };
        self.trouble = match &known {
            _ if folder.as_os_str().is_empty() => Some(Trouble::NoFolder),
            None => Some(Trouble::NoGame(folder.into())),
            Some((_, "Underground")) => None,
            Some((_, other)) => Some(Trouble::Other(other)),
        };
        let Some((root, _)) = known.filter(|_| self.trouble.is_none()) else { return };
        self.root = root.clone();
        core.settings.set("donor", root.to_string_lossy());
        let (tell, turn) = (core.tell.clone(), self.turn);
        std::thread::spawn(move || {
            let titles: HashMap<String, String> = donor::car_titles(&root).into_iter().collect();
            let names = donor::list_cars(&root);
            // (a damaged folder is left out)
            let mut cars: Vec<(String, String)> = names.into_par_iter().filter(|c| donor::lods_of(&root, c).is_ok_and(|l| !l.is_empty()))
                .map(|c| (titles.get(&c).cloned().unwrap_or_else(|| c.clone()), c)).collect();
            cars.sort();
            let found = Found { cars: cars.into_iter().map(|(t, c)| (c, t)).collect(), paints: convert::paints(&root) };
            tell.call(move |app| app.donor.scanned(&mut app.core, turn, found));
        });
    }
    fn scanned(&mut self, core: &mut Core, turn: u64, found: Found) {
        if turn != self.turn {
            return;
        }
        let last = core.settings.text("donor_car");
        let first = found.cars.iter().find(|c| c.0 == last).or(found.cars.first()).map(|c| c.0.clone());
        self.found = Some(found);
        if let Some(c) = first {
            self.to_car = true;
            self.pick(core, c);
        }
    }
    fn title(&self, car: &str) -> String {
        self.found.iter().flat_map(|f| &f.cars).find(|c| c.0 == car).map_or(car, |c| &c.1).into()
    }
    /// A car of the other game is chosen: it is in the view once it is read.
    fn pick(&mut self, core: &mut Core, name: String) {
        if self.picked == name {
            return;
        }
        self.picked = name.clone();
        let (root, tell, turn, title) = (self.root.clone(), core.tell.clone(), self.turn, self.title(&name));
        std::thread::spawn(move || {
            let read = hp2::line::guarded(|| donor::Car::read(&root, &name));
            tell.call(move |app| {
                let App { donor: page, core, .. } = app;
                if page.turn != turn || page.picked != name {
                    return;
                }
                match read {
                    Ok(c) => page.came(core, c),
                    Err(e) => {
                        page.picked.clear();
                        core.fail(Some(&line!("read %s", title)), &e);
                    }
                }
            });
        });
    }
    fn came(&mut self, core: &mut Core, car: donor::Car) {
        core.settings.set("donor_car", &car.name[..]);
        // the fields from the car's real figures (empty when they are not known: then they stay the replaced car's)
        self.specs = car.specs().map_or_else(Default::default, |s| [format!("{}", s.bhp), format!("{:.1}", s.zero_to_60), format!("{}", s.top_mph)]);
        (self.donor, self.mode, self.own) = (Some(Arc::new(car)), Mode::Donor, None);
        self.look_at_own(true);
    }

    // ---- the game's cars -----------------------------------------------------------------------------------------------------

    fn follow(&mut self, core: &mut Core) {
        if !self.opened {
            let d = PathBuf::from(core.settings.text("donor"));
            self.open(core, &d);
        }
        if self.targets.of != core.data {
            let stats = Stats::load(&core.data, stage::original).ok();
            let cars = names::cars(&core.data, stats.as_ref()).into_iter().filter(|c| !c.types.is_empty()).collect();
            self.targets = Targets { of: core.data.clone(), cars, pictures: None, bits: HashMap::new() };
            self.made.clear();
        }
        if self.was().is_none() {
            let cars = &self.targets.cars;
            self.target = cars.iter().find(|c| c.folder == SAFE).or(cars.first()).map_or(String::new(), |c| c.folder.clone());
        }
        if self.changed.0 != core.turn {
            let geo = assets::car_file(&core.data, &self.target);
            self.changed = (core.turn, geo.is_ok_and(|p| stage::changed(&p)));
        }
        if self.converting && !core.busy() {
            self.converting = false;
        }
        if self.mode == Mode::After && !self.changed.1 {
            self.mode = Mode::Donor;
        }
    }
    /// The car that gives its place, as the original has it.
    fn was(&self) -> Option<&names::Car> {
        self.targets.cars.iter().find(|c| c.folder == self.target)
    }
    pub fn choose(&mut self, target: &str) {
        self.target = target.into();
        self.changed.0 = 0;
    }
    /// It with its model and its pictures as the original has them.
    fn original(&mut self, core: &mut Core) -> Option<Arc<Bits>> {
        let (data, car, t) = (core.data.clone(), self.target.clone(), &mut self.targets);
        if let Some(b) = t.bits.get(&car) {
            return b.clone();
        }
        let mut read = || -> Res<Bits> {
            let pics = match &t.pictures {
                Some(p) => p.clone(),
                None => {
                    let pack = stage::original(&hp2::history::under(&data, CAR_TEXTURES))?;
                    let p = Arc::new(assets::Pictures::of_cars_with(&data, &[(CAR_TEXTURES.to_string(), pack)].into_iter().collect())?);
                    t.pictures.insert(p).clone()
                }
            };
            let geo = Arc::new(Geometry::read(&stage::original(&assets::car_file(&data, &car)?)?)?);
            let recs = car::records(&stage::original(&hp2::history::under(&data, GLOBALB))?)?;
            let mut skins = pics.skins(&car);
            if skins.is_empty() {
                skins.push(1);
            }
            Ok(Bits { geo, pics, ctype: car::car_type(&recs, &car).cloned(), skins, port: 0, editions: vec![] })
        };
        let b = read().inspect_err(|e| core.say(line!("%s: %s", &car, &e.line))).ok().map(Arc::new);
        self.targets.bits.insert(car, b.clone());
        b
    }
    /// The conversion of this window that waits in the bar for that car.
    fn laid(&self, core: &Core) -> Option<&Made> {
        self.made.get(&self.target).filter(|m| core.stage.edits().iter().any(|e| Arc::ptr_eq(e, &m.edit)))
    }

    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.follow(core);
        let (Some(d), Some(w)) = (&self.donor, self.was()) else { return Default::default() };
        (t!("%s instead of %s", self.title(&d.name), w.name.clone()), None)
    }

    // ---- the page --------------------------------------------------------------------------------------------------------------

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.follow(core);
        if let Some(t) = &self.trouble {
            let text = match t {
                Trouble::NoFolder => tr("Cars come from the first Need for Speed Underground for PC.\nChoose its folder, the one with speed.exe.").into(),
                Trouble::NoGame(d) => t!("There is no Need for Speed Underground in %s", d.display().to_string()),
                Trouble::Other(game) => t!("That folder holds %s: only the first Underground can be read.", *game),
            };
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.set_max_width(480.0);
                ui.label(RichText::new(text).font(bold(13.5)).color(p().strong));
                ui.add_space(12.0);
                if Button::new(tr("Choose the folder…")).accent().show(ui).clicked() {
                    self.browse(core);
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui::small(ui, "Another folder…") {
                    self.browse(core);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let root = self.root.display().to_string();
                    ui::cut_label(ui, &match &self.found {
                        Some(f) => t!("%s in %s · %d cars", "Underground", root, f.cars.len()),
                        None => t!("%s in %s: reading its cars…", "Underground", root),
                    });
                });
            });
        });
        self.strip(core, ui);
        ui.add_space(4.0);
        self.side(core, ui);
        ui::rest(ui, |ui| self.look(core, ui));
    }

    /// The other game's cars.
    fn strip(&mut self, core: &mut Core, ui: &mut Ui) {
        let words = core.filters.get(&Page::Donor).map_or(String::new(), |f| f.trim().to_uppercase());
        let Some(f) = &self.found else { return };
        let (mut to, p) = (None, p());
        ui.scope(|ui| {
            ui.style_mut().always_scroll_the_only_direction = true;
            ScrollArea::horizontal().id_salt("donor cars").auto_shrink([false, true]).show(ui, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (car, name) in f.cars.iter().filter(|(c, n)| c.contains(&words) || n.to_uppercase().contains(&words)) {
                    let on = *car == self.picked;
                    let g = ui.painter().layout_no_wrap(name.clone(), bold(12.0), Color32::PLACEHOLDER);
                    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(20.0, 13.0), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, name));
                    let line = if on { p.accent } else if resp.hovered() { p.muted } else { p.border };
                    ui.painter().rect(r, CornerRadius::same(4), if on { p.active } else { p.panel }, Stroke::new(1.0, line), StrokeKind::Inside);
                    ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(g.size(), r).min, g, p.strong);
                    if on && self.to_car {
                        resp.scroll_to_me(Some(Align::Center));
                        self.to_car = false;
                    }
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        to = Some(car.clone());
                    }
                }
            }));
        });
        if let Some(c) = to {
            self.pick(core, c);
        }
    }

    // ---- the 3D view ---------------------------------------------------------------------------------------------------------

    fn paint(&self) -> V3 {
        let all = self.found.as_ref().map_or(&convert::PAINTS[..], |f| &f.paints);
        all[(self.skin - 1) as usize % all.len()]
    }
    /// Underground's car made for the view, when it is another; `whole`: the camera set to it.
    fn look_at_own(&mut self, whole: bool) {
        let Some(car) = &self.donor else { return };
        let key = number((&car.name, self.skin, self.lod, 1));
        if self.own.as_ref().is_none_or(|o| o.of != key) {
            let (s, ground) = donorview::scene(car, self.lod, self.paint());
            if whole {
                self.view.eye.whole(s.bounds);
            }
            let triangles = s.triangles();
            self.own = Some(Own { of: key, drawn: Drawn::of(&Arc::new(s)), triangles, ground });
        }
    }
    fn look(&mut self, core: &mut Core, ui: &mut Ui) {
        let (Some(d), Some(was)) = (self.donor.clone(), self.was().cloned()) else { return };
        ui.spacing_mut().item_spacing.y = 3.0;
        let bits = match self.mode {
            Mode::Donor => None,
            Mode::Before => self.original(core),
            Mode::After => core.bits(&self.target).inspect_err(|e| core.fail(None, e)).ok(),
        };
        if bits.is_none() {
            self.mode = Mode::Donor;
        }
        let laid = self.laid(core).map(|m| m.logo.clone());
        let (name, sub) = match self.mode {
            Mode::Donor => (self.title(&d.name), t!("%s, paint %d", "Underground", self.skin)),
            Mode::Before => (say(&was.name), tr("as the original has it").into()),
            Mode::After => {
                let now = core.car_info(&self.target).map_or(String::new(), |c| say(&c.name));
                (now, if laid.is_some() { t!("instead of %s, not saved yet", was.name.clone()) } else { t!("folder %s", &self.target) })
            }
        };
        ui.horizontal(|ui| {
            ui::big(ui, &name);
            if let Some(logo) = laid.flatten().filter(|_| self.mode == Mode::After) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.logo(ui, logo));
            }
        });
        ui::muted(ui, sub);
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (m, text, able) in [(Mode::Donor, "In Underground", true), (Mode::Before, "The car it replaces", true), (Mode::After, "In your game now", self.changed.1)] {
                if ui::part(ui, tr(text), m == self.mode, able, None).clicked() {
                    self.mode = m;
                }
            }
        });
        ui.add_space(3.0);
        let skins: Vec<i32> = bits.as_ref().map_or_else(|| (1..=SKINS).collect(), |b| b.skins.clone());
        let skin = if skins.contains(&self.skin) { self.skin } else { skins[0] };
        let (drawn, triangles) = match &bits {
            None => {
                self.look_at_own(false);
                let o = self.own.as_ref().unwrap();
                self.view.ground = o.ground;
                (o.drawn.clone(), o.triangles)
            }
            Some(b) => {
                self.view.ground = b.ctype.as_ref().map_or(0.0, scene::ground_of);
                let b = build(&mut self.built, core, &self.target, &b.geo, b, self.lod, skin);
                (b.drawn.clone(), b.triangles)
            }
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Detail")).color(p().muted));
            for l in car::LODS.chars() {
                if ui::part(ui, &l.to_string(), l == self.lod, true, Some(28.0)).clicked() {
                    self.lod = l;
                }
            }
            ui.add_space(6.0);
            ui::check(ui, &mut self.view.wire, "Wireframe");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(t!("%d triangles", triangles)).color(p().muted));
            });
        });
        ui::from_below(ui, |ui| {
            self.skins(core, ui, &skins, skin, bits.as_deref());
            ui.add_space(2.0);
            ui::cut_label(ui, tr(HINT));
            let (look, gpu) = (core.look(), core.gpu.clone());
            self.view.show(ui, &gpu, &look, !look.is_empty(), Some(drawn));
        });
    }
    /// The conversion's name as the car select shows it, white on its dark.
    fn logo(&mut self, ui: &mut Ui, logo: Arc<Pic>) {
        let key = number(("logo", Arc::as_ptr(&logo) as usize));
        let Some(im) = self.thumbs.get(ui.ctx(), key, 0, vec2(400.0, 30.0), move || move || Some((*logo).clone())) else { return };
        let size = thumbs::points(ui, &im);
        let (r, _) = ui.allocate_exact_size(size + vec2(16.0, 10.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(4), Color32::from_rgb(14, 15, 18));
        ui.painter().image(im.id(), Rect::from_center_size(r.center(), size), WHOLE, Color32::WHITE);
        ui.label(RichText::new(tr("in the menus: ").trim_end()).color(p().muted));
    }
    fn skins(&mut self, core: &Core, ui: &mut Ui, skins: &[i32], now: i32, bits: Option<&Bits>) {
        let p = p();
        let room = vec2(44.0, 27.0);
        ui.allocate_ui_with_layout(vec2(ui.available_width(), room.y + 4.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui::head_line(ui, tr("SKIN"));
            ui.add_space(4.0);
            for &k in skins {
                let (r, resp) = ui.allocate_exact_size(room + vec2(4.0, 4.0), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, k == now, t!("skin %d", k)));
                let line = if k == now { p.accent } else if resp.hovered() { p.muted } else { p.border };
                ui.painter().rect(r, 0.0, p.panel, Stroke::new(2.0, line), StrokeKind::Inside);
                match bits {
                    None => {
                        let all = self.found.as_ref().map_or(&convert::PAINTS[..], |f| &f.paints);
                        let [red, green, blue] = all[(k - 1) as usize % all.len()].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
                        ui.painter().rect_filled(r.shrink(2.0), 0.0, Color32::from_rgb(red, green, blue));
                    }
                    Some(b) => {
                        let (pics, car) = (b.pics.clone(), self.target.clone());
                        let make = || move || super::cars::skin_picture(&pics, &car, k);
                        let (key, stamp) = (number((&self.target, k, self.mode == Mode::After)), if self.mode == Mode::After { core.turn } else { 0 });
                        if let Some(im) = self.thumbs.get(ui.ctx(), key, stamp, room, make) {
                            let at = Rect::from_center_size(r.center(), thumbs::points(ui, &im));
                            ui.painter().rect_filled(at, 0.0, Color32::from_gray(128));
                            ui.painter().image(im.id(), at, WHOLE, Color32::WHITE);
                        }
                    }
                }
                let g = ui.painter().layout_no_wrap(k.to_string(), font(SMALL - 0.5), if k == now { p.accentfg } else { p.fg });
                let tag = Rect::from_min_max(r.max - g.size() - vec2(6.0, 2.0), r.max);
                ui.painter().rect_filled(tag, 0.0, if k == now { p.accent } else { p.border });
                ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(g.size(), tag).min, g, p.fg);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    self.skin = k;
                }
            }
        });
    }

    // ---- the column ------------------------------------------------------------------------------------------------------------

    fn side(&mut self, core: &mut Core, ui: &mut Ui) {
        let Some(was) = self.was().cloned() else { return };
        let (mut put, mut back) = (false, false);
        let again = self.laid(core).is_some();
        let able = self.donor.is_some() && !self.converting && !core.busy();
        let (converting, engine) = (self.converting, self.engine);
        let foot = |ui: &mut Ui| {
            ui::muted(ui, if engine { t!("The horn, the wipers and the marks of blows stay %s's.", was.name.clone()) } else {
                t!("The engine sound, the wipers and the marks of blows stay %s's.", was.name.clone())
            });
            let text = if converting { "One moment…" } else if again { "Put it in again" } else { "Put it into the game" };
            put = Button::new(tr(text)).accent().wide(ui).enabled(able).show(ui).clicked();
            back = ui::danger(ui, "Restore original");
        };
        ui::side(ui, "donor", foot, |ui| {
            ui::head(ui, "INSTEAD OF");
            let cars = &self.targets.cars;
            let mut at = cars.iter().position(|c| c.folder == self.target).unwrap_or(0);
            if ui::combo(ui, "donor target", &mut at, &cars.iter().map(|c| say(&c.name)).collect::<Vec<_>>()) {
                let to = cars[at].folder.clone();
                self.choose(&to);
            }
            if self.target == SAFE {
                ui::note(ui, "The safest place: nothing in the game asks for this car by name.");
            } else if was.types.len() > 1 {
                ui::note(ui, "Its HP version has the same model and changes too.");
            }
            ui::head(ui, "SIZE");
            ui.radio_value(&mut self.fit, false, tr("Its own (the wheels move)"));
            ui.radio_value(&mut self.fit, true, t!("On the wheels of %s", was.name.clone()));
            ui::head(ui, "WHAT COMES WITH IT");
            ui::check(ui, &mut self.wheels, "Wheels and tyres");
            ui::check(ui, &mut self.lights, "Lights");
            ui::check(ui, &mut self.engine, "Engine sound");
            ui::check(ui, &mut self.menu, "Name and badge in the menus");
            // scaled to the other car's wheels, its mass and size would not be its body's
            ui.add_enabled_ui(!self.fit, |ui| ui::check(ui, &mut self.physics, if self.fit { "Physics (only in its own size)" } else { "Physics" }));
            ui::check(ui, &mut self.figures, "Figures in the menus:");
            ui.add_enabled_ui(self.figures, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for ((name, unit, ..), text) in FIGURES.iter().zip(&mut self.specs) {
                    let field = TextEdit::singleline(text).id(Id::unique(*name)).align(Align2::RIGHT_CENTER).margin(Margin::symmetric(4, 3));
                    ui.add_sized(vec2(38.0, 23.0), field).on_hover_text(tr(name));
                    ui.label(RichText::new(tr(unit)).color(p().muted));
                    ui.add_space(2.0);
                }
            }));
        });
        if put {
            self.convert(core, &was);
        }
        if back {
            restore(core, was);
        }
    }

    // ---- into the game, and back -----------------------------------------------------------------------------------------------

    /// The figures of the fields; none: they stay.
    fn read_specs(&self) -> Res<Option<Specs>> {
        let texts = self.specs.each_ref().map(|t| t.trim().replace(',', "."));
        if !self.figures || texts.iter().all(String::is_empty) {
            return Ok(None);
        }
        let mut out = [0.0; 3];
        for ((o, text), (name, _, lo, hi)) in out.iter_mut().zip(&texts).zip(FIGURES) {
            let v = text.parse::<f64>().ok().filter(|v| (lo..=hi).contains(v));
            *o = v.ok_or_else(|| fault!("%s: a number from %g to %g", Line::from(name), lo, hi))?;
        }
        let [bhp, zero_to_60, top_mph] = out;
        Ok(Some(Specs { bhp: bhp.round_ties_even(), zero_to_60: format!("{zero_to_60:.1}").parse().unwrap(), top_mph: top_mph.round_ties_even() }))
    }
    fn convert(&mut self, core: &mut Core, was: &names::Car) {
        let Some(donor) = self.donor.clone() else { return };
        let specs = match self.read_specs() {
            Ok(s) => s,
            Err(e) => return core.fail(Some(&"figures in the menus".into()), &e),
        };
        let opts = Options {
            fit: self.fit, wheels: self.wheels, lights: self.lights, physics: self.physics && !self.fit, menu: self.menu, specs, engine: self.engine,
        };
        let title = Line::plain(self.title(&donor.name));
        let (data, target, of, stage) = (core.data.clone(), self.target.clone(), Of::named(was.name.clone(), Page::Donor.name()), core.stage.clone());
        let (made, got) = (Arc::new(Mutex::new(None)), target.clone());
        let keep = made.clone();
        self.converting = true;
        core.edit(line!("put %s in place of %s", &title, was.name.clone()), move |_| {
            let mut lines = Vec::new();
            let files = stage.below(&edits::converted_key(&target), || convert::convert(&data, &target, &donor, &opts, &mut |l| lines.push(l)))?;
            let logo = if opts.menu { donor.menu_pictures().0.map(|p| Arc::new(convert::content(&p))) } else { None };
            let e = edits::converted(&data, &target, files, &title, &of)?;
            *keep.lock() = Some(Made { edit: e.clone(), logo });
            Ok((Some(e), lines))
        }, move |app| {
            let page = &mut app.donor;
            if let Some(m) = made.lock().take() {
                page.made.insert(got.clone(), m);
            }
            if page.target == got {
                (page.mode, page.changed.0) = (Mode::After, 0);
                page.changed.1 = true;
            }
        });
    }
}
fn restore(core: &mut Core, was: names::Car) {
    let text = t!("Put the original %s back?\n\nIts model, its skins and lights, its wheels, physics and sound, and its name and figures in the menus go back. The other cars stay.", was.name.clone());
    core.sure("Restore original", text, move |app| {
        let (data, of) = (app.core.data.clone(), Of::named(was.name.clone(), Page::Donor.name()));
        app.core.run(line!("the original %s", was.name.clone()), move |tell| edits::car_back(&data, &was.folder, &was.types, &of, &mut |l| tell.say(l)), |app, any| if !any {
            app.core.hint("It is the original already.");
        });
    });
}
