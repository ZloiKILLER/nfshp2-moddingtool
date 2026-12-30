//! The PS2's disc: an image of it opened as a game's folder, and a new image made of the game as it is now.

use crate::app::{Core, Mark, Pick};
use crate::lang::{say, tr};
use crate::t;
use crate::ui::{self, Button};
use eframe::egui::{Id, TextEdit, Ui};
use hp2::history::{base_name, norm};
use hp2::{Line, disc, iso, line};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct DiscPage {
    /// The original image and the new one.
    fields: Option<[String; 2]>,
}
fn images() -> Vec<(String, Vec<&'static str>)> {
    vec![(tr("Disc image").into(), vec!["iso"])]
}
impl DiscPage {
    pub fn ui(&mut self, core: &mut Core, ui: &mut Ui) {
        ui.set_max_width(ui.available_width().min(1100.0));
        ui::muted(ui, tr("Builds a PS2 disc image with all your changes, for PCSX2, OPL or a burned disc. The boot files, the PS2 logo and the system modules come from the original image; the game's archive is rebuilt from the installed game."));
        ui.add_space(8.0);
        let fields = self.fields.get_or_insert_with(|| [core.settings.text("iso").into(), String::new()]);
        let mut browse = None;
        for (i, (name, text)) in ["Original image (.iso)", "New image"].into_iter().zip(fields.iter_mut()).enumerate() {
            ui.horizontal(|ui| {
                ui::named(ui, name, 160.0, 26.0, 104.0, TextEdit::singleline(text).id(Id::unique(("disc", i))));
                if Button::new(tr("Browse…")).wide(ui).show(ui).clicked() {
                    browse = Some(i);
                }
            });
        }
        match browse {
            Some(0) => core.pick_file(tr("The original disc image").into(), images(), |app, p| {
                let f = app.disc.fields.get_or_insert_default();
                if f[1].trim().is_empty() {
                    f[1] = p.with_file_name(format!("{} (modded).iso", p.file_stem().unwrap_or_default().to_string_lossy())).display().to_string();
                }
                f[0] = p.display().to_string();
            }),
            Some(_) => {
                let what = Pick { title: tr("The new disc image").into(), filters: images(), save: Some("NFSHP2 (modded).iso".into()), ..Pick::default() };
                core.pick(what, |app, mut p| app.disc.fields.get_or_insert_default()[1] = p.remove(0).with_extension("iso").display().to_string());
            }
            None => {}
        }
        ui.add_space(6.0);
        if Button::new(tr("Build disc image")).accent().show(ui).clicked() {
            self.make(core, false);
        }
        ui.add_space(8.0);
        ui::muted(ui, tr("The original must be the disc the game was installed from; it is only read. Only the game's own files go in: the port's translations, menu pages and settings stay in the port. Resized textures are not recommended on a disc yet (they are listed before the image is built); models much denser than the originals may lose parts of a frame on a PS2. The image is read back and checked after it is built. Try it in PCSX2 before you burn a disc."));
    }
    /// without: the edits not saved stay out of the image.
    fn make(&mut self, core: &mut Core, without: bool) {
        let [src, dst] = self.fields.clone().unwrap_or_default().map(|s| PathBuf::from(s.trim()));
        let why = if !src.is_file() {
            "Choose the original disc image first."
        } else if dst.as_os_str().is_empty() {
            "Choose where to save the new image."
        } else if norm(&src) == norm(&dst) {
            "The new image must be another file than the original."
        } else {
            ""
        };
        if !why.is_empty() {
            return core.tell_box(Mark::Info, tr("Disc image"), tr(why));
        }
        if !core.stage.is_empty() && !without {
            let text = tr("The image is made of the game's saved files. Save your changes to the game first?\n\nNo: the image without them.");
            return core.ask(Mark::Warn, tr("Disc image"), text, &["Yes", "No", "Cancel"], |app, k| match k {
                0 => app.core.save_game(Some(Box::new(|app| app.disc.make(&mut app.core, false)))),
                1 => app.disc.make(&mut app.core, true),
                _ => {}
            });
        }
        core.settings.set("iso", src.display().to_string());
        if dst.exists() {
            return core.sure("Disc image", t!("%s already exists. Replace it?", dst.display().to_string()), move |app| build(&mut app.core, src, dst));
        }
        build(core, src, dst);
    }
}
fn build(core: &mut Core, src: PathBuf, dst: PathBuf) {
    let data = core.data.clone();
    core.run("build the disc image", move |tell| {
        let warned = iso::ps2_warnings(&data)?;
        warned.iter().for_each(|l| tell.say(line!("warning: %s", l)));
        // writing is one half of the work, reading back the other
        let r = iso::build(&src, &data, &dst, &mut |l| tell.say(l), &|k, n| tell.share(k, n * 2))?;
        let bad = iso::check(&dst, &data, &mut |l| tell.say(l), &|k, n| tell.share(n + k, n * 2))?;
        Ok((bad, r.over_dvd5, warned, dst))
    }, |app, (bad, large, warned, dst)| {
        let core = &mut app.core;
        if bad > 0 {
            return core.tell_box(Mark::Error, tr("Disc image"), t!("%d files of the new image do not read back as they are in the game: do not use it. The log names them.", bad));
        }
        let dst = dst.display().to_string();
        let mut text = t!("The image is built and checked:\n%s", &dst);
        if large {
            text += tr("\n\nIt is larger than a single-layer DVD (4.38 GB): fine for PCSX2 and OPL, but burning it needs a dual-layer disc.");
        }
        if !warned.is_empty() {
            text += &t!("\n\nMay not work on a PS2:\n%s", warned.iter().take(10).map(say).collect::<Vec<_>>().join("\n"));
        }
        core.tell_box(if warned.is_empty() { Mark::Info } else { Mark::Warn }, tr("Disc image"), text);
        core.say(line!("disc image built: %s", dst));
    });
}

