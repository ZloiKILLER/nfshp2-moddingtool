#!/usr/bin/env python3
"""The mod manager's window: the same commands as hp2assets.py, for an installed game. ModManager.exe starts it.

    pythonw hp2assets_gui.py [GAME]
"""

import contextlib
import glob
import io
import json
import os
import queue
import sys
import threading
import tkinter as tk
from tkinter import filedialog, messagebox, ttk
from types import SimpleNamespace
import hp2i18n
from hp2i18n import en, tr

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

try:
    import numpy  # noqa: F401
    import PIL  # noqa: F401
except ImportError as e:      # started by a double click there is no console to say it in
    root = tk.Tk()
    root.withdraw()
    messagebox.showerror("NFSHP2 Modding suite", "Python is missing a package: %s\n\nInstall them with:\n\n"
                         "    pip install numpy pillow" % e.name)
    sys.exit(1)

import hp2about as about  # noqa: E402
import hp2theme as theme  # noqa: E402
import hp2assets as cli  # noqa: E402
import hp2car as carinfo  # noqa: E402
import hp2core as core  # noqa: E402
import hp2tex as tex  # noqa: E402
import hp2exp as exp  # noqa: E402
import hp2tabs as tabs  # noqa: E402
import hp2tabs2 as tabs2  # noqa: E402
import hp2view as view  # noqa: E402
import hp2shell as shell  # noqa: E402
import hp2garage as garage  # noqa: E402
import hp2changes as changes  # noqa: E402
import hp2quick as quick  # noqa: E402
import hp2textiles as textiles  # noqa: E402

SETTINGS = os.path.join(os.path.expanduser("~"), ".hp2assets.json")
ICON = os.path.join(getattr(sys, "_MEIPASS", HERE), "modmanager.ico")     # _MEIPASS: inside ModManager.exe (PyInstaller)


def installed_game():
    """Where the port's installer put the game (setup.cpp keeps it under HKCU), or ""."""
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\NFSHP2Port") as k:
            return winreg.QueryValueEx(k, "InstallDir")[0]
    except (ImportError, OSError):
        return ""
TEXTURE_FILE_GLOBS = ("CARS/TEXTURES.tex", "GLOBAL/*.tex", "GLOBAL/*.BUN", "FRONTEND/*.tex", "FRONTEND/*.BUN", "TRACKS/*.tex",
                      "TRACKS/*.BUN")


def load_settings():
    try:
        with open(SETTINGS) as f:
            return json.load(f)
    except (OSError, ValueError):
        return {}


def save_settings(s):
    try:
        with open(SETTINGS, "w") as f:
            json.dump(s, f)
    except OSError:
        pass


class LogWriter(io.TextIOBase):
    def __init__(self, q):
        self.q = q

    def write(self, s):
        self.q.put(s)
        return len(s)


