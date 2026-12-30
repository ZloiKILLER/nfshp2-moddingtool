//! A track in a window of its own, in up to four views at once: a map from above, free cameras and the driver's seat, each
//! with its layers: the scene as the game draws it, the collision the cars drive on, the lanes and the marks. The driver
//! drives on the collision; a right click on a map puts it there.

use crate::app::{Core, Pick};
use crate::lang::{say, tr};
use crate::settings::Settings;
use crate::t;
use crate::theme::{BODY, SMALL, bold, font, p};
use crate::ui;
use crate::view::{Drawn, Eye, Lens, Orbit, Shot, keys, paint, wheel};
use eframe::egui::{self, Align, Color32, ComboBox, Context, CornerRadius, Id, Key, Layout, Mesh, Modifiers, PointerButton, Pos2, Rect,
                   RichText, Sense, Shape, Stroke, StrokeKind, Ui, vec2};
use hp2::scene::{self, LANES, Scene};
use hp2::track::{self, Camera, Direction, Ground, Route, TERRAINS, Track};
use hp2::vec3::{V3, add, cross, dot, mul, norm, sub};
use hp2::{Line, Res, assets, line, stage};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// A driver's eye over the road, metres, and the highest kerb a car climbs.
const EYE: f64 = 1.15;
const STEP: f64 = 1.2;
const LAYERS: [(&str, &str); 4] = [("scene", "Scene"), ("collision", "Collision"), ("lanes", "Lanes"), ("marks", "Marks")];
const MARKS: [(&str, &str); 4] = [("grid", "Starting grids"), ("lines", "Start lines and split points"), ("cameras", "Replay cameras"),
                                  ("areas", "Camera trigger zones (map views)")];
const GRID: [f64; 3] = [1.0, 0.69, 0.13];
const PALE: [f64; 3] = [0.75, 0.75, 0.78];
const VIOLET: [f64; 3] = [0.82, 0.45, 1.0];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Top,
    Free,
    Driver,
}
const KINDS: [(Kind, &str, &str); 3] = [(Kind::Top, "top", "Top"), (Kind::Free, "free", "Free"), (Kind::Driver, "driver", "Driver")];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Across {
    Start(Direction),
    Split,
}

/// A mark: flat pieces and lines of one colour.
struct Mark {
    /// Of MARKS.
    kind: usize,
    colour: [f64; 3],
    alpha: f64,
    width: f32,
    fill: Vec<[V3; 3]>,
    lines: Vec<[V3; 2]>,
}
/// What the window shows of a track, put together on a job's thread.
pub struct Scenes {
    /// The turn of the game's files, and the track.
    pub of: (u64, String),
    name: Line,
    scene: Arc<Scene>,
    from: (V3, f64),
    ground: Ground,
    walls: [Arc<Scene>; 4],
    lanes: [Arc<Scene>; 4],
    /// Forward's and backward's.
    places: [Vec<[f64; 3]>; 2],
    marks: [Vec<Mark>; 2],
    marks3d: [Vec<(usize, Arc<Scene>)>; 2],
    routes: Vec<Route>,
    cameras: Vec<Camera>,
    /// Those in the world.
    seen: usize,
    lo: [f64; 2],
    hi: [f64; 2],
}
const BOTH: [Direction; 2] = [Direction::Forward, Direction::Backward];

