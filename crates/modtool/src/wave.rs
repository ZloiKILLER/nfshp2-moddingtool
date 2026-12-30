//! A sound's picture: its waveform, and the original's under it when it was replaced, so that the two can be heard one after
//! the other. A click plays the one clicked from that place on; a line runs along while it plays.

use crate::lang::tr;
use crate::play::{self, Playing};
use crate::t;
use crate::theme::{SMALL, font, p};
use crate::ui;
use eframe::egui::{CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, Role, pos2, vec2};
use hp2::audio::Pcm;
use std::sync::Arc;

const LANE: f32 = 64.0;
/// Room for a lane's name.
const GAP: f32 = 18.0;
const EDGE: f32 = 8.0;

/// The least and the largest of each column of a sound, its channels mixed: -1 to 1.
fn peaks(s: &Pcm, columns: usize) -> Vec<(f32, f32)> {
    let n = s.len();
    if n == 0 {
        return Vec::new();
    }
    let k = 1.0 / (32768.0 * s.ch as f32);
    let edge = |i: usize| (i as u64 * n as u64 / columns as u64) as usize;
    (0..columns).map(|i| {
        let a = edge(i).min(n - 1);
        let b = edge(i + 1).clamp(a + 1, n);
        let (lo, hi) = s.data[a * s.ch..b * s.ch].chunks_exact(s.ch).map(|c| c.iter().map(|x| *x as i32).sum::<i32>())
            .fold((i32::MAX, i32::MIN), |(l, h), x| (l.min(x), h.max(x)));
        (lo as f32 * k, hi as f32 * k)
    }).collect()
}

pub struct Lane {
    name: &'static str,
    pcm: Arc<Pcm>,
    peaks: Vec<(f32, f32)>,
}
impl Lane {
    pub fn new(name: &'static str, pcm: Pcm) -> Lane {
        Lane { name, pcm: Arc::new(pcm), peaks: Vec::new() }
    }
}
#[derive(Default)]
pub struct Wave {
    pub lanes: Vec<Lane>,
    pub note: String,
    playing: Option<(usize, Playing)>,
}
impl Wave {
    pub fn set(&mut self, lanes: Vec<Lane>, note: String) {
        self.halt();
        (self.lanes, self.note) = (lanes, note);
    }
    pub fn halt(&mut self) {
        if let Some((_, p)) = self.playing.take() {
            p.stop();
        }
    }
    pub fn play(&mut self, lane: usize, from: f64) {
        if let Some(l) = self.lanes.get(lane) {
            self.playing = Some((lane, play::play(&l.pcm, from)));
        }
    }
    pub fn height(&self) -> f32 {
        self.lanes.len().max(1) as f32 * (LANE + GAP) + 6.0
    }
    pub fn ui(&mut self, ui: &mut Ui) {
        let p = p();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), self.height()), Sense::click());
        let empty = if self.note.is_empty() { tr("Select a sound to see its waveform") } else { &self.note };
        let names: Vec<String> = self.lanes.iter().map(|l| t!("%s · %.2f s", tr(l.name).to_string(), l.pcm.seconds())).collect();
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, if names.is_empty() { empty.to_string() } else { format!("{}   {}", names.join(" | "), self.note) }));
        ui.painter().rect(r, 4.0, p.field, Stroke::new(1.0, p.border), StrokeKind::Inside);
        let write = |ui: &Ui, y: f32, text: &str, size: f32| {
            let g = ui::cut(ui, text, font(size), r.width() - 2.0 * EDGE, p.muted);
            ui.painter().galley(pos2(r.left() + EDGE, y), g, p.muted);
        };
        if self.lanes.is_empty() {
            return write(ui, r.top() + 11.0, empty, 13.0);
        }
        let longest = self.lanes.iter().map(|l| l.pcm.seconds()).fold(0.0, f64::max).max(1e-6);
        let each = (r.width() - 2.0 * EDGE) as f64 / longest;
        let top = |k: usize| r.top() + k as f32 * (LANE + GAP) + 4.0;
        for (k, l) in self.lanes.iter_mut().enumerate() {
            write(ui, top(k), &if k == 0 { format!("{}   {}", names[k], self.note) } else { names[k].clone() }, SMALL);
            let mid = top(k) + GAP + LANE / 2.0;
            ui.painter().hline(r.x_range().shrink(1.0), mid, Stroke::new(1.0, p.border));
            let columns = ((l.pcm.seconds() * each) as usize).max(1);
            if l.peaks.len() != columns {
                l.peaks = peaks(&l.pcm, columns);
            }
            let colour = if k == 0 { p.accent } else { p.link };
            for (x, (lo, hi)) in l.peaks.iter().enumerate() {
                let (a, b) = (mid - hi * LANE / 2.0, mid - lo * LANE / 2.0);
                let at = Rect::from_min_max(pos2(r.left() + EDGE + x as f32, a), pos2(r.left() + EDGE + x as f32 + 1.0, b.max(a + 1.0)));
                ui.painter().rect_filled(at, 0.0, colour);
            }
        }
        if let Some((k, at)) = self.playing.as_ref().and_then(|(k, p)| Some((*k, p.at()?))) {
            let x = r.left() + EDGE + (at * each) as f32;
            ui.painter().vline(x, top(k) + GAP - 2.0..=top(k) + GAP + LANE + 2.0, Stroke::new(2.0, p.strong));
            ui.ctx().request_repaint_after_secs(0.03);
        } else {
            self.playing = None;
        }
        if let Some(at) = resp.on_hover_cursor(CursorIcon::PointingHand).interact_pointer_pos().filter(|_| ui.input(|i| i.pointer.primary_clicked())) {
            let k = ((at.y - r.top() - 4.0) / (LANE + GAP)).max(0.0) as usize;
            if let Some(l) = self.lanes.get(k) {
                let last = (l.pcm.seconds() - 0.05).max(0.0);
                self.play(k, ((at.x - r.left() - EDGE) as f64 / each).clamp(0.0, last));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_column_shows_all_of_its_samples() {
        let s = Pcm::new(2, 10, vec![32767, 32767, 0, 0, 0, 0, -32768, -32768, 100, -100, 0, 0]);
        let got = peaks(&s, 3);
        assert_eq!(got.len(), 3);
        assert!(got[0].1 > 0.99 && got[0].0 == 0.0 && got[1].0 == -1.0 && got[2] == (0.0, 0.0), "{got:?}");
        assert_eq!(peaks(&s, 12).len(), 12, "more columns than samples");
        assert!(peaks(&Pcm::new(1, 10, vec![]), 5).is_empty());
    }
}
