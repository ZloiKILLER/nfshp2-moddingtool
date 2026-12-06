"""Quick ways round the window (since 0.16): Ctrl+K finds anything by name (a page, a car, a track, a texture, a sound
bank, a model, a menu screen, a movie, a command) and goes there; files dropped on the window go where they belong
(an OBJ to the car, track or model shown, PNGs to the pictures, a WAV to the chosen sound, a video to the chosen
movie, a package to Install). A drop runs the page's own import, its file dialog answered by the dropped file."""

import contextlib
import os
import tkinter as tk
from tkinter import filedialog, ttk

import hp2shell as shell
from hp2i18n import tr

VIDEO = (".mp4", ".avi", ".mkv", ".mov", ".wmv", ".webm", ".m4v", ".mpg", ".mpeg")


# ---- Ctrl+K ------------------------------------------------------------------------------------------------------------

def _select_list(lb, name):
    """Chooses the Listbox row that starts with name and tells the list so."""
    for i in range(lb.size()):
        if lb.get(i).split()[0] == name:
            lb.selection_clear(0, "end")
            lb.selection_set(i)
            lb.see(i)
            lb.event_generate("<<ListboxSelect>>")
            return True
    return False


def items(app):
    """[(label, kind, detail, action)] of everything Ctrl+K finds."""
    out = []
    for section, _, pages in shell.SECTIONS:
        for page, tab in pages:
            out.append(("%s › %s" % (tr(section), tr(tab)), "page", "", lambda p=page: app.show_page(p)))
    for car in getattr(app, "car_names", []):
        title = app.car_title(car) if hasattr(app, "car_title") else car
        out.append((car, "car", title if title != car else "",
                    lambda c=car: (app.select_car(c), app.show_page("Cars"))))
        out.append((tr("%s — open in Garage") % car, "car", "", lambda c=car: (app.select_car(c), app.show_page("Garage"))))
    po = getattr(app, "page_objs", {})
    t = po.get("Tracks")
    if t is not None:
        for i in range(t.list.size()):
            name = t.list.get(i).split()[0]

            def show_track(n=name, view=False):
                app.show_page("Tracks")
                _select_list(t.list, n)
                if view:
                    t.view()
            out.append((name, "track", "", show_track))
            out.append((tr("View %s") % name, "track", tr("four views"), lambda n=name: show_track(n, True)))
    for rel in (app.tex_file["values"] if hasattr(app, "tex_file") else ()):
        def show_file(r=rel):
            app.show_page("Textures")
            app.tex_file.set(r)
            app.load_texture_file()
            app.update_head()
        out.append((rel, "texture file", "", show_file))
    known = getattr(app, "known", None)
    if known:
        for rel, _, ts in known[2]:
            for tx in ts:
                def show_tex(r=rel, n=tx.name):
                    app.show_page("Textures")
                    if app.tex_file.get() != r:
                        app.tex_file.set(r)
                        app.load_texture_file()
                    app.head.filter.set(n)
                    app.filter_page(n)
                    kids = app.tex_list.get_children()
                    if kids:
                        app.tex_list.selection_set(kids[0])
                        app.tex_list.see(kids[0])
                out.append((tx.name, "texture", rel, show_tex))
    for page in ("Music", "Sounds"):
        t = po.get(page)
        if t is not None:
            for v in t.source["values"]:
                out.append((v, "sound", "", lambda v=v, t=t, page=page: (app.show_page(page), t.source.set(v),
                                                                          t.open_source())))
    t = po.get("Models")
    if t is not None:
        for v in t.file["values"]:
            out.append((v.rstrip(" ●"), "model", "", lambda v=v: (app.show_page("Models"), t.file.set(v),
                                                                 t.open_file())))
    t = po.get("Menu screens")
    if t is not None:
        for v in t.file["values"]:
            out.append((v, "menu file", "", lambda v=v: (app.show_page("Menu screens"), t.file.set(v),
                                                        t.file.event_generate("<<ComboboxSelected>>"))))
    t = po.get("Movies")
    if t is not None:
        for iid in t.tree.get_children():
            out.append((iid, "movie", "", lambda i=iid: (app.show_page("Movies"), t.tree.selection_set(i),
                                                       t.tree.see(i))))
    import hp2about
    for label, detail, fn in (
            ("Reload game", "read the game folder again", app.load_game),
            ("Change game folder…", "", app.browse_game),
            ("Switch theme", "System, Light, Dark", app.toggle_theme),
            ("Collapse or expand menu", "Ctrl+B", lambda: app.side.fold(not app.side.folded)),
            ("Settings…", "theme, accent colour, UI scale", lambda: app.show_settings()),
            ("Install a mod package…", "", lambda: (app.show_page("Mod packages"), app.changes.install())),
            ("Create a mod package from your changes", "", lambda: app.show_page("Mod packages")),
            ("Restore all originals…", "", lambda: (app.show_page("Changes"), app.changes.put_all_disc())),
            ("Help", "how to use the modding suite", lambda: hp2about.show_help(app)),
            ("Show log", "", app.toggle_log)):
        out.append((tr(label), "command", tr(detail), fn))
    return out


