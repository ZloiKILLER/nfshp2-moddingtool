"""Tools > Underground car: a car of another game (Underground 1 for now) in the place of an HP2 car (the game has exactly
64 car types and no free one), laid out as the garage: the other game's cars on a strip, the car in 3D under its name,
and one view that switches between the other game's car, the HP2 car it replaces and the result. The result stays in
the page until Save to game or Discard changes; nothing opens in a window of its own."""

import os
import threading
import tkinter as tk
from tkinter import filedialog, messagebox, ttk
from types import SimpleNamespace

import numpy as np

import hp2assets as cli
import hp2shell as shell
import hp2theme as theme
import hp2view as view
from hp2i18n import tr

SAFE = "BMWM5"
# the specs' fields: key, title; and the numbers they take
SPEC_FIELDS = (("bhp", "Power, bhp"), ("zero_to_60", "0-60 mph, s"), ("top_mph", "Top speed, mph"))
SPEC_RANGES = ((20, 2000), (1, 30), (50, 400))
SPEC_UNITS = {"bhp": "bhp", "zero_to_60": "s", "top_mph": "mph"}
SKINS = 9           # an HP2 car's skins; the converted car's are the other game's first nine paints


def stock_lods(root, car):
    """The levels of detail of a donor car's stock parts ('ABCD'), '' when it has none (a traffic car, a parts folder).
    Reads the car's GEOMETRY.BIN only, not its pictures."""
    import hp2donor as dn
    cdir = dn._ci(dn._ci(root, "CARS"), car)
    geo = dn._ci(cdir, "GEOMETRY.BIN") if cdir else None
    if not geo:
        return ""
    c = car.upper()
    lods = set()
    for s in dn.read_solids(open(geo, "rb").read()):
        n = s.name.upper()
        if len(s.pos) and n.startswith((c + "_BASE", c + "_KIT00_")) and n[-2:-1] == "_" and n[-1] in "ABCD":
            lods.add(n[-1])
    return "".join(sorted(lods))


