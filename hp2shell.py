"""The window's frame (since 0.16): a side menu with the sections (it folds to a strip of their icons), a head that
says where you are with the section's pages as tabs and a filter for the page, and a status line with the log under
it. The pages are the old tabs: each still calls nb.add(frame, text=...), and Pages takes it as a page of that name."""

import os
import tkinter as tk
from tkinter import ttk
from hp2i18n import tr

ICONS = "Segoe MDL2 Assets"         # Windows' own icon font (Windows 10 and 11)

# (section, its icon in ICONS, [(page, its tab's name)])
SECTIONS = (("Cars", "", (("Cars", "All cars"), ("Garage", "Garage"), ("Textures", "Textures"),
                                 ("Car physics", "Physics"))),
            ("Tracks", "", (("Tracks", "Tracks"),)),
            ("Models", "", (("Models", "Models"),)),
            ("Texts & menus", "", (("Texts", "Texts"), ("Menu screens", "Menu screens"))),
            ("Sound & movies", "", (("Music", "Music"), ("Sounds", "Sounds"), ("Movies", "Movies"))),
            ("Tools", "", (("Underground car", "Underground car"), ("Car stats", "Car stats"),
                                 ("Disc image", "Disc image"), ("All files", "All files"))),
            ("Changes & mods", "\ue81c", (("Changes", "Changes"), ("Mod packages", "Mod packages"))))
GROUPS = tuple((s, tuple(p for p, _ in pages)) for s, _, pages in SECTIONS)
ORDER = [name for _, names in GROUPS for name in names]
GROUP_OF = {name: g for g, names in GROUPS for name in names}
TAB_NAME = {p: t for _, _, pages in SECTIONS for p, t in pages}


class Pages(ttk.Frame):
    """Where the pages are. add(frame, text) is the notebook's call the tabs make; show(name) shows one page."""

    def __init__(self, master, on_show=None):
        super().__init__(master)
        self.pages = {}
        self.current = None
        self.on_show = on_show

    def add(self, child, text):
        self.pages[text] = child

    def show(self, name):
        if name not in self.pages or name == self.current:
            return
        if self.current:
            self.pages[self.current].pack_forget()
        self.current = name
        self.pages[name].pack(fill="both", expand=True)
        if self.on_show:
            self.on_show(name)


class Tip:
    """A little window with a name beside a widget while the mouse is over it (the folded menu's icons)."""

    def __init__(self, widget, text, when=lambda: True):
        self.widget, self.text, self.when, self.win = widget, text, when, None
        widget.bind("<Enter>", self.show, add="+")
        widget.bind("<Leave>", self.hide, add="+")

    def show(self, e=None):
        if self.win or not self.when():
            return
        w = self.widget
        self.win = tk.Toplevel(w)
        self.win.wm_overrideredirect(True)
        self.win.wm_geometry("+%d+%d" % (w.winfo_rootx() + w.winfo_width() + 6, w.winfo_rooty() + 4))
        ttk.Label(self.win, text=self.text, style="Tip.TLabel").pack()

    def hide(self, e=None):
        if self.win:
            self.win.destroy()
            self.win = None


