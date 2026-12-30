//! Ctrl+K: anything by a part of its name, and there: a page, a car, a track, a picture, a sound, a model, a menu file, a movie,
//! a command.

use crate::app::{App, Go, Page, SECTIONS};
use crate::lang::{say, tr};
use crate::pages::{cars, changes, disc, mods, pictures, screens};
use crate::t;
use crate::theme::{BODY, MODES, font, icon, p};
use crate::ui;
use eframe::egui::{self, Align2, Area, Color32, Context, CursorIcon, Frame, Id, Key, Margin, Modifiers, Order, Rect, RichText, Role,
                   ScrollArea, Sense, TextEdit, UiKind, WidgetInfo, pos2, vec2};

/// What an item is, in the order of the answers alike.
#[derive(Clone, Copy, PartialEq, PartialOrd, Eq, Ord, Debug)]
pub enum Kind {
    Command, Page, Car, Track, TextureFile, Texture, Sound, Model, MenuFile, Movie,
}
impl Kind {
    fn name(self) -> &'static str {
        ["command", "page", "car", "track", "texture file", "texture", "sound", "model", "menu file", "movie"][self as usize]
    }
}
#[derive(Clone)]
enum Act {
    Go(Go),
    Do(fn(&mut App)),
}
pub struct Item {
    label: String,
    kind: Kind,
    detail: String,
    act: Act,
    /// The label and the detail in capitals.
    up: (String, String),
}
impl Item {
    fn new(label: String, kind: Kind, detail: String, act: Act) -> Item {
        let up = (label.to_uppercase(), detail.to_uppercase());
        Item { label, kind, detail, act, up }
    }
}
/// How far the words are from a name (in capitals, as they are): 0 is its beginning; none: some word is in neither part.
fn score(words: &str, label: &str, detail: &str) -> Option<usize> {
    words.split_whitespace().map(|w| {
        // a word of the name begins so
        let begins = || label.match_indices(w).any(|(i, _)| label[..i].ends_with([' ', '_', '/', '›']));
        Some(if label.starts_with(w) { 0 } else if begins() { 1 } else if label.contains(w) { 2 } else if detail.contains(w) { 3 } else { return None })
    }).sum()
}
const MOST: usize = 200;
/// The places of what the words find, the nearest first; without words the pages and the commands.
fn find(words: &str, all: &[Item]) -> Vec<usize> {
    let words = words.trim().to_uppercase();
    if words.is_empty() {
        return (0..all.len()).filter(|k| matches!(all[*k].kind, Kind::Page | Kind::Command)).collect();
    }
    let mut out: Vec<_> = all.iter().enumerate().filter_map(|(k, x)| Some((score(&words, &x.up.0, &x.up.1)?, x.kind, x.label.chars().count(), k))).collect();
    out.sort_unstable();
    out.truncate(MOST);
    out.into_iter().map(|x| x.3).collect()
}