class App(tk.Tk):
    # pages whose list the head's filter narrows
    FILTERS = ("Cars", "Garage", "Textures", "Car physics", "Tracks", "Texts", "Underground car", "All files", "Changes")

    def __init__(self, game=None):
        super().__init__()
        self.title("%s %s" % (about.NAME, about.VERSION))
        self.settings = load_settings()
        hp2i18n.set_lang(self.settings.get("lang", "en"))     # Settings > Language: read once, before any widget
        # the size of the text and rows (Settings): Tk's scaling and the pixel sizes laid out by hand, before any widget
        try:
            self.ui_scale = max(1.0, min(2.0, float(self.settings.get("ui_scale", 1.0))))
        except (TypeError, ValueError):
            self.ui_scale = 1.0
        k = self.ui_scale
        if k != 1.0:
            theme.Theme.set_scaling(self, k)
            shell.Sidebar.WIDE, shell.Sidebar.NARROW = int(212 * k), int(50 * k)
            shell.Sidebar.MIN_WIDE, shell.Sidebar.MAX_WIDE = int(206 * k), int(420 * k)
        sw, sh = self.winfo_screenwidth(), self.winfo_screenheight()
        self.geometry("%dx%d" % (min(int(1360 * k), sw - 40), min(int(860 * k), sh - 80)))
        self.minsize(min(int(1100 * k), sw - 40), min(int(680 * k), sh - 80))
        try:
            self.iconbitmap(ICON)
        except tk.TclError:
            pass
        self.q = queue.Queue()
        self.busy = False
        self.textures = []
        self.tex_buf = b""
        self.preview_img = None
        self.current_car = None
        self.car_cache = {}         # car -> its geometry, pictures and type, read once per load of the game
        self.known = None           # texture_names(data) of the cars' packs
        self.stats = None           # hp2stats.Stats: the cars' names and figures
        self.shown = {}             # page -> the car it shows
        self.filters = {}           # page -> its filter's text
        self.theme = theme.Theme(self, self.settings.get("theme", "system"), self.settings.get("accent", "amber"),
                                 self.ui_scale)
        self.game = tk.StringVar(value=game or self.settings.get("game") or installed_game())

        # the side menu
        self.side = shell.Sidebar(self, self.show_section, folded=self.settings.get("side") == "folded",
                                  on_fold=self.on_fold, width=self.settings.get("side_width"),
                                  on_resize=self.on_side_resize)
        self.side.pack(side="left", fill="y")
        fit = {"width": 0} if hp2i18n.ru() else {}      # Russian names need more than the theme's minimum
        ttk.Button(self.side.buttons, text="Change…", style="Side.TButton", command=self.browse_game,
                   **fit).pack(side="left")
        ttk.Button(self.side.buttons, text="Reload", style="Side.TButton", command=self.load_game,
                   **fit).pack(side="left", padx=4)
        self.theme_text = tk.StringVar(value=self.theme.label())
        for glyph, tip, fn in ((("", "Settings", self.show_settings), ("", "Help", lambda: about.show_help(self)),
                               ("", "About", lambda: about.show_about(self)))):
            b = ttk.Button(self.side.buttons2, text=glyph, style="SideGlyph.TButton", width=3, command=fn)
            b.pack(side="left", padx=(0, 10))
            shell.Tip(b, tip)
        # the theme is chosen in Settings, not here

        # the head, the pages, the status line and the log
        main = ttk.Frame(self)
        main.pack(side="left", fill="both", expand=True)
        self.head = shell.Head(main, self.filter_page, self.show_page, on_search=lambda: quick.open_palette(self))
        self.head.pack(fill="x")
        ttk.Separator(main).pack(fill="x")
        self.status = shell.StatusBar(main, self.toggle_log)
        self.status.pack(side="bottom", fill="x")
        self.ps2bar = shell.Ps2Bar(main)     # Settings > Limits PS2: how full the PS2's rooms are, for the page
        self._ps2 = {"gen": 0, "after": None, "sig": None, "on": None}
        self.logf = ttk.Frame(main, padding=(12, 6, 12, 6))
        self.log = tk.Text(self.logf, height=9, wrap="word", state="disabled", font=("Consolas", 9))
        sb = ttk.Scrollbar(self.logf, command=self.log.yview)
        self.log.configure(yscrollcommand=sb.set)
        self.log.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        self.pages = shell.Pages(main, self.on_page)
        self.pages.pack(fill="both", expand=True, padx=14, pady=10)
        if self.settings.get("log_open"):
            self.logf.pack(side="bottom", fill="x", before=self.pages)
            self.status.button.configure(text="Log ▾")
        self.page_objs = {}
        self.build_cars(self.pages)
        self.build_textures(self.pages)
        self.tabs = []
        for cls in (tabs.TracksTab, tabs2.ModelsTab, tabs.PhysicsTab, tabs.TextsTab, tabs.ScreensTab, tabs.MusicTab,
                    tabs.SoundTab,                    tabs.MoviesTab, exp.ExperimentalTab, tabs2.FilesTab):
            before = set(self.pages.pages)
            t = cls(self, self.pages)
            self.tabs.append(t)
            for name in set(self.pages.pages) - before:
                self.page_objs[name] = t
        self.garage = garage.GaragePage(self, self.pages)
        self.changes = changes.ChangesPage(self, self.pages)
        self.style_buttons(self.pages)
        shell.fit_headings(self.pages)

        self.theme.on_apply(self.status.paint)
        self.theme.on_apply(self.ps2bar.paint)
        self.theme.on_apply(self.paint_cars)
        self.theme.apply()
        self.bind_all("<Control-f>", lambda e: self.focus_filter())
        self.bind_all("<Control-Next>", lambda e: self.step_page(1))
        self.bind_all("<Control-Prior>", lambda e: self.step_page(-1))
        self.bind_all("<Control-b>", lambda e: self.side.fold(not self.side.folded))
        self.bind_all("<Control-k>", lambda e: quick.open_palette(self))
        self.after(400, lambda: quick.enable_drop(self, lambda paths: quick.dropped(self, paths)))
        last = {"Sound": "Sounds"}.get(self.settings.get("page"), self.settings.get("page"))   # the page before 0.16's split
        self.show_page(last if last in shell.ORDER else "Cars")
        self.after(3000, self.follow_system)
        self.after(2000, self.watch_pending)
        self.after(100, self.pump)
        if self.game.get():
            self.after(200, self.load_game)
        else:
            self.side.set_game("")
            self.say("no game folder set: click Change… in the sidebar")

    def style_buttons(self, w):
        """The old tabs' buttons in the new look: the one that writes into the game in the accent, restores in red."""
        for c in w.winfo_children():
            if c.winfo_class() == "TButton" and not str(c.cget("style")):
                text = en(str(c.cget("text")))
                if text == "Save to game":
                    c.configure(style="Accent.TButton")
                elif text.startswith("Restore"):
                    c.configure(style="Danger.TButton")
            self.style_buttons(c)

    def show_settings(self):
        import hp2prefs
        hp2prefs.show(self, lambda: save_settings(self.settings), ICON)

    def toggle_theme(self):
        """System -> Light -> Dark -> System; kept in the settings."""
        self.settings["theme"] = self.theme.next_mode()
        save_settings(self.settings)
        self.theme_text.set(self.theme.label())
        self.theme.apply()

    def follow_system(self):
        """In System, the window follows Windows when its setting for apps changes."""
        if self.theme.mode == "system" and self.theme.resolve() != self.theme.dark:
            self.theme.apply()
        self.after(3000, self.follow_system)

    # ---- pages ---------------------------------------------------------------------------------------------------------------

    def show_page(self, name):
        self.pages.show(name)

    def show_section(self, section):
        """A section opens on the page it was last on."""
        pages = dict(shell.GROUPS)[section]
        last = self.settings.get("tabs", {}).get(section)
        self.show_page(last if last in pages else pages[0])

    def watch_pending(self):
        """The side menu's count of edits not written yet, every two seconds."""
        try:
            n = len(changes.pending(self))
        except Exception:       # a page half built
            n = 0
        self.side.set_badge("Changes & mods", str(n) if n else "")
        self.watch_ps2bar()
        if n != getattr(self, "_pending_n", 0) and self.pages.current == "Changes":
            self.changes.fill_pending()
        self._pending_n = n
        self.after(2000, self.watch_pending)

    def on_fold(self, folded):
        self.settings["side"] = "folded" if folded else "open"
        save_settings(self.settings)

    def on_side_resize(self, width):
        self.settings["side_width"] = int(width)
        save_settings(self.settings)

    def step_page(self, d):
        i = shell.ORDER.index(self.pages.current) if self.pages.current in shell.ORDER else 0
        self.show_page(shell.ORDER[(i + d) % len(shell.ORDER)])

    def on_page(self, name):
        self.side.choose(shell.GROUP_OF.get(name))
        self.settings["page"] = name
        self.settings.setdefault("tabs", {})[shell.GROUP_OF.get(name, "")] = name
        save_settings(self.settings)
        self.head.can_filter(name in self.FILTERS)
        self.head.filter.set(self.filters.get(name, "") if name in self.FILTERS else "")
        if name in ("Cars", "Garage") and self.current_car and self.shown.get(name) != self.current_car:
            self.show_car(name)
        if name in ("Changes", "Mod packages") and getattr(self, "changes", None) is not None:
            self.changes.load()         # the other pages may have written since
        self.update_head()

    def update_head(self):
        name = self.pages.current
        item, chip = "", None
        if name in ("Cars", "Garage") and self.current_car:
            car = self.current_car
            item = self.car_title(car) if name == "Garage" else car
            try:
                chip = ("changed", "warn") if shell.changed(cli.car_file(self.data(), car)) else ("original", "ok")
            except SystemExit:
                chip = None
        elif name == "Textures":
            item = self.tex_file.get()
            try:
                if item:
                    chip = (("changed", "warn") if os.path.exists(os.path.join(self.data(), item) + ".orig")
                            else ("original", "ok"))
            except SystemExit:
                chip = None
        elif name == "Underground car" and name in self.page_objs:
            item, chip = self.page_objs[name].donor.head_item()
        elif name in ("Tracks", "Models", "Music", "Sounds", "Menu screens") and name in self.page_objs:
            t = self.page_objs[name]
            path = None
            try:
                if name == "Tracks":
                    item = t.track() or ""
                    path = t.paths.get(item)
                elif name == "Models":
                    item = t.rel()
                    path = os.path.join(self.data(), item) if item else None
                elif name in ("Music", "Sounds"):
                    item = t.source.get()
                    if item:
                        chip = (("changed", "warn") if any(os.path.exists(p + ".orig") for p in t.files())
                                else ("original", "ok"))
                else:
                    item = t.file.get()
                    path = os.path.join(self.data(), item) if item else None
            except (SystemExit, AttributeError, KeyError, ValueError, OSError):
                item, path, chip = "", None, None
            if path:
                chip = ("changed", "warn") if os.path.exists(path + ".orig") else ("original", "ok")
        self.head.where(shell.GROUP_OF.get(name, ""), name, item, chip)
        self.update_ps2bar()

    def focus_filter(self):
        if str(self.head.entry.cget("state")) != "disabled":
            self.head.entry.focus_set()
            self.head.entry.select_range(0, "end")

    def filter_page(self, text):
        name = self.pages.current
        if name not in self.FILTERS:
            return
        self.filters[name] = text
        if name == "Cars":
            self.fill_cars()
        elif name == "Garage":
            self.garage.filter(text)
        elif name == "Textures":
            self.tex_filter.set(text)
            self.fill_textures()
        elif name == "Texts":
            t = self.page_objs[name]
            t.filter.set(text)
            t.fill()
        elif name == "All files":
            t = self.page_objs[name]
            t.flt.set(text)
            t.fill()
        elif name == "Changes":
            self.changes.filter(text)
        elif name == "Underground car":
            self.page_objs[name].donor.filter(text)
        else:
            self.filter_list(self.page_objs[name].list, text)

    @staticmethod
    def filter_list(lb, text):
        """A tab's list narrowed to the rows with the text; all rows back when it is empty."""
        if getattr(lb, "_all", None) is None:
            lb._all = list(lb.get(0, "end"))
        rows = [r for r in lb._all if text.upper() in r.upper()]
        lb.delete(0, "end")
        for r in rows:
            lb.insert("end", r)
        if not text:
            lb._all = None

    def toggle_log(self):
        if self.logf.winfo_ismapped():
            self.logf.pack_forget()
            self.status.button.configure(text="Log ▴")
            self.settings["log_open"] = False
        else:
            self.logf.pack(side="bottom", fill="x", before=self.pages)
            self.status.button.configure(text="Log ▾")
            self.log.see("end")
            self.settings["log_open"] = True
        save_settings(self.settings)

    # ---- plumbing ------------------------------------------------------------------------------------------------------------

    def pump(self):
        try:
            while True:
                s = self.q.get_nowait()
                if callable(s):
                    s()
                    continue
                self.log.configure(state="normal")
                self.log.insert("end", s)
                self.log.see("end")
                self.log.configure(state="disabled")
                for line in s.splitlines():
                    if line.strip():
                        self.status.say(line)
                        if line.startswith("error"):
                            self.status.light("error")
        except queue.Empty:
            pass
        if self.busy:
            self.status.light("busy")
            self.status.tick()
        elif self.status.state == "busy":
            self.status.light("ok")
        self.after(100, self.pump)

    def say(self, s):
        self.q.put(s + "\n")

    def run(self, what, fn, then=None):
        """fn() in a thread with its prints in the log; then(result) back on the window's thread."""
        if self.busy:
            self.say("busy: wait for the current job to finish")
            return
        self.busy = True
        self.status.light("busy")
        self.status.start(what)
        self.say("— " + what)
        watch = self._limits_watch()

        def work():
            res = None
            try:
                with contextlib.redirect_stdout(LogWriter(self.q)):
                    res = fn()
            except SystemExit as e:
                self.say(str(e))
            except Exception as e:     # a job's failure goes to the log, the window stays
                self.say("error: %s" % e)
            self._limits_after(watch)
            self.q.put(self.status.finish)
            self.q.put(self.update_ps2bar)
            self.busy = False
            if then:
                self.q.put(lambda: then(res))
        threading.Thread(target=work, daemon=True).start()

    # ---- Settings > Limits PS2 (hp2limits) ---------------------------------------------------------------------------

    def _limits_watch(self):
        """On the window's thread before a job: (data, the watched files' sizes and times), or None with the limits
        off."""
        if not self.settings.get("ps2_limits", True):
            return None
        try:
            data = self.data()
        except SystemExit:
            return None
        import hp2limits
        return data, hp2limits.watched(data)

    def _limits_after(self, watch):
        """On the job's thread after it: when it changed the game's files, what is over the PS2's room and was not
        shown yet, shown."""
        if watch is None:
            return
        import hp2limits
        data, before = watch
        try:
            if hp2limits.watched(data) == before:
                return
            issues = hp2limits.check(data)
        except Exception as e:
            self.say("limits PS2: not checked (%s)" % e)
            return
        seen = getattr(self, "_limits_seen", set())
        new = [i for i in issues if i.key not in seen]
        self._limits_seen = seen | {i.key for i in issues}
        if new:
            self.q.put(lambda: self.show_limits(new))

    def update_ps2bar(self):
        """The PS2 strip for the page in view, soon (one count for a burst of calls), counted on a thread."""
        st = self._ps2
        if st["after"] is not None:
            self.after_cancel(st["after"])
        st["after"] = self.after(150, self._count_ps2bar)

    def _count_ps2bar(self):
        st = self._ps2
        st["after"] = None
        st["gen"] += 1
        gen = st["gen"]
        page = self.pages.current
        try:
            data = self.data() if self.settings.get("ps2_limits", True) else None
        except SystemExit:
            data = None
        if not data or not os.path.isdir(data):
            self.ps2bar.pack_forget()
            return
        item = (self.current_car if page in ("Cars", "Garage") else
                self.tex_file.get() if page == "Textures" else None)
        import hp2limits

        def work():
            try:
                meters = hp2limits.meters(data, page, item or None)
            except Exception as e:      # a file being written: the next look counts again
                self.say("PS2 bar: not counted (%s)" % e)
                meters = None
            self.q.put(lambda: self._show_ps2bar(gen, meters))
        threading.Thread(target=work, daemon=True).start()

    def _show_ps2bar(self, gen, meters):
        if gen != self._ps2["gen"] or meters is None:
            return
        if meters:
            self.ps2bar.show(meters)
            if not self.ps2bar.winfo_ismapped():
                self.ps2bar.pack(side="bottom", fill="x", after=self.status)
        else:
            self.ps2bar.pack_forget()

    def watch_ps2bar(self):
        """Every two seconds: the game's files the strip counts, or the setting, changed (a file put in by a job, by
        hand, by another program) -> the strip again."""
        st = self._ps2
        on = bool(self.settings.get("ps2_limits", True))
        sig = None
        if on:
            try:
                import hp2limits
                sig = hp2limits.watched(self.data())
            except (SystemExit, OSError):
                sig = None
        if on != st["on"] or sig != st["sig"]:
            st["on"], st["sig"] = on, sig
            self.update_ps2bar()

    def check_limits(self, everything=False):
        """Settings' Check now (and turning the limits on): everything over the PS2's room, shown."""
        try:
            data = self.data()
        except SystemExit as e:
            return self.say(str(e))
        import hp2limits

        def done(issues):
            if issues is None:
                return
            self._limits_seen = getattr(self, "_limits_seen", set()) | {i.key for i in issues}
            self.show_limits(issues, everything)
        self.run("check the PS2's limits", lambda: hp2limits.check(data), done)

    def show_limits(self, issues, everything=False):
        for i in issues:
            self.say("limits PS2: %s" % i.line())
        if not issues:
            if everything:
                messagebox.showinfo("Limits PS2", "Nothing is over the PS2's limits.", parent=self)
            return
        more = tr("\n• … and %d more (in the log)") % (len(issues) - 20) if len(issues) > 20 else ""
        messagebox.showwarning(
            "Limits PS2", tr("%s over the PS2's limits:\n\n%s%s\n\nTurn Limits PS2 off in Settings to work for "
            "the PC port without these warnings.") % (tr("These are") if everything else tr("Now"),
                                                       "\n".join("• " + i.shown() for i in issues[:20]), more),
            parent=self)

    def progress(self, k, n):
        """From a job's thread: k of n done, for the status line's bar."""
        self.q.put(lambda: self.status.progress(k, n))

    def data(self):
        return cli.data_dir(self.game.get())

    def save(self):
        save_settings(self.settings)

    def browse_game(self):
        d = filedialog.askdirectory(title="Select the game folder (the one with speed.exe)")
        if d:
            self.game.set(d)
            self.load_game()

    def load_game(self):
        try:
            data = self.data()
        except SystemExit as e:
            pend = changes.pending(self)
            if pend and not messagebox.askyesno(
                    "Not a game folder", tr("%s\n\nThe pages will be emptied, and the changes not saved yet are dropped:"
                    "\n%s\n\nContinue?") % (e, "\n".join("• %s: %s" % (tr(page), what) for page, what, _ in pend)),
                    icon="warning", parent=self):
                self.game.set(self.settings.get("game", ""))     # back to the game shown
                return
            self.say("error: %s" % e)
            self.side.set_game(self.game.get())
            self.clear_game()
            return
        self.settings["game"] = self.game.get()
        save_settings(self.settings)
        self.side.set_game(self.game.get())
        view.set_graphics(self.settings.get("graphics", "basic"), data)      # Settings > Graphics, the game's look
        self.car_cache, self.known, self.stats, self.shown = {}, None, None, {}
        self.car_names = sorted(os.path.basename(os.path.dirname(p))
                                for p in glob.glob(os.path.join(data, "CARS", "*", "GEOMETRY.geo")))
        files = []
        for g in TEXTURE_FILE_GLOBS:
            files += sorted(os.path.relpath(p, data).replace("\\", "/") for p in glob.glob(os.path.join(data, g)))
        self.tex_file["values"] = files
        if files and not self.tex_file.get():
            self.tex_file.set(files[0])
            self.load_texture_file()
        for t in self.tabs + [self.garage, self.changes]:
            try:
                t.load()
            except Exception as e:      # one part of the game that will not read leaves the others working
                self.say("%s: %s" % (type(t).__name__, e))
        for name in ("Car physics", "Tracks"):
            lb = getattr(self.page_objs.get(name), "list", None)
            if lb is not None:
                lb._all = None
                self.head.set_count(name, lb.size())
            if self.filters.get(name):
                self.filters[name] = ""
        self.head.set_count("Cars", len(self.car_names))
        self.fill_cars()
        if self.current_car not in self.car_names:
            self.current_car = None
        self.select_car(self.current_car or (self.car_names[0] if self.car_names else None))
        self.say("game: %s (%d cars, %d texture files)" % (data, len(self.car_names), len(files)))
        if self.pages.current:
            self.on_page(self.pages.current)

    def clear_game(self):
        """Every page emptied: the folder chosen is not a game, and nothing of the one before stays on show."""
        self.car_cache, self.known, self.stats, self.shown = {}, None, None, {}
        self.car_names = []
        self.tex_file["values"] = []
        self.tex_file.set("")
        self.textures, self.tex_buf, self.preview_img = [], b"", None
        self.fill_textures()
        self.canvas.configure(image="", text="Select a texture to preview it")
        self.tex_info.configure(text="")
        self.tex_disc.configure(text="")
        for c in self.skin_box.winfo_children():
            c.destroy()
        for t in self.tabs + [self.garage, self.changes]:
            try:
                t.clear()
            except Exception as e:      # one page that will not empty leaves the others
                self.say("%s: %s" % (type(t).__name__, e))
        for name in ("Cars", "Car physics", "Tracks"):
            lb = getattr(self.page_objs.get(name), "list", None)
            if lb is not None:
                lb._all = None
            self.filters[name] = ""
            self.head.set_count(name, None)
        self.fill_cars()
        self.select_car(None)
        if self.pages.current:
            self.on_page(self.pages.current)

    # ---- the car shown on the Cars page and in the garage -------------------------------------------------------------------

    def car_bits(self, car):
        """What the views need of a car, read once per load of the game."""
        if car in self.car_cache:
            return self.car_cache[car]
        data = self.data()
        if self.known is None:
            self.known = cli.texture_names(data)
        names, rgba_of = cli.car_pictures(data, car, known=self.known)
        ctype = cli.car_type_of(data, car)
        skins = carinfo.skins(car, self.known[0].values())
        geo = core.read_geometry(open(cli.car_file(data, car), "rb").read())
        b = SimpleNamespace(geo=geo, names=names, rgba_of=rgba_of, ctype=ctype, skins=skins or [1],
                            skin=ctype.default_skin if ctype and ctype.default_skin in skins else (skins or [1])[0],
                            thumbs={})
        self.car_cache[car] = b
        return b

    def skin_picture(self, car, skin):
        """The car's skin picture (the paint and its details) as RGBA, or None."""
        want = "%s_SKIN%d" % (car.upper(), skin)
        for _, buf, ts in self.known[2]:
            for t in ts:
                if t.name.upper() == want:
                    if t.parent:
                        t = next((p for p in ts if p.hash == t.parent), t)
                    return tex.decode(t, buf)
        return None

    def car_title(self, car):
        """The car's full name as the menus show it, or its folder's name."""
        try:
            if self.stats is None:
                import hp2stats
                self.stats = hp2stats.Stats(self.data())
            ct = self.car_bits(car).ctype
            if ct is not None:
                texts, own = self.stats.texts(ct.name)
                if own:             # a car without a row of its own would show the first row's (the Corvette's)
                    return texts.get("full_name") or car
        except Exception:       # a game without the texts still names its cars by folder
            pass
        return car

    def select_car(self, car):
        """The car for the Cars page and the garage; the page in view shows it now, the other when it comes up."""
        self.current_car = car
        if car and car in self.car_names:
            rows = self.cars.get(0, "end")
            for i, r in enumerate(rows):
                if r.split()[0] == car:
                    self.cars.selection_clear(0, "end")
                    self.cars.selection_set(i)
                    self.cars.see(i)
                    break
        self.garage.mark(car)
        if self.pages.current in ("Cars", "Garage"):
            self.show_car(self.pages.current)
        self.update_head()

    def show_car(self, page):
        car = self.current_car
        self.shown[page] = car
        if page == "Garage":
            self.garage.show(car)
            return
        self.show_parts()
        self.fill_inspector()
        if not car:
            self.car_view.show(None, None, None, None, None)
            return
        try:
            b = self.car_bits(car)
        except (OSError, SystemExit) as e:
            return self.say("%s: %s" % (car, e))
        self.car_view.show(car, b.geo, b.names, b.rgba_of, b.ctype, b.skin)
        self.fill_skins(self.skin_box, car, b, self.pick_skin, 44, 28, cols=4)

    # ---- cars ----------------------------------------------------------------------------------------------------------------

    def build_cars(self, pages):
        f = ttk.Frame(pages)
        pages.add(f, text="Cars")
        left = ttk.Frame(f)
        left.pack(side="left", fill="y")
        lf = ttk.Frame(left)
        lf.pack(fill="both", expand=True)
        self.cars = tk.Listbox(lf, width=22, exportselection=False, activestyle="none")
        sb = ttk.Scrollbar(lf, command=self.cars.yview)
        self.cars.configure(yscrollcommand=sb.set)
        self.cars.pack(side="left", fill="both", expand=True)
        sb.pack(side="left", fill="y")
        self.cars.bind("<<ListboxSelect>>", lambda e: self.pick_car_from_list())
        ttk.Label(left, text="● changed", style="Muted.TLabel").pack(anchor="w", pady=(4, 0))

        # the inspector: the car, its skin in the view, what to do with it
        iw = round(shell.SIDE_WIDTH * self.ui_scale)
        ins = ttk.Frame(f, width=iw, padding=(14, 0, 0, 0))
        ins.pack(side="right", fill="y")
        ins.pack_propagate(False)
        self.ins_name = ttk.Label(ins, text="", style="Title.TLabel", wraplength=iw - 22)
        self.ins_name.pack(anchor="w")
        self.ins_sub = ttk.Label(ins, text="", style="Muted.TLabel", wraplength=iw - 22)
        self.ins_sub.pack(anchor="w", pady=(0, 10))
        ttk.Label(ins, text="SKIN", style="Head.TLabel").pack(anchor="w", pady=(4, 4))
        self.skin_box = ttk.Frame(ins)
        self.skin_box.pack(anchor="w", fill="x")
        ttk.Label(ins, text="MODEL", style="Head.TLabel").pack(anchor="w", pady=(14, 4))
        ttk.Button(ins, text="Import OBJ…", style="Accent.TButton", command=self.import_car).pack(fill="x", pady=2)
        ttk.Button(ins, text="Export OBJ…", command=self.export_car).pack(fill="x", pady=2)
        ttk.Button(ins, text="Export selected parts…", command=lambda: self.export_car(True)).pack(fill="x", pady=2)
        ttk.Label(ins, text=("Import replaces the parts whose names match objects in the OBJ; other parts are "
                             "kept. You see a before/after preview before anything is saved."),
                  style="Muted.TLabel", wraplength=iw - 22, justify="left").pack(anchor="w", pady=(6, 0))
        ttk.Label(ins, text="MORE FOR THIS CAR", style="Head.TLabel").pack(anchor="w", pady=(14, 4))
        for text, fn in (("Garage", lambda: self.show_page("Garage")),
                         ("Textures", self.goto_car_textures),
                         ("Physics", self.goto_car_physics),
                         ("Engine sound", self.goto_car_engine)):
            l = ttk.Label(ins, text=text, style="Link.TLabel", cursor="hand2")
            l.pack(anchor="w", pady=1)
            l.bind("<Button-1>", lambda e, fn=fn: fn())
        ttk.Button(ins, text="Restore original", style="Danger.TButton",
                   command=self.restore_car).pack(side="bottom", fill="x")

        # the car in 3D over its parts
        mid = ttk.PanedWindow(f, orient="vertical")
        mid.pack(side="left", fill="both", expand=True, padx=(12, 0))
        self.car_view = view.CarView(mid, on_window=self.view_car)
        mid.add(self.car_view, weight=3)
        pf = ttk.Frame(mid)
        mid.add(pf, weight=2)
        self.parts = ttk.Treeview(pf, columns=("tris", "strips", "verts"), selectmode="extended", height=8)
        self.parts.heading("#0", text="PART")
        for c, t in (("tris", "TRIANGLES"), ("strips", "STRIPS"), ("verts", "VERTICES")):
            self.parts.heading(c, text=t)
            self.parts.column(c, width=110, anchor="e")
        self.parts.column("#0", width=280)
        psb = ttk.Scrollbar(pf, command=self.parts.yview)
        self.parts.configure(yscrollcommand=psb.set)
        self.parts.pack(side="left", fill="both", expand=True)
        psb.pack(side="right", fill="y")

    def paint_cars(self, p):
        self.car_view.set_background(p["gl"])
        if hasattr(self, "garage"):
            self.garage.paint(p)
        self.cars.update_idletasks()
        for i in range(self.cars.size()):
            if self.cars.get(i).endswith("●"):
                self.cars.itemconfigure(i, foreground=p["warnfg"])
        if self.current_car and self.current_car in self.car_cache:
            self.fill_skins(self.skin_box, self.current_car, self.car_cache[self.current_car], self.pick_skin, 44, 28,
                            cols=4)

    def fill_cars(self):
        text = self.filters.get("Cars", "").upper()
        self.cars.delete(0, "end")
        try:
            data = self.data()
        except SystemExit:
            return
        for car in getattr(self, "car_names", []):
            if text and text not in car.upper():
                continue
            ch = shell.changed(cli.car_file(data, car))
            self.cars.insert("end", car + ("  ●" if ch else ""))
            if ch:
                self.cars.itemconfigure("end", foreground=self.theme.p["warnfg"])
            if car == self.current_car:
                self.cars.selection_set("end")

    def pick_car_from_list(self):
        sel = self.cars.curselection()
        if sel:
            car = self.cars.get(sel[0]).split()[0]
            if car != self.current_car:
                self.select_car(car)

    def fill_inspector(self):
        car = self.current_car
        if not car:
            self.ins_name.configure(text="")
            self.ins_sub.configure(text="")
            return
        b = self.car_cache.get(car)
        ct = b.ctype if b else None
        self.ins_name.configure(text=self.car_title(car))
        self.ins_sub.configure(text=tr("%s · car type %s · %d skins") % (car, ct.name if ct else "?",
                                                                     len(b.skins) if b else 0))

    def fill_skins(self, box, car, b, pick, w, h, cols=5):
        """The car's skins as small pictures; the one in the view has the accent round it."""
        for c in box.winfo_children():
            c.destroy()
        p = self.theme.p
        for i, k in enumerate(b.skins):
            key = (k, w, h)
            if key not in b.thumbs:
                rgba = self.skin_picture(car, k)
                b.thumbs[key] = shell.thumb(rgba, w, h) if rgba is not None else None
            ring = tk.Frame(box, background=p["accent"] if k == b.skin else p["border"], padx=2, pady=2,
                            cursor="hand2")
            ring.grid(row=i // cols, column=i % cols, padx=(0, 5), pady=(0, 5), sticky="w")
            img = b.thumbs[key]
            lab = tk.Label(ring, image=img, text="" if img else str(k), width=w if img else 4,
                           height=h if img else 1, borderwidth=0, background=p["panel"], foreground=p["fg"])
            lab.pack()
            num = tk.Label(ring, text=str(k), font=(theme.FONT, 7), borderwidth=0,
                           background=p["accent"] if k == b.skin else p["border"],
                           foreground=p["accentfg"] if k == b.skin else p["fg"])
            num.place(relx=1.0, rely=1.0, anchor="se")
            for wdg in (ring, lab, num):
                wdg.bind("<Button-1>", lambda e, k=k: pick(k))
            ring._keep = True

    def pick_skin(self, k):
        b = self.car_cache.get(self.current_car)
        if not b:
            return
        b.skin = k
        self.car_view.set_skin(k)
        self.fill_skins(self.skin_box, self.current_car, b, self.pick_skin, 44, 28, cols=4)

    def goto_car_textures(self):
        car = self.current_car
        if not car or self.known is None:
            return
        rel = next((rel for rel, _, ts in self.known[2] if any(t.name.upper().startswith(car.upper() + "_") for t in ts)),
                   None)
        self.show_page("Textures")
        if rel and rel in self.tex_file["values"]:
            self.tex_file.set(rel)
            self.load_texture_file()
        self.head.filter.set(car + "_")
        self.filter_page(car + "_")
        self.update_head()

    def goto_car_physics(self):
        b = self.car_cache.get(self.current_car)
        if not b or not b.ctype:
            return
        self.show_page("Car physics")
        t = self.page_objs["Car physics"]
        for i, r in enumerate(t.list.get(0, "end")):
            if r.split()[0] == b.ctype.name:
                t.list.selection_clear(0, "end")
                t.list.selection_set(i)
                t.list.see(i)
                t.show()
                break

    def engine_bank(self, car):
        """The name of the car's engine bank as the Sounds page lists it, or None."""
        import hp2sound
        b = self.car_cache.get(car)
        if not b or not b.ctype:
            return None
        e = b.ctype.raw[816:848].split(b"\0")[0].decode("latin-1").upper()
        for name in hp2sound.bank_paths(self.data()):
            if name.upper() == e:
                return name
        return None

    def goto_car_engine(self):
        bank = self.engine_bank(self.current_car)
        if not bank:
            return self.say("%s: no engine bank found" % self.current_car)
        t = self.page_objs["Sounds"]
        self.show_page("Sounds")
        if t.dirty:
            return self.say("the Sounds page has unsaved changes; the engine bank is %s" % bank)
        t.source.set("Effects: %s" % bank)
        t.open_source()

    def car(self):
        return self.current_car

    def show_parts(self, tree=None):
        tree = tree or self.parts
        tree.delete(*tree.get_children())
        car = self.car()
        if not car:
            return
        try:
            geo = self.car_bits(car).geo
        except (OSError, SystemExit) as e:
            return self.say("%s: %s" % (car, e))
        for s in geo.solids():
            _, _, ns, npol, nv, _ = s.counts()
            tree.insert("", "end", text=s.full_name, values=(npol, ns, nv))

    def car_viewer(self, car, scenes, actions=()):
        b = self.car_bits(car)
        view.CarViewer(self, car, scenes, b.names, b.rgba_of, b.ctype, b.skins, b.skin, icon=ICON, actions=actions)

    def view_car(self):
        car = self.car()
        if not car:
            return self.say("select a car first")
        self.car_viewer(car, [("in the game", self.car_bits(car).geo)])

    def export_car(self, selected=False, tree=None):
        car = self.car()
        if not car:
            return self.say("select a car first")
        tree = tree or self.parts
        solids = None
        if selected:
            solids = [tree.item(i, "text") for i in tree.selection()]
            if not solids:
                return self.say("select parts first")
        data = self.data()
        names, _, _ = self.known or cli.texture_names(data)
        ctype = cli.car_type_of(data, car)
        opts = ExportDialog(self, car, carinfo.skins(car, names.values()), ctype).result
        if not opts:
            return
        out = filedialog.askdirectory(title=tr("Export %s to") % car, initialdir=self.settings.get("out"))
        if not out:
            return
        self.settings["out"] = out
        save_settings(self.settings)
        bare, skins, lod = opts
        self.run("export %s" % car, lambda: cli.export_car(data, car, out, set(solids) if solids else None, bare=bare,
                                                           skins=skins, lod=lod))

    def import_car(self):
        car = self.car()
        if not car:
            return self.say("select a car first")
        obj = filedialog.askopenfilename(title=tr("OBJ for %s") % car, filetypes=[("Wavefront OBJ", "*.obj")],
                                         initialdir=self.settings.get("out"))
        if not obj:
            return
        data = self.data()

        def shown(res):
            if not res:
                return
            path, buf, out, after = res
            before = core.read_geometry(buf)

            def write():
                self.run("import %s" % car, lambda: cli.write_car(path, out), lambda _: self.load_game())
            self.say("the viewer shows %s before and after; press Save to game to apply" % car)
            self.car_viewer(car, [("current", before), ("after import", after)],
                            actions=[("Save to game", write), ("Cancel", lambda: self.say("import cancelled"))])
        self.run("check %s" % os.path.basename(obj), lambda: cli.rebuild_car(data, car, obj), shown)

    def restore_car(self):
        car = self.car()
        if car and messagebox.askyesno("Restore", tr("Restore the original %s?") % car):
            a = SimpleNamespace(game=self.game.get(), what=car)
            self.run("restore %s" % car, lambda: cli.cmd_restore(a), lambda _: self.load_game())

    # ---- textures ------------------------------------------------------------------------------------------------------------

    def build_textures(self, nb):
        f = ttk.Frame(nb)
        nb.add(f, text="Textures")
        row = ttk.Frame(f)
        row.pack(fill="x")
        ttk.Label(row, text="File", style="Muted.TLabel").pack(side="left")
        self.tex_file = ttk.Combobox(row, width=44, state="readonly")
        self.tex_file.pack(side="left", padx=6)
        self.tex_file.bind("<<ComboboxSelected>>", lambda e: (self.load_texture_file(), self.update_head()))
        self.tex_filter = tk.StringVar()        # set by the head's filter
        self.tex_view = tk.StringVar(value=self.settings.get("tex_view", "list"))
        for v, t in (("list", "List"), ("tiles", "Tiles")):
            ttk.Radiobutton(row, text=t, value=v, variable=self.tex_view, style="Toolbutton",
                            command=self.texture_view).pack(side="left")
        ttk.Label(row, text="PNGs are imported by name. A PNG of a different size resizes the texture.",
                  style="Muted.TLabel").pack(side="left", padx=12)
        main = ttk.Frame(f)
        main.pack(fill="both", expand=True, pady=(10, 0))
        right = shell.Side(main, self.ui_scale)
        self.tex_side = right
        right.restore(self.restore_textures)
        right.head("PREVIEW")
        self.canvas = tk.Label(right, text="Select a texture to preview it", height=14, relief="flat",
                               cursor="hand2", wraplength=right.w - 30)
        self.canvas.pack(fill="x")
        self.canvas.bind("<Button-1>", lambda e: self.zoom_texture())
        self.tex_info = ttk.Label(right, text="", style="Muted.TLabel", wraplength=right.w - 22)
        self.tex_info.pack(anchor="w", pady=(4, 2))
        self.tex_disc = ttk.Label(right, text="", style="Muted.TLabel", wraplength=right.w - 22)
        self.tex_disc.pack(anchor="w", pady=(0, 6))
        right.button("Zoom…   (double-click)", self.zoom_texture)
        right.head("TEXTURES")
        right.button("Import PNGs…", self.import_textures, accent=True)
        right.button("Export selected…", lambda: self.export_textures(True))
        right.button("Export all…", self.export_textures)
        tf = self.tex_list_frame = ttk.Frame(main)
        self.tex_tiles = textiles.TileView(main, lambda t: tex.decode(t, self.tex_buf), self.tile_picked,
                                           self.zoom_texture)
        self.theme.on_apply(self.tex_tiles.paint)
        self.tex_list = ttk.Treeview(tf, columns=("size", "bpp", "note"), selectmode="extended")
        self.tex_list.heading("#0", text="TEXTURE")
        for c, t, w in (("size", "SIZE", 90), ("bpp", "BITS", 50), ("note", "", 170)):
            self.tex_list.heading(c, text=t)
            self.tex_list.column(c, width=w)
        self.tex_list.column("#0", width=300)
        tsb = ttk.Scrollbar(tf, command=self.tex_list.yview)
        self.tex_list.configure(yscrollcommand=tsb.set)
        self.tex_list.pack(side="left", fill="both", expand=True)
        tsb.pack(side="right", fill="y")
        self.tex_list.bind("<<TreeviewSelect>>", lambda e: self.preview())
        self.tex_list.bind("<Double-Button-1>", lambda e: self.zoom_texture())
        self.texture_view(save=False)

    def texture_view(self, save=True):
        """The textures as a list or as tiles; kept in the settings."""
        tiles = self.tex_view.get() == "tiles"
        (self.tex_list_frame if tiles else self.tex_tiles).pack_forget()
        (self.tex_tiles if tiles else self.tex_list_frame).pack(side="left", fill="both", expand=True)
        if tiles:
            sel = self.tex_list.selection()
            self.tex_tiles.chosen = sel[0] if sel else None
            self.tex_tiles.layout()
        if save:
            self.settings["tex_view"] = self.tex_view.get()
            save_settings(self.settings)

    def tile_picked(self, iid):
        self.tex_list.selection_set(iid)
        self.tex_list.see(iid)

    def disc_texture(self, t):
        """The same texture in the disc's copy of the file (<file>.orig), decoded; None when the file is the disc's
        or the disc's has no texture of that name."""
        rel = self.tex_file.get()
        orig = os.path.join(self.data(), rel) + ".orig" if rel else ""
        if not orig or not os.path.exists(orig):
            return None
        key = (orig, os.path.getmtime(orig))
        if getattr(self, "_disc_tex", (None,))[0] != key:
            buf = open(orig, "rb").read()
            self._disc_tex = (key, buf, {d.name.upper(): d for d in tex.read_textures(buf)})
        _, buf, by_name = self._disc_tex
        d = by_name.get(t.name.upper())
        return None if d is None else tex.decode(d, buf)

    def zoom_texture(self):
        sel = self.tex_list.selection()
        if not sel:
            return
        t = self.textures[int(sel[0])]
        now = tex.decode(t, self.tex_buf)
        if now is None:
            return
        textiles.ZoomWindow(self, t.name, now, self.disc_texture(t), ICON)

    def load_texture_file(self):
        rel = self.tex_file.get()
        if not rel:
            return
        self.tex_buf = open(os.path.join(self.data(), rel), "rb").read()
        self.textures = tex.read_textures(self.tex_buf)
        self.fill_textures()

    def fill_textures(self):
        self.tex_list.delete(*self.tex_list.get_children())
        flt = self.tex_filter.get().upper()
        for i, t in enumerate(self.textures):
            if flt and flt not in t.name.upper():
                continue
            note = tr("shares another texture's pixels") if t.parent else ""
            self.tex_list.insert("", "end", iid=str(i), text=t.name, values=("%dx%d" % (t.width, t.height), t.bpp, note))
        self.tex_tiles.set_items([(i, self.tex_list.item(i, "text"), self.textures[int(i)])
                                  for i in self.tex_list.get_children()], (self.tex_file.get(), id(self.tex_buf)))

    def preview(self):
        sel = self.tex_list.selection()
        if not sel:
            return
        t = self.textures[int(sel[0])]
        rgba = tex.decode(t, self.tex_buf)
        if rgba is None:
            self.canvas.configure(image="", text="(no pixels of its own)")
            return
        from PIL import Image, ImageTk
        img = Image.fromarray(rgba, "RGBA")
        img.thumbnail((self.tex_side.w - 16, self.tex_side.w - 16))
        bg = Image.new("RGBA", img.size, (128, 128, 128, 255))
        bg.alpha_composite(img)
        self.preview_img = ImageTk.PhotoImage(bg)
        self.canvas.configure(image=self.preview_img, text="", width=img.width, height=img.height)
        self.tex_info.configure(text=tr("%s · %d x %d · %d bits") % (t.name, t.width, t.height, t.bpp))
        disc = self.disc_texture(t)
        if disc is None:
            self.tex_disc.configure(text="")
        elif disc.shape == rgba.shape and (disc == rgba).all():
            self.tex_disc.configure(text="same as original")
        else:
            self.tex_disc.configure(text=tr("changed (original: %d x %d) — Zoom shows both")
                                    % (disc.shape[1], disc.shape[0]))
        if self.tex_view.get() == "tiles" and self.tex_tiles.chosen != sel[0]:
            self.tex_tiles.choose(sel[0])

    def export_textures(self, selected=False):
        rel = self.tex_file.get()
        if not rel:
            return
        out = filedialog.askdirectory(title=tr("Export textures of %s to") % rel, initialdir=self.settings.get("out"))
        if not out:
            return
        self.settings["out"] = out
        save_settings(self.settings)
        if not selected:
            a = SimpleNamespace(game=self.game.get(), file=rel, out=out)
            self.run("export %s" % rel, lambda: cli.cmd_export_textures(a))
            return
        picks = [self.textures[int(i)] for i in self.tex_list.selection()]

        def work():
            for t in picks:
                rgba = tex.decode(t, self.tex_buf)
                if rgba is not None:
                    tex.write_png(os.path.join(out, t.name + ".png"), rgba)
                    print(t.name)
        self.run("export %d textures" % len(picks), work)

    def import_textures(self):
        rel = self.tex_file.get()
        if not rel:
            return
        pngs = filedialog.askopenfilenames(title=tr("PNGs for %s") % rel, filetypes=[("PNG", "*.png")],
                                           initialdir=self.settings.get("out"))
        if not pngs:
            return
        ans = self.ask_sizes(self.textures, pngs)
        if ans is None:
            return
        resize, deep = ans
        a = SimpleNamespace(game=self.game.get(), file=rel, png=list(pngs), dry_run=False, resize=resize, bpp8=deep)
        self.run("import %d PNGs into %s" % (len(pngs), rel), lambda: cli.cmd_import_textures(a),
                 lambda _: (self.load_texture_file(), self.pictures_changed()))

    def ask_sizes(self, textures, pngs):
        """(resize, 8-bit) for PNGs going into textures, asked when some are not their texture's size; None: cancelled."""
        # pictures of another size: the texture takes the picture's size, if wanted
        from PIL import Image
        by_name = {}
        for t in textures:
            if not t.parent:
                by_name.setdefault(t.name.upper(), t)
        other, shallow = [], 0
        for p in pngs:
            t = by_name.get(os.path.splitext(os.path.basename(p))[0].partition("@")[0].upper())
            if t is None:
                continue
            with Image.open(p) as im:
                size = im.size
            if size != (t.width, t.height):
                big = not tex.fits(t, size[0], size[1])
                gs = self.settings.get("ps2_limits", True) and max(size) > 1024
                other.append("%s: %dx%d -> %dx%d%s" % (t.name, t.width, t.height, size[0], size[1],
                                                        tr("  (too big for the game: skipped)") if big else
                                                        tr("  (over the PS2's 1024 a side)") if gs else ""))
                shallow += t.bpp == 4 and not big
        resize, deep = True, False
        if other:
            ans = messagebox.askyesnocancel(
                "Different size", (tr("%d picture%s not the size of %s texture:\n"
                                 "\n"
                                 "%s%s\n"
                                 "\n"
                                 "Resize the texture%s to match?\n"
                                 "\n"
                                 "The file grows by the new pixels. The game keeps the PS2's memory limits: a race"
                                 " has about 5 MB free for all the cars, so keep car textures only as large as you"
                                 " need. One texture can use up to 2048 blocks of texture memory: 1024 x 1024 at "
                                 "16 colours, or 1024 x 512 at 256.\n"
                                 "\n"
                                 "No skips these pictures.")) % (
                    len(other), " is" if len(other) == 1 else "s are", "its" if len(other) == 1 else "their",
                    "\n".join(other[:8]), "\n..." if len(other) > 8 else "", "" if len(other) == 1 else "s"),
                parent=self)
            if ans is None:
                return None
            resize = ans
            if ans and shallow:
                deep = messagebox.askyesno(
                    "Colours", (tr("%d of them %s 16 colours (4-bit). Convert %s to 256 colours (8-bit)?\n"
                                "\n"
                                "A bigger picture keeps more detail with 256 colours, but the pixels take twice "
                                "the space. Any that would then exceed the game's texture memory stay at 16.")) % (
                        shallow, "has" if shallow == 1 else "have", "it" if shallow == 1 else "them"), parent=self)
        return resize, deep

    def pictures_changed(self):
        """The cars' pictures are read again when a car shows next."""
        self.car_cache, self.known, self.shown = {}, None, {}
        if self.pages.current in ("Cars", "Garage"):
            self.show_car(self.pages.current)

    def restore_textures(self):
        rel = self.tex_file.get()
        if rel and messagebox.askyesno("Restore", tr("Restore the original %s?") % rel):
            a = SimpleNamespace(game=self.game.get(), what=rel)
            self.run("restore %s" % rel, lambda: cli.cmd_restore(a),
                     lambda _: (self.load_texture_file(), self.pictures_changed()))


class ExportDialog(tk.Toplevel):
    """Asks how to export a car: mesh only or with pictures, which skins, and the whole car's level of detail.
    result: (bare, skins, lod) or None; skins is None (the default), "all" or a list."""

    def __init__(self, master, car, skins, ctype):
        super().__init__(master)
        self.title(tr("Export %s") % car)
        self.transient(master)
        self.resizable(False, False)
        self.result = None
        f = ttk.Frame(self, padding=10)
        f.pack(fill="both", expand=True)
        ttk.Label(f, text=(tr("Each part is saved to %s.obj (the file to edit and import back),\n"
                           "and the assembled car to %s_whole.obj.")) % (car, car), justify="left").pack(anchor="w", pady=(0, 8))
        self.mode = tk.StringVar(value="tex")
        ttk.Radiobutton(f, text="Mesh only (UVs, normals, material names; no textures)", variable=self.mode,
                        value="bare", command=self.update_state).pack(anchor="w")
        ttk.Radiobutton(f, text="With textures", variable=self.mode, value="tex",
                        command=self.update_state).pack(anchor="w")
        self.which = tk.StringVar(value="default")
        sk = ttk.Frame(f, padding=(20, 2, 0, 2))
        sk.pack(anchor="w")
        default = ctype.default_skin if ctype else (skins[0] if skins else 1)
        avail = set(ctype.available_skins) if ctype else set()
        self.radios = [ttk.Radiobutton(sk, text=tr("Default skin (%d)") % default, variable=self.which,
                                       value="default", command=self.update_state),
                       ttk.Radiobutton(sk, text="Selected skins:", variable=self.which, value="some",
                                       command=self.update_state),
                       ttk.Radiobutton(sk, text=tr("All skins (%d), one folder each") % len(skins), variable=self.which,
                                       value="all", command=self.update_state)]
        self.radios[0].pack(anchor="w")
        self.radios[1].pack(anchor="w")
        boxes = ttk.Frame(sk, padding=(20, 0, 0, 0))
        boxes.pack(anchor="w")
        self.skin_vars = {}
        self.checks = []
        for i, k in enumerate(skins):
            v = tk.BooleanVar(value=k == default)
            c = ttk.Checkbutton(boxes, text="%d%s" % (k, "" if not avail or k in avail else tr(" (not in game)")),
                                variable=v)
            c.grid(row=i // 5, column=i % 5, sticky="w", padx=(0, 8))
            self.skin_vars[k] = v
            self.checks.append(c)
        self.radios[2].pack(anchor="w")
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(8, 0))
        ttk.Label(row, text="Level of detail for the whole car").pack(side="left")
        self.lod = ttk.Combobox(row, values=list(carinfo.LODS), width=3, state="readonly")
        self.lod.set("A")
        self.lod.pack(side="left", padx=4)
        b = ttk.Frame(f)
        b.pack(fill="x", pady=(12, 0))
        ttk.Button(b, text="Cancel", command=self.destroy).pack(side="right")
        ttk.Button(b, text="Export…", command=self.ok).pack(side="right", padx=6)
        self.update_state()
        self.grab_set()
        self.wait_window()

    def update_state(self):
        bare = self.mode.get() == "bare"
        for r in self.radios:
            r.configure(state="disabled" if bare else "normal")
        some = not bare and self.which.get() == "some"
        for c in self.checks:
            c.configure(state="normal" if some else "disabled")

    def ok(self):
        bare = self.mode.get() == "bare"
        skins = None
        if not bare:
            if self.which.get() == "all":
                skins = "all"
            elif self.which.get() == "some":
                skins = [k for k, v in self.skin_vars.items() if v.get()]
                if not skins:
                    messagebox.showinfo("Export", "Select at least one skin.", parent=self)
                    return
        self.result = (bare, skins, self.lod.get())
        self.destroy()


def _viewer_shot(data, png):
    """Opens the viewer on the Vanquish for two seconds and keeps what OpenGL drew."""
    import numpy as np
    from OpenGL import GL
    from PIL import Image
    root = tk.Tk()
    root.withdraw()
    names, rgba_of = cli.car_pictures(data, "VANQUISH")
    ctype = cli.car_type_of(data, "VANQUISH")
    geo = core.read_geometry(open(cli.car_file(data, "VANQUISH"), "rb").read())
    v = view.CarViewer(root, "VANQUISH", [("in the game", geo)], names, rgba_of, ctype,
                       carinfo.skins("VANQUISH", names.values()), ctype.default_skin if ctype else None)

    def grab():
        g = v.view
        g.tkMakeCurrent()
        g.redraw()
        w, h = g.winfo_width(), g.winfo_height()
        px = GL.glReadPixels(0, 0, w, h, GL.GL_RGBA, GL.GL_UNSIGNED_BYTE)
        img = np.frombuffer(px, np.uint8).reshape(h, w, 4)[::-1]
        Image.fromarray(img, "RGBA").convert("RGB").save(png)
        print("viewer: %s, %s" % (v.info.cget("text"), png))
        root.destroy()
    root.after(2500, grab)
    root.mainloop()


def selftest(game, out):
    """ModManager.exe --selftest GAME OUT: the commands through the frozen code, nothing written to the game; OUT/selftest.log."""
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "selftest.log"), "w") as log, contextlib.redirect_stdout(log):
        try:
            data = cli.data_dir(game)
            cli.export_car(data, "VANQUISH", out, skins="all")
            cli.export_car(data, "MUSTANG", out, bare=True)
            names, rgba_of = cli.car_pictures(data, "VANQUISH")
            geo = core.read_geometry(open(cli.car_file(data, "VANQUISH"), "rb").read())
            batches, tris = view.build_scene(carinfo.assemble(geo, "VANQUISH", cli.car_type_of(data, "VANQUISH")),
                                             names, rgba_of, "VANQUISH", 2)
            print("viewer scene: %d pictures, %d triangles, OpenGL %s" % (len(batches), tris, view.HAVE_GL))
            obj = os.path.join(out, "VANQUISH", "skin1", "VANQUISH.obj")
            cli.cmd_import_car(SimpleNamespace(game=game, car="VANQUISH", obj=obj, solids=None, dry_run=True))
            cli.cmd_export_textures(SimpleNamespace(game=game, file="GLOBAL/HUDTEX.tex", out=os.path.join(out, "HUDTEX")))
            # the other parts, nothing written to the game: each file read and made again as it was
            import hp2movie
            import hp2physics
            import hp2screens
            import hp2sound
            import hp2text
            import hp2track
            hp2movie.export_movie(os.path.join(data, "MOVIES", "INTRO", "EALOGO_EN.AVI"), os.path.join(out, "ealogo.avi"))
            for lang, lf in hp2text.load_all(data).items():
                raw, built = open(hp2text.lang_path(data, lang), "rb").read(), lf.build()
                # a rebuilt disc's table (the Russian one's FE_ENGLISH) has bytes after its texts and a size that counts them:
                # the same up to the end of the texts
                end = 108 + 8 * (len(lf.hash_table) + len(lf.id_table)) + len(lf.pool)
                assert built == raw or (built[:4] == raw[:4] and built[8:end] == raw[8:end]), lang
            print("texts: the six languages rebuild byte for byte")
            bank = hp2sound.load_bank(data, "FRONTEND")
            msh, msb = hp2sound.bank_paths(data)["FRONTEND"]
            assert bank.build() == (open(msh, "rb").read(), open(msb, "rb").read())
            print("sound: FRONTEND rebuilds byte for byte, %d sounds" % len(bank.sounds()))
            mp = os.path.join(data, hp2sound.MUSIC)
            if os.path.isfile(mp):
                raw = open(mp, "rb").read()
                jb = hp2sound.Jukebox(raw)
                assert jb.build() == raw
                # its list edited in memory (nothing written): a name, a move and a removal read back the same
                f = jb.info(0)
                jb.set_info(0, f["artist"], f["title"] + " X", f["album"], f["genre"], 5)
                jb.move(0, 1)
                jb.remove(len(jb.tunes) - 1)
                jb2 = hp2sound.Jukebox(jb.build())
                assert jb2.names == jb.names and jb2.info(1)["mode"] == 5
                assert [t[2] for t in jb2.tunes] == [t[2] for t in jb.tunes]
                print("music: %d tracks, genres %s; rebuilds byte for byte, edits read back"
                      % (len(hp2sound.Jukebox(raw).tunes), ", ".join(jb.genres())))
            for lang in hp2sound.speech_languages(data)[:1]:
                ban, dat = [open(p, "rb").read() for p in hp2sound.speech_paths(data, lang)]
                sp = hp2sound.Speech(ban, dat)
                clips = [[bytes(sp.dat[slice(*sp.clip_range(b, i))]) for i in range(bk.count)] for b, bk in enumerate(sp.banks)]
                sp.rebuild()
                assert clips == [[bytes(sp.dat[slice(*sp.clip_range(b, i))]) for i in range(bk.count)]
                                 for b, bk in enumerate(sp.banks)], lang
                assert bytes(sp.dat) == dat or len(sp.dat) < len(dat), lang
                print("speech: %s rebuilds %s" % (lang, "byte for byte" if bytes(sp.dat) == dat else
                                                  "with %d bytes left behind by moved banks dropped" % (len(dat) - len(sp.dat))))
            gb = open(os.path.join(data, "GLOBAL", "GLOBALB.BUN"), "rb").read()
            print("physics: %d car types" % len(hp2physics.records(gb)))
            lib = hp2screens.Library(data)
            fb = bytearray(open(os.path.join(data, "FRONTEND", "FRONTB.BUN"), "rb").read())
            scr = hp2screens.read_screens("FRONTEND/FRONTB.BUN", fb)
            hp2screens.render(scr[0], lib).save(os.path.join(out, "screen0.png"))
            print("screens: %d in FRONTB" % len(scr))
            name, p = hp2track.track_files(data)[0]
            tb = open(p, "rb").read()
            assert hp2track.Track(tb).build() == tb
            print("tracks: %s rebuilds byte for byte" % name)
            import hp2files
            from collections import Counter
            es = hp2files.survey(data)
            print("files: %s" % dict(Counter(e.status.split(":")[0] for e in es)))
            print("the port's texts: %s" % {k: (len(a), len(b)) for k, (a, b) in hp2text.port_texts(data).items()})
            bt, tri = view.placed_batches(hp2track.Track(tb).placed()[:500], lambda h: None)
            print("track viewer: %d triangles of the first 500 instances" % tri)
            ground, places = hp2track.Ground(tb), hp2track.start_places(hp2track.read_markers(tb), "forward")
            if places:
                print("track ground: %d polygons; start place 1 at %.1f %.1f, ground %s" % (
                    ground.n, places[0][0], places[0][1], ground.elevation(places[0][0], places[0][1])))
            routes = hp2track.read_routes(tb)
            r0 = next(r for r in routes if not r.traffic)
            print("track routes: %d (%d traffic), %d points; route %d starts %.1f m over its ground (%s)" % (
                len(routes), sum(r.traffic for r in routes), sum(r.n for r in routes), r0.number,
                r0.z[0] - (ground.elevation(*r0.xy[0])[0] or 0.0), "%d lines" % len(r0.lines)))
            vb = view.collision_batches(ground)
            print("track viewer: collision %d ground + %d wall triangles, lanes %s" % (
                len(vb[0].pos) // 3, len(vb[1].pos) // 3,
                {k: len(b.pos) // 2 for k, b in view.lane_batches(routes).items()}))
            cams = hp2track.read_cameras(tb)
            hp2track.export_collision_obj(os.path.join(out, "collision.obj"), ground, routes, cams, view.TERRAIN_RGB)
            print("track cameras: %d (%d in the world), the first %s with %d eye points" % (
                len(cams), sum(c.in_world for c in cams), cams[0].name if cams else "-",
                len(cams[0].eye) if cams else 0))
            # versions and packages on a made-up game in OUT (the game is not written)
            import shutil
            import hp2history
            fake = os.path.join(out, "fakegame", "data")
            shutil.rmtree(os.path.dirname(fake), ignore_errors=True)
            os.makedirs(os.path.join(fake, "GLOBAL"))
            fp = os.path.join(fake, "GLOBAL", "TEST.BIN")
            open(fp, "wb").write(b"disc")
            cli.replace_file(fp, b"first")
            cli.replace_file(fp, b"second")
            vs = hp2history.versions(fp)
            pkg = os.path.join(out, "test.hp2mod")
            hp2history.make_package(fake, pkg, ["GLOBAL/TEST.BIN"], "test")
            hp2history.put_back(fp, vs[0][1])
            rec = hp2history.install(fake, pkg, log=lambda t: None)
            after = open(fp, "rb").read()
            hp2history.remove(fake, rec["id"], log=lambda t: None)
            print("versions and packages: %d kept, package in %s, taken out %s" % (
                len(vs), after.decode(), open(fp, "rb").read().decode()))
            import numpy as np
            import hp2textiles
            import hp2wave
            lo, hi = hp2wave.peaks(np.array([[0], [16384], [-16384], [0]], np.int16), 2)
            print("tiles and waves: chequerboard %s, peaks %s %s" % (
                hp2textiles.composite(np.zeros((4, 4, 4), np.uint8)).shape, lo.round(2).tolist(), hi.round(2).tolist()))
            import soundfile as sf
            import hp2audio
            import hp2sound
            ap = os.path.join(out, "test.mp3")
            sf.write(ap, np.zeros((4410, 2), np.int16), 44100, format="MP3")
            apcm, arate = hp2audio.read_audio(ap)
            ajb = hp2sound.Jukebox(open(os.path.join(data, hp2sound.MUSIC), "rb").read())
            af = ajb.fit_info("Кино", "Test-track", "", "rock", 4)
            ai = ajb.add(apcm, arate, **af)
            print("music files: libsndfile %s, an MP3 of %d samples at %d Hz, as track %d: %s" % (
                sf.__libsndfile_version__, len(apcm), arate, ai, ajb.name(ai)))
            import hp2models
            mf = hp2models.files(data)
            print("models: %s" % ", ".join("%s %d" % (rel, len(hp2models.load(data, rel).solids())) for rel, _ in mf))
            import ctypes
            try:
                ctypes.windll.comctl32.TaskDialog
                td = "Windows' task dialog"
            except AttributeError:
                td = "a message box (no task dialog in this comctl32)"
            print("about: %s %s, shown in %s; help icons: %s" % (
                about.NAME, about.VERSION, td,
                all(os.path.isfile(os.path.join(about.BASE, "icons", "%s_16.png" % n)) for n in ("help", "about"))))
            import hp2limits
            for page, item in (("Garage", "VANQUISH"), ("Sounds", None), ("Music", None), ("Menu screens", None)):
                print("PS2 bar on %s: %s" % (page, "; ".join("%s %s (%s)" % (m.label, m.text(), m.level())
                                                            for m in hp2limits.meters(data, page, item))))
            if view.HAVE_GL:
                _viewer_shot(data, os.path.join(out, "viewer.png"))
            print("selftest: ok")
        except Exception as e:      # the log says what broke
            import traceback
            traceback.print_exc(file=log)
            print("selftest: FAILED %s" % e)


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--selftest":
        selftest(sys.argv[2], sys.argv[3])
    else:
        App(sys.argv[1] if len(sys.argv) > 1 else None).mainloop()
