//! The window's own widgets: buttons, switches, lists, tabs, a page's right-hand column.

use crate::lang::tr;
use crate::theme::{BODY, SMALL, bold, font, icon, p};
use eframe::egui::{self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Layout, Margin, Panel, Rect, Response,
                   RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, Role, pos2, vec2};

/// A page's right-hand column.
pub const SIDE: f32 = 226.0;
/// A page's list on the left.
pub const LIST: f32 = 236.0;
const ROW: f32 = 21.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    Accent,
    /// What puts the original back.
    Danger,
    /// On the side menu.
    Side,
}

pub struct Button<'a> {
    text: &'a str,
    kind: Kind,
    font: FontId,
    width: Option<f32>,
    enabled: bool,
    pad: Vec2,
}
impl<'a> Button<'a> {
    pub fn new(text: &'a str) -> Button<'a> {
        Button { text, kind: Kind::Plain, font: font(BODY), width: None, enabled: true, pad: vec2(11.0, 4.5) }
    }
    pub fn kind(self, kind: Kind) -> Self {
        Button { kind, ..self }
    }
    pub fn accent(self) -> Self {
        self.kind(Kind::Accent)
    }
    pub fn wide(self, ui: &Ui) -> Self {
        Button { width: Some(ui.available_width()), ..self }
    }
    pub fn font(self, font: FontId, pad: Vec2) -> Self {
        Button { font, pad, ..self }
    }
    pub fn enabled(self, enabled: bool) -> Self {
        Button { enabled, ..self }
    }
    pub fn show(self, ui: &mut Ui) -> Response {
        let p = p();
        let font = if self.kind == Kind::Accent { bold(self.font.size) } else { self.font };
        let g = ui.painter().layout_no_wrap(self.text.into(), font, Color32::PLACEHOLDER);
        let size = vec2(self.width.unwrap_or(0.0).max(g.size().x + self.pad.x * 2.0), g.size().y + self.pad.y * 2.0);
        let (r, resp) = ui.allocate_exact_size(size, if self.enabled { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, self.enabled, self.text));
        if ui.is_rect_visible(r) {
            let over = self.enabled && resp.hovered();
            let (fill, line, fg) = match self.kind {
                Kind::Accent => (if over { p.accent2 } else { p.accent }, Color32::TRANSPARENT, p.accentfg),
                Kind::Danger => (if over { p.active } else { p.button }, p.border, p.danger),
                Kind::Plain => (if over { p.active } else { p.button }, p.border, p.fg),
                Kind::Side => (if over { p.navon } else { Color32::TRANSPARENT }, Color32::TRANSPARENT, p.fg),
            };
            let (fill, fg) = if !self.enabled { (p.panel, p.muted.gamma_multiply(0.6)) } else { (fill, fg) };
            let line = if resp.has_focus() { p.accent } else { line };
            ui.painter().rect(r, CornerRadius::same(4), fill, Stroke::new(1.0, line), StrokeKind::Inside);
            ui.painter().galley(Align2::CENTER_CENTER.align_size_within_rect(g.size(), r).min, g, fg);
        }
        if self.enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
    }
}
/// A button with a sign before its words.
pub fn with_glyph(ui: &mut Ui, sign: &str, text: &str, keys: &str) -> bool {
    let p = p();
    let (g, s) = (ui.painter().layout_no_wrap(text.into(), font(BODY), p.fg), ui.painter().layout_no_wrap(sign.into(), icon(13.0), p.muted));
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + s.size().x + 29.0, g.size().y + 9.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    let line = if resp.has_focus() { p.accent } else { p.border };
    ui.painter().rect(r, CornerRadius::same(4), if resp.hovered() { p.active } else { p.button }, Stroke::new(1.0, line), StrokeKind::Inside);
    let left = r.left() + 11.0;
    let after = left + s.size().x + 7.0;
    ui.painter().galley(pos2(left, r.center().y - s.size().y / 2.0), s, p.muted);
    ui.painter().galley(pos2(after, r.center().y - g.size().y / 2.0), g, p.fg);
    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(keys).clicked()
}
/// A button as wide as its column.
pub fn button(ui: &mut Ui, text: &'static str) -> bool {
    Button::new(tr(text)).wide(ui).show(ui).clicked()
}
pub fn accent(ui: &mut Ui, text: &'static str) -> bool {
    Button::new(tr(text)).accent().wide(ui).show(ui).clicked()
}
/// A button as wide as its words.
pub fn small(ui: &mut Ui, text: &'static str) -> bool {
    Button::new(tr(text)).show(ui).clicked()
}
pub fn danger(ui: &mut Ui, text: &'static str) -> bool {
    Button::new(tr(text)).kind(Kind::Danger).wide(ui).show(ui).clicked()
}

/// One of a few, side by side; the answer is the one pressed. `fill`: as wide as there is room.
pub fn switch(ui: &mut Ui, items: &[(&str, bool)], fill: bool) -> Option<usize> {
    let mut hit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let each = (ui.available_width() - 2.0 * (items.len().max(1) - 1) as f32) / items.len().max(1) as f32;
        for (i, (text, on)) in items.iter().enumerate() {
            if part(ui, text, *on, true, fill.then_some(each)).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}
/// One part of a switch.
pub fn part(ui: &mut Ui, text: &str, on: bool, enabled: bool, width: Option<f32>) -> Response {
    let p = p();
    let g = ui.painter().layout_no_wrap(text.into(), font(BODY), Color32::PLACEHOLDER);
    let size = vec2(width.unwrap_or(g.size().x + 20.0), g.size().y + 7.0);
    let (r, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, on, text));
    let (fill, fg) = if on { (p.accent, p.accentfg) } else if resp.hovered() && enabled { (p.active, p.strong) } else { (p.button, p.fg) };
    let fg = if enabled { fg } else { p.muted.gamma_multiply(0.6) };
    ui.painter().rect_filled(r, CornerRadius::same(4), fill);
    ui.painter().with_clip_rect(r).galley(Align2::CENTER_CENTER.align_size_within_rect(g.size(), r).min, g, fg);
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}
/// The switch of a value that changes at once; true: it did.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, now: &mut T, items: &[(T, &'static str)], fill: bool) -> bool {
    let items_: Vec<(&str, bool)> = items.iter().map(|(v, t)| (tr(t), v == now)).collect();
    match switch(ui, &items_, fill) {
        Some(i) if items[i].0 != *now => {
            *now = items[i].0;
            true
        }
        _ => false,
    }
}