impl Scenes {
    pub fn read(data: &Path, path: &Path, of: (u64, String), name: Line) -> Res<Scenes> {
        let buf = stage::read(path)?;
        let t = Track::read(&buf)?;
        let pics = assets::Pictures::of_track(data, &of.1)?;
        let scene = Arc::new(scene::of_track(&t, &pics));
        let (ground, routes, markers) = (Ground::read(&buf)?, track::read_routes(&buf)?, track::read_markers(&buf)?);
        let cameras = track::read_cameras(&buf)?;
        let c = scene::of_collision(&ground);
        let from = scene::over_track(&t);
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for v in ground.polygons.iter().flat_map(|p| p.corners()) {
            (0..2).for_each(|i| (lo[i], hi[i]) = (lo[i].min(v[i]), hi[i].max(v[i])));
        }
        if ground.polygons.is_empty() {
            let half = from.1 / 2.4;
            (lo, hi) = ([from.0[0] - half, from.0[1] - half], [from.0[0] + half, from.0[1] + half]);
        }
        let places = BOTH.map(|d| track::start_places(&markers, d));
        let height = |x, y| ground.elevation(x, y, None).map_or(0.0, |g| g.0);
        let across = across_lines(&markers, &routes, &height);
        let marks = BOTH.map(|d| marks(d, &places, &across, &cameras, &height));
        let marks3d = [0, 1].map(|d| marks[d].iter().filter(|m: &&Mark| MARKS[m.kind].0 != "areas").flat_map(|m| {
            let fill = Scene::of_triangles(m.fill.iter().copied(), m.colour, m.alpha.min(0.999) * if m.lines.is_empty() { 1.0 } else { 0.45 });
            let lines = Scene::of_lines(m.lines.iter().copied(), m.colour, m.alpha.min(0.999), m.width);
            [(m.kind, Arc::new(fill)), (m.kind, Arc::new(lines))]
        }).filter(|s| !s.1.corners.is_empty()).collect());
        Ok(Scenes {
            of, name, scene, from, walls: [c.ground, c.walls, c.glass, c.edges].map(Arc::new), lanes: scene::of_lanes(&routes).map(Arc::new),
            places, marks, marks3d, routes, seen: cameras.iter().filter(|c| in_world(c)).count(), cameras, ground, lo, hi,
        })
    }
}
fn in_world(c: &Camera) -> bool {
    c.in_world() && !c.eye.is_empty()
}
/// The start lines and the split points as lines across the road, by the nearest racing route's point (its direction and the
/// road's width there); a short cross where no route is near.
fn across_lines(markers: &track::Markers, routes: &[Route], height: &dyn Fn(f64, f64) -> f64) -> Vec<(Across, V3, V3)> {
    let mut out = Vec::new();
    for (name, kind) in [("ForwardStartLine", Across::Start(Direction::Forward)), ("BackwardStartLine", Across::Start(Direction::Backward)),
                         ("SplitTimeBoundary1", Across::Split), ("SplitTimeBoundary2", Across::Split)] {
        for &(_, x, y) in markers.get(name).into_iter().flatten() {
            let (x, y) = (x as f64, y as f64);
            let far = |q: &track::RoutePoint| (q.at[0] - x).powi(2) + (q.at[1] - y).powi(2);
            let near = routes.iter().filter(|r| !r.traffic && r.points.len() > 1).flat_map(|r| &r.points).min_by(|a, b| far(a).total_cmp(&far(b)));
            match near.filter(|q| far(q) < 1600.0) {
                Some(q) => out.push((kind, q.aside(-q.left), q.aside(q.right))),
                None => {
                    let z = height(x, y);
                    out.extend([(kind, [x - 6.0, y, z], [x + 6.0, y, z]), (kind, [x, y - 6.0, z], [x, y + 6.0, z])]);
                }
            }
        }
    }
    out
}
/// The starting grids (the race's direction bright), the lines across the road, the replay's cameras: their eye's path, where
/// one looks, and the area that calls it in.
fn marks(here: Direction, places: &[Vec<[f64; 3]>; 2], across: &[(Across, V3, V3)], cameras: &[Camera], height: &dyn Fn(f64, f64) -> f64) -> Vec<Mark> {
    const LIFT: f64 = 0.2;
    let mut out = Vec::new();
    let new = |kind, colour, alpha, width| Mark { kind, colour, alpha, width, fill: Vec::new(), lines: Vec::new() };
    let mut areas = new(3, VIOLET, 0.10, 1.0);
    for c in cameras.iter().filter(|c| in_world(c)) {
        for f in &c.faces {
            let at = f.map(|k| usize::try_from(k).ok().and_then(|k| c.area.get(k)));
            if let [Some(a), Some(b), Some(d)] = at {
                areas.fill.push([a, b, d].map(|q| [q[0], q[1], 0.0]));
            }
        }
    }
    out.push(areas);
    for (d, all) in BOTH.iter().zip(places) {
        let bright = *d == here;
        let mut m = if bright { new(0, GRID, 0.85, 2.0) } else { new(0, PALE, 0.45, 1.0) };
        for &[x, y, h] in all {
            let z = height(x, y) + LIFT;
            let ([fx, fy], [sx, sy]) = ([h.cos(), h.sin()], [h.sin(), -h.cos()]);
            let at = |f: f64, s: f64| [x + fx * f + sx * s, y + fy * f + sy * s, z];
            let c = [at(2.3, 1.0), at(2.3, -1.0), at(-2.3, -1.0), at(-2.3, 1.0)];
            m.fill.extend([[c[0], c[1], c[2]], [c[0], c[2], c[3]], [at(3.5, 0.0), c[0], c[1]]]);
            m.lines.extend((0..4).map(|i| [c[i], c[(i + 1) % 4]]));
        }
        out.push(m);
    }
    for (kind, a, b) in across {
        let mut m = match kind {
            Across::Split => new(1, [0.3, 0.9, 1.0], 0.95, 3.0),
            Across::Start(d) if *d == here => new(1, [1.0; 3], 1.0, 3.0),
            _ => new(1, [0.7, 0.7, 0.72], 0.6, 3.0),
        };
        m.lines.push([*a, *b].map(|v| add(v, [0.0, 0.0, LIFT])));
        out.push(m);
    }
    let (mut paths, mut eyes, mut looks) = (new(2, VIOLET, 0.9, 2.0), new(2, VIOLET, 0.9, 2.0), new(2, VIOLET, 0.45, 1.0));
    for c in cameras.iter().filter(|c| in_world(c)) {
        paths.lines.extend(c.eye.windows(2).map(|w| [w[0], w[1]]));
        let q = [[-1.5, -1.5], [1.5, -1.5], [1.5, 1.5], [-1.5, 1.5]].map(|d| add(c.eye[0], [d[0], d[1], 0.0]));
        eyes.fill.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
        if c.kind == 2 {
            looks.lines.extend(c.eye.iter().zip(&c.look).map(|(a, b)| [*a, *b]));
        }
    }
    out.extend([paths, eyes, looks]);
    out
}

// ---- the window --------------------------------------------------------------------------------------------------------------

