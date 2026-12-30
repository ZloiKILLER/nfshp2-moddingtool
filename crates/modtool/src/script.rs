//! The window driven by a script, for the checks (feature "check"): MODTOOL_SCRIPT names a file with a command a line. The
//! labels are those a screen reader hears. What it did goes to the error stream; an expectation that is not met makes the
//! program's code 1.
//!
//!     page Cars           as from the side menu           size 1366 768
//!     click LABEL         (LABEL#2: the second such)      dclick, right: the same; click scrolls to it
//!     at LABEL 0.5 0.2    clicks a place of it            drag LABEL 80 -20 [right|middle]
//!     wheel LABEL 3       ctrl+click LABEL                type TEXT        key Ctrl+S
//!     answer PATH|PATH    what the next file question answers              drop PATH|PATH
//!     {Settings}          a text of the window, in the language it speaks
//!     idle                till no job runs                wait 0.5
//!     expect TEXT         some label has it               absent TEXT
//!     cut NAME            tells the texts in view that end in …, run out of their place or into one another
//!     shot NAME           NAME.png in MODTOOL_SHOTS       dump             quit

use crate::app::{App, Go, Page, SECTIONS};
use eframe::egui::accesskit::{Action, ActionRequest, TreeId};
use eframe::egui::{self, Context, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, TouchPhase, ViewportCommand, pos2, vec2};
use hp2::pic::Pic;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
struct Node {
    text: String,
    rect: Rect,
    on: bool,
    role: String,
    id: egui::accesskit::NodeId,
}
/// A text as it is painted, and the place it may take.
struct Painted {
    text: String,
    rect: Rect,
    clip: Rect,
    /// It ends in … for want of room.
    elided: bool,
}
fn painted(shape: &egui::Shape, clip: Rect, out: &mut Vec<Painted>) {
    match shape {
        egui::Shape::Text(t) => {
            let rect = Rect::from_min_size(t.pos, vec2(0.0, 0.0)).union(t.galley.mesh_bounds.translate(t.pos.to_vec2()));
            // (what is scrolled away is not looked at)
            if rect.width() > 0.0 && clip.y_range().contains(rect.center().y) && clip.x_range().intersection(rect.x_range()).span() > 0.0 {
                out.push(Painted { text: t.galley.text().to_string(), rect: t.galley.mesh_bounds.translate(t.pos.to_vec2()), clip, elided: t.galley.elided });
            }
        }
        egui::Shape::Vec(all) => all.iter().for_each(|s| painted(s, clip, out)),
        _ => {}
    }
}
#[derive(Debug)]
struct File(PathBuf);
impl egui::DroppedFile for File {
    fn path(&self) -> &std::path::Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}
