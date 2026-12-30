//! Help over the window, and what the program is.

use crate::app::{Core, Mark, NAME};
use crate::lang::{self, tr};
use crate::t;
use crate::theme::{BODY, bold, font, p};
use crate::ui::{self, Button};
use eframe::egui::{self, Align, Context, Frame, Key, Layout, Margin, Modifiers, RichText, ScrollArea, Stroke, vec2};

const TITLE: &str = "NFS Hot Pursuit 2";
const AUTHOR: &str = "ZloiKILLER";
const YEAR: &str = "2026";

#[derive(Default)]
pub struct Help {
    pub open: bool,
}
/// A line of capitals is a chapter's name.
fn is_head(line: &str) -> bool {
    !line.starts_with(' ') && line.chars().any(char::is_alphabetic) && line == line.to_uppercase()
}
impl Help {
    pub fn ui(&mut self, ctx: &Context) {
        if !self.open {
            return;
        }
        let shut = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let stays = ui::form(ctx, "help", 760.0, TITLE, |ui| {
            ui::muted(ui, tr("How to use the modding suite"));
            ui.add_space(6.0);
            let high = (ctx.content_rect().height() - 220.0).clamp(160.0, 560.0);
            let frame = Frame::NONE.fill(p().field).stroke(Stroke::new(1.0, p().border)).corner_radius(4).inner_margin(Margin::symmetric(12, 8));
            frame.show(ui, |ui| ScrollArea::vertical().id_salt("help text").auto_shrink([false, false]).max_height(high).min_scrolled_height(high).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.style_mut().interaction.selectable_labels = true;
                for line in lang::now().help.lines() {
                    let inner = line.trim_start();
                    if inner.is_empty() {
                        ui.add_space(8.0);
                    } else if is_head(line) {
                        ui.label(RichText::new(line).font(bold(BODY)).color(p().strong));
                    } else {
                        ui.horizontal(|ui| {
                            ui.add_space(if inner.len() < line.len() { 16.0 } else { 0.0 });
                            ui.add(egui::Label::new(RichText::new(inner).font(font(BODY)).color(p().fg)).wrap());
                        });
                    }
                }
            }));
            ui.add_space(12.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| {
                if Button::new(tr("OK")).accent().font(font(BODY), vec2(18.0, 5.0)).show(ui).clicked() {
                    self.open = false;
                }
            });
        });
        self.open &= stays && !shut;
    }
}
/// What it grew from, and the others' libraries inside. The same in every language.
const CREDITS: &str = "Based first of all on NFSHP2-ModSuite by TechX1320 (MIT).\nInside: libsndfile and FFmpeg (LGPL 2.1), egui, image and other Rust libraries (MIT / Apache 2.0). The full list: LICENSES.md.";

/// The name, the version, who made it and when.
pub fn about(core: &mut Core) {
    let made = t!("Version %s\nMade by %s, %s", crate::VERSION, AUTHOR, YEAR);
    core.tell_box(Mark::Info, &t!("About - %s", NAME), format!("{TITLE}\n{NAME}\n\n{made}\n\n{CREDITS}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_version_is_the_programs() {
        assert_eq!(format!("{}.0", crate::VERSION), env!("CARGO_PKG_VERSION"));
    }
    /// Every language has the same lines, and none of the old program's names.
    #[test]
    fn the_helps_have_the_same_lines() {
        // a chapter, an empty line, one moved to the right or a plain one
        let kinds = |s: &str| s.lines().map(|l| (is_head(l), l.is_empty(), l.len() - l.trim_start().len())).collect::<Vec<_>>();
        let en = kinds(lang::LANGS[0].help);
        assert_eq!(en.iter().filter(|k| k.0).count(), 13);
        for l in &lang::LANGS {
            let (own, n) = (kinds(l.help), en.len());
            assert_eq!(own.len(), n, "{}", l.code);
            assert_eq!(own.iter().zip(&en).position(|(a, b)| a != b), None, "{}: the line of the help counted from 0", l.code);
            for old in ["ModManager", "Modding suite", ".py"] {
                assert!(!l.help.contains(old), "{}: {old}", l.code);
            }
        }
    }
}
