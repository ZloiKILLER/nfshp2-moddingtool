//! Pictures: a list or tiles of a file's, a car's or a track's, the chosen one beside them, and what to do with it. The
//! Pictures page shows a whole file; the cars' and the tracks' pages show theirs with the same panel.

use crate::app::{Core, Mark, Page, Pick, Teller};
use crate::lang::tr;
use crate::theme::{SMALL, font, p};
use crate::thumbs::{self, Thumbs, WHOLE};
use crate::ui::{self, Chosen, Pressed, col, number_col};
use crate::zoom::Zoom;
use crate::{outside, t};
use eframe::egui::{Align, Color32, ComboBox, Context, CornerRadius, CursorIcon, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind,
                   TextureHandle, Ui, WidgetInfo, Role, pos2, vec2};
use hp2::edits::{self, Of};
use hp2::pic::Pic;
use hp2::stage::{self, Bytes};
use hp2::tex::{self, Texture};
use hp2::limits::{self, Mode};
use hp2::{Line, assets, line, sharp};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet, FxHasher};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const TILE: f32 = 78.0;

#[derive(Clone)]
pub struct Row {
    /// Its file under data.
    pub rel: String,
    pub tex: Texture,
    pub buf: Bytes,
}
/// Every picture of a file.
pub fn rows_of(core: &Core, rel: &str) -> Vec<Row> {
    let Ok(buf) = stage::read(&core.path(rel)) else { return Vec::new() };
    tex::read_textures(&buf).into_iter().map(|tex| Row { rel: rel.into(), tex, buf: buf.clone() }).collect()
}
pub fn number(x: impl Hash) -> u64 {
    let mut h = FxHasher::default();
    x.hash(&mut h);
    h.finish()
}
/// A picture's name in a file's: what is before an @.
fn name_in(p: &Path) -> String {
    let s = p.file_stem().unwrap_or_default().to_string_lossy();
    s.split('@').next().unwrap_or_default().to_uppercase()
}

/// The original's file of the chosen picture, with its textures.
struct Original {
    path: PathBuf,
    turn: u64,
    file: Option<(Bytes, Vec<Texture>)>,
}
#[derive(Default)]
struct Preview {
    key: u64,
    pic: Option<(Pic, TextureHandle)>,
    was: Option<Pic>,
    info: String,
    versus: String,
}
pub struct Panel {
    id: &'static str,
    rows: Arc<Vec<Row>>,
    turn: u64,
    /// The rows in view.
    shown: Vec<usize>,
    filter: String,
    /// Of `shown`.
    chosen: Chosen,
    jump: Option<usize>,
    thumbs: Thumbs,
    preview: Preview,
    original: Option<Original>,
    zoom: Option<Zoom>,
}
impl Panel {
    pub fn new(id: &'static str) -> Panel {
        Panel {
            id, rows: Arc::default(), turn: 0, shown: Vec::new(), filter: String::new(), chosen: Chosen::default(), jump: None,
            thumbs: Thumbs::default(), preview: Preview::default(), original: None, zoom: None,
        }
    }
    /// turn: another number for another set or other bytes.
    pub fn set(&mut self, rows: Vec<Row>, turn: u64) {
        let names = self.chosen_names();
        (self.rows, self.turn) = (Arc::new(rows), turn);
        self.fill(&names);
    }
    pub fn filter(&mut self, text: &str) {
        let text = text.to_uppercase();
        if text != self.filter {
            let names = self.chosen_names();
            self.filter = text;
            self.fill(&names);
        }
    }
    fn fill(&mut self, names: &FxHashSet<String>) {
        self.shown = (0..self.rows.len()).filter(|i| self.rows[*i].tex.name.to_uppercase().contains(&self.filter)).collect();
        self.chosen = Chosen::default();
        for (k, i) in self.shown.iter().enumerate() {
            if names.contains(&self.rows[*i].tex.name) {
                self.chosen.rows.insert(k);
            }
        }
        self.jump = self.chosen.first();
    }
    fn picked(&self) -> Vec<usize> {
        self.chosen.rows.iter().filter_map(|k| self.shown.get(*k)).copied().collect()
    }
    fn chosen_names(&self) -> FxHashSet<String> {
        self.picked().into_iter().map(|i| self.rows[i].tex.name.clone()).collect()
    }
    pub fn choose(&mut self, name: &str) {
        if let Some(k) = self.shown.iter().position(|i| self.rows[*i].tex.name.eq_ignore_ascii_case(name)) {
            self.chosen.only(k);
            self.jump = Some(k);
        }
    }
    pub fn names(&self) -> FxHashSet<String> {
        self.rows.iter().map(|r| r.tex.name.to_uppercase()).collect()
    }