class NavRow(ttk.Frame):
    """One section in the side menu: an accent bar when chosen, its icon and its name (the icon alone when folded)."""

    def __init__(self, master, name, icon, pick, folded):
        super().__init__(master, style="Nav.TFrame")
        self.name, self.on, self.hover, self.folded = name, False, False, folded
        self.bar = ttk.Frame(self, width=3, style="NavBar.TFrame")
        self.bar.pack(side="left", fill="y")
        self.icon = ttk.Label(self, text=icon, style="NavIcon.TLabel")
        self.icon.pack(side="left")
        self.badge = ttk.Label(self, text="", style="NavBadge.TLabel")
        self.label = ttk.Label(self, text=name, style="Nav.TLabel")
        self.label.pack(side="left", fill="x", expand=True)
        for w in (self, self.bar, self.icon, self.label, self.badge):
            w.bind("<Button-1>", lambda e: pick(name))
            w.bind("<Enter>", lambda e: self.set(hover=True), add="+")
            w.bind("<Leave>", lambda e: self.set(hover=False), add="+")
        self.tip = Tip(self.icon, name, when=lambda: self.folded())

    def fold(self, folded):
        if folded:
            self.label.pack_forget()
        else:
            self.label.pack(side="left", fill="x", expand=True)
        self.show_badge()

    def show_badge(self):
        """A count in the accent (edits not written yet) on the icon's corner, so the name keeps its room and the folded
        strip shows it too."""
        if self.badge.cget("text"):
            self.badge.place(in_=self.icon, relx=1.0, x=2, y=0, anchor="ne")
            self.badge.lift()
        else:
            self.badge.place_forget()

    def set(self, on=None, hover=None):
        if on is not None:
            self.on = on
        if hover is not None:
            self.hover = hover
        state = "On" if self.on else ("Hover" if self.hover else "")
        self.configure(style="Nav%s.TFrame" % state)
        self.bar.configure(style="NavBar%s.TFrame" % state)
        self.icon.configure(style="NavIcon%s.TLabel" % state)
        self.label.configure(style="Nav%s.TLabel" % state)


class Sidebar(ttk.Frame):
    """The sections, the game and the window's buttons. Folded (the button on top, or Ctrl+B): a strip of the
    sections' icons, their names under the mouse. Open, its right edge drags to make it wider or narrower. The name
    and the version are in the window's title, not here."""

    WIDE, NARROW = 212, 50
    MIN_WIDE, MAX_WIDE = 206, 420     # the narrowest that still shows Change… and Reload whole

    def __init__(self, app, pick, folded=False, on_fold=None, width=None, on_resize=None):
        self.wide = max(self.MIN_WIDE, min(self.MAX_WIDE, int(width or self.WIDE)))
        super().__init__(app, style="Side.TFrame", padding=(6, 8, 6, 10), width=self.wide)
        self.pack_propagate(False)
        self.folded, self.on_fold, self.on_resize = folded, on_fold, on_resize
        top = ttk.Frame(self, style="Side.TFrame")
        top.pack(fill="x", pady=(0, 10))
        self.menu = ttk.Label(top, text="", style="SideIcon.TLabel", cursor="hand2")
        self.menu.pack(side="left")
        self.menu.bind("<Button-1>", lambda e: self.fold(not self.folded))
        Tip(self.menu, "Collapse menu (Ctrl+B)", when=lambda: not self.folded)
        Tip(self.menu, "Expand menu (Ctrl+B)", when=lambda: self.folded)
        # the edge to drag: a strip over the column's right padding
        self.grip = ttk.Frame(self, style="Side.TFrame", width=5, cursor="sb_h_double_arrow")
        self.grip.bind("<B1-Motion>", self._drag)
        self.grip.bind("<ButtonRelease-1>", self._dropped)
        self.game_path = ""
        self.rows = {}
        for section, icon, _ in SECTIONS:
            r = NavRow(self, section, icon, pick, lambda: self.folded)
            r.pack(fill="x", pady=1)
            self.rows[section] = r
        # the game, and the window's own buttons
        self.foot = ttk.Frame(self, style="Side.TFrame")
        ttk.Separator(self.foot).pack(fill="x", pady=(0, 8))
        ttk.Label(self.foot, text="Game", style="SideMuted.TLabel").pack(anchor="w", padx=4)
        self.game = ttk.Label(self.foot, text="", style="Side.TLabel")
        self.game.pack(anchor="w", padx=4, pady=(0, 6))
        self.buttons = ttk.Frame(self.foot, style="Side.TFrame")
        self.buttons.pack(fill="x")
        self.buttons2 = ttk.Frame(self.foot, style="Side.TFrame")
        self.buttons2.pack(fill="x", pady=(4, 0))
        self.fold(folded, tell=False)

    def fold(self, folded, tell=True):
        self.folded = folded
        self.configure(width=self.NARROW if folded else self.wide)
        if folded:
            self.foot.pack_forget()
            self.grip.place_forget()
        else:
            self.foot.pack(side="bottom", fill="x", padx=4)
            self.grip.place(relx=1.0, x=-5, y=0, relheight=1.0, width=5)
            self.grip.lift()
        for r in self.rows.values():
            r.fold(folded)
        if tell and self.on_fold:
            self.on_fold(folded)

    def _drag(self, e):
        w = max(self.MIN_WIDE, min(self.MAX_WIDE, e.x_root - self.winfo_rootx()))
        if w != self.wide:
            self.wide = w
            self.configure(width=w)
            self.set_game(self.game_path)

    def _dropped(self, e):
        if self.on_resize:
            self.on_resize(self.wide)

    def choose(self, section):
        for n, r in self.rows.items():
            r.set(on=n == section)

    def set_badge(self, section, text):
        r = self.rows.get(section)
        if r is not None and str(r.badge.cget("text")) != (text or ""):
            r.badge.configure(text=text or "")
            r.show_badge()

    def set_game(self, path):
        """The game folder, cut from the left to the width of the menu."""
        import tkinter.font as tkfont
        self.game_path = path
        s = path or "(none)"
        try:
            font = tkfont.nametofont(ttk.Style().lookup("Side.TLabel", "font") or "TkDefaultFont")
        except tk.TclError:
            font = tkfont.Font(font=ttk.Style().lookup("Side.TLabel", "font") or "TkDefaultFont")
        room = self.wide - 32
        if font.measure(s) > room:
            while len(s) > 2 and font.measure("…" + s) > room:
                s = s[1:]
            s = "…" + s
        self.game.configure(text=s)


