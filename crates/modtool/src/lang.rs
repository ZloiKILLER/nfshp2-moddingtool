//! The window's language. The program is written in English; ru.rs has the Russian of each text.

use hp2::Line;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub const LANGS: [(&str, &str); 2] = [("en", "English"), ("ru", "Русский")];
static RUSSIAN: AtomicBool = AtomicBool::new(false);
static TABLE: LazyLock<FxHashMap<&str, &str>> =
    LazyLock::new(|| crate::ru::RU.iter().chain(crate::ru_new::RU).copied().collect());

pub fn set(lang: &str) {
    RUSSIAN.store(lang == "ru", Relaxed);
}
pub fn russian() -> bool {
    RUSSIAN.load(Relaxed)
}
/// The Russian of a text, if there is one and the window speaks it.
fn found(s: &str) -> Option<&'static str> {
    if russian() { in_russian(s) } else { None }
}
fn in_russian(s: &str) -> Option<&'static str> {
    TABLE.get(s).copied()
}
/// A text of the window's.
pub fn tr(s: &'static str) -> &'static str {
    found(s).unwrap_or(s)
}
/// A line with its values.
pub fn say(l: &Line) -> String {
    l.say(&found)
}
/// `t!("%d of %s", 3, name)`: such a text at once.
#[macro_export]
macro_rules! t {
    ($($x:tt)*) => { $crate::lang::say(&hp2::line!($($x)*)) };
}

#[cfg(test)]
mod tests {
    /// %s, %d ... of a text, in their order.
    fn formats(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut it = s.chars().peekable();
        while let Some(c) = it.next() {
            if c != '%' { continue }
            let mut f = String::new();
            while let Some(c) = it.next() {
                f.push(c);
                if c.is_ascii_alphabetic() || c == '%' { break }
            }
            if f != "%" { out.push(f) }
        }
        out
    }
    #[test]
    fn every_translation_takes_the_same_values() {
        let bad: Vec<_> = crate::ru::RU.iter().chain(crate::ru_new::RU).filter(|(e, r)| {
            // a text that is no format may have a lone percent sign
            let (a, b) = (formats(e), formats(r));
            a != b && a.iter().all(|f| "sdgfx".contains(&f[f.len() - 1..]))
        }).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }
    #[test]
    fn nothing_is_translated_twice() {
        let mut seen = std::collections::HashSet::new();
        let twice: Vec<_> = crate::ru::RU.iter().chain(crate::ru_new::RU).filter(|(e, _)| !seen.insert(*e)).collect();
        assert!(twice.is_empty(), "{twice:?}");
    }
    #[test]
    fn a_line_says_itself_in_russian() {
        // (not by set: the language is the whole program's, and the other tests run beside this one)
        let l = hp2::line!("skin %d of %s", 2, "BMW");
        assert_eq!(l.say(&super::in_russian), "раскраска 2: BMW");
        assert_eq!(super::say(&l), "skin 2 of BMW");
    }
}