/// Everything there is to find.
fn items(app: &mut App) -> Vec<Item> {
    let core = &mut app.core;
    let mut out = Vec::new();
    let go = |label: String, kind: Kind, detail: String, to: Go| Item::new(label, kind, detail, Act::Go(to));
    for s in &SECTIONS {
        for (page, name) in s.pages {
            let label = if tr(s.name) == tr(name) || s.pages.len() == 1 { tr(s.name).into() } else { format!("{} › {}", tr(s.name), tr(name)) };
            out.push(go(label, Kind::Page, String::new(), Go::To(*page)));
        }
    }
    out.push(go(tr("All files").into(), Kind::Page, String::new(), Go::To(Page::Files)));
    if core.ready {
        for c in core.cars().iter() {
            let name = say(&c.name);
            out.push(go(name.clone(), Kind::Car, c.folder.clone(), Go::Car(Some(c.folder.clone()), None)));
            if !c.types.is_empty() {
                out.push(go(t!("%s: physics", name), Kind::Car, c.folder.clone(), Go::Car(Some(c.folder.clone()), Some(cars::Tab::Physics))));
            }
        }
        for (key, _) in hp2::track::track_files(&core.data) {
            out.push(go(say(&core.track_title(&key)), Kind::Track, key.clone(), Go::Track(key, None)));
        }
        for rel in pictures::files(core) {
            out.push(go(rel.clone(), Kind::TextureFile, String::new(), Go::Pictures(rel, None)));
        }
        if let Ok(pics) = core.car_pictures() {
            for (rel, textures) in pics.packs() {
                out.extend(textures.iter().map(|x| go(x.name.clone(), Kind::Texture, rel.into(), Go::Pictures(rel.into(), Some(x.name.clone())))));
            }
        }
        for (name, s) in core.sounds_named() {
            out.push(go(name, Kind::Sound, s.name.clone(), Go::Sound(s)));
        }
        for (rel, what) in hp2::things::files(&core.data) {
            out.push(go(say(&what), Kind::Model, rel.clone(), Go::Things(rel)));
        }
        for rel in screens::files(core) {
            out.push(go(rel.clone(), Kind::MenuFile, String::new(), Go::Screen(rel, 0, None)));
        }
        for rel in hp2::movie::list(&core.data) {
            out.push(go(rel.clone(), Kind::Movie, String::new(), Go::Movie(rel)));
        }
    }
    let commands: [(&'static str, &'static str, fn(&mut App)); 13] = [
        ("Save to game", "Ctrl+S", |app| app.core.save_game(None)),
        ("Discard changes", "", |app| app.core.discard()),
        ("Read the game again", "", App::load_game),
        ("Another game folder…", "", |app| app.core.browse_game()),
        ("Open a disc image…", ".iso of any region, or the A0.98 prototype", |app| disc::pick(&mut app.core)),
        ("Light or dark window", "", |app| {
            let core = &mut app.core;
            let now = MODES.iter().position(|m| m.0 == core.settings.text("theme")).unwrap_or(0);
            core.settings.set("theme", MODES[(now + 1) % MODES.len()].0);
            core.paint();
        }),
        ("Fold the menu", "Ctrl+B", |app| app.core.fold()),
        ("Settings…", "", |app| app.prefs.open = true),
        ("Install a mod…", "", |app| {
            app.core.go(Go::To(Page::Mods));
            if app.core.ready {
                mods::pick(&mut app.core);
            }
        }),
        ("Restore all originals…", "", |app| {
            app.core.go(Go::To(Page::Changes));
            if app.core.ready {
                changes::put_all_back(&mut app.core);
            }
        }),
        ("Help", "", |app| app.help.open = true),
        ("About", "", |app| crate::help::about(&mut app.core)),
        ("Show log", "", |app| {
            let open = app.core.settings.flag("log_open", false);
            app.core.settings.set("log_open", !open);
        }),
    ];
    out.extend(commands.map(|(label, detail, f)| Item::new(tr(label).into(), Kind::Command, tr(detail).into(), Act::Do(f))));
    out
}

/// The box over the window: type, choose with the arrows, Enter goes there.
#[derive(Default)]
pub struct Search {
    pub open: bool,
    words: String,
    all: Vec<Item>,
    found: Vec<usize>,
    at: usize,
    jump: bool,
}
const WIDE: f32 = 640.0;
const ROWS: f32 = 13.0;
const ROW: f32 = 23.0;

