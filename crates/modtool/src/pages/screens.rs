//! The menus' screens: drawn as the game's files have them, and every object on them with its numbers.

use super::choice::{Choice, Rgba, What, seen, unseen};
use super::pictures::{number, what_is};
use crate::app::{Core, Mark, Page, Pick};
use crate::lang::{say, tr};
use crate::rooms;
use crate::theme::p;
use crate::ui::{self, Chosen, Field, col};
use crate::t;
use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2};
use hp2::edits::{self, Of};
use hp2::history::base_name;
use hp2::hudmap::{self, Map};
use hp2::limits::Mode;
use hp2::line::general;
use hp2::mapcolour::{self, Colours, Pictures};
use hp2::screens::{self, Library, Object, Part, Screen, Shown, Val, rgba_word};
use hp2::{Res, line, stage};
use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Arc;

type Dump = Vec<(String, Vec<Screen>)>;
#[derive(Default)]
pub struct ScreensPage {
    turn: u64,
    rels: Vec<String>,
    rel: String,
    /// The file's own, and those in view: the same ones, or the port's.
    file: Vec<Screen>,
    list: Vec<Screen>,
    /// What the port did with the objects of the screen in view.
    marks: Vec<&'static str>,
    at: usize,
    object: Chosen,
    jump: bool,
    lib: Option<Arc<Library>>,
    /// As the port draws them.
    port: bool,
    dump: Option<Dump>,
    asked: bool,
    hidden: bool,
    /// The map on the HUD: which of the game's kinds (NO_MAP: none), and lower as the PC port can have it.
    map: usize,
    low: bool,
    /// The game whose hp2.ini said where the map is.
    low_of: std::path::PathBuf,
    /// The map's pictures with a track as an example, its colours, the game's own, and a policeman's map rather than a racer's.
    pictures: Option<Pictures>,
    colours: Option<Colours>,
    own: Option<Colours>,
    cop: bool,
    /// The colour being chosen, of an object or of the map.
    choice: Choice,
    picture: Option<(u64, TextureHandle)>,
    /// Where the mouse took the object.
    from: Option<Pos2>,
    /// Why the last number was not taken, and whose it was.
    note: (String, String),
}
/// The marks of the map in the order of the page.
const MARKS: [(What, &str); 9] = [
    (What::Mark(0), "You"), (What::Mark(3), "Rivals"), (What::Mark(4), "Police"), (What::Mark(8), "Roadblocks"), (What::Mark(6), "Start"),
    (What::Mark(5), "Ghost"), (What::Mark(1), "Player 2"), (What::Mark(2), "You (cop)"), (What::Mark(7), "Chased car"),
];
/// None of the game's maps.
const NO_MAP: usize = usize::MAX;
/// A part's field: its heading, and whether a text or a picture has it.
const FIELDS: [&[(Part, &str, bool, bool)]; 6] = [
    &[(Part::X, "X", true, true), (Part::Y, "Y", true, true)],
    &[(Part::ScaleX, "Width ×", true, true), (Part::ScaleY, "Height ×", true, true)],
    &[(Part::Layer, "Layer (0–28)", true, true), (Part::Colour, "Colour (RGBA)", true, true)],
    &[(Part::Own, "Text", true, false)],
    &[(Part::TextId, "Number of its text (0: the text above)", true, false)],
    &[(Part::Texture, "Picture", false, true)],
];

/// An object's colour, RRGGBBAA.
fn word_of(o: &Object) -> Option<u32> {
    match &o.shown {
        Shown::Text { colour, .. } => Some(rgba_word(*colour)),
        Shown::Picture { colours, .. } => Some(rgba_word(colours[0])),
        #[allow(unreachable_patterns)]
        _ => None,
    }
}
fn shown(o: &Object, lib: &Library, part: Part) -> String {
    match (part, &o.shown, o.get(part)) {
        (Part::Colour, ..) => word_of(o).map_or(String::new(), |w| format!("{w:08X}")),
        (Part::Texture, Shown::Picture { texture, .. }, _) => lib.name(*texture),
        (_, _, Val::Words(w)) => w.iter().map(|c| *c as char).collect(),
        (_, _, Val::Number(v)) => general(v, 6),
        _ => String::new(),
    }
}

