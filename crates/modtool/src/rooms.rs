//! Settings > Mode: what an edit puts over the room of the PS2, or of the PC port, is said once, and strips over the status
//! line show how full the rooms are that the page in view fills.

use crate::app::{App, Core, Mark, Page};
use crate::lang::{say, tr};
use crate::pages::pictures::number;
use crate::t;
use crate::theme::{BODY, font, p};
use crate::ui;
use eframe::egui::{Color32, Frame, Margin, Panel, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use hp2::limits::{self, Issue, Level, Meter, Mode, Of};
use hp2::{Line, line};
use rustc_hash::FxHashSet;
use std::time::{Duration, Instant};

/// What the mods are for: the PS2 unless the port was chosen (the older program's Limits PS2 turned off).
pub fn mode(core: &Core) -> Mode {
    if core.settings.flag("ps2_limits", true) { Mode::Ps2 } else { Mode::Port }
}
/// Another mode: what is over its room is said.
pub fn set_mode(core: &mut Core, m: Mode) {
    core.settings.set("ps2_limits", m == Mode::Ps2);
    limits::set_mode(m);
    core.tell.call(|app| {
        (app.limits.of, app.limits.seen) = (0, None);
        check_all(app);
    });
}
fn name(m: Mode) -> &'static str {
    if m == Mode::Port { tr("Port") } else { "PS2" }
}

#[derive(Default)]
pub struct Limits {
    /// The game's files counted last, and when they are counted again.
    turn: u64,
    soon: Option<Instant>,
    /// What was over the room at the last count; none: the game was not counted yet.
    seen: Option<FxHashSet<String>>,
    /// What the strips show, for what, and when it is counted.
    meters: Vec<Meter>,
    of: u64,
    due: Option<Instant>,
}
/// Of the issues those not among the ones seen; the first count of a game is what it has already.
fn news(issues: Vec<Issue>, seen: &mut Option<FxHashSet<String>>) -> Vec<Issue> {
    let keys: FxHashSet<String> = issues.iter().map(|i| i.line().to_string()).collect();
    match seen.replace(keys) {
        None => Vec::new(),
        Some(was) => issues.into_iter().filter(|i| !was.contains(&i.line().to_string())).collect(),
    }
}
/// What the page in view fills.
fn of_page(app: &App) -> Option<Of> {
    let core = &app.core;
    Some(match core.page {
        Page::Cars => Of::Cars((!core.car.is_empty()).then(|| core.car.clone())),
        Page::Donor => Of::Donor,
        Page::Pictures if !app.pictures.file().is_empty() => Of::Textures(app.pictures.file().into()),
        Page::Screens => Of::Screens,
        Page::Sounds | Page::Tracks => Of::Sounds,
        Page::Music => Of::Music(None),
        _ => return None,
    })
}
/// The time has come: it is taken away. Else the window looks again then.
fn come(at: &mut Option<Instant>, core: &Core) -> bool {
    let Some(t) = *at else { return false };
    let left = t.saturating_duration_since(Instant::now());
    if left.is_zero() {
        *at = None;
        return true;
    }
    core.ctx.request_repaint_after(left);
    false
}

impl Limits {
    /// Another game, or the same read again: what it has already is not said.
    pub fn forget(&mut self) {
        self.seen = None;
    }
}
/// Every frame: the counts that are due, each on a thread.
pub fn follow(app: &mut App) {
    let of = of_page(app).filter(|_| app.core.ready);
    let mode = mode(&app.core);
    limits::set_mode(mode);
    let (core, l) = (&app.core, &mut app.limits);
    if !core.ready {
        (l.turn, l.soon, l.due, l.of) = (0, None, None, 0);
        return l.meters.clear();
    }
    if l.turn != core.turn {
        (l.turn, l.soon) = (core.turn, Some(Instant::now() + Duration::from_millis(700)));
    }
    if come(&mut l.soon, core) {
        let (data, tell) = (core.data.clone(), core.tell.clone());
        std::thread::spawn(move || match hp2::line::guarded(|| Ok(limits::check(&data, None, mode))) {
            Ok(issues) => tell.call(|app| {
                let new = news(issues, &mut app.limits.seen);
                if !new.is_empty() {
                    show(&mut app.core, &new, false);
                }
            }),
            // an edit half made: the next look counts again
            Err(e) => tell.say(line!("limits: not checked (%s)", e)),
        });
    }
    let key = of.as_ref().map_or(0, |of| number((format!("{of:?}"), core.turn, mode)));
    if l.of != key {
        (l.of, l.due) = (key, of.is_some().then(|| Instant::now() + Duration::from_millis(150)));
        if of.is_none() {
            l.meters.clear();
        }
    }
    if come(&mut l.due, core) && let Some(of) = of {
        let (data, tell) = (core.data.clone(), core.tell.clone());
        std::thread::spawn(move || match hp2::line::guarded(|| Ok(limits::meters(&data, &of, mode))) {
            Ok(m) => tell.call(move |app| if app.limits.of == key { app.limits.meters = m }),
            Err(e) => tell.say(line!("memory bar: not counted (%s)", e)),
        });
    }
}
/// Everything over the room, at once (Check now, and another mode).
pub fn check_all(app: &mut App) {
    if !app.core.ready {
        return;
    }
    let (data, mode) = (app.core.data.clone(), mode(&app.core));
    app.core.run("check the limits", move |_| Ok(limits::check(&data, None, mode)), |app, issues| {
        app.limits.seen = Some(issues.iter().map(|i| i.line().to_string()).collect());
        show(&mut app.core, &issues, true);
    });
}
fn show(core: &mut Core, issues: &[Issue], everything: bool) {
    const SAID: usize = 20;
    let port = mode(core) == Mode::Port;
    let title = tr(if port { "Limits of the port" } else { "Limits PS2" });
    if issues.is_empty() {
        return core.tell_box(Mark::Info, title, tr(if port { "Everything fits the PC port." } else { "Nothing is over the PS2's limits." }));
    }
    for i in issues {
        core.say(line!("limits: %s", i.line()));
    }
    let some = issues.iter().take(SAID).map(|i| format!("• {}", say(&i.line()))).collect::<Vec<_>>().join("\n");
    let more = if issues.len() > SAID { t!("\n• … and %d more (in the log)", issues.len() - SAID) } else { String::new() };
    let first = tr(if everything { "These are" } else { "Now" });
    let text = if port {
        t!("%s over the limits of the PC port:\n\n%s%s", first, some, more)
    } else {
        t!("%s over the PS2's limits:\n\n%s%s\n\nFor the PC port choose its mode in Settings: it has more room.", first, some, more)
    };
    core.tell_box(Mark::Warn, title, text);
}