    /// True: Restore original was pressed. lead: what stands before the switch of the list and the tiles.
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui, page: Page, restore: bool, lead: impl FnOnce(&mut Core, &mut Ui)) -> bool {
        let mut back = false;
        self.look(core, ui.ctx());
        ui::side(ui, self.id, |ui| back = restore && ui::danger(ui, "Restore original"), |ui| self.side(core, ui, page));
        ui::rest(ui, |ui| {
            let mut tiles = core.settings.text("tex_view") != "list";
            ui.horizontal(|ui| {
                lead(core, ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for (v, name) in [(false, "List"), (true, "Tiles")] {
                        if ui::part(ui, tr(name), tiles == v, true, None).clicked() {
                            tiles = v;
                            self.jump = self.chosen.first();
                            core.settings.set("tex_view", if v { "tiles" } else { "list" });
                        }
                    }
                });
            });
            ui.add_space(4.0);
            let jump = self.jump.take();
            let hit = if tiles { self.tiles(ui, jump) } else { self.list(ui, jump) };
            if let Some(h) = hit {
                self.chosen.press(h);
                if h.double {
                    self.look(core, ui.ctx());
                    self.open_zoom();
                }
            }
        });
        back
    }
    fn list(&mut self, ui: &mut Ui, jump: Option<usize>) -> Option<Pressed> {
        const COLS: [ui::Col; 4] = [col("PICTURE", 0.0), number_col("SIZE", 86.0), number_col("BITS", 50.0), col("", 252.0)];
        let (rows, shown) = (self.rows.clone(), &self.shown);
        ui::table(ui, self.id, &COLS, shown.len(), &self.chosen, jump, &mut |k| {
            let t = &rows[shown[k]].tex;
            let note = if t.parent != 0 { tr("shares another picture's pixels") } else { "" };
            vec![t.name.clone(), format!("{}x{}", t.width, t.height), t.bpp.to_string(), note.into()]
        })
    }
    fn tiles(&mut self, ui: &mut Ui, jump: Option<usize>) -> Option<Pressed> {
        let p = p();
        let mut hit = None;
        ScrollArea::vertical().id_salt((self.id, "tiles")).auto_shrink([false, false]).show_viewport(ui, |ui, view| {
            let (w, h) = (TILE + 16.0, TILE + 32.0);
            let cols = (((ui.available_width() - 4.0) / w) as usize).max(1);
            // the tiles share the room that is left of a line
            let w = (ui.available_width() - 4.0) / cols as f32;
            let lines = self.shown.len().div_ceil(cols);
            let from = ui.max_rect().min;
            ui.set_height(lines as f32 * h + 8.0);
            ui.set_width(ui.available_width());
            let of = |k: usize| Rect::from_min_size(from + vec2((k % cols) as f32 * w, (k / cols) as f32 * h), vec2(w - 6.0, h - 6.0));
            if let Some(k) = jump {
                ui.scroll_to_rect(of(k).expand(8.0), None);
            }
            let (a, b) = ((view.top() / h) as usize, (view.bottom() / h).ceil() as usize);
            for k in a * cols..(b * cols).min(self.shown.len()) {
                let i = self.shown[k];
                let (r, t, on) = (of(k), &self.rows[i].tex, self.chosen.rows.contains(&k));
                let resp = ui.interact(r, Id::unique((self.id, "tile", i)), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, on, &t.name));
                let line = if on { p.accent } else if resp.hovered() { p.border } else { Color32::TRANSPARENT };
                ui.painter().rect(r, CornerRadius::same(4), p.panel, Stroke::new(if on { 2.0 } else { 1.0 }, line), StrokeKind::Inside);
                let rows = self.rows.clone();
                let make = || move || tex::decode(&rows[i].tex, &rows[i].buf);
                if let Some(im) = self.thumbs.get(ui.ctx(), number((&self.rows[i].rel, i, &t.name)), self.turn, vec2(TILE, TILE), make) {
                    let at = Rect::from_center_size(pos2(r.center().x, r.top() + 5.0 + TILE / 2.0), thumbs::points(ui, &im));
                    thumbs::chequer(ui, at, 6.0);
                    ui.painter().image(im.id(), at, WHOLE, Color32::WHITE);
                }
                let fg = if on { p.strong } else { p.muted };
                let g = ui::cut(ui, &t.name, font(SMALL - 0.5), r.width() - 6.0, fg);
                ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.bottom() - 17.0), g, fg);
                let resp = resp.on_hover_text(&t.name);
                if resp.clicked() || resp.double_clicked() {
                    hit = Some(Pressed::of(ui, k, &resp));
                }
            }
        });
        hit
    }

    // ---- the chosen one ------------------------------------------------------------------------------------------------------

    /// The same picture in the original file, when that differs from the one now.
    fn original_of(&mut self, core: &Core, i: usize) -> Option<Pic> {
        let (row, path) = (&self.rows[i], core.path(&self.rows[i].rel));
        if !stage::changed(&path) {
            return None;
        }
        if self.original.as_ref().is_none_or(|o| o.path != path || o.turn != core.turn) {
            let file = stage::original(&path).ok().map(|b| (b.clone(), tex::read_textures(&b)));
            self.original = Some(Original { path, turn: core.turn, file });
        }
        let (buf, ts) = self.original.as_ref()?.file.as_ref()?;
        tex::decode(ts.iter().rfind(|t| t.name.eq_ignore_ascii_case(&row.tex.name))?, buf)
    }
    fn look(&mut self, core: &Core, ctx: &Context) {
        let first = self.picked().first().copied();
        let key = number((first, self.turn, core.turn, crate::lang::now().code, crate::rooms::mode(core)));
        if key == self.preview.key {
            return;
        }
        self.preview = Preview { key, ..Preview::default() };
        let Some(i) = first else { return };
        let was = self.original_of(core, i);
        let t = &self.rows[i].tex;
        self.preview.info = t!("%s · %d x %d · %d bits", &t.name, t.width, t.height, t.bpp as i64);
        let Some(pic) = tex::decode(t, &self.rows[i].buf) else { return };
        // (a picture of the menus the port has sharper: that one, with the game's beside it)
        let sharp = Some(()).filter(|_| crate::rooms::mode(core) == Mode::Port).and_then(|_| sharp::read(&core.data, &t.name));
        self.preview.versus = match (&was, &sharp) {
            (_, Some(s)) => t!("the port draws a sharper one: %d x %d (data\\%s); click it to see both", s.w, s.h, sharp::rel_of(&t.name).replace('/', "\\")),
            (Some(w), _) if *w == pic => tr("same as original").into(),
            (Some(w), _) => t!("changed (original: %d x %d); click it to see both", w.w, w.h),
            _ => String::new(),
        };
        let (pic, was) = match sharp {
            Some(s) => (s, Some(pic)),
            None => (pic, was),
        };
        self.preview.was = was;
        let handle = ctx.load_texture("preview", thumbs::image(&pic), thumbs::smooth());
        self.preview.pic = Some((pic, handle));
    }
    fn open_zoom(&mut self) {
        if let (Some((pic, _)), Some(i)) = (&self.preview.pic, self.picked().first()) {
            self.zoom = Some(Zoom::new(&self.rows[*i].tex.name, pic.clone(), self.preview.was.clone()));
        }
    }
    fn side(&mut self, core: &mut Core, ui: &mut Ui, page: Page) {
        let room = ui.available_width() - 6.0;
        if let Some((pic, handle)) = &self.preview.pic {
            let size = ui::fit(pic.w, pic.h, vec2(room, room), false);
            let (r, resp) = ui.allocate_exact_size(size, Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "preview"));
            ui.painter().rect_filled(r, 0.0, Color32::from_gray(128));
            ui.painter().image(handle.id(), r, WHOLE, Color32::WHITE);
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                self.open_zoom();
            }
        } else {
            let none = if self.preview.info.is_empty() { "Select a picture" } else { "(no pixels of its own)" };
            let (r, _) = ui.allocate_exact_size(vec2(room, 90.0), Sense::hover());
            ui.painter().rect_filled(r, 4.0, p().panel);
            ui.put(r, eframe::egui::Label::new(RichText::new(tr(none)).color(p().muted)));
        }
        if !self.preview.info.is_empty() {
            ui::muted(ui, &self.preview.info);
        }
        if !self.preview.versus.is_empty() {
            ui::muted(ui, &self.preview.versus);
        }
        ui.add_space(4.0);
        if ui::accent(ui, "Edit in an image editor") {
            self.edit_one(core, page);
        }
        if ui::button(ui, "Take from PNG files…") && !self.rows.is_empty() {
            let title = tr("PNGs to take (each goes to the picture of its name)").to_string();
            let what = Pick { title, filters: vec![("PNG".into(), vec!["png"])], many: true, ..Pick::default() };
            let (rows, name) = (self.rows.clone(), page.name());
            core.pick(what, move |app, files| take(&mut app.core, rows, files, name));
        }
        if ui::button(ui, "Save selected as PNG…") {
            self.save(core, self.picked());
        }
        if ui::button(ui, "Save all as PNG…") {
            self.save(core, (0..self.rows.len()).collect());
        }
        ui::note(ui, "A PNG goes to the picture of its own name. One of another size gives the picture that size.");
    }
    pub fn windows(&mut self, ctx: &Context) {
        if let Some(z) = &mut self.zoom && !z.show(ctx, Id::unique((self.id, "zoom"))) {
            self.zoom = None;
        }
    }

    // ---- what it does --------------------------------------------------------------------------------------------------------

    fn edit_one(&self, core: &mut Core, page: Page) {
        let picked = self.picked();
        let [i] = picked[..] else { return core.tell_box(Mark::Info, tr("Edit in an image editor"), tr("Select one picture first.")) };
        let row = &self.rows[i];
        if row.tex.parent != 0 {
            let text = t!("%s shows another picture's pixels: edit that one.", &row.tex.name);
            return core.tell_box(Mark::Info, tr("Edit in an image editor"), text);
        }
        // (what the port draws of it, when that is a sharper one)
        let port = crate::rooms::mode(core) == Mode::Port;
        let sharp = Some(()).filter(|_| port).and_then(|_| sharp::read(&core.data, &row.tex.name));
        if let Some(pic) = sharp.or_else(|| tex::decode(&row.tex, &row.buf)) {
            let (rel, page, rows) = (row.rel.clone(), page.name(), self.rows.clone());
            outside::edit(core, &row.tex.name, &pic, move |app, p| {
                let groups = Groups::from([(rel.clone(), vec![p])]);
                let (stay, go) = if port { for_the_port(&rows, groups, &app.core.data) } else { (groups, Groups::new()) };
                if !go.is_empty() {
                    lay_sharper(&mut app.core, go, false, page);
                }
                if !stay.is_empty() {
                    lay(&mut app.core, stay, false, page);
                }
            });
        }
    }
    pub fn take(&self, core: &mut Core, files: Vec<PathBuf>, page: Page) {
        take(core, self.rows.clone(), files, page.name());
    }
    fn save(&self, core: &mut Core, which: Vec<usize>) {
        if which.is_empty() {
            return core.tell_box(Mark::Info, tr("Save as PNG"), tr("Select pictures first."));
        }
        let rows = self.rows.clone();
        core.pick_folder("Folder for the PNG files", move |app, out| {
            let (n, to) = (which.len(), out.clone());
            let work = move |tell: &Teller| {
                let done = AtomicUsize::new(0);
                which.par_iter().try_for_each(|i| {
                    if let Some(p) = tex::decode(&rows[*i].tex, &rows[*i].buf) {
                        p.write_png(&out.join(format!("{}.png", rows[*i].tex.name)))?;
                    }
                    tell.progress(done.fetch_add(1, Relaxed) + 1, n);
                    Ok(())
                })
            };
            app.core.run(line!("save %d pictures", n), work, move |app, ()| app.core.say(line!("%d pictures saved in %s", n, to.display().to_string())));
        });
    }
}