pub fn muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(egui::Label::new(RichText::new(text).color(p().muted)).wrap())
}
pub fn small_muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(egui::Label::new(RichText::new(text).color(p().muted).size(SMALL)).wrap())
}
/// A muted line in a column, with air over it.
pub fn note(ui: &mut Ui, text: &'static str) {
    ui.add_space(2.0);
    muted(ui, tr(text));
}
/// A group's name in capitals.
pub fn head(ui: &mut Ui, text: &'static str) {
    if ui.cursor().top() > ui.max_rect().top() + 1.0 {
        ui.add_space(11.0);
    }
    head_line(ui, tr(text));
}
pub fn head_line(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(10.7)).color(p().muted));
}
pub fn big(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(23.0)).color(p().strong));
}
pub fn link(ui: &mut Ui, text: &str) -> bool {
    let r = ui.add(egui::Label::new(RichText::new(text).color(p().link)).sense(Sense::click()).wrap());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    if r.hovered() {
        ui.painter().hline(r.rect.x_range(), r.rect.bottom() - 1.0, Stroke::new(1.0, p().link));
    }
    r.clicked()
}
pub fn separator(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, p().border);
}
/// "changed" or "original" beside a name.
pub fn chip(ui: &mut Ui, text: &str, warn: bool) {
    let p = p();
    let (bg, fg) = if warn { (p.warnbg, p.warnfg) } else { (p.okbg, p.okfg) };
    Frame::NONE.fill(bg).corner_radius(4).inner_margin(Margin::symmetric(7, 1)).show(ui, |ui| ui.label(RichText::new(text).size(SMALL).color(fg)));
}

