//! A car's colours: the paint of the skin in view, one more colour, one gone. What is dragged in the palette is seen on the car
//! at once; the edit is laid when the mouse is let go.

use super::pictures::number;
use crate::app::{Core, Page};
use crate::lang::tr;
use crate::rooms;
use crate::t;
use crate::theme::p;
use crate::ui::{self, Field};
use crate::view::Drawn;
use eframe::egui::color_picker::{Alpha, color_picker_color32};
use eframe::egui::{Color32, Context, CursorIcon, Popup, PopupCloseBehavior, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, vec2};
use hp2::assets::GLOBALB;
use hp2::colour::{self, Gloss, RADIO, Shelf};
use hp2::edits::{self, Of, Paint, seen, unseen};
use hp2::limits::Mode;
use hp2::names;
use hp2::pic::Pic;
use hp2::scene::Scene;
use hp2::{Res, line, sharp, stage};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

type Rgb = [u8; 3];

/// A skin as it was read from the files.
struct Skin {
    shown: edits::Shown,
    /// It was added to this car type.
    added: Option<String>,
    /// It differs from the original's.
    changed: bool,
    /// A sharper picture of it that the port shows in its place.
    sharper: Option<String>,
}
/// Which one: the turn it is read in, its car, its number.
type Which = (u64, String, i32);
enum Made {
    Read(Which, Option<Skin>),
    Drawn(String, i32, Paint, Option<Pic>),
}

pub struct Colours {
    tx: Sender<Made>,
    rx: Receiver<Made>,
    now: Which,
    /// What was read last of the skin in view; none of it when it has no paint to change.
    skin: Option<Arc<Skin>>,
    read: Option<Which>,
    asked: Option<Which>,
    /// The paint being chosen, until it is laid; the main colour that is painted, and what the palette says to the last bit.
    draft: Option<Paint>,
    main: usize,
    picked: Option<(usize, Rgb)>,
    laid: Option<(u64, Paint)>,
    /// The picture of a draft, and whether the next one is being made.
    drawn: Option<(Paint, Arc<Pic>)>,
    making: bool,
    scene: Option<(usize, usize, Arc<Scene>)>,
    shelves: Option<(u64, String, Arc<Vec<Shelf>>)>,
    /// The car type that is being given one more.
    adding: Option<String>,
    /// How much room a skin's paint took last.
    tall: f32,
}
impl Default for Colours {
    fn default() -> Colours {
        let (tx, rx) = channel();
        Colours {
            tx, rx, now: Which::default(), skin: None, read: None, asked: None, draft: None, main: 0, picked: None, laid: None,
            drawn: None, making: false, scene: None, shelves: None, adding: None, tall: 252.0,
        }
    }
}

