//! What the program says: an English format and its values, so that the window can say it in its own language.
//!
//! The formats are printf's, as the Python tool has them: its Russian table fits them as it is.

use std::borrow::Cow;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Int(i64),
    Float(f64),
    Str(String),
    Line(Line),
}

/// A line of a report. `bad`: something came out otherwise than its maker meant, to be shown before it is saved.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub fmt: Cow<'static, str>,
    pub args: Vec<Arg>,
    pub bad: bool,
}

macro_rules! args_of {
    ($($t:ty => $v:ident as $c:ty),*) => { $(impl From<$t> for Arg { fn from(x: $t) -> Arg { Arg::$v(x as $c) } })* };
}
args_of!(i8 => Int as i64, i16 => Int as i64, i32 => Int as i64, i64 => Int as i64, isize => Int as i64,
         u8 => Int as i64, u16 => Int as i64, u32 => Int as i64, u64 => Int as i64, usize => Int as i64,
         f32 => Float as f64, f64 => Float as f64);

impl From<&str> for Arg {
    fn from(x: &str) -> Arg {
        Arg::Str(x.into())
    }
}
impl From<String> for Arg {
    fn from(x: String) -> Arg {
        Arg::Str(x)
    }
}
impl From<&String> for Arg {
    fn from(x: &String) -> Arg {
        Arg::Str(x.clone())
    }
}
impl From<Cow<'_, str>> for Arg {
    fn from(x: Cow<'_, str>) -> Arg {
        Arg::Str(x.into_owned())
    }
}
impl From<Line> for Arg {
    fn from(x: Line) -> Arg {
        Arg::Line(x)
    }
}
impl From<&Line> for Arg {
    fn from(x: &Line) -> Arg {
        Arg::Line(x.clone())
    }
}
impl From<Fault> for Arg {
    fn from(x: Fault) -> Arg {
        Arg::Line(x.line)
    }
}

/// `line!("%d of %s", 3, name)`: a Line.
#[macro_export]
macro_rules! line {
    ($f:expr) => { $crate::line::Line::new($f, Vec::new()) };
    ($f:expr, $($a:expr),+ $(,)?) => { $crate::line::Line::new($f, vec![$($crate::line::Arg::from($a)),+]) };
}

/// `fault!("%s is damaged", name)`: a Fault that says it.
#[macro_export]
macro_rules! fault {
    ($($t:tt)*) => { $crate::line::Fault::new($crate::line!($($t)*)) };
}

/// `bail!("...")`: return that Fault.
#[macro_export]
macro_rules! bail {
    ($($t:tt)*) => { return Err($crate::fault!($($t)*)) };
}

impl Line {
    pub fn new(fmt: impl Into<Cow<'static, str>>, args: Vec<Arg>) -> Line {
        Line { fmt: fmt.into(), args, bad: false }
    }

    /// Text that is the same in every language.
    pub fn plain(s: impl Into<String>) -> Line {
        Line { fmt: Cow::Borrowed("%s"), args: vec![Arg::Str(s.into())], bad: false }
    }

    /// Several in one, `by` between them.
    pub fn joined(lines: impl IntoIterator<Item = Line>, by: &str) -> Line {
        let args: Vec<Arg> = lines.into_iter().map(Arg::from).collect();
        Line { fmt: Cow::Owned(vec!["%s"; args.len()].join(by)), args, bad: false }
    }

    pub fn bad(mut self) -> Line {
        self.bad = true;
        self
    }

    /// In the language `tr` gives a format's text of.
    pub fn say(&self, tr: &dyn Fn(&str) -> Option<&'static str>) -> String {
        let f = tr(&self.fmt).unwrap_or(&self.fmt);
        if self.args.is_empty() { f.to_string() } else { sprintf(f, &self.args, tr) }
    }
}

impl From<&'static str> for Line {
    fn from(x: &'static str) -> Line {
        Line::new(x, Vec::new())
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.say(&|_| None))
    }
}

/// printf as Python's % does it: %s %d %i %x %X %f %g %% with flags, width and precision. %2$s takes the second value: another
/// language may want them in another order.
pub fn sprintf(f: &str, args: &[Arg], tr: &dyn Fn(&str) -> Option<&'static str>) -> String {
    let (mut out, mut it, mut next) = (String::new(), f.chars().peekable(), 0);
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut ahead = it.clone();
        let mut which = 0;
        while let Some(d) = ahead.peek().and_then(|c| c.to_digit(10)) {
            which = which * 10 + d as usize;
            ahead.next();
        }
        if which > 0 && ahead.next() == Some('$') {
            (it, next) = (ahead, which - 1);
        }
        let (mut left, mut zero, mut plus) = (false, false, false);
        while let Some(&k) = it.peek() {
            match k {
                '-' => left = true,
                '0' => zero = true,
                '+' => plus = true,
                _ => break,
            }
            it.next();
        }
        let number = |it: &mut std::iter::Peekable<std::str::Chars>| {
            let mut n = None;
            while let Some(d) = it.peek().and_then(|c| c.to_digit(10)) {
                n = Some(n.unwrap_or(0) * 10 + d as usize);
                it.next();
            }
            n
        };
        let width = number(&mut it).unwrap_or(0);
        let prec = if it.peek() == Some(&'.') {
            it.next();
            Some(number(&mut it).unwrap_or(0))
        } else {
            None
        };
        let kind = it.next().unwrap_or('%');
        if kind == '%' {
            out.push('%');
            continue;
        }
        let Some(a) = args.get(next) else {
            out.push_str("%?");
            continue;
        };
        next += 1;
        let int = || match a {
            Arg::Int(i) => *i,
            Arg::Float(x) => *x as i64,
            _ => 0,
        };
        let float = || match a {
            Arg::Int(i) => *i as f64,
            Arg::Float(x) => *x,
            _ => 0.0,
        };
        let signed = |s: String| if plus && !s.starts_with('-') { format!("+{s}") } else { s };
        let s = match (kind, a) {
            ('d' | 'i', Arg::Str(s)) => s.clone(),
            ('d' | 'i', _) => signed(int().to_string()),
            ('x', _) => format!("{:x}", int()),
            ('X', _) => format!("{:X}", int()),
            ('f', _) => signed(format!("{:.*}", prec.unwrap_or(6), float())),
            ('g', _) => signed(general(float(), prec.unwrap_or(6))),
            (_, Arg::Int(i)) => i.to_string(),
            (_, Arg::Float(x)) => repr(*x),
            (_, Arg::Str(s)) => match prec {
                Some(p) => s.chars().take(p).collect(),
                None => s.clone(),
            },
            (_, Arg::Line(l)) => l.say(tr),
        };
        let gap = width.saturating_sub(s.chars().count());
        if left {
            out.push_str(&s);
            out.extend(std::iter::repeat_n(' ', gap));
        } else if zero && kind != 's' {
            let (sign, digits) = if s.starts_with(['-', '+']) { s.split_at(1) } else { ("", &s[..]) };
            out.push_str(sign);
            out.extend(std::iter::repeat_n('0', gap));
            out.push_str(digits);
        } else {
            out.extend(std::iter::repeat_n(' ', gap));
            out.push_str(&s);
        }
    }
    out
}