/// Pages as tabs, the chosen one with a line of the accent under it.
pub fn tabs(ui: &mut Ui, items: &[(&str, bool)]) -> Option<usize> {
    counted_tabs(ui, &items.iter().map(|(t, on)| (*t, *on, 0)).collect::<Vec<_>>())
}
/// The same, with how many things a page has beside its name.
pub fn counted_tabs(ui: &mut Ui, items: &[(&str, bool, usize)]) -> Option<usize> {
    let (p, mut hit) = (p(), None);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, (text, on, count)) in items.iter().enumerate() {
            let g = ui.painter().layout_no_wrap((*text).into(), font(13.3), Color32::PLACEHOLDER);
            let n = (*count > 0).then(|| ui.painter().layout_no_wrap(count.to_string(), bold(11.0), p.accent));
            let (wide, high) = (g.size().x, g.size().y);
            let more = n.as_ref().map_or(0.0, |n| n.size().x + 6.0);
            let (r, resp) = ui.allocate_exact_size(vec2(wide + more + 20.0, high + 12.0), Sense::click());
            resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *on, *text));
            let fg = if *on || resp.hovered() { p.strong } else { p.muted };
            ui.painter().galley(pos2(r.left() + 10.0, r.top() + 5.0), g, fg);
            if let Some(n) = n {
                ui.painter().galley(pos2(r.left() + wide + 16.0, r.top() + 5.0 + (high - n.size().y) / 2.0), n, p.accent);
            }
            let line = if *on { p.accent } else if resp.hovered() { p.border } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.max), 0.0, line);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}

/// A page's right-hand column: what does not fit scrolls, the foot stays.
pub fn side<R>(ui: &mut Ui, id: &str, foot: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = Frame::NONE.inner_margin(Margin { left: 14, ..Margin::ZERO });
    Panel::right(Id::unique(id)).exact_size(SIDE).resizable(false).show_separator_line(false).frame(frame).show(ui, |ui| {
        Panel::bottom(Id::unique((id, "foot"))).show_separator_line(false).frame(Frame::NONE.inner_margin(Margin { top: 6, ..Margin::ZERO }))
            .show(ui, foot);
        scroll(ui, (id, "body"), body)
    }).inner
}
pub fn scroll<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, body: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, body).inner
}

