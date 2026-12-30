//! A game folder made up for a test: a few small files, nothing of the real game.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

pub const TEX: &str = "CARS/TEXTURES.tex";
pub const GEO: &str = "CARS/AAA/GEOMETRY.geo";
pub const GLB: &str = "GLOBAL/GLOBALB.BUN";

pub struct Game {
    pub dir: tempfile::TempDir,
    pub data: PathBuf,
}

impl Game {
    pub fn new() -> Game {
        Game::within("")
    }
    /// In a folder of that name under the test's own.
    pub fn within(folder: &str) -> Game {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join(folder).join("data");
        let g = Game { dir, data };
        for (rel, b) in [(TEX, "disc textures"), (GEO, "disc car"), (GLB, "disc globals"),
                         ("SOUND/JUKEBOXM.JBC", "disc music"), ("SOUND/JUKEBOXM.HDR", "disc music list"),
                         ("index.txt", "00000001 CARS/TEXTURES.tex\n00000002 CARS/AAA/GEOMETRY.geo\n")] {
            g.put(rel, b.as_bytes());
        }
        g
    }
    pub fn root(&self) -> &Path {
        self.dir.path()
    }
    pub fn path(&self, rel: &str) -> PathBuf {
        hp2::history::under(&self.data, rel)
    }
    pub fn put(&self, rel: &str, b: &[u8]) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        fs::read(self.path(rel)).ok()
    }
    /// What it holds, as text ("-": no such file).
    pub fn text(&self, rel: &str) -> String {
        self.read(rel).map_or("-".into(), |b| String::from_utf8_lossy(&b).into_owned())
    }
    pub fn save(&self, rel: &str, b: &[u8]) -> hp2::Res<()> {
        hp2::history::write_files([(self.path(rel), b.to_vec())], "write").map(|_| ())
    }
    /// Unfinished files: there must never be one.
    pub fn leftovers(&self) -> Vec<PathBuf> {
        hp2::history::walk(self.root())
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "new" || e == "part"))
            .collect()
    }
}

/// The file held as another program holds it: it can be neither written nor replaced.
pub fn held(p: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(1).open(p).unwrap()
}
