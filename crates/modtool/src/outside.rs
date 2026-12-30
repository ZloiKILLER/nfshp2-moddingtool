//! Pictures open in the player's own image editor: every save there comes back as an edit.

use crate::app::{App, Core, Pick};
use crate::lang::tr;
use crate::win;
use hp2::line;
use hp2::pic::Pic;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

type Take = Arc<dyn Fn(&mut App, PathBuf) + Send + Sync>;
type State = Option<(SystemTime, u64)>;

struct Watched {
    path: PathBuf,
    seen: State,
    taken: State,
    take: Take,
}
#[derive(Default)]
pub struct Outside {
    files: Vec<Watched>,
    looked: Option<Instant>,
    dir: Option<PathBuf>,
}
fn state(p: &Path) -> State {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
impl Watched {
    /// True once after each save there, when the file is whole again.
    fn look(&mut self) -> bool {
        let now = state(&self.path);
        let still = std::mem::replace(&mut self.seen, now) == now;
        if now.is_none() || now == self.taken || !still || Pic::read(&self.path).is_err() {
            return false;       // untouched, or being written
        }
        self.taken = now;
        true
    }
}
impl Outside {
    pub fn any(&self) -> bool {
        !self.files.is_empty()
    }
    pub fn forget(&mut self) {
        self.files.clear();
    }
    /// The files saved since the last look, a second ago.
    pub fn look(&mut self) -> Vec<(impl FnOnce(&mut App, PathBuf) + use<>, PathBuf)> {
        if self.files.is_empty() || self.looked.is_some_and(|t| t.elapsed().as_millis() < 900) {
            return Vec::new();
        }
        self.looked = Some(Instant::now());
        self.files.iter_mut().filter_map(|w| w.look().then(|| {
            let take = w.take.clone();
            (move |app: &mut App, p| take(app, p), w.path.clone())
        })).collect()
    }
}
impl Drop for Outside {
    fn drop(&mut self) {
        if let Some(d) = &self.dir {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn open(core: &Core, path: &Path) -> bool {
    let exe = core.settings.text("image_editor");
    if !exe.is_empty() && Path::new(exe).is_file() {
        return std::process::Command::new(exe).arg(path).spawn().is_ok();
    }
    win::open(path, "edit") || win::open(path, "open")
}
pub fn choose_editor(core: &mut Core, then: impl FnOnce(&mut App) + Send + 'static) {
    let filters = vec![(tr("Programs").to_string(), vec!["exe"])];
    let what = Pick { title: tr("The program to edit pictures with").into(), filters, ..Pick::default() };
    core.pick(what, |app, p| {
        app.core.settings.set("image_editor", p[0].to_string_lossy());
        then(app);
    });
}
/// A picture given to the image editor as <name>.png; take(path) lays the edit after every save there.
pub fn edit(core: &mut Core, name: &str, pic: &Pic, take: impl Fn(&mut App, PathBuf) + Send + Sync + 'static) {
    let dir = core.outside.dir.get_or_insert_with(|| std::env::temp_dir().join(format!("nfshp2edit_{}", std::process::id()))).clone();
    let path = dir.join(format!("{name}.png"));
    if let Err(e) = std::fs::create_dir_all(&dir).map_err(hp2::Fault::from).and_then(|_| pic.write_png(&path)) {
        return core.fail(None, &e);
    }
    let now = state(&path);
    core.outside.files.retain(|w| w.path != path);
    core.outside.files.push(Watched { path: path.clone(), seen: now, taken: now, take: Arc::new(take) });
    let said = line!("%s is open in the image editor: every save there comes here by itself", name);
    if open(core, &path) {
        return core.say(said);
    }
    choose_editor(core, move |app| if open(&app.core, &path) { app.core.say(said) });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_save_is_seen_once_and_only_when_whole() {
        let p = std::env::temp_dir().join(format!("modtool_watch_{}.png", std::process::id()));
        Pic::plain(4, 4, [1, 2, 3, 255]).write_png(&p).unwrap();
        let now = state(&p);
        let mut w = Watched { path: p.clone(), seen: now, taken: now, take: Arc::new(|_, _| {}) };
        assert!(!w.look(), "untouched");
        std::fs::write(&p, b"half a pict").unwrap();
        assert!(!w.look() && !w.look(), "being written");
        Pic::plain(9, 4, [1, 2, 3, 255]).write_png(&p).unwrap();
        assert!(!w.look(), "just changed");
        assert!(w.look());
        assert!(!w.look(), "taken already");
        std::fs::remove_file(&p).unwrap();
        assert!(!w.look() && !w.look());
    }
}