pub struct Row<'a> {
    pub key: &'a str,
    pub text: &'a str,
    /// It differs from the original: marked.
    pub changed: bool,
}
/// A page's list of names; the answer is the one picked by the mouse or the arrows. It keeps the chosen one in sight when
/// that changes.
pub fn list(ui: &mut Ui, id: &str, rows: &[Row], chosen: &str) -> Option<String> {
    let id = Id::unique(id);
    let p = p();
    let now = rows.iter().position(|r| r.key == chosen);
    let mut to = None;
    if let Some(k) = arrows(ui, id, now, rows.len()) {
        to = Some(k);
    }
    // in sight, when it was chosen somewhere else
    let key = Id::unique((id, "shown"));
    let seen = ui.data(|d| d.get_temp::<(String, usize)>(key));
    let jump = to.or(now).filter(|_| to.is_some() || seen.as_ref().is_none_or(|s| s.0 != chosen || s.1 != rows.len()));
    ui.data_mut(|d| d.insert_temp(key, (chosen.to_string(), rows.len())));
    let frame = Frame::NONE.fill(p.field).stroke(Stroke::new(1.0, p.border)).corner_radius(4).inner_margin(Margin::same(1));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let high = ui.available_height();
        ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            let top = ui.max_rect().top();
            let wide = ui.available_width();
            ui.set_height((rows.len() as f32 * ROW).max(high - 4.0));
            let of = |i: usize| Rect::from_min_size(pos2(ui.max_rect().left(), top + i as f32 * ROW), vec2(wide, ROW));
            if let Some(i) = jump {
                ui.scroll_to_rect(of(i).expand(ROW), None);
            }
            let (first, last) = ((view.top() / ROW) as usize, (view.bottom() / ROW).ceil() as usize);
            for (i, r) in rows.iter().enumerate().take(last.min(rows.len())).skip(first) {
                let at = of(i);
                let resp = ui.interact(at, id.with(r.key), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, r.key == chosen, r.text));
                let on = r.key == chosen;
                if on || resp.hovered() {
                    ui.painter().rect_filled(at, 0.0, if on { p.select } else { p.hover });
                }
                if on {
                    ui.painter().rect_filled(Rect::from_min_size(at.min, vec2(3.0, ROW)), 0.0, p.accent);
                }
                let fg = if r.changed { p.warnfg } else if on { p.selfg } else { p.fg };
                let room = wide - 14.0 - if r.changed { 16.0 } else { 0.0 };
                let g = cut(ui, r.text, font(BODY), room, fg);
                ui.painter().galley(pos2(at.left() + 9.0, at.center().y - g.size().y / 2.0), g, fg);
                if r.changed {
                    ui.painter().circle_filled(pos2(at.right() - 10.0, at.center().y), 3.0, p.warnfg);
                }
                if resp.clicked() {
                    to = Some(i);
                    ui.data_mut(|d| d.insert_temp(Id::unique("list in use"), id));
                }
            }
        });
    });
    to.map(|i| rows[i].key.to_string()).filter(|k| k != chosen)
}
/// The row the arrows go to, while the list was the last thing pressed.
fn arrows(ui: &Ui, id: Id, now: Option<usize>, rows: usize) -> Option<usize> {
    let mine = ui.data(|d| d.get_temp::<Id>(Id::unique("list in use"))) == Some(id) && !ui.ctx().egui_wants_keyboard_input();
    if !mine || rows == 0 {
        return None;
    }
    use egui::Key::*;
    let keys = [(ArrowDown, 1), (ArrowUp, -1), (PageDown, 12), (PageUp, -12), (Home, -(rows as isize)), (End, rows as isize)];
    let d: isize = keys.iter().filter(|(k, _)| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, *k))).map(|k| k.1).sum();
    (d != 0).then(|| now.map_or(0, |n| n as isize + d).clamp(0, rows as isize - 1) as usize)
}
/// "● changed" under a list.
pub fn legend(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (r, _) = ui.allocate_exact_size(vec2(6.0, 14.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.0, p().warnfg);
        ui.label(RichText::new(tr("● changed").trim_start_matches('●').trim()).color(p().muted));
    });
}
/// One line of text, cut with … where the room ends.
pub fn cut(ui: &Ui, text: &str, font: FontId, room: f32, fg: Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, fg);
    job.wrap = egui::text::TextWrapping { max_width: room.max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.painter().layout_job(job)
}
/// A muted line that never wraps.
pub fn cut_label(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(p().muted)).truncate());
}
/// The end of a text that fits, with … before it: a folder's path.
pub fn cut_left(ui: &Ui, text: &str, f: FontId, room: f32) -> String {
    let wide = |s: &str| ui.painter().layout_no_wrap(s.into(), f.clone(), Color32::WHITE).size().x;
    if wide(text) <= room {
        return text.into();
    }
    let at: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let k = at.partition_point(|i| wide(&format!("…{}", &text[*i..])) > room);
    format!("…{}", &text[at.get(k).copied().unwrap_or(text.len())..])
}

