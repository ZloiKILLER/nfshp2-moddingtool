//! Round the pages: the side menu, the head with the section's pages and the filter, the bar of what is not saved, the status
//! line with the log, and the questions.

use crate::app::{App, Go, Light, Mark, Page, SECTIONS};
use crate::lang::{say, tr};
use crate::t;
use crate::theme::{BODY, SMALL, bold, font, icon, p};
use crate::ui::{self, Button, Kind};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Key, Layout, Margin, Panel, Rect, RichText, ScrollArea,
                   Sense, Ui, WidgetInfo, Role, pos2, vec2};

const NARROW: f32 = 46.0;
const WIDE: std::ops::RangeInclusive<f32> = 178.0..=340.0;

/// A line of the side menu: its icon, and its name while the menu is open.
fn nav(ui: &mut Ui, icon_: &str, name: &str, on: bool, folded: bool, count: usize) -> egui::Response {
    let p = p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    let over = resp.hovered();
    if on || over {
        ui.painter().rect_filled(r, CornerRadius::same(4), if on { p.navon } else { p.hover });
    }
    if on {
        ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), r.top() + 7.0), vec2(3.0, 18.0)), 2.0, p.accent);
    }
    let fg = if on || over { p.strong } else { p.muted };
    let at = pos2(r.left() + 19.0, r.center().y);
    ui.painter().text(at, Align2::CENTER_CENTER, icon_, icon(16.0), fg);
    if !folded {
        let fg = if on || over { p.strong } else { p.fg };
        let g = ui::cut(ui, name, font(13.0), r.width() - 44.0, fg);
        ui.painter().galley(pos2(r.left() + 38.0, r.center().y - g.size().y / 2.0), g, fg);
    }
    if count > 0 {
        let g = ui.painter().layout_no_wrap(count.to_string(), bold(9.0), p.accentfg);
        let b = Rect::from_center_size(at + vec2(9.0, -8.0), vec2(g.size().x.max(6.0) + 7.0, 13.0));
        ui.painter().rect_filled(b, 6.5, p.accent);
        ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(g.size(), b).min, g, p.accentfg);
    }
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if folded { resp.on_hover_text(name) } else { resp }
}
fn glyph(ui: &mut Ui, icon_: &str, tip: &'static str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr(tip)));
    if resp.hovered() {
        ui.painter().rect_filled(r, 4.0, p().navon);
    }
    ui.painter().text(r.center(), Align2::CENTER_CENTER, icon_, icon(15.0), if resp.hovered() { p().strong } else { p().muted });
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tr(tip)).clicked()
}