class Tabs(ttk.Frame):
    """A section's pages as tabs: the chosen one with an accent line under it, a count beside a page's name."""

    def __init__(self, master, pick):
        super().__init__(master, style="TabBar.TFrame")
        self.pick, self.tabs, self.counts, self.current = pick, {}, {}, None
        self.section = None

    def set(self, section, current):
        if section != self.section:
            for w in self.winfo_children():
                w.destroy()
            self.tabs = {}
            for page, name in next(p for s, _, p in SECTIONS if s == section):
                f = ttk.Frame(self, style="TabBar.TFrame")
                f.pack(side="left")
                row = ttk.Frame(f, style="TabBar.TFrame")
                row.pack()
                label = ttk.Label(row, text=name, style="Tab.TLabel")
                label.pack(side="left")
                count = ttk.Label(row, text=self.counts.get(page, ""), style="TabCount.TLabel")
                count.pack(side="left")
                line = ttk.Frame(f, height=2, style="TabLine.TFrame")
                line.pack(fill="x")
                parts = (f, row, label, count, line)
                for w in parts:
                    w.bind("<Button-1>", lambda e, p=page: self.pick(p))
                    w.bind("<Enter>", lambda e, p=page: self.paint(p, True), add="+")
                    w.bind("<Leave>", lambda e, p=page: self.paint(p, False), add="+")
                self.tabs[page] = parts
            self.section = section
        self.current = current
        for p in self.tabs:
            self.paint(p, False)

    def paint(self, page, hover):
        if page not in self.tabs:
            return
        state = "On" if page == self.current else ("Hover" if hover else "")
        _, _, label, count, line = self.tabs[page]
        label.configure(style="Tab%s.TLabel" % state)
        count.configure(style="TabCount%s.TLabel" % state)
        line.configure(style="TabLine%s.TFrame" % state)

    def set_count(self, page, n):
        self.counts[page] = "" if n is None else str(n)
        if page in self.tabs:
            self.tabs[page][3].configure(text=self.counts[page])


# ---- the pages' common parts ---------------------------------------------------------------------------------------

SIDE_WIDTH = 252        # the right-hand column of every page, at 100%
CHANGED = "  ●"         # a list's mark for what differs from the original
LEGEND = "● changed"