/// A page's columns: a list on the left, its foot under it, and the rest.
pub fn list_column(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    Panel::left(Id::unique(id)).exact_size(LIST).resizable(false).show_separator_line(false)
        .frame(Frame::NONE.inner_margin(Margin { right: 16, ..Margin::ZERO })).show(ui, add);
}
/// From the bottom up.
pub fn from_below<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::bottom_up(Align::Min), add).inner
}
/// A picture's size, whole in the room and not bigger than it is.
pub fn fit(w: usize, h: usize, room: Vec2, grow: bool) -> Vec2 {
    let k = (room.x / w as f32).min(room.y / h as f32);
    vec2(w as f32, h as f32) * if grow { k } else { k.min(1.0) }
}
/// The page itself, in what the window's bars have left. It has an id of its own: one counted after the bars changes with
/// them, and a click or a typing under way is lost.
pub fn page(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let own = egui::UiBuilder::new().scope_id(Id::unique("page"));
    let frame = Frame::NONE.inner_margin(Margin::symmetric(14, 10));
    ui.scope_builder(own, |ui| egui::CentralPanel::no_frame().frame(frame).show(ui, add));
}
/// What the panels before it have left.
pub fn rest<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::CentralPanel::no_frame().frame(Frame::NONE).show(ui, add).inner
}
/// A field with its name before it. room: what stays free at the right.
pub fn named(ui: &mut Ui, name: &'static str, names: f32, high: f32, room: f32, edit: egui::TextEdit) -> Response {
    let (r, _) = ui.allocate_exact_size(vec2(names, high), Sense::hover());
    let line = Rect::from_min_size(r.min, vec2(names, 26.0));
    let mut beside = ui.new_child(egui::UiBuilder::new().max_rect(line).layout(Layout::left_to_right(Align::Center)));
    let label = beside.add(egui::Label::new(RichText::new(tr(name)).color(p().muted)).truncate());
    ui.add_sized([ui.available_width() - room, high], edit.margin(Margin::symmetric(6, 4))).labelled_by(label.id)
}
pub fn check(ui: &mut Ui, on: &mut bool, text: &'static str) -> bool {
    ui.checkbox(on, tr(text)).changed()
}

/// A text field whose text is taken by Enter or by leaving it; Escape puts back what was there.
pub struct Field<'a> {
    pub id: &'a str,
    /// Whose text it is: what was typed for another one is not this one's.
    pub who: &'a str,
    /// What it is now.
    pub now: &'a str,
    pub width: f32,
    pub right: bool,
    /// An edit not saved yet changed it.
    pub changed: bool,
    pub enabled: bool,
}
#[derive(Clone, Default)]
struct Typed {
    who: String,
    now: String,
    text: String,
}
impl Typed {
    /// The field is drawn for this one, whose text is this now: what is being typed stays.
    fn follow(&mut self, who: &str, now: &str) {
        if self.who != who || (self.now != now && self.text == self.now) {
            self.text = now.into();
        }
        (self.who, self.now) = (who.into(), now.into());
    }
    /// The field was left: what is to be taken. It shows what there is again until the new text is there.
    fn left(&mut self, escape: bool) -> Option<String> {
        let text = std::mem::replace(&mut self.text, self.now.clone());
        (!escape && text.trim() != self.now.trim()).then(|| text.trim().into())
    }
}
impl Field<'_> {
    pub fn show(self, ui: &mut Ui) -> Option<String> {
        let (p, id) = (p(), Id::unique(self.id));
        let mut t = ui.data_mut(|d| d.remove_temp::<Typed>(id)).unwrap_or_default();
        t.follow(self.who, self.now);
        let line = if self.changed { p.accent } else { p.border };
        let r = ui.scope(|ui| {
            let w = &mut ui.visuals_mut().widgets;
            for s in [&mut w.inactive, &mut w.hovered, &mut w.noninteractive] {
                s.bg_stroke = Stroke::new(1.0, line);
            }
            let align = if self.right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
            let edit = egui::TextEdit::singleline(&mut t.text).id(id).desired_width(self.width).align(align).margin(Margin::symmetric(6, 4));
            ui.add_enabled_ui(self.enabled, |ui| ui.add_sized(vec2(self.width + 12.0, 25.0), edit)).inner
        }).inner;
        let out = if r.lost_focus() { t.left(ui.input(|i| i.key_pressed(egui::Key::Escape))) } else { None };
        ui.data_mut(|d| d.insert_temp(id, t));
        out
    }
}
/// One of many, chosen from a list that opens; true: another one was.
pub fn combo(ui: &mut Ui, id: &str, now: &mut usize, items: &[String]) -> bool {
    let was = *now;
    let shown = items.get(*now).cloned().unwrap_or_default();
    let r = egui::ComboBox::from_id_salt(id).width(ui.available_width()).height(380.0).truncate().selected_text(shown).show_ui(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        for (i, t) in items.iter().enumerate() {
            let r = ui.selectable_value(now, i, t);
            if i == was && ui.data_mut(|d| std::mem::replace(d.get_temp_mut_or(Id::unique((id, "open")), false), true) == false) {
                r.scroll_to_me(Some(Align::Center));
            }
        }
    });
    if r.inner.is_none() {
        ui.data_mut(|d| d.insert_temp(Id::unique((id, "open")), false));
    }
    *now != was
}

