//! The window's language. The program is written in English; lang/<code>.txt has each text in another language, a line a
//! text: the English one, a tab, and what is said for it (\n: a new line, \\: a backslash). lang/<code>.help.txt is the help.

use hp2::Line;
use rustc_hash::FxHashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub struct Language {
    pub code: &'static str,
    /// As its own speakers call it.
    pub name: &'static str,
    texts: &'static str,
    pub help: &'static str,
    table: LazyLock<Table>,
}
type Table = FxHashMap<&'static str, &'static str>;

macro_rules! languages {
    ($($at:literal $code:literal $name:literal),*) => { [$(Language {
        code: $code, name: $name, texts: include_str!(concat!("../lang/", $code, ".txt")),
        help: include_str!(concat!("../lang/", $code, ".help.txt")), table: LazyLock::new(|| LANGS[$at].read()),
    }),*] };
}
/// Those of the PC port's launcher on Android, in its order.
pub static LANGS: [Language; 19] = languages![
    0 "en" "English", 1 "cs" "Čeština", 2 "de" "Deutsch", 3 "es" "Español", 4 "fr" "Français", 5 "hr" "Hrvatski", 6 "it" "Italiano",
    7 "hu" "Magyar", 8 "nl" "Nederlands", 9 "pl" "Polski", 10 "pt" "Português", 11 "ro" "Română", 12 "sv" "Svenska", 13 "tr" "Türkçe",
    14 "el" "Ελληνικά", 15 "ru" "Русский", 16 "sr" "Српски", 17 "uk" "Українська", 18 "kk" "Қазақша"
];
/// The one the window speaks: its place in LANGS.
static NOW: AtomicUsize = AtomicUsize::new(0);

impl Language {
    fn lines(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        self.texts.lines().filter_map(|l| l.split_once('\t'))
    }
    fn read(&self) -> Table {
        // (kept as long as the program runs)
        let text = |s: &'static str| if s.contains('\\') { &*plain(s).leak() } else { s };
        self.lines().map(|(english, said)| (text(english), text(said))).collect()
    }
    fn of(&self, s: &str) -> Option<&'static str> {
        self.table.get(s).copied()
    }
}

/// A text of a file as it is said.
fn plain(s: &str) -> String {
    let mut it = s.chars();
    std::iter::from_fn(|| match it.next()? {
        '\\' => it.next().map(|c| if c == 'n' { '\n' } else { c }),
        c => Some(c),
    }).collect()
}

/// The language of this code; of none: the first of Windows' own that is here, or English.
pub fn set(code: &str) {
    let place = |code: &str| LANGS.iter().position(|l| l.code == code);
    let at = place(code).or_else(|| crate::win::languages().iter().find_map(|l| place(l.split('-').next()?)));
    NOW.store(at.unwrap_or(0), Relaxed);
}
pub fn now() -> &'static Language {
    &LANGS[NOW.load(Relaxed)]
}
/// What is said for a text, if there is something.
fn found(s: &str) -> Option<&'static str> {
    now().of(s)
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
    use super::*;
    use std::collections::BTreeMap;

    fn of(code: &str) -> &'static Language {
        LANGS.iter().find(|l| l.code == code).unwrap()
    }
    /// %s, %d ... of a text, each with the value it takes: %2$s is the second.
    fn formats(s: &str) -> BTreeMap<usize, String> {
        let (mut out, mut next, mut rest) = (BTreeMap::new(), 0, s);
        while let Some(at) = rest.find('%') {
            rest = &rest[at + 1..];
            let Some(end) = rest.find(|c: char| c.is_ascii_alphabetic() || c == '%') else { break };
            let (mut f, last) = (&rest[..end], &rest[end..=end]);
            rest = &rest[end + 1..];
            if last == "%" { continue }
            if let Some((n, of)) = f.split_once('$') {
                (next, f) = (n.parse::<usize>().unwrap() - 1, of);
            }
            assert!(out.insert(next, format!("{f}{last}")).is_none(), "{s}");
            next += 1;
        }
        out
    }
    #[test]
    fn every_translation_takes_the_same_values() {
        for l in &LANGS {
            let bad: Vec<_> = l.lines().filter(|(e, r)| {
                // a text that is no format may have a lone percent sign
                let (a, b) = (formats(e), formats(r));
                a != b && a.values().all(|f| "sdgfxX".contains(&f[f.len() - 1..]))
            }).collect();
            assert!(bad.is_empty(), "{}: {bad:#?}", l.code);
        }
    }
    #[test]
    fn every_language_has_every_text_once() {
        let all: Vec<&str> = of("ru").lines().map(|l| l.0).collect();
        assert!(all.len() > 1300 && of("en").lines().next().is_none());
        for l in &LANGS[1..] {
            let have: Vec<&str> = l.lines().map(|l| l.0).collect();
            let not: Vec<_> = all.iter().filter(|e| !l.table.contains_key(plain(e).as_str())).collect();
            assert!(not.is_empty(), "{} has not {}: {:#?}", l.code, not.len(), &not[..not.len().min(5)]);
            assert_eq!((have.len(), l.table.len()), (all.len(), all.len()), "{}: twice, or more than Russian", l.code);
        }
    }
    #[test]
    fn the_translations_are_whole() {
        for l in &LANGS[1..] {
            let edge = |s: &str| (s.len() - s.trim_start_matches([' ', '\n']).len(), s.len() - s.trim_end_matches([' ', '\n']).len());
            for (e, r) in &*l.table {
                assert!(!r.is_empty() && !r.contains(['\t', '\u{fffd}']) && r.contains('\\') == e.contains('\\'), "{}: {e:?} {r:?}", l.code);
                assert_eq!(edge(e), edge(r), "{}: {e:?} {r:?}", l.code);
                assert_eq!(e.matches('\n').count(), r.matches('\n').count(), "{}: {e:?} {r:?}", l.code);
            }
        }
    }
    #[test]
    fn a_line_says_itself_in_russian() {
        // (not by set: the language is the whole program's, and the other tests run beside this one)
        let l = hp2::line!("skin %d of %s", 2, "BMW");
        assert_eq!(l.say(&|s| of("ru").of(s)), "раскраска 2: BMW");
        assert_eq!(super::say(&l), "skin 2 of BMW");
    }
}