pub fn side_menu(app: &mut App, ui: &mut Ui) {
    let core = &mut app.core;
    let p = p();
    let folded = core.folded();
    let wide = core.settings.number("side_width", 190.0) as f32;
    let frame = Frame::NONE.fill(p.side).inner_margin(Margin::symmetric(5, 7));
    let panel = Panel::left(Id::unique(("side", folded))).frame(frame).show_separator_line(false);
    let panel = if folded { panel.exact_size(NARROW).resizable(false) } else { panel.default_size(wide).size_range(WIDE).resizable(true) };
    let r = panel.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if glyph(ui, "\u{e700}", if folded { "Expand menu (Ctrl+B)" } else { "Collapse menu (Ctrl+B)" }) {
            core.fold();
        }
        ui.add_space(8.0);
        let now = core.page.section().map(|s| s.name);
        let unsaved = core.stage.edits().len();
        for s in &SECTIONS {
            let n = if s.name == "Changes & mods" { unsaved } else { 0 };
            if nav(ui, s.icon, tr(s.name), now == Some(s.name), folded, n).clicked() {
                core.go(Go::Section(s.name));
            }
        }
        ui::from_below(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let glyphs = |ui: &mut Ui| {
                if glyph(ui, "\u{e713}", "Settings") {
                    app.prefs.open = true;
                }
                if glyph(ui, "\u{e897}", "Help") {
                    app.help.open = true;
                }
                if glyph(ui, "\u{e946}", "About") {
                    crate::help::about(core);
                }
            };
            if folded { ui.vertical(glyphs) } else { ui.horizontal(glyphs) };
            if folded {
                return;
            }
            ui.horizontal(|ui| {
                let pad = vec2(8.0, 3.5);
                if Button::new(tr("Change…")).font(font(BODY), pad).show(ui).clicked() {
                    core.browse_game();
                }
                if Button::new(tr("Reload")).font(font(BODY), pad).show(ui).clicked() {
                    core.tell.call(App::load_game);
                }
            });
            let path = if core.ready { core.game.display().to_string() } else { tr("(none)").into() };
            let short = ui::cut_left(ui, &path, font(BODY), ui.available_width() - 14.0);
            let row = |ui: &mut Ui, t: RichText| ui.horizontal(|ui| { ui.add_space(6.0); ui.label(t) }).inner;
            row(ui, RichText::new(short).color(p.fg)).on_hover_text(path);
            row(ui, RichText::new(tr("Game")).color(p.muted));
            ui.add_space(4.0);
            ui::separator(ui);
        });
    });
    let now = r.response.rect.width();
    if !folded && (now - wide).abs() > 0.5 && !ui.input(|i| i.pointer.any_down()) {
        core.settings.set("side_width", now.round() as f64);
    }
}

pub fn head(app: &mut App, ui: &mut Ui) {
    let (item, changed) = match app.core.page {
        _ if !app.core.ready => Default::default(),
        Page::Cars => app.cars.head(&mut app.core),
        Page::Donor => app.donor.head(&mut app.core),
        Page::Tracks => app.tracks.head(&mut app.core),
        Page::Pictures => app.pictures.head(&mut app.core),
        Page::Texts => app.texts.head(&mut app.core),
        Page::Models => app.things.head(&mut app.core),
        Page::Screens => app.screens.head(&mut app.core),
        Page::Music => app.music.head(&mut app.core),
        Page::Sounds => app.sounds.head(&mut app.core),
        Page::Movies => app.movies.head(&mut app.core),
        Page::Changes => app.changes.head(&mut app.core),
        _ => Default::default(),
    };
    let core = &mut app.core;
    let page = core.page;
    let section = page.section();
    let filtered = core.ready && matches!(page, Page::Cars | Page::Donor | Page::Tracks | Page::Pictures | Page::Texts | Page::Models | Page::Music | Page::Sounds | Page::Movies | Page::Changes | Page::Files);
    let (p, mut search) = (p(), false);
    Panel::top("head").frame(Frame::NONE.fill(p.bg).inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 0 })).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            ui.set_min_height(27.0);
            let name = section.map_or(tr("All files"), |s| tr(s.name));
            let whole = if item.is_empty() { name.to_string() } else { format!("{name}  ·  {item}") };
            ui.label(RichText::new(whole).font(bold(17.0)).color(p.strong));
            if let Some(c) = changed {
                ui.add_space(4.0);
                ui::chip(ui, tr(if c { "changed" } else { "original" }), c);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                search = ui::with_glyph(ui, "\u{e721}", tr("Search"), "Ctrl+K");
                if !filtered {
                    return;
                }
                ui.add_space(8.0);
                // in a narrow window the field says itself what it is
                let tight = ui.available_width() < 330.0;
                if !tight {
                    ui.label(RichText::new("Ctrl+F").color(p.muted));
                }
                let text = core.filters.entry(page).or_default();
                let field = egui::TextEdit::singleline(text).id(Id::unique("filter")).margin(Margin::symmetric(6, 4))
                    .desired_width((ui.available_width() - 20.0).clamp(40.0, 210.0)).hint_text(if tight { tr("Filter") } else { "" });
                let r = ui.add(field);
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                    text.clear();
                }
                if !tight {
                    ui.label(RichText::new(tr("Filter")).color(p.muted));
                }
            });
        });
        let count = |core: &mut crate::app::Core, q: Page| match q {
            Page::Changes if core.ready => core.history().changed.len(),
            Page::Mods if core.ready => core.history().mods.len(),
            _ => 0,
        };
        let pages: Vec<(&str, bool, usize)> = section.map_or(Vec::new(), |s| s.pages.iter().map(|(q, n)| (tr(n), *q == page, count(core, *q))).collect());
        if pages.len() > 1 {
            if let Some(i) = ui::counted_tabs(ui, &pages) {
                core.go(Go::To(section.unwrap().pages[i].0));
            }
        } else {
            ui.add_space(3.0);
        }
    });
    if search {
        crate::search::open(app);
    }
}