class Side(ttk.Frame):
    """A page's right-hand column, as the Cars page has it: a fixed width, groups under CAPS heads, buttons as wide as
    the column, muted notes, and Restore original at the bottom in red."""

    def __init__(self, master, scale=1.0, before=None):
        self.w = round(SIDE_WIDTH * scale)
        super().__init__(master, width=self.w, padding=(14, 0, 0, 0))
        kw = {"before": before} if before is not None else {}
        self.pack(side="right", fill="y", **kw)
        self.pack_propagate(False)
        self.first = True

    def head(self, text):
        ttk.Label(self, text=text, style="Head.TLabel").pack(anchor="w", pady=(0 if self.first else 14, 4))
        self.first = False

    def button(self, text, command, accent=False):
        b = ttk.Button(self, text=text, command=command, style="Accent.TButton" if accent else "TButton")
        b.pack(fill="x", pady=2)
        self.first = False
        return b

    def save_buttons(self, save, discard):
        """Save to game in the accent, Discard changes under it."""
        self.head("CHANGES")
        self.button("Save to game", save, accent=True)
        self.button("Discard changes", discard)

    def note(self, text, **pack):
        l = ttk.Label(self, text=text, style="Muted.TLabel", wraplength=self.w - 22, justify="left")
        l.pack(anchor="w", pady=pack.pop("pady", (6, 0)), **pack)
        self.first = False
        return l

    def restore(self, command, text="Restore original"):
        b = ttk.Button(self, text=text, style="Danger.TButton", command=command)
        b.pack(side="bottom", fill="x")
        return b


def name_list(master, width=22, legend=LEGEND):
    """A page's list of names, as the Cars page has it: a scrollbar beside it and the legend of its mark under it."""
    box = ttk.Frame(master)
    box.pack(side="left", fill="y")
    lf = ttk.Frame(box)
    lf.pack(fill="both", expand=True)
    lb = tk.Listbox(lf, width=width, exportselection=False, activestyle="none")
    sb = ttk.Scrollbar(lf, command=lb.yview)
    lb.configure(yscrollcommand=sb.set)
    lb.pack(side="left", fill="both", expand=True)
    sb.pack(side="left", fill="y")
    if legend:
        ttk.Label(box, text=legend, style="Muted.TLabel").pack(anchor="w", pady=(4, 0))
    return box, lb


def paint_marks(lb, p):
    """The marked rows of a list in the warning colour, the others plain."""
    if not p:
        return
    for i in range(lb.size()):
        lb.itemconfigure(i, foreground=p["warnfg"] if lb.get(i).endswith("●") else p["fg"])


def autowrap(label, pad=4):
    """A label that wraps its text to its own width (pack it with fill="x")."""
    label.bind("<Configure>", lambda e: label.configure(wraplength=max(80, e.width - pad)))
    return label


def fit_headings(w):
    """Every table's columns at least as wide as their headings: a narrow window then squeezes the text columns, never
    a heading (the headings are 8 pt bold capitals, 6 px padding on each side)."""
    import tkinter.font as tkfont
    font = tkfont.Font(family="Segoe UI", size=8, weight="bold")
    for c in w.winfo_children():
        if c.winfo_class() == "Treeview":
            cols = c.cget("columns")
            grown = 0
            for col in ("#0",) + (tuple(cols) if cols else ()):
                text = c.heading(col, "text")
                if text:
                    need = font.measure(text) + 16
                    c.column(col, minwidth=need)
                    if int(c.column(col, "width")) < need:
                        if col != "#0":
                            grown += need - int(c.column(col, "width"))
                        c.column(col, width=need)
            if grown:       # the table asks for no more room than before: the first column gives it
                w0, m0 = int(c.column("#0", "width")), int(c.column("#0", "minwidth"))
                c.column("#0", width=max(m0, w0 - grown))
        fit_headings(c)


def field_label(master, text):
    """The name of a field beside it: muted, no colon."""
    return ttk.Label(master, text=text, style="Muted.TLabel")