pub struct Script {
    lines: VecDeque<(usize, String)>,
    /// Events of the pictures to come.
    events: VecDeque<Vec<Event>>,
    dropped: Vec<PathBuf>,
    nodes: Vec<Node>,
    painted: Vec<Painted>,
    at: Pos2,
    /// Pictures since the last command.
    calm: u32,
    until: Option<Instant>,
    since: Instant,
    shot: Arc<AtomicBool>,
    failed: bool,
    ready: bool,
    /// What the next command presses has been brought into view.
    seen: bool,
}
impl Default for Script {
    fn default() -> Script {
        let text = std::env::var("MODTOOL_SCRIPT").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let lines = text.lines().map(str::trim).enumerate().filter(|l| !l.1.is_empty() && !l.1.starts_with('#')).map(|(i, l)| (i + 1, l.to_string())).collect();
        Script {
            lines, events: VecDeque::new(), dropped: Vec::new(), nodes: Vec::new(), painted: Vec::new(), at: Pos2::ZERO, calm: 0, until: None, since: Instant::now(),
            shot: Arc::default(), failed: false, ready: false, seen: false,
        }
    }
}
impl Script {
    pub fn give(&mut self, raw: &mut RawInput) {
        // the real mouse is another desktop's
        raw.events.retain(|e| !matches!(e, Event::PointerGone | Event::PointerMoved(_)));
        raw.focused = true;
        if let Some(e) = self.events.pop_front() {
            let held = e.iter().rev().find_map(|e| match e {
                Event::PointerButton { modifiers, .. } | Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            });
            raw.events.push(Event::ModifiersChanged(held.unwrap_or_default()));
            raw.events.extend(e);
        }
        raw.dropped_files.extend(self.dropped.drain(..).map(|p| Arc::new(File(p)) as egui::DroppedFileHandle));
    }
    pub fn take(&mut self, out: &mut egui::FullOutput) {
        self.painted.clear();
        out.shapes.iter().for_each(|s| painted(&s.shape, s.clip_rect, &mut self.painted));
        let Some(tree) = &out.platform_output.accesskit_update else { return };
        self.nodes = tree.nodes.iter().filter_map(|(id, n)| {
            let b = n.bounds()?;
            // an empty field goes by the name beside it
            let by = || n.labelled_by().first().and_then(|id| tree.nodes.iter().find(|x| x.0 == *id)).and_then(|x| x.1.label().or_else(|| x.1.value()));
            let text = n.label().or_else(|| n.value()).filter(|t| !t.is_empty()).or_else(by).unwrap_or_default().to_string();
            let rect = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
            (!text.is_empty()).then(|| Node { text, rect, on: !n.is_disabled(), role: format!("{:?}", n.role()), id: *id })
        }).collect();
    }
    fn find(&self, label: &str) -> Result<Node, String> {
        let (name, n) = label.rsplit_once('#').and_then(|(a, b)| Some((a, b.parse::<usize>().ok()?))).unwrap_or((label, 1));
        let ways: [&dyn Fn(&str) -> bool; 3] = [&|t| t == name, &|t| t.starts_with(name), &|t| t.contains(name)];
        for way in ways {
            let all: Vec<&Node> = self.nodes.iter().filter(|x| way(&x.text)).collect();
            // what can be pressed before a field (and the text in it) of the same words, a field before a text
            let rank = |x: &Node| match &x.role[..] { "Label" => 2, "TextInput" | "TextRun" => 1, _ => 0 };
            let first = all.iter().map(|x| rank(x)).min();
            let mut all: Vec<&Node> = all.into_iter().filter(|x| Some(rank(x)) == first).collect();
            if label != name {
                // as they are read: line by line
                all.sort_by_key(|n| (n.rect.top().round() as i32, n.rect.left().round() as i32));
            }
            if n <= all.len() {
                let x = all.remove(n - 1);
                return if x.on { Ok(x.clone()) } else { Err(format!("{label:?} is off")) };
            }
        }
        Err(format!("no {label:?} in the window"))
    }
    fn press(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        let e = |pressed| Event::PointerButton { pos: at, button, pressed, modifiers };
        self.at = at;
        self.events.extend([vec![Event::PointerMoved(at)], vec![e(true)], vec![e(false)], vec![]]);
    }
    fn fail(&mut self, line: usize, why: &str) {
        eprintln!("line {line}: FAIL {why}");
        self.failed = true;
    }
}

/// {English} in a line: the window's own word for it.
fn in_its_language(line: &str) -> String {
    let Some((a, (b, c))) = line.split_once('{').and_then(|(a, x)| Some((a, x.split_once('}')?))) else { return line.into() };
    format!("{a}{}{c}", crate::lang::say(&hp2::Line::new(b.to_string(), Vec::new())))
}
fn out_of_view(ctx: &Context, x: &Node) -> bool {
    // SAFETY: (of the entropy alone) the id was made of this one
    let id = unsafe { egui::Id::from_high_entropy_bits(x.id.0) };
    ctx.read_response(id).is_some_and(|r| r.sense.senses_click() && !r.interact_rect.contains(x.rect.center()))
}