/// From the bottom: the status line, what is not saved, how full the PS2's rooms are, the log.
pub fn bottom(app: &mut App, ui: &mut Ui) {
    let core = &mut app.core;
    let p = p();
    let open = core.settings.flag("log_open", false);
    let frame = Frame::NONE.fill(p.side).inner_margin(Margin { left: 14, right: 8, top: 3, bottom: 3 });
    Panel::bottom("status").frame(frame).show_separator_line(false).show(ui, |ui| ui.horizontal(|ui| {
        ui.set_min_height(22.0);
        let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, match core.light { Light::Ok => p.ok, Light::Busy => p.busy, Light::Error => p.err });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if Button::new(tr(if open { "Log ▾" } else { "Log ▴" })).kind(Kind::Side).font(font(BODY), vec2(8.0, 2.5)).show(ui).clicked() {
                core.settings.set("log_open", !open);
            }
            if let Some(j) = &core.job {
                let secs = j.since.elapsed().as_secs();
                let bar = vec2(150.0, 6.0);
                let (r, _) = ui.allocate_exact_size(bar, Sense::hover());
                ui.painter().rect_filled(r, 3.0, p.border);
                let (from, to) = match j.done {
                    Some(d) if d.n > 0 => (0.0, d.k.min(d.n) as f32 / d.n as f32),
                    _ => {
                        let a = ((j.since.elapsed().as_secs_f32() * 0.7) % 1.3) - 0.3;
                        (a.max(0.0), (a + 0.3).min(1.0))
                    }
                };
                let at = |k: f32| r.left() + r.width() * k;
                ui.painter().rect_filled(Rect::from_x_y_ranges(at(from)..=at(to), r.y_range()), 3.0, p.accent);
                ui.ctx().request_repaint_after_secs(0.04);
                let mut name = say(&j.what);
                if name.chars().count() > 48 {
                    name = name.chars().take(47).chain(['…']).collect();
                }
                let part = j.done.map(|d| if d.percent { format!(" · {} %", d.k) } else { t!(" · %d of %d", d.k, d.n) }).unwrap_or_default();
                ui.label(RichText::new(t!("%s%s · %d s", name, part, secs)).color(p.muted));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let g = ui::cut(ui, &core.status, font(BODY), ui.available_width() - 6.0, p.muted);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), g.size().y), Sense::click());
                resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &core.status));
                ui.painter().galley(r.min, g, p.muted);
                if resp.clicked() {
                    core.settings.set("log_open", !open);
                }
            });
        });
    }));
    let edits = core.stage.edits();
    if !edits.is_empty() {
        let frame = Frame::NONE.fill(p.warnbg).inner_margin(Margin { left: 14, right: 10, top: 6, bottom: 6 });
        Panel::bottom("unsaved").frame(frame).show_separator_line(false).show(ui, |ui| ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Not saved:")).font(bold(BODY)).color(p.warnfg));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let free = !core.busy();
                if Button::new(tr("Save to game")).accent().enabled(free).show(ui).clicked() {
                    core.save_game(None);
                }
                if Button::new(tr("Discard changes")).enabled(free).show(ui).clicked() {
                    core.discard();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // as many of the names as there is room for, and how many more
                    let names: Vec<String> = edits.iter().rev().map(|e| say(&e.label)).collect();
                    let room = ui.available_width() - 8.0;
                    let n = names.len();
                    let fits = |s: &String| ui.painter().layout_no_wrap(s.clone(), font(BODY), p.warnfg).size().x <= room;
                    let some = (1..=n).rev().map(|k| names[..k].join(", ") + &if k < n { t!(" and %d more", n - k) } else { String::new() }).find(fits);
                    let r = ui.add(egui::Label::new(RichText::new(some.unwrap_or_else(|| t!("%d changes", n))).color(p.warnfg)).truncate().sense(Sense::click()));
                    if r.on_hover_text(names.join("\n")).clicked() {
                        core.go(Go::To(Page::Changes));
                    }
                });
            });
        }));
    }
    crate::rooms::strips(app, ui);
    let core = &mut app.core;
    if open {
        let frame = Frame::NONE.fill(p.field).inner_margin(Margin::symmetric(12, 6));
        Panel::bottom("log").frame(frame).default_size(150.0).size_range(60.0..=500.0).resizable(true).show(ui, |ui| {
            let high = ui.text_style_height(&egui::TextStyle::Monospace);
            ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show_rows(ui, high, core.log.len(), |ui, rows| {
                ui.style_mut().interaction.selectable_labels = true;
                for l in &core.log[rows] {
                    ui.add(egui::Label::new(RichText::new(l).monospace().size(SMALL).color(p.fg)).extend());
                }
            });
        });
    }
}

