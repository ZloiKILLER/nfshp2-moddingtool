//! Settings: over the window, at once in force.

use crate::app::{Core, Go, Page, window_sizes};
use crate::lang::{self, tr};
use crate::theme::{ACCENTS, MODES, SMALL, p};
use crate::ui::{self, Button};
use crate::{outside, rooms, t, win};
use hp2::limits::Mode;
use eframe::egui::{Align, Context, CursorIcon, Layout, RichText, Sense, Stroke, Ui, Vec2, ViewportCommand, WidgetInfo, Role, vec2};

#[derive(Default)]
pub struct Prefs {
    pub open: bool,
}
const SCALES: [(i32, &str); 5] = [(100, "100%"), (110, "110%"), (125, "125%"), (150, "150%"), (175, "175%")];

impl Prefs {
    pub fn ui(&mut self, core: &mut Core, ctx: &Context) {
        if !self.open {
            return;
        }
        let stays = ui::form(ctx, "settings", 720.0, tr("Settings"), |ui| {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(350.0, 0.0), Layout::top_down(Align::Min), |ui| look(core, ui));
                ui.allocate_ui_with_layout(vec2(350.0, 0.0), Layout::top_down(Align::Min), |ui| work(core, ui));
            });
            ui.add_space(16.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                if ui::small(ui, "Close") {
                    self.open = false;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| if Button::new(tr("All files of the game…")).enabled(core.ready).show(ui).clicked() {
                    core.go(Go::To(Page::Files));
                    self.open = false;
                });
            });
        });
        self.open &= stays;
    }
}
/// How wide the list of languages is.
const LIST: f32 = 200.0;
fn gap(ui: &mut Ui) {
    ui.add_space(8.0);
}
fn look(core: &mut Core, ui: &mut Ui) {
    let p = p();
    ui::head(ui, "THEME");
    let mut mode = MODES.iter().find(|m| m.0 == core.settings.text("theme")).unwrap_or(&MODES[0]).0;
    if ui::choice(ui, &mut mode, &MODES, false) {
        core.settings.set("theme", mode);
        core.paint();
    }
    gap(ui);
    ui::head(ui, "ACCENT COLOUR");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        for (key, name, colour, _) in ACCENTS {
            let on = colour == p.accent;
            ui.vertical(|ui| {
                ui.set_width(50.0);
                let (r, resp) = ui.allocate_exact_size(vec2(50.0, 32.0), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, tr(name)));
                ui.painter().circle_filled(r.center(), 11.0, colour);
                if on || resp.hovered() {
                    ui.painter().circle_stroke(r.center(), 15.0, Stroke::new(2.0, if on { p.strong } else { p.border }));
                }
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    core.settings.set("accent", key);
                    core.paint();
                }
                ui.vertical_centered(|ui| ui.add(eframe::egui::Label::new(RichText::new(tr(name)).size(SMALL - 1.0).color(p.muted)).extend()));
            });
        }
    });
    gap(ui);
    ui::head(ui, "UI SCALE");
    let mut k = (core.scale() * 100.0).round() as i32;
    if ui::choice(ui, &mut k, &SCALES, false) {
        core.settings.set("ui_scale", k as f64 / 100.0);
        core.ctx.set_zoom_factor(core.scale());
        // (at the next frame, when the window counts in the new scale)
        core.tell.call(|app| {
            let k = app.core.scale();
            let [_, least] = window_sizes(win::screen(), k);
            app.core.ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(Vec2::from(least) / k));
        });
    }
    gap(ui);
    ui::head(ui, "LANGUAGE");
    let chosen = lang::LANGS.iter().position(|l| l.code == core.settings.text("lang"));
    let mut at = chosen.map_or(0, |k| k + 1);
    let names: Vec<String> = [tr("As in Windows")].into_iter().chain(lang::LANGS.iter().map(|l| l.name)).map(String::from).collect();
    ui.scope(|ui| {
        ui.set_max_width(LIST);
        if ui::combo(ui, "language", &mut at, &names) {
            let code = at.checked_sub(1).map_or("", |k| lang::LANGS[k].code);
            core.settings.set("lang", code);
            lang::set(code);
        }
    });
}
fn work(core: &mut Core, ui: &mut Ui) {
    ui::head(ui, "GRAPHICS");
    let mut g = if core.advanced() { "advanced" } else { "basic" };
    if ui::choice(ui, &mut g, &[("basic", "Basic"), ("advanced", "Advanced")], false) {
        core.settings.set("graphics", g);
    }
    ui::muted(ui, tr(if g == "advanced" {
        "Previews draw as the game does: its lighting, materials and reflections."
    } else {
        "Previews use simple lighting."
    }));
    gap(ui);
    ui::head(ui, "MODE");
    let mut mode = rooms::mode(core);
    ui.horizontal(|ui| {
        if ui::choice(ui, &mut mode, &[(Mode::Ps2, "PS2"), (Mode::Port, "PC port")], false) {
            rooms::set_mode(core, mode);
        }
        ui.add_space(4.0);
        if Button::new(tr("Check now")).enabled(core.ready).show(ui).clicked() {
            core.tell.call(rooms::check_all);
        }
    });
    ui::muted(ui, tr(if mode == Mode::Ps2 {
        "Warns when the game's files pass the PS2's memory: picture sizes, sound memory, the jukebox, the cars' memory in a race."
    } else {
        "The game has 128 MB of memory (port 0.20 and later), pictures go up to 2048 a side, the jukebox takes any number of tracks. Larger pictures of the menus and the HUD go into data\\replace: the port draws them sharper."
    }));
    gap(ui);
    ui::head(ui, "IMAGE EDITOR");
    let exe = core.settings.text("image_editor").to_string();
    ui.horizontal(|ui| {
        if ui::small(ui, "Choose…") {
            outside::choose_editor(core, |_| {});
        }
        if Button::new(tr("As in Windows")).enabled(!exe.is_empty()).show(ui).clicked() {
            core.settings.set("image_editor", "");
        }
    });
    ui::muted(ui, if exe.is_empty() {
        tr("Edit in an image editor opens the program Windows edits PNGs with.").into()
    } else {
        t!("Edit in an image editor opens %s.", hp2::history::base_name(exe.as_ref()))
    });
}
