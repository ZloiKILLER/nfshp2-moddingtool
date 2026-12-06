"""The mod manager's other tabs: tracks, car physics, texts, menu screens, sound and movies. Each takes the App (hp2assets_gui)
for its game folder, its log and its jobs."""

import os
import struct
import tempfile
import tkinter as tk
from tkinter import filedialog, messagebox, simpledialog, ttk

import hp2assets as cli
import hp2shell as shell
from hp2i18n import tr


def _tree(parent, columns, widths, height=20, show_tree=True):
    f = ttk.Frame(parent)
    t = ttk.Treeview(f, columns=[c for c, _ in columns], height=height, selectmode="extended",
                     show="tree headings" if show_tree else "headings")
    for (c, title), w in zip(columns, widths[1:]):
        t.heading(c, text=tr(title).upper())
        t.column(c, width=w, anchor="w")
    if show_tree:
        t.column("#0", width=widths[0])
    sb = ttk.Scrollbar(f, command=t.yview)
    t.configure(yscrollcommand=sb.set)
    t.pack(side="left", fill="both", expand=True)
    sb.pack(side="right", fill="y")
    return f, t


def _ask_dir(app, title):
    d = filedialog.askdirectory(title=title, initialdir=app.settings.get("out"))
    if d:
        app.settings["out"] = d
        app.save()
    return d


# ---- tracks -------------------------------------------------------------------------------------------------------------

class TracksTab:
    def __init__(self, app, nb):
        self.app = app
        self.paths = {}
        f = ttk.Frame(nb)
        nb.add(f, text="Tracks")
        _, self.list = shell.name_list(f)
        self.list.bind("<<ListboxSelect>>", lambda e: self.pick())
        side = shell.Side(f, getattr(app, "ui_scale", 1.0))
        side.restore(self.restore)
        side.head("VIEW")
        side.button("Open track viewer", self.view)
        side.head("MODELS")
        side.button("Import OBJ…", self.import_obj, accent=True)
        side.button("Export OBJ…", lambda: self.export(False))
        side.button("Export OBJ (mesh only)…", lambda: self.export(True))
        side.note("Import rebuilds the models the OBJ contains and updates their culling boxes. Collision, AI "
                  "routes and cameras are not changed: cars still drive on the old ground, so move the road only "
                  "a little.")
        mid = ttk.Frame(f, padding=(16, 0, 0, 0))
        mid.pack(side="left", fill="both", expand=True)
        self.title = ttk.Label(mid, text="", style="Title.TLabel")
        self.title.pack(anchor="w")
        self.sub = ttk.Label(mid, text="Select a track", style="Muted.TLabel")
        self.sub.pack(anchor="w", pady=(0, 14))
        ttk.Label(mid, text="HOW A TRACK IS MADE", style="Head.TLabel").pack(anchor="w", pady=(0, 4))
        shell.autowrap(ttk.Label(mid, style="Muted.TLabel", justify="left", text=(
            "A track is TRACKS\\TRACKB<nn>.BUN: ten lists of models (the same format as the cars) placed by scenery "
            "sections. Its textures are in TEX<nn>TRACK.tex and TEX<nn>LOCATION.tex: edit them on the Textures "
            "page.\n\nExport OBJ saves <TRACK>.obj, each model in its own space (the road and the ground in world "
            "space): this is the file to edit and import back. It also saves <TRACK>_world.obj, the whole track "
            "assembled, for reference. A model used in several places changes everywhere.\n\nOpen track viewer "
            "shows the track in four views with its collision, AI lanes, starting grids and replay cameras.")
                  )).pack(fill="x", anchor="w")
        app.theme.on_apply(lambda p: shell.paint_marks(self.list, p))

    def clear(self):
        """Nothing shown: the folder chosen is not a game."""
        self.list.delete(0, "end")
        self.paths = {}
        self.pick()

    def load(self):
        import hp2track as trk
        self.list.delete(0, "end")
        self.paths = {}
        for name, p in trk.track_files(self.app.data()):
            self.paths[name] = p
            self.list.insert("end", name + (shell.CHANGED if os.path.exists(p + ".orig") else ""))
        shell.paint_marks(self.list, self.app.theme.p)
        if self.list.size() and not self.list.curselection():
            self.list.selection_set(0)
        self.pick()

    def pick(self):
        t = self.track()
        p = self.paths.get(t)
        if not t or not p:
            self.title.configure(text="")
            self.sub.configure(text="Select a track")
        else:
            changed = os.path.exists(p + ".orig")
            self.title.configure(text=t)
            self.sub.configure(text=tr("%s · %.1f MB · %s") % (os.path.relpath(p, self.app.data()).replace("\\", "/"),
                                                            os.path.getsize(p) / 1048576.0,
                                                            tr("changed" if changed else "original")))
        if hasattr(self.app, "update_head"):
            self.app.update_head()

    def track(self):
        s = self.list.curselection()
        return self.list.get(s[0]).split()[0] if s else None

    def view(self):
        import hp2tabs2
        t = self.track()
        if not t:
            return self.app.say("select a track first")
        hp2tabs2.view_track(self.app, t)

    def export(self, bare):
        t = self.track()
        if not t:
            return self.app.say("select a track first")
        out = _ask_dir(self.app, tr("Export %s to") % t)
        if out:
            data = self.app.data()
            self.app.run("export %s" % t, lambda: cli.export_track(data, t, out, bare))

    def import_obj(self):
        t = self.track()
        if not t:
            return self.app.say("select a track first")
        obj = filedialog.askopenfilename(title=tr("OBJ for %s") % t, filetypes=[("Wavefront OBJ", "*.obj")],
                                         initialdir=self.app.settings.get("out"))
        if not obj:
            return
        data = self.app.data()

        def ask(res):
            if not res:
                return
            path, old, new = res
            if messagebox.askyesno("Import", tr("Save the rebuilt %s to the game?\nThe original file is kept as .orig.") % t):
                self.app.run("write %s" % t, lambda: cli.replace_file(path, new), lambda _: self.load())
        self.app.run("check %s" % os.path.basename(obj), lambda: cli.rebuild_track(data, t, obj), ask)

    def restore(self):
        import hp2track as trk
        t = self.track()
        if t and messagebox.askyesno("Restore", tr("Restore the original %s?") % t):
            p = dict(trk.track_files(self.app.data()))[t]
            self.app.run("restore %s" % t, lambda: cli.restore_file(p), lambda _: self.load())


# ---- physics ------------------------------------------------------------------------------------------------------------

