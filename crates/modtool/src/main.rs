//! NFSHP2 Mod Tool: the cars, tracks, pictures, texts, sounds and movies of the PC port of Need for Speed: Hot Pursuit 2.
//! Without arguments, or with a game's folder, its window; with a command (cli.rs), that and no window.
#![windows_subsystem = "windows"]

mod app;
mod carview;
mod cli;
mod frame;
mod help;
mod lang;
mod outside;
mod pages;
mod play;
mod rooms;
mod ru;
mod ru_new;
#[cfg(feature = "check")]
mod script;
mod search;
mod settings;
mod theme;
mod thumbs;
mod trackview;
mod ui;
mod view;
mod wave;
mod win;
mod zoom;

use eframe::egui::{IconData, ViewportBuilder};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

/// As it is said to people and written into mods; Cargo.toml has it with a third number.
pub const VERSION: &str = "0.17";

/// The windows' icon: the largest picture of the program's own.
pub fn icon() -> Arc<IconData> {
    static ICON: LazyLock<Arc<IconData>> = LazyLock::new(|| {
        Arc::new(win::largest_icon(include_bytes!("../modtool.ico")).map_or_else(IconData::default, |p| IconData {
            width: p.w as u32, height: p.h as u32, rgba: p.px,
        }))
    });
    ICON.clone()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cli::run(&args) {
        std::process::exit(code);
    }
    #[cfg(feature = "check")]
    if win::desktop() != "mmtests" {
        win::attach_console();
        eprintln!("a build for the checks opens its window only on the hidden desktop: tests/hidden.py");
        std::process::exit(3);
    }
    win::tell_of_panics(app::NAME);
    let [size, least] = app::window_sizes(win::screen(), settings::Settings::load().scale());
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default().with_title(app::NAME).with_inner_size(size).with_min_inner_size(least).with_icon(icon()),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let game = args.first().map(PathBuf::from);
    if let Err(e) = eframe::run_native(app::NAME, options, Box::new(|cc| Ok(Box::new(app::App::new(cc, game))))) {
        win::message(app::NAME, &format!("{}\n\n{e}", lang::tr("The window cannot be opened: this program needs OpenGL 3.3.")));
        std::process::exit(1);
    }
}