/// %g: `digits` significant ones, no zeros at the end.
pub fn general(x: f64, digits: usize) -> String {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { if x.is_sign_negative() { "-0".into() } else { "0".into() } } else { repr(x) };
    }
    let digits = digits.max(1);
    let e = format!("{:.*e}", digits - 1, x);
    let (m, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let trim = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.into() };
    if exp < -4 || exp >= digits as i32 {
        format!("{}e{}{:02}", trim(m), if exp < 0 { '-' } else { '+' }, exp.abs())
    } else {
        trim(&format!("{:.*}", (digits as i32 - 1 - exp) as usize, x))
    }
}

/// A float as Python writes it: the shortest text that reads back the same, always with a point or an exponent.
pub fn repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let e = format!("{x:e}");
    let (m, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    if x != 0.0 && !(-4..16).contains(&exp) {
        return format!("{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs());
    }
    let s = format!("{x}");
    if s.contains('.') { s } else { s + ".0" }
}

/// Why something cannot be. `kind` tells the refusals of the game's rules from what broke.
#[derive(Clone, Debug)]
pub struct Fault {
    pub line: Line,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// What the player gave cannot be used, or the game cannot take it.
    Refused,
    /// An edit no longer fits the game's files (they changed under it).
    CantApply,
    /// Windows would not.
    Io(i32),
    /// It would take more of the PS2's picture memory than the game copes with.
    TooBig,
    /// The player stopped it.
    Stopped,
}

pub type Res<T> = Result<T, Fault>;

impl Fault {
    pub fn new(line: impl Into<Line>) -> Fault {
        Fault { line: line.into(), kind: Kind::Refused }
    }

    pub fn of(mut self, kind: Kind) -> Fault {
        self.kind = kind;
        self
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.line.fmt(f)
    }
}
impl std::error::Error for Fault {}

impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Fault {
        Fault { line: Line::plain(e.to_string()), kind: Kind::Io(e.raw_os_error().unwrap_or(0)) }
    }
}

/// f, with a breakdown in it (a damaged file's lengths leading nowhere) as an error like any other.
pub fn guarded<T>(f: impl FnOnce() -> Res<T>) -> Res<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|why| {
        let text = why.downcast_ref::<String>().cloned().or_else(|| why.downcast_ref::<&str>().map(|s| s.to_string()));
        Err(fault!("The file is damaged, or not what it should be (%s).", text.unwrap_or_default()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_its_format_for_another_language() {
        let l = line!("%s: %d of %.1f MB", line!("skins"), 3, 5.0);
        assert_eq!(l.to_string(), "skins: 3 of 5.0 MB");
        let ru = |s: &str| match s {
            "skins" => Some("раскраски"),
            "%s: %d of %.1f MB" => Some("%s: %d из %.1f МБ"),
            _ => None,
        };
        assert_eq!(l.say(&ru), "раскраски: 3 из 5.0 МБ");
    }

    #[test]
    fn numbers_are_written_as_python_writes_them() {
        for (x, want) in [(1.0, "1.0"), (0.1, "0.1"), (1e16, "1e+16"), (1e-5, "1e-05"), (0.0001, "0.0001"), (-0.0, "-0.0"),
                          (123456789.125, "123456789.125"), (1.5e300, "1.5e+300")] {
            assert_eq!(repr(x), want);
        }
        for (x, d, want) in [(0.00047, 6, "0.00047"), (1820.0, 6, "1820"), (1234567.0, 6, "1.23457e+06"), (3.69, 4, "3.69"),
                             (0.000012, 6, "1.2e-05"), (99999.95, 6, "99999.9"), (100000.0, 6, "100000")] {
            assert_eq!(general(x, d), want);
        }
        assert_eq!(sprintf("%-5s|%5d|%05.1f|%+d|%08X|100%%", &["ab".into(), 42.into(), 3.14159.into(), 7.into(),
                                                              255.into()], &|_| None), "ab   |   42|003.1|+7|000000FF|100%");
        let two = ["BMW".into(), 7.into()];
        assert_eq!([sprintf("%2$03d. %1$s", &two, &|_| None), sprintf("%2$d, %s", &two, &|_| None), sprintf("%s %3$s", &two, &|_| None)],
                   ["007. BMW", "7, %?", "BMW %?"]);
    }
}