// ---- tables -----------------------------------------------------------------------------------------------------------------

pub struct Col {
    pub title: &'static str,
    /// 0: what the others leave.
    pub width: f32,
    pub right: bool,
}
pub const fn col(title: &'static str, width: f32) -> Col {
    Col { title, width, right: false }
}
pub const fn number_col(title: &'static str, width: f32) -> Col {
    Col { title, width, right: true }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Pressed {
    pub row: usize,
    pub double: bool,
    pub ctrl: bool,
    pub shift: bool,
}
impl Pressed {
    pub fn of(ui: &Ui, row: usize, r: &Response) -> Pressed {
        let m = ui.input(|i| i.modifiers);
        Pressed { row, double: r.double_clicked(), ctrl: m.command, shift: m.shift }
    }
}
/// The chosen rows of a table or of tiles.
#[derive(Default, Clone, Debug)]
pub struct Chosen {
    pub rows: std::collections::BTreeSet<usize>,
    from: usize,
}
impl Chosen {
    pub fn only(&mut self, row: usize) {
        self.rows = [row].into();
        self.from = row;
    }
    /// As Windows' lists have it: Ctrl adds and takes away, Shift reaches from the last one.
    pub fn press(&mut self, p: Pressed) {
        if p.shift {
            let (a, b) = (self.from.min(p.row), self.from.max(p.row));
            if !p.ctrl {
                self.rows.clear();
            }
            self.rows.extend(a..=b);
        } else if p.ctrl {
            if !self.rows.remove(&p.row) {
                self.rows.insert(p.row);
            }
            self.from = p.row;
        } else {
            self.only(p.row);
        }
    }
    pub fn first(&self) -> Option<usize> {
        self.rows.first().copied()
    }
}
/// Rows under their heads; the one pressed. cells(row) are drawn only while the row is in sight; jump: a row to bring there.
pub fn table(ui: &mut Ui, id: &str, cols: &[Col], rows: usize, chosen: &Chosen, jump: Option<usize>, cells: &mut dyn FnMut(usize) -> Vec<String>) -> Option<Pressed> {
    let (p, id) = (p(), Id::unique(id));
    let mut hit = None;
    let frame = Frame::NONE.fill(p.field).stroke(Stroke::new(1.0, p.border)).corner_radius(4).inner_margin(Margin::same(1));
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let fixed: f32 = cols.iter().map(|c| c.width).sum();
        // columns of a set width that have no room scroll sideways, with their heads
        let across = cols.iter().all(|c| c.width > 0.0) && fixed > ui.available_width() - 12.0;
        let wide = if across { fixed } else { ui.available_width() - 12.0 };
        let shift = ui.data(|d| d.get_temp::<f32>(id.with("across"))).filter(|_| across).unwrap_or(0.0);
        let mut x = 0.0;
        let at: Vec<(f32, f32)> = cols.iter().map(|c| {
            let w = if c.width == 0.0 { (wide - fixed).max(60.0) } else { c.width };
            x += w;
            (x - w, w)
        }).collect();
        let write = |ui: &Ui, row: Rect, i: usize, text: &str, f: FontId, fg: Color32| {
            let g = cut(ui, text, f, at[i].1 - 14.0, fg);
            let left = row.left() + at[i].0;
            let x = if cols[i].right { left + at[i].1 - 7.0 - g.size().x } else { left + 8.0 };
            ui.painter().galley(pos2(x, row.center().y - g.size().y / 2.0), g, fg);
        };
        let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 23.0), Sense::hover());
        ui.painter().rect_filled(head, 0.0, p.panel);
        let clip = ui.clip_rect();
        ui.set_clip_rect(clip.intersect(head));
        cols.iter().enumerate().for_each(|(i, c)| write(ui, head.translate(vec2(-shift, 0.0)), i, &tr(c.title).to_uppercase(), bold(10.7), p.muted));
        ui.set_clip_rect(clip);
        let high = ui.available_height() - if across { 12.0 } else { 0.0 };
        let step = arrows(ui, id, chosen.first(), rows).filter(|k| Some(*k) != chosen.first());
        if let Some(k) = step {
            hit = Some(Pressed { row: k, ..Pressed::default() });
        }
        let jump = step.or(jump);
        let area = ScrollArea::new([across, true]).id_salt(id).auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            let (left, top) = (ui.max_rect().left(), ui.max_rect().top());
            ui.set_height((rows as f32 * ROW).max(high - 4.0));
            if across {
                ui.set_width(fixed);
            }
            let of = |i: usize| Rect::from_min_size(pos2(left, top + i as f32 * ROW), vec2(ui.available_width(), ROW));
            if let Some(i) = jump {
                ui.scroll_to_rect(of(i).expand(ROW), None);
            }
            for i in (view.top() / ROW) as usize..((view.bottom() / ROW).ceil() as usize).min(rows) {
                let (r, texts, on) = (of(i), cells(i), chosen.rows.contains(&i));
                let resp = ui.interact(r, id.with(i), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, on, &texts[0]));
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, 0.0, if on { p.select } else { p.hover });
                }
                for (k, t) in texts.iter().enumerate() {
                    write(ui, r, k, t, font(BODY), if on { p.selfg } else if k == 0 { p.fg } else { p.muted });
                }
                if resp.clicked() || resp.double_clicked() {
                    hit = Some(Pressed::of(ui, i, &resp));
                    ui.data_mut(|d| d.insert_temp(Id::unique("list in use"), id));
                }
            }
        });
        if area.state.clamped_offset().x != shift {
            ui.data_mut(|d| d.insert_temp(id.with("across"), area.state.clamped_offset().x));
            ui.ctx().request_repaint();
        }
    });
    hit
}