/// {file of the game: the pictures for it}.
type Groups = BTreeMap<String, Vec<PathBuf>>;

/// The files by the game's file that has a picture of their name; and the ones no name was found for.
fn sorted(rows: &[Row], files: &[PathBuf]) -> (Groups, Vec<String>) {
    let mut place: FxHashMap<String, &str> = FxHashMap::default();
    for r in rows.iter().filter(|r| r.tex.parent == 0) {
        place.entry(r.tex.name.to_uppercase()).or_insert(&r.rel);
    }
    let (mut groups, mut strange) = (Groups::new(), Vec::new());
    for f in files.iter().flat_map(|f| assets::pictures_of(f)) {
        match place.get(&name_in(&f)) {
            Some(rel) => groups.entry(rel.to_string()).or_default().push(f),
            None => strange.push(hp2::history::base_name(&f)),
        }
    }
    (groups, strange)
}
/// Pictures of another size than the game's: what to say of them, which files they are, how many have 16 colours.
fn other_sizes(rows: &[Row], groups: &Groups, ps2: bool) -> (Vec<String>, FxHashSet<PathBuf>, usize) {
    let mut by_name: FxHashMap<String, &Texture> = FxHashMap::default();
    for r in rows.iter().filter(|r| r.tex.parent == 0) {
        by_name.entry(r.tex.name.to_uppercase()).or_insert(&r.tex);
    }
    let (mut said, mut files, mut shallow) = (Vec::new(), FxHashSet::default(), 0);
    for f in groups.values().flatten() {
        // (one that cannot be read is said when it is taken)
        let (Some(t), Some((w, h))) = (by_name.get(&name_in(f)), Pic::size_of(f)) else { continue };
        if (w, h) == (t.width, t.height) {
            continue;
        }
        let big = !tex::fits(t, w, h, t.bpp);
        let end = if big { tr("  (too big for the game: skipped)") } else if ps2 && w.max(h) > 1024 { tr("  (over the PS2's 1024 a side)") } else { "" };
        said.push(format!("{}: {}x{} → {w}x{h}{end}", t.name, t.width, t.height));
        files.insert(f.clone());
        shallow += (t.bpp == 4 && !big) as usize;
    }
    (said, files, shallow)
}
/// Pictures into the ones of their names, each file of the game with its own; asked first when some have another size.
fn take(core: &mut Core, rows: Arc<Vec<Row>>, files: Vec<PathBuf>, page: &'static str) {
    let (groups, strange) = sorted(&rows, &files);
    if !strange.is_empty() {
        let names = strange.iter().take(12).cloned().collect::<Vec<_>>().join("\n");
        core.tell_box(Mark::Warn, tr("Not taken"), t!("There are no pictures of these names here:\n%s\n\nA PNG must have the picture's name, as Save as PNG gives it.", names));
    }
    if groups.is_empty() {
        return;
    }
    let port = crate::rooms::mode(core) == Mode::Port;
    let (groups, sharper) = if port { for_the_port(&rows, groups, &core.data) } else { (groups, Groups::new()) };
    if !sharper.is_empty() {
        lay_sharper(core, sharper, true, page);
    }
    if groups.is_empty() {
        return;
    }
    let (other, theirs, shallow) = other_sizes(&rows, &groups, !port);
    if other.is_empty() {
        return lay(core, groups, false, page);
    }
    let list = other.iter().take(8).cloned().collect::<Vec<_>>().join("\n");
    let more = if other.len() > 8 { "\n…" } else { "" };
    let text = if port {
        t!("These PNGs are not the size of their pictures:\n\n%s%s\n\nYes: the pictures take the new size (sharper, and the file grows; the game has %d MB of memory in the port).\nNo: leave these out.",
           list, more, limits::PORT_MEMORY >> 20)
    } else {
        t!("These PNGs are not the size of their pictures:\n\n%s%s\n\nYes: the pictures take the new size (sharper, and the file grows; the game has about 5 MB of memory free for all the cars of a race).\nNo: leave these out.",
           list, more)
    };
    core.ask(Mark::Warn, tr("Another size"), text, &["Yes", "No", "Cancel"], move |app, k| match k {
        0 if shallow > 0 => {
            let text = t!("%d of them have 16 colours in the game. Give them 256? They keep more detail and take twice the memory.", shallow);
            app.core.ask(Mark::Info, tr("Colours"), text, &["Yes", "No"], move |app, k| lay(&mut app.core, groups, k == 0, page));
        }
        0 => lay(&mut app.core, groups, false, page),
        1 => {
            let mut groups = groups;
            groups.values_mut().for_each(|f| f.retain(|f| !theirs.contains(f)));
            groups.retain(|_, f| !f.is_empty());
            if !groups.is_empty() {
                lay(&mut app.core, groups, false, page);
            }
        }
        _ => {}
    });
}
/// Pictures of the menus and the HUD that go into data\replace for the PC port: the larger ones, and every one of a name that
/// has a sharper picture there already (the port would go on drawing the old one).
fn for_the_port(rows: &[Row], groups: Groups, data: &Path) -> (Groups, Groups) {
    let (mut stay, mut go) = (Groups::new(), Groups::new());
    for (rel, files) in groups {
        for f in files {
            let t = rows.iter().find(|r| r.rel == rel && r.tex.parent == 0 && r.tex.name.eq_ignore_ascii_case(&name_in(&f))).map(|r| &r.tex);
            let larger = t.is_some_and(|t| Pic::size_of(&f).is_some_and(|(w, h)| sharp::times(t, w, h) > 1) || sharp::path_of(data, &t.name).is_some());
            let to = if larger && sharp::is_interface(&rel) { &mut go } else { &mut stay };
            to.entry(rel.clone()).or_default().push(f);
        }
    }
    (stay, go)
}
/// told: where they went is said.
fn lay_sharper(core: &mut Core, groups: Groups, told: bool, page: &'static str) {
    let (n, data) = (groups.values().map(Vec::len).sum::<usize>(), core.data.clone());
    let make = move |_: &Teller| {
        let (mut last, mut lines) = (None, Vec::<Line>::new());
        core_stage().together(|| {
            for (rel, files) in &groups {
                if let Some(d) = edits::sharper(&data, rel, files, &Of::page(page))? {
                    last = Some(d.edit);
                    lines.extend(d.lines);
                }
            }
            Ok::<_, hp2::Fault>(())
        })?;
        Ok((last, lines))
    };
    core.edit(line!("take %d sharper pictures for the port", n), make, move |app| if told {
        app.core.hint("The port draws these pictures sharper; they lie in data\\replace. The PS2 does not see them.");
    });
}
fn lay(core: &mut Core, groups: Groups, deep: bool, page: &'static str) {
    let n: usize = groups.values().map(Vec::len).sum();
    let what = match groups.values().next() {
        Some(f) if n == 1 => line!("take %s", hp2::history::base_name(&f[0])),
        _ => line!("take %d pictures", n),
    };
    let (data, titles) = (core.data.clone(), core.titles());
    let make = move |_: &Teller| {
        let (mut last, mut lines) = (None, Vec::<Line>::new());
        let name = |c: &str| titles.get(c).cloned();
        core_stage().together(|| {
            for (rel, files) in &groups {
                if let Some(d) = edits::pictures(&data, rel, files, deep, &name, &Of::page(page))? {
                    last = Some(d.edit);
                    lines.extend(d.lines);
                }
            }
            Ok::<_, hp2::Fault>(())
        })?;
        Ok((last, lines))
    };
    core.edit(what, make, |_| {});
}
fn core_stage() -> Arc<stage::Stage> {
    stage::current().expect("the window's stage is in use")
}