/// The strips: per room its parts in a bar on a scale a little past the room, a yellow line at the tool's margin, a red one at
/// the room, and how full it is in words; the mouse over a row lists the parts.
pub fn strips(app: &App, ui: &mut Ui) {
    let meters = &app.limits.meters;
    if meters.is_empty() {
        return;
    }
    let (p, of) = (p(), name(mode(&app.core)));
    let frame = Frame::NONE.fill(p.side).inner_margin(Margin { left: 14, right: 10, top: 3, bottom: 3 });
    Panel::bottom("rooms").frame(frame).show_separator_line(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let names = 200.0;
        let texts: Vec<String> = meters.iter().map(|m| say(&m.text()) + if m.port { "" } else { tr(" · PS2 only, the port takes more") }).collect();
        let words = |s: &str| ui.painter().layout_no_wrap(s.into(), font(BODY), Color32::PLACEHOLDER).size().x;
        let wide = texts.iter().map(|s| words(s)).fold(0.0, f32::max).min((ui.available_width() - names - 200.0).max(60.0)) + 4.0;
        for (m, text) in meters.iter().zip(&texts) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let label = say(&m.label);
            resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{of} · {label}: {text}")));
            let g = ui::cut(ui, &format!("{of} · {label}"), font(BODY), names - 6.0, p.muted);
            ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, p.muted);
            let g = ui::cut(ui, text, font(BODY), wide, p.muted);
            ui.painter().galley(pos2(r.right() - wide, r.center().y - g.size().y / 2.0), g, p.muted);
            bar(ui, Rect::from_min_max(pos2(r.left() + names, r.top()), pos2(r.right() - wide - 10.0, r.bottom())), m);
            resp.on_hover_text(tip(m, &label));
        }
    });
}
fn bar(ui: &Ui, r: Rect, m: &Meter) {
    let p = p();
    let scale = (m.room.max(m.used()) as f32 * 1.08).max(1.0);
    let at = |n: u64| r.left() + 1.0 + (r.width() - 2.0) * n as f32 / scale;
    let inner = Rect::from_min_max(pos2(r.left(), r.top() + 2.0), pos2(r.right(), r.bottom() - 2.0));
    ui.painter().rect(inner, 2.0, p.field, Stroke::new(1.0, p.border), StrokeKind::Inside);
    let colour = match m.level() { Level::Ok => p.ok, Level::Warn => p.busy, Level::Over => p.err };
    let mut x = 0;
    for (k, (_, n)) in m.parts.iter().enumerate().filter(|x| x.1.1 > 0) {
        let part = Rect::from_min_max(pos2(at(x), inner.top() + 1.0), pos2(at(x + n).max(at(x) + 1.0), inner.bottom() - 1.0));
        ui.painter().rect_filled(part, 0.0, if k % 2 == 1 { colour.lerp_to_gamma(p.field, 0.3) } else { colour });
        if k > 0 {
            ui.painter().vline(part.left(), part.y_range(), Stroke::new(1.0, p.side));
        }
        x += n;
    }
    for (n, c) in m.warn.map(|w| (w, p.busy)).into_iter().chain([(m.room, p.err)]) {
        ui.painter().vline(at(n), r.y_range(), Stroke::new(2.0, c));
    }
}
fn tip(m: &Meter, label: &str) -> String {
    let parts: Vec<&(Line, u64)> = m.parts.iter().filter(|p| p.1 > 0).collect();
    let mut out = vec![format!("{label}: {}", say(&m.text()))];
    out.extend(parts.iter().take(12).map(|(name, n)| format!("   {}  {}", say(&m.amount(*n)), say(name))));
    if parts.len() > 12 {
        out.push(t!("   … and %d more", parts.len() - 12));
    }
    if !m.port {
        out.push(tr("PS2 only: the PC port lifts this limit.").into());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use hp2::line;
    /// What a game has at its first count is not said, and nothing is said twice.
    #[test]
    fn only_what_is_new_is_said() {
        let of = |path: &str, n: i32| Issue { path: path.into(), what: line!("%d", n), port: true };
        let mut seen = None;
        assert_eq!(news(vec![of("A", 1)], &mut seen), []);
        assert_eq!(news(vec![of("A", 1), of("B", 1)], &mut seen), [of("B", 1)]);
        assert_eq!(news(vec![of("A", 1), of("B", 1)], &mut seen), []);
        assert_eq!(news(vec![of("A", 2)], &mut seen), [of("A", 2)]);
        assert_eq!(news(vec![], &mut seen), []);
        assert_eq!(news(vec![of("A", 2)], &mut seen), [of("A", 2)]);
    }
}
