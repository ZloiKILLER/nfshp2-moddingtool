"""The window's language (Settings > Language): English, the tool's own, or Russian (hp2lang_ru.RU).

The English text in the code is the key: tr(text) gives the chosen language's (the English when it has none). A
formatted line takes its template through tr before the values go in: tr("%d of %d") % (k, n). Besides, install()
puts Tk's own calls through tr: a widget's text, a menu's label, a window's title, a message box's title, message and
detail, a table's heading, a notebook's tab. So a fixed English text needs only its line in RU, not a tr in the code.

The log and the command line stay English. The language is read once, before the window is built (a change takes a
restart, as the size does)."""

import tkinter as tk
from tkinter import ttk

LANGS = (("en", "English"), ("ru", "Русский"))
LANG = "en"
_table = {}
_installed = False
_OPTIONS = ("text", "label", "title", "message", "detail")


def set_lang(lang):
    """The language for the window about to be built: "en" or "ru" (anything else is English)."""
    global LANG, _table
    LANG = lang if lang in dict(LANGS) else "en"
    if LANG == "ru":
        import hp2lang_ru
        _table = hp2lang_ru.RU
    else:
        _table = {}
    install()


def ru():
    return LANG == "ru"


def tr(text):
    """text in the chosen language; text itself when it has no translation (or is not a str)."""
    if not _table or not isinstance(text, str):
        return text
    return _table.get(text, text)


def _tr_dict(d):
    if not d or not _table:
        return d
    out = None
    for k in _OPTIONS:
        v = d.get(k)
        if isinstance(v, str) and v in _table:
            if out is None:
                out = dict(d)
            out[k] = _table[v]
    return d if out is None else out


def install():
    """Tk's text-taking calls through tr (once)."""
    global _installed
    if _installed:
        return
    _installed = True

    options = tk.Misc._options

    def _options(self, cnf, kw=None):
        if _table:
            if isinstance(cnf, dict):
                cnf = _tr_dict(cnf)
            kw = _tr_dict(kw)
        return options(self, cnf, kw)
    tk.Misc._options = _options

    title = tk.Wm.wm_title

    def wm_title(self, string=None):
        return title(self, tr(string))
    tk.Wm.wm_title = tk.Wm.title = wm_title

    heading = ttk.Treeview.heading

    def tree_heading(self, column, option=None, **kw):
        return heading(self, column, option, **_tr_dict(kw))
    ttk.Treeview.heading = tree_heading

    add, insert, tab = ttk.Notebook.add, ttk.Notebook.insert, ttk.Notebook.tab
    ttk.Notebook.add = lambda self, child, **kw: add(self, child, **_tr_dict(kw))
    ttk.Notebook.insert = lambda self, pos, child, **kw: insert(self, pos, child, **_tr_dict(kw))
    ttk.Notebook.tab = lambda self, tab_id, option=None, **kw: tab(self, tab_id, option, **_tr_dict(kw))


def en(text):
    """The English a translated text came from (text itself when it is not a translation)."""
    if not _table or not isinstance(text, str):
        return text
    global _back
    if _back is None or len(_back) != len(_table):
        _back = {v: k for k, v in _table.items()}
    return _back.get(text, text)


_back = None