pub fn step(app: &mut App, ctx: &Context) {
    if !app.script.ready {
        app.script.ready = true;
        ctx.enable_accesskit();
        ctx.set_embed_viewports(true);
    }
    ctx.request_repaint();
    let s = &mut app.script;
    s.calm += 1;
    if !s.events.is_empty() || !s.dropped.is_empty() || s.shot.load(Relaxed) {
        s.calm = 0;
        return;
    }
    if s.until.is_some_and(|t| Instant::now() < t) || s.calm < 3 {
        return;
    }
    s.until = None;
    let Some((n, line)) = s.lines.front().cloned() else { return };
    let line = in_its_language(&line);
    let (cmd, rest) = line.split_once(' ').unwrap_or((&line, ""));
    let rest = rest.trim();
    if cmd == "idle" || cmd == "expect" || cmd == "click" {
        // a job may still run, and a window may still be on its way
        let late = s.since.elapsed() > Duration::from_secs(if cmd == "idle" { 60 } else { 4 });
        let wait = match cmd {
            "idle" => app.core.job.is_some() || s.calm < 8,
            "expect" => !s.nodes.iter().any(|x| x.text.contains(rest)),
            _ => s.find(rest).is_err(),
        };
        if wait && !late {
            return;
        }
        if wait && cmd == "idle" {
            s.fail(n, "a job still runs after a minute");
        }
    }
    // what a list has scrolled away is brought into view first, as a hand does: a click there would press something else
    if cmd == "click" && !std::mem::replace(&mut s.seen, true) && let Ok(x) = s.find(rest) && out_of_view(ctx, &x) {
        s.events.push_back(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::ScrollIntoView, target_tree: TreeId::ROOT, target_node: x.id, data: None,
        })]);
        s.until = Some(Instant::now() + Duration::from_millis(300)); // (the list glides there)
        s.calm = 0;
        return;
    }
    s.seen = false;
    s.lines.pop_front();
    s.calm = 0;
    eprintln!("{n}: {line}");
    let mut fail: Option<String> = None;
    let mut button = |s: &mut Script, label: &str, b, m, twice: bool| match s.find(label) {
        Ok(x) => (0..1 + twice as i32).for_each(|_| s.press(x.rect.center(), b, m)),
        Err(e) => fail = Some(e),
    };
    match cmd {
        "page" => match SECTIONS.iter().flat_map(|s| s.pages.iter().map(|p| p.0)).chain([Page::Files]).find(|p| p.name() == rest) {
            Some(p) => app.core.go(Go::To(p)),
            None => fail = Some("no such page".into()),
        },
        "size" => {
            let v: Vec<f32> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
            // (a screen smaller than this one: smaller than the window may be here)
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(100.0, 100.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(v[0], v[1])));
            s.until = Some(Instant::now() + Duration::from_millis(400));
        }
        "click" => button(s, rest, PointerButton::Primary, Modifiers::NONE, false),
        "ctrl+click" => button(s, rest, PointerButton::Primary, Modifiers::COMMAND | Modifiers::CTRL, false),
        "shift+click" => button(s, rest, PointerButton::Primary, Modifiers::SHIFT, false),
        "dclick" => button(s, rest, PointerButton::Primary, Modifiers::NONE, true),
        "right" => button(s, rest, PointerButton::Secondary, Modifiers::NONE, false),
        "at" | "drag" | "wheel" => {
            let mut words: Vec<&str> = rest.split(' ').collect();
            let which = match words.last() {
                Some(&"right") => PointerButton::Secondary,
                Some(&"middle") => PointerButton::Middle,
                _ => PointerButton::Primary,
            };
            if which != PointerButton::Primary {
                words.pop();
            }
            let mut v = Vec::new();
            while v.len() < if cmd == "wheel" { 1 } else { 2 } {
                v.insert(0, words.pop().and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0));
            }
            match s.find(&words.join(" ")) {
                Err(e) => fail = Some(e),
                Ok(x) if cmd == "at" => s.press(x.rect.min + x.rect.size() * vec2(v[0], v[1]), which, Modifiers::NONE),
                Ok(x) => {
                    let c = x.rect.center();
                    s.at = c;
                    s.events.push_back(vec![Event::PointerMoved(c)]);
                    if cmd == "wheel" {
                        s.events.push_back(vec![Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, v[0]), phase: TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE }]);
                    } else {
                        let e = |pos, pressed| Event::PointerButton { pos, button: which, pressed, modifiers: Modifiers::NONE };
                        let to = c + vec2(v[0], v[1]);
                        s.events.extend([vec![e(c, true)], vec![Event::PointerMoved(c + (to - c) * 0.5)], vec![Event::PointerMoved(to)], vec![e(to, false)]]);
                    }
                    s.events.push_back(vec![]);
                }
            }
        }
        "type" => s.events.push_back(vec![Event::Text(rest.into())]),
        "key" => {
            let mut m = Modifiers::NONE;
            let mut key = None;
            for w in rest.split('+') {
                match w {
                    "Ctrl" => (m.ctrl, m.command) = (true, true),
                    "Shift" => m.shift = true,
                    "Alt" => m.alt = true,
                    k => key = Key::from_name(k),
                }
            }
            match key {
                Some(key) => for pressed in [true, false] {
                    s.events.push_back(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m }]);
                },
                None => fail = Some("no such key".into()),
            }
        }
        "answer" => app.core.answers.push_back(rest.split('|').map(PathBuf::from).collect()),
        "drop" => s.dropped = rest.split('|').map(PathBuf::from).collect(),
        "wait" => s.until = Some(Instant::now() + Duration::from_secs_f64(rest.parse().unwrap_or(0.5))),
        "idle" => {}
        "expect" => if !s.nodes.iter().any(|x| x.text.contains(rest)) {
            fail = Some("it is not there".into());
        },
        "absent" => if let Some(x) = s.nodes.iter().find(|x| x.text.contains(rest)) {
            fail = Some(format!("it is there: {:?}", x.text));
        },
        "shot" => {
            let to = PathBuf::from(std::env::var("MODTOOL_SHOTS").unwrap_or_default()).join(format!("{rest}.png"));
            let flag = s.shot.clone();
            flag.store(true, Relaxed);
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |im| {
                let [w, h] = im.resolution();
                let p = Pic { w, h, px: im.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect() };
                if let Err(e) = p.write_png(&to) {
                    eprintln!("{}: {e}", to.display());
                }
                flag.store(false, Relaxed);
            })));
        }
        "dump" => for x in &s.nodes {
            eprintln!("    {:<14} {:>5.0} {:>5.0} {:>5.0} {:>4.0}{} {:?}", x.role, x.rect.left(), x.rect.top(), x.rect.width(), x.rect.height(), if x.on { "" } else { " off" }, x.text);
        },
        "cut" => {
            for (i, x) in s.painted.iter().enumerate() {
                let past = (x.rect.right() - x.clip.right()).max(x.clip.left() - x.rect.left());
                let into = s.painted[i + 1..].iter().find(|y| {
                    let both = x.rect.intersect(x.clip).intersect(y.rect.intersect(y.clip));
                    // (what lies under a dialog has another place)
                    x.clip == y.clip && both.width() > 2.0 && both.height() > 5.0 && x.text != y.text
                });
                let why = if x.elided { "…".into() } else if past > 1.5 { format!("{past:.0} past") } else if let Some(y) = into { format!("over {:?}", y.text) } else { continue };
                eprintln!("    cut | {rest} | {why} | {:?}", x.text);
            }
        }
        // the other windows as windows of their own, as the player has them
        "embed" => ctx.set_embed_viewports(rest != "off"),
        "close" => ctx.send_viewport_cmd(ViewportCommand::Close),
        "quit" => {
            eprintln!("{}", if s.failed { "FAILED" } else { "done" });
            std::process::exit(s.failed as i32);
        }
        _ => fail = Some("no such command".into()),
    }
    if let Some(why) = fail {
        app.script.fail(n, &why);
    }
    app.script.since = Instant::now();
}
