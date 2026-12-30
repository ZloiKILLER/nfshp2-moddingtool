//! Pictures in the window: small ones made on other threads, and the chequerboard under what is see-through.

use eframe::egui::{Color32, ColorImage, Context, Rect, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode, Ui, Vec2, pos2, vec2};
use hp2::pic::{Filter, Pic};
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::mpsc::{Receiver, Sender, channel};

pub fn image(p: &Pic) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([p.w, p.h], &p.px)
}
/// Smooth when it is smaller than it is.
pub fn smooth() -> TextureOptions {
    TextureOptions { mipmap_mode: Some(TextureFilter::Linear), ..TextureOptions::LINEAR }
}
/// Its pixels sharp when it is bigger.
pub fn sharp() -> TextureOptions {
    TextureOptions { magnification: TextureFilter::Nearest, ..smooth() }
}
pub const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };
/// See-through parts show over it.
pub fn chequer(ui: &Ui, r: Rect, cell: f32) {
    let id = eframe::egui::Id::unique("chequer");
    let t = ui.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let (a, b) = (Color32::from_rgb(70, 70, 76), Color32::from_rgb(52, 52, 58));
        let o = TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..TextureOptions::NEAREST };
        let t = ui.ctx().load_texture("chequer", ColorImage::new([2, 2], vec![b, a, a, b]), o);
        ui.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    ui.painter().image(t.id(), r, Rect::from_min_size(pos2(0.0, 0.0), r.size() / (cell * 2.0)), Color32::WHITE);
}

type Made = (u64, u64, Option<ColorImage>);
/// Small pictures by a number of their own; the stamp is another when the picture is.
pub struct Thumbs {
    tx: Sender<Made>,
    rx: Receiver<Made>,
    have: FxHashMap<u64, (u64, Option<TextureHandle>)>,
    asked: FxHashSet<(u64, u64)>,
}
impl Default for Thumbs {
    fn default() -> Thumbs {
        let (tx, rx) = channel();
        Thumbs { tx, rx, have: FxHashMap::default(), asked: FxHashSet::default() }
    }
}
impl Thumbs {
    /// The picture fitted into `room` points, or the one before it while the new one is being made. `what` gives the job:
    /// the picture itself, decoded.
    pub fn get<F: FnOnce() -> Option<Pic> + Send + 'static>(&mut self, ctx: &Context, key: u64, stamp: u64, room: Vec2, what: impl FnOnce() -> F) -> Option<TextureHandle> {
        while let Ok((k, s, im)) = self.rx.try_recv() {
            let t = im.map(|im| ctx.load_texture("thumb", im, TextureOptions::LINEAR));
            self.asked.remove(&(k, s));
            self.have.insert(k, (s, t));
        }
        let (tx, ctx_) = (self.tx.clone(), ctx.clone());
        let room = room * ctx.pixels_per_point();
        let had = self.have.get(&key);
        if had.is_none_or(|h| h.0 != stamp) && self.asked.insert((key, stamp)) {
            let make = what();
            rayon::spawn(move || {
                let im = make().map(|p| {
                    let k = (room.x / p.w as f32).min(room.y / p.h as f32).min(1.0);
                    let of = |n: usize| ((n as f32 * k).round() as usize).max(1);
                    image(&if k < 1.0 { p.resized(of(p.w), of(p.h), Filter::Lanczos) } else { p })
                });
                let _ = tx.send((key, stamp, im));
                ctx_.request_repaint();
            });
        }
        had.and_then(|h| h.1.clone())
    }
}
impl Thumbs {
    /// It was made, and there is none.
    pub fn none(&self, key: u64, stamp: u64) -> bool {
        matches!(self.have.get(&key), Some((s, None)) if *s == stamp)
    }
}
/// The size in points of a small picture.
pub fn points(ui: &Ui, t: &TextureHandle) -> Vec2 {
    let [w, h] = t.resolution();
    vec2(w as f32, h as f32) / ui.ctx().pixels_per_point()
}