def donor_scene(car, lod, paint):
    """(batches, triangles, ground z) of a donor car as its own game shows it: the stock parts at a level of detail (or
    its first), painted, with its wheels where its car record (or its arches) puts them."""
    import hp2convert as cv
    import hp2donor as dn
    lods = car.lods() or ["A"]
    lod = lod if lod in lods else lods[0]
    swatch = np.zeros((4, 4, 4), np.uint8)
    swatch[..., :3] = (np.clip(np.array(paint), 0, 1) * 255).astype(np.uint8)
    swatch[..., 3] = 255
    blank = np.full((2, 2, 4), (40, 50, 60, 140), np.uint8)
    # a lamp's glass: U1 shows it by its reflection (HEADLIGHTGLASS 1.27), which this view has not; a light sheen, lit
    # by the view's sun, stands in for it
    sheen = np.full((2, 2, 4), (215, 228, 240, 72), np.uint8)
    pkey = "paint%02x%02x%02x" % tuple(swatch[0, 0, :3])
    skin = car.skin(paint) if hasattr(car, "skin") else None      # the paint slot as U1 composes it
    # Advanced graphics (hp2u1look): each material's U1 light material; the paint's is the one its paint part names,
    # what U1 puts in place of CARSKIN; none found: DEFAULT
    lights = car.__dict__.setdefault("_paint_lights", None)
    if lights is None:
        try:
            lights = car._paint_lights = dn.paint_lights(car.root)
        except Exception:
            lights = car._paint_lights = {}
    default = dn.light_by_name(car.root, "DEFAULT")
    default = default.raw if default is not None else None
    key_paint = tuple(float(c) for c in paint)
    paint_lm = car.light(lights.get(key_paint)) or car.light(next(
        (h for rgb, h in lights.items() if np.allclose(rgb, key_paint, atol=1e-3)), None))

    def raw(lm):
        return lm.raw if lm is not None and lm.raw else default

    def material(h, light, flags):
        """(key, picture, mode, vertex colour, U1 look): glass see-through over what is behind it, every other picture
        solid and cut by its alpha (a wheel's or a grille's see-through texels are holes, not glass); the colour is
        U1's light material's (RUBBER, INTERIOR, WINDOWMASK darken the picture), 0.5 the picture as it is. The U1
        look: the light material's floats, the strip's flags (0x100 reflects, 0x80 lit) and, for a lamp's glass, the
        picture U1 draws there."""
        rgba, kind = car.picture(h)
        fl = 0x180 if flags is None else flags & 0x180
        tag = "/%03X" % fl
        lm = car.light(light)
        tint = car.tint(light)
        colour = None if tint is None else tuple(0.5 * float(c) for c in tint)
        if kind == "paint":
            return pkey + tag, (skin if skin is not None else swatch), "cut", colour, {"light": raw(paint_lm), "flags": fl}
        if kind == "glass":
            return ("lampglass%08X" % (h or 0) + tag, sheen, "blend", None,
                    {"light": raw(lm), "rgba": rgba, "key": "u1glass%08X" % (h or 0), "flags": fl})
        if rgba is None:
            # glass whose picture U1 binds at run time: a window's slot (WINDOW_FRONT ...; the Skyline's headlamp glass
            # takes it too) gets GLOBALB's WINDOW or WINDOW2, drawn so in Advanced; Basic: the material's own colour
            win = car.window_picture(h) if hasattr(car, "window_picture") else None
            u1 = {"light": raw(lm), "rgba": win, "flags": fl}
            wname = dn.U1_WINDOW_SLOTS.get(h) if win is not None else None
            if wname:
                u1["key"] = "u1" + wname
            return "glass%08X" % (light or 0) + ("/" + wname if wname else "") + tag, blank, "blend", colour, u1
        mode = "blend" if lm is not None and cv._glass(lm.name) else "cut"
        return "%08X/%s/%08X" % (h or 0, mode, light or 0) + tag, rgba, mode, colour, {"light": raw(lm), "flags": fl}

    def mesh(pos, normal, uv, mats):
        """One mesh per material: each its own vertex colour."""
        for texture, idx, light, flags in mats:
            key, rgba, mode, colour, u1 = material(texture, light, flags)
            col = None if colour is None else np.tile(np.array(colour + (1.0,), np.float32), (len(pos), 1))
            meshes.append((pos, normal, uv, col, [(key, rgba, np.asarray(idx).reshape(-1), mode, u1)]))

    meshes = []
    for s in car.stock_parts(lod):
        mesh(s.pos, s.normal, s.uv, [(m.texture, m.indices, m.light, m.flags) for m in s.materials])
    ground = None
    w = car.wheel(lod) or car.wheel(lods[0])
    own = dn.car_wheels(car.root, car.car)
    if own:
        spots = [(x, y, z, r) for x, y, z, r, _ in own]
    else:
        xf, xr, half, zc, r, _ = cv.estimate_wheels(car.stock_parts(lods[0]), car.wheel(lods[0]))
        spots = [(xf, half, zc, r), (xf, -half, zc, r), (xr, -half, zc, r), (xr, half, zc, r)]
    # the wheel's and the brake's strips keep their flags by (picture, light material)
    wflags = {}
    for part in (w, car.brake(lod)):
        for m in (getattr(part, "materials", None) or []):
            wflags.setdefault((m.texture, m.light), m.flags)
    if w is not None:
        wf = cv.wheel_frame(w, car)
        p0 = wf.pos - wf.centre
        brake = car.brake(lod)
        for x, y, z, r in spots:
            p, n = p0.copy(), wf.normal.copy()
            turn = (y > 0) != wf.outer_plus     # the wheel's outer face out on either side: turned round, not mirrored
            if turn:
                p[:, :2] *= -1
                n[:, :2] *= -1
            p += (x, y, z)
            mesh(p, n, wf.uv, [(t, idx, light, wflags.get((t, light))) for t, idx, disc, light in wf.mats])
            if brake is not None:
                # the stock brake behind the spokes, on the inner side (mirrored where the wheel was turned round)
                bp, bn, buv, bmats = cv.brake_arrays(brake, wf, car, mirror_y=turn)
                mesh(bp + (x, y, z), bn, buv, [(t, idx, light, wflags.get((t, light))) for t, idx, disc, light in bmats])
        ground = min(z - r for x, y, z, r in spots)
    batches, tris = view.mesh_batches(meshes)
    return batches, tris, ground