def _score(q, label, detail):
    """Lower is better; None: no match. Every word must be in the label or the detail."""
    lab, det = label.upper(), detail.upper()
    best = 0
    for w in q.upper().split():
        if lab.startswith(w):
            s = 0
        elif (" " + w) in (" " + lab) or ("_" + w) in lab or ("/" + w) in lab or ("›" + w) in lab.replace(" ", ""):
            s = 1
        elif w in lab:
            s = 2
        elif w in det:
            s = 3
        else:
            return None
        best += s
    return best


class Palette(tk.Toplevel):
    """The search box over the window: type, arrows to choose, Enter to go, Escape to leave."""

    KINDS = ("command", "page", "car", "track", "texture file", "texture", "sound", "model", "menu file", "movie")

    def __init__(self, app):
        super().__init__(app)
        self.app = app
        self.withdraw()
        self.overrideredirect(True)
        self.transient(app)
        self.all = items(app)
        p = app.theme.p
        self.configure(background=p["accent"])
        box = ttk.Frame(self, padding=10)
        box.pack(fill="both", expand=True, padx=1, pady=1)
        row = ttk.Frame(box)
        row.pack(fill="x")
        ttk.Label(row, text="", font=(shell.ICONS, 12), style="Muted.TLabel").pack(side="left", padx=(2, 8))
        self.q = tk.StringVar()
        self.entry = ttk.Entry(row, textvariable=self.q, font=("Segoe UI", 12))
        self.entry.pack(side="left", fill="x", expand=True)
        self.tree = ttk.Treeview(box, columns=("kind", "detail"), show="tree", height=12, selectmode="browse")
        self.tree.column("#0", width=330)
        self.tree.column("kind", width=90)
        self.tree.column("detail", width=200)
        self.tree.pack(fill="both", expand=True, pady=(8, 4))
        ttk.Label(box, text="↑ ↓ select    Enter open    Esc close", style="Muted.TLabel").pack(anchor="w")
        self.q.trace_add("write", lambda *a: self.fill())
        self.entry.bind("<Down>", lambda e: self.move(1))
        self.entry.bind("<Up>", lambda e: self.move(-1))
        self.entry.bind("<Next>", lambda e: self.move(10))
        self.entry.bind("<Prior>", lambda e: self.move(-10))
        self.entry.bind("<Return>", lambda e: self.go())
        self.bind("<Escape>", lambda e: self.close())
        self.tree.bind("<Double-1>", lambda e: self.go())
        self.bind("<FocusOut>", self.focus_out)
        self.found = []
        self.fill()
        app.update_idletasks()
        w = 660
        x = app.winfo_rootx() + (app.winfo_width() - w) // 2
        y = app.winfo_rooty() + 70
        self.geometry("%dx%d+%d+%d" % (w, 380, x, y))
        self.deiconify()
        self.lift()
        self.entry.focus_force()

    def fill(self):
        q = self.q.get().strip()
        self.tree.delete(*self.tree.get_children())
        if q:
            scored = []
            for k, (label, kind, detail, fn) in enumerate(self.all):
                s = _score(q, label, detail)
                if s is not None:
                    scored.append((s, self.KINDS.index(kind) if kind in self.KINDS else 99, len(label), k))
            scored.sort()
            self.found = [self.all[k] for *_, k in scored[:200]]
        else:
            self.found = [x for x in self.all if x[1] in ("page", "command")]
        for i, (label, kind, detail, _) in enumerate(self.found):
            self.tree.insert("", "end", iid=str(i), text=label, values=(tr(kind), detail))
        if self.found:
            self.tree.selection_set("0")

    def move(self, d):
        if not self.found:
            return "break"
        sel = self.tree.selection()
        i = max(0, min(len(self.found) - 1, (int(sel[0]) if sel else 0) + d))
        self.tree.selection_set(str(i))
        self.tree.see(str(i))
        return "break"

    def go(self):
        sel = self.tree.selection()
        if not sel:
            return
        fn = self.found[int(sel[0])][3]
        self.close()
        self.app.after(10, fn)

    def focus_out(self, e):
        self.after(50, lambda: self.winfo_exists() and self.focus_get() is None and self.close())

    def close(self):
        self.app.palette = None
        self.destroy()