class PhysicsTab:
    def __init__(self, app, nb):
        import hp2physics as ph
        self.ph = ph
        self.app = app
        self.pending = {}           # car -> {field: value}
        self.buf = b""
        self.records, self.disc_records = {}, {}
        f = ttk.Frame(nb)
        nb.add(f, text="Car physics")
        _, self.list = shell.name_list(f)
        self.list.bind("<<ListboxSelect>>", lambda e: self.show())
        side = shell.Side(f, getattr(app, "ui_scale", 1.0))
        side.restore(self.restore, "Restore original…")
        side.save_buttons(self.write, self.discard)
        side.head("ALL CAR TYPES")
        side.button("Export all as JSON…", self.export)
        side.button("Import JSON…", self.import_json)
        side.note("HP versions (…HP) have their own records. Changing the mass or the size recalculates the inertia. "
                  "The menu specs (0-60, top speed, BHP) are texts: edit them on the Texts page.", pady=(14, 0))
        mid = ttk.Frame(f, padding=(16, 0, 0, 0))
        mid.pack(side="left", fill="both", expand=True)
        top = ttk.Frame(mid)
        top.pack(fill="x")
        shell.field_label(top, "Compare with").pack(side="left", padx=(0, 6))
        self.other = ttk.Combobox(top, state="readonly", width=20)
        self.other.pack(side="left")
        self.other.bind("<<ComboboxSelected>>", lambda e: self.show())
        ttk.Label(top, text="Double-click a value to edit it.", style="Muted.TLabel").pack(side="right")
        self.curve = tk.Canvas(mid, height=170, highlightthickness=0, borderwidth=0)
        self.curve._keep_bg = True
        self.curve.pack(side="bottom", fill="x", pady=(8, 0))
        self.curve.bind("<Configure>", lambda e: self.draw_curve())
        tf, self.tree = _tree(mid, [("value", "value"), ("other", "compared"), ("disc", "original"), ("note", "note")],
                              [210, 90, 100, 90, 230], 18)
        self.tree.heading("#0", text="FIELD")
        tf.pack(fill="both", expand=True, pady=(6, 0))
        self.tree.bind("<Double-1>", self.edit)
        self.p = None
        app.theme.on_apply(self.paint)

    def path(self):
        return os.path.join(self.app.data(), "GLOBAL", "GLOBALB.BUN")

    def clear(self):
        self.pending = {}
        self.buf = self.disc = b""
        self.records, self.disc_records = {}, {}
        self.list.delete(0, "end")
        self.other["values"] = []
        self.other.set("")
        self.show()
        self.draw_curve()

    def load(self):
        self.buf = open(self.path(), "rb").read()
        orig = self.path() + ".orig"
        self.disc = open(orig, "rb").read() if os.path.exists(orig) else self.buf
        self.records = {r.name: r for r in self.ph.records(self.buf)}
        self.disc_records = {r.name: r for r in self.ph.records(self.disc)}
        self.load_marks()
        self.other["values"] = [tr("(none)")] + list(self.records)
        if self.other.get() not in self.records:
            self.other.set(tr("(none)"))

    def paint(self, p):
        self.p = p
        self.curve.configure(background=p["field"])
        self.tree.tag_configure("differs", foreground=p["warnfg"])
        shell.paint_marks(self.list, p)
        self.draw_curve()

    def values(self, car):
        """A car type's figures with this page's edits not written yet."""
        if car not in self.records:
            return None
        vals = self.ph.read_values(self.records[car].raw)
        vals.update(self.pending.get(car, {}))
        return vals

    def draw_curve(self):
        """Torque against engine speed, the chosen car's and the compared one's on the same axes; the disc's curve
        dotted when it was changed."""
        c, p = self.curve, self.p
        c.delete("all")
        if p is None or not self.records:
            return
        car, other = self.car(), self.other.get()
        lines = []
        if car:
            v = self.values(car)
            if v:
                lines.append((car, v, p["accent"], ()))
            d = self.ph.read_values(self.disc_records[car].raw) if car in self.disc_records else None
            if d and any(abs(float(d[k]) - float(v[k])) > 1e-6 for k in d if k.startswith("Torque") or k.endswith("RPM")):
                lines.append((tr("%s (original)") % car, d, p["muted"], (2, 3)))
        if other in self.records and other != car:
            lines.append((other, self.values(other), p["link"], ()))
        w, h = max(200, c.winfo_width()), max(80, c.winfo_height())
        L, R, T, B = 46, 14, 26, 26
        if not lines:
            c.create_text(12, 12, anchor="nw", text="Select a car type to see its torque curve", fill=p["muted"],
                          font=("Segoe UI", 9))
            return
        lo = min(float(v["IdleRPM"]) for _, v, _, _ in lines)
        hi = max(float(v["MaxRPM"]) for _, v, _, _ in lines)
        top = max(max(float(v["Torque%d" % k]) for k in range(9)) for _, v, _, _ in lines) or 1.0
        hi = max(hi, lo + 1)

        def X(rpm):
            return L + (w - L - R) * (rpm - lo) / (hi - lo)

        def Y(q):
            return h - B - (h - B - T) * q / (top * 1.08)
        for k in range(5):
            q = top * 1.08 * k / 4
            c.create_line(L, Y(q), w - R, Y(q), fill=p["border"])
            c.create_text(L - 6, Y(q), text="%.2f" % q, anchor="e", fill=p["muted"], font=("Segoe UI", 7))
        step = 1000 if hi - lo > 3000 else 500
        r = (int(lo) // step + 1) * step
        while r < hi:
            c.create_line(X(r), T, X(r), h - B, fill=p["border"])
            c.create_text(X(r), h - B + 10, text="%d" % r, fill=p["muted"], font=("Segoe UI", 7))
            r += step
        c.create_text(w - R, h - 4, text="rpm", anchor="se", fill=p["muted"], font=("Segoe UI", 7))
        lx = L + 8
        for name, v, colour, dash in lines:
            a, b = float(v["IdleRPM"]), float(v["MaxRPM"])
            pts = []
            for k in range(9):
                pts += [X(a + (b - a) * k / 8), Y(float(v["Torque%d" % k]))]
            c.create_line(*pts, fill=colour, width=2, dash=dash, smooth=True)
            for k in range(9):
                x, y = pts[2 * k], pts[2 * k + 1]
                c.create_oval(x - 2, y - 2, x + 2, y + 2, fill=colour, outline="")
            red = float(v["RedLineRPM"])
            if lo <= red <= hi and not dash:
                c.create_line(X(red), T, X(red), h - B, fill=colour, dash=(4, 3))
            t = c.create_text(lx + 16, 4, anchor="nw", text=name, fill=p["fg"], font=("Segoe UI", 8))
            c.create_line(lx, 11, lx + 12, 11, fill=colour, width=2, dash=dash)
            lx = c.bbox(t)[2] + 16
        c.create_text(w - R, 4, anchor="ne", text="torque from idle to max rpm · dashed line: red line",
                      fill=p["muted"], font=("Segoe UI", 7))

    def car(self):
        s = self.list.curselection()
        return self.list.get(s[0]).split()[0] if s else None

    def show(self):
        car = self.car()
        self.tree.delete(*self.tree.get_children())
        if not car:
            return
        vals = self.values(car)
        disc = self.ph.read_values(self.disc_records[car].raw) if car in self.disc_records else vals
        other = self.other.get()
        ov = self.values(other) if other in self.records and other != car else None
        self.tree["displaycolumns"] = ("value", "other", "disc", "note") if ov else ("value", "disc", "note")
        self.tree.heading("other", text=(other if ov else tr("compared")).upper())
        differ = 0
        for g in self.ph.GROUPS:
            gid = self.tree.insert("", "end", text=g, open=True)
            for off, fmt, name, gg, note in self.ph.FIELDS:
                if gg == g:
                    v = vals[name]
                    mark = "" if abs(float(v) - float(disc[name])) < 1e-6 else " ●"
                    tags = ()
                    if ov is not None and abs(float(v) - float(ov[name])) > 1e-6:
                        tags = ("differs",)
                        differ += 1
                    self.tree.insert(gid, "end", iid=name, text=name, tags=tags,
                                     values=("%g%s" % (v, mark), "%g" % ov[name] if ov else "", "%g" % disc[name], note))
        if ov is not None:
            self.app.say("%s and %s differ in %d values (highlighted)" % (car, other, differ))
        self.draw_curve()

    def edit(self, e):
        car = self.car()
        item = self.tree.focus()
        if not car or item not in self.ph.BY_NAME:
            return
        cur = self.tree.item(item, "values")[0].split()[0]
        v = simpledialog.askstring(car, "%s (%s):" % (item, tr(self.ph.BY_NAME[item][4] or "number")), initialvalue=cur,
                                   parent=self.tree)
        if v is None:
            return
        try:
            num = int(v) if self.ph.BY_NAME[item][1] in "ib" else float(v)
        except ValueError:
            return self.app.say("%s: not a number" % v)
        self.pending.setdefault(car, {})[item] = num
        self.show()
        self.load_marks()

    def load_marks(self):
        sel = self.list.curselection()
        self.list.delete(0, "end")
        for n, r in self.records.items():
            d = self.disc_records.get(n)
            changed = n in self.pending or d is None or d.raw != r.raw
            self.list.insert("end", n + (shell.CHANGED if changed else ""))
        if sel:
            self.list.selection_set(sel[0])
        shell.paint_marks(self.list, self.app.theme.p)

    def write(self):
        if not self.pending:
            return self.app.say("nothing to save")
        try:
            new, lines = self.ph.apply(self.buf, self.pending)
        except ValueError as e:
            return self.app.say("error: %s" % e)
        for l in lines:
            self.app.say(l)
        cli.replace_file(self.path(), new)
        self.app.say("saved %s (original kept as GLOBALB.BUN.orig)" % self.path())
        self.pending = {}
        self.load()
        self.show()

    def discard(self):
        self.pending = {}
        self.load_marks()
        self.show()

    def export(self):
        p = filedialog.asksaveasfilename(title="Car physics", defaultextension=".json", initialfile="physics.json",
                                         filetypes=[("JSON", "*.json")], initialdir=self.app.settings.get("out"))
        if p:
            n = self.ph.export_json(self.buf, p)
            self.app.say("%d car types -> %s" % (n, p))

    def import_json(self):
        import json
        p = filedialog.askopenfilename(title="Car physics", filetypes=[("JSON", "*.json")],
                                       initialdir=self.app.settings.get("out"))
        if not p:
            return
        try:
            data = json.load(open(p, encoding="utf-8"))
        except ValueError as e:
            return self.app.say("%s: %s" % (p, e))
        for car, groups in data.items():
            flat = {}
            for k, v in groups.items():
                flat.update(v if isinstance(v, dict) else {k: v})
            if car in self.records:
                vals = self.ph.read_values(self.records[car].raw)
                diff = {k: v for k, v in flat.items() if k in vals and abs(float(v) - float(vals[k])) > 1e-6}
                if diff:
                    self.pending.setdefault(car, {}).update(diff)
        self.app.say("%s: %d car types changed; press Save to game to apply" % (p, len(self.pending)))
        self.load_marks()
        self.show()

    def restore(self):
        if messagebox.askyesno("Restore", ("Restore the original GLOBALB.BUN?\n"
                                           "\n"
                                           "It also holds menu textures and screens: their changes are undone too.")):
            cli.restore_file(self.path())
            self.pending = {}
            self.load()
            self.show()


# ---- texts --------------------------------------------------------------------------------------------------------------

class TextsTab:
    def __init__(self, app, nb):
        import hp2text as tx
        self.tx = tx
        self.app = app
        self.files = {}
        self.pending = {}           # (lang, id) -> text
        f = ttk.Frame(nb)
        nb.add(f, text="Texts")
        self.filter = tk.StringVar()     # the head's filter writes it
        side = shell.Side(f, getattr(app, "ui_scale", 1.0))
        side.restore(self.restore)
        side.save_buttons(self.write, self.discard)
        side.head("TABLE")
        side.button("Export table…", self.export)
        side.button("Import table…", self.import_tsv)
        side.note("The table is tab-separated UTF-8 for Excel, LibreOffice or any text editor. Only characters in the "
                  "game's fonts can be shown.")
        main = ttk.Frame(f, padding=(0, 0, 0, 0))
        main.pack(side="left", fill="both", expand=True)
        row = ttk.Frame(main)
        row.pack(fill="x")
        self.with_port = tk.BooleanVar(value=True)
        ttk.Checkbutton(row, text="Include the port's texts (data/lang)", variable=self.with_port,
                        command=self.fill).pack(side="left")
        cols = [(l, l.title()) for l in tx.TABLES]
        tf, self.tree = _tree(main, cols, [80] + [130] * 6, 24)
        self.tree.heading("#0", text="ID")
        tf.pack(fill="both", expand=True, pady=(6, 0))
        self.tree.bind("<Double-1>", self.edit)
        ttk.Label(main, style="Muted.TLabel", text="Double-click a line to edit it. @ is a line break, \\x80.. are pad "
                  "buttons, %s and %d are filled in by the game.").pack(anchor="w", pady=(6, 0))
    def clear(self):
        self.files, self.port, self.pending = {}, {}, {}
        self.tree.delete(*self.tree.get_children())

    def load(self):
        self.files = self.tx.load_all(self.app.data(), self.tx.TABLES)
        self.port = self.tx.port_texts(self.app.data())
        self.fill()

    def port_text(self, lang, i):
        if not self.with_port.get():
            return None
        return getattr(self, "port", {}).get(lang, ({}, {}))[0].get(i)

    def text(self, lang, i):
        if (lang, i) in self.pending:
            return self.pending[(lang, i)]
        p = self.port_text(lang, i)
        if p is not None:
            return p
        lf = self.files.get(lang)
        return self.tx.to_text(lf.texts.get(i, b""), lf.cyrillic) if lf else ""

    def fill(self):
        self.tree.delete(*self.tree.get_children())
        if not self.files:
            return
        flt = self.filter.get().lower()
        first = next(iter(self.files.values()))
        n = 0
        for i in sorted(first.texts):
            row = [self.text(l, i) for l in self.tx.TABLES]
            if flt and flt not in str(i) and not any(flt in r.lower() for r in row):
                continue
            mark = " ●" if any((l, i) in self.pending for l in self.tx.TABLES) else ""
            if any(self.port_text(l, i) is not None for l in self.tx.TABLES):
                mark += tr(" port")
            self.tree.insert("", "end", iid=str(i), text="%d%s" % (i, mark), values=row)
            n += 1
            if n >= 3000:
                break
        if self.with_port.get():
            # the port's own strings: its menus, in English and the translations of data/lang
            own = {}
            for lang, (_, strings) in getattr(self, "port", {}).items():
                for en, t in strings.items():
                    own.setdefault(en, {})[lang] = t
            for k, (en, tr) in enumerate(sorted(own.items())):
                row = [tr.get(l, en if l == "ENGLISH" else "") for l in self.tx.TABLES]
                if flt and not any(flt in r.lower() for r in row):
                    continue
                self.tree.insert("", "end", iid="p:%d" % k, text="port", values=row)

    def edit(self, e):
        item = self.tree.focus()
        if not item:
            return
        if item.startswith("p:"):
            return self.app.say("the port's own strings are in data/lang/<LANGUAGE>.txt (nfshp2-port-win, tools/recomp/make_lang.py)")
        i = int(item)
        d = tk.Toplevel(self.tree)
        d.title(tr("Text %d") % i)
        d.transient(self.tree.winfo_toplevel())
        vars_ = {}
        for r, l in enumerate(self.tx.TABLES):
            ttk.Label(d, text=l.title()).grid(row=r, column=0, sticky="w", padx=6, pady=2)
            v = tk.StringVar(value=self.text(l, i))
            ttk.Entry(d, textvariable=v, width=90).grid(row=r, column=1, padx=6, pady=2)
            vars_[l] = v

        def ok():
            for l, v in vars_.items():
                s = v.get()
                try:
                    self.tx.from_text(s, bool(self.files.get(l) and self.files[l].cyrillic))
                except ValueError as ex:
                    messagebox.showerror("Text", str(ex), parent=d)
                    return
                if s != self.text(l, i):
                    self.pending[(l, i)] = s
            d.destroy()
            self.fill()
            if self.tree.exists(item):
                self.tree.see(item)
        b = ttk.Frame(d)
        b.grid(row=len(self.tx.TABLES), column=0, columnspan=2, pady=6)
        ttk.Button(b, text="OK", command=ok).pack(side="left", padx=4)
        ttk.Button(b, text="Cancel", command=d.destroy).pack(side="left")

    def write(self):
        if not self.pending:
            return self.app.say("nothing to save")
        table = {}
        for (l, i), s in self.pending.items():
            table.setdefault(l, {})[i] = s
        changed, lines = self.tx.apply(self.files, table)
        for l in lines:
            self.app.say(l)
        for lang in changed:
            p = self.tx.lang_path(self.app.data(), lang)
            cli.replace_file(p, self.files[lang].build())
            self.app.say("saved %s" % p)
        self.pending = {}
        self.load()

    def discard(self):
        self.pending = {}
        self.fill()

    def export(self):
        p = filedialog.asksaveasfilename(title="Texts", defaultextension=".tsv", initialfile="texts.tsv",
                                         filetypes=[("Tab-separated", "*.tsv *.txt")],
                                         initialdir=self.app.settings.get("out"))
        if p:
            n = self.tx.export_tsv(self.app.data(), p)
            self.app.say("%d texts in %d languages -> %s" % (n, len(self.files), p))

    def import_tsv(self):
        p = filedialog.askopenfilename(title="Texts", filetypes=[("Tab-separated", "*.tsv *.txt")],
                                       initialdir=self.app.settings.get("out"))
        if not p:
            return
        try:
            table = self.tx.read_tsv(p)
        except (ValueError, IndexError) as e:
            return self.app.say("%s: %s" % (p, e))
        n = 0
        for l, texts in table.items():
            for i, s in texts.items():
                if l in self.files and i in self.files[l].texts and s != self.text(l, i):
                    self.pending[(l, i)] = s
                    n += 1
        self.app.say("%s: %d texts changed; press Save to game to apply" % (p, n))
        self.fill()

    def restore(self):
        if messagebox.askyesno("Restore", "Restore the original texts in all languages?"):
            for lang in self.tx.TABLES:
                p = self.tx.lang_path(self.app.data(), lang)
                if os.path.exists(p + ".orig"):
                    cli.restore_file(p)
            self.pending = {}
            self.load()


# ---- menu screens -------------------------------------------------------------------------------------------------------

class ScreensTab:
    def __init__(self, app, nb):
        import hp2screens as sc
        self.sc = sc
        self.app = app
        self.lib = None
        self.bufs = {}
        self.dirty = set()
        self.screen = None
        self.img = None
        self.scale = 1.0
        self.drag = None
        f = ttk.Frame(nb)
        nb.add(f, text="Menu screens")
        left = ttk.Frame(f, width=round(236 * getattr(app, "ui_scale", 1.0)))
        left.pack(side="left", fill="y")
        left.pack_propagate(False)
        ttk.Label(left, text="FILE", style="Head.TLabel").pack(anchor="w", pady=(0, 4))
        self.file = ttk.Combobox(left, values=list(sc.FILES), state="readonly")
        self.file.pack(fill="x")
        self.file.bind("<<ComboboxSelected>>", lambda e: self.fill_screens())
        self.source = tk.StringVar(value="files")
        ttk.Radiobutton(left, text="Game files", variable=self.source, value="files",
                        command=self.fill_screens).pack(anchor="w", pady=(6, 0))
        ttk.Radiobutton(left, text="Port layout (read-only)", variable=self.source, value="port",
                        command=self.fill_screens).pack(anchor="w")
        ttk.Button(left, text="Capture port menus…", command=self.capture).pack(fill="x", pady=(4, 2))
        ttk.Button(left, text="Open capture…", command=self.open_dump).pack(fill="x", pady=2)
        ttk.Label(left, text="SCREENS", style="Head.TLabel").pack(anchor="w", pady=(14, 4))
        sf = ttk.Frame(left)
        sf.pack(fill="x")
        self.screens = tk.Listbox(sf, height=12, exportselection=False, activestyle="none")
        ssb = ttk.Scrollbar(sf, command=self.screens.yview)
        self.screens.configure(yscrollcommand=ssb.set)
        self.screens.pack(side="left", fill="both", expand=True)
        ssb.pack(side="left", fill="y")
        self.screens.bind("<<ListboxSelect>>", lambda e: self.show_screen())
        ttk.Label(left, text="OBJECTS", style="Head.TLabel").pack(anchor="w", pady=(14, 4))
        of, self.objs = _tree(left, [("kind", "kind")], [150, 60], 14)
        self.objs.heading("#0", text="OBJECT")
        of.pack(fill="both", expand=True)
        self.objs.bind("<<TreeviewSelect>>", lambda e: self.pick())

        side = shell.Side(f, getattr(app, "ui_scale", 1.0))
        side.restore(self.restore)
        side.head("OBJECT")
        grid = ttk.Frame(side)
        grid.pack(fill="x")
        grid.columnconfigure((0, 1), weight=1, uniform="f")
        self.fields = {}
        r = 0
        for pair in ((("x", "X"), ("y", "Y")), (("scale_x", "Scale X"), ("scale_y", "Scale Y")),
                     (("layer", "Layer (0–28)"), ("visible", "Visible (0/1)")), (("colour", "Colour (RGBA hex)"),),
                     (("text", "Text"),), (("text_id", "Text ID (0 = literal text)"),), (("texture", "Texture"),)):
            for c, (key, label) in enumerate(pair):
                span = 2 if len(pair) == 1 else 1
                pad = (0, 4) if span == 1 and c == 0 else (0, 0)
                shell.field_label(grid, label).grid(row=r, column=c, columnspan=span, sticky="w", padx=pad)
                v = tk.StringVar()
                ttk.Entry(grid, textvariable=v).grid(row=r + 1, column=c, columnspan=span, sticky="ew", padx=pad,
                                                     pady=(0, 4))
                self.fields[key] = v
            r += 2
        side.button("Apply", self.apply_fields)
        side.save_buttons(self.write, self.load)
        side.head("PREVIEW")
        side.button("Save preview as PNG…", self.save_png)

        mid = ttk.Frame(f, padding=(16, 0, 0, 0))
        mid.pack(side="left", fill="both", expand=True)
        self.canvas = tk.Canvas(mid, width=640, height=480, bg="black", highlightthickness=0)
        self.canvas.pack(anchor="nw")
        self.canvas.bind("<ButtonPress-1>", self.press)
        self.canvas.bind("<B1-Motion>", self.motion)
        self.canvas.bind("<ButtonRelease-1>", self.release)
        self.show_hidden = tk.BooleanVar()
        ttk.Checkbutton(mid, text="Show hidden objects", variable=self.show_hidden,
                        command=self.redraw).pack(anchor="w", pady=(6, 0))
        shell.autowrap(ttk.Label(mid, style="Muted.TLabel", justify="left", text=(
            "Drag an object to move it. The preview shows what the data says; the game's code moves some objects "
            "(slides, the scrolling text, the car list) and fills in the texts it prints."))).pack(fill="x", anchor="w",
                                                                                                    pady=(4, 0))
    def clear(self):
        self.lib, self.bufs, self.dirty = None, {}, set()
        self.screen_list, self.screen, self.img = [], None, None
        self.screens.delete(0, "end")
        self.objs.delete(*self.objs.get_children())
        self.canvas.delete("all")
        for v in self.fields.values():
            v.set("")

    def load(self):
        data = self.app.data()
        self.lib = self.sc.Library(data)
        saved = self.app.settings.get("port_dump")
        if getattr(self, "dump", None) is None and saved and os.path.isfile(saved):
            try:
                self.dump = self.sc.read_dump(self.app.settings["port_dump"])
            except (OSError, ValueError):
                self.dump = None
        self.bufs = {}
        self.dirty = set()
        for rel in self.sc.FILES:
            p = os.path.join(data, rel)
            if os.path.isfile(p):
                self.bufs[rel] = bytearray(open(p, "rb").read())
        if not self.file.get():
            self.file.set(self.sc.FILES[0])
        self.fill_screens()

    def port_mode(self):
        return self.source.get() == "port"

    def fill_screens(self):
        rel = self.file.get()
        self.screen_list = self.sc.read_screens(rel, self.bufs[rel]) if rel in self.bufs else []
        if self.port_mode():
            dump = getattr(self, "dump", None) or {}
            if not dump:
                self.app.say("no capture of the port menus yet: use Capture port menus or Open capture")
            files = self.screen_list
            self.screen_list = dump.get(rel, [])
            self.sc.mark_port_objects(self.screen_list, files)
        self.screens.delete(0, "end")
        for s in self.screen_list:
            self.screens.insert("end", "%s (%d)" % (s.name, len(s.objects)))
        self.screen = None
        self.objs.delete(*self.objs.get_children())
        self.canvas.delete("all")
        if hasattr(self.app, "update_head"):
            self.app.update_head()

    def show_screen(self):
        sel = self.screens.curselection()
        if not sel:
            return
        self.screen = self.screen_list[sel[0]]
        self.objs.delete(*self.objs.get_children())
        for k, o in enumerate(self.screen.objects):
            mark = getattr(o, "port", "")
            self.objs.insert("", "end", iid=str(k), text=(o.name or "NONAME") + (tr(" [port: %s]") % mark if mark else ""),
                             values=tr("text" if o.is_text else "picture") + ("" if o.visible else tr(" (hidden)")))
        self.redraw()

    def current(self):
        sel = self.objs.selection()
        return self.screen.objects[int(sel[0])] if sel and self.screen else None

    def redraw(self):
        if not self.screen:
            return
        from PIL import ImageTk
        img = self.sc.render(self.screen, self.lib, self.scale, hidden=self.show_hidden.get())
        self.img = ImageTk.PhotoImage(img)
        self.canvas.delete("all")
        self.canvas.create_image(0, 0, image=self.img, anchor="nw")
        o = self.current()
        if o is not None:
            x0, y0, x1, y1 = self.sc.object_box(o, self.lib)
            self.canvas.create_rectangle(x0 * self.scale, y0 * self.scale, x1 * self.scale, y1 * self.scale,
                                         outline="#ffcc00", tags="sel")

    def pick(self):
        o = self.current()
        if o is None:
            return
        if self.port_mode():
            self.redraw()
            return
        f = self.fields
        f["x"].set("%g" % o.x)
        f["y"].set("%g" % o.y)
        f["scale_x"].set("%g" % o.scale_x)
        f["scale_y"].set("%g" % o.scale_y)
        f["layer"].set(str(o.layer))
        f["visible"].set(str(o.visible))
        if o.is_text:
            f["colour"].set("%08X" % self._rgba_word(o.colour))
            f["text"].set(o.inline.decode("latin-1"))
            f["text_id"].set(str(o.text_id))
            f["texture"].set("")
        else:
            f["colour"].set("%08X" % self._rgba_word(o.colours()[0]))
            f["text"].set("")
            f["text_id"].set("")
            f["texture"].set(self.lib.names.get(o.texture, "%08X" % o.texture))
        self.redraw()

    @staticmethod
    def _rgba_word(c):
        """The stored word (A<<24|B<<16|G<<8|R) shown as RRGGBBAA, and back (the same swap)."""
        return ((c & 255) << 24) | ((c >> 8 & 255) << 16) | ((c >> 16 & 255) << 8) | (c >> 24 & 255)

    def apply_fields(self):
        o = self.current()
        if o is None:
            return
        if self.port_mode():
            return self.app.say("the port's view is read-only: switch to Game files to edit")
        f = self.fields
        try:
            o.x, o.y = float(f["x"].get()), float(f["y"].get())
            o.scale_x, o.scale_y = float(f["scale_x"].get()), float(f["scale_y"].get())
            o.layer = int(f["layer"].get())
            o.visible = int(f["visible"].get())
            col = self._rgba_word(int(f["colour"].get(), 16))
            if o.is_text:
                o.colour = col
                o.text_id = int(f["text_id"].get() or 0)
                o.set_inline(f["text"].get().encode("latin-1"))
            else:
                o.set_colours([col] * 4)
                name = f["texture"].get().strip()
                h = next((k for k, n in self.lib.names.items() if n.upper() == name.upper()), None)
                if h is None:
                    try:
                        h = int(name, 16)
                    except ValueError:
                        raise ValueError("texture %s not found" % name)
                o.texture = h
        except (ValueError, UnicodeEncodeError) as e:
            return self.app.say("error: %s" % e)
        self.dirty.add(self.file.get())
        self.redraw()

    def press(self, e):
        o = self.current()
        if o is None or self.port_mode():
            return
        self.drag = (e.x, e.y, o.x, o.y)

    def motion(self, e):
        o = self.current()
        if o is None or not self.drag:
            return
        x0, y0, ox, oy = self.drag
        dx, dy = (e.x - x0) / self.scale, (e.y - y0) / self.scale
        self.canvas.delete("sel")
        bx0, by0, bx1, by1 = self.sc.object_box(o, self.lib)
        self.canvas.create_rectangle((bx0 + dx) * self.scale, (by0 + dy) * self.scale, (bx1 + dx) * self.scale,
                                     (by1 + dy) * self.scale, outline="#ffcc00", tags="sel")

    def release(self, e):
        o = self.current()
        if o is None or not self.drag:
            return
        x0, y0, ox, oy = self.drag
        self.drag = None
        dx, dy = (e.x - x0) / self.scale, (e.y - y0) / self.scale
        if abs(dx) < 1 and abs(dy) < 1:
            return
        o.x, o.y = round(ox + dx), round(oy + dy)
        self.dirty.add(self.file.get())
        self.pick()

    def open_dump(self):
        p = filedialog.askopenfilename(title="Port menu capture (HP2_FLDUMP)", initialdir=self.app.settings.get("out"))
        if p:
            self.load_dump(p)

    def load_dump(self, p):
        try:
            self.dump = self.sc.read_dump(p)
        except (OSError, ValueError) as e:
            return self.app.say("%s: %s" % (p, e))
        self.app.settings["port_dump"] = p
        self.app.save()
        n = sum(len(v) for v in self.dump.values())
        self.app.say("the port's menus: %d screens from %s" % (n, p))
        self.source.set("port")
        self.fill_screens()

    def capture(self):
        """Starts the game with HP2_FLDUMP, waits for the menus' project, closes it, and reads what the port made."""
        import subprocess
        import time
        game = self.app.game.get()
        exe = os.path.join(game, "speed.exe")
        if not os.path.isfile(exe):
            return self.app.say("%s: no speed.exe" % game)
        if not messagebox.askyesno("The port's menus", ("The game will start for a few seconds to load its menus, "
                                                        "then close by itself. Continue?")):
            return
        dump = os.path.join(tempfile.gettempdir(), "hp2mm_fldump.txt")

        def work():
            if os.path.exists(dump):
                os.remove(dump)
            env = dict(os.environ, HP2_FLDUMP=dump)
            p = subprocess.Popen([exe], cwd=game, env=env)
            t0 = time.time()
            try:
                while time.time() - t0 < 90:
                    time.sleep(1)
                    if p.poll() is not None:
                        break
                    if os.path.exists(dump) and "project 255842fd" in open(dump, encoding="latin-1").read():
                        time.sleep(2)
                        break
            finally:
                if p.poll() is None:
                    p.terminate()
            if not os.path.exists(dump):
                raise SystemExit(("the game wrote no dump (is speed.exe older than 2026-11-14? HP2_FLDUMP needs a "
                                  "newer build)"))
            return dump
        self.app.run("capture port menus", work, lambda d: d and self.load_dump(d))

    def write(self):
        if not self.dirty:
            return self.app.say("nothing to save")
        for rel in sorted(self.dirty):
            p = os.path.join(self.app.data(), rel)
            cli.replace_file(p, bytes(self.bufs[rel]))
            self.app.say("saved %s (original kept as %s.orig)" % (p, os.path.basename(p)))
        self.dirty = set()

    def save_png(self):
        if not self.screen:
            return
        p = filedialog.asksaveasfilename(title="Preview", defaultextension=".png", initialfile=self.screen.name + ".png",
                                         filetypes=[("PNG", "*.png")], initialdir=self.app.settings.get("out"))
        if p:
            self.sc.render(self.screen, self.lib, 1.0, self.show_hidden.get()).save(p)

    def restore(self):
        rel = self.file.get()
        if rel and messagebox.askyesno("Restore", (tr("Restore the original %s?\n"
                                                   "\n"
                                                   "It also holds textures%s: they are restored too.")) % (
                rel, tr(" and the car physics") if "GLOBALB" in rel else "")):
            cli.restore_file(os.path.join(self.app.data(), rel))
            self.load()


# ---- sound --------------------------------------------------------------------------------------------------------------

class SoundTab:
    """The Sounds page: the effects banks and the speech. MusicTab is the same page for the music (JUKEBOXM.JBC), its
    track list and its own import of music files."""
    PAGE = "Sounds"
    MUSIC = False

    def __init__(self, app, nb):
        import hp2sound as so
        self.so = so
        self.app = app
        self.obj = None             # Bank, Jukebox or Speech
        self.kind = None
        self.dirty = False
        f = ttk.Frame(nb)
        nb.add(f, text=self.PAGE)
        side = shell.Side(f, getattr(app, "ui_scale", 1.0))
        side.restore(self.restore)
        side.head("PLAY")
        side.button("Play", self.play)
        side.button("Play original", self.play_disc)
        side.button("Stop", self.stop)
        self.music_buttons = []
        if self.MUSIC:
            # the music's own list: a track's name is what the Jukebox screen shows and where it plays
            side.head("TRACKS")
            self.music_buttons = [side.button("Add track…", self.add_track), side.button("Track info…", self.track_info),
                                  side.button("Remove track", self.remove_track)]
            updown = ttk.Frame(side)
            updown.pack(fill="x", pady=2)
            for text, d in (("Move up", -1), ("Move down", 1)):
                bt = ttk.Button(updown, text=text, command=lambda d=d: self.move_track(d))
                bt.pack(side="left", fill="x", expand=True, padx=(0, 2) if d < 0 else (2, 0))
                self.music_buttons.append(bt)
        side.head("SOUND OF A TRACK" if self.MUSIC else "THIS SOURCE")
        side.button("Replace with file…" if self.MUSIC else "Replace with WAV…", self.replace)
        side.button("Import WAV folder…", self.import_folder)
        side.button("Export selected…", lambda: self.export(True))
        side.button("Export all…", lambda: self.export(False))
        side.save_buttons(self.write, self.open_source)
        if not self.MUSIC:
            side.head("ALL GAME SOUND")
            side.button("Export all game sound…", self.export_tree)
            side.button("Import game sound…", self.import_tree)
            side.button("BAN & DAT Rewrite…", self.speech_anew)
        main = ttk.Frame(f)
        main.pack(side="left", fill="both", expand=True)
        row = ttk.Frame(main)
        row.pack(fill="x")
        self.source = ttk.Combobox(row, state="readonly", width=40)
        if not self.MUSIC:          # the music page has one source, so no choice
            shell.field_label(row, "Source").pack(side="left", padx=(0, 6))
            self.source.pack(side="left")
        self.source.bind("<<ComboboxSelected>>", lambda e: self.open_source())
        self.info = ttk.Label(row, text="", style="Muted.TLabel")
        self.info.pack(side="left", padx=10)
        import hp2wave
        left = ttk.Frame(main)
        left.pack(fill="both", expand=True, pady=(6, 0))
        self.wave = hp2wave.WaveView(left, app.say)
        self.wave.pack(side="bottom", fill="x", pady=(8, 0))
        app.theme.on_apply(self.wave.paint)
        tf, self.tree = _tree(left, [("len", "seconds"), ("rate", "rate (Hz)"), ("kind", "channels"), ("genre", "genre"),
                                     ("mode", "plays")], [320, 80, 80, 160, 110, 120], 20)
        self.tree.heading("#0", text="TRACK" if self.MUSIC else "SOUND")
        tf.pack(side="top", fill="both", expand=True)
        self.tree.bind("<<TreeviewSelect>>", lambda e: self.show_wave())
        self.tree.bind("<Double-1>", lambda e: self.track_info() if self.kind == "Music" else None)
        self.wave_for = None        # the item the waveform shows
        self.wave_gen = 0
        self.disc_cache = None      # (key, the disc's Bank, Jukebox or Speech)
        self.music_marks = set()    # the music's tunes changed since it was read (id of their lists)
    def clear(self):
        self.stop()
        self.obj, self.kind, self.dirty = None, None, False
        self.music_marks, self.disc_cache, self.wave_for = set(), None, None
        self.source["values"] = []
        self.source.set("")
        self.tree.delete(*self.tree.get_children())
        self.wave.set([])
        self.info.configure(text="")
        for bt in self.music_buttons:
            bt.state(["disabled"])

    def load(self):
        data = self.app.data()
        if self.MUSIC:
            vals = ["Music: JUKEBOXM.JBC"] if os.path.isfile(os.path.join(data, self.so.MUSIC)) else []
        else:
            vals = ["Effects: %s" % b for b in self.so.bank_paths(data)]
            vals += ["Speech: %s" % l for l in self.so.speech_languages(data)]
        self.source["values"] = vals
        if vals and not self.source.get():
            self.source.set(vals[0])
            self.open_source()

    def files(self):
        data = self.app.data()
        kind, name = self.source.get().split(": ", 1)
        if kind == "Effects":
            return list(self.so.bank_paths(data)[name])
        if kind == "Music":
            return [os.path.join(data, self.so.MUSIC)]
        return list(self.so.speech_paths(data, name))

    def open_source(self):
        src = self.source.get()
        if not src:
            return
        kind, name = src.split(": ", 1)
        self.kind = kind
        self.dirty = False
        self.music_marks = set()
        self.tree.delete(*self.tree.get_children())
        fs = self.files()
        if kind == "Effects":
            self.obj = self.so.Bank(open(fs[0], "rb").read(), open(fs[1], "rb").read())
            for k, (n, idx) in enumerate(self.obj.sounds()):
                p = self.obj.patches[idx[0]]
                secs = (len(self.obj.audio[idx[0]]) // 16 - 1) * 28 / max(1, p.rate)
                kinds = tr("stereo" if len(idx) > 1 else "mono") + (tr(", loops") if p.loops else "")
                self.tree.insert("", "end", iid=str(k), text=n, values=("%.2f" % secs, p.rate, kinds))
        elif kind == "Music":
            self.obj = self.so.Jukebox(open(fs[0], "rb").read())
            self.fill_music()
        else:
            self.obj = self.so.Speech(open(fs[0], "rb").read(), open(fs[1], "rb").read())
            for b, bk in enumerate(self.obj.banks):
                gid = self.tree.insert("", "end", iid="b%d" % b, text=(tr("bank %d  %s") % (b, self.obj.name(b))).strip(),
                                       values=("", "", tr("%d clips") % bk.count))
                for i in range(bk.count):
                    s, e = self.obj.clip_range(b, i)
                    secs = max(0, e - s - 48) / 16 * 28 / self.so.SPEECH_RATE
                    self.tree.insert(gid, "end", iid="%d:%d" % (b, i), text=tr("clip %d") % i,
                                     values=("%.2f" % secs, self.so.SPEECH_RATE, "mono"))
        text = ", ".join(os.path.basename(p) for p in fs)
        if kind == "Effects":
            cars = self.so.engine_banks(self.app.data()).get(name.upper())
            if cars:
                text += tr("  (engine of %s)") % ", ".join(cars)
            if name in self.so.BANK_ALIASES:
                text = "%s: %s" % (name, text)
        self.info.configure(text=text)
        self.tree["displaycolumns"] = ("len", "genre", "mode", "kind") if kind == "Music" else ("len", "rate", "kind")
        music = kind == "Music" and self.obj.single
        for bt in self.music_buttons:
            bt.state(["!disabled"] if music else ["disabled"])
        if hasattr(self.app, "update_head"):
            self.app.update_head()

    # ---- the music's tracks --------------------------------------------------------------------------------------------

    def fill_music(self, select=None):
        """The tracks as the Jukebox shows them, in the file's order (the playlist's), with their genre and mode."""
        self.tree.delete(*self.tree.get_children())
        for i, t in enumerate(self.obj.tunes):
            secs = (len(t[2]) - 48) / 2 / 16 * 28 / self.so.MUSIC_RATE
            f = self.obj.info(i)
            text = "%s - %s" % (f["artist"], f["title"]) if f["artist"] else f["title"] or self.obj.name(i)
            if id(t) in self.music_marks:
                text += " *"
            self.tree.insert("", "end", iid=str(i), text=text,
                             values=("%.0f" % secs, self.so.MUSIC_RATE, "stereo", f["genre"], self.so.MODES[f["mode"]]))
        if select is not None and self.tree.exists(str(select)):
            self.tree.selection_set(str(select))
            self.tree.see(str(select))

    def _music_sel(self):
        if self.kind != "Music" or not self.obj.single:
            return []
        return sorted(int(i) for i in self.tree.selection())

    def _track_dialog(self, title, f, on_ok, on_cancel=None):
        """Artist, title, album, genre and where it plays; on_ok(fields) may say no with a ValueError; on_cancel() when
        it is closed without OK."""
        so = self.so
        d = tk.Toplevel(self.tree)
        d.title(title)
        d.transient(self.tree.winfo_toplevel())
        d.resizable(False, False)
        vs = {}
        for r, (k, label) in enumerate((("artist", "Artist"), ("title", "Title"), ("album", "Album"),
                                        ("genre", "Genre"))):
            ttk.Label(d, text=label).grid(row=r, column=0, sticky="w", padx=8, pady=3)
            vs[k] = tk.StringVar(value=f.get(k, ""))
            if k == "genre":
                w = ttk.Combobox(d, textvariable=vs[k], values=self.obj.genres(), width=50)
            else:
                w = ttk.Entry(d, textvariable=vs[k], width=53)
            w.grid(row=r, column=1, sticky="w", padx=8, pady=3)
            if r == 0:
                w.focus_set()
        ttk.Label(d, text="Plays").grid(row=4, column=0, sticky="w", padx=8, pady=3)
        mode = tk.StringVar(value=so.MODES[f.get("mode", 4)])
        ttk.Combobox(d, textvariable=mode, values=so.MODES, state="readonly", width=20).grid(
            row=4, column=1, sticky="w", padx=8, pady=3)
        note = ttk.Label(d, text="", style="Muted.TLabel", justify="left", wraplength=460)
        note.grid(row=5, column=0, columnspan=2, sticky="w", padx=8, pady=(6, 0))

        def fields():
            return dict({k: v.get().strip() for k, v in vs.items()}, mode=so.MODES.index(mode.get()))

        def show(*_):
            x = fields()
            name = "-".join([x["artist"], x["title"], x["album"], x["genre"], str(x["mode"])])
            note.configure(text=tr("Plays by default: %s (each player can change it on the Jukebox screen).\n"
                                "Name in the file: %s (%d of %d letters)")
                                % (so.MODE_NOTES[x["mode"]], name, len(name), so.NAME_ROOM))
        for v in list(vs.values()) + [mode]:
            v.trace_add("write", show)
        show()

        def ok():
            try:
                on_ok(fields())
            except ValueError as e:
                messagebox.showerror(title, str(e), parent=d)
                return
            d.destroy()
        def cancel():
            d.destroy()
            if on_cancel:
                on_cancel()
        b = ttk.Frame(d)
        b.grid(row=6, column=0, columnspan=2, pady=8)
        ttk.Button(b, text="OK", command=ok, style="Accent.TButton").pack(side="left", padx=4)
        ttk.Button(b, text="Cancel", command=cancel).pack(side="left")
        d.bind("<Return>", lambda e: ok())
        d.bind("<Escape>", lambda e: cancel())
        d.protocol("WM_DELETE_WINDOW", cancel)

    def track_info(self):
        if self.kind != "Music" or not self.obj.single:
            return
        sel = self._music_sel()
        if len(sel) != 1:
            return self.app.say("select one track first")
        i = sel[0]

        def ok(x):
            old = self.obj.name(i)
            self.obj.set_info(i, x["artist"], x["title"], x["album"], x["genre"], x["mode"])
            if self.obj.name(i) != old:
                self.dirty = True
                self.music_marks.add(id(self.obj.tunes[i]))
                self.fill_music(i)
                self.app.say("track %d: %s; press Save to game to apply" % (i, self.obj.name(i)))
        self._track_dialog(tr("Track %d") % i, self.obj.info(i), ok)

    def add_track(self):
        """Music files (WAV, MP3, OGG, FLAC, AIFF) as new tracks at the end: a file whose tags give a title and a genre
        goes in as they say, with nothing asked; for one without, its fields are asked (from the file name)."""
        if self.kind != "Music" or not self.obj.single:
            return
        import hp2audio as au
        room = self.so.MAX_TUNES - len(self.obj.tunes)
        if room <= 0:
            return self.app.say("the game has room for %d tracks" % self.so.MAX_TUNES)
        paths = filedialog.askopenfilenames(title="Music files for new tracks", filetypes=au.FILETYPES,
                                            initialdir=self.app.settings.get("out"))
        paths = [p for p in paths if os.path.isfile(p)]
        if not paths:
            return
        if len(paths) > room:
            self.app.say("the game has room for %d more tracks: the first %d files are taken" % (room, room))
            paths = paths[:room]
        obj = self.obj
        sel = self._music_sel()
        genres = obj.genres()
        default_genre = obj.info(sel[0])["genre"] if sel else genres[0] if genres else ""
        ready, ask = [], []                 # [(path, fields, how)]
        for p in paths:
            t = au.read_tags(p)
            x = {"artist": t.get("artist", ""), "title": t.get("title", ""), "album": t.get("album", ""),
                 "genre": t.get("genre", ""), "mode": 4}
            if au.game_text(x["title"]) and au.game_text(x["genre"]):
                ready.append((p, x, "tags"))
            else:
                if not au.game_text(x["title"]):
                    a, x["title"] = au.title_of_file(p)
                    x["artist"] = x["artist"] or a
                x["genre"] = x["genre"] or default_genre
                x = {k: au.game_text(v) if k != "mode" else v for k, v in x.items()}
                ask.append((p, x, "asked"))

        def go():
            if not ready:
                return

            def work():
                added, failed = [], []
                for k, (p, x, how) in enumerate(ready):
                    if obj is not self.obj:
                        break
                    self.app.progress(k, len(ready))
                    try:
                        f = obj.fit_info(x["artist"], x["title"], x["album"], x["genre"], x["mode"])
                        pcm, rate = au.read_audio(p)
                        i = obj.add(pcm, rate, f["artist"], f["title"], f["album"], f["genre"], f["mode"])
                        added.append(i)
                        print("track %d: %s (%s, %s)" % (i, obj.name(i), os.path.basename(p),
                                                         "from its tags" if how == "tags" else "as entered"))
                    except Exception as e:
                        failed.append(os.path.basename(p))
                        print("not added: %s: %s" % (os.path.basename(p), e))
                self.app.progress(len(ready), len(ready))
                return added, failed

            def done(res):
                if not res or obj is not self.obj:
                    return
                added, failed = res
                if not added:
                    return
                self.dirty = True
                for i in added:
                    self.music_marks.add(id(obj.tunes[i]))
                self.fill_music(added[-1])
                self.app.say("%d track%s added%s; press Save to game to apply"
                             % (len(added), "" if len(added) == 1 else "s",
                                " (%d not: see above)" % len(failed) if failed else ""))
            what = os.path.basename(ready[0][0]) if len(ready) == 1 else tr("%d music files") % len(ready)
            self.app.run("add %s" % what, work, done)

        def next_asked(k=0):
            if k >= len(ask):
                return go()
            p, x, how = ask[k]
            self.app.say("%s: no title or genre in its tags" % os.path.basename(p))

            def ok(f):
                obj.check_info(f["artist"], f["title"], f["album"], f["genre"], f["mode"])   # says no before the work
                ready.append((p, f, how))
                self.tree.after_idle(lambda: next_asked(k + 1))
            title = tr("New track: %s") % os.path.basename(p)
            if len(ask) > 1:
                title += tr(" (%d of %d)") % (k + 1, len(ask))
            self._track_dialog(title, x, ok, on_cancel=lambda: next_asked(k + 1))
        next_asked()

    def remove_track(self):
        sel = self._music_sel()
        if not sel:
            return self.app.say("select tracks first")
        names = "\n".join(self.obj.name(i) for i in sel[:12]) + ("\n…" if len(sel) > 12 else "")
        if not messagebox.askyesno("Remove track", tr("Remove %d track(s) from the music?\n\n%s\n\n"
                                   "Nothing changes in the game until Save to game.") % (len(sel), names),
                                   parent=self.app):
            return
        try:
            for i in reversed(sel):
                self.obj.remove(i)
        except ValueError as e:
            return messagebox.showerror("Remove track", str(e), parent=self.app)
        self.dirty = True
        self.fill_music(min(sel[0], len(self.obj.tunes) - 1))
        self.app.say("%d track(s) removed; press Save to game to apply" % len(sel))

    def move_track(self, d):
        sel = self._music_sel()
        if len(sel) != 1:
            return self.app.say("select one track first")
        j = self.obj.move(sel[0], d)
        if j != sel[0]:
            self.dirty = True
            self.fill_music(j)

    def _items(self, selected):
        if selected:
            ids = [i for i in self.tree.selection() if not i.startswith("b")]
        elif self.kind == "Speech":
            ids = ["%d:%d" % (b, i) for b, bk in enumerate(self.obj.banks) for i in range(bk.count)]
        else:
            ids = list(self.tree.get_children())
        return ids

    def pcm(self, iid, obj=None):
        """(pcm (n, ch), rate, name) of an item, of the open sound or of another copy of it (the disc's)."""
        obj = obj or self.obj
        if self.kind == "Effects":
            n, idx = obj.sounds()[int(iid)]
            return obj.pcm(idx), obj.patches[idx[0]].rate, n
        if self.kind == "Music":
            i = int(iid)
            if obj is not self.obj:         # the disc's copy of the tune, by the name it had when it was read
                t = self.obj.tunes[i]
                read_as = bytes(t[3][12:]).split(b"\0")[0].decode("latin-1")
                hit = [k for k, n in enumerate(obj.names) if n in (read_as, self.obj.name(i))]
                if not hit:
                    return None
                i = hit[0]
            return obj.pcm(i), self.so.MUSIC_RATE, "%02d %s" % (i, obj.name(i).split("-")[1]
                                                               if "-" in obj.name(i) else obj.name(i))
        b, i = map(int, iid.split(":"))
        return obj.pcm(b, i)[:, None], self.so.SPEECH_RATE, "bank%04d_clip%02d" % (b, i)

    def disc_obj(self):
        """The disc's copy of the open source: from the .orig files the tool keeps, or the files themselves while only
        this page has changed it; None when it is the disc's as it stands."""
        fs = self.files()
        if not any(os.path.exists(p + ".orig") for p in fs):
            if not self.dirty:
                return None
            paths = fs
        else:
            paths = [p + ".orig" if os.path.exists(p + ".orig") else p for p in fs]
        key = (self.source.get(), tuple((p, os.path.getmtime(p)) for p in paths))
        if self.disc_cache is None or self.disc_cache[0] != key:
            raw = [open(p, "rb").read() for p in paths]
            obj = (self.so.Bank(*raw) if self.kind == "Effects" else self.so.Jukebox(raw[0]) if self.kind == "Music"
                   else self.so.Speech(*raw))
            self.disc_cache = (key, obj)
        return self.disc_cache[1]

    def show_wave(self):
        """The chosen sound's waveform, and the disc's under it when they differ; made away from the window."""
        sel = [i for i in self.tree.selection() if not i.startswith("b")]
        self.wave_gen += 1
        gen = self.wave_gen
        if not sel:
            self.wave_for = None
            self.wave.set([])
            return
        iid = sel[0]
        self.wave.set([], tr("reading %s…") % self.tree.item(iid, "text"))

        def work():
            try:
                pcm, rate, name = self.pcm(iid)
                lanes, note = [("current", pcm, rate)], ""
                try:
                    disc = self.disc_obj()
                except (OSError, ValueError, IndexError) as e:
                    disc, note = None, tr("couldn't read the original: %s") % e
                d = self.pcm(iid, disc) if disc is not None else None
                if disc is not None and d is None:
                    note = "a track of its own: not in the original"
                elif disc is not None:
                    if d[0].shape == pcm.shape and (d[0] == pcm).all():
                        note = "same as original"
                    else:
                        lanes.append(("original", d[0], d[1]))
                        note = "replaced: click a waveform to play it from there, or use Play / Play original"
                elif not note:
                    note = "unchanged"
            except Exception as e:      # a damaged sound: say so, keep the page
                lanes, note = [], tr("can't read it: %s") % e

            def show():
                if gen == self.wave_gen:
                    self.wave_for = iid
                    self.wave.set(lanes, note)
            self.app.q.put(show)
        import threading
        threading.Thread(target=work, daemon=True).start()

    def play(self, lane=0):
        import hp2movie as mv
        sel = [i for i in self.tree.selection() if not i.startswith("b")]
        if not sel:
            return
        if self.wave_for == sel[0] and lane < len(self.wave.lanes):
            return self.wave.play(lane)
        if lane:
            return self.app.say("the original is the same, or still loading")
        pcm, rate, _ = self.pcm(sel[0])
        p = os.path.join(tempfile.gettempdir(), "hp2mm_play.wav")
        self.stop()
        mv.write_wav(p, pcm, rate)
        try:
            import winsound
            winsound.PlaySound(p, winsound.SND_FILENAME | winsound.SND_ASYNC)
        except (ImportError, RuntimeError) as e:
            self.app.say("can't play: %s" % e)

    def play_disc(self):
        self.play(1)

    def stop(self):
        self.wave.halt()

    def export(self, selected):
        import hp2movie as mv
        ids = self._items(selected)
        if not ids:
            return self.app.say("select sounds first")
        out = _ask_dir(self.app, "Export sounds to")
        if not out:
            return

        keys = {self._key(i) for i in ids}
        kind, obj = self.kind, self.obj

        def work():
            # the names Import a folder reads back (hp2sound.items)
            n = self.so.export_source(kind, obj, out, keys)
            print("%d WAVs -> %s" % (n, out))
        self.app.run("export sounds", work)

    def _key(self, iid):
        """The item's key in hp2sound.items: an effect's patch indices, a tune's number, (bank, clip)."""
        if self.kind == "Effects":
            return tuple(self.obj.sounds()[int(iid)][1])
        if self.kind == "Music":
            return int(iid)
        return tuple(map(int, iid.split(":")))

    def _iid(self, key):
        if self.kind == "Effects":
            return str(next(k for k, (_, idx) in enumerate(self.obj.sounds()) if tuple(idx) == key))
        if self.kind == "Music":
            return str(key)
        return "%d:%d" % key

    def import_folder(self):
        """A folder of WAVs into the open source, by the names Export gives them; Write puts them into the game."""
        folder = _ask_dir(self.app, tr("Folder of WAVs for %s") % self.source.get())
        if not folder:
            return
        kind, obj = self.kind, self.obj

        def work():
            rep = self.so.import_folder(kind, obj, folder)
            for f in rep["unknown"]:
                print("%s: no sound with that name here" % f)
            for f, why in rep["bad"]:
                print("%s: %s" % (f, why))
            print("%d replaced, %d unchanged, %d not matched" % (len(rep["changed"]), len(rep["same"]),
                                                                    len(rep["unknown"]) + len(rep["bad"])))
            return rep

        def done(rep):
            if not rep or not rep["changed"]:
                return self.app.say("nothing replaced")
            self.dirty = True
            by_stem = {stem: key for key, stem, _ in self.so.items(kind, obj)}
            for stem in rep["changed"]:
                iid = self._iid(by_stem[stem])
                if kind == "Music":
                    self.music_marks.add(id(obj.tunes[int(iid)]))
                if self.tree.exists(iid):
                    self.tree.item(iid, text=self.tree.item(iid, "text").rstrip(" *") + " *")
            self.app.say("%d sounds replaced; press Save to game to apply" % len(rep["changed"]))
        self.app.run("import a folder into %s" % self.source.get(), work, done)

    def export_tree(self):
        out = _ask_dir(self.app, "Export all game sound to")
        if not out:
            return
        data = self.app.data()
        self.app.run("export all sound", lambda: self.so.export_all(data, out))

    def import_tree(self):
        folder = _ask_dir(self.app, "Folder with Effects, Music and Speech to import")
        if not folder:
            return
        if not messagebox.askyesno(
                "Import game sound", (tr("Every WAV under %s is imported by its folder and name, in the layout Export"
                                      " all game sound uses: Effects\\<BANK>, Music, Speech\\<LANGUAGE>. Part of the"
                                      " tree is enough.\n"
                                      "\n"
                                      "WAVs identical to the current sound are skipped. Changed files keep the "
                                      "original (.orig).\n"
                                      "\n"
                                      "Close the game first. Continue?")) % folder, parent=self.app):
            return
        music = self.app.page_objs.get("Music")
        if music is not None and music.dirty:
            return self.app.say("the Music page has unsaved changes: save or drop them first (the import writes "
                                "the music too)")
        data = self.app.data()
        self.dirty = False

        def done(_):
            self.open_source()
            if music is not None and music.source.get():
                music.open_source()
        self.app.run("import game sound", lambda: self.so.import_tree(data, folder, cli.replace_file), done)

    def speech_anew(self):
        """One step: the disc's speech, the folder's WAVs in at their own length, written into the game."""
        lang = self.source.get().split(": ", 1)[1] if self.kind == "Speech" else None
        folder = _ask_dir(self.app, tr("Speech WAVs: a folder of them%s, or a folder with Speech\\<LANGUAGE>")
                          % (tr(" (for %s)") % lang if lang else ""))
        if not folder:
            return
        data = self.app.data()
        pairs = self.so.speech_folders(data, folder, lang)
        if not pairs:
            return messagebox.showinfo(
                "BAN & DAT Rewrite", (tr("No speech WAVs in %s.\n"
                                      "\n"
                                      "They need the names Export gives them (bank0003_19AddPrime_clip00.wav), "
                                      "either directly in the folder with a Speech source selected above, or in "
                                      "Speech\\<LANGUAGE> folders.")) % folder, parent=self.app)
        if not messagebox.askyesno(
                "BAN & DAT Rewrite", (tr("%s\n"
                                      "\n"
                                      "For each language the original speech is rebuilt with these WAVs, each clip"
                                      " at its own length, and saved to the game. Earlier imports are replaced: "
                                      "any clip not in the folder goes back to the original.\n"
                                      "\n"
                                      "Close the game first. Continue?"))
                % "\n".join("%s: %s" % p for p in pairs), parent=self.app):
            return
        self.dirty = False
        self.app.run("BAN & DAT Rewrite", lambda: self.so.import_speech_anew(data, folder, cli.replace_file, lang),
                     lambda _: self.open_source())

    def replace(self):
        sel = [i for i in self.tree.selection() if not i.startswith("b")]
        if len(sel) != 1:
            return self.app.say("select one sound first")
        import hp2audio as au
        # music files of any kind for the music; the effects and the speech take WAVs for now
        wav = filedialog.askopenfilename(title="Music file" if self.MUSIC else "WAV",
                                         filetypes=au.FILETYPES if self.MUSIC else [("WAV", "*.wav")],
                                         initialdir=self.app.settings.get("out"))
        if not wav:
            return
        iid = sel[0]

        def work():
            pcm, rate = au.read_audio(wav) if self.MUSIC else self.so.read_wav_any(wav)
            if self.kind == "Effects":
                n, idx = self.obj.sounds()[int(iid)]
                self.obj.replace(idx, pcm, rate)
                return "%s replaced" % n
            if self.kind == "Music":
                self.obj.replace(int(iid), pcm, rate)
                self.music_marks.add(id(self.obj.tunes[int(iid)]))
                return "tune %s replaced" % iid
            b, i = map(int, iid.split(":"))
            how = self.obj.replace(b, i, pcm, rate)
            return "bank %d clip %d replaced (%s)" % (b, i, how)

        def done(msg):
            if msg:
                self.dirty = True
                self.app.say(msg + "; press Save to game to apply")
                self.tree.item(iid, text=self.tree.item(iid, "text").rstrip(" *") + " *")
                self.show_wave()
        self.app.run("replace with %s" % os.path.basename(wav), work, done)

    def write(self):
        if not self.dirty:
            return self.app.say("nothing replaced")
        fs = self.files()
        obj, kind = self.obj, self.kind

        def work():
            if kind == "Effects":
                msh, msb = obj.build()
                cli.replace_file(fs[0], msh)
                cli.replace_file(fs[1], msb)
            elif kind == "Music":
                cli.replace_file(fs[0], obj.build())
            else:
                cli.replace_file(fs[0], bytes(obj.ban))
                cli.replace_file(fs[1], bytes(obj.dat))
            print("saved %s (original kept as .orig)" % ", ".join(os.path.basename(p) for p in fs))
        self.dirty = False
        self.app.run("save sound", work, lambda _: self.open_source())

    def restore(self):
        if messagebox.askyesno("Restore", tr("Restore the original %s?") % self.source.get()):
            for p in self.files():
                cli.restore_file(p)
            self.open_source()


# ---- movies -------------------------------------------------------------------------------------------------------------

class MoviesTab:
    def __init__(self, app, nb):
        self.app = app
        self.preview_img = None
        f = ttk.Frame(nb)
        nb.add(f, text="Movies")
        side = shell.Side(f, getattr(app, "ui_scale", 1.0))
        self.side = side
        side.restore(self.restore)
        side.head("PREVIEW")
        self.pic = ttk.Label(side, text="Select a movie", style="Muted.TLabel", anchor="center")
        self.pic.pack(fill="x", pady=(0, 4))
        side.button("Play", self.play)
        side.head("MOVIE")
        side.button("Replace with video…", self.replace, accent=True)
        side.button("Export as AVI…", lambda: self.export(True))
        side.button("Export all…", lambda: self.export(False))
        side.note("Export saves an MJPEG AVI with its sound, for any player or editor. Replace takes any video OpenCV "
                  "reads (MP4, AVI, MKV…), scaled to the movie's size at 30 frames a second. Menu movies are 256x384 "
                  "and stretched to fit the panel; intro movies are 512x256 with sound from a WAV (or silent).")
        tf, self.tree = _tree(f, [("size", "size"), ("frames", "frames"), ("sound", "sound")], [300, 90, 70, 70], 20)
        self.tree.heading("#0", text="MOVIE")
        tf.pack(side="left", fill="both", expand=True)
        self.tree.bind("<<TreeviewSelect>>", lambda e: self.preview())
    def movies(self):
        d = os.path.join(self.app.data(), "MOVIES")
        out = []
        for root, _, files in os.walk(d):
            for fn in sorted(files):
                if fn.upper().endswith(".AVI"):
                    out.append(os.path.relpath(os.path.join(root, fn), self.app.data()).replace("\\", "/"))
        return out

    def clear(self):
        self.tree.delete(*self.tree.get_children())
        self.preview_img = None
        self.pic.configure(image="", text="Select a movie")

    def load(self):
        import hp2movie as mv
        self.tree.delete(*self.tree.get_children())
        for rel in self.movies():
            p = os.path.join(self.app.data(), rel)
            try:
                a = mv.Avi(p)
                vals = ("%dx%d" % (a.width, a.height), len(a.frames()), "yes" if a.has_sound else "")
                if a.fourcc.lower() != b"mv30":
                    vals = (vals[0], "(%s)" % a.fourcc.decode("latin-1"), vals[2])
            except (ValueError, OSError, struct.error):
                vals = ("?", "", "")
            mark = "  *" if os.path.exists(p + ".orig") else ""
            self.tree.insert("", "end", iid=rel, text=rel[7:] + mark, values=vals)

    def preview(self):
        import hp2movie as mv
        sel = self.tree.selection()
        if not sel:
            return
        try:
            a, n, frames = mv.frames_any(os.path.join(self.app.data(), sel[0]))
            frame = None
            for k, rgb in enumerate(frames):
                frame = rgb
                if k >= min(n - 1, 45):
                    break
        except SystemExit as e:
            self.pic.configure(image="", text=str(e), wraplength=self.side.w - 20)
            return
        if frame is None:
            return
        from PIL import Image, ImageTk
        img = Image.fromarray(frame)
        img.thumbnail((self.side.w - 16, 240))
        self.preview_img = ImageTk.PhotoImage(img)
        self.pic.configure(image=self.preview_img, text="")

    def export(self, selected):
        import hp2movie as mv
        ids = list(self.tree.selection()) if selected else list(self.tree.get_children())
        if not ids:
            return self.app.say("select movies first")
        out = _ask_dir(self.app, "Export movies to")
        if not out:
            return
        data = self.app.data()

        def work():
            for rel in ids:
                dst = os.path.join(out, rel[7:].replace("/", "_"))
                mv.export_movie(os.path.join(data, rel), dst)
        self.app.run("export %d movies" % len(ids), work)

    def play(self):
        sel = self.tree.selection()
        if sel:
            MoviePlayer(self.app, os.path.join(self.app.data(), sel[0]))

    def replace(self):
        import hp2movie as mv
        sel = self.tree.selection()
        if len(sel) != 1:
            return self.app.say("select one movie first")
        rel = sel[0]
        p = os.path.join(self.app.data(), rel)
        video = filedialog.askopenfilename(title=tr("Video for %s") % rel,
                                           filetypes=[("Video", "*.mp4 *.avi *.mkv *.mov *.wmv *.webm *.mpg"),
                                                      ("All", "*.*")], initialdir=self.app.settings.get("out"))
        if not video:
            return
        wav = None
        if mv.Avi(p).has_sound:
            if messagebox.askyesno("Sound", "This movie has sound. Choose a WAV for it?\n(No = silent)"):
                wav = filedialog.askopenfilename(title=tr("Sound for %s") % rel, filetypes=[("WAV", "*.wav")]) or None
        q = simpledialog.askinteger("Quality", "Picture quality, 50 to 95 (higher means a larger file):", initialvalue=88,
                                    minvalue=50, maxvalue=95)
        if not q:
            return

        def work():
            cli.backup(p)
            mv.import_movie(p + ".orig", video, p, wav=wav, quality=q)
            print("saved %s (original kept as %s.orig)" % (rel, os.path.basename(p)))
        self.app.run("replace %s" % rel, work, lambda _: self.load())

    def restore(self):
        sel = self.tree.selection()
        if sel and messagebox.askyesno("Restore", tr("Restore the original %s?") % ", ".join(sel)):
            for rel in sel:
                cli.restore_file(os.path.join(self.app.data(), rel))
            self.load()


class MoviePlayer(tk.Toplevel):
    """Plays a movie of the disc: its frames at its rate (frames are dropped to keep time), its sound with winsound."""

    def __init__(self, app, path):
        import time
        import hp2movie as mv
        super().__init__(app)
        self.title(os.path.basename(path))
        self.app = app
        try:
            self.avi, self.n, self.frames = mv.frames_any(path)
        except SystemExit as e:
            self.destroy()
            app.say(str(e))
            return
        self.fps = self.avi.fps or 30.0
        self.label = tk.Label(self, bg="black")
        self.label.pack(fill="both", expand=True)
        self.info = ttk.Label(self, text="")
        self.info.pack(anchor="w")
        self.protocol("WM_DELETE_WINDOW", self.close)
        self.k = -1
        self.img = None
        self.wav = None
        if self.avi.has_sound:
            try:
                pcm = mv.decode_sound(self.avi.sound_bytes())
                self.wav = os.path.join(tempfile.gettempdir(), "hp2mm_movie.wav")
                mv.write_wav(self.wav, pcm, mv.SOUND_RATE)
                import winsound
                winsound.PlaySound(self.wav, winsound.SND_FILENAME | winsound.SND_ASYNC)
            except Exception as e:      # no sound is still a movie
                app.say("sound: %s" % e)
        self.t0 = time.time()
        self.after(1, self.tick)

    def tick(self):
        import time
        from PIL import Image, ImageTk
        if not self.winfo_exists():
            return
        want = int((time.time() - self.t0) * self.fps)
        frame = None
        while self.k < want:
            try:
                frame = next(self.frames)
            except StopIteration:
                self.info.configure(text=tr("end (%d frames)") % self.n)
                return
            self.k += 1
        if frame is not None:
            img = Image.fromarray(frame)
            if img.width < 400:
                img = img.resize((img.width * 2, img.height * 2))
            self.img = ImageTk.PhotoImage(img)
            self.label.configure(image=self.img)
            self.info.configure(text=tr("frame %d of %d, %.1f s") % (self.k + 1, self.n, (self.k + 1) / self.fps))
        self.after(max(1, int(1000 / self.fps / 2)), self.tick)

    def close(self):
        try:
            import winsound
            winsound.PlaySound(None, 0)
        except ImportError:
            pass
        self.destroy()


class MusicTab(SoundTab):
    """The Music page: JUKEBOXM.JBC, the Jukebox's tracks."""
    PAGE = "Music"
    MUSIC = True