fn read(data: &Path, model: &str, n: i32) -> Res<Skin> {
    let shown = edits::colour(data, model, n)?;
    let b = stage::read(&hp2::history::under(data, GLOBALB))?;
    let types = hp2::car::records(&b)?.into_iter().filter(|r| r.base_model().eq_ignore_ascii_case(model)).map(|r| r.name()).collect::<Vec<_>>();
    let added = colour::added(&b)?.into_iter().find(|a| a.1 == n && types.contains(&a.0)).map(|a| a.0);
    let name = format!("{}_SKIN{n}", model.to_uppercase());
    Ok(Skin {
        changed: added.is_none() && edits::colour_changed(data, model, n)?, added,
        // (a skin the port adds is changed by such a picture)
        sharper: sharp::path_of(data, &name).filter(|_| hp2::extra::of(data).colour(model, n).is_none()).map(|_| sharp::rel_of(&name)), shown,
    })
}
fn of(info: &names::Car) -> Of {
    Of::named(info.name.clone(), Page::Cars.name())
}
fn colour32(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
/// #C81414, with the sign or without it.
fn typed(s: &str) -> Option<Rgb> {
    let s = s.trim().trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
/// With what is painted alone, and in one order: the same paint is the same.
fn tidy(p: &Paint) -> Paint {
    let mut to: Vec<(Rgb, Rgb)> = p.to.iter().filter(|t| t.0 != t.1).copied().collect();
    to.sort();
    Paint { to, gloss: p.gloss }
}
fn gloss_name(g: Option<Gloss>) -> &'static str {
    match g {
        None => "Auto",
        Some(Gloss::Plain) => "Gloss",
        Some(Gloss::Metallic) => "Metallic",
        Some(Gloss::Pearl) => "Pearl",
    }
}
/// A square of a colour that is pressed.
pub fn square(ui: &mut Ui, size: Vec2, c: Rgb, on: bool, name: &str) -> eframe::egui::Response {
    let p = p();
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    let line = if on || resp.has_focus() { p.accent } else if resp.hovered() { p.fg } else { p.border };
    ui.painter().rect(r, 3.0, colour32(c), Stroke::new(if on { 2.0 } else { 1.0 }, line), StrokeKind::Inside);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

impl Colours {
    /// The colours of each car type of a car.
    pub fn shelves(&mut self, core: &Core, car: &str) -> Arc<Vec<Shelf>> {
        if self.shelves.as_ref().is_none_or(|s| s.0 != core.turn || s.1 != car) {
            let made = stage::read(&core.path(GLOBALB)).and_then(|b| colour::shelves(&b, car)).unwrap_or_default();
            self.shelves = Some((core.turn, car.into(), Arc::new(made)));
        }
        self.shelves.as_ref().unwrap().2.clone()
    }
    pub fn add(&mut self, ctype: String) {
        self.adding = Some(ctype);
    }
    pub fn adds(&self) -> Option<&String> {
        self.adding.as_ref()
    }

    /// What is in view, and what came from the other threads.
    pub fn follow(&mut self, core: &Core, ctx: &Context, car: &str, n: i32) {
        if self.now.1 != car {
            self.adding = None;
        }
        if self.now.1 != car || self.now.2 != n {
            (self.skin, self.read, self.draft, self.drawn, self.laid, self.picked, self.main) = (None, None, None, None, None, None, 0);
        }
        if self.now.0 != core.turn {
            // the files have it by now; the chips keep the draft till the skin is read again
            self.drawn = None;
        }
        self.now = (core.turn, car.into(), n);
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Made::Read(w, s) if w == self.now => {
                    self.skin = s.map(Arc::new);
                    (self.read, self.draft, self.laid, self.drawn) = (Some(w), None, None, None);
                }
                Made::Read(..) => {}
                Made::Drawn(c, k, paint, pic) => {
                    self.making = false;
                    if (&c[..], k) == (car, n) && self.fresh() && let Some(pic) = pic {
                        self.drawn = Some((paint, Arc::new(pic)));
                    }
                }
            }
        }
        if !self.fresh() && self.asked.as_ref() != Some(&self.now) && !core.busy() {
            self.asked = Some(self.now.clone());
            let (w, data, tx, ctx) = (self.now.clone(), core.data.clone(), self.tx.clone(), ctx.clone());
            // (not one of rayon's: those take up other work in the middle of theirs)
            std::thread::spawn(move || {
                let s = hp2::line::guarded(|| read(&data, &w.1, w.2)).ok();
                let _ = tx.send(Made::Read(w, s));
                ctx.request_repaint();
            });
        }
        self.draw(ctx);
    }
    fn fresh(&self) -> bool {
        self.read.as_ref() == Some(&self.now)
    }
    /// The draft's picture, one after another: the last wins.
    fn draw(&mut self, ctx: &Context) {
        let (Some(s), Some(d)) = (&self.skin, &self.draft) else { return };
        if self.making || !self.fresh() || self.drawn.as_ref().is_some_and(|x| x.0.to == d.to) {
            return;
        }
        self.making = true;
        let (s, d, c, k, tx, ctx) = (s.clone(), d.clone(), self.now.1.clone(), self.now.2, self.tx.clone(), ctx.clone());
        rayon::spawn(move || {
            let pic = s.shown.picture(&d);
            let _ = tx.send(Made::Drawn(c, k, d, pic));
            ctx.request_repaint();
        });
    }
    /// The picture of the draft, while there is one.
    pub fn picture(&self) -> Option<&Arc<Pic>> {
        self.drawn.as_ref().map(|d| &d.1)
    }
    /// The car in view with the draft on it.
    pub fn over(&mut self, drawn: Drawn) -> Drawn {
        let Some(pic) = self.picture().cloned() else {
            self.scene = None;
            return drawn;
        };
        let key = (Arc::as_ptr(&pic) as usize, Arc::as_ptr(&drawn.scene) as usize);
        if self.scene.as_ref().is_none_or(|s| (s.0, s.1) != key) {
            let mut s = (*drawn.scene).clone();
            let names = ["", "B"].map(|b| format!("{}_SKIN{}{b}", self.now.1.to_uppercase(), self.now.2));
            s.parts.iter_mut().filter(|x| names.iter().any(|n| x.name.eq_ignore_ascii_case(n))).for_each(|x| x.pic = Some(pic.clone()));
            self.scene = Some((key.0, key.1, Arc::new(s)));
        }
        Drawn { scene: self.scene.as_ref().unwrap().2.clone(), ..drawn }
    }

    /// The paint of the skin in view. While that is read its place is kept: what is under it does not move under the mouse.
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car) {
        match self.skin.clone() {
            Some(s) => self.tall = ui.scope(|ui| self.paint_ui(core, ui, info, &s)).response.rect.height(),
            None if self.fresh() => {
                ui::muted(ui, tr("The colours of this skin cannot be told apart."));
            }
            None => {
                ui.allocate_space(vec2(ui.available_width(), self.tall));
            }
        }
    }
    fn paint_ui(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car, s: &Skin) {
        let mains = &s.shown.mains;
        self.main = self.main.min(mains.len().saturating_sub(1));
        let was = tidy(&s.shown.paint);
        let mut paint = self.draft.clone().unwrap_or(was.clone());
        ui::head(ui, "Colour");
        if mains.is_empty() {
            ui::muted(ui, tr("No paint was found on this skin."));
        }
        for (i, m) in mains.iter().enumerate() {
            let exact = self.picked.filter(|x| x.0 == i && unseen(x.1) == paint.of(m.rgb)).map(|x| x.1);
            let now = exact.unwrap_or(seen(paint.of(m.rgb)));
            ui.horizontal(|ui| {
                let on = i == self.main && mains.len() > 1;
                let r = square(ui, vec2(58.0, 25.0), now, on, &t!("Colour %d", i + 1));
                if r.clicked() {
                    self.main = i;
                }
                Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.spacing_mut().slider_width = 230.0;
                    let mut c = colour32(now);
                    if color_picker_color32(ui, &mut c, Alpha::Opaque) {
                        self.put(&mut paint, i, m.rgb, [c.r(), c.g(), c.b()]);
                    }
                });
                let text = format!("#{:02X}{:02X}{:02X}", now[0], now[1], now[2]);
                let id = format!("colour {i}");
                let field = Field { id: &id, who: &info.folder, now: &text, width: 76.0, right: false, changed: paint.of(m.rgb) != m.rgb, enabled: true };
                if let Some(t) = field.show(ui) {
                    match typed(&t) {
                        Some(c) => {
                            self.main = i;
                            self.put(&mut paint, i, m.rgb, c);
                        }
                        None => core.refuse(),
                    }
                }
            });
        }
        if let Some(m) = mains.get(self.main) {
            ui.add_space(2.0);
            ui::small_muted(ui, tr("Colours the police radio names:"));
            let side = ((ui.available_width() - 6.0 * 4.0) / 7.0).floor();
            for row in RADIO.chunks(7) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for c in row {
                        let on = paint.of(m.rgb) == unseen(c.rgb());
                        if square(ui, vec2(side, side * 0.8), c.rgb(), on, tr(c.name)).on_hover_text(tr(c.name)).clicked() {
                            self.put(&mut paint, self.main, m.rgb, c.rgb());
                        }
                    }
                });
            }
        }
        if s.shown.label.is_some() {
            ui::head(ui, "Shine");
            let all = [None, Some(Gloss::Plain), Some(Gloss::Metallic), Some(Gloss::Pearl)];
            for two in all.chunks(2) {
                let items: Vec<(&str, bool)> = two.iter().map(|g| (tr(gloss_name(*g)), paint.gloss == *g)).collect();
                if let Some(i) = ui::switch(ui, &items, true) {
                    paint.gloss = two[i];
                }
            }
            let mut said = Vec::new();
            if info.group == names::Group::Race {
                said.push(match s.shown.named(&paint) {
                    Some(name) => t!("Police radio: %s", tr(name)),
                    None => tr("The police will not name this colour").into(),
                });
            }
            if paint.gloss.is_none() && let Some(g) = s.shown.gloss(&paint) {
                said.push(t!("shine: %s", tr(gloss_name(Some(g))).to_lowercase()));
            }
            if !said.is_empty() {
                ui.add_space(1.0);
                let said = said.join(" · ");
                let mut c = said.chars();
                ui::muted(ui, c.next().into_iter().flat_map(char::to_uppercase).chain(c.clone()).collect::<String>());
            }
        }
        if let Some(rel) = &s.sharper {
            ui::muted(ui, t!("The port shows its own sharper picture of this skin instead: data/%s", rel));
        }
        if let Some(t) = &s.added {
            ui.add_space(4.0);
            if ui::danger(ui, "Delete this colour") {
                self.delete(core, info, t.clone());
            }
        } else if s.changed && ui::button(ui, "Original colour") {
            let (data, car, n, of) = (core.data.clone(), info.folder.clone(), self.now.2, of(info));
            core.run(line!("colour %d of %s as the original", n, info.name.clone()), move |_| edits::colour_back(&data, &car, n, &of), |_, _| {});
        }
        let paint = tidy(&paint);
        self.draft = (paint != was).then_some(paint);
        self.lay(core, ui, info);
    }
    fn put(&mut self, paint: &mut Paint, i: usize, from: Rgb, c: Rgb) {
        self.picked = Some((i, c));
        paint.to.retain(|t| t.0 != from);
        paint.to.push((from, unseen(c)));
    }
    /// The draft becomes an edit once the mouse is let go.
    fn lay(&mut self, core: &mut Core, ui: &Ui, info: &names::Car) {
        if core.busy() || !self.fresh() {
            return;
        }
        // (it was laid, and nothing came of it: the reason was said)
        if self.laid.as_ref().is_some_and(|l| l.0 == core.turn && Some(&l.1) == self.draft.as_ref()) {
            (self.draft, self.drawn, self.laid) = (None, None, None);
        }
        let Some(d) = self.draft.clone().filter(|_| !ui.input(|i| i.pointer.any_down())) else { return };
        self.laid = Some((core.turn, d.clone()));
        let (data, car, n, of) = (core.data.clone(), info.folder.clone(), self.now.2, of(info));
        core.run(line!("colour %d of %s", n, info.name.clone()), move |_| edits::set_colour(&data, &car, n, &d, &of).map(|_| ()), |_, ()| {});
    }
    fn delete(&mut self, core: &mut Core, info: &names::Car, ctype: String) {
        let (data, car, n, of) = (core.data.clone(), info.folder.clone(), self.now.2, of(info));
        core.run(line!("colour %d of %s taken away", n, info.name.clone()), move |_| edits::drop_colour(&data, &ctype, n, &of), move |app, ()| {
            app.core.skin_of.remove(&car);
        });
    }

    /// A skin that is not among the car's colours goes there as a copy. port: the PC port shows it.
    pub fn copy_ui(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car, port: bool) {
        let shelves = self.shelves(core, &info.folder);
        let racing: Vec<&Shelf> = shelves.iter().filter(|s| s.racing).collect();
        if racing.is_empty() || shelves.iter().any(|s| s.skins.contains(&self.now.2)) {
            return;
        }
        if !port {
            ui::note(ui, "This skin is in the game's files, but no car shows it.");
        }
        if racing.iter().all(|s| s.free == 0) {
            ui::muted(ui, t!("This car has %d colours already, the most the game takes.", colour::MOST));
        }
        let mut to = None;
        for (i, s) in racing.iter().enumerate().filter(|(_, s)| s.free > 0) {
            if ui::button(ui, if racing.len() == 1 { "Copy to the car's colours" } else { ["Copy to the normal colours", "Copy to the HP version"][i.min(1)] }) {
                to = Some(s.ctype.clone());
            }
        }
        if let Some(ctype) = to.filter(|_| !core.busy()) {
            self.one_more(core, info, ctype, None);
        }
        ui::note(ui, "You choose a copy in the car select, on the PS2 too, and the rivals drive in it.");
    }

    /// What one more colour begins as: one the police radio names, or a copy of the skin in view.
    pub fn new_ui(&mut self, core: &mut Core, ui: &mut Ui, info: &names::Car) {
        let Some(ctype) = self.adding.clone() else { return };
        let shelf = self.shelves(core, &info.folder).iter().find(|s| s.ctype == ctype).cloned();
        let Some(shelf) = shelf.filter(|s| s.free > 0) else {
            self.adding = None;
            return;
        };
        ui::head(ui, "New colour");
        ui::muted(ui, tr("Colours the police radio names:"));
        let mut to = None;
        ui.spacing_mut().item_spacing.y = 1.0;
        for c in &RADIO {
            let p = p();
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr(c.name)));
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 4.0, p.active);
            }
            let chip = eframe::egui::Rect::from_min_size(r.min + vec2(4.0, 2.5), vec2(36.0, 17.0));
            ui.painter().rect(chip, 3.0, colour32(c.rgb()), Stroke::new(1.0, p.border), StrokeKind::Inside);
            let at = chip.right_center() + vec2(9.0, 0.0);
            ui.painter().text(at, eframe::egui::Align2::LEFT_CENTER, tr(c.name), crate::theme::font(crate::theme::BODY), p.fg);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                to = Some(Some(c.rgb()));
            }
        }
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.add_space(2.0);
        if ui::button(ui, "Copy of the skin in view") {
            to = Some(None);
        }
        if ui::button(ui, "Cancel") {
            self.adding = None;
        }
        ui::note(ui, "It is made from the skin in view and can be changed afterwards. You choose it in the car select, and the rivals drive in it too.");
        if rooms::mode(core) == Mode::Ps2 && shelf.skins.len() >= colour::SHOWN_TO_TWO {
            ui::note(ui, "On the PS2 a game for two shows the first 8 colours of a car.");
        }
        let Some(to) = to.filter(|_| !core.busy()) else { return };
        self.adding = None;
        self.one_more(core, info, ctype, to);
    }
    /// One more colour of a car type, made from the skin in view. to: its main colour as it is seen; none: a copy.
    fn one_more(&mut self, core: &mut Core, info: &names::Car, ctype: String, to: Option<Rgb>) {
        let (data, car, like, of) = (core.data.clone(), info.folder.clone(), self.now.2, of(info));
        let folder = car.clone();
        let make = move |_: &crate::app::Teller| {
            // (the skin in view as it is now, its own paint included)
            let to = match to {
                Some(c) => edits::skins_with(&data, &car, Some(like))?.mains(like).first().map(|m| (m.rgb, unseen(c))),
                None => None,
            };
            edits::add_colour(&data, &ctype, like, &Paint { to: to.into_iter().collect(), gloss: None }, &of)
        };
        core.run(line!("one more colour of %s", info.name.clone()), make, move |app, n| {
            app.core.skin_of.insert(folder, n);
        });
    }
    /// A number that is another when the picture in view is.
    pub fn stamp(&self, turn: u64) -> u64 {
        self.picture().map_or(turn, |p| number((turn, Arc::as_ptr(p) as usize)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_colour_is_typed() {
        assert_eq!((typed("#C81414"), typed(" c81414 "), typed("#C814"), typed("red")), (Some([200, 20, 20]), Some([200, 20, 20]), None, None));
    }
    #[test]
    fn the_same_paint_is_the_same() {
        let (a, b, c) = ([1, 2, 3], [4, 5, 6], [7, 8, 9]);
        let p = |to: &[(Rgb, Rgb)]| tidy(&Paint { to: to.to_vec(), gloss: None });
        assert_eq!(p(&[(b, c), (a, b)]), p(&[(a, b), (c, c), (b, c)]));
        assert_eq!(p(&[(a, a)]), Paint::default());
    }
}
