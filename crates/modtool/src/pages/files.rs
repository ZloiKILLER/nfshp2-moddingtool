//! Every file of the game: its size, what it is, which page changes it, and whether the game uses it.

use super::pictures::number;
use crate::app::{Core, Page, SECTIONS};
use crate::lang::{say, tr};
use crate::t;
use crate::theme::p;
use crate::ui::{self, Chosen, Col, col, number_col};
use eframe::egui::{Align, Layout, RichText, Ui, vec2};
use hp2::files::{self, Class, Entry};
use hp2::history::base_name;
use std::collections::BTreeSet;

const COLS: [Col; 5] = [col("FILE", 300.0), number_col("SIZE", 100.0), col("TYPE", 170.0), col("PAGE", 110.0), col("STATUS", 0.0)];
const SHOW: [(&str, &[Class]); 5] = [
    ("all", &[]), ("used", &[Class::Used]), ("unused or not seen", &[Class::Unused, Class::NotSeen]),
    ("port files and backups", &[Class::Port, Class::Backup, Class::Unlisted]), ("empty", &[Class::Empty])];

#[derive(Clone)]
enum Row {
    /// A folder, by its path.
    Folder(String),
    File(usize),
}
#[derive(Default)]
pub struct FilesPage {
    turn: u64,
    asked: bool,
    all: Vec<Entry>,
    rows: Vec<Row>,
    shown: u64,
    show: usize,
    open: BTreeSet<String>,
    chosen: Chosen,
}
/// The words of the tab a page has in the window.
pub fn page_name(page: &str) -> &'static str {
    SECTIONS.iter().flat_map(|s| s.pages.iter()).find(|p| p.0.name() == page).map_or("", |p| tr(p.1))
}
impl FilesPage {
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        if self.turn != core.turn {
            (self.turn, self.asked, self.shown) = (core.turn, false, 0);
            self.all.clear();
        }
        if !self.asked && !core.busy() {
            self.asked = true;
            let (data, turn) = (core.data.clone(), core.turn);
            core.run("look through the files", move |_| files::survey(&data), move |app, all| if app.core.turn == turn {
                (app.files.all, app.files.shown) = (all, 0);
            });
        }
        let words = core.filters.get(&Page::Files).cloned().unwrap_or_default().trim().to_uppercase();
        let key = number((&words, self.show, &self.open));
        if self.shown != key {
            self.fill(&words);
            self.shown = key;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Show")).color(p().muted));
            let names: Vec<String> = SHOW.iter().map(|s| tr(s.0).into()).collect();
            ui.allocate_ui_with_layout(vec2(280.0, 26.0), Layout::left_to_right(Align::Center), |ui| ui::combo(ui, "files shown", &mut self.show, &names));
            ui.add_space(8.0);
            if !self.all.is_empty() {
                let of = |c: &[Class]| self.all.iter().filter(|e| c.contains(&e.class)).count();
                ui::cut_label(ui, &t!("%d files: %d used, %d unused or not seen", self.all.len(), of(SHOW[1].1), of(SHOW[2].1)));
            }
        });
        ui.add_space(4.0);
        ui::from_below(ui, |ui| {
            ui::muted(ui, tr("Used: the game asks for the file by name, or the port read it in its test runs (the five recorded demos), or a file of the same numbered family was read. Unused: no name the game builds matches it. Files outside the index belong to the port."));
            ui.add_space(4.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let (all, rows, open) = (&self.all, &self.rows, &self.open);
                let searched = !words.is_empty();
                let hit = ui::table(ui, "files table", &COLS, rows.len(), &self.chosen, None, &mut |i| match &rows[i] {
                    Row::Folder(f) => vec![format!("{} {f}/", if searched || open.contains(f) { "▾" } else { "▸" }), String::new(), String::new(), String::new(), String::new()],
                    Row::File(i) => {
                        let e = &all[*i];
                        let in_folder = if e.rel.contains('/') { "        " } else { "    " };
                        let real = e.real.as_ref().map(|r| format!("   = {}", base_name(r.as_ref()))).unwrap_or_default();
                        vec![format!("{in_folder}{}{real}", base_name(e.rel.as_ref())), spaced(e.size), tr(e.kind).into(), page_name(e.page).into(), say(&e.status())]
                    }
                });
                let Some(h) = hit else { return };
                self.chosen.only(h.row);
                if let Row::Folder(f) = self.rows[h.row].clone() && ui.input(|i| i.pointer.primary_clicked()) && !self.open.remove(&f) {
                    self.open.insert(f);
                }
            });
        });
    }
    /// The files under the choice and the filter, by their folders; a filter opens them all.
    fn fill(&mut self, words: &str) {
        let want = SHOW[self.show].1;
        let has = |e: &Entry| (want.is_empty() || want.contains(&e.class))
            && (e.rel.to_uppercase().contains(words) || e.real.as_ref().is_some_and(|r| r.to_uppercase().contains(words)));
        self.rows.clear();
        let mut seen = BTreeSet::new();
        // a folder's files together, whatever order they come in; those of no folder last
        let mut order: Vec<usize> = (0..self.all.len()).filter(|i| has(&self.all[*i])).collect();
        let folder = |i: usize| self.all[i].rel.rsplit_once('/').map_or("", |x| x.0);
        order.sort_by_key(|i| (folder(*i).is_empty(), folder(*i).to_uppercase()));
        for i in order {
            let f = folder(i);
            if !f.is_empty() && seen.insert(f) {
                self.rows.push(Row::Folder(f.into()));
            }
            if f.is_empty() || !words.is_empty() || self.open.contains(f) {
                self.rows.push(Row::File(i));
            }
        }
        self.chosen = Chosen::default();
    }
}
/// 1234567: 1 234 567.
fn spaced(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(if crate::lang::now().code == "en" { ',' } else { ' ' });
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_size_has_its_thousands_apart() {
        assert_eq!([0, 999, 1000, 1234567].map(super::spaced), ["0", "999", "1,000", "1,234,567"]);
    }
}