// ---- an image opened -------------------------------------------------------------------------------------------------------------

/// An image to choose: a retail disc of any region, or the A0.98 prototype.
pub fn pick(core: &mut Core) {
    let filters = vec![(tr("PS2 disc image").into(), vec!["iso"]), (tr("All files").into(), vec!["*"])];
    core.pick_file(tr("Select a disc image of the game").into(), filters, |app, p| open(&mut app.core, p));
}
/// Unpacked once into a folder beside it, then that folder opened; the same image again opens the folder at once.
pub fn open(core: &mut Core, image: PathBuf) {
    let image = std::path::absolute(&image).unwrap_or(image);
    let name = base_name(&image);
    if !disc::is_disc(&image) {
        let text = t!("%s is not a disc image of Hot Pursuit 2 (no NFSHP2\\ZZDATA.BIN, nor DATA.BIN at its root).", &name);
        return core.tell_box(Mark::Error, tr("Not the game's disc"), text);
    }
    let key = image.display().to_string();
    let (known, beside) = (PathBuf::from(core.settings.of("discs", &key)), disc::folder_for(&image));
    if let Some(r) = [known, beside.clone()].into_iter().find(|r| !r.as_os_str().is_empty() && disc::unpacked(&image, r)) {
        core.say(line!("%s: opened as unpacked before, %s", &name, r.display().to_string()));
        return core.tell.call(move |app| app.open_game(r));
    }
    let gb = image.metadata().map_or(0, |m| m.len()) as f64 / 1e9;
    let elsewhere = move |core: &mut Core, image: PathBuf| {
        let title = t!("Select an empty folder for the disc's files (about %.1f GB)", gb);
        core.pick(Pick { title, folder: true, ..Pick::default() }, move |app, mut p| {
            let root = p.remove(0);
            if disc::unpacked(&image, &root) {
                app.core.settings.set_of("discs", &image.display().to_string(), root.display().to_string());
                return app.open_game(root);
            }
            if holds_a_game(&root) {
                let text = t!("%s already has a data folder: choose an empty one.", root.display().to_string());
                return app.core.tell_box(Mark::Error, tr("Folder not empty"), text);
            }
            unpack(&mut app.core, image, root);
        });
    };
    // another game is there already (a half-done unpacking of this image has no index yet, and is done again)
    if holds_a_game(&beside) {
        return elsewhere(core, image);
    }
    let text = t!("The pages read the game's files from a folder: the image is unpacked once (about %.1f GB) into\n\n%s\n\nYour changes are saved there. Yes: unpack there. No: choose another folder.", gb, beside.display().to_string());
    core.ask(Mark::Info, tr("Open the disc image"), text, &["Yes", "No", "Cancel"], move |app, k| match k {
        0 => unpack(&mut app.core, image, beside),
        1 => elsewhere(&mut app.core, image),
        _ => {}
    });
}
fn holds_a_game(root: &Path) -> bool {
    root.join("data").join("index.txt").is_file()
}
fn unpack(core: &mut Core, image: PathBuf, root: PathBuf) {
    if let Err(e) = std::fs::create_dir_all(&root) {
        let text = t!("%s cannot be made: %s", root.display().to_string(), e.to_string());
        return core.tell_box(Mark::Error, tr("Open the disc image"), text);
    }
    let (key, name, to) = (image.display().to_string(), base_name(&image), root.clone());
    let work = move |tell: &crate::app::Teller| disc::unpack(&image, &to, &mut |l: Line| tell.say(l), &|k, n| tell.share(k, n));
    core.run(line!("Unpacking %s", name), work, move |app, _| {
        app.core.settings.set_of("discs", &key, root.display().to_string());
        app.open_game(root);
    });
}