struct Pane {
    kind: Kind,
    layers: [bool; 4],
    /// A free view's eye.
    orbit: Orbit,
    /// A map's middle, and its metres a point.
    mid: [f64; 2],
    scale: f64,
    /// The map shows the whole track, whatever its size, until it is moved.
    whole: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Driver {
    at: V3,
    yaw: f64,
    pitch: f64,
    speed: f64,
    /// The road's height under it, while it drives on the collision.
    feet: Option<f64>,
}
pub struct Viewer {
    s: Arc<Scenes>,
    panes: [Pane; 4],
    active: usize,
    one: bool,
    here: Direction,
    place: usize,
    lanes: [bool; 4],
    marks: [bool; 4],
    wire: bool,
    measure: bool,
    ruler: Vec<V3>,
    picked: Option<usize>,
    driver: Driver,
    pub status: String,
}

impl Viewer {
    pub fn new(s: Arc<Scenes>, settings: &Settings) -> Viewer {
        let kept = settings.value("track_view").cloned().unwrap_or_default();
        let has = |v: &Value, k: &str| v.as_array().is_some_and(|a| a.iter().any(|x| x == k));
        let first: [(Kind, [bool; 4]); 4] = [(Kind::Top, [true, false, true, true]), (Kind::Free, [true, false, false, false]),
                                             (Kind::Driver, [true, false, false, false]), (Kind::Driver, [false, true, true, false])];
        let panes = std::array::from_fn(|i| {
            let (mut kind, mut layers) = first[i];
            let k = &kept["panes"][i];
            if let Some(known) = KINDS.iter().find(|x| k[0] == x.1) {
                (kind, layers) = (known.0, LAYERS.map(|l| has(&k[1], l.0)));
            }
            Pane { kind, layers, orbit: Orbit::default(), mid: [0.0; 2], scale: 1.0, whole: true }
        });
        let on = |key: &str, k: &str, unless: bool| if kept[key].is_array() { has(&kept[key], k) } else { unless };
        let mut v = Viewer {
            active: kept["active"].as_u64().unwrap_or(0).min(3) as usize, one: kept["layout"] == "one", here: Direction::Forward, place: 0,
            lanes: LANES.map(|l| on("lanes", l.0, true)), marks: MARKS.map(|m| on("marks", m.0, m.0 != "areas")), wire: false, measure: false,
            ruler: Vec::new(), picked: None, driver: Driver { at: [0.0; 3], yaw: 0.0, pitch: -4.0, speed: 0.0, feet: None }, status: String::new(), panes, s,
        };
        v.overview();
        if !v.take_place() {
            let of = |traffic: bool| v.s.routes.iter().find(|r| (!r.traffic || traffic) && !r.points.is_empty());
            let (at, h) = of(false).or(of(true)).map_or((v.s.from.0, 0.0), |r| (r.points[0].at, r.points[0].dir[1].atan2(r.points[0].dir[0])));
            v.put_driver(at[0], at[1], Some(h));
        }
        v
    }
    fn remember(&self, core: &mut Core) {
        let names = |on: &[bool], of: &[&str]| on.iter().zip(of).filter(|x| *x.0).map(|x| x.1.to_string()).collect::<Vec<_>>();
        let panes: Vec<Value> = self.panes.iter().map(|q| {
            json!([KINDS.iter().find(|k| k.0 == q.kind).unwrap().1, names(&q.layers, &LAYERS.map(|l| l.0))])
        }).collect();
        core.settings.set("track_view", json!({
            "layout": if self.one { "one" } else { "four" }, "active": self.active, "panes": panes,
            "lanes": names(&self.lanes, &LANES.map(|l| l.0)), "marks": names(&self.marks, &MARKS.map(|m| m.0)),
        }));
    }
    fn overview(&mut self) {
        for q in &mut self.panes {
            q.orbit = Orbit { target: self.s.from.0, dist: self.s.from.1, pitch: 35.0, extent: self.s.from.1, ..Orbit::default() };
            q.whole = true;
        }
    }
    /// False: it was closed.
    pub fn show(&mut self, core: &mut Core, ctx: &Context) -> bool {
        let many = |n: usize| {
            let s = n.to_string();
            s.bytes().enumerate().flat_map(|(i, c)| (i > 0 && (s.len() - i) % 3 == 0).then_some(',').into_iter().chain([c as char])).collect::<String>()
        };
        let s = &self.s;
        let title = t!("%s  —  %s triangles  ·  %s collision polygons  ·  %d routes, %d of them traffic", s.name.clone(), many(s.scene.triangles()),
                       many(s.ground.polygons.len()), s.routes.len(), s.routes.iter().filter(|r| r.traffic).count());
        ui::window(ctx, Id::unique("track viewer"), &title, vec2(1240.0, 800.0), |ui| self.ui(core, ui))
    }
    fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) && self.ruler.pop().is_some() {
            self.say_ruler();
        }
        // Escape takes the ruler and what was clicked away first, and closes the window when there is nothing of them
        if (!self.ruler.is_empty() || self.picked.is_some()) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            (self.ruler, self.picked) = (Vec::new(), None);
            self.status.clear();
        }
        self.drive(ui);
        self.bar(core, ui);
        egui::Panel::bottom("track viewer's foot").show_separator_line(false).frame(egui::Frame::NONE).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add_space(4.0);
            self.legend(ui);
            let g = ui::cut(ui, &self.status, font(BODY), ui.available_width(), p().fg);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &self.status));
            ui.painter().galley(r.min, g, p().fg);
            ui::cut_label(ui, &self.help());
        });
        ui::rest(ui, |ui| {
            let all = ui.available_rect_before_wrap();
            let half = (all.size() - vec2(5.0, 5.0)) / 2.0;
            for i in 0..4 {
                if self.one && i != self.active {
                    continue;
                }
                let at = Rect::from_min_size(all.min + vec2((i % 2) as f32, (i / 2) as f32) * (half + vec2(5.0, 5.0)), half);
                self.pane(core, ui, i, if self.one { all } else { at });
            }
        });
    }
    fn help(&self) -> String {
        if self.measure {
            return tr("Measuring: click to add a point   Backspace: remove the last point   Esc: clear").into();
        }
        let text = match self.panes[self.active].kind {
            Kind::Top => "Map: drag to pan   Wheel: zoom   W A S D: move   Right-click: place the driver",
            Kind::Free => "Left drag: rotate   Wheel or right drag: zoom   Middle drag: pan   W A S D Q E: fly (Shift: faster)",
            Kind::Driver if self.driver.feet.is_some() => "Driver: W accelerate   S brake/reverse   A D steer   Shift: more power   Left drag: look around",
            Kind::Driver => "Driver: W A S D move   Q E down/up   Shift: faster   Left drag: look around",
        };
        [tr(text), tr("   ·   Click: inspect"), tr("   ·   Double-click: one view / four views")].concat()
    }
    fn bar(&mut self, core: &mut Core, ui: &mut Ui) {
        let gap = |ui: &mut Ui| {
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(4.0);
        };
        ui.horizontal_wrapped(|ui| {
            if ui::choice(ui, &mut self.one, &[(true, "1 view"), (false, "4 views")], false) {
                self.remember(core);
            }
            gap(ui);
            ui.label(RichText::new(tr("Direction")).color(p().muted));
            if ui::choice(ui, &mut self.here, &[(Direction::Forward, "Forward"), (Direction::Backward, "Backward")], false) {
                self.place = 0;
            }
            gap(ui);
            ui.label(RichText::new(tr("Grid position")).color(p().muted));
            let n = self.s.places[self.here as usize].len();
            ComboBox::from_id_salt("place").width(44.0).selected_text(if n > 0 { (self.place + 1).to_string() } else { String::new() }).show_ui(ui, |ui| {
                (0..n).for_each(|k| _ = ui.selectable_value(&mut self.place, k, (k + 1).to_string()));
            });
            if ui::small(ui, "Go there") {
                if !self.take_place() {
                    self.status = t!("this track has no %s starting grid", line!(if self.here == Direction::Forward { "forward" } else { "backward" }));
                } else if let Some(i) = (0..4).find(|i| self.panes[*i].kind == Kind::Driver && (!self.one || *i == self.active)) {
                    self.active = i;
                }
            }
            let mut on = self.driver.feet.is_some();
            if ui::check(ui, &mut on, "Drive on collision") {
                self.collide(on);
            }
            gap(ui);
            let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            egui::containers::menu::MenuButton::new(tr("Show")).config(config).ui(ui, |ui| {
                let mut hit = false;
                ui::small_muted(ui, tr("Lanes layer"));
                for (i, l) in LANES.iter().enumerate() {
                    hit |= ui::check(ui, &mut self.lanes[i], l.1);
                }
                ui.separator();
                ui::small_muted(ui, tr("Marks layer"));
                for (i, m) in MARKS.iter().enumerate() {
                    let n = if m.0 == "cameras" { format!(" ({})", self.s.seen) } else { String::new() };
                    hit |= ui.checkbox(&mut self.marks[i], tr(m.1).to_string() + &n).changed();
                }
                ui.separator();
                ui::check(ui, &mut self.wire, "Wireframe");
                if hit {
                    self.remember(core);
                }
            });
            if ui::small(ui, "Overview") {
                self.overview();
            }
            gap(ui);
            if ui::part(ui, tr("Measure"), self.measure, true, None).clicked() {
                self.measure = !self.measure;
                self.ruler.clear();
            }
            if ui::small(ui, "Export OBJ…") {
                self.export(core);
            }
        });
    }
    fn legend(&self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
            let swatch = |ui: &mut Ui, c: [f64; 3], name: &'static str, h: f32| {
                // (one thing, for a colour and its name to go to the next line together)
                let g = ui.painter().layout_no_wrap(tr(name).into(), font(SMALL), p().muted);
                let (r, resp) = ui.allocate_exact_size(vec2(24.0 + g.size().x, g.size().y), Sense::hover());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, tr(name)));
                let at = r.left_center() + vec2(7.0, 0.0);
                ui.painter().rect_filled(Rect::from_center_size(at, vec2(if h > 5.0 { 9.0 } else { 14.0 }, h)), 1.0, colour(c, 1.0));
                ui.painter().galley(r.min + vec2(18.0, 0.0), g, p().muted);
            };
            ui::head_line(ui, tr("LANES"));
            LANES.iter().for_each(|l| swatch(ui, l.2, l.1, 3.0));
            let mut n = [0usize; 256];
            self.s.ground.polygons.iter().for_each(|q| n[q.terrain as u8 as usize] += q.corners().len() - 2);
            let mut order: Vec<usize> = (0..TERRAINS.len()).filter(|t| n[*t] > 0).collect();
            order.sort_by_key(|t| std::cmp::Reverse(n[*t]));
            if !order.is_empty() {
                ui::head_line(ui, tr("COLLISION"));
                order.iter().take(9).for_each(|t| swatch(ui, scene::terrain_colour(*t as i8), TERRAINS[*t], 9.0));
            }
        });
    }

    // ---- a view --------------------------------------------------------------------------------------------------------------

    fn pane(&mut self, core: &mut Core, ui: &mut Ui, i: usize, at: Rect) {
        let on = i == self.active;
        let edge = if on { p().accent } else { p().border };
        ui.painter().rect(at, CornerRadius::ZERO, p().panel, Stroke::new(1.0, edge), StrokeKind::Inside);
        let inner = at.shrink(1.0);
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 25.0));
        let mut hit = false;
        let mut whole = false;
        let bar = &mut ui.new_child(egui::UiBuilder::new().id_salt(("pane", i)).max_rect(head.shrink2(vec2(6.0, 2.0))).layout(Layout::left_to_right(Align::Center)));
        bar.set_clip_rect(head);
        bar.spacing_mut().item_spacing.x = 3.0;
        bar.label(RichText::new((i + 1).to_string()).font(bold(BODY)).color(p().accent));
        let q = &mut self.panes[i];
        let was = q.kind;
        ComboBox::from_id_salt(("kind", i)).width(74.0).selected_text(tr(KINDS.iter().find(|k| k.0 == q.kind).unwrap().2)).show_ui(bar, |ui| {
            KINDS.iter().for_each(|k| _ = ui.selectable_value(&mut q.kind, k.0, tr(k.2)));
        });
        if q.kind != was {
            (q.whole, hit) = (true, true);
        }
        bar.add_space(4.0);
        for (k, l) in LAYERS.iter().enumerate() {
            if ui::part(bar, tr(l.1), q.layers[k], true, None).clicked() {
                (q.layers[k], hit) = (!q.layers[k], true);
            }
        }
        bar.with_layout(Layout::right_to_left(Align::Center), |ui| whole = ui::part(ui, if self.one { "⤡" } else { "⤢" }, false, true, Some(26.0)).clicked());
        let view = Rect::from_min_max(head.left_bottom(), inner.max);
        whole |= self.view(core, ui, i, view);
        if hit || whole {
            self.active = i;
            self.one ^= whole;
            self.remember(core);
        }
    }
    /// True: double-clicked.
    fn view(&mut self, core: &Core, ui: &mut Ui, i: usize, r: Rect) -> bool {
        let id = Id::unique(("track view", i));
        let resp = ui.interact(r, id, Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() || resp.secondary_clicked() {
            resp.request_focus();
            self.active = i;
        }
        if resp.has_focus() {
            let all = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(id, all));
        }
        let eye = self.steer(ui, i, r, &resp);
        let aspect = (r.width() / r.height().max(1.0)) as f64;
        let q = &self.panes[i];
        let top = q.kind == Kind::Top;
        let shot = Shot { scenes: self.scenes(q), eye, clear: p().gl, wire: self.wire, game: false, reflection: None, wide: false };
        paint(ui, &core.gpu, id, r, shot);
        let over = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let flat = |v: V3| r.center() + vec2(((v[0] - q.mid[0]) / q.scale) as f32, ((q.mid[1] - v[1]) / q.scale) as f32);
        if top {
            if q.layers[3] {
                self.flat_marks(&over, &flat);
            }
            self.flat_eyes(&over, &flat);
        }
        self.tools(&over, &eye, r, aspect);
        // what was clicked
        if let Some(m) = resp.interact_pointer_pos() {
            let (x, y) = (((m.x - r.left()) / r.width()) as f64, ((m.y - r.top()) / r.height()) as f64);
            let (from, way) = eye.ray(x, y, aspect);
            if resp.clicked() {
                let mut hit = self.pick(from, way);
                if top && hit.is_none() {
                    hit = Some((None, [from[0], from[1], self.height(from[0], from[1])]));
                }
                self.clicked(hit);
            } else if top && resp.secondary_clicked() {
                self.put_driver(from[0], from[1], None);
            }
        }
        resp.double_clicked() && !self.measure
    }
    fn scenes(&self, q: &Pane) -> Vec<Drawn> {
        let (s, top) = (&self.s, q.kind == Kind::Top);
        let mut out = Vec::new();
        if q.layers[0] {
            out.push(Drawn { excluded: self.here.excluded(), no_sky: top, ..Drawn::of(&s.scene) });
        }
        if q.layers[1] {
            let [ground, walls, glass, edges] = &s.walls;
            if q.layers[0] {
                out.push(Drawn { on_top: top, ..Drawn::of(glass) });
            } else {
                // the walls last and see-through: they would hide the road round the next bend
                out.extend([ground, edges, walls].map(Drawn::of));
            }
        }
        let mut lay = |scene: &Arc<Scene>| out.push(Drawn { on_top: top, ..Drawn::of(scene) });
        if q.layers[2] {
            [3, 1, 2, 0].into_iter().filter(|k| self.lanes[*k]).for_each(|k| lay(&s.lanes[k]));
        }
        if q.layers[3] && !top {
            s.marks3d[self.here as usize].iter().filter(|m| self.marks[m.0]).for_each(|m| lay(&m.1));
        }
        out
    }
    fn steer(&mut self, ui: &Ui, i: usize, r: Rect, resp: &egui::Response) -> Eye {
        let q = &mut self.panes[i];
        let d = resp.drag_delta();
        match q.kind {
            Kind::Free => {
                q.orbit.steer(ui, resp);
                q.orbit.eye((r.width() / r.height().max(1.0)) as f64)
            }
            Kind::Driver => {
                if resp.dragged_by(PointerButton::Primary) {
                    self.driver.yaw -= d.x as f64 * 0.3;
                    self.driver.pitch = (self.driver.pitch - d.y as f64 * 0.3).clamp(-85.0, 85.0);
                }
                let (y, e) = (self.driver.yaw.to_radians(), self.driver.pitch.to_radians());
                let to = add(self.driver.at, [e.cos() * y.cos(), e.cos() * y.sin(), e.sin()]);
                Eye::looking(self.driver.at, to, [0.0, 0.0, 1.0], Lens::Degrees(60.0), 0.1, 20000.0)
            }
            Kind::Top => {
                let size = [r.width() as f64, r.height() as f64];
                if q.whole {
                    q.mid = [0, 1].map(|k| (self.s.lo[k] + self.s.hi[k]) / 2.0);
                    q.scale = ((self.s.hi[0] - self.s.lo[0]) / size[0]).max((self.s.hi[1] - self.s.lo[1]) / size[1]).max(0.01) * 1.08;
                }
                let s = &mut q.scale;
                let was = (q.mid, *s);
                if resp.dragged_by(PointerButton::Primary) || resp.dragged_by(PointerButton::Middle) {
                    q.mid = [q.mid[0] - d.x as f64 * *s, q.mid[1] + d.y as f64 * *s];
                }
                if resp.contains_pointer() && let Some(m) = ui.input(|i| i.pointer.hover_pos()) {
                    let n = wheel(ui);
                    if n != 0.0 {
                        // the place under the mouse stays under it
                        let off = [(m.x - r.center().x) as f64, (r.center().y - m.y) as f64];
                        let new = (*s * 0.85f64.powf(n)).clamp(0.01, 60.0);
                        q.mid = [0, 1].map(|k| q.mid[k] + off[k] * (*s - new));
                        *s = new;
                    }
                }
                if resp.has_focus() {
                    let [ahead, right, _] = keys(ui);
                    let arrows = |a, b| ui.input(|i| i.key_down(a) as i32 as f64 - i.key_down(b) as i32 as f64);
                    let way = [right + arrows(Key::ArrowRight, Key::ArrowLeft), ahead + arrows(Key::ArrowUp, Key::ArrowDown)];
                    if way != [0.0; 2] {
                        let step = 900.0 * *s * if ui.input(|i| i.modifiers.shift) { 4.0 } else { 1.0 } * dt(ui);
                        q.mid = [0, 1].map(|k| q.mid[k] + way[k] * step);
                        ui.ctx().request_repaint();
                    }
                }
                q.whole &= was == (q.mid, *s);
                let at = [q.mid[0], q.mid[1], 15000.0];
                Eye::looking(at, [at[0], at[1], 0.0], [0.0, 1.0, 0.0], Lens::Metres(size[1] / 2.0 * *s), 1.0, 30000.0)
            }
        }
    }
    fn flat_marks(&self, over: &egui::Painter, at: &dyn Fn(V3) -> Pos2) {
        for m in self.s.marks[self.here as usize].iter().filter(|m| self.marks[m.kind]) {
            if m.kind == 2 && !m.fill.is_empty() {
                // the cameras' eyes: the same size at every zoom
                for c in self.s.cameras.iter().filter(|c| in_world(c)) {
                    over.rect_filled(Rect::from_center_size(at(c.eye[0]), vec2(7.0, 7.0)), 0.0, colour(m.colour, m.alpha));
                }
                continue;
            }
            let mut mesh = Mesh::default();
            let c = colour(m.colour, m.alpha * if m.lines.is_empty() { 1.0 } else { 0.45 });
            for t in &m.fill {
                let k = mesh.vertices.len() as u32;
                t.iter().for_each(|v| mesh.colored_vertex(at(*v), c));
                mesh.add_triangle(k, k + 1, k + 2);
            }
            over.add(Shape::mesh(mesh));
            let s = Stroke::new(m.width * 0.8, colour(m.colour, m.alpha));
            m.lines.iter().for_each(|l| _ = over.line_segment([at(l[0]), at(l[1])], s));
        }
    }
    /// On a map: the driver as an arrow with what it sees, and the free views' eyes with a line to what they look at.
    fn flat_eyes(&self, over: &egui::Painter, at: &dyn Fn(V3) -> Pos2) {
        let c = at(self.driver.at);
        let h = self.driver.yaw.to_radians() as f32;
        let to = |a: f32, l: f32| c + vec2(a.cos(), -a.sin()) * l;
        let half = 30f32.to_radians();
        over.add(Shape::convex_polygon(vec![c, to(h + half, 80.0), to(h - half, 80.0)], colour(GRID, 0.2), Stroke::NONE));
        let arrow = |k: f32| {
            let mid = to(h, -1.0);
            let back = to(h, -6.5);
            let side = vec2(h.sin(), h.cos()) * 6.0;
            [to(h, 11.5), back + side, back - side].map(|q| mid + (q - mid) * k).to_vec()
        };
        over.add(Shape::convex_polygon(arrow(1.35), Color32::from_rgb(20, 20, 26), Stroke::NONE));
        over.add(Shape::convex_polygon(arrow(1.0), colour(GRID, 1.0), Stroke::NONE));
        let pale = colour([0.9, 0.95, 1.0], 0.9);
        for (i, q) in self.panes.iter().enumerate().filter(|q| q.1.kind == Kind::Free) {
            if self.one && i != self.active {
                continue;
            }
            let (e, t) = (at(q.orbit.eye(1.5).at), at(q.orbit.target));
            over.line_segment([e, t], Stroke::new(1.3, pale));
            over.rect_filled(Rect::from_center_size(e, vec2(7.0, 7.0)), 0.0, pale);
        }
    }
    /// The ruler and the polygon chosen by a click, over everything.
    fn tools(&self, over: &egui::Painter, eye: &Eye, r: Rect, aspect: f64) {
        let to = |q: [f64; 2]| r.min + vec2(q[0] as f32 * r.width(), q[1] as f32 * r.height());
        let pick = colour([0.2, 1.0, 0.85], 1.0);
        if let Some(i) = self.picked {
            let q: Vec<Pos2> = eye.clip(self.s.ground.polygons[i].corners()).into_iter().filter_map(|v| eye.place(v, aspect)).map(to).collect();
            if q.len() > 2 {
                over.add(Shape::convex_polygon(q, pick.gamma_multiply(0.35), Stroke::new(2.0, pick)));
            }
        }
        let c = colour([1.0, 0.92, 0.25], 1.0);
        let up = |v: V3| add(v, [0.0, 0.0, 0.15]);
        for w in self.ruler.windows(2) {
            let q: Vec<Pos2> = eye.clip(&[up(w[0]), up(w[1])]).into_iter().take(2).filter_map(|v| eye.place(v, aspect)).map(to).collect();
            if let [a, b] = q[..] {
                over.line_segment([a, b], Stroke::new(2.2, c));
            }
        }
        for v in &self.ruler {
            if let Some(q) = eye.place(up(*v), aspect) {
                over.rect_filled(Rect::from_center_size(to(q), vec2(6.0, 6.0)), 0.0, c);
            }
        }
    }

    // ---- a click ---------------------------------------------------------------------------------------------------------------

    fn height(&self, x: f64, y: f64) -> f64 {
        self.s.ground.elevation(x, y, None).map_or(0.0, |g| g.0)
    }
    fn pick(&self, from: V3, way: V3) -> Option<(Option<usize>, V3)> {
        nearest(self.s.ground.polygons.iter().map(|q| q.corners()), from, way).map(|(i, t)| (Some(i), add(from, mul(way, t))))
    }
    fn clicked(&mut self, hit: Option<(Option<usize>, V3)>) {
        if self.measure {
            let Some((_, at)) = hit else { return };
            // (not a double click's second half)
            if self.ruler.last().is_none_or(|l| norm(sub(at, *l)) > 0.01) {
                self.ruler.push(at);
            }
            return self.say_ruler();
        }
        self.picked = hit.and_then(|h| h.0);
        self.status = match hit {
            None => tr("no collision surface there").into(),
            Some((None, [x, y, _])) => t!("x %.1f  y %.1f: no collision polygon there", x, y),
            Some((Some(i), [x, y, z])) => {
                let q = &self.s.ground.polygons[i];
                let what: Vec<&str> = [(track::VERTICAL, "wall"), (track::UPSIDE_DOWN, "underside"), (track::INFINITELY_HIGH, "infinitely high"),
                                       (track::Z_TIMES_FOUR, "tall (heights x4)")].iter().filter(|w| q.flags & w.0 != 0).map(|w| tr(w.1)).collect();
                let what = if what.is_empty() { String::new() } else { format!(": {}", what.join(", ")) };
                let slope = q.normal[2].abs().min(1.0).acos().to_degrees();
                t!("polygon %d · %s (terrain %d) · flags 0x%02x%s · %d corners · slope %.0f° · x %.1f  y %.1f  z %.2f",
                   i, terrain(q.terrain), q.terrain, q.flags, what, q.corners().len(), slope, x, y, z)
            }
        };
    }
    fn say_ruler(&mut self) {
        let r = &self.ruler;
        self.status = match r[..] {
            [] => String::new(),
            [a] => t!("ruler: x %.1f  y %.1f  z %.2f — click the next point", a[0], a[1], a[2]),
            _ => {
                let long = |w: &[V3]| norm(sub(w[1], w[0]));
                let flat: f64 = r.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
                t!("ruler: %d points · last %.1f m · total %.1f m (%.1f m on the map) · height %+.1f m", r.len(), long(&r[r.len() - 2..]),
                   r.windows(2).map(long).sum::<f64>(), flat, r[r.len() - 1][2] - r[0][2])
            }
        };
    }
    fn export(&mut self, core: &mut Core) {
        let (s, name) = (self.s.clone(), say(&self.s.name));
        let what = Pick {
            title: t!("Collision and lanes of %s", &name), filters: vec![("OBJ".into(), vec!["obj"])],
            save: Some(format!("{name}_collision.obj")), ..Pick::default()
        };
        core.pick(what, move |app, q| {
            let (path, mtl) = (&q[0], q[0].with_extension("mtl"));
            let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            let (obj, colours) = track::collision_obj(&format!("{stem}.mtl"), &s.ground, &s.routes, &s.cameras, &scene::terrain_colour);
            let said = match std::fs::write(path, obj).and_then(|_| std::fs::write(&mtl, colours)) {
                Ok(()) => t!("saved %s (and %s.mtl), in the same space as the track's _world.obj", hp2::history::base_name(path), stem),
                Err(e) => t!("can't save %s: %s", path.display().to_string(), e.to_string()),
            };
            if let Some(v) = &mut app.tracks.viewer {
                v.status = said;
            }
        });
    }

    // ---- the driver ------------------------------------------------------------------------------------------------------------

    fn take_place(&mut self) -> bool {
        let Some(&[x, y, h]) = self.s.places[self.here as usize].get(self.place) else { return false };
        self.put_driver(x, y, Some(h));
        true
    }
    fn put_driver(&mut self, x: f64, y: f64, heading: Option<f64>) {
        let g = self.s.ground.elevation(x, y, None).map(|g| g.0);
        // no collision under the place: the lowest drawn point near it
        let z = g.unwrap_or_else(|| {
            let near = |v: &&scene::Vert| (v.pos[0] as f64 - x).abs() < 3.0 && (v.pos[1] as f64 - y).abs() < 3.0;
            self.s.scene.verts.iter().filter(near).map(|v| v.pos[2] as f64).reduce(f64::min).unwrap_or(0.0)
        });
        let d = &mut self.driver;
        (d.at, d.feet, d.speed) = ([x, y, z + EYE], g, 0.0);
        if let Some(h) = heading {
            (d.yaw, d.pitch) = (h.to_degrees(), -4.0);
        }
    }
    fn collide(&mut self, on: bool) {
        let d = &mut self.driver;
        d.speed = 0.0;
        d.feet = if on { self.s.ground.elevation(d.at[0], d.at[1], Some(d.at[2])).map(|g| g.0) } else { None };
        match d.feet {
            Some(z) => d.at[2] = z + EYE,
            None if on => self.status = tr("no road under the driver: collision driving is off").into(),
            None => {}
        }
    }
    fn drive(&mut self, ui: &Ui) {
        if self.panes[self.active].kind != Kind::Driver || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let (k, fast, dt) = (keys(ui), ui.input(|i| i.modifiers.shift), dt(ui));
        let was = self.driver;
        let said = if self.driver.feet.is_some() { self.driver.roll(&self.s.ground, k, fast, dt) } else { self.driver.fly(k, fast, dt) };
        if let Some(s) = said {
            self.status = s;
        }
        if self.driver != was || self.driver.speed != 0.0 {
            ui.ctx().request_repaint();
        }
    }
}
impl Driver {
    fn fly(&mut self, k: [f64; 3], fast: bool, dt: f64) -> Option<String> {
        if k == [0.0; 3] {
            return None;
        }
        let (y, e, s) = (self.yaw.to_radians(), self.pitch.to_radians(), if fast { 60.0 } else { 15.0 } * dt);
        let (ahead, right) = ([e.cos() * y.cos(), e.cos() * y.sin(), e.sin()], [y.sin(), -y.cos(), 0.0]);
        self.at = add(self.at, mul(add(mul(ahead, k[0]), add(mul(right, k[1]), [0.0, 0.0, k[2]])), s));
        Some(format!("x {:.0}  y {:.0}  z {:.1}", self.at[0], self.at[1], self.at[2]))
    }
    /// A simple car on the track's collision: it climbs kerbs up to STEP, stays under bridges, slides along the walls and
    /// stops where the surface ends.
    fn roll(&mut self, g: &Ground, k: [f64; 3], fast: bool, dt: f64) -> Option<String> {
        let top: f64 = if fast { 70.0 } else { 45.0 };
        let v = &mut self.speed;
        if k[0] > 0.0 {
            *v = top.min(*v + if fast { 16.0 } else { 9.0 } * dt);
        } else if k[0] < 0.0 {
            *v = (*v - if *v > 0.0 { 25.0 } else { 6.0 } * dt).max(-12.0);
        } else {
            *v *= (1.0 - 0.5 * dt).max(0.0);
            if v.abs() < 0.05 {
                *v = 0.0;
            }
        }
        if *v > top {
            *v = top.max(*v - 20.0 * dt);
        }
        if k[1] != 0.0 && v.abs() > 0.3 {
            self.yaw -= k[1] * 95.0 / (1.0 + v.abs() / 18.0) * dt * v.signum();
        }
        if *v == 0.0 {
            return None;
        }
        let feet = self.feet?;
        let (x, y, h) = (self.at[0], self.at[1], self.yaw.to_radians());
        let go = [h.cos() * *v * dt, h.sin() * *v * dt];
        let wall = |to: [f64; 2]| g.wall_hit([x, y], to, feet + 0.3, feet + 1.6);
        let mut to = [x + go[0], y + go[1]];
        if let Some(w) = wall(to) {
            // along the wall with what is left of the move; half the speed is lost
            let along = go[0] * w[0] + go[1] * w[1];
            to = [x + along * w[0], y + along * w[1]];
            *v *= 0.5;
            if wall(to).is_some() {
                (to, *v) = ([x, y], 0.0);
            }
        }
        let Some((z, kind)) = g.elevation(to[0], to[1], Some(feet + STEP)) else {
            *v = 0.0;
            return Some(tr("the end of the road surface").into());
        };
        (self.feet, self.at) = (Some(z), [to[0], to[1], z + EYE]);
        Some(t!("%d km/h   x %.0f  y %.0f  z %.1f   %s", (self.speed.abs() * 3.6).round() as i64, to[0], to[1], z, terrain(kind)))
    }
}
fn dt(ui: &Ui) -> f64 {
    ui.input(|i| i.stable_dt as f64).min(0.05)
}
fn terrain(t: i8) -> Line {
    match TERRAINS.get(t as u8 as usize) {
        Some(n) => line!(*n),
        None => Line::plain("?"),
    }
}
fn colour(c: [f64; 3], alpha: f64) -> Color32 {
    let b = |x: f64| (x * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(b(c[0]), b(c[1]), b(c[2]), b(alpha))
}
/// The nearest of the polygons the ray meets, and how far along it.
fn nearest<'a>(polygons: impl Iterator<Item = &'a [V3]>, from: V3, way: V3) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (i, c) in polygons.enumerate() {
        for k in 2..c.len() {
            let (e1, e2) = (sub(c[k - 1], c[0]), sub(c[k], c[0]));
            let q = cross(way, e2);
            let det = dot(e1, q);
            if det.abs() <= 1e-12 {
                continue;
            }
            let s = sub(from, c[0]);
            let u = dot(s, q) / det;
            let r = cross(s, e1);
            let (w, t) = (dot(way, r) / det, dot(e2, r) / det);
            if u >= 0.0 && w >= 0.0 && u + w <= 1.0 && t > 0.0 && best.is_none_or(|b| t < b.1) {
                best = Some((i, t));
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_ray_meets_the_nearest_polygon() {
        let flat = |z: f64| vec![[0.0, 0.0, z], [4.0, 0.0, z], [4.0, 4.0, z], [0.0, 4.0, z]];
        let all = [flat(0.0), flat(2.0), flat(-3.0)];
        let hit = |x, y| nearest(all.iter().map(|p| &p[..]), [x, y, 10.0], [0.0, 0.0, -1.0]);
        assert_eq!(hit(1.0, 3.0), Some((1, 8.0)));
        assert_eq!(hit(3.0, 1.0), Some((1, 8.0)), "a quad's other half");
        assert_eq!(hit(5.0, 1.0), None);
    }
    #[test]
    fn the_driver_stays_on_a_real_road() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../recompwin/data");
        let Some((key, path)) = track::track_files(&data).into_iter().next() else { return };
        let s = Arc::new(Scenes::read(&data, &path, (0, key), Line::plain("T")).unwrap());
        let mut v = Viewer::new(s, &Settings::from("".into(), Path::new("")));
        assert!(v.driver.feet.is_some(), "on the grid");
        let from = v.driver.at;
        let mut far: f64 = 0.0;
        for _ in 0..600 {
            v.driver.roll(&v.s.ground, [1.0, 0.0, 0.0], false, 1.0 / 60.0);
            far = far.max(norm(sub(v.driver.at, from)));
        }
        assert!(far > 20.0, "it drives: {far}");
        assert!((v.driver.at[2] - v.driver.feet.unwrap() - EYE).abs() < 1e-9);
        // a click on the map finds the road under the driver
        let at = v.driver.at;
        let hit = v.pick([at[0], at[1], 15000.0], [0.0, 0.0, -1.0]).unwrap();
        assert!(hit.0.is_some());
    }
}
