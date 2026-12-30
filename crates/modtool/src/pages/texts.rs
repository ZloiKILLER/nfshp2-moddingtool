//! The texts of the game in every language, and beside them those the PC port shows of its own.

use super::pictures::number;
use crate::app::{Core, Page, Pick};
use crate::lang::tr;
use crate::theme::p;
use crate::ui::{self, Chosen, Col, col};
use crate::{t, ui::Button};
use eframe::egui::{Align, Context, Grid, Key, Layout, Modifiers, RichText, TextEdit, Ui};
use hp2::edits::{self, Of, TextId};
use hp2::history::base_name;
use hp2::text::{self, PortTexts, TABLES, Texts};
use hp2::{line, stage};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const COLS: [Col; 9] = [
    col("ID", 84.0), col("English", 130.0), col("French", 130.0), col("German", 130.0), col("Italian", 130.0), col("Spanish", 130.0),
    col("Swedish", 130.0), col("Id", 130.0), col("Longest", 130.0),
];

struct Row {
    /// None: a string of the port's own menus.
    id: Option<i32>,
    cells: Vec<String>,
}
struct Form {
    id: i32,
    fields: Vec<(&'static str, String)>,
    /// The languages in which the port shows its own.
    over: Vec<&'static str>,
    fresh: bool,
}
pub struct TextsPage {
    turn: u64,
    files: Texts,
    port: BTreeMap<String, PortTexts>,
    changed: bool,
    with_port: bool,
    rows: Vec<Row>,
    shown: u64,
    chosen: Chosen,
    /// The chosen text, kept when the rows are others.
    at: Option<i32>,
    jump: bool,
    form: Option<Form>,
}
impl Default for TextsPage {
    fn default() -> TextsPage {
        TextsPage {
            turn: 0, files: Vec::new(), port: BTreeMap::new(), changed: false, with_port: true, rows: Vec::new(), shown: 0,
            chosen: Chosen::default(), at: None, jump: false, form: None,
        }
    }
}
fn named(lang: &str) -> String {
    let mut c = lang.chars();
    c.next().into_iter().chain(c.flat_map(char::to_lowercase)).collect()
}
fn table_filter() -> Vec<(String, Vec<&'static str>)> {
    vec![(tr("Table").into(), vec!["tsv", "txt"])]
}

impl TextsPage {
    fn fresh(&mut self, core: &Core) {
        if self.turn == core.turn {
            return;
        }
        (self.turn, self.shown) = (core.turn, 0);
        self.files = text::load_all(&core.data, &TABLES, stage::read).unwrap_or_default();
        self.port = text::port_texts(&core.data);
        self.changed = self.files.iter().any(|f| stage::changed(&text::lang_path(&core.data, f.0)));
    }
    fn game_text(&self, lang: &str, id: i32) -> String {
        text::of(&self.files, lang).and_then(|f| f.text(id)).unwrap_or_default()
    }
    fn port_text(&self, lang: &str, id: i32) -> Option<&String> {
        self.port.get(lang)?.over.get(&id)
    }
    /// The rows under the filter: every text as the game shows it, then the port's own strings.
    fn fill(&mut self, core: &Core, words: &str) {
        let words = words.trim().to_lowercase();
        let key = number((self.turn, &words, self.with_port));
        if self.shown == key {
            return;
        }
        self.shown = key;
        let mine: BTreeSet<i32> = core.stage.value_of::<BTreeMap<TextId, String>>("texts").iter().flat_map(|v| v.keys().map(|k| k.1)).collect();
        let has = |cells: &[String]| words.is_empty() || cells.iter().any(|c| c.to_lowercase().contains(&words));
        let mut rows = Vec::new();
        for id in self.files.first().iter().flat_map(|f| f.1.texts.keys().copied()) {
            let ports = |l: &str| self.port_text(l, id).filter(|_| self.with_port).cloned();
            let mut cells = vec![id.to_string()];
            cells.extend(TABLES.iter().map(|l| ports(l).unwrap_or_else(|| self.game_text(l, id))));
            if !has(&cells) {
                continue;
            }
            if mine.contains(&id) {
                cells[0] += " ●";
            }
            if TABLES.iter().any(|l| ports(l).is_some()) {
                cells[0] += tr(" port");
            }
            rows.push(Row { id: Some(id), cells });
        }
        if self.with_port {
            // its menus, in English and the translations of data/lang
            let mut own: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
            for (l, t) in &self.port {
                t.own.iter().for_each(|(english, s)| _ = own.entry(english).or_default().insert(l, s));
            }
            for (english, by) in own {
                let mut cells = vec![tr("port").to_string()];
                cells.extend(TABLES.iter().map(|l| by.get(l).copied().unwrap_or(if *l == "ENGLISH" { english } else { "" }).to_string()));
                if has(&cells[1..]) {
                    rows.push(Row { id: None, cells });
                }
            }
        }
        self.rows = rows;
        self.chosen = Chosen::default();
        if let Some(k) = self.at.and_then(|id| self.rows.iter().position(|r| r.id == Some(id))) {
            self.chosen.only(k);
        }
    }
    pub fn head(&mut self, core: &mut Core) -> (String, Option<bool>) {
        self.fresh(core);
        (String::new(), (!self.files.is_empty()).then_some(self.changed))
    }
    pub fn go(&mut self, core: &mut Core, id: i32) {
        core.filters.remove(&Page::Texts);
        (self.at, self.jump, self.shown) = (Some(id), true, 0);
    }

    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        self.fresh(core);
        let words = core.filters.get(&Page::Texts).cloned().unwrap_or_default();
        self.fill(core, &words);
        let mut back = false;
        ui::side(ui, "texts", |ui| back = ui::danger(ui, "Restore original"), |ui| self.side(core, ui));
        if back {
            self.restore(core);
        }
        ui::rest(ui, |ui| {
            if self.files.is_empty() {
                ui::muted(ui, tr("no texts in this game"));
                return;
            }
            let jump = self.chosen.first().filter(|_| std::mem::take(&mut self.jump));
            let rows = &self.rows;
            let hit = ui::table(ui, "texts table", &COLS, rows.len(), &self.chosen, jump, &mut |i| rows[i].cells.clone());
            if let Some(h) = hit {
                self.chosen.only(h.row);
                self.at = self.rows[h.row].id;
                if h.double {
                    self.edit(core);
                }
            }
        });
    }
    fn side(&mut self, core: &mut Core, ui: &mut Ui) {
        if ui::accent(ui, "Edit…") {
            self.edit(core);
        }
        ui::note(ui, "Double-click a line does the same.");
        ui::head(ui, "AS A TABLE");
        if ui::button(ui, "Save as a table…") {
            let what = Pick { title: tr("Save the table as").into(), filters: table_filter(), save: Some("texts.tsv".into()), ..Pick::default() };
            core.pick(what, |app, mut got| {
                let (data, mut to) = (app.core.data.clone(), got.remove(0));
                if to.extension().is_none() {
                    to.set_extension("tsv");
                }
                let shown = to.display().to_string();
                app.core.run(line!("save %s", base_name(&to)), move |_| text::export_tsv(&data, &to), move |app, n| app.core.say(line!("%d texts saved in %s", n, shown)));
            });
        }
        if ui::button(ui, "Take a table…") {
            core.pick_file(tr("A table of texts").into(), table_filter(), |app, p| take_table(&mut app.core, p));
        }
        ui::note(ui, "For Excel, LibreOffice or any text editor (tab-separated, UTF-8). Only the letters the game has can be shown.");
        ui::head(ui, "PC PORT");
        ui::check(ui, &mut self.with_port, "Show the port's texts");
        ui::note(ui, "The PC port has texts of its own in data\\lang. They are only shown here, and they win over the game's.");
    }
    fn edit(&mut self, core: &mut Core) {
        let Some(row) = self.chosen.first().and_then(|k| self.rows.get(k)) else { return core.hint("Select a line first.") };
        let Some(id) = row.id else { return core.hint("This text is the PC port's own: it is in data\\lang, one file for each language.") };
        self.form = Some(Form {
            id,
            fields: self.files.iter().map(|f| (f.0, self.game_text(f.0, id))).collect(),
            over: self.files.iter().map(|f| f.0).filter(|l| self.port_text(l, id).is_some()).collect(),
            fresh: true,
        });
    }
    /// A form is open: the window's keys are its own.
    pub fn busy(&self) -> bool {
        self.form.is_some()
    }
    pub fn windows(&mut self, core: &mut Core, ctx: &Context) {
        let Some(mut form) = self.form.take() else { return };
        let mut done = None;
        let stays = ui::form(ctx, "text form", 760.0, &t!("Text %d", form.id), |ui| {
            let wide = ui.available_width() - 66.0;
            Grid::new("languages").spacing([10.0, 6.0]).show(ui, |ui| for (i, (l, s)) in form.fields.iter_mut().enumerate() {
                ui.label(RichText::new(named(l)).color(p().muted));
                let r = ui.add_sized([wide, 26.0], TextEdit::singleline(s).margin([6, 4]));
                if i == 0 && std::mem::take(&mut form.fresh) {
                    r.request_focus();
                }
                ui.end_row();
            });
            ui.add_space(8.0);
            ui::muted(ui, tr("@ is a line break, \\x80.. are pad buttons, %s and %d are filled in by the game."));
            if !form.over.is_empty() {
                let all = form.over.iter().map(|l| named(l)).collect::<Vec<_>>().join(", ");
                ui.add_space(4.0);
                ui.add(eframe::egui::Label::new(RichText::new(t!("The PC port shows its own text instead in: %s.", all)).color(p().err)).wrap());
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if Button::new(tr("Cancel")).show(ui).clicked() {
                    done = Some(false);
                }
                if Button::new(tr("OK")).accent().show(ui).clicked() {
                    done = Some(true);
                }
            });
        });
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            done = Some(true);
        }
        match done {
            Some(true) => {
                let id = form.id;
                let new: BTreeMap<TextId, String> = form.fields.into_iter().filter(|(l, s)| *s != self.game_text(l, id)).map(|(l, s)| ((l.into(), id), s)).collect();
                if !new.is_empty() {
                    match edits::set_texts(&core.data, &new, &Of::page(Page::Texts.name())) {
                        Ok(said) => core.warn(&said),
                        Err(e) => core.fail(None, &e),
                    }
                }
            }
            None if stays => self.form = Some(form),
            _ => {}
        }
    }
    fn restore(&self, core: &mut Core) {
        if !self.changed {
            return core.hint("It is the original already.");
        }
        let rel = |p: PathBuf| p.strip_prefix(&core.data).unwrap_or(Path::new("")).to_string_lossy().replace('\\', "/");
        let files: Vec<String> = self.files.iter().map(|f| rel(text::lang_path(&core.data, f.0))).collect();
        core.sure("Restore original", tr("Put the original texts back in every language? The cars' names and figures in the menus are texts too."), move |app| {
            app.core.file_back(files, line!("the original texts"), "texts", Page::Texts);
        });
    }
}
pub fn take_table(core: &mut Core, p: PathBuf) {
    let data = core.data.clone();
    core.edit(line!("take %s", base_name(&p)), move |_| edits::take_texts(&data, &p, &Of::page(Page::Texts.name())), |_| ());
}