// ---- the Pictures page -------------------------------------------------------------------------------------------------------

/// The files with pictures: a folder of data and what its files end with.
const FILES: [(&str, &str); 6] = [("GLOBAL", ".tex"), ("GLOBAL", ".BUN"), ("FRONTEND", ".tex"), ("FRONTEND", ".BUN"), ("TRACKS", ".tex"), ("TRACKS", ".BUN")];

/// A file's part of the game in a few words.
pub fn what_is(rel: &str) -> String {
    let up = rel.to_uppercase();
    let parts: Vec<&str> = up.split('/').collect();
    let stem = |s: &str| s.rsplit_once('.').map_or(s, |x| x.0).to_string();
    let last = stem(parts[parts.len() - 1]);
    if up.starts_with("CARS/") && up.ends_with("GEOMETRY.GEO") {
        t!("model of %s", parts[1])
    } else if up == "CARS/TEXTURES.TEX" {
        tr("skins of all the cars").into()
    } else if up == "GLOBAL/GLOBALB.BUN" {
        tr("physics of all the cars, shared pictures").into()
    } else if up == "GLOBAL/INGAMEB.BUN" {
        tr("the race's screens and models").into()
    } else if rel.eq_ignore_ascii_case(hp2::mapcolour::MARKS_FILE) {
        tr("colours of the minimap's marks").into()
    } else if let Some(n) = up.starts_with("TRACKS/TRACKB").then(|| last.get(6..)).flatten() {
        t!("track %s", n)
    } else if up.starts_with("LANGUAGES/") || up.ends_with(".LANG") {
        t!("texts: %s", last.to_lowercase().replace("fe_", ""))
    } else if up.starts_with("FRONTEND/") || up.starts_with("FRONTB") {
        tr("menus").into()
    } else {
        tr(kind_of(rel)).into()
    }
}
/// What a file of the game is, by its ending.
pub fn kind_of(rel: &str) -> &'static str {
    match rel.rsplit_once('.').map_or("", |x| x.1).to_lowercase().as_str() {
        "geo" => "car geometry", "tex" => "texture pack", "bun" => "bundle", "lang" => "texts", "avi" => "movie",
        "msh" => "sound bank index", "msb" => "sound bank", "jbc" => "music", "pck" => "speech",
        "sndbank" => "sound (unused build file)", "replay" => "demo replay", "markers" => "markers", "cam" => "cut-scene camera",
        "nis" => "cut-scene", "ctb" | "ltb" => "engine sound curves", "evt" => "speech events", "irx" => "PS2 module",
        "62" => "the game's program", "tag" => "disc tag", "ico" => "PS2 icon", "table" => "speech table",
        _ => "",
    }
}

