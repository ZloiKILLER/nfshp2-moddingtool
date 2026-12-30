//! A car in a window of its own: every level of detail, the original beside the one now, and the port's hood camera.

use crate::app::Core;
use crate::lang::{say, tr};
use crate::pages::cars::{Built, HINT, build};
use crate::t;
use crate::theme::p;
use crate::ui;
use crate::view::{Drawn, Eye, Lens, Shot, View, paint};
use eframe::egui::{Align, ComboBox, Context, DragValue, Id, Layout, RichText, Sense, Ui, vec2};
use hp2::geometry::Geometry;
use hp2::scene::{self, Scene};
use hp2::vec3::add;
use hp2::{car, hood, names};
use std::sync::Arc;

pub struct Viewer {
    info: names::Car,
    scenes: Vec<(&'static str, Arc<Geometry>)>,
    which: usize,
    lod: char,
    skin: i32,
    view: View,
    built: Option<Built>,
    placed: bool,
    hood: bool,
    numbers: hood::Numbers,
    tops: Option<(usize, hood::Tops)>,
    road: Option<[Arc<Scene>; 3]>,
}
/// The sky over the hood camera's road.
const SKY: [f32; 3] = [0.45, 0.55, 0.68];
/// A road ahead: grey to the horizon, a mark every 5 m and its lane lines (lanes of 3.5 m).
fn road(z: f64) -> [Arc<Scene>; 3] {
    let far = [[-5.0, -400.0], [400.0, -400.0], [400.0, 400.0], [-5.0, 400.0]].map(|[x, y]| [x, y, z - 0.01]);
    let marks = (5..200).step_by(5).map(|x| [[x as f64, -7.0, z], [x as f64, 7.0, z]]);
    let lanes = [-5.25, -1.75, 1.75, 5.25].into_iter().flat_map(|y| (0..200).step_by(6).map(move |x| [[x as f64, y, z], [x as f64 + 3.0, y, z]]));
    [
        Scene::of_triangles([[far[0], far[1], far[2]], [far[0], far[2], far[3]]], [0.30, 0.31, 0.33], 1.0),
        Scene::of_lines(marks, [0.45, 0.46, 0.5], 1.0, 1.0),
        Scene::of_lines(lanes, [0.85, 0.85, 0.8], 1.0, 1.0),
    ].map(Arc::new)
}
impl Viewer {
    pub fn new(info: &names::Car, scenes: Vec<(&'static str, Arc<Geometry>)>, skin: i32) -> Viewer {
        Viewer {
            info: info.clone(), which: scenes.len() - 1, scenes, lod: 'A', skin, view: View::new("car window"), built: None, placed: false,
            hood: false, numbers: hood::settings(&info.folder), tops: None, road: None,
        }
    }
    /// False: it was closed.
    pub fn show(&mut self, core: &mut Core, ctx: &Context) -> bool {
        let title = t!("%s — viewer", self.info.name.clone());
        ui::window(ctx, Id::unique("car viewer"), &title, vec2(1000.0, 700.0), |ui| self.ui(core, ui))
    }
    fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        let Ok(b) = core.bits(&self.info.folder) else { return };
        let (name, geo) = self.scenes[self.which].clone();
        let car = self.info.folder.clone();
        let built = build(&mut self.built, core, &car, &geo, &b, self.lod, self.skin);
        if !self.placed {
            self.placed = true;
            self.view.eye.whole(built.drawn.scene.bounds);
            self.view.ground = b.ctype.as_ref().map_or(0.0, scene::ground_of);
        }
        ui.horizontal(|ui| {
            if self.scenes.len() > 1 {
                for i in 0..self.scenes.len() {
                    if ui::part(ui, tr(self.scenes[i].0), i == self.which, true, None).clicked() {
                        self.which = i;
                    }
                }
                ui.add_space(10.0);
            }
            ui.label(tr("Detail"));
            for l in car::LODS.chars() {
                if ui::part(ui, &l.to_string(), l == self.lod, true, Some(28.0)).clicked() {
                    self.lod = l;
                }
            }
            ui.add_space(8.0);
            ui.label(tr("Skin"));
            let known = b.ctype.as_ref().map_or(Vec::new(), |c| c.available_skins());
            let port = &b.skins[b.skins.len() - b.port..];
            let of = |k: i32| format!("{k}{}", if known.is_empty() || known.contains(&(k as i8)) { "" } else if port.contains(&k) { tr(" (PC)") } else { tr(" (not in game)") });
            ComboBox::from_id_salt("skin").width(90.0).selected_text(of(self.skin)).show_ui(ui, |ui| for &k in &b.skins {
                ui.selectable_value(&mut self.skin, k, of(k));
            });
            ui.add_space(8.0);
            ui::check(ui, &mut self.view.wire, "Wireframe");
            ui::check(ui, &mut self.hood, "Hood camera");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(t!("%s: %d triangles (body %d)", hp2::line!(name), built.triangles, built.body)).color(p().muted));
            });
        });
        let eye = if self.hood { self.hood_bar(ui, &geo) } else { None };
        ui::from_below(ui, |ui| {
            if !self.hood {
                ui::cut_label(ui, tr(HINT));
            }
            let look = core.look();
            let drawn = self.built.as_ref().unwrap().drawn.clone();
            let gpu = core.gpu.clone();
            match eye {
                Some(eye) => {
                    let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                    let game = !look.is_empty();
                    let ground = self.view.ground;
                    let road = self.road.get_or_insert_with(|| road(ground));
                    let mut scenes: Vec<Drawn> = road.iter().map(|s| Drawn { plain: true, ..Drawn::of(s) }).collect();
                    scenes.push(drawn);
                    let shot = Shot { scenes, eye, clear: SKY, wire: self.view.wire, game, reflection: look.reflection.clone().filter(|_| game), wide: true };
                    paint(ui, &gpu, Id::unique("hood"), r, shot);
                }
                None => _ = self.view.show(ui, &gpu, &look, !look.is_empty(), Some(drawn)),
            }
        });
    }
    /// The hood camera's numbers; where they put its eye.
    fn hood_bar(&mut self, ui: &mut Ui, geo: &Geometry) -> Option<Eye> {
        let n = &mut self.numbers;
        let mut said = String::new();
        let mut own = false;
        ui.horizontal_wrapped(|ui| {
            for (text, v, lo, hi, step, digits) in [
                ("Behind the windscreen (m)", &mut n.back, 0.0, 2.0, 0.05, 2), ("Higher (m)", &mut n.up, -0.5, 1.0, 0.01, 2),
                ("Looking down (deg)", &mut n.down, -10.0, 30.0, 0.5, 1), ("Lens across 16:9 (deg)", &mut n.lens, 40.0, 120.0, 1.0, 0),
            ] {
                ui.label(tr(text));
                ui.add(DragValue::new(v).range(lo..=hi).speed(step / 4.0).fixed_decimals(digits));
                ui.add_space(6.0);
            }
            own = ui::small(ui, "The port's");
        });
        if own {
            *n = hood::settings(&self.info.folder);
        }
        if self.tops.as_ref().is_none_or(|t| t.0 != self.which) {
            self.tops = Some((self.which, hood::tops(geo, &self.info.folder)));
        }
        let lens = hood::lens_of(n.lens);
        let eye = match hood::place(&self.tops.as_ref().unwrap().1, n.back, lens, n.down / 360.0 * 65536.0) {
            Ok(e) => {
                let height = e.height + n.up;
                let side = if e.lag < 0.0 { "ahead of" } else { "behind" };
                said = t!("eye %.2f m %s the middle, %.2f m up; lens %d (%s)", e.lag.abs(), hp2::line!(side), height, lens.round() as i64, e.how);
                let (at, down) = ([-e.lag, 0.0, height], n.down.to_radians());
                let up = (2.0 * hood::half_height(lens)).to_degrees();
                Some(Eye::looking(at, add(at, [down.cos(), 0.0, -down.sin()]), [0.0, 0.0, 1.0], Lens::Degrees(up), 0.5, 500.0))
            }
            Err(why) => {
                said += &t!("No hood view for this car (%s)", say(&why));
                None
            }
        };
        ui::muted(ui, said);
        eye
    }
}