pub fn open(app: &mut App) {
    let all = items(app);
    app.search = Search { open: true, found: find("", &all), all, ..Default::default() };
}
pub fn show(app: &mut App, ctx: &Context) {
    if !app.search.open {
        return;
    }
    let s = &mut app.search;
    let p = p();
    let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    for (key, by) in [(Key::ArrowDown, 1), (Key::ArrowUp, -1), (Key::PageDown, 10), (Key::PageUp, -10)] {
        if pressed(key) && !s.found.is_empty() {
            (s.at, s.jump) = (s.at.saturating_add_signed(by).min(s.found.len() - 1), true);
        }
    }
    let mut go = pressed(Key::Enter).then_some(s.at);
    let shut = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K));
    let id = Id::unique("search");
    let area = Area::new(id).kind(UiKind::Modal).sense(Sense::hover()).anchor(Align2::CENTER_TOP, vec2(0.0, 70.0)).order(Order::Foreground).interactable(true);
    let frame = Frame::NONE.fill(p.bg).stroke(egui::Stroke::new(1.0, p.accent)).corner_radius(8).inner_margin(Margin::same(10));
    let m = egui::Modal::new(id).area(area).frame(frame).backdrop_color(Color32::from_black_alpha(110)).show(ctx, |ui| {
        ui.set_width(WIDE.min(ctx.content_rect().width() - 60.0));
        ui.horizontal(|ui| {
            ui.add_space(2.0);
            ui.label(RichText::new("\u{e721}").font(icon(15.0)).color(p.muted));
            let field = TextEdit::singleline(&mut s.words).id(id.with("words")).font(font(15.0)).margin(Margin::symmetric(7, 5));
            let r = ui.add_sized([ui.available_width(), 30.0], field);
            if r.changed() {
                (s.found, s.at, s.jump) = (find(&s.words, &s.all), 0, true);
            }
            r.request_focus();
        });
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let list = ScrollArea::vertical().id_salt("found").auto_shrink([false, false]).max_height(ROWS * ROW).min_scrolled_height(ROWS * ROW);
        list.show_viewport(ui, |ui, view| {
            let (wide, top) = (ui.available_width(), ui.max_rect().min);
            ui.set_height((s.found.len() as f32 * ROW).max(ROWS * ROW));
            let of = |k: usize| Rect::from_min_size(pos2(top.x, top.y + k as f32 * ROW), vec2(wide, ROW));
            if std::mem::take(&mut s.jump) {
                ui.scroll_to_rect(of(s.at), None);
            }
            let (first, last) = ((view.top() / ROW) as usize, (view.bottom() / ROW).ceil() as usize);
            for (k, i) in s.found.iter().enumerate().take(last).skip(first) {
                let (x, r, on) = (&s.all[*i], of(k), k == s.at);
                let resp = ui.interact(r, id.with(("row", k)), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, on, &x.label));
                if on || resp.hovered() {
                    ui.painter().rect_filled(r, 3.0, if on { p.select } else { p.hover });
                }
                let (kind, detail) = (wide - 300.0, wide - 190.0);
                let write = |text: &str, at: f32, to: f32, fg: Color32| {
                    let g = ui::cut(ui, text, font(BODY), to - at - 10.0, fg);
                    ui.painter().galley(pos2(r.left() + at, r.center().y - g.size().y / 2.0), g, fg);
                };
                write(&x.label, 8.0, kind, if on { p.selfg } else { p.fg });
                write(tr(x.kind.name()), kind, detail, p.muted);
                write(&x.detail, detail, wide, p.muted);
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    go = Some(k);
                }
            }
            if s.found.is_empty() {
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(tr("Nothing of that name")).color(p.muted));
                });
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new(tr("↑ ↓ select    Enter open    Esc close")).color(p.muted));
    });
    let act = go.and_then(|k| Some(s.all[*s.found.get(k)?].act.clone()));
    if act.is_some() || shut || m.should_close() {
        *s = Search::default();
        ctx.memory_mut(|m| m.surrender_focus(id.with("words")));
    }
    match act {
        Some(Act::Go(to)) => app.core.go(to),
        Some(Act::Do(f)) => app.core.tell.call(f),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same names and the same words as in the Python tool, and its answers.
    #[test]
    fn words_find_names_as_before() {
        let cases: [(&str, &str, &str, Option<usize>); 14] = [
            ("bmw", "BMW M5", "BMWM5", Some(0)), ("m5", "BMW M5", "BMWM5", Some(1)), ("mw", "BMW M5", "", Some(2)), ("5 bmw", "BMW M5", "", Some(2)),
            ("skin", "BMWM5_SKIN3", "CARS/TEXTURES.tex", Some(1)), ("textures", "BMWM5_SKIN3", "CARS/TEXTURES.tex", Some(3)),
            ("bmw tex", "BMWM5_SKIN3", "CARS/TEXTURES.tex", Some(3)), ("моди", "Правки и моды › Моды", "", None), ("моды", "Правки и моды › Моды", "", Some(1)),
            ("ealogo", "INTRO/EALOGO_EN.AVI", "", Some(1)), ("zzz", "BMW M5", "BMWM5", None), ("физ", "BMW M5: физика", "BMWM5", Some(1)),
            ("elise физика", "Lotus Elise: физика", "ELISE", Some(2)), ("ctrl", "Сохранить в игру", "Ctrl+S", Some(3)),
        ];
        for (q, label, detail, want) in cases {
            assert_eq!(score(&q.to_uppercase(), &label.to_uppercase(), &detail.to_uppercase()), want, "{q} in {label}");
        }
    }
    fn item(label: &str, kind: Kind, detail: &str) -> Item {
        Item::new(label.into(), kind, detail.into(), Act::Go(Go::To(Page::Home)))
    }
    #[test]
    fn the_nearest_names_come_first() {
        let all = [item("BMWM5_SKIN3", Kind::Texture, "CARS/TEXTURES.tex"), item("BMW M5: physics", Kind::Car, "BMWM5"), item("BMW M5", Kind::Car, "BMWM5"),
                   item("Engine: BMW M5", Kind::Sound, "BMWM5"), item("Cars", Kind::Page, ""), item("Save to game", Kind::Command, "Ctrl+S")];
        let names = |q: &str| find(q, &all).into_iter().map(|k| &all[k].label[..]).collect::<Vec<_>>();
        assert_eq!(names("bmw"), ["BMW M5", "BMW M5: physics", "BMWM5_SKIN3", "Engine: BMW M5"]);
        assert_eq!(names("m5 phy"), ["BMW M5: physics"]);
        assert_eq!(names("car"), ["Cars", "BMWM5_SKIN3"]);
        assert_eq!(names("  "), ["Cars", "Save to game"]);
        assert_eq!(names("nothing like it"), [] as [&str; 0]);
    }
    #[test]
    fn no_more_than_two_hundred() {
        let all: Vec<Item> = (0..500).map(|i| item(&format!("WHEEL{i}"), Kind::Texture, "")).collect();
        assert_eq!(find("wheel", &all).len(), MOST);
        assert_eq!(all[find("wheel", &all)[0]].label, "WHEEL0");
    }
}