def open_palette(app):
    if getattr(app, "palette", None) is not None and app.palette.winfo_exists():
        app.palette.close()
        return
    app.palette = Palette(app)


# ---- files dropped on the window ---------------------------------------------------------------------------------------

@contextlib.contextmanager
def answering(path=None, paths=None, directory=None):
    """The file dialogs answer by themselves: an import run in here gets the dropped file instead of asking."""
    saved = filedialog.askopenfilename, filedialog.askopenfilenames, filedialog.askdirectory
    filedialog.askopenfilename = lambda *a, **k: path or ""
    filedialog.askopenfilenames = lambda *a, **k: tuple(paths or ([path] if path else []))
    filedialog.askdirectory = lambda *a, **k: directory or ""
    try:
        yield
    finally:
        filedialog.askopenfilename, filedialog.askopenfilenames, filedialog.askdirectory = saved


def enable_drop(app, on_drop):
    """Windows' file drop on the window (WM_DROPFILES): on_drop([paths]) runs on the window's thread."""
    try:
        import ctypes
        from ctypes import wintypes
    except ImportError:
        return False
    u32, sh32 = ctypes.windll.user32, ctypes.windll.shell32
    LRESULT = ctypes.c_ssize_t
    WNDPROC = ctypes.WINFUNCTYPE(LRESULT, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM)
    u32.SetWindowLongPtrW.argtypes = [wintypes.HWND, ctypes.c_int, ctypes.c_void_p]
    u32.SetWindowLongPtrW.restype = ctypes.c_void_p
    u32.CallWindowProcW.argtypes = [ctypes.c_void_p, wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
    u32.CallWindowProcW.restype = LRESULT
    sh32.DragQueryFileW.argtypes = [ctypes.c_void_p, wintypes.UINT, ctypes.c_wchar_p, wintypes.UINT]
    sh32.DragQueryFileW.restype = wintypes.UINT
    sh32.DragFinish.argtypes = [ctypes.c_void_p]
    sh32.DragAcceptFiles.argtypes = [wintypes.HWND, wintypes.BOOL]
    app.update_idletasks()
    hwnd = u32.GetParent(app.winfo_id())
    old = None

    def proc(h, msg, wp, lp):
        if msg == 0x0233:                       # WM_DROPFILES
            n = sh32.DragQueryFileW(wp, 0xFFFFFFFF, None, 0)
            paths = []
            for i in range(n):
                ln = sh32.DragQueryFileW(wp, i, None, 0)
                buf = ctypes.create_unicode_buffer(ln + 1)
                sh32.DragQueryFileW(wp, i, buf, ln + 1)
                paths.append(buf.value)
            sh32.DragFinish(wp)
            app.q.put(lambda: on_drop(paths))   # out of the window procedure, on the next turn of the loop
            return 0
        return u32.CallWindowProcW(old, h, msg, wp, lp)
    app._drop_proc = WNDPROC(proc)              # kept: Windows calls it as long as the window lives
    old = u32.SetWindowLongPtrW(hwnd, -4, ctypes.cast(app._drop_proc, ctypes.c_void_p))
    sh32.DragAcceptFiles(hwnd, True)
    return True


def dropped(app, paths):
    """Where dropped files go, by what they are and the page shown."""
    if not paths:
        return
    page = app.pages.current
    po = app.page_objs
    exts = {os.path.splitext(p)[1].lower() for p in paths if os.path.isfile(p)}
    folders = [p for p in paths if os.path.isdir(p)]
    first = paths[0]
    say = app.say
    if ".hp2mod" in exts:
        pkg = next(p for p in paths if p.lower().endswith(".hp2mod"))
        app.show_page("Mod packages")
        return app.changes.install(pkg)
    if exts == {".obj"}:
        obj = first
        if page in ("Cars", "Garage"):
            with answering(path=obj):
                return app.import_car()
        if page in ("Tracks", "Models"):
            with answering(path=obj):
                return po[page].import_obj()
        return say("to import an OBJ, open the Cars, Garage, Tracks or Models page first and drop it there")
    pngs = [p for p in paths if p.lower().endswith(".png")]
    for d in folders:
        pngs += [os.path.join(d, f) for f in sorted(os.listdir(d)) if f.lower().endswith(".png")]
    if pngs and exts <= {".png"}:
        if page == "Garage":
            with answering(paths=pngs):
                return app.garage.import_pictures()
        app.show_page("Textures")
        with answering(paths=pngs):
            return app.import_textures()
    import hp2audio
    files = [p for p in paths if os.path.isfile(p)]
    music = [p for p in files if hp2audio.is_audio(p)]
    if (music and len(music) == len(files) and not folders
            and (page == "Music" or any(not p.lower().endswith(".wav") for p in music))):
        # music files are new Jukebox tracks: on the Music page any of them, elsewhere any but WAVs (a WAV replaces
        # the selected effect or speech clip on the Sounds page)
        t = po["Music"]
        app.show_page("Music")
        if t.kind != "Music":
            return say("no JUKEBOXM.JBC in this game")
        with answering(paths=music):
            return t.add_track()
    wavs = [p for p in paths if p.lower().endswith(".wav")]
    if wavs or (folders and any(f.lower().endswith(".wav") for d in folders for _, _, fs in os.walk(d) for f in fs)):
        tree = bool(folders) and any(os.path.isdir(os.path.join(folders[0], s)) for s in ("Effects", "Music", "Speech"))
        page = "Music" if page == "Music" and folders and not tree else "Sounds"
        t = po[page]
        app.show_page(page)
        if folders:
            with answering(directory=folders[0]):
                return t.import_tree() if tree else t.import_folder()
        if len(wavs) == 1:
            if len([i for i in t.tree.selection() if not i.startswith("b")]) != 1:
                return say("select the sound to replace first, then drop the WAV")
            with answering(path=wavs[0]):
                return t.replace()
        return say("drop one WAV for the selected sound, or a folder of WAVs named as exported")
    if any(first.lower().endswith(e) for e in VIDEO):
        t = po["Movies"]
        app.show_page("Movies")
        if not t.tree.selection():
            return say("select the movie to replace first, then drop the video")
        with answering(path=first):
            return t.replace()
    if exts == {".json"}:
        app.show_page("Car physics")
        with answering(path=first):
            return po["Car physics"].import_json()
    if exts <= {".tsv", ".txt"} and exts:
        app.show_page("Texts")
        with answering(path=first):
            return po["Texts"].import_tsv()
    say(("can't import %s here: drop an OBJ, PNGs, WAVs (or a folder of them), music files, a video, a physics JSON, a texts "
         "TSV or a mod package") % os.path.basename(first))