pub struct PicturesPage {
    pub panel: Panel,
    rel: String,
    rels: Vec<String>,
    turn: u64,
}
impl Default for PicturesPage {
    fn default() -> PicturesPage {
        PicturesPage { panel: Panel::new("pictures"), rel: String::new(), rels: Vec::new(), turn: 0 }
    }
}
/// The files the page has.
pub fn files(core: &Core) -> Vec<String> {
    let mut rels = vec![assets::CAR_TEXTURES.to_string()];
    for (dir, end) in FILES {
        let mut names = stage::listdir(&core.path(dir)).unwrap_or_default();
        names.retain(|n| n.to_lowercase().ends_with(&end.to_lowercase()));
        names.sort();
        rels.extend(names.iter().map(|n| format!("{dir}/{n}")));
    }
    rels.retain(|r| stage::exists(&core.path(r)));
    rels
}
impl PicturesPage {
    /// The file in view.
    pub fn file(&self) -> &str {
        &self.rel
    }
    fn fresh(&mut self, core: &Core) {
        if self.turn == core.turn {
            return;
        }
        self.turn = core.turn;
        self.rels = files(core);
        if !self.rels.contains(&self.rel) {
            self.rel = self.rels.first().cloned().unwrap_or_default();
        }
        self.panel.set(rows_of(core, &self.rel), number((&self.rel, core.turn)));
    }
    fn open(&mut self, core: &Core, rel: String) {
        self.rel = rel;
        self.panel.set(rows_of(core, &self.rel), number((&self.rel, core.turn)));
    }
    pub fn go(&mut self, core: &mut Core, rel: String, name: Option<String>) {
        self.fresh(core);
        if let Some(r) = self.rels.iter().find(|r| r.eq_ignore_ascii_case(&rel)).cloned() {
            self.open(core, r);
        }
        if let Some(n) = name {
            self.panel.filter(&n);
            self.panel.choose(&n);
            core.filters.insert(Page::Pictures, n);
        }
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        (self.rel.clone(), (!self.rel.is_empty()).then(|| stage::changed(&core.path(&self.rel)) || !self.sharper(core).is_empty()))
    }
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        self.panel.filter(core.filters.get(&Page::Pictures).map_or("", |s| s));
        let (rels, rel, mut to) = (&self.rels, &self.rel, None);
        let back = self.panel.ui(core, ui, Page::Pictures, true, |_, ui| {
            ui.label(RichText::new(tr("File")).color(p().muted));
            let of = |r: &str| format!("{r}   {}", what_is(r));
            let wide = (ui.available_width() - 185.0).clamp(120.0, 420.0);
            let b = ComboBox::from_id_salt("file").width(wide).height(420.0).selected_text(of(rel));
            b.show_ui(ui, |ui| for r in rels {
                if ui.selectable_label(r == rel, of(r)).clicked() {
                    to = Some(r.clone());
                }
            });
        });
        if let Some(r) = to {
            self.open(core, r);
        }
        if back {
            self.restore(core);
        }
    }
    fn restore(&self, core: &mut Core) {
        let rel = self.rel.clone();
        let mine = self.sharper(core);
        let same = rel.is_empty() || !stage::changed(&core.path(&rel));
        if same && mine.is_empty() {
            return core.tell_box(Mark::Info, tr("Restore original"), tr("It is the original already."));
        }
        if !mine.is_empty() {
            let text = t!("Take out the sharper pictures of %s, %d of them? The port draws the game's own again. This is done at once, without Save to game.", &rel, mine.len());
            return core.sure("Restore original", text, move |app| {
                let keys: Vec<String> = mine.iter().map(|n| format!("sharp|{}", n.to_uppercase())).collect();
                app.core.stage.drop_keys(&keys.iter().map(|k| &k[..]).collect::<Vec<_>>());
                let files: Vec<PathBuf> = mine.iter().map(|n| app.core.path(&sharp::rel_of(n))).filter(|p| p.is_file()).collect();
                app.core.run(line!("the original %s", rel), move |_| hp2::history::restore_files(files, "restore"), |app, _| app.load_game());
            });
        }
        let text = t!("Put the original %s back?\n\nIt holds: %s. Everything changed in it goes back, on other pages too.", &rel, what_is(&rel));
        core.sure("Restore original", text, move |app| app.core.file_back(vec![rel.clone()], line!("the original %s", rel), "pictures", Page::Pictures));
    }
    /// The open file's pictures that have a sharper one for the port.
    fn sharper(&self, core: &Core) -> Vec<String> {
        if !sharp::is_interface(&self.rel) {
            return Vec::new();
        }
        self.panel.rows.iter().map(|r| r.tex.name.clone()).filter(|n| sharp::path_of(&core.data, n).is_some()).collect()
    }
    /// Pictures from anywhere: into the open file, or the one that has the most pictures of their names.
    pub fn drop_pictures(&mut self, core: &mut Core, files: Vec<PathBuf>) {
        self.fresh(core);
        let names: FxHashSet<String> = files.iter().flat_map(|f| assets::pictures_of(f)).map(|f| name_in(&f)).collect();
        if names.is_disjoint(&self.panel.names()) {
            let has = |rel: &str| rows_of(core, rel).iter().filter(|r| names.contains(&r.tex.name.to_uppercase())).count();
            let best = [assets::CAR_TEXTURES, assets::GLOBALB].into_iter().max_by_key(|r| has(r)).filter(|r| has(r) > 0);
            if let Some(r) = best {
                self.open(core, r.into());
            }
        }
        self.panel.take(core, files, Page::Pictures);
    }
    pub fn windows(&mut self, _: &mut Core, ctx: &Context) {
        self.panel.windows(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(name: &str, rel: &str, w: usize, h: usize, bpp: u8, parent: u32) -> Row {
        let mut tex = Texture::default();
        (tex.name, tex.width, tex.height, tex.bpp, tex.parent, tex.levels) = (name.into(), w, h, bpp, parent, 1);
        Row { rel: rel.into(), tex, buf: Bytes::default() }
    }
    #[test]
    fn a_file_goes_to_the_picture_of_its_name() {
        let rows = [row("BMW_SKIN1", "a.tex", 8, 8, 8, 0), row("TIRE", "b.tex", 8, 8, 4, 0), row("SHARED", "a.tex", 8, 8, 8, 7)];
        let files = ["x/bmw_skin1.png", "x/Tire@2x.png", "x/shared.png", "x/none.png"].map(PathBuf::from);
        let (g, strange) = sorted(&rows, &files);
        assert_eq!(g["a.tex"], [PathBuf::from("x/bmw_skin1.png")]);
        assert_eq!(g["b.tex"], [PathBuf::from("x/Tire@2x.png")]);
        assert_eq!(strange, ["shared.png", "none.png"], "one that shows another's pixels has none of its own");
    }
    #[test]
    fn another_size_is_noticed() {
        let d = std::env::temp_dir().join(format!("modtool_sizes_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (n, w, h) in [("SAME", 8, 8), ("BIG", 16, 16), ("HUGE", 2048, 16)] {
            Pic::plain(w, h, [9, 9, 9, 255]).write_png(&d.join(format!("{n}.png"))).unwrap();
        }
        let rows = [row("SAME", "a", 8, 8, 8, 0), row("BIG", "a", 8, 8, 4, 0), row("HUGE", "a", 8, 8, 8, 0)];
        let (g, _) = sorted(&rows, &["SAME", "BIG", "HUGE"].map(|n| d.join(format!("{n}.png"))));
        let (said, files, shallow) = other_sizes(&rows, &g, true);
        assert_eq!(said, ["BIG: 8x8 → 16x16", "HUGE: 8x8 → 2048x16  (over the PS2's 1024 a side)"]);
        assert_eq!((files.len(), shallow), (2, 1));
        std::fs::remove_dir_all(d).unwrap();
    }
    /// For the port a larger picture of the menus goes into data\replace, a car's stays in the game's file.
    #[test]
    fn menu_pictures_go_beside_the_game_for_the_port() {
        let d = std::env::temp_dir().join(format!("modtool_sharp_{}", std::process::id()));
        std::fs::create_dir_all(d.join("replace")).unwrap();
        let png = |n: &str, w: usize| {
            let p = d.join(format!("{n}.png"));
            Pic::plain(w, w, [9, 9, 9, 255]).write_png(&p).unwrap();
            p
        };
        let hud = "GLOBAL/HUDTEX.tex";
        let rows = [row("DIAL", hud, 8, 8, 8, 0), row("NEEDLE", hud, 8, 8, 8, 0), row("OLD", hud, 8, 8, 8, 0), row("SKIN", "CARS/TEXTURES.tex", 8, 8, 8, 0)];
        std::fs::write(d.join("replace/old.png"), b"there").unwrap();
        let files = [png("DIAL", 32), png("NEEDLE", 8), png("OLD", 8), png("SKIN", 32)];
        let (stay, go) = for_the_port(&rows, sorted(&rows, &files).0, &d);
        assert_eq!(go[hud], [files[0].clone(), files[2].clone()]);
        assert_eq!((&stay[hud], &stay["CARS/TEXTURES.tex"]), (&vec![files[1].clone()], &vec![files[3].clone()]));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn files_are_said_in_words() {
        assert_eq!(what_is("CARS/BMWM5/GEOMETRY.geo"), "model of BMWM5");
        assert_eq!(what_is("TRACKS/TRACKB12.BUN"), "track 12");
        assert_eq!(what_is("GLOBAL/HUDTEX.tex"), "texture pack");
        assert_eq!(what_is("replace/minimap.ini"), "colours of the minimap's marks");
        assert_eq!(what_is("FRONTEND/FRONTB1.BUN"), "menus");
    }
}
