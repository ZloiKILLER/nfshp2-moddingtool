"""Light and dark themes for the window. "System" follows Windows' own setting for apps (HKCU ...\\Themes\\Personalize,
AppsUseLightTheme); the button in the side menu goes System -> Light -> Dark -> System, and the choice is kept in the
settings.

Both are ttk's clam theme coloured from one palette (the window's look since 0.16: a side menu, pages, an amber accent).
The classic Tk widgets (lists, texts, the preview canvas) are coloured by hand, and Windows' title bar follows the theme
(DwmSetWindowAttribute 20). Windows opened later (viewers, Help, dialogs) take the theme when they first show. Widgets
that draw their own colours (the 3D views, the skin pictures' frames) register a callback with on_apply."""

import tkinter as tk
from tkinter import font as tkfont
from tkinter import ttk

MODES = ("system", "light", "dark")
LABELS = {"system": "◐ System", "light": "☀ Light", "dark": "☾ Dark"}

ACCENT = "#ffb020"
DARK = dict(bg="#1c1d21", side="#16171a", panel="#202226", field="#17181b", fg="#e6e7ea", strong="#ffffff",
            muted="#9a9ea6", border="#2c2e33", button="#26282d", active="#30333a", heading="#202226",
            select="#3a3f4b", selfg="#ffffff", accent=ACCENT, accentfg="#111111", accent2="#ffc24d", danger="#ff9b94",
            hover="#222429", navon="#2a2c32", warnbg="#3a2f17", warnfg="#ffcf70", okbg="#1f2a1f", okfg="#9be0a6",
            link="#7ab4ff", ok="#6ccf7f", busy=ACCENT, err="#ff6b5e", gl=(0.13, 0.14, 0.16, 1.0))
LIGHT = dict(bg="#f3f3f5", side="#e8e9ec", panel="#ffffff", field="#ffffff", fg="#1b1c1f", strong="#000000",
             muted="#5c6068", border="#d5d7dc", button="#ffffff", active="#eceef2", heading="#f6f7f9",
             select="#d6e4ff", selfg="#111111", accent=ACCENT, accentfg="#111111", accent2="#ffc24d", danger="#b3261e",
             hover="#dfe1e5", navon="#d6d8de", warnbg="#fff1cc", warnfg="#7a4b00", okbg="#dff3e2", okfg="#1d6b2c",
             link="#0b57d0", ok="#1e9e3a", busy="#c77700", err="#c42b1c", gl=(0.80, 0.82, 0.85, 1.0))
# the accent colours to choose from (Settings): (accent, its lighter hover, the light theme's busy light)
ACCENTS = {"amber": (ACCENT, "#ffc24d", "#c77700"), "blue": ("#4c9aff", "#7ab4ff", "#2f6fd0"),
           "green": ("#3ccf7a", "#6be29a", "#1e9e50"), "red": ("#ff6b5e", "#ff938a", "#c42b1c"),
           "purple": ("#b27cff", "#c9a2ff", "#7b45d6"), "teal": ("#2ec4c4", "#62d9d9", "#13898a")}
MUTED = {"#666", "#666666", "#555", "#555555", "#a9adb4", "#9a9ea6", "#5c6068"}
FONT = "Segoe UI"


def system_dark():
    try:
        import winreg
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") as k:
            return winreg.QueryValueEx(k, "AppsUseLightTheme")[0] == 0
    except (ImportError, OSError):
        return False


