//! What the window keeps between runs: ~/.modtool.json. The first run takes the language, the theme, the game and the image
//! editor over from the program before this one (~/.hp2assets.json), which stays as it is.

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

pub struct Settings {
    path: PathBuf,
    all: Map<String, Value>,
}
fn read(p: &Path) -> Option<Map<String, Value>> {
    match serde_json::from_slice(&std::fs::read(p).ok()?).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}
impl Settings {
    pub fn load() -> Settings {
        #[cfg(feature = "check")]
        if let Some(p) = std::env::var_os("MODTOOL_SETTINGS") {
            return Settings::from(p.into(), Path::new(""));
        }
        let home = std::env::home_dir().unwrap_or_default();
        Settings::from(home.join(".modtool.json"), &home.join(".hp2assets.json"))
    }
    pub fn from(path: PathBuf, older: &Path) -> Settings {
        let all = read(&path).unwrap_or_else(|| {
            let mut m = read(older).unwrap_or_default();
            m.retain(|k, _| ["lang", "theme", "accent", "game", "graphics", "ps2_limits", "image_editor", "tex_view"].contains(&k.as_str()));
            m
        });
        Settings { path, all }
    }
    pub fn text(&self, key: &str) -> &str {
        self.all.get(key).and_then(Value::as_str).unwrap_or("")
    }
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.all.get(key)
    }
    pub fn flag(&self, key: &str, unless: bool) -> bool {
        self.all.get(key).map_or(unless, |v| v.as_bool().unwrap_or_else(|| v.as_i64().map_or(unless, |i| i != 0)))
    }
    pub fn number(&self, key: &str, unless: f64) -> f64 {
        self.all.get(key).and_then(Value::as_f64).unwrap_or(unless)
    }
    /// Settings > UI scale.
    pub fn scale(&self) -> f32 {
        self.number("ui_scale", 1.0).clamp(1.0, 2.0) as f32
    }
    /// A value of a table that is itself a value.
    pub fn of(&self, table: &str, key: &str) -> &str {
        self.all.get(table).and_then(|t| t.get(key)).and_then(Value::as_str).unwrap_or("")
    }
    /// Kept at once.
    pub fn set(&mut self, key: &str, v: impl Into<Value>) {
        let v = v.into();
        if self.all.get(key) != Some(&v) {
            self.all.insert(key.into(), v);
            self.save();
        }
    }
    pub fn set_of(&mut self, table: &str, key: &str, v: impl Into<Value>) {
        let mut t = self.all.get(table).and_then(Value::as_object).cloned().unwrap_or_default();
        t.insert(key.into(), v.into());
        self.set(table, t);
    }
    fn save(&self) {
        // whole or not at all: a window closed in the middle leaves the old ones
        let new = self.path.with_extension("json.new");
        if std::fs::write(&new, serde_json::to_vec_pretty(&self.all).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&new, &self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_older_programs_settings_are_taken_once() {
        let d = std::env::temp_dir().join(format!("modtool_settings_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (new, old) = (d.join("a.json"), d.join("b.json"));
        std::fs::write(&old, r#"{"lang": "ru", "game": "D:\\G", "side_width": 300, "ps2_limits": 0}"#).unwrap();
        let mut s = Settings::from(new.clone(), &old);
        assert_eq!((s.text("lang"), s.text("game"), s.flag("ps2_limits", true)), ("ru", "D:\\G", false));
        assert_eq!(s.number("side_width", 1.0), 1.0, "its sizes are its own");
        s.set("lang", "en");
        s.set_of("tabs", "Cars", "Cars");
        let s = Settings::from(new, &old);
        assert_eq!((s.text("lang"), s.of("tabs", "Cars"), s.text("game")), ("en", "Cars", "D:\\G"));
        assert!(std::fs::read_to_string(&old).unwrap().contains("300"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
