"""The garage (since 0.16): one car with what the game keeps of it in its files, in one place.

A strip of the cars on top; the car in 3D with its name and the menus' figures; on the right its model (GEOMETRY.geo), its
pictures (the packs it draws from), its physics (its car type record in GLOBALB, and its HP version's), the menus' texts
about it (FE_<LANGUAGE>.lang) and its engine sound bank. Physics and texts are changed in the garage and written into the
game together by Write into the game; the model and the pictures go in as on the Cars and Textures pages, by their files."""

import os
import tkinter as tk
from tkinter import filedialog, messagebox, ttk
from types import SimpleNamespace

import hp2assets as cli
import hp2car as carinfo
import hp2physics as ph
import hp2shell as shell
import hp2stats as st
import hp2tex as tex
import hp2view as view
import hp2i18n as i18n
from hp2i18n import tr

FIGURES = (("zero_to_60", "0–60 mph", " s"), ("top_mph", "Top speed", " mph"), ("bhp", "Power", " bhp"))
SPEC_TITLES = dict(zip(st.SPEC_KEYS, st.SPEC_TITLES))


class GaragePage:
    def __init__(self, app, pages):
        self.app = app
        self.car = None
        self.types = []             # the car's car types: its own, and its HP version's when it has one
        self.phys = {}              # car type -> {field: value} not written yet
        self.texts = {}             # car type -> {key: text} not written yet
        self.cards = {}
        self.stats = None
        self.disc = {}              # car type -> its record as on the disc (GLOBALB.BUN.orig)
        self.engine_for = None
        f = ttk.Frame(pages)
        pages.add(f, text="Garage")

        # the strip of cars
        self.strip_outer, self.strip = shell.scrollable(f, horizontal=True)
        self.strip_outer.pack(fill="x")
        body = ttk.Frame(f)
        body.pack(fill="both", expand=True, pady=(10, 0))
        right = ttk.Frame(body, width=450)
        right.pack(side="right", fill="y", padx=(14, 0))
        right.pack_propagate(False)
        left = ttk.Frame(body)
        left.pack(side="left", fill="both", expand=True)

        # the car: name, figures, the view, the skins
        top = ttk.Frame(left)
        top.pack(fill="x")
        tiles = ttk.Frame(top)
        tiles.pack(side="right", anchor="n")
        names = ttk.Frame(top)
        names.pack(side="left", fill="x", expand=True)
        self.name = ttk.Label(names, text="", style="Big.TLabel")
        self.name.pack(anchor="w")
        self.sub = ttk.Label(names, text="", style="Muted.TLabel")
        self.sub.pack(anchor="w")
        self.kinds = ttk.Frame(names)
        self.kinds.pack(anchor="w", pady=(4, 0))
        self.kind = tk.StringVar()
        self.tiles = {}
        for key, title, _ in FIGURES:
            t = ttk.Frame(tiles, style="Card.TFrame", padding=(12, 5))
            t.pack(side="left", padx=(8, 0))
            ttk.Label(t, text=title, style="TileKey.TLabel").pack(anchor="w")
            v = ttk.Label(t, text="", style="TileVal.TLabel")
            v.pack(anchor="w")
            self.tiles[key] = v
        self.view = view.CarView(left, on_window=self.app.view_car, hint=False)
        self.view.pack(fill="both", expand=True, pady=(10, 6))
        skins = ttk.Frame(left)
        skins.pack(fill="x")
        ttk.Label(skins, text="SKIN", style="Head.TLabel").pack(side="left", anchor="n", padx=(0, 10), pady=(10, 0))
        self.skin_box = ttk.Frame(skins)
        self.skin_box.pack(side="left")

        # what the game keeps of it
        self.nb = ttk.Notebook(right)
        self.nb.pack(fill="both", expand=True)
        self.build_model()
        self.build_pictures()
        self.build_physics()
        self.build_texts()
        self.build_engine()
        self.nb.bind("<<NotebookTabChanged>>", lambda e: self.tab_changed())
        foot = ttk.Frame(right, padding=(0, 10, 0, 0))
        foot.pack(fill="x")
        self.chips = ttk.Frame(foot)
        self.chips.pack(fill="x")
        btns = ttk.Frame(foot)
        btns.pack(fill="x", pady=(8, 0))
        self.write_b = ttk.Button(btns, text="Save to game", style="Accent.TButton", command=self.write)
        self.write_b.pack(side="left", fill="x", expand=True)
        self.undo_b = ttk.Button(btns, text="Discard changes", command=self.undo)
        self.undo_b.pack(side="left", padx=(6, 0))

    # ---- the tabs on the right ---------------------------------------------------------------------------------------------

    def build_model(self):
        m = ttk.Frame(self.nb, padding=10)
        self.nb.add(m, text="Model")
        b = ttk.Frame(m)
        b.pack(side="bottom", fill="x", pady=(8, 0))
        b.columnconfigure((0, 1, 2), weight=1, uniform="" if i18n.ru() else "b")     # longer Russian names
        ttk.Button(b, text="Import OBJ…", style="Accent.TButton", command=self.app.import_car).grid(
            row=0, column=0, sticky="ew")
        ttk.Button(b, text="Export OBJ…", command=self.app.export_car).grid(row=0, column=1, sticky="ew", padx=4)
        ttk.Button(b, text="Export selected…", command=lambda: self.app.export_car(True, self.parts)).grid(
            row=0, column=2, sticky="ew")
        ttk.Button(b, text="Restore original", style="Danger.TButton", command=self.app.restore_car).grid(
            row=1, column=2, sticky="ew", pady=(6, 0))
        tf = ttk.Frame(m)
        tf.pack(fill="both", expand=True)
        self.parts = ttk.Treeview(tf, columns=("tris", "strips", "verts"), selectmode="extended")
        self.parts.heading("#0", text="PART")
        for c, t, w in (("tris", "TRIANGLES", 80), ("strips", "STRIPS", 55), ("verts", "VERTICES", 70)):
            self.parts.heading(c, text=t)
            self.parts.column(c, width=w, anchor="e")
        self.parts.column("#0", width=210)
        sb = ttk.Scrollbar(tf, command=self.parts.yview)
        self.parts.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
        self.parts.pack(side="left", fill="both", expand=True)

    def build_pictures(self):
        m = ttk.Frame(self.nb, padding=10)
        self.nb.add(m, text="Textures")
        b = ttk.Frame(m)
        b.pack(side="bottom", fill="x", pady=(8, 0))
        b.columnconfigure((0, 1, 2), weight=1, uniform="" if i18n.ru() else "b")
        ttk.Button(b, text="Import PNGs…", style="Accent.TButton", command=self.import_pictures).grid(
            row=0, column=0, sticky="ew")
        ttk.Button(b, text="Export selected…", command=lambda: self.export_pictures(True)).grid(
            row=0, column=1, sticky="ew", padx=4)
        ttk.Button(b, text="Export all…", command=lambda: self.export_pictures(False)).grid(row=0, column=2, sticky="ew")
        self.pic = tk.Label(m, text="", borderwidth=0)
        self.pic.pack(side="bottom", anchor="w", pady=(8, 0))
        tf = ttk.Frame(m)
        tf.pack(fill="both", expand=True)
        self.pics = ttk.Treeview(tf, columns=("size", "bpp"), selectmode="extended")
        self.pics.heading("#0", text="TEXTURE")
        for c, t, w in (("size", "SIZE", 80), ("bpp", "BITS", 45)):
            self.pics.heading(c, text=t)
            self.pics.column(c, width=w, anchor="e")
        self.pics.column("#0", width=250)
        sb = ttk.Scrollbar(tf, command=self.pics.yview)
        self.pics.configure(yscrollcommand=sb.set)
        self.pics.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        self.pics.bind("<<TreeviewSelect>>", lambda e: self.show_picture())
        self.pic_rows = {}          # iid -> (file, Texture, bytes)

    def build_physics(self):
        outer, inner = shell.scrollable(self.nb)
        self.nb.add(outer, text="Physics")
        pad = ttk.Frame(inner, padding=10)
        pad.pack(fill="both", expand=True)
        ttk.Label(pad, text="ENGINE TORQUE", style="Head.TLabel").pack(anchor="w")
        self.torque = tk.Canvas(pad, height=86, highlightthickness=0, borderwidth=0)
        self.torque._keep_bg = True
        self.torque.pack(fill="x", pady=(4, 2))
        self.torque.bind("<Configure>", lambda e: self.draw_torque())
        self.torque_note = ttk.Label(pad, text="", style="Muted.TLabel")
        self.torque_note.pack(anchor="w")
        ttk.Label(pad, text="Press Enter or leave a field to keep a value; highlighted values are not saved yet.",
                  style="Muted.TLabel", wraplength=400).pack(anchor="w", pady=(6, 0))
        self.fields = {}            # name -> (Entry, StringVar, disc label)
        for g in ph.GROUPS:
            ttk.Label(pad, text=tr(g).upper(), style="Head.TLabel").pack(anchor="w", pady=(12, 4))
            grid = ttk.Frame(pad)
            grid.pack(fill="x")
            grid.columnconfigure(0, weight=1)
            r = 0
            for off, fmt, name, gg, note in ph.FIELDS:
                if gg != g:
                    continue
                ttk.Label(grid, text=name).grid(row=r, column=0, sticky="w", pady=1)
                v = tk.StringVar()
                e = ttk.Entry(grid, textvariable=v, width=11, justify="right")
                e.grid(row=r, column=1, sticky="e", padx=(6, 6))
                e.bind("<Return>", lambda ev, n=name: self.stage_phys(n))
                e.bind("<FocusOut>", lambda ev, n=name: self.stage_phys(n))
                d = ttk.Label(grid, text="", style="Muted.TLabel", width=12)
                d.grid(row=r, column=2, sticky="w")
                self.fields[name] = (e, v, d)
                r += 1

    def build_texts(self):
        m = ttk.Frame(self.nb, padding=10)
        self.nb.add(m, text="Stats")
        ttk.Label(m, text="What the car select screen shows, in all six languages.", style="Muted.TLabel").pack(anchor="w")
        grid = ttk.Frame(m)
        grid.pack(fill="x", pady=(8, 0))
        grid.columnconfigure(1, weight=1)
        self.text_vars = {}
        for r, key in enumerate(st.SPEC_KEYS):
            ttk.Label(grid, text=SPEC_TITLES[key]).grid(row=r, column=0, sticky="w", pady=3)
            v = tk.StringVar()
            e = ttk.Entry(grid, textvariable=v)
            e.grid(row=r, column=1, sticky="ew", padx=(8, 0))
            e.bind("<Return>", lambda ev, k=key: self.stage_text(k))
            e.bind("<FocusOut>", lambda ev, k=key: self.stage_text(k))
            self.text_vars[key] = (e, v)
        self.text_note = ttk.Label(m, text="", style="Muted.TLabel", wraplength=410, justify="left")
        self.text_note.pack(anchor="w", pady=(10, 0))

    def build_engine(self):
        m = ttk.Frame(self.nb, padding=10)
        self.nb.add(m, text="Engine sound")
        self.engine_info = ttk.Label(m, text="", style="Muted.TLabel", wraplength=410, justify="left")
        self.engine_info.pack(anchor="w")
        b = ttk.Frame(m)
        b.pack(side="bottom", fill="x", pady=(8, 0))
        ttk.Button(b, text="Play", style="Accent.TButton", command=self.play).pack(side="left")
        ttk.Button(b, text="Stop", command=self.stop).pack(side="left", padx=4)
        ttk.Button(b, text="Open in Sound", command=self.app.goto_car_engine).pack(side="right")
        tf = ttk.Frame(m)
        tf.pack(fill="both", expand=True, pady=(8, 0))
        self.sounds = ttk.Treeview(tf, columns=("len", "kind"), selectmode="browse")
        self.sounds.heading("#0", text="SOUND")
        for c, t, w in (("len", "SECONDS", 70), ("kind", "", 110)):
            self.sounds.heading(c, text=t)
            self.sounds.column(c, width=w)
        self.sounds.column("#0", width=200)
        sb = ttk.Scrollbar(tf, command=self.sounds.yview)
        self.sounds.configure(yscrollcommand=sb.set)
        self.sounds.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        self.sounds.bind("<Double-1>", lambda e: self.play())

    # ---- the game -----------------------------------------------------------------------------------------------------------

    def clear(self):
        """Nothing shown, nothing waiting: the folder chosen is not a game."""
        self.car, self.types, self.phys, self.texts = None, [], {}, {}
        self.stats, self.records, self.disc, self.engine_for = None, {}, {}, None
        for c in self.strip.winfo_children():
            c.destroy()
        self.cards = {}
        self.view.show(None, None, None, None, None)
        for tree in (self.parts, self.pics, self.sounds):
            tree.delete(*tree.get_children())
        for box in (self.skin_box, self.kinds):
            for c in box.winfo_children():
                c.destroy()
        self.kind.set("")
        for w in (self.name, self.sub, self.torque_note, self.text_note, self.engine_info):
            w.configure(text="")
        for t in self.tiles.values():
            t.configure(text="–")
        for e, v, d in self.fields.values():
            v.set("")
            d.configure(text="")
        for e, v in self.text_vars.values():
            v.set("")

    def load(self):
        """A new load of the game: the cars' strip, their records; what was not written stays."""
        data = self.app.data()
        self.stats = st.Stats(data)
        self.records = {r.name: r for r in self.stats.records}
        orig = self.stats.gb_path + ".orig"
        self.disc = {r.name: r for r in ph.records(open(orig, "rb").read())} if os.path.exists(orig) else {}
        for c in self.strip.winfo_children():
            c.destroy()
        self.cards = {}
        k = getattr(self.app, "ui_scale", 1.0)
        for car in self.app.car_names:
            ct = carinfo.car_type(self.stats.records, car)
            short = ""
            if ct is not None:
                try:
                    texts, own = self.stats.texts(ct.name)
                    short = texts.get("short_name", "") if own else ""
                except Exception:       # a game without its texts: the folder's name alone
                    short = ""
            card = ttk.Frame(self.strip, style="Card.TFrame", padding=(10, 6), width=round(132 * k), height=round(60 * k))
            card.pack_propagate(False)
            name = ttk.Label(card, text=car, style="Card.TLabel")
            name.pack(anchor="w")
            sub = ttk.Label(card, text=short or " ", style="CardMuted.TLabel")
            sub.pack(anchor="w")
            dot = ttk.Label(card, text="●" if shell.changed(cli.car_file(data, car)) else "", style="CardDot.TLabel")
            dot.place(relx=1.0, x=-2, y=0, anchor="ne")
            for w in (card, name, sub, dot):
                w.bind("<Button-1>", lambda e, car=car: self.app.select_car(car))
            self.cards[car] = (card, name, sub, dot)
        self.filter(self.app.filters.get("Garage", ""))
        self.mark(self.car)

    def filter(self, text):
        text = text.upper()
        for card, *_ in self.cards.values():
            card.pack_forget()
        for car, (card, name, sub, dot) in self.cards.items():
            if not text or text in car.upper() or text in sub.cget("text").upper():
                card.pack(side="left", padx=(0, 6), pady=(0, 6))

    def mark(self, car):
        """The chosen car's card in the accent, in view on the strip."""
        for c, (card, name, sub, dot) in self.cards.items():
            on = "On" if c == car else ""
            card.configure(style="Card%s.TFrame" % on)
            name.configure(style="Card%s.TLabel" % on)
            sub.configure(style="CardMuted%s.TLabel" % on)
            dot.configure(style="CardDot%s.TLabel" % on)
        if car in self.cards and self.cards[car][0].winfo_ismapped():
            self.strip.update_idletasks()
            card = self.cards[car][0]
            total = max(1, self.strip.winfo_width())
            canvas = self.strip_outer.canvas
            left, right = canvas.xview()
            x0, x1 = card.winfo_x() / total, (card.winfo_x() + card.winfo_width()) / total
            if x0 < left or x1 > right:
                canvas.xview_moveto(max(0.0, x0 - 0.02))

    def paint(self, p):
        self.p = p
        self.view.set_background(p["gl"])
        self.torque.configure(background=p["bg"])
        self.draw_torque()
        if self.car and self.car in self.app.car_cache:
            self.fill_skins()

    # ---- one car ------------------------------------------------------------------------------------------------------------

    def show(self, car):
        self.car = car
        self.mark(car)
        if not car:
            self.view.show(None, None, None, None, None)
            return
        try:
            b = self.app.car_bits(car)
        except (OSError, SystemExit) as e:
            return self.app.say("%s: %s" % (car, e))
        self.view.show(car, b.geo, b.names, b.rgba_of, b.ctype, b.skin)
        self.fill_skins()
        self.app.show_parts(self.parts)
        self.fill_pictures()
        self.types = []
        if b.ctype is not None:
            self.types = [b.ctype.name] + ([b.ctype.name + "HP"] if b.ctype.name + "HP" in self.records else [])
        for c in self.kinds.winfo_children():
            c.destroy()
        if len(self.types) > 1:
            for t, label in zip(self.types, ("Normal", "HP version")):
                ttk.Radiobutton(self.kinds, text=label, value=t, variable=self.kind, style="Toolbutton",
                                command=self.fill_type).pack(side="left", padx=(0, 2))
        self.kind.set(self.types[0] if self.types else "")
        self.fill_type()
        self.engine_for = None
        self.tab_changed()

    def fill_skins(self):
        b = self.app.car_cache[self.car]
        self.app.fill_skins(self.skin_box, self.car, b, self.pick_skin, 52, 32, cols=10)

    def pick_skin(self, k):
        b = self.app.car_cache.get(self.car)
        if not b:
            return
        b.skin = k
        self.view.set_skin(k)
        self.fill_skins()
        self.app.shown.pop("Cars", None)

    def ctype(self):
        return self.kind.get() or None

    def fill_type(self):
        """The name, the figures, the physics and the texts of the car type shown (the car's own or its HP version)."""
        t = self.ctype()
        for e, v in self.text_vars.values():
            v.set("")
        if not t or t not in self.records:
            self.name.configure(text=self.car or "")
            self.sub.configure(text="no car type record")
            self.refresh()
            return
        texts, own = self.stats.texts(t)
        texts.update(self.texts.get(t, {}))
        self.own = own
        self.name.configure(text=(texts.get("full_name") if own or self.texts.get(t) else "") or self.car)
        vals = self.values(t)
        self.sub.configure(text=tr("%s · car type %s · class %s") % (self.car, t, vals.get("CarClass", "?")))
        for key, _, unit in FIGURES:
            self.tiles[key].configure(text=((texts.get(key) or "–") + tr(unit)) if own else "–")
        for key, (e, v) in self.text_vars.items():
            v.set(texts.get(key, ""))
            e.configure(style="Changed.TEntry" if key in self.texts.get(t, {}) else "TEntry")
        shared = [n for n in self.stats.shared_with(t) if n != t]
        note = "" if own else tr("This car type has no texts of its own and shows the first row's (the Corvette's), "
                                 "so a change here appears on every car without its own row.\n")
        if shared:
            note += tr("The same texts show for: %s.") % ", ".join(shared[:8])
        self.text_note.configure(text=note)
        disc = ph.read_values(self.disc[t].raw) if t in self.disc else None
        pend = self.phys.get(t, {})
        for name, (e, v, d) in self.fields.items():
            cur = vals[name]
            v.set("%g" % cur)
            e.configure(style="Changed.TEntry" if name in pend else "TEntry")
            d.configure(text=(tr("original %g") % disc[name]) if disc and abs(float(disc[name]) - float(cur)) > 1e-6 else "")
        self.draw_torque()
        self.refresh()

    def values(self, t):
        """The car type's physics as written, with what is not written yet over it."""
        vals = ph.read_values(self.records[t].raw)
        vals.update(self.phys.get(t, {}))
        return vals

    def draw_torque(self):
        c = self.torque
        c.delete("all")
        t = self.ctype()
        p = getattr(self, "p", None)
        if not t or t not in getattr(self, "records", {}) or p is None:
            return
        vals = self.values(t)
        tq = [float(vals["Torque%d" % k]) for k in range(9)]
        top = max(tq + [1e-6])
        c.update_idletasks()
        w, h = max(200, c.winfo_width()), 86
        gap, n = 6, len(tq)
        bw = (w - gap * (n - 1)) / n
        for k, q in enumerate(tq):
            x = k * (bw + gap)
            bh = max(2, (h - 16) * q / top)
            c.create_rectangle(x, h - 14 - bh, x + bw, h - 14, fill=p["accent"] if q == top else p["border"], outline="")
            c.create_text(x + bw / 2, h - 6, text="%.2f" % q, fill=p["muted"], font=("Segoe UI", 7))
        self.torque_note.configure(text=tr("idle %g · red line %g · max %g rpm") % (
            vals["IdleRPM"], vals["RedLineRPM"], vals["MaxRPM"]))

    def stage_phys(self, name):
        t = self.ctype()
        if not t or t not in self.records:
            return
        e, v, _ = self.fields[name]
        fmt = ph.BY_NAME[name][1]
        try:
            num = int(float(v.get())) if fmt in "ib" else float(v.get())
        except ValueError:
            self.app.say("%s: %s is not a number" % (name, v.get()))
            v.set("%g" % self.values(t)[name])
            return
        written = ph.read_values(self.records[t].raw)[name]
        pend = self.phys.setdefault(t, {})
        if abs(float(num) - float(written)) < 1e-6:
            pend.pop(name, None)
        elif pend.get(name) != num:
            pend[name] = num
        if not pend:
            self.phys.pop(t, None)
        e.configure(style="Changed.TEntry" if name in self.phys.get(t, {}) else "TEntry")
        if name.startswith("Torque") or name.endswith("RPM"):
            self.draw_torque()
        self.refresh()

    def stage_text(self, key):
        t = self.ctype()
        if not t or t not in self.records:
            return
        e, v = self.text_vars[key]
        written = self.stats.texts(t)[0].get(key, "")
        pend = self.texts.setdefault(t, {})
        if v.get() == written:
            pend.pop(key, None)
        else:
            pend[key] = v.get()
        if not pend:
            self.texts.pop(t, None)
        e.configure(style="Changed.TEntry" if key in self.texts.get(t, {}) else "TEntry")
        if key in dict((k, 1) for k, _, _ in FIGURES) or key == "full_name":
            texts = self.stats.texts(t)[0]
            texts.update(self.texts.get(t, {}))
            self.name.configure(text=texts.get("full_name") or self.car)
            for k, _, unit in FIGURES:
                self.tiles[k].configure(text=(texts.get(k) or "–") + unit)
        self.refresh()

    def refresh(self):
        """The marks under the tabs, and Write and Undo live only with something to write."""
        for c in self.chips.winfo_children():
            c.destroy()
        if not self.car:
            return
        data = self.app.data()
        chips = [("Model: changed", "warn") if shell.changed(cli.car_file(data, self.car)) else ("Model: original", "ok")]
        rels = {rel for rel, _, _ in self.pic_rows.values()}
        if rels:
            ch = any(shell.changed(os.path.join(data, r)) for r in rels)
            chips.append(("Textures: changed", "warn") if ch else ("Textures: original", "ok"))
        for t in self.types:
            label = "HP physics" if t.endswith("HP") and t != self.types[0] else "Physics"
            n = len(self.phys.get(t, {}))
            if n:
                chips.append((tr("%s: %d unsaved") % (tr(label), n), "warn"))
            elif t in self.disc and self.disc[t].raw != self.records[t].raw:
                chips.append((tr("%s: changed") % tr(label), "warn"))
            elif t == self.types[0] or t in self.disc:
                chips.append((tr("%s: original") % tr(label), "ok"))
            n = len(self.texts.get(t, {}))
            if n:
                chips.append((tr("%s: %d unsaved") % (tr("HP texts" if label == "HP physics" else "Texts"), n), "warn"))
        row = ttk.Frame(self.chips)
        row.pack(fill="x")
        width = 0
        for text, kind in chips:
            if width > 330:
                row = ttk.Frame(self.chips)
                row.pack(fill="x", pady=(4, 0))
                width = 0
            ttk.Label(row, text=text, style="ChipWarn.TLabel" if kind == "warn" else "ChipOk.TLabel").pack(
                side="left", padx=(0, 4))
            width += 7 * len(text) + 18
        pending = bool(self.phys or self.texts)
        self.write_b.configure(state="normal" if pending else "disabled")
        self.undo_b.configure(state="normal" if any(t in self.phys or t in self.texts for t in self.types) else
                              "disabled")

    def write(self):
        if not (self.phys or self.texts):
            return
        others = sorted((set(self.phys) | set(self.texts)) - set(self.types))
        if others and not messagebox.askyesno("Save", tr("Other cars have unsaved changes too (%s). Save them all?") %
                                              ", ".join(others)):
            return
        stats = st.Stats(self.app.data())
        try:
            langs, lines = set(), []
            for t, vals in self.texts.items():
                langs |= stats.set_texts(t, vals)
            for t, vals in self.phys.items():
                lines += stats.apply_physics(t, vals)
        except ValueError as e:
            return self.app.say("error: %s" % e)
        for l in lines:
            self.app.say(l)
        stats.write(langs, bool(lines))
        self.app.say("garage: saved %s%s" % (
            "physics of %s" % ", ".join(sorted(self.phys)) if self.phys else "",
            ("%stexts in %d languages" % ("; " if self.phys else "", len(langs))) if langs else ""))
        self.phys, self.texts = {}, {}
        self.app.load_game()

    def undo(self):
        for t in self.types:
            self.phys.pop(t, None)
            self.texts.pop(t, None)
        self.fill_type()

    # ---- pictures ----------------------------------------------------------------------------------------------------------

    def fill_pictures(self):
        self.pics.delete(*self.pics.get_children())
        self.pic_rows = {}
        self.pic.configure(image="", text="")
        if self.app.known is None:
            return
        pre = self.car.upper() + "_"
        for rel, buf, ts in self.app.known[2]:
            for i, t in enumerate(ts):
                if t.name.upper().startswith(pre):
                    iid = "%s|%d" % (rel, i)
                    self.pic_rows[iid] = (rel, t, buf)
                    self.pics.insert("", "end", iid=iid, text=t.name,
                                     values=("%dx%d" % (t.width, t.height), t.bpp))

    def show_picture(self):
        sel = self.pics.selection()
        if not sel:
            return
        rel, t, buf = self.pic_rows[sel[0]]
        rgba = tex.decode(t, buf)
        if rgba is None:
            self.pic.configure(image="", text="(shares another texture's pixels)")
            return
        self.pic_img = shell.thumb(rgba, 400, 150)
        self.pic.configure(image=self.pic_img, text="")

    def export_pictures(self, selected):
        rows = [self.pic_rows[i] for i in (self.pics.selection() if selected else self.pics.get_children())]
        if not rows:
            return self.app.say("select textures first")
        out = filedialog.askdirectory(title=tr("Export textures of %s to") % self.car, initialdir=self.app.settings.get("out"))
        if not out:
            return
        self.app.settings["out"] = out
        self.app.save()

        def work():
            for rel, t, buf in rows:
                rgba = tex.decode(t, buf)
                if rgba is not None:
                    tex.write_png(os.path.join(out, t.name + ".png"), rgba)
                    print(t.name)
        self.app.run("export %d textures of %s" % (len(rows), self.car), work)

    def import_pictures(self):
        pngs = filedialog.askopenfilenames(title=tr("PNGs for %s (matched by texture name)") % self.car,
                                           filetypes=[("PNG", "*.png")], initialdir=self.app.settings.get("out"))
        if not pngs:
            return
        by_name = {t.name.upper(): rel for rel, t, _ in self.pic_rows.values()}
        groups, strangers = {}, []
        for p in pngs:
            n = os.path.splitext(os.path.basename(p))[0].partition("@")[0].upper()
            if n in by_name:
                groups.setdefault(by_name[n], []).append(p)
            else:
                strangers.append(os.path.basename(p))
        if strangers:
            self.app.say("not textures of %s, skipped: %s" % (self.car, ", ".join(strangers)))
        if not groups:
            return
        ans = self.app.ask_sizes([t for _, t, _ in self.pic_rows.values()], [p for ps in groups.values() for p in ps])
        if ans is None:
            return
        resize, deep = ans
        game = self.app.game.get()

        def work():
            for rel, ps in groups.items():
                cli.cmd_import_textures(SimpleNamespace(game=game, file=rel, png=ps, dry_run=False, resize=resize,
                                                        bpp8=deep))

        def done(_):
            if self.app.tex_file.get() in groups:
                self.app.load_texture_file()
            self.app.pictures_changed()
        self.app.run("import %d PNGs for %s" % (sum(len(v) for v in groups.values()), self.car), work, done)

    # ---- the engine's sound bank, through the Sounds page ------------------------------------------------------------------

    def tab_changed(self):
        try:
            if self.nb.tab(self.nb.select(), "text") == tr("Engine sound") and self.engine_for != self.car:
                self.fill_engine()
        except tk.TclError:
            pass

    def fill_engine(self):
        self.engine_for = self.car
        self.sounds.delete(*self.sounds.get_children())
        bank = self.app.engine_bank(self.car) if self.car else None
        if not bank:
            self.engine_info.configure(text="No engine sound bank found for this car.")
            return
        import hp2sound
        users = hp2sound.engine_banks(self.app.data()).get(bank.upper(), [])
        so = self.app.page_objs["Sounds"]
        want = "Effects: %s" % bank
        if so.dirty and so.source.get() != want:
            self.engine_info.configure(text=(tr("%s. The Sounds page has unsaved changes in another bank; save or "
                                             "discard them there to hear this one.")) % bank)
            return
        if so.source.get() != want:
            so.source.set(want)
            so.open_source()
        self.engine_info.configure(text=tr("Bank %s, engine of %s. Replace its sounds on the Sounds page.")
                                   % (bank, ", ".join(users) or self.car))
        for iid in so.tree.get_children():
            self.sounds.insert("", "end", iid=iid, text=so.tree.item(iid, "text"),
                               values=(so.tree.item(iid, "values")[0], so.tree.item(iid, "values")[2]))

    def play(self):
        sel = self.sounds.selection()
        so = self.app.page_objs["Sounds"]
        if not sel or so.source.get() != "Effects: %s" % (self.app.engine_bank(self.car) or ""):
            return
        so.tree.selection_set(sel[0])
        so.play()

    def stop(self):
        self.app.page_objs["Sounds"].stop()