class Head(ttk.Frame):
    """Where you are (the section, the item, a mark) with the page's filter, and the section's pages as tabs under it."""

    def __init__(self, master, on_filter, pick, on_search=None):
        super().__init__(master, padding=(16, 10, 16, 0))
        top = ttk.Frame(self)
        top.pack(fill="x")
        if on_search:
            ttk.Button(top, text="\ue721  Search", style="Search.TButton", command=on_search).pack(
                side="right", padx=(16, 0))
        self.group = ttk.Label(top, text="", style="Title.TLabel")
        self.group.pack(side="left")
        self.item = ttk.Label(top, text="", style="Title.TLabel")
        self.item.pack(side="left")
        self.chip = ttk.Label(top, text="")
        self.chip.pack(side="left", padx=10)
        self.keys = ttk.Label(top, text="Ctrl+F", style="Muted.TLabel")
        self.keys.pack(side="right", padx=(6, 0))
        self.filter = tk.StringVar()
        self.entry = ttk.Entry(top, textvariable=self.filter, width=30)
        self.entry.pack(side="right")
        self.flabel = ttk.Label(top, text="Filter", style="Muted.TLabel")
        self.flabel.pack(side="right", padx=(0, 6))
        self.entry.bind("<KeyRelease>", lambda e: on_filter(self.filter.get()))
        self.entry.bind("<Escape>", lambda e: (self.filter.set(""), on_filter("")))
        self.tabs = Tabs(self, pick)
        self.tabs.pack(fill="x", pady=(6, 0))
        self.page = None

    def where(self, group, page, item="", chip=None):
        """chip: (text, "warn" or "ok") or None."""
        self.group.configure(text=group)
        self.item.configure(text=("  ·  " + item) if item else "")
        self.tabs.set(group, page)
        self.page = page
        if chip:
            self.chip.configure(text=chip[0], style="ChipWarn.TLabel" if chip[1] == "warn" else "ChipOk.TLabel")
        else:
            self.chip.configure(text="", style="TLabel")

    def set_count(self, page, n):
        self.tabs.set_count(page, n)

    def can_filter(self, yes):
        """A page with nothing to filter has no filter field."""
        if not yes:
            self.filter.set("")
        self.entry.configure(state="normal" if yes else "disabled")
        for w in (self.keys, self.entry, self.flabel):
            w.pack_forget()
        if yes:
            self.keys.pack(side="right", padx=(6, 0))
            self.entry.pack(side="right")
            self.flabel.pack(side="right", padx=(0, 6))


class StatusBar(ttk.Frame):
    """The last line of the log with a light (ready, working, an error), and the log under a button. While a job runs,
    its name, how long it has run and a bar that moves (or fills, for a job that says how far it is) show at the right."""

    def __init__(self, master, toggle):
        super().__init__(master, style="Side.TFrame", padding=(14, 4, 10, 4))
        self.dot = tk.Canvas(self, width=10, height=10, highlightthickness=0, borderwidth=0)
        self.dot._keep_bg = True
        self.dot.pack(side="left", padx=(0, 8))
        self.text = ttk.Label(self, text="", style="SideMuted.TLabel")
        self.text.pack(side="left", fill="x", expand=True)
        self.text.bind("<Button-1>", lambda e: toggle())
        self.button = ttk.Button(self, text="Log ▴", style="Side.TButton", command=toggle)
        self.button.pack(side="right")
        self.bar = ttk.Progressbar(self, length=180, mode="indeterminate")
        self.task = ttk.Label(self, text="", style="SideMuted.TLabel")
        self.state, self.palette = "ok", None
        self.job, self.t0, self.done_of, self.shown_secs = None, 0.0, None, -1

    def start(self, what):
        """A job begins: its name and a moving bar."""
        import time
        self.job, self.t0, self.done_of, self.shown_secs = what, time.monotonic(), None, -1
        self.bar.configure(mode="indeterminate", value=0)
        self.bar.start(12)
        self.bar.pack(side="right", padx=(10, 10), after=self.button)
        self.task.pack(side="right", after=self.bar)
        self.tick()

    def progress(self, k, n):
        """How far the job is: k of n done; the bar fills."""
        if self.job is None or n <= 0:
            return
        if str(self.bar["mode"]) != "determinate":
            self.bar.stop()
            self.bar.configure(mode="determinate")
        self.bar.configure(maximum=n, value=min(k, n))
        self.done_of = (k, n)
        self.shown_secs = -1
        self.tick()

    def tick(self):
        """The job's line: its name, k of n when it said, and its seconds."""
        if self.job is None:
            return
        import time
        secs = int(time.monotonic() - self.t0)
        if secs == self.shown_secs:
            return
        self.shown_secs = secs
        job = tr(self.job)
        name = job if len(job) < 48 else job[:47] + "…"
        part = tr(" · %d of %d") % self.done_of if self.done_of else ""
        self.task.configure(text=tr("%s%s · %d s") % (name, part, secs))

    def finish(self):
        """The job is over: the bar and its line go."""
        self.job = None
        self.bar.stop()
        self.bar.pack_forget()
        self.task.pack_forget()

    def paint(self, p):
        self.palette = p
        self.dot.configure(background=p["side"])
        self.light(self.state)

    def light(self, state):
        self.state = state
        if not self.palette:
            return
        self.dot.delete("all")
        self.dot.create_oval(1, 1, 9, 9, fill=self.palette[{"ok": "ok", "busy": "busy", "error": "err"}[state]],
                             outline="")

    def say(self, line):
        line = line.strip()
        if line:
            self.text.configure(text=line if len(line) < 160 else line[:157] + "…")


