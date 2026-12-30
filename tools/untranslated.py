"""The texts of the program that crates/modtool/lang/ru.txt has nothing for: every string literal of the sources that looks like
words, except those of the tests, the command line and the file formats' names. Prints them, and how the other languages differ
from the Russian one; the code is their number.

    python tools/untranslated.py"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')
# said to nobody: the command line, the checks' script, shaders, tables of names
NOT = ("cli.rs", "script.rs", "lang.rs")
LANG = os.path.join(ROOT, "crates", "modtool", "lang")
CALLS = re.compile(r'(?:\btr|\bt!|\bline!|\bfault!|\.say|\.hint|Line::from|Line::new|Line::bad|Fault::new|::(?:button|accent|small|danger|head|note|check)'
                   r'|\bchoice|tell_box|\.sure|\.ask|pick_folder|\bglyph|\bcol|number_col|\bswatch)\s*\(')


def unescape(s):
    return s.replace('\\"', '"').replace("\\n", "\n").replace("\\\\", "\\")


def texts(name):
    """The English ones a language has something for."""
    with open(os.path.join(LANG, name), encoding="utf-8") as f:
        return {unescape(x.split("\t")[0]) for x in f if "\t" in x}


def main():
    have = texts("ru.txt")
    out = []
    for p in sorted(glob.glob(os.path.join(ROOT, "crates/*/src/**/*.rs"), recursive=True)):
        if os.path.basename(p) in NOT:
            continue
        text = open(p, encoding="utf-8").read().split("#[cfg(test)]")[0]
        text = re.sub(r"(?m)^\s*//.*$", "", text)
        for i, line in enumerate(text.split("\n")):
            for m in LITERAL.finditer(line):
                s = unescape(m.group(1))
                if s in have or not re.search(r"[A-Za-z]{2}", s):
                    continue
                called = CALLS.search(line[:m.start()])
                words = re.search(r"[A-Za-z]{2,} [A-Za-z%]", s) or re.match(r"[A-Z][a-z]+…?$", s)
                if called or words:
                    out.append((os.path.relpath(p, ROOT), i + 1, s))
    for p, i, s in out:
        print("%s:%d  %r" % (p.replace("\\", "/"), i, s))
    n = len(out)
    for name in sorted(os.listdir(LANG)):
        if re.fullmatch(r"[a-z]{2}\.txt", name) and name != "en.txt":
            own = texts(name)
            for what, these in (("has not", have - own), ("has besides", own - have)):
                n += len(these)
                for s in sorted(these):
                    print("%s %s: %r" % (name, what, s))
    return min(n, 250)


if __name__ == "__main__":
    sys.exit(main())
