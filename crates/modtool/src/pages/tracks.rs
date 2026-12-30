//! One page for a track: found by its name, its map, its model and its pictures. Its 3D window opens at a button.

use super::pictures::{Panel, rows_of};
use crate::app::{Core, Page, Teller};
use crate::lang::{say, tr};
use crate::theme::p;
use crate::trackview::{Scenes, Viewer};
use crate::{t, ui};
use eframe::egui::{Context, Pos2, Sense, Shape, Stroke, Ui, vec2};
use hp2::edits::{self, Of};
use hp2::{assets, line, stage, track};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Track,
    Pictures,
}
const TABS: [(Tab, &str); 2] = [(Tab::Track, "Track"), (Tab::Pictures, "Pictures")];

struct One {
    key: String,
    path: PathBuf,
    /// Its files under data: its own and its pictures'.
    files: Vec<String>,
    changed: bool,
}
pub struct TracksPage {
    tab: Tab,
    track: String,
    all: Vec<One>,
    turn: u64,
    /// The roads of the track in view: the traffic's or not, their points.
    roads: Vec<(bool, Vec<[f64; 2]>)>,
    shown: (String, Option<Tab>, u64),
    panel: Panel,
    scenes: Option<Arc<Scenes>>,
    pub viewer: Option<Viewer>,
}
impl Default for TracksPage {
    fn default() -> TracksPage {
        TracksPage {
            tab: Tab::Track, track: String::new(), all: Vec::new(), turn: 0, roads: Vec::new(), shown: Default::default(),
            panel: Panel::new("track pictures"), scenes: None, viewer: None,
        }
    }
}
impl TracksPage {
    fn fresh(&mut self, core: &Core) {
        if self.turn == core.turn {
            return;
        }
        self.turn = core.turn;
        self.all = track::track_files(&core.data).into_iter().map(|(key, path)| {
            let mut files = vec![format!("TRACKS/{}", hp2::history::base_name(&path))];
            files.extend(track::texture_files(&core.data, &key).into_iter().filter(|r| r.to_uppercase().starts_with("TRACKS")));
            let changed = files.iter().any(|r| stage::changed(&core.path(r)));
            One { key, path, files, changed }
        }).collect();
        if !self.all.iter().any(|t| t.key == self.track) {
            self.track = self.all.first().map_or(String::new(), |t| t.key.clone());
        }
    }
    fn one(&self) -> Option<&One> {
        self.all.iter().find(|t| t.key == self.track)
    }
    pub fn go(&mut self, track: String, tab: Option<Tab>) {
        (self.track, self.tab) = (track, tab.unwrap_or(self.tab));
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        (String::new(), self.one().map(|t| t.changed))
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        self.list(core, ui);
        let Some(one) = self.one() else { return };
        let (key, path, files) = (one.key.clone(), one.path.clone(), one.files.clone());
        if self.shown != (key.clone(), Some(self.tab), core.turn) {
            self.shown = (key.clone(), Some(self.tab), core.turn);
            if self.tab == Tab::Pictures {
                self.panel.set(files.iter().flat_map(|r| rows_of(core, r)).collect(), super::pictures::number((&key, core.turn)));
            } else {
                let routes = stage::read(&path).and_then(|b| track::read_routes(&b)).unwrap_or_default();
                self.roads = routes.iter().filter(|r| r.points.len() > 1).map(|r| (r.traffic, r.points.iter().map(|p| [p.at[0], p.at[1]]).collect())).collect();
                self.roads.sort_by_key(|r| !r.0);
            }
        }
        ui::rest(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui::big(ui, &say(&core.track_title(&key)));
            let size = stage::size(&path).unwrap_or(0) as f64 / 1048576.0;
            ui::muted(ui, t!("TRACKS/%s · %.1f MB", hp2::history::base_name(&path), size));
            ui.add_space(2.0);
            let tabs: Vec<(&str, bool)> = TABS.iter().map(|(t, n)| (tr(n), *t == self.tab)).collect();
            if let Some(i) = ui::tabs(ui, &tabs) && self.tab != TABS[i].0 {
                self.tab = TABS[i].0;
                core.filters.remove(&Page::Tracks);
            }
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 5.0;
            let back = if self.tab == Tab::Pictures {
                self.panel.filter(core.filters.get(&Page::Tracks).map_or("", |s| s));
                self.panel.ui(core, ui, Page::Tracks, true, |_, _| ())
            } else {
                let mut back = false;
                ui::side(ui, "track", |ui| back = ui::danger(ui, "Restore original"), |ui| self.side(core, ui));
                ui::rest(ui, |ui| self.map(ui));
                back
            };
            if back {
                self.restore(core);
            }
        });
    }
    fn list(&mut self, core: &mut Core, ui: &mut Ui) {
        let filter = if self.tab == Tab::Pictures { String::new() } else { core.filters.get(&Page::Tracks).map_or(String::new(), |f| f.trim().to_uppercase()) };
        let titles = core.tracks();
        let names: Vec<(&One, String)> = self.all.iter().map(|t| (t, titles.get(&t.key).map_or(t.key.clone(), say)))
            .filter(|(t, n)| n.to_uppercase().contains(&filter) || t.key.contains(&filter)).collect();
        let rows: Vec<ui::Row> = names.iter().map(|(t, n)| ui::Row { key: &t.key, text: n, changed: t.changed }).collect();
        let mut to = None;
        ui::list_column(ui, "tracks", |ui| ui::from_below(ui, |ui| {
            ui::legend(ui);
            to = ui::list(ui, "tracks list", &rows, &self.track);
        }));
        if let Some(t) = to {
            self.track = t;
            ui.ctx().request_repaint();
        }
    }
    fn side(&mut self, core: &mut Core, ui: &mut Ui) {
        if ui::accent(ui, "Open in 3D") {
            self.open(core);
        }
        ui::note(ui, "Four views with the collision, the computer cars' lanes, the starting grids and the replay cameras. It takes some seconds.");
        ui::head(ui, "MODEL");
        if ui::button(ui, "Replace parts…") {
            let track = self.track.clone();
            let title = t!("OBJ for %s", core.track_title(&track));
            core.pick_file(title, vec![("Wavefront OBJ".into(), vec!["obj"])], move |app, p| lay_model(&mut app.core, &track, p));
        }
        for (text, bare) in [("Save as OBJ…", false), ("Save as OBJ, no pictures…", true)] {
            if ui::button(ui, text) {
                let track = self.track.clone();
                core.pick_folder("Folder for the model", move |app, out| {
                    let (data, name, to) = (app.core.data.clone(), app.core.track_title(&track), out.join(&track).display().to_string());
                    let work = move |tell: &Teller| assets::export_track(&data, &track, &out, bare, &mut |l| tell.say(l)).map(|_| ());
                    app.core.run(line!("save the model of %s", name), work, move |app, ()| app.core.say(line!("saved in %s", to)));
                });
            }
        }
        ui::note(ui, "Only the parts that are in the OBJ change. The ground the cars drive on, the computer cars' lanes and the cameras stay, so move the road only a little.");
    }
    /// The track from above: the roads the computer cars race on, the traffic's thinner.
    fn map(&self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let points = self.roads.iter().flat_map(|r| &r.1);
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        points.for_each(|q| (0..2).for_each(|i| (lo[i], hi[i]) = (lo[i].min(q[i]), hi[i].max(q[i]))));
        if lo[0] > hi[0] || r.width() < 80.0 || r.height() < 80.0 {
            return;
        }
        let k = ((r.width() - 50.0) as f64 / (hi[0] - lo[0]).max(1.0)).min((r.height() - 50.0) as f64 / (hi[1] - lo[1]).max(1.0));
        let at = |q: &[f64; 2]| -> Pos2 { r.center() + vec2(((q[0] - (lo[0] + hi[0]) / 2.0) * k) as f32, (((lo[1] + hi[1]) / 2.0 - q[1]) * k) as f32) };
        for (traffic, line) in &self.roads {
            let s = if *traffic { Stroke::new(1.6, p().border) } else { Stroke::new(2.5, p().accent) };
            ui.painter().add(Shape::line(line.iter().map(at).collect(), s));
        }
    }

    // ---- what it does --------------------------------------------------------------------------------------------------------

    fn open(&mut self, core: &mut Core) {
        let (turn, track) = (core.turn, self.track.clone());
        if let Some(s) = self.scenes.as_ref().filter(|s| s.of == (turn, track.clone())) {
            self.viewer = Some(Viewer::new(s.clone(), &core.settings));
            return;
        }
        let Some(one) = self.one() else { return };
        let (data, path, title) = (core.data.clone(), one.path.clone(), core.track_title(&track));
        let name = title.clone();
        core.run(line!("build the view of %s", title), move |_| Scenes::read(&data, &path, (turn, track), name), |app, s| {
            let s = Arc::new(s);
            app.tracks.scenes = Some(s.clone());
            app.tracks.viewer = Some(Viewer::new(s, &app.core.settings));
            app.core.say("track viewer: double-click a view to enlarge it, right-click the map to place the driver");
        });
    }
    pub fn take_model(&mut self, core: &mut Core, file: PathBuf) {
        lay_model(core, &self.track, file);
    }
    pub fn drop_pictures(&mut self, core: &mut Core, files: Vec<PathBuf>) {
        self.fresh(core);
        self.tab = Tab::Pictures;
        let Some(one) = self.one() else { return };
        let mut panel = Panel::new("dropped");
        panel.set(one.files.iter().flat_map(|r| rows_of(core, r)).collect(), 0);
        panel.take(core, files, Page::Tracks);
    }
    fn restore(&self, core: &mut Core) {
        let Some(one) = self.one() else { return };
        if !one.changed {
            return core.hint("It is the original already.");
        }
        let (name, files) = (core.track_title(&one.key), one.files.clone());
        core.sure("Restore original", t!("Put the original %s back, its model and its pictures?", name.clone()), move |app| {
            app.core.file_back(files, line!("the original %s", name), "models", Page::Tracks);
        });
    }
    pub fn windows(&mut self, core: &mut Core, ctx: &Context) {
        self.panel.windows(ctx);
        if let Some(v) = &mut self.viewer && (!core.ready || !v.show(core, ctx)) {
            self.viewer = None;
        }
    }
}
fn lay_model(core: &mut Core, track: &str, file: PathBuf) {
    let (data, name, track) = (core.data.clone(), core.track_title(track), track.to_string());
    core.edit(line!("read %s", hp2::history::base_name(&file)), move |_| {
        let (e, r) = edits::track_model(&data, &track, &file, &Of::named(name, Page::Tracks.name()))?;
        Ok((e, r.lines))
    }, |_| {});
}