def _blend(a, b, t):
    """#rrggbb a moved t of the way to b."""
    ca, cb = [int(a[i:i + 2], 16) for i in (1, 3, 5)], [int(b[i:i + 2], 16) for i in (1, 3, 5)]
    return "#%02x%02x%02x" % tuple(int(x + (y - x) * t) for x, y in zip(ca, cb))


class Ps2Bar(ttk.Frame):
    """Settings > Limits PS2's strip over the status line, as a disc burner's capacity bar: per room the page fills
    (hp2limits.meters), its parts in a bar on a scale a little past the room, a yellow line at the tool's margin, a red
    one at the room, and how full it is in words. The mouse over a row lists its parts."""

    ROW = 18

    def __init__(self, master):
        super().__init__(master, style="Side.TFrame", padding=(14, 3, 10, 3))
        self.rows, self.meters, self.palette, self.tip = [], [], None, None

    def show(self, meters):
        """meters: [hp2limits.Meter] (none: the strip has nothing to say)."""
        self.meters = meters
        while len(self.rows) > len(meters):
            for w in self.rows.pop():
                w.destroy()
        for i, m in enumerate(meters):
            if i == len(self.rows):
                label = ttk.Label(self, style="SideMuted.TLabel", width=30, anchor="w")
                bar = tk.Canvas(self, height=self.ROW, highlightthickness=0, borderwidth=0)
                bar._keep_bg = True
                text = ttk.Label(self, style="SideMuted.TLabel", anchor="w")
                label.grid(row=i, column=0, sticky="w", pady=1)
                bar.grid(row=i, column=1, sticky="ew", padx=(6, 10), pady=1)
                text.grid(row=i, column=2, sticky="w", pady=1)
                for w in (label, bar, text):
                    w.bind("<Enter>", lambda e, k=i: self.show_tip(k), add="+")
                    w.bind("<Leave>", lambda e: self.hide_tip(), add="+")
                bar.bind("<Configure>", lambda e, k=i: self.draw(k))
                self.rows.append((label, bar, text))
            label, bar, text = self.rows[i]
            label.configure(text="PS2 · " + m.label if len(m.label) < 30 else "PS2 · " + m.label[:28] + "…")
            text.configure(text=m.text() + ("" if m.port else tr(" · PS2 only, the port takes more")))
            self.draw(i)
        self.columnconfigure(1, weight=1, minsize=240)

    def paint(self, p):
        self.palette = p
        for i in range(len(self.rows)):
            self.draw(i)

    def draw(self, i):
        if not self.palette or i >= len(self.meters):
            return
        p, m = self.palette, self.meters[i]
        c = self.rows[i][1]
        c.configure(background=p["side"])
        c.delete("all")
        w, h = max(c.winfo_width(), 40), self.ROW
        scale = max(m.room, m.used) * 1.08 or 1
        x_of = lambda n: 1 + (w - 2) * n / scale
        c.create_rectangle(0, 2, w - 1, h - 3, fill=p["field"], outline=p["border"])
        colour = {"ok": p["ok"], "warn": p["busy"], "over": p["err"]}[m.level()]
        x = 0
        for k, (_, n) in enumerate(m.parts):
            if n <= 0:
                continue
            x0, x1 = x_of(x), x_of(x + n)
            c.create_rectangle(x0, 3, max(x0 + 1, x1), h - 4, outline="",
                               fill=_blend(colour, p["field"], 0.3) if k % 2 else colour)
            if k:
                c.create_line(x0, 3, x0, h - 4, fill=p["side"])
            x += n
        if m.warn is not None:
            c.create_line(x_of(m.warn), 0, x_of(m.warn), h, fill=p["busy"], width=2)
        c.create_line(x_of(m.room), 0, x_of(m.room), h, fill=p["err"], width=2)

    def show_tip(self, i):
        self.hide_tip()
        if i >= len(self.meters):
            return
        m = self.meters[i]
        lines = ["%s: %s" % (m.label, m.text())]
        parts = [(name, n) for name, n in m.parts if n > 0]
        lines += ["   %s  %s" % (m.amount(n), name) for name, n in parts[:12]]
        if len(parts) > 12:
            lines.append(tr("   … and %d more") % (len(parts) - 12))
        if not m.port:
            lines.append(tr("PS2 only: the PC port lifts this limit."))
        self.tip = tk.Toplevel(self)
        self.tip.wm_overrideredirect(True)
        lab = ttk.Label(self.tip, text="\n".join(lines), style="Tip.TLabel", justify="left")
        lab.pack()
        self.tip.update_idletasks()
        bar = self.rows[i][1]
        self.tip.wm_geometry("+%d+%d" % (bar.winfo_rootx(), bar.winfo_rooty() - self.tip.winfo_reqheight() - 6))

    def hide_tip(self):
        if self.tip:
            self.tip.destroy()
            self.tip = None