/// A form over the window; it is closed by Escape or beside it (false).
pub fn form(ctx: &egui::Context, id: &str, width: f32, title: &str, add: impl FnOnce(&mut Ui)) -> bool {
    let frame = Frame::NONE.fill(p().bg).stroke(Stroke::new(1.0, p().border)).corner_radius(8).inner_margin(Margin::same(20));
    let m = egui::Modal::new(Id::unique(id)).frame(frame).backdrop_color(Color32::from_black_alpha(110)).show(ctx, |ui| {
        ui.set_width(width.min(ctx.content_rect().width() - 60.0));
        ui.label(RichText::new(title).font(bold(17.0)).color(p().strong));
        ui.add_space(10.0);
        add(ui);
    });
    !m.should_close()
}

// ---- windows of their own ---------------------------------------------------------------------------------------------------

/// Another window of the program; false: it was closed.
pub fn window(ctx: &egui::Context, id: Id, title: &str, size: Vec2, mut add: impl FnMut(&mut Ui)) -> bool {
    let vid = egui::ViewportId(id);
    let builder = egui::ViewportBuilder::default().with_title(title).with_inner_size(size).with_min_inner_size([420.0, 300.0]).with_icon(crate::icon());
    ctx.show_viewport_immediate(vid, builder, |ui, class| {
        let embedded = class == egui::ViewportClass::EmbeddedWindow;
        if embedded {
            // (only the checks have it inside the main window)
            ui.set_min_size(size.min(ctx.content_rect().size() - vec2(30.0, 50.0)));
        }
        let dark = p().dark;
        if ui.data(|d| d.get_temp::<bool>(id.with("dark"))) != Some(dark) {
            ui.data_mut(|d| d.insert_temp(id.with("dark"), dark));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark { egui::SystemTheme::Dark } else { egui::SystemTheme::Light }));
        }
        egui::CentralPanel::no_frame().frame(Frame::NONE.fill(p().bg).inner_margin(Margin::symmetric(10, 8))).show(ui, |ui| add(ui));
        !(ui.input(|i| !embedded && i.viewport().close_requested()) || ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A strip under the page (the PS2's limits, once they are counted) may come between the press and the release.
    #[test]
    fn a_click_outlives_a_new_strip() {
        let ctx = egui::Context::default();
        let mut hit = None;
        for (pressed, strip) in [(None, false), (Some(true), false), (Some(false), true)] {
            let pos = pos2(30.0, 25.0);
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            let events = std::iter::once(egui::Event::PointerMoved(pos)).chain(pressed.map(button)).collect();
            _ = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                if strip {
                    Panel::bottom("strip").show(ui, |ui| ui.label("PS2"));
                }
                page(ui, |ui| hit = hit.or(tabs(ui, &[("Skins", true)])));
            });
        }
        assert_eq!(hit, Some(0));
    }
    #[test]
    fn a_field_gives_what_was_typed_once() {
        let mut t = Typed::default();
        t.follow("BMW", "1880");
        assert_eq!(t.left(false), None);
        t.text = " 1900 ".into();
        t.follow("BMW", "1880");
        assert_eq!(t.left(false), Some("1900".into()));
        assert_eq!((t.left(false), &t.text[..]), (None, "1880"), "left once, and refused: what was there");
        t.follow("BMW", "1900");
        assert_eq!(t.text, "1900");
        t.text = "5".into();
        assert_eq!((t.left(true), &t.text[..]), (None, "1900"), "Escape");
        t.text = "7".into();
        t.follow("BMW", "1850");
        assert_eq!(t.text, "7", "an undo while something is typed leaves it");
        t.follow("Audi", "1700");
        assert_eq!(t.text, "1700");
    }
    #[test]
    fn rows_are_chosen_as_in_windows() {
        let mut c = Chosen::default();
        let at = |row, ctrl, shift| Pressed { row, double: false, ctrl, shift };
        let now = |c: &Chosen| c.rows.iter().copied().collect::<Vec<_>>();
        c.press(at(3, false, false));
        c.press(at(6, false, true));
        assert_eq!(now(&c), [3, 4, 5, 6]);
        c.press(at(1, false, true));
        assert_eq!(now(&c), [1, 2, 3]);
        c.press(at(8, true, false));
        c.press(at(2, true, false));
        assert_eq!((now(&c), c.first()), (vec![1, 3, 8], Some(1)));
        c.press(at(4, false, false));
        assert_eq!(now(&c), [4]);
    }
}