class DonorPage:
    def __init__(self, app, nb):
        self.app = app
        self.k = getattr(app, "ui_scale", 1.0)
        self.root = None            # the other game's folder
        self.game = None
        self.lods = {}              # car -> its stock parts' levels of detail
        self.cards = {}
        self.donor = None           # the hp2donor.DonorCar shown
        self.paints = []            # [(r, g, b)] the other game's first nine paints: the converted car's skins 1..9
        self.skin = 1
        self.before = {}            # target -> the HP2 car as the game has it (geo, names, rgba_of, ctype, skins)
        self.result = None          # the conversion not saved yet
        self.hp = set()             # the car types with an HP version
        self.scan_gen = 0
        self.thumbs = {}
        f = ttk.Frame(nb)
        nb.add(f, text="Underground car")

        # the other game's folder
        top = self.top = ttk.Frame(f)
        top.pack(fill="x")
        ttk.Button(top, text="Change folder…", command=self.browse).pack(side="right", padx=(10, 0))
        self.where = shell.autowrap(ttk.Label(top, text="", style="Muted.TLabel", justify="left"))
        self.where.pack(side="left", fill="x", expand=True)
        # its cars
        self.strip_outer, self.strip = shell.scrollable(f, horizontal=True)
        self.strip_outer.pack(fill="x", pady=(8, 0))
        body = self.body = ttk.Frame(f)
        body.pack(fill="both", expand=True, pady=(10, 0))

        # the right-hand column: what it replaces, how, and the result
        side = self.side = shell.Side(body, self.k)
        side.restore(self.restore)
        side.head("REPLACES")
        self.target = ttk.Combobox(side, state="readonly")
        self.target.pack(fill="x", pady=2)
        self.target.bind("<<ComboboxSelected>>", lambda e: self.options_changed())
        self.target_note = side.note("")
        side.head("SIZE")
        self.fit = tk.StringVar(value="real")
        self.fit_b = {}
        for value in ("real", "fit"):
            self.fit_b[value] = ttk.Radiobutton(side, text=value, value=value, variable=self.fit,
                                                command=self.options_changed)
            self.fit_b[value].pack(anchor="w")
        side.head("COPY")
        self.wheels = tk.BooleanVar(value=True)
        self.lights = tk.BooleanVar(value=True)
        ttk.Checkbutton(side, text="Wheels and tyres", variable=self.wheels,
                        command=self.options_changed).pack(anchor="w")
        ttk.Checkbutton(side, text="Lights", variable=self.lights, command=self.options_changed).pack(anchor="w")
        # its engine's loops in a bank of its own, the pitch fitted to HP2's engine (hp2u1engine)
        self.engine = tk.BooleanVar(value=True)
        ttk.Checkbutton(side, text="Engine sound", variable=self.engine, command=self.options_changed).pack(anchor="w")
        # the car select's name picture and maker's badge, and the names in the texts, from its game's own
        self.menu = tk.BooleanVar(value=True)
        ttk.Checkbutton(side, text="Menu name and logo", variable=self.menu,
                        command=self.options_changed).pack(anchor="w")
        # its specs on the car select (all six languages, the HP version's too): the real car's, in fields to correct
        self.specs_on = tk.BooleanVar(value=True)
        ttk.Checkbutton(side, text="Menu stats", variable=self.specs_on,
                        command=self.options_changed).pack(anchor="w")
        # one row: power, 0-60 and top speed, each a field and its unit (the column does not scroll)
        row = ttk.Frame(side)
        row.pack(fill="x", padx=(22, 0), pady=(1, 0))
        self.spec_vars, self.spec_entries = {}, []
        for key, title in SPEC_FIELDS:
            v = tk.StringVar()
            e = ttk.Entry(row, textvariable=v, width=3, justify="right")
            e.pack(side="left")
            e.bind("<KeyRelease>", self.specs_edited)
            ttk.Label(row, text=SPEC_UNITS[key], style="Muted.TLabel").pack(side="left", padx=(2, 5))
            shell.Tip(e, title)
            self.spec_vars[key] = v
            self.spec_entries.append(e)
        # its tyres, mass, suspension, gearbox and engine (the torque scaled to the replaced car's per tonne); only
        # with its own size: scaled to the other car's wheels, its mass and size would not be its body's
        self.physics = tk.BooleanVar(value=False)
        self.physics_b = ttk.Checkbutton(side, text="Physics", variable=self.physics, command=self.options_changed)
        self.physics_b.pack(anchor="w")
        side.head("RESULT")
        self.convert_b = side.button("Convert", self.convert, accent=True)
        row = ttk.Frame(side)
        row.pack(fill="x", pady=2)
        self.discard_b = ttk.Button(row, text="Discard", command=self.discard)
        self.discard_b.pack(side="right", padx=(4, 0))
        self.save_b = ttk.Button(row, text="Save to game", command=self.save)
        self.save_b.pack(side="left", fill="x", expand=True)
        self.state = side.note("")

        # the car: name, which car the view shows, the view, the skins
        left = ttk.Frame(body)
        left.pack(side="left", fill="both", expand=True)
        self.left = left
        namerow = ttk.Frame(left)
        namerow.pack(fill="x")
        self.name = ttk.Label(namerow, text="", style="Big.TLabel")
        self.name.pack(side="left", anchor="w")
        # the result's name as the car select will show it, and its full name in the texts
        self.menu_pic = ttk.Label(namerow, style="Muted.TLabel")
        self.menu_pic.pack(side="right", anchor="e")
        self.menu_pic_img = None
        self.sub = ttk.Label(left, text="", style="Muted.TLabel")
        self.sub.pack(anchor="w")
        modes = ttk.Frame(left)
        modes.pack(anchor="w", pady=(6, 0))
        self.mode = tk.StringVar(value="donor")
        self.mode_b = {}
        for value in ("donor", "before", "after"):
            b = ttk.Radiobutton(modes, text=value, value=value, variable=self.mode, style="Toolbutton",
                                command=lambda: self.show(keep_camera=True))
            b.pack(side="left", padx=(0, 2))
            self.mode_b[value] = b
        self.view = view.CarView(left, hint=False)
        self.view.pack(fill="both", expand=True, pady=(10, 6))
        skins = ttk.Frame(left)
        skins.pack(fill="x")
        ttk.Label(skins, text="SKIN", style="Head.TLabel").pack(side="left", anchor="n", padx=(0, 10), pady=(10, 0))
        self.skin_box = ttk.Frame(skins)
        self.skin_box.pack(side="left")
        # no folder yet, or not a game this page reads: one line and one button instead of the car
        self.empty = ttk.Frame(body)
        self.empty_text = ttk.Label(self.empty, text="", style="Title.TLabel")
        self.empty_text.pack(pady=(80, 10))
        ttk.Button(self.empty, text="Select folder…", style="Accent.TButton", command=self.browse).pack()
        self.body_parts = (side, left)
        app.theme.on_apply(self.paint)
        self.buttons()

    # ---- the other game ----------------------------------------------------------------------------------------------------

    def browse(self):
        d = filedialog.askdirectory(title="The Need for Speed Underground folder (the one with speed.exe)")
        if d:
            self.open(d, walk=True)

    def open(self, d, walk=False):
        """The other game in folder d (or, walk=True, in a folder under it): its cars on the strip once they are read."""
        import hp2donor as dn
        root = None
        if d and os.path.isdir(d):
            root = d if dn.detect_game(d) else (dn.find_game_root(d) if walk else None)
        self.scan_gen += 1
        self.lods = {}
        if self.result is not None:
            self.drop("%s as %s dropped: another folder was opened" % (self.result.donor, self.result.target))
        self.donor = None
        self.fill_cards()
        if not root:
            self.root = self.game = None
            self.empty_page("Select your Need for Speed Underground folder (the one with speed.exe)" if not d else
                            tr("No Need for Speed Underground in %s") % d)
            return
        game = dn.detect_game(root)
        if game not in dn.GAMES:
            self.root = self.game = None
            self.empty_page(tr("That folder holds %s: only Underground can be read for now") % game)
            return
        self.root, self.game = root, game
        self.app.settings["donor"] = root
        self.app.save()
        self.where.configure(text=tr("%s in %s: reading its cars…") % (game, root))
        self.empty_page(None)
        gen = self.scan_gen
        cars = dn.list_cars(root)

        def scan():
            found = {}
            for c in cars:
                try:
                    found[c] = stock_lods(root, c)
                except Exception:       # a damaged folder: left out
                    found[c] = ""
            try:
                paints = [rgb for _, rgb in dn.paints(root)][:SKINS]
            except Exception:
                paints = []
            self.app.q.put(lambda: self.scanned(gen, found, paints))
        threading.Thread(target=scan, daemon=True).start()

    def scanned(self, gen, found, paints):
        if gen != self.scan_gen:
            return
        import hp2convert as cv
        self.lods = {c: l for c, l in found.items() if l}
        self.paints = paints if len(paints) >= SKINS else cv.PAINTS
        left = len(found) - len(self.lods)
        self.where.configure(text=tr("%s in %s · %d cars%s · experimental") % (
            self.game, self.root, len(self.lods),
            "" if not left else tr(" (%d traffic cars and part folders left out)") % left))
        self.fill_cards()
        last = self.app.settings.get("donor_car")
        if last in self.lods:
            self.pick(last)
        elif self.lods:
            self.pick(sorted(self.lods)[0])

    def empty_page(self, text):
        """The page without a car: text, or None to show the car again."""
        side, left = self.body_parts
        if text:
            self.where.configure(text="")
            for w in (side, left, self.top, self.strip_outer):
                w.pack_forget()
            self.empty_text.configure(text=text)
            self.empty.pack(fill="both", expand=True)
            self.donor = None
        else:
            self.empty.pack_forget()
            if not self.top.winfo_manager():
                self.top.pack(fill="x", before=self.body)
                self.strip_outer.pack(fill="x", pady=(8, 0), before=self.body)
            side.pack(side="right", fill="y")
            left.pack(side="left", fill="both", expand=True)
        if hasattr(self.app, "update_head") and getattr(self.app, "pages", None) is not None and \
                self.app.pages.current == "Underground car":
            self.app.update_head()

    # ---- the strip -----------------------------------------------------------------------------------------------------------

    def fill_cards(self):
        for c in self.strip.winfo_children():
            c.destroy()
        self.cards = {}
        k = self.k
        for car in sorted(self.lods):
            card = ttk.Frame(self.strip, style="Card.TFrame", padding=(10, 6), width=round(132 * k),
                             height=round(60 * k))
            card.pack_propagate(False)
            name = ttk.Label(card, text=car, style="Card.TLabel")
            name.pack(anchor="w")
            sub = ttk.Label(card, text=self.game or "", style="CardMuted.TLabel")
            sub.pack(anchor="w")
            for w in (card, name, sub):
                w.bind("<Button-1>", lambda e, car=car: self.pick(car))
            self.cards[car] = (card, name, sub)
        self.filter(self.app.filters.get("Underground car", "") if hasattr(self.app, "filters") else "")
        self.mark()

    def filter(self, text):
        text = text.upper()
        for card, *_ in self.cards.values():
            card.pack_forget()
        for car, (card, name, sub) in self.cards.items():
            if not text or text in car:
                card.pack(side="left", padx=(0, 6), pady=(0, 6))

    def mark(self):
        car = self.donor.car if self.donor else None
        for c, (card, name, sub) in self.cards.items():
            on = "On" if c == car else ""
            card.configure(style="Card%s.TFrame" % on)
            name.configure(style="Card%s.TLabel" % on)
            sub.configure(style="CardMuted%s.TLabel" % on)

    # ---- one car -------------------------------------------------------------------------------------------------------------

    def pick(self, car):
        import hp2donor as dn
        if self.donor is not None and self.donor.car == car:
            return
        if self.result is not None:
            self.drop("%s as %s was dropped: another car was chosen" % (self.result.donor, self.result.target))
        try:
            self.donor = dn.DonorCar(self.root, car, self.game)
        except (SystemExit, ValueError, OSError) as e:
            self.donor = None
            self.app.say("%s: %s" % (car, e))
            return
        self.app.settings["donor_car"] = car
        self.app.save()
        self.fill_specs()
        self.mark()
        self.mode.set("donor")
        self.show(keep_camera=False)

    def fill_specs(self):
        """The fields from the car's real specs (empty when the table has none: then they stay the replaced car's)."""
        sp = self.donor.specs() if self.donor is not None and hasattr(self.donor, "specs") else None
        for key, _ in SPEC_FIELDS:
            v = sp.get(key) if sp else None
            self.spec_vars[key].set("" if v is None else ("%.1f" % v if key == "zero_to_60" else "%d" % v))

    def specs_edited(self, _e=None):
        if self.result is not None:
            self.options_changed()

    def read_specs(self):
        """{key: number} from the fields, None when the specs stay; raises ValueError with what is wrong."""
        if not self.specs_on.get():
            return None
        texts = {k: self.spec_vars[k].get().strip().replace(",", ".") for k, _ in SPEC_FIELDS}
        if not any(texts.values()):
            return None
        out = {}
        for (key, title), (lo, hi) in zip(SPEC_FIELDS, SPEC_RANGES):
            try:
                v = float(texts[key])
            except ValueError:
                raise ValueError("%s: a number, please" % title)
            if not lo <= v <= hi:
                raise ValueError("%s: from %g to %g" % (title, lo, hi))
            out[key] = round(v, 1) if key == "zero_to_60" else int(round(v))
        return out

    def options_changed(self):
        if self.result is not None:
            self.drop("%s as %s was dropped: the choices changed, press Convert again" % (
                self.result.donor, self.result.target))
        else:
            self.buttons()
            self.show(keep_camera=True)

    def show(self, keep_camera=True):
        """The view, the name over it and the skins for the car the mode picks."""
        mode = self.mode.get()
        target = self.target.get()
        if mode == "after" and self.result is None:
            mode = "donor"
        if mode == "before" and not target:
            mode = "donor"
        self.mode.set(mode)
        self.buttons()
        if self.donor is None:
            self.view.show(None, None, None, None, None)
            self.name.configure(text="")
            self.sub.configure(text="")
            self.fill_skins()
            return
        if mode == "donor":
            paint = self.paints[(self.skin - 1) % len(self.paints)] if self.paints else (0.55, 0.05, 0.05)
            car = self.donor
            self.view.show_mesh(("donor", car.car, self.skin), lambda lod: donor_scene(car, lod, paint),
                                keep_camera=keep_camera)
            self.name.configure(text=car.car)
            self.sub.configure(text=tr("%s · as its game shows it, in paint %d") % (car.game, self.skin))
        elif mode == "before":
            b = self.original(target)
            if b is None:
                self.mode.set("donor")
                return self.show(keep_camera)
            skin = self.skin if self.skin in b.skins else b.skins[0]
            self.view.show(target, b.geo, b.names, b.rgba_of, b.ctype, skin, keep_camera=keep_camera)
            self.name.configure(text=target)
            self.sub.configure(text="HP2 · the car it replaces, as the game has it")
        else:
            r = self.result
            skin = self.skin if self.skin in r.skins else r.skins[0]
            self.view.show(r.target, r.res.geo_after, r.names, r.rgba_of, r.ctype, skin, keep_camera=keep_camera)
            self.name.configure(text="%s as %s" % (r.donor, r.target))
            self.sub.configure(text=tr("Result, not saved yet · %s") % r.how)
        self.fill_skins()
        self.show_menu_name()
        if hasattr(self.app, "update_head") and self.app.pages.current == "Underground car":
            self.app.update_head()

    def show_menu_name(self):
        """Right of the result's title: its name picture as the car select shows it (white on its dark), and the full
        name the texts now give."""
        r = self.result
        logo = r.res.menu_logo if r is not None and self.mode.get() == "after" else None
        if logo is None:
            self.menu_pic.configure(image="", text="")
            self.menu_pic_img = None
            return
        from PIL import Image, ImageTk
        import hp2convert as cv
        c = cv._content(logo)
        ph = int(34 * self.k)                       # the picture's height in the row
        pw = max(1, int(round(c.shape[1] * ph / c.shape[0])))
        pic = Image.fromarray(c, "RGBA").resize((pw, ph), Image.Resampling.LANCZOS)
        chip = Image.new("RGBA", (pw + 16, ph + 12), (14, 15, 18, 255))
        chip.alpha_composite(pic, (8, 6))
        self.menu_pic_img = ImageTk.PhotoImage(chip)
        self.menu_pic.configure(image=self.menu_pic_img, text=tr("in the menus: ") + r.res.menu_name
                                if r.res.menu_name else "", compound="right")

    def original(self, target):
        """The HP2 car as the game's original files have it (an earlier conversion may be in the game now)."""
        if target in self.before:
            return self.before[target]
        import hp2car as carinfo
        import hp2core as core
        data = self.app.data()
        try:
            gpath = cli.car_file(data, target)
            geo = core.read_geometry(open(gpath + ".orig" if os.path.exists(gpath + ".orig") else gpath, "rb").read())
            tpath = os.path.join(data, cli.CAR_TEXTURES)
            override = {cli.CAR_TEXTURES: open(tpath + ".orig", "rb").read()} if os.path.exists(tpath + ".orig") else None
            if self.app.known is None:
                self.app.known = cli.texture_names(data)
            names, rgba_of = cli.car_pictures(data, target, override, known=self.app.known)
            gb = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
            ctype = carinfo.car_type(carinfo.car_type_records(
                open(gb + ".orig" if os.path.exists(gb + ".orig") else gb, "rb").read()), target)
            skins = carinfo.skins(target, names.values()) or [1]
        except (OSError, SystemExit, ValueError) as e:
            self.app.say("%s: %s" % (target, e))
            return None
        b = self.before[target] = SimpleNamespace(geo=geo, names=names, rgba_of=rgba_of, ctype=ctype, skins=skins)
        return b

    # ---- the skins ---------------------------------------------------------------------------------------------------------

    def skin_picture(self, k):
        """The picture of skin k for the car shown: the paint's colour, or the skin texture."""
        mode = self.mode.get()
        if mode == "donor":
            if not self.paints:
                return None
            c = np.clip(np.array(self.paints[(k - 1) % len(self.paints)]), 0, 1)
            px = np.zeros((32, 52, 4), np.uint8)
            px[..., :3] = (c * 255).astype(np.uint8)
            px[..., 3] = 255
            return px
        if mode == "before":
            b = self.original(self.target.get())
            return b.rgba_of("%s_SKIN%d" % (self.target.get().upper(), k)) if b else None
        r = self.result
        return r.rgba_of("%s_SKIN%d" % (r.target.upper(), k)) if r else None

    def skin_list(self):
        mode = self.mode.get()
        if self.donor is None:
            return []
        if mode == "donor":
            return list(range(1, SKINS + 1)) if self.paints else []
        if mode == "before":
            b = self.original(self.target.get())
            return b.skins if b else []
        return self.result.skins if self.result else []

    def fill_skins(self):
        for c in self.skin_box.winfo_children():
            c.destroy()
        p = self.app.theme.p
        if not p:
            return
        mode = self.mode.get()
        w, h = 52, 32
        for i, k in enumerate(self.skin_list()):
            key = (mode, self.target.get() if mode == "before" else id(self.result) if mode == "after" else
                   self.donor.car, k)
            if key not in self.thumbs:
                rgba = self.skin_picture(k)
                self.thumbs[key] = shell.thumb(rgba, w, h) if rgba is not None else None
            on = k == self.skin
            ring = tk.Frame(self.skin_box, background=p["accent"] if on else p["border"], padx=2, pady=2,
                            cursor="hand2")
            ring.grid(row=0, column=i, padx=(0, 5), pady=(0, 5), sticky="w")
            img = self.thumbs[key]
            lab = tk.Label(ring, image=img, text="" if img else str(k), width=w if img else 4, height=h if img else 1,
                           borderwidth=0, background=p["panel"], foreground=p["fg"])
            lab.pack()
            num = tk.Label(ring, text=str(k), font=(theme.FONT, 7), borderwidth=0,
                           background=p["accent"] if on else p["border"],
                           foreground=p["accentfg"] if on else p["fg"])
            num.place(relx=1.0, rely=1.0, anchor="se")
            for wdg in (ring, lab, num):
                wdg.bind("<Button-1>", lambda e, k=k: self.pick_skin(k))

    def pick_skin(self, k):
        self.skin = k
        if self.mode.get() == "donor":
            self.show(keep_camera=True)
        else:
            self.view.set_skin(k)
            self.fill_skins()

    def paint(self, p):
        self.view.set_background(p["gl"])
        self.thumbs = {}
        self.fill_skins()

    # ---- convert, save, discard, restore ---------------------------------------------------------------------------------------

    def buttons(self):
        """The view's three cars and the column's buttons as far as there is something to show and to save."""
        target = self.target.get() or tr("HP2 car")
        has = self.result is not None
        self.mode_b["donor"].configure(text=self.donor.game if self.donor else "Underground")
        self.mode_b["before"].configure(text=tr("%s original") % target)
        self.mode_b["after"].configure(text="Result")
        self.mode_b["before"].state(["!disabled"] if self.donor and self.target.get() else ["disabled"])
        self.mode_b["after"].state(["!disabled"] if has else ["disabled"])
        busy = getattr(self, "converting", False)
        self.convert_b.configure(text="Converting…" if busy else "Convert again" if has else "Convert",
                                 style="TButton" if has else "Accent.TButton")
        self.convert_b.state(["disabled"] if busy or not (self.donor and self.target.get()) else ["!disabled"])
        self.save_b.configure(style="Accent.TButton" if has else "TButton")
        for b in (self.save_b, self.discard_b):
            b.state(["!disabled"] if has else ["disabled"])
        if busy:
            text = tr("Converting: about 15 seconds.")
        elif has:
            text = tr("Saving writes %s.") % ", ".join(self.result.files_shown)
        elif self.donor:
            text = tr("Horn, wipers and scuffs stay %s's." if self.engine.get() else
                      "Engine sound, wipers and scuffs stay %s's.") % target
        else:
            text = ""
        self.state.configure(text=text)
        self.target_note.configure(text=(
            "The safest slot: nothing unlocks it and the game never names it." if target == SAFE else
            "The HP version uses the same model and changes too." if target in self.hp else
            tr("%s's own slot: where the game uses it, this car shows instead.") % target))
        self.fit_b["real"].configure(text="Original size (wheels move)")
        self.fit_b["fit"].configure(text=tr("Fit to %s's wheels") % target)
        own_size = self.fit.get() == "real"
        self.physics_b.configure(text="Physics" if own_size else "Physics (original size only)")
        self.physics_b.state(["!disabled"] if own_size else ["disabled"])
        # the specs' fields take nothing while the specs stay the replaced car's
        for e in self.spec_entries:
            e.state(["!disabled"] if self.specs_on.get() else ["disabled"])

    def convert(self):
        import hp2car as carinfo
        import hp2convert as cv
        car, target = self.donor, self.target.get()
        if car is None or not target:
            return
        if self.app.busy:
            return self.app.say("busy: wait for the current job to finish")
        data = self.app.data()
        try:
            specs = self.read_specs()
        except ValueError as e:
            return self.app.say("specs: %s" % e)
        opts = cv.Options(fit=self.fit.get(), donor_wheels=self.wheels.get(), lights=self.lights.get(),
                          physics=self.physics.get() and self.fit.get() == "real", menu=self.menu.get(), specs=specs,
                          engine=self.engine.get())
        how = ", ".join(["original size" if opts.fit == "real" else "fit to the wheels"] +
                        (["wheels"] if opts.donor_wheels else []) + (["lights"] if opts.lights else []) +
                        (["physics"] if opts.physics else []) + (["engine sound"] if opts.engine else []) +
                        (["menu name"] if opts.menu else []) +
                        (["menu stats"] if opts.specs else []))
        import hp2text as tx
        shared = [os.path.join(data, cli.CAR_TEXTURES), os.path.join(data, "GLOBAL", "GLOBALB.BUN"),
                  os.path.join(data, cv.FRONTB), os.path.join(data, "index.txt")] + [
            tx.lang_path(data, l) for l in tx.LANGUAGES]

        def work():
            stamp = {p: os.path.getmtime(p) for p in shared if os.path.exists(p)}
            res = cv.convert(data, target, car, opts)
            names, rgba_of = cli.car_pictures(data, target, {cli.CAR_TEXTURES: res.tex_bytes})
            ctype = carinfo.car_type(carinfo.car_type_records(res.globalb_bytes), target) if res.globalb_bytes \
                else cli.car_type_of(data, target)
            parts = ["model", "skins"] + (["lights"] if opts.lights else []) + (
                ["wheels", "physics"] if res.globalb_bytes and opts.physics else
                ["wheels"] if res.globalb_bytes else [])
            if any(p.endswith(cv.FRONTB) for p in res.more):
                parts.append("name picture")
            texts = (["names"] if opts.menu else []) + (["specs"] if opts.specs else [])
            if any(p.endswith(".lang") for p in res.more):
                parts.append(texts)
            if res.engine:
                parts.append("engine sound")
            if res.collision is not None:
                parts.append("collision")

            def say(t):     # English for the log, t = tr for the window
                ps = [t(" and ").join(t(w) for w in p) + t(" in the texts") if isinstance(p, list) else t(p)
                      for p in parts]
                return [t("%s's %s and %s") % (target, ", ".join(ps[:-1]), ps[-1])]
            return SimpleNamespace(res=res, donor=car.car, target=target, how=how, names=names, rgba_of=rgba_of,
                                   ctype=ctype, skins=carinfo.skins(target, names.values()) or [1], stamp=stamp,
                                   files=say(lambda w: w), files_shown=say(tr))

        def done(r):
            self.converting = False
            if r is None or self.donor is None or self.donor.car != r.donor or self.target.get() != r.target:
                self.buttons()
                return
            self.result = r
            self.mode.set("after")
            self.show(keep_camera=True)
            self.app.say("%s as %s: shown as the result; Save to game writes it" % (r.donor, r.target))
        self.converting = True
        self.buttons()
        self.app.run("convert %s into %s" % (car.car, target), work, done)

    def save(self):
        r = self.result
        if r is None:
            return
        if self.app.busy:
            return self.app.say("busy: wait for the current job to finish")
        data = self.app.data()
        moved = [p for p, t in r.stamp.items() if os.path.exists(p) and os.path.getmtime(p) != t]
        if moved:
            self.drop("%s changed since the conversion: press Convert again" % ", ".join(
                os.path.relpath(p, data) for p in moved))
            return

        def work():
            cli.replace_file(cli.car_file(data, r.target), r.res.geo_bytes)
            cli.replace_file(os.path.join(data, cli.CAR_TEXTURES), r.res.tex_bytes)
            if r.res.globalb_bytes:
                cli.replace_file(os.path.join(data, "GLOBAL", "GLOBALB.BUN"), r.res.globalb_bytes)
            for path, b in r.res.more.items():
                cli.replace_file(path, b)
            print("saved %s as %s: %s (originals kept as .orig)" % (r.donor, r.target, ", ".join(r.files)))
        self.result = None
        self.before.pop(r.target, None)
        self.app.run("save %s as %s" % (r.donor, r.target), work, lambda _: self.app.load_game())

    def discard(self):
        if self.result is not None:
            self.drop("%s as %s discarded" % (self.result.donor, self.result.target))

    def drop(self, why):
        self.result = None
        self.thumbs = {k: v for k, v in self.thumbs.items() if k[0] != "after"}
        if self.mode.get() == "after":
            self.mode.set("donor")
        self.show(keep_camera=True)
        self.app.say(why)

    def restore(self):
        import hp2convert as cv
        target = self.target.get()
        if not target or self.app.busy:
            return
        if not messagebox.askyesno("Restore original", (
                tr("Put %s back as the game has it?\n\nIts model and collision, its skins and lights in CARS/TEXTURES.tex, its "
                "wheels and physics in GLOBALB.BUN, and its name pictures, names and specs in the menus go back to the "
                "original. Other cars are not touched.") % target)):
            return
        data = self.app.data()

        def work():
            out = cv.restore_car(data, target)
            for path, b in out.items():
                cli.replace_file(path, b)
            print("%s: %s" % (target, "put back as the game has it (%s)" % ", ".join(
                os.path.relpath(p, data) for p in out) if out else "already as the game has it"))
        if self.result is not None and self.result.target == target:
            self.drop("%s as %s discarded" % (self.result.donor, target))
        self.app.run("restore %s" % target, work, lambda _: self.app.load_game())

    # ---- a new load of the game -----------------------------------------------------------------------------------------------

    def clear(self):
        """No HP2 car to put it in: the folder chosen is not a game. The other game's car stays."""
        self.target["values"] = []
        self.target.set("")
        self.before = {}
        if self.result is not None:
            self.drop("%s as %s dropped: the game folder changed" % (self.result.donor, self.result.target))

    def load(self, targets, types=()):
        """targets: the HP2 cars by folder; types: the car type names (BMWM5HP is BMWM5's HP version). A result not
        saved is dropped: the game's files may have changed."""
        self.hp = {t[:-2].upper() for t in types if t.upper().endswith("HP")}
        cur = self.target.get()
        self.target["values"] = targets
        if cur not in targets:
            self.target.set(SAFE if SAFE in targets else (targets[0] if targets else ""))
        self.before = {}
        if self.result is not None:
            self.drop("%s as %s dropped: the game was read again" % (self.result.donor, self.result.target))
        if self.root is None:
            self.open(self.app.settings.get("donor", ""), walk=True)
        else:
            self.show(keep_camera=True)

    def head_item(self):
        """(item, chip) for the head: the car shown, and whether a result waits to be saved."""
        if self.result is not None:
            return "%s as %s" % (self.result.donor, self.result.target), ("not saved", "warn")
        return (self.donor.car if self.donor else ""), None
