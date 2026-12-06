"""The Settings window (since 0.16): the theme, the accent colour and the size of the whole window's text and rows,
the window's language (hp2i18n), the viewers' graphics (Basic, the tool's own light, or Advanced, the game's: hp2view,
hp2look) and whether the tool holds the game's files to the PS2's limits (hp2limits). The theme, the accent, the
graphics and the limits change at once; the size and the language take a restart (Tk lays the window out once)."""

import os
import subprocess
import sys
import tkinter as tk
from tkinter import messagebox, ttk

import hp2i18n as i18n
import hp2theme as theme
from hp2i18n import tr

SCALES = (1.0, 1.25, 1.5, 1.75)


def restart(app):
    """The program again with the same arguments, this one closed."""
    frozen = getattr(sys, "frozen", False)
    args = [sys.executable] + (sys.argv[1:] if frozen else [os.path.abspath(sys.argv[0])] + sys.argv[1:])
    subprocess.Popen(args, close_fds=True)
    app.destroy()


class SettingsWindow(tk.Toplevel):
    def __init__(self, app, save, icon=None):
        super().__init__(app)
        self.app, self.save = app, save
        self.title("Settings")
        self.transient(app)
        self.resizable(False, False)
        if icon:
            try:
                self.iconbitmap(icon)
            except tk.TclError:
                pass
        s = app.settings
        f = ttk.Frame(self, padding=18)
        f.pack(fill="both", expand=True)

        ttk.Label(f, text="THEME", style="Head.TLabel").pack(anchor="w")
        self.mode = tk.StringVar(value=app.theme.mode)
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(4, 14))
        for m in theme.MODES:
            ttk.Radiobutton(row, text=theme.LABELS[m], value=m, variable=self.mode, style="Toolbutton",
                            command=self.set_mode).pack(side="left", padx=(0, 2))

        ttk.Label(f, text="ACCENT COLOUR", style="Head.TLabel").pack(anchor="w")
        self.accent = tk.StringVar(value=app.theme.accent)
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(4, 14))
        self.swatches = {}
        for name, (colour, _, _) in theme.ACCENTS.items():
            cell = ttk.Frame(row)
            cell.pack(side="left", padx=(0, 10))
            c = tk.Canvas(cell, width=34, height=34, highlightthickness=0, borderwidth=0, cursor="hand2")
            c._keep_bg = True
            c.pack()
            c.bind("<Button-1>", lambda e, n=name: self.set_accent(n))
            ttk.Label(cell, text=name.capitalize(), style="Muted.TLabel").pack()
            self.swatches[name] = (c, colour)
        self.paint_swatches()

        ttk.Label(f, text="UI SCALE", style="Head.TLabel").pack(anchor="w")
        self.scale = tk.DoubleVar(value=float(s.get("ui_scale", 1.0)))
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(4, 4))
        for k in SCALES:
            ttk.Radiobutton(row, text="%d%%" % round(k * 100), value=k, variable=self.scale, style="Toolbutton",
                            command=self.set_scale).pack(side="left", padx=(0, 2))
        self.scale_note = ttk.Label(f, text="", style="Muted.TLabel")
        self.scale_note.pack(anchor="w", pady=(0, 4))

        # the window's language (hp2i18n): read when the window is built, so it takes a restart as the size does
        ttk.Label(f, text="LANGUAGE", style="Head.TLabel").pack(anchor="w", pady=(10, 0))
        self.lang = tk.StringVar(value=s.get("lang", "en"))
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(4, 4))
        for value, text in i18n.LANGS:
            ttk.Radiobutton(row, text=text, value=value, variable=self.lang, style="Toolbutton",
                            command=self.set_lang).pack(side="left", padx=(0, 2))
        self.lang_note = ttk.Label(f, text="", style="Muted.TLabel")
        self.lang_note.pack(anchor="w", pady=(0, 4))
        holder = ttk.Frame(f)           # the restart button shows here, above the sections after it
        holder.pack(anchor="w")
        self.restart_btn = ttk.Button(holder, text="Restart now", command=self.restart)
        self.set_scale(save=False)
        self.set_lang(save=False)

        # the viewers' graphics: Basic, the tool's own light; Advanced, the game's (hp2view, hp2look)
        ttk.Label(f, text="GRAPHICS", style="Head.TLabel").pack(anchor="w", pady=(14, 0))
        self.graphics = tk.StringVar(value=s.get("graphics", "basic"))
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(4, 4))
        for value, text in (("basic", "Basic"), ("advanced", "Advanced")):
            ttk.Radiobutton(row, text=text, value=value, variable=self.graphics, style="Toolbutton",
                            command=self.set_graphics).pack(side="left", padx=(0, 2))
        self.graphics_note = ttk.Label(f, text="", style="Muted.TLabel", wraplength=380, justify="left")
        self.graphics_note.pack(anchor="w")
        self.set_graphics(save=False)

        # the PS2's limits: on, the tool warns when the game's files pass them (hp2limits); off, it works for the port
        ttk.Label(f, text="LIMITS PS2", style="Head.TLabel").pack(anchor="w", pady=(14, 0))
        self.limits = tk.IntVar(value=1 if s.get("ps2_limits", True) else 0)
        row = ttk.Frame(f)
        row.pack(anchor="w", pady=(4, 4))
        for value, text in ((1, "On"), (0, "Off")):
            ttk.Radiobutton(row, text=text, value=value, variable=self.limits, style="Toolbutton",
                            command=self.set_limits).pack(side="left", padx=(0, 2))
        self.check_btn = ttk.Button(row, text="Check now", command=lambda: app.check_limits(everything=True))
        self.check_btn.pack(side="left", padx=(10, 0))
        self.limits_note = ttk.Label(f, text="", style="Muted.TLabel", wraplength=380, justify="left")
        self.limits_note.pack(anchor="w")
        widest = 0                      # the window keeps one width whichever note shows
        for value in (1, 0):
            self.limits.set(value)
            self.set_limits(save=False)
            widest = max(widest, self.limits_note.winfo_reqwidth())
        self.limits.set(1 if s.get("ps2_limits", True) else 0)
        ttk.Frame(f, width=widest, height=1).pack(anchor="w")
        self.set_limits(save=False)

        bottom = ttk.Frame(f)
        bottom.pack(fill="x", pady=(16, 0), side="bottom")
        ttk.Button(bottom, text="Close", command=self.destroy).pack(side="right")
        self.bind("<Escape>", lambda e: self.destroy())
        self.update_idletasks()
        self.geometry("+%d+%d" % (app.winfo_rootx() + 80, app.winfo_rooty() + 60))
        self.focus_set()

    def set_mode(self):
        self.app.theme.mode = self.mode.get()
        self.app.settings["theme"] = self.app.theme.mode
        self.save()
        if hasattr(self.app, "theme_text"):
            self.app.theme_text.set(self.app.theme.label())
        self.app.theme.apply()
        self.paint_swatches()

    def set_accent(self, name):
        self.accent.set(name)
        self.app.theme.accent = name
        self.app.settings["accent"] = name
        self.save()
        self.app.theme.apply()
        self.paint_swatches()

    def paint_swatches(self):
        p = self.app.theme.p
        for name, (c, colour) in self.swatches.items():
            c.configure(background=p["bg"])
            c.delete("all")
            on = name == self.accent.get()
            if on:
                c.create_oval(1, 1, 33, 33, outline=p["strong"], width=2)
            c.create_oval(6, 6, 28, 28, fill=colour, outline="")

    def set_scale(self, save=True):
        k = float(self.scale.get())
        now = float(getattr(self.app, "ui_scale", 1.0))
        if save:
            self.app.settings["ui_scale"] = k
            self.save()
        if abs(k - now) < 1e-6:
            self.scale_note.configure(text="This is the current scale.")
        else:
            self.scale_note.configure(text=tr("%d%% after a restart.") % round(k * 100))
        self.show_restart()

    def set_lang(self, save=True):
        lang = self.lang.get()
        if save:
            self.app.settings["lang"] = lang
            self.save()
        if lang == i18n.LANG:
            self.lang_note.configure(text="This is the current language.")
        else:
            self.lang_note.configure(text=tr("%s after a restart.") % dict(i18n.LANGS)[lang])
        self.show_restart()

    def show_restart(self):
        """Restart now while the size or the language chosen is not the window's."""
        if not hasattr(self, "lang_note"):
            return
        k = float(self.scale.get())
        now = float(getattr(self.app, "ui_scale", 1.0))
        if abs(k - now) < 1e-6 and self.lang.get() == i18n.LANG:
            self.restart_btn.pack_forget()
        else:
            self.restart_btn.pack(anchor="w", pady=(2, 0))

    def set_graphics(self, save=True):
        mode = self.graphics.get()
        self.graphics_note.configure(text=(
            "Previews draw as the game does: its lighting, materials and reflections." if mode == "advanced" else
            "Previews use simple lighting."))
        if save:
            import hp2view
            self.app.settings["graphics"] = mode
            self.save()
            hp2view.set_graphics(mode)
            hp2view.redraw_all(self.app)

    def set_limits(self, save=True):
        on = bool(self.limits.get())
        self.limits_note.configure(text=(
            "Warns when the game's files pass the PS2's memory: picture sizes, sound memory, the jukebox, the cars' "
            "memory in a race." if on else
            "For the PC port: no PS2 warnings. What passes the game's own limits is still refused."))
        self.check_btn.state(["!disabled"] if on else ["disabled"])
        if save:
            self.app.settings["ps2_limits"] = on
            self.save()
            if on:
                self.app.check_limits(everything=True)

    def restart(self):
        try:
            import hp2changes
            n = len(hp2changes.pending(self.app))
        except Exception:
            n = 0
        if n and not messagebox.askyesno(
                "Restart", tr("%d unsaved change%s will be lost. Restart anyway?") % (
                    n, "" if n == 1 else "s"), parent=self):
            return
        restart(self.app)


def show(app, save, icon=None):
    w = getattr(app, "_settings_win", None)
    if w is not None and w.winfo_exists():
        w.lift()
        w.focus_set()
        return w
    app._settings_win = SettingsWindow(app, save, icon)
    return app._settings_win