def scrollable(parent, horizontal=False, height=None):
    """(outer, inner): a frame that scrolls (the wheel scrolls it while the mouse is over it)."""
    outer = ttk.Frame(parent)
    canvas = tk.Canvas(outer, highlightthickness=0, borderwidth=0, height=height or 10)
    inner = ttk.Frame(canvas)
    win = canvas.create_window(0, 0, window=inner, anchor="nw")
    sb = ttk.Scrollbar(outer, orient="horizontal" if horizontal else "vertical",
                       command=canvas.xview if horizontal else canvas.yview)
    if horizontal:
        canvas.configure(xscrollcommand=sb.set)
        sb.pack(side="bottom", fill="x")
    else:
        canvas.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
    canvas.pack(side="left", fill="both", expand=True)

    def sized(e=None):
        canvas.configure(scrollregion=canvas.bbox("all"))
        if horizontal:
            canvas.configure(height=inner.winfo_reqheight())
        else:
            canvas.itemconfigure(win, width=canvas.winfo_width())
    inner.bind("<Configure>", sized)
    canvas.bind("<Configure>", sized)

    def wheel(e):
        step = -1 if e.delta > 0 else 1
        (canvas.xview_scroll if horizontal else canvas.yview_scroll)(step * (3 if horizontal else 2), "units")
    outer.bind_all_wheel = wheel

    def enter(e):
        canvas.bind_all("<MouseWheel>", wheel)

    def leave(e):
        canvas.unbind_all("<MouseWheel>")
    outer.bind("<Enter>", enter)
    outer.bind("<Leave>", leave)
    outer.canvas = canvas
    return outer, inner


def thumb(rgba, w, h):
    """A PhotoImage of a picture fitted into w x h on grey (see-through parts show the grey)."""
    from PIL import Image, ImageTk
    img = Image.fromarray(rgba, "RGBA")
    img.thumbnail((w, h))
    bg = Image.new("RGBA", img.size, (128, 128, 128, 255))
    bg.alpha_composite(img)
    return ImageTk.PhotoImage(bg)


def changed(path):
    """The file differs from the disc's: the tool keeps <file>.orig the first time it changes one."""
    return os.path.exists(path + ".orig")
