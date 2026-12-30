//! One picture big, in a window of its own: the wheel zooms, a drag moves it, and beside it or instead of it the original's.

use crate::lang::tr;
use crate::t;
use crate::theme::{BODY, bold, p};
use crate::thumbs::{self, WHOLE};
use crate::ui;
use eframe::egui::{Align2, Color32, Context, Id, Key, Modifiers, Rect, Sense, Stroke, TextureHandle, Ui, Vec2, pos2, vec2};
use hp2::pic::Pic;

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Now,
    Was,
    Both,
}
pub struct Zoom {
    name: String,
    now: Pic,
    was: Option<Pic>,
    which: Which,
    /// What is see-through is shown so.
    clear: bool,
    zoom: f32,
    off: Vec2,
    /// By [now or was][see-through or not].
    made: [[Option<TextureHandle>; 2]; 2],
}
impl Zoom {
    pub fn new(name: &str, now: Pic, was: Option<Pic>) -> Zoom {
        let zoom = (900.0 / now.w as f32).min(640.0 / now.h as f32).floor().clamp(1.0, 8.0);
        Zoom { name: name.into(), now, was, which: Which::Now, clear: true, zoom, off: Vec2::ZERO, made: Default::default() }
    }
    /// False: it was closed.
    pub fn show(&mut self, ctx: &Context, id: Id) -> bool {
        let title = format!("{} — {} x {}", self.name, self.now.w, self.now.h);
        let size = vec2((self.now.w as f32 * self.zoom + 40.0).clamp(560.0, 1400.0), (self.now.h as f32 * self.zoom + 110.0).clamp(360.0, 900.0));
        // (its first size: later the wheel does not change the window's)
        let size = ctx.data_mut(|d| *d.get_temp_mut_or(id, size));
        let open = ui::window(ctx, id, &title, size, |ui| self.ui(ui));
        if !open {
            ctx.data_mut(|d| d.remove::<Vec2>(id));
        }
        open
    }
    fn ui(&mut self, ui: &mut Ui) {
        let typed = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if typed(Key::A) {
            self.clear = !self.clear;
        }
        if typed(Key::Space) && self.was.is_some() {
            self.which = if self.which == Which::Now { Which::Was } else { Which::Now };
        }
        ui.horizontal(|ui| {
            if self.was.is_some() {
                ui::choice(ui, &mut self.which, &[(Which::Now, "Current"), (Which::Was, "Original"), (Which::Both, "Side by side")], false);
                ui.label(eframe::egui::RichText::new(tr("Space: switch")).color(p().muted));
            }
            ui::check(ui, &mut self.clear, "Show transparency (A)");
        });
        ui::from_below(ui, |ui| {
            ui.horizontal(|ui| {
                let mut size = format!("{} x {}", self.now.w, self.now.h);
                if let Some(w) = self.was.as_ref().filter(|w| (w.w, w.h) != (self.now.w, self.now.h)) {
                    size += &t!(" · original %d x %d", w.w, w.h);
                }
                ui::muted(ui, format!("{size} · {}%      {}", self.zoom * 100.0, tr("Wheel: zoom   Drag: pan")));
            });
            self.canvas(ui);
        });
    }
    fn canvas(&mut self, ui: &mut Ui) {
        let (r, resp) = ui.allocate_exact_size(ui.available_size().max(vec2(60.0, 60.0)), Sense::drag());
        self.off += resp.drag_delta();
        if resp.contains_pointer() {
            let n = crate::view::wheel(ui);
            if n != 0.0 {
                self.zoom = if n > 0.0 { self.zoom * 2.0 } else { self.zoom / 2.0 }.clamp(0.25, 32.0);
            }
        }
        ui.painter().rect_filled(r, 0.0, Color32::from_rgb(0x1e, 0x1f, 0x23));
        // the original's at the size of the one now, whatever its own
        let was = self.was.as_ref().map_or(self.zoom, |w| self.zoom * self.now.w as f32 / w.w as f32);
        match self.which {
            Which::Both => {
                let mid = r.center().x;
                self.one(ui, false, Rect::from_min_max(r.min, pos2(mid - 1.0, r.bottom())), self.zoom, Some("current"));
                self.one(ui, true, Rect::from_min_max(pos2(mid + 1.0, r.top()), r.max), was, Some("original"));
                ui.painter().vline(mid, r.y_range(), Stroke::new(1.0, Color32::from_gray(0x88)));
            }
            Which::Was => self.one(ui, true, r, was, None),
            Which::Now => self.one(ui, false, r, self.zoom, None),
        }
    }
    fn one(&mut self, ui: &mut Ui, was: bool, r: Rect, zoom: f32, name: Option<&'static str>) {
        let pic = if was { self.was.as_ref().unwrap() } else { &self.now };
        let size = vec2(pic.w as f32, pic.h as f32) * zoom;
        let t = self.made[was as usize][self.clear as usize].get_or_insert_with(|| {
            let im = if self.clear { thumbs::image(pic) } else { thumbs::image(&pic.map(|[r, g, b, _]| [r, g, b, 255])) };
            ui.ctx().load_texture("zoom", im, thumbs::sharp())
        });
        let at = Rect::from_center_size(r.center() + self.off, size);
        let ui = &mut ui.new_child(eframe::egui::UiBuilder::new().max_rect(r));
        ui.set_clip_rect(r.intersect(ui.clip_rect()));
        if self.clear {
            thumbs::chequer(ui, at, 8.0);
        }
        ui.painter().image(t.id(), at, WHOLE, Color32::WHITE);
        if let Some(n) = name {
            ui.painter().text(r.min + vec2(10.0, 8.0), Align2::LEFT_TOP, tr(n), bold(BODY), Color32::WHITE);
        }
    }
}