/// The first of the questions, over everything.
pub fn questions(app: &mut App, ctx: &egui::Context) {
    let Some(a) = app.core.asks.front() else { return };
    let p = p();
    let mut hit = None;
    let frame = Frame::NONE.fill(p.panel).stroke(egui::Stroke::new(1.0, p.border)).corner_radius(8).inner_margin(Margin::same(20));
    let m = egui::Modal::new(Id::unique("question")).frame(frame).backdrop_color(Color32::from_black_alpha(110)).show(ctx, |ui| {
        ui.set_width(430.0);
        ui.horizontal(|ui| {
            let (g, c) = match a.mark { Mark::Info => ("\u{e946}", p.link), Mark::Warn => ("\u{e7ba}", p.warnfg), Mark::Error => ("\u{ea39}", p.err) };
            ui.label(RichText::new(g).font(icon(20.0)).color(c));
            ui.label(RichText::new(&a.title).font(bold(16.0)).color(p.strong));
        });
        ui.add_space(8.0);
        let most = (ctx.content_rect().height() - 220.0).max(120.0);
        ScrollArea::vertical().max_height(most).auto_shrink([false, true]).show(ui, |ui| {
            ui.style_mut().interaction.selectable_labels = true;
            ui.add(egui::Label::new(RichText::new(&a.text).color(p.fg)).wrap());
        });
        ui.add_space(14.0);
        // (a height of its own: the box before may have been taller, and this one would keep its room)
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), |ui| for (i, b) in a.buttons.iter().enumerate().rev() {
            let w = Button::new(tr(b)).kind(if i == 0 { Kind::Accent } else { Kind::Plain });
            if w.font(font(BODY), vec2(18.0, 5.0)).show(ui).clicked() {
                hit = Some(i);
            }
        });
    });
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
        hit = Some(0);
    } else if m.should_close() && a.buttons.len() != 2 || ctx.input(|i| i.key_pressed(Key::Escape)) {
        hit = hit.or(Some(a.buttons.len() - 1));
    }
    if let Some(i) = hit {
        let a = app.core.asks.pop_front().unwrap();
        if let Some(then) = a.then {
            then(app, i);
        }
        ctx.request_repaint();
    }
}
