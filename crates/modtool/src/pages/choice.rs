//! A colour chosen in a palette: what is dragged there is seen on the picture at once, and is laid as an edit when the mouse is let go.

use super::colours::square;
use eframe::egui::color_picker::{Alpha, color_picker_hsva_2d};
use eframe::egui::ecolor::Hsva;
use eframe::egui::{Popup, PopupCloseBehavior, Ui, Vec2};
use hp2::hudmap;
use hp2::mapcolour::{Colours, Part};

pub type Rgba = [u8; 4];

/// Whose colour it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// An object's: its screen and its place on it.
    Object(usize, usize),
    Road,
    Ground,
    Mark(usize),
}
/// An object's colour in the game's files, where 80 is a picture as it is, as it is seen on white; and back.
pub fn seen(c: Rgba) -> Rgba {
    c.map(|v| (v as u32 * 255 + 64).div_euclid(128).min(255) as u8)
}
pub fn unseen(c: Rgba) -> Rgba {
    c.map(|v| ((v as u32 * 128 + 127) / 255) as u8)
}
impl What {
    /// A colour as it comes back from the game's files.
    fn kept(self, c: Rgba) -> Rgba {
        match self {
            What::Object(..) => seen(unseen(c)),
            What::Ground => hp2::tex::twice(hp2::tex::gs_alpha(c)),
            What::Road | What::Mark(_) => [c[0], c[1], c[2], 255],
        }
    }
    /// The minimap's colours with this one of them another.
    pub fn part(self, c: Rgba, of: &Colours) -> Option<Part> {
        let rgb = [c[0], c[1], c[2]];
        match self {
            What::Object(..) => None,
            What::Road => Some(Part::Road(rgb)),
            What::Ground => Some(Part::Ground(c)),
            What::Mark(k) => {
                let mut m = of.marks;
                m[k] = rgb;
                Some(Part::Marks(m))
            }
        }
    }
    /// The mark is on the map only in Be The Cop; none: on every one, or it is no mark.
    pub fn of_the_police(self) -> Option<bool> {
        if let What::Mark(k) = self { hudmap::of_the_police(k) } else { None }
    }
}

#[derive(Default)]
pub struct Choice {
    /// What the palette says to the last bit: a colour made black keeps its hue there.
    picked: Option<(What, Hsva)>,
    draft: Option<(What, Rgba)>,
    laid: Option<(u64, What, Rgba)>,
}
impl Choice {
    /// The colour as it is being chosen, or as it is.
    pub fn of(&self, what: What, now: Rgba) -> Rgba {
        self.draft.filter(|d| d.0 == what).map_or(now, |d| what.kept(d.1))
    }
    pub fn draft(&self) -> Option<(What, Rgba)> {
        self.draft.map(|(w, c)| (w, w.kept(c)))
    }
    /// A square of the colour that opens the palette. True: it was changed there.
    pub fn square(&mut self, ui: &mut Ui, size: Vec2, what: What, now: Rgba, name: &str) -> bool {
        let is = self.of(what, now);
        let clear = matches!(what, What::Object(..) | What::Ground);
        let r = square(ui, size, [is[0], is[1], is[2]], false, name);
        let mut changed = false;
        Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.spacing_mut().slider_width = 230.0;
            let last = self.picked.filter(|p| p.0 == what && what.kept(p.1.to_srgba_unmultiplied()) == is);
            let mut c = last.map_or_else(|| Hsva::from_srgba_unmultiplied(is), |p| p.1);
            if color_picker_hsva_2d(ui, &mut c, if clear { Alpha::OnlyBlend } else { Alpha::Opaque }) {
                self.picked = Some((what, c));
                self.draft = Some((what, c.to_srgba_unmultiplied()));
                changed = true;
            }
        });
        changed
    }
    /// The choice to be laid now: once the mouse is let go, and when it is not the colour there is already.
    pub fn ready(&mut self, ui: &Ui, turn: u64, now: impl Fn(What) -> Option<Rgba>) -> Option<(What, Rgba)> {
        let (what, c) = self.draft.filter(|_| !ui.input(|i| i.pointer.any_down()))?;
        // (it was laid, and nothing came of it: the reason was said)
        if now(what).is_none_or(|is| is == what.kept(c)) || self.laid == Some((turn, what, c)) {
            (self.draft, self.laid) = (None, None);
            return None;
        }
        self.laid = Some((turn, what, c));
        Some((what, c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_colour_comes_back_as_it_was_seen() {
        assert_eq!((seen([0x80, 0x40, 0, 0x80]), seen([0xff, 0x90, 0x7f, 1])), ([255, 128, 0, 255], [255, 255, 253, 2]));
        for v in 0..=255 {
            let c = What::Object(0, 0).kept([v; 4]);
            assert!(c[0].abs_diff(v) <= 1 && What::Object(0, 0).kept(c) == c, "{v} {c:?}");
            assert_eq!(unseen(seen([v.min(128); 4])), [v.min(128); 4]);
            let g = What::Ground.kept([v; 4]);
            assert!(g[..3] == [v; 3] && g[3].abs_diff(v) <= 1 && What::Ground.kept(g) == g);
        }
    }
}
