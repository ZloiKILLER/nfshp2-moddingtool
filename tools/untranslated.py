"""The texts of the program that ru.rs and ru_new.rs have no Russian of: every string literal of the sources that looks like
words, except those of the tests, the command line and the file formats' names. Prints them; the code is their number.

    python tools/untranslated.py"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"')
# said to nobody: the command line, the checks' script, shaders, tables of names
NOT = ("cli.rs", "script.rs", "ru.rs", "ru_new.rs")
CALLS = re.compile(r'(?:\btr|\bt!|\bline!|\bfault!|\.say|\.hint|Line::from|Line::new|Line::bad|Fault::new|::(?:button|accent|small|danger|head|note|check)'
                   r'|\bchoice|tell_box|\.sure|\.ask|pick_folder|\bglyph|\bcol|number_col|\bswatch)\s*\(')


def unescape(s):
    return s.replace('\\"', '"').replace("\\n", "\n").replace("\\\\", "\\")


def main():
    have = set()
    for f in ("ru.rs", "ru_new.rs"):
        text = open(os.path.join(ROOT, "crates/modtool/src", f), encoding="utf-8").read()
        have |= {unescape(m.group(1)) for m in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)",', text)}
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
    return min(len(out), 250)


if __name__ == "__main__":
    sys.exit(main())
