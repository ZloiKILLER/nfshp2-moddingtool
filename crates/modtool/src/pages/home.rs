//! The first page: the game, and what can be done with it. Without a game: how to give the program one.

use super::cars::Tab;
use super::{disc, mods};
use crate::app::{Core, Go, Page};
use crate::lang::tr;
use crate::t;
use crate::theme::{BODY, bold, font, icon, p};
use crate::ui::{self, Button};
use eframe::egui::{Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, Role, pos2, vec2};

fn tasks() -> [(&'static str, &'static str, &'static str, Go); 6] {
    let car = |t| Go::Car(None, Some(t));
    [("\u{e790}", "Repaint a car", "Its skins, as pictures for any image editor", car(Tab::Skins)),
     ("\u{e7f8}", "Replace a model", "A car's shape from Blender or any 3D program", car(Tab::Model)),
     ("\u{e9f5}", "Speed and handling", "Power, grip, brakes, gears, top speed", car(Tab::Physics)),
     ("\u{e8d6}", "Add music", "Your own tracks in the jukebox", Go::To(Page::Music)),
     ("\u{e896}", "Install a mod", "A .hp2mod file; it can be taken out again", Go::To(Page::Mods)),
     ("\u{e74e}", "Make your own mod", "Your changes as one file to share", Go::To(Page::Mods))]
}

pub fn ui(core: &mut Core, ui: &mut Ui) {
    if core.ready { with_game(core, ui) } else { without(core, ui) }
}
fn with_game(core: &mut Core, ui: &mut Ui) {
    ui.add_space(14.0);
    ui::big(ui, tr("What would you like to change?"));
    ui::muted(ui, t!("The game: %s", core.game.display().to_string()));
    ui.add_space(12.0);
    let (gap, room) = (12.0, ui.available_width());
    let cols = ((room + gap) / (190.0 + gap)).floor().clamp(1.0, 3.0);
    let w = ((room - gap * (cols - 1.0)) / cols).min(260.0);
    for row in tasks().chunks(cols as usize) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (glyph, title, text, go) in row {
                if tile(ui, w, glyph, tr(title), tr(text)) {
                    core.go(go.clone());
                    if *title == "Install a mod" {
                        mods::pick(core);
                    }
                }
            }
        });
        ui.add_space(gap - 4.0);
    }
    ui.add_space(6.0);
    ui::muted(ui, tr("Changes wait at the bottom of the window until you press Save to game. The original files are always kept, so anything can be put back."));
}
fn tile(ui: &mut Ui, w: f32, glyph: &str, title: &str, text: &str) -> bool {
    let p = p();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 112.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
    let over = resp.hovered();
    let line = if over || resp.has_focus() { p.accent } else { p.border };
    ui.painter().rect(r, CornerRadius::same(6), if over { p.active } else { p.panel }, Stroke::new(1.0, line), StrokeKind::Inside);
    let inner = r.shrink2(vec2(16.0, 13.0));
    let paint = ui.painter().with_clip_rect(r);
    paint.text(inner.min, eframe::egui::Align2::LEFT_TOP, glyph, icon(21.0), p.accent);
    let g = paint.layout(title.into(), bold(14.0), p.strong, inner.width());
    let y = inner.top() + 29.0;
    let below = y + g.size().y + 2.0;
    paint.galley(pos2(inner.left(), y), g, Color32::WHITE);
    let g = paint.layout(text.into(), font(BODY), p.muted, inner.width());
    paint.galley(Rect::from_min_size(pos2(inner.left(), below), g.size()).min, g, Color32::WHITE);
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
fn without(core: &mut Core, ui: &mut Ui) {
    ui.add_space(14.0);
    ui::big(ui, tr("Which game do you want to change?"));
    let gone = core.missing.clone();
    ui::muted(ui, if gone.is_empty() { tr("No game is open yet.").into() } else { t!("There is no game in %s any more.", gone) });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if Button::new(tr("Choose the game's folder…")).accent().show(ui).clicked() {
            core.browse_game();
        }
        if ui::small(ui, "Open a disc image (.iso)…") {
            disc::pick(core);
        }
    });
    ui.add_space(12.0);
    ui::muted(ui, tr("The folder is the PC port's, the one with speed.exe. A disc image of the PS2 game of any region is unpacked once into a folder beside it."));
}