/// The files of menu screens the game has.
pub fn files(core: &Core) -> Vec<String> {
    screens::FILES.iter().filter(|r| stage::exists(&core.path(r))).map(|r| r.to_string()).collect()
}
impl ScreensPage {
    fn fresh(&mut self, core: &Core) {
        if self.turn == core.turn {
            return;
        }
        self.turn = core.turn;
        self.rels = files(core);
        if !self.rels.contains(&self.rel) {
            (self.rel, self.at) = (self.rels.first().cloned().unwrap_or_default(), 0);
            self.object = Chosen::default();
        }
        self.lib = Library::read(&core.data, "ENGLISH").ok().map(Arc::new);
        self.pictures = Pictures::read(&core.data);
        (self.colours, self.own) = (mapcolour::read(&core.data), mapcolour::original(&core.data));
        if self.low_of != core.game {
            self.low_of = core.game.clone();
            let said = std::fs::read_to_string(core.game.join("hp2.ini")).unwrap_or_default();
            self.low = said.lines().any(|l| l.trim().strip_prefix("minimap_position=").is_some_and(|v| v.trim().starts_with('1')));
        }
        self.fill(core);
    }
    /// The screens of the file in view; the screen and the object in view stay.
    fn fill(&mut self, core: &Core) {
        self.file = if self.rel.is_empty() { Vec::new() } else { stage::read(&core.path(&self.rel)).and_then(|b| screens::read_screens(&b)).unwrap_or_default() };
        let theirs = self.dump.as_ref().filter(|_| self.port).map(|d| d.iter().find(|p| p.0 == self.rel).map_or(Vec::new(), |p| p.1.clone()));
        self.list = theirs.unwrap_or_else(|| self.file.clone());
        self.at = if self.at < self.list.len() { self.at } else { 0 };
        self.open(self.at, self.object.first());
    }
    fn open(&mut self, screen: usize, object: Option<usize>) {
        self.at = screen;
        self.marks = self.list.get(screen).filter(|_| self.port).map_or(Vec::new(), |s| screens::port_marks(s, &self.file));
        self.object = Chosen::default();
        if let Some(k) = object.filter(|k| self.list.get(screen).is_some_and(|s| *k < s.objects.len())) {
            self.object.only(k);
        }
    }
    pub fn go(&mut self, core: &Core, rel: &str, screen: usize, object: Option<usize>) {
        self.fresh(core);
        if self.rels.iter().any(|r| r == rel) {
            (self.rel, self.port) = (rel.into(), false);
            self.fill(core);
            self.open(screen.min(self.list.len().saturating_sub(1)), object);
            self.jump = true;
        }
    }
    /// Which of the maps this screen can have is chosen: the split screen has one kind only.
    fn kind(&self, hash: u32) -> Option<usize> {
        let last = hudmap::kinds(hash).len().checked_sub(1)?;
        (self.map != NO_MAP).then(|| self.map.min(last))
    }
    /// The map of the screen in view, as it is drawn there.
    fn map(&self) -> Option<Map> {
        let (hash, colours) = (self.list.get(self.at)?.hash, self.colours_now()?);
        let pictures = self.pictures.as_ref()?.painted(&colours);
        Some(Map { kind: &hudmap::kinds(hash)[self.kind(hash)?], pictures, marks: colours.marks, cop: self.cop, low: self.low && hudmap::goes_low(hash) })
    }
    /// The map's colours with the one being chosen.
    fn colours_now(&self) -> Option<Colours> {
        let c = self.colours?;
        Some(self.choice.draft().and_then(|(what, to)| what.part(to, &c)).map_or(c, |p| c.with(p)))
    }
    /// A colour as the files have it.
    fn colour_of(&self, what: What) -> Option<Rgba> {
        let full = |c: [u8; 3]| [c[0], c[1], c[2], 255];
        match what {
            What::Object(screen, k) => word_of(self.list.get(screen)?.objects.get(k)?).map(|w| seen(w.to_be_bytes())),
            What::Road => self.colours.map(|c| full(c.road)),
            What::Ground => self.colours.map(|c| c.ground),
            What::Mark(k) => self.colours.map(|c| full(c.marks[k])),
        }
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        (self.rel.clone(), (!self.rel.is_empty()).then(|| stage::changed(&core.path(&self.rel))))
    }
    fn now(&self) -> Option<(usize, &Object)> {
        let k = self.object.first()?;
        Some((k, self.list.get(self.at)?.objects.get(k)?))
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        if !std::mem::replace(&mut self.asked, true) {
            // the port's menus taken the last time
            self.dump = std::fs::read(core.settings.text("port_dump")).ok().map(|b| screens::read_dump(&b));
        }
        self.lists(core, ui);
        let mut back = false;
        ui::side(ui, "screens", |ui| back = ui::danger(ui, "Restore original"), |ui| self.side(core, ui));
        if back {
            self.restore(core);
        }
        ui::rest(ui, |ui| {
            egui::Panel::bottom("under the screen").frame(egui::Frame::NONE).show_separator_line(false).show(ui, |ui| {
                ui.add_space(6.0);
                let hash = self.list.get(self.at).map_or(0, |s| s.hash);
                let kinds = hudmap::kinds(hash);
                ui.horizontal(|ui| {
                    ui::check(ui, &mut self.hidden, "Show hidden objects");
                    if kinds.is_empty() || self.pictures.is_none() {
                        return;
                    }
                    ui.add_space(14.0);
                    ui.label(tr("Minimap:"));
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let now = self.kind(hash).unwrap_or(NO_MAP);
                    for (k, name) in kinds.iter().map(|k| k.name).enumerate().chain([(NO_MAP, "Off")]) {
                        if ui::part(ui, tr(name), k == now, true, None).clicked() {
                            self.map = k;
                        }
                    }
                    if hudmap::goes_low(hash) {
                        ui.add_space(10.0);
                        ui.add_enabled_ui(now != NO_MAP, |ui| ui::check(ui, &mut self.low, "At the bottom (PC port)"));
                    }
                });
                if !kinds.is_empty() {
                    ui::note(ui, "The game's own code draws the minimap: it cannot be moved, its colours are on the right. The marks on it are an example. In the PC port it goes to the bottom by Options > HUD > Minimap Position.");
                }
                ui::note(ui, "Drag an object to move it. The game's own code still moves some of them (slides, the scrolling text, the car list) and fills in the texts it prints.");
            });
            ui::rest(ui, |ui| self.canvas(core, ui));
        });
    }
    fn lists(&mut self, core: &mut Core, ui: &mut Ui) {
        let (mut to, mut screen, mut pressed) = (None, None, None);
        ui::list_column(ui, "screens lists", |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let names: Vec<String> = self.rels.iter().map(|r| format!("{}   {}", base_name(r.as_ref()), what_is(r))).collect();
            let mut k = self.rels.iter().position(|r| *r == self.rel).unwrap_or(0);
            if ui::combo(ui, "screens file", &mut k, &names) {
                to = Some(self.rels[k].clone());
            }
            let half = (ui.available_height() - 60.0).max(120.0) / 2.0;
            ui::head(ui, "SCREENS");
            let keys: Vec<(String, String)> = self.list.iter().enumerate().map(|(i, s)| (i.to_string(), format!("{} ({})", s.name(), s.objects.len()))).collect();
            let rows: Vec<ui::Row> = keys.iter().map(|(k, n)| ui::Row { key: k, text: n, changed: false }).collect();
            ui.allocate_ui(vec2(ui.available_width(), half), |ui| screen = ui::list(ui, "screens list", &rows, &self.at.to_string()));
            ui::head(ui, "ON THE SCREEN");
            let none = Vec::new();
            let objects = self.list.get(self.at).map_or(&none, |s| &s.objects);
            let jump = self.object.first().filter(|_| std::mem::take(&mut self.jump));
            pressed = ui::table(ui, "screen objects", &[col("OBJECT", 0.0), col("kind", 92.0)], objects.len(), &self.object, jump, &mut |i| {
                let o = &objects[i];
                let mark = self.marks.get(i).filter(|m| !m.is_empty()).map_or(String::new(), |m| t!(" [port: %s]", tr(m)));
                let kind = tr(if o.texture().is_some() { "picture" } else { "text" });
                vec![format!("{}{mark}", if o.name.is_empty() { tr("(no name)") } else { &o.name }), format!("{kind}{}", if o.visible != 0 { "" } else { tr(" (hidden)") })]
            });
        });
        if let Some(rel) = to {
            (self.rel, self.at) = (rel, 0);
            self.object = Chosen::default();
            self.fill(core);
        }
        if let Some(k) = screen.and_then(|s| s.parse().ok()) {
            self.open(k, None);
        }
        if let Some(h) = pressed {
            self.object.only(h.row);
        }
    }

    // ---- the numbers of the object -------------------------------------------------------------------------------------------------

    fn side(&mut self, core: &mut Core, ui: &mut Ui) {
        let Some(lib) = self.lib.clone() else { return };
        let who = format!("{}|{}|{:?}", self.rel, self.at, self.object.first());
        if self.note.0 != who {
            self.note = (who.clone(), String::new());
        }
        let now = self.now().filter(|_| !self.port).map(|(k, o)| (k, o.clone()));
        let (mut typed, mut visible) = (None, now.as_ref().is_some_and(|n| n.1.visible != 0));
        ui.spacing_mut().item_spacing.y = 3.0;
        for row in FIELDS {
            let each = (ui.available_width() - 6.0 * (row.len() - 1) as f32) / row.len() as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (part, title, of_text, of_picture) in row {
                    let has = now.as_ref().filter(|(_, o)| if o.texture().is_some() { *of_picture } else { *of_text });
                    ui.allocate_ui_with_layout(vec2(each, 46.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(each);
                        ui.label(RichText::new(tr(title)).color(p().muted));
                        let value = has.map_or(String::new(), |(_, o)| shown(o, &lib, *part));
                        let palette = has.filter(|_| *part == Part::Colour).and_then(|(k, _)| Some((What::Object(self.at, *k), self.colour_of(What::Object(self.at, *k))?)));
                        let room = if palette.is_some() { 27.0 } else { 0.0 };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let f = Field { id: title, who: &who, now: &value, width: each - 12.0 - room, right: false, changed: false, enabled: has.is_some() };
                            if let Some(text) = f.show(ui) {
                                typed = Some((*part, text));
                            }
                            if let Some((what, now)) = palette {
                                self.choice.square(ui, vec2(22.0, 22.0), what, now, tr("Choose the colour"));
                            }
                        });
                    });
                }
            });
        }
        ui.add_enabled_ui(now.is_some(), |ui| if ui::check(ui, &mut visible, "Visible") {
            typed = Some((Part::Visible, (visible as i32).to_string()));
        });
        if !self.note.1.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.note.1).color(p().err)).wrap());
        }
        if let (Some((k, o)), Some((part, text))) = (&now, typed) {
            let r = screens::typed(o, &lib, part, &text).and_then(|v| self.lay(core, *k, BTreeMap::from([(part, v)])));
            self.note.1 = r.err().map_or(String::new(), |e| say(&e.line));
            if !self.note.1.is_empty() {
                core.refuse();
            }
        }
        ui.add_space(8.0);
        if ui::button(ui, "Save the picture of it…") {
            self.save_picture(core);
        }
        self.map_colours(core, ui);
        self.lay_choice(core, ui);
        ui::head(ui, "THE PORT'S MENUS");
        let mut port = self.port;
        ui.radio_value(&mut port, false, tr("The game's files"));
        ui.radio_value(&mut port, true, tr("As the port draws them"));
        if port != self.port {
            if port && self.dump.is_none() {
                core.hint("The port's menus are not taken yet: press Take them from the port first.");
            } else {
                self.port = port;
                self.fill(core);
            }
        }
        if ui::button(ui, "Take them from the port…") {
            self.capture(core);
        }
        ui::note(ui, "The PC port moves some of these in its own code. This starts the game for a few seconds to see where; that view is only to look at.");
    }
    /// The colours of the map the screen in view has.
    fn map_colours(&mut self, core: &mut Core, ui: &mut Ui) {
        let hash = self.list.get(self.at).map_or(0, |s| s.hash);
        let (Some(now), Some(own)) = (self.colours.filter(|_| !hudmap::kinds(hash).is_empty()), self.own) else { return };
        ui::head(ui, "MINIMAP COLOURS");
        let port = rooms::mode(core) == Mode::Port;
        let mut row = |ui: &mut Ui, two: &[(What, &'static str)]| {
            let each = (ui.available_width() - 6.0) / 2.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (what, name) in two {
                    ui.allocate_ui_with_layout(vec2(each, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_width(each);
                        if let Some(c) = self.colour_of(*what) && self.choice.square(ui, vec2(26.0, 20.0), *what, c, tr(name)) {
                            self.cop = what.of_the_police().unwrap_or(self.cop);
                        }
                        ui.add(egui::Label::new(tr(name)).truncate());
                    });
                }
            });
        };
        row(ui, &[(What::Road, "Road"), (What::Ground, "Ground")]);
        if port {
            for two in MARKS.chunks(2) {
                row(ui, two);
            }
            ui::note(ui, "The road and the ground change on all tracks at once, on the PS2 too. The marks change in the PC port only, from version 0.21.");
        } else {
            ui::note(ui, "They change on all tracks at once. The colours of the cars and the other marks are in the game's code: only the PC port can have others, and they are here when the mods are for the port.");
        }
        if now != own && ui::button(ui, "Original colours") {
            let data = core.data.clone();
            core.run("the minimap in the game's own colours", move |_| edits::map_colours_back(&data, &Of::page(Page::Screens.name())), |_, ()| {});
        }
    }
    /// The colour chosen in a palette becomes an edit once the mouse is let go.
    fn lay_choice(&mut self, core: &mut Core, ui: &Ui) {
        if core.busy() {
            return;
        }
        let mut choice = std::mem::take(&mut self.choice);
        let ready = choice.ready(ui, core.turn, |what| self.colour_of(what));
        self.choice = choice;
        let Some((what, c)) = ready else { return };
        if let What::Object(screen, k) = what {
            let v = self.list.get(screen).and_then(|s| s.objects.get(k)).zip(self.lib.as_ref())
                .map(|(o, lib)| screens::typed(o, lib, Part::Colour, &format!("{:08X}", u32::from_be_bytes(unseen(c)))));
            if let Some(Err(e)) = v.map(|v| v.and_then(|v| self.lay(core, k, BTreeMap::from([(Part::Colour, v)])))) {
                core.fail(None, &e);
            }
        } else if let Some(part) = self.colours.and_then(|now| what.part(c, &now)) {
            let data = core.data.clone();
            core.run("colour of the minimap", move |_| edits::set_map_colour(&data, part, &Of::page(Page::Screens.name())).map(|_| ()), |_, ()| {});
        }
    }
    fn lay(&self, core: &Core, object: usize, fields: BTreeMap<Part, Val>) -> Res<()> {
        edits::set_screen(&core.data, &self.rel, self.at, object, &fields, &Of::page(Page::Screens.name())).map(|_| ())
    }

    // ---- the screen drawn ----------------------------------------------------------------------------------------------------------

    fn canvas(&mut self, core: &mut Core, ui: &mut Ui) {
        let (area, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "menu screen"));
        let (Some(screen), Some(lib)) = (self.list.get(self.at), &self.lib) else { return };
        let k = (area.width() / 640.0).min(area.height() / 480.0).clamp(0.2, 1.5);
        let fine = (k * ui.pixels_per_point()) as f64;
        let draft = self.choice.draft().and_then(|(what, c)| if let What::Object(s, k) = what { Some((s, k, unseen(c))) } else { None }).filter(|d| d.0 == self.at);
        let of_map = self.kind(screen.hash).map(|k| (k, self.low, self.cop, self.colours_now()));
        let key = number((self.turn, &self.rel, self.at, self.port, self.hidden, (fine * 1000.0) as i64, of_map, draft));
        if self.picture.as_ref().is_none_or(|p| p.0 != key) {
            // (with the colour that is being chosen)
            let mut screen = std::borrow::Cow::Borrowed(screen);
            if let Some((_, k, c)) = draft && let Some(o) = screen.objects.get(k)
                && let Ok(v) = screens::typed(o, lib, Part::Colour, &format!("{:08X}", u32::from_be_bytes(c))) {
                _ = screen.to_mut().objects[k].set(Part::Colour, &v);
            }
            let p = screens::render_with(&screen, lib, fine, self.hidden, self.map().as_ref());
            let image = ColorImage::from_rgba_unmultiplied([p.w, p.h], &p.px);
            self.picture = Some((key, ui.ctx().load_texture("menu screen", image, TextureOptions::LINEAR)));
        }
        let at = Rect::from_min_size(area.min, vec2(640.0, 480.0) * k);
        ui.painter().image(self.picture.as_ref().unwrap().1.id(), at, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let now = self.now().map(|(n, o)| (n, o.clone()));
        if resp.drag_started() && !self.port && now.is_some() {
            self.from = ui.input(|i| i.pointer.press_origin());
        }
        let to = ui.input(|i| i.pointer.interact_pos());
        let by = self.from.zip(to).map_or(egui::Vec2::ZERO, |(a, b)| (b - a) / k);
        if let Some((_, o)) = &now {
            let b = screens::object_box(o, lib);
            let q = |x: f64, y: f64| at.min + (vec2(x as f32, y as f32) + by) * k;
            ui.painter().with_clip_rect(area).rect_stroke(Rect::from_two_pos(q(b[0], b[1]), q(b[2], b[3])), 0.0, Stroke::new(1.0, Color32::from_rgb(255, 204, 0)), StrokeKind::Middle);
        }
        if resp.drag_stopped() && self.from.take().is_some() && let Some((n, o)) = &now && (by.x.abs() >= 1.0 || by.y.abs() >= 1.0) {
            let place = |v: f32, d: f32| Val::Number((v as f64 + d as f64).round_ties_even());
            if let Err(e) = self.lay(core, *n, BTreeMap::from([(Part::X, place(o.x, by.x)), (Part::Y, place(o.y, by.y))])) {
                core.fail(None, &e);
            }
        } else if resp.clicked() && let Some(q) = resp.interact_pointer_pos() {
            let q = (q - at.min) / k;
            if let Some(n) = screens::object_at(screen, lib, q.x as f64, q.y as f64, self.hidden) {
                self.object.only(n);
                self.jump = true;
            }
        }
    }

    // ---- what it does --------------------------------------------------------------------------------------------------------------

    fn save_picture(&self, core: &mut Core) {
        let (Some(screen), Some(lib)) = (self.list.get(self.at).cloned(), self.lib.clone()) else { return };
        let what = Pick { title: tr("Save the picture as").into(), filters: vec![("PNG".into(), vec!["png"])], save: Some(screen.name() + ".png"), ..Pick::default() };
        let (hidden, map) = (self.hidden, self.map());
        core.pick(what, move |app, mut got| {
            let mut to = got.remove(0);
            if to.extension().is_none() {
                to.set_extension("png");
            }
            let path = to.display().to_string();
            app.core.run(line!("save %s", base_name(&to)), move |_| screens::render_with(&screen, &lib, 1.0, hidden, map.as_ref()).write_png(&to), move |app, ()| app.core.say(line!("saved %s", path)));
        });
    }
    /// The game is started to write its menus down, and closed.
    fn capture(&mut self, core: &mut Core) {
        let (game, exe) = (core.game.clone(), core.game.join("speed.exe"));
        if !exe.is_file() {
            return core.hint("There is no speed.exe in this game's folder.");
        }
        let text = tr("The game will start for a few seconds to load its menus, then close by itself. Continue?");
        core.ask(Mark::Info, tr("The port's menus"), text, &["Yes", "No"], move |app, k| if k == 0 {
            let to = std::env::temp_dir().join("hp2mm_fldump.txt");
            let path = to.display().to_string();
            app.core.run("take the port's menus", move |_| {
                let mut c = Command::new(exe);
                c.current_dir(game);
                screens::dump_of(c, &to)
            }, move |app, got| {
                app.core.say(line!("the port's menus: %d screens", got.iter().map(|g| g.1.len()).sum::<usize>()));
                app.core.settings.set("port_dump", path);
                let page = &mut app.screens;
                (page.dump, page.port) = (Some(got), true);
                page.fill(&app.core);
            });
        });
    }
    fn restore(&self, core: &mut Core) {
        let rel = self.rel.clone();
        if rel.is_empty() || !stage::changed(&core.path(&rel)) {
            return core.hint("It is the original already.");
        }
        let text = t!("Put the original %s back?\n\nIt holds: %s. Everything changed in it goes back, on other pages too.", &rel, what_is(&rel));
        core.sure("Restore original", text, move |app| app.core.file_back(vec![rel.clone()], line!("the original %s", rel), "screens", Page::Screens));
    }
}