class Theme:
    def __init__(self, app, mode="system", accent="amber", scale=1.0):
        self.app = app
        self.mode = mode if mode in MODES else "system"
        self.accent = accent if accent in ACCENTS else "amber"
        self.scale = scale
        self.style = ttk.Style(app)
        self.dark = False
        self.p = LIGHT
        self.callbacks = []
        app.bind_class("Toplevel", "<Map>", self._on_map, add="+")
        app.bind("<Map>", self._on_map, add="+")
        try:
            tkfont.nametofont("TkDefaultFont").configure(family=FONT, size=9)
            tkfont.nametofont("TkTextFont").configure(family=FONT, size=9)
            tkfont.nametofont("TkHeadingFont").configure(family=FONT, size=9)
        except tk.TclError:
            pass

    # -- what is wanted
    def resolve(self):
        return system_dark() if self.mode == "system" else self.mode == "dark"

    def next_mode(self):
        self.mode = MODES[(MODES.index(self.mode) + 1) % len(MODES)]
        return self.mode

    def label(self):
        return LABELS[self.mode]

    @staticmethod
    def set_scaling(app, scale):
        """The whole window's text and rows at scale (1.25: 125%), before any widget is made: Tk's points per pixel."""
        base = app.winfo_fpixels("1i") / 72.0
        app.tk.call("tk", "scaling", base * scale)
        # the lists' columns are given in pixels: they grow with the text
        column = ttk.Treeview.column

        def scaled(self, col, option=None, **kw):
            for k in ("width", "minwidth"):
                if isinstance(kw.get(k), int):
                    kw[k] = int(round(kw[k] * scale))
            return column(self, col, option, **kw)
        ttk.Treeview.column = scaled

    def on_apply(self, fn):
        """fn(palette) now and at every change of theme."""
        self.callbacks.append(fn)
        fn(self.p)

    # -- applying it
    def apply(self):
        self.dark = self.resolve()
        p = self.p = dict(DARK if self.dark else LIGHT)
        a, a2, busy = ACCENTS[self.accent]
        p.update(accent=a, accent2=a2, busy=a if self.dark else busy)
        s = self.style
        s.theme_use("clam")
        s.configure(".", background=p["bg"], foreground=p["fg"], fieldbackground=p["field"], font=(FONT, 9),
                    bordercolor=p["border"], darkcolor=p["bg"], lightcolor=p["bg"], troughcolor=p["field"],
                    selectbackground=p["select"], selectforeground=p["selfg"], insertcolor=p["fg"],
                    focuscolor=p["accent"])
        s.map(".", foreground=[("disabled", p["muted"])])
        # frames and labels
        s.configure("TFrame", background=p["bg"])
        s.configure("Side.TFrame", background=p["side"])
        s.configure("TLabel", background=p["bg"], foreground=p["fg"])
        s.configure("Muted.TLabel", foreground=p["muted"])
        s.configure("Head.TLabel", foreground=p["muted"], font=(FONT, 8, "bold"))
        s.configure("Title.TLabel", foreground=p["strong"], font=(FONT + " Semibold", 13))
        s.configure("Big.TLabel", foreground=p["strong"], font=(FONT + " Semibold", 18))
        s.configure("Link.TLabel", foreground=p["link"])
        s.configure("ChipWarn.TLabel", background=p["warnbg"], foreground=p["warnfg"], padding=(7, 1), font=(FONT, 8))
        s.configure("ChipOk.TLabel", background=p["okbg"], foreground=p["okfg"], padding=(7, 1), font=(FONT, 8))
        s.configure("Side.TLabel", background=p["side"], foreground=p["fg"])
        s.configure("SideMuted.TLabel", background=p["side"], foreground=p["muted"])
        s.configure("SideHead.TLabel", background=p["side"], foreground=p["muted"], font=(FONT, 8, "bold"))
        s.configure("Brand.TLabel", background=p["side"], foreground=p["strong"], font=(FONT + " Semibold", 10))
        # the side menu's rows: plain, under the mouse, chosen
        for state, bg, fg in (("", p["side"], p["fg"]), ("Hover", p["hover"], p["strong"]), ("On", p["navon"], p["strong"])):
            s.configure("Nav%s.TFrame" % state, background=bg)
            s.configure("Nav%s.TLabel" % state, background=bg, foreground=fg, font=(FONT, 10), padding=(6, 5))
            s.configure("NavCount%s.TLabel" % state, background=bg, foreground=p["muted"], font=(FONT, 8),
                        padding=(4, 5))
        for state, bg, fg in (("", p["side"], p["muted"]), ("Hover", p["hover"], p["strong"]),
                              ("On", p["navon"], p["accent"])):
            s.configure("NavIcon%s.TLabel" % state, background=bg, foreground=fg, font=("Segoe MDL2 Assets", 13),
                        padding=(9, 6, 4, 6))
        s.configure("SideIcon.TLabel", background=p["side"], foreground=p["fg"], font=("Segoe MDL2 Assets", 13),
                    padding=(10, 6, 8, 6))
        s.configure("Tip.TLabel", background=p["panel"], foreground=p["strong"], font=(FONT, 9), padding=(8, 3),
                    relief="solid", borderwidth=1)
        s.configure("NavBadge.TLabel", background=p["accent"], foreground=p["accentfg"], font=(FONT, 7, "bold"),
                    padding=(3, 0))
        s.configure("NavBar.TFrame", background=p["side"])
        s.configure("NavBarHover.TFrame", background=p["hover"])
        s.configure("NavBarOn.TFrame", background=p["accent"])
        # cards (the garage's car strip and figures)
        for state, bg, bd in (("", p["panel"], p["border"]), ("On", p["navon"], p["accent"])):
            s.configure("Card%s.TFrame" % state, background=bg, bordercolor=bd, lightcolor=bd, darkcolor=bd,
                        relief="solid", borderwidth=1)
            s.configure("Card%s.TLabel" % state, background=bg, foreground=p["strong"], font=(FONT, 9, "bold"))
            s.configure("CardMuted%s.TLabel" % state, background=bg, foreground=p["muted"], font=(FONT, 8))
            s.configure("CardDot%s.TLabel" % state, background=bg, foreground=p["warnfg"], font=(FONT, 8))
        s.configure("TileVal.TLabel", background=p["panel"], foreground=p["strong"], font=(FONT + " Semibold", 15))
        s.configure("TileKey.TLabel", background=p["panel"], foreground=p["muted"], font=(FONT, 8))
        s.configure("TLabelframe", background=p["bg"], bordercolor=p["border"])
        s.configure("TLabelframe.Label", background=p["bg"], foreground=p["fg"])
        # buttons
        s.configure("TButton", background=p["button"], foreground=p["fg"], bordercolor=p["border"],
                    lightcolor=p["button"], darkcolor=p["button"], padding=(10, 4), focuscolor=p["button"])
        s.map("TButton", background=[("disabled", p["bg"]), ("pressed", p["select"]), ("active", p["active"])],
              lightcolor=[("active", p["active"])], darkcolor=[("active", p["active"])],
              foreground=[("disabled", p["muted"])])
        s.configure("Accent.TButton", background=p["accent"], foreground=p["accentfg"], bordercolor=p["accent"],
                    lightcolor=p["accent"], darkcolor=p["accent"], font=(FONT, 9, "bold"), focuscolor=p["accent"])
        s.map("Accent.TButton", background=[("disabled", p["button"]), ("pressed", p["accent2"]), ("active", p["accent2"])],
              bordercolor=[("disabled", p["border"])],
              lightcolor=[("disabled", p["button"]), ("active", p["accent2"])],
              darkcolor=[("disabled", p["button"]), ("active", p["accent2"])],
              foreground=[("disabled", p["muted"])])
        s.configure("Danger.TButton", foreground=p["danger"])
        s.configure("Side.TButton", background=p["side"], lightcolor=p["side"], darkcolor=p["side"], padding=(8, 3),
                    focuscolor=p["side"])
        s.configure("SideGlyph.TButton", background=p["side"], lightcolor=p["side"], darkcolor=p["side"],
                    padding=(4, 4), focuscolor=p["side"], font=("Segoe MDL2 Assets", 11))
        s.map("SideGlyph.TButton", background=[("pressed", p["select"]), ("active", p["hover"])],
              lightcolor=[("active", p["hover"])], darkcolor=[("active", p["hover"])])
        s.map("Side.TButton", background=[("pressed", p["select"]), ("active", p["hover"])],
              lightcolor=[("active", p["hover"])], darkcolor=[("active", p["hover"])])
        s.configure("Toolbutton", background=p["button"], foreground=p["fg"], bordercolor=p["border"],
                    lightcolor=p["button"], darkcolor=p["button"], padding=(9, 2), anchor="center")
        s.map("Toolbutton", background=[("selected", p["accent"]), ("active", p["active"])],
              foreground=[("selected", p["accentfg"]), ("disabled", p["muted"])],
              lightcolor=[("selected", p["accent"])], darkcolor=[("selected", p["accent"])])
        s.configure("TCheckbutton", background=p["bg"], foreground=p["fg"], indicatorbackground=p["field"],
                    indicatorforeground=p["accentfg"])
        s.configure("TRadiobutton", background=p["bg"], foreground=p["fg"], indicatorbackground=p["field"],
                    indicatorforeground=p["accentfg"])
        s.map("TCheckbutton", background=[("active", p["bg"])], indicatorbackground=[("selected", p["accent"])])
        s.map("TRadiobutton", background=[("active", p["bg"])], indicatorbackground=[("selected", p["accent"])])
        # fields
        s.configure("TEntry", fieldbackground=p["field"], foreground=p["fg"], insertcolor=p["fg"],
                    bordercolor=p["border"], lightcolor=p["field"], darkcolor=p["field"], padding=(5, 3))
        s.map("TEntry", bordercolor=[("focus", p["accent"])], lightcolor=[("focus", p["accent"])],
              fieldbackground=[("disabled", p["bg"])])
        s.configure("Changed.TEntry", bordercolor=p["accent"], lightcolor=p["accent"], darkcolor=p["accent"])
        s.configure("TCombobox", fieldbackground=p["field"], background=p["button"], foreground=p["fg"],
                    arrowcolor=p["fg"], bordercolor=p["border"], lightcolor=p["field"], darkcolor=p["field"],
                    padding=(5, 2))
        s.map("TCombobox", fieldbackground=[("readonly", p["field"])], foreground=[("readonly", p["fg"])],
              selectbackground=[("readonly", p["field"])], selectforeground=[("readonly", p["fg"])],
              bordercolor=[("focus", p["accent"])])
        s.configure("TSpinbox", fieldbackground=p["field"], foreground=p["fg"], arrowcolor=p["fg"],
                    background=p["button"])
        # notebooks, lists, scrollbars
        s.configure("TNotebook", background=p["bg"], bordercolor=p["border"], lightcolor=p["bg"], darkcolor=p["bg"],
                    tabmargins=(0, 0, 0, 0))
        s.configure("TNotebook.Tab", background=p["bg"], foreground=p["muted"], padding=(12, 6), bordercolor=p["bg"],
                    lightcolor=p["bg"], darkcolor=p["bg"])
        s.map("TNotebook.Tab", background=[("selected", p["panel"])], foreground=[("selected", p["strong"])],
              bordercolor=[("selected", p["accent"])], lightcolor=[("selected", p["accent"])])
        s.configure("Treeview", background=p["field"], fieldbackground=p["field"], foreground=p["fg"], rowheight=int(round(22 * self.scale)),
                    bordercolor=p["border"], lightcolor=p["field"], darkcolor=p["field"])
        s.map("Treeview", background=[("selected", p["select"])], foreground=[("selected", p["selfg"])])
        s.configure("Treeview.Heading", background=p["heading"], foreground=p["muted"], bordercolor=p["border"],
                    lightcolor=p["heading"], darkcolor=p["heading"], relief="flat", padding=(6, 4), font=(FONT, 8, "bold"))
        s.map("Treeview.Heading", background=[("active", p["active"])])
        s.configure("TScrollbar", background=p["button"], troughcolor=p["bg"], arrowcolor=p["muted"],
                    bordercolor=p["bg"], lightcolor=p["button"], darkcolor=p["button"], arrowsize=11, gripcount=0)
        s.map("TScrollbar", background=[("active", p["active"])])
        s.configure("TPanedwindow", background=p["bg"])
        s.configure("Sash", sashthickness=6, background=p["bg"], lightcolor=p["bg"], darkcolor=p["bg"],
                    bordercolor=p["bg"], gripcount=0)
        s.configure("TSeparator", background=p["border"])
        s.configure("Horizontal.TProgressbar", background=p["accent"], troughcolor=p["field"], bordercolor=p["border"],
                    lightcolor=p["accent"], darkcolor=p["accent"])
        s.configure("TMenubutton", background=p["button"], foreground=p["fg"], bordercolor=p["border"],
                    lightcolor=p["button"], darkcolor=p["button"], arrowcolor=p["fg"], padding=(8, 2))
        s.map("TMenubutton", background=[("active", p["active"]), ("pressed", p["select"])])
        # a section's tabs (the head's second row): plain, under the mouse, chosen (an accent line under it)
        s.configure("TabBar.TFrame", background=p["bg"])
        for state, fg, line in (("", p["muted"], p["bg"]), ("Hover", p["strong"], p["border"]),
                                ("On", p["strong"], p["accent"])):
            s.configure("Tab%s.TLabel" % state, background=p["bg"], foreground=fg, font=(FONT, 10), padding=(10, 6, 10, 5))
            s.configure("TabCount%s.TLabel" % state, background=p["bg"], foreground=p["muted"], font=(FONT, 8),
                        padding=(0, 6, 10, 5))
            s.configure("TabLine%s.TFrame" % state, background=line)
        # the track viewer's views: a frame (the accent round the one the keys go to) and a head
        s.configure("Pane.TFrame", background=p["border"])
        s.configure("PaneOn.TFrame", background=p["accent"])
        s.configure("PaneHead.TFrame", background=p["panel"])
        s.configure("PaneHead.TLabel", background=p["panel"], foreground=p["muted"], font=(FONT, 8))
        s.configure("PaneNum.TLabel", background=p["panel"], foreground=p["strong"], font=(FONT, 9, "bold"))
        s.configure("PaneHead.TMenubutton", background=p["panel"], lightcolor=p["panel"], darkcolor=p["panel"],
                    bordercolor=p["panel"], font=(FONT + " Semibold", 9), padding=(4, 1))
        s.configure("Small.Toolbutton", padding=(6, 0), font=(FONT, 8))
        s.configure("Search.TButton", background=p["field"], foreground=p["muted"], bordercolor=p["border"],
                    lightcolor=p["field"], darkcolor=p["field"], padding=(10, 3), font=(FONT, 9))
        s.map("Search.TButton", background=[("active", p["active"])], foreground=[("active", p["strong"])])
        s.configure("Legend.TLabel", background=p["bg"], foreground=p["fg"], font=(FONT, 8))
        for k, v in (("background", p["panel"]), ("foreground", p["fg"]), ("activeBackground", p["select"]),
                     ("activeForeground", p["selfg"]), ("selectColor", p["accent"]), ("relief", "flat")):
            self.app.option_add("*Menu.%s" % k, v)
        self.app.option_add("*TCombobox*Listbox.background", p["field"])
        self.app.option_add("*TCombobox*Listbox.foreground", p["fg"])
        self.app.option_add("*TCombobox*Listbox.selectBackground", p["select"])
        self.app.option_add("*TCombobox*Listbox.selectForeground", p["selfg"])
        self.app.configure(background=p["bg"])
        for w in self.app.winfo_children():
            self._paint(w, p)
        self._paint(self.app, p)
        for top in self._toplevels():
            self._title_bar(top)
        for fn in self.callbacks:
            try:
                fn(p)
            except tk.TclError:
                pass

    def _toplevels(self):
        out = [self.app]
        stack = list(self.app.winfo_children())
        while stack:
            w = stack.pop()
            if isinstance(w, tk.Toplevel):
                out.append(w)
            stack.extend(w.winfo_children())
        return out

    def _on_map(self, e):
        w = e.widget
        if isinstance(w, (tk.Toplevel, tk.Tk)) and getattr(w, "_themed", None) != self.dark:
            w._themed = self.dark
            p = self.p
            if isinstance(w, tk.Toplevel):
                try:
                    w.configure(background=p["bg"])
                except tk.TclError:
                    pass
                for c in w.winfo_children():
                    self._paint(c, p)
            self._title_bar(w)

    def _paint(self, w, p):
        """The classic Tk widgets by hand; ttk labels with a muted colour get the theme's muted one."""
        try:
            cls = w.winfo_class()
            if cls in ("Listbox",):
                w.configure(background=p["field"], foreground=p["fg"], selectbackground=p["select"],
                            selectforeground=p["selfg"], highlightbackground=p["border"],
                            highlightcolor=p["accent"], relief="flat", borderwidth=0, highlightthickness=1,
                            activestyle="none")
                # rows coloured by their meaning (a changed car) keep the meaning in this theme's colour
                for i in range(w.size()):
                    if w.itemcget(i, "foreground"):
                        w.itemconfigure(i, foreground=p["warnfg"])
            elif cls == "Text":
                w.configure(background=p["field"], foreground=p["fg"], insertbackground=p["fg"],
                            selectbackground=p["select"], selectforeground=p["selfg"],
                            highlightbackground=p["border"], relief="flat", borderwidth=0)
            elif cls == "Canvas":
                if not getattr(w, "_keep_bg", False):
                    w.configure(highlightbackground=p["bg"], background=p["bg"])
            elif cls == "Label":
                if str(w.cget("background")) not in ("black", "#000000"):
                    w.configure(background=p["bg"], foreground=p["fg"])
            elif cls in ("Frame", "Toplevel"):
                w.configure(background=p["bg"])
            elif cls == "TLabel":
                fg = str(w.cget("foreground"))
                if fg in MUTED:
                    w.configure(foreground=p["muted"])
        except tk.TclError:
            pass
        for c in w.winfo_children():
            self._paint(c, p)

    def _title_bar(self, w):
        """Windows' dark (or light) title bar for a window (Windows 10 1809 and later)."""
        try:
            import ctypes
            w.update_idletasks()
            hwnd = ctypes.windll.user32.GetParent(w.winfo_id())
            value = ctypes.c_int(1 if self.dark else 0)
            for attr in (20, 19):           # DWMWA_USE_IMMERSIVE_DARK_MODE, and its number before 20H1
                if ctypes.windll.dwmapi.DwmSetWindowAttribute(hwnd, attr, ctypes.byref(value),
                                                             ctypes.sizeof(value)) == 0:
                    break
            # the frame is drawn again only when the window changes: nudge it
            ctypes.windll.user32.SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0004 | 0x0020)
        except Exception:       # an older Windows draws its own title bar
            pass
