"""The Experimental tab: a car of a later game (Underground 1 for now) put in the place of an HP2 car (the game has exactly
64 car types and no free one), and a car's characteristics as the menus show them, with the physics behind them."""

import glob
import os
import tkinter as tk
from tkinter import filedialog, ttk

import hp2shell as shell
from hp2i18n import tr


class ExperimentalTab:
    SAFE = "BMWM5"

    def __init__(self, app, nb):
        self.app = app
        self.stats = None
        scale = getattr(app, "ui_scale", 1.0)
        # ---- a car of another game (its own module: the page is laid out as the garage)
        import hp2donorpage
        self.donor = hp2donorpage.DonorPage(app, nb)

        # ---- the menus' figures and the main physics of a car type
        right = ttk.Frame(nb)
        nb.add(right, text="Car stats")
        side = shell.Side(right, scale)
        side.head("CHANGES")
        side.button("Save to game", self.write_stats, accent=True)
        side.note("The texts are saved in all six languages. All other physics values are on the Physics page.")
        body = ttk.Frame(right)
        body.pack(side="left", fill="both", expand=True)
        row = ttk.Frame(body)
        row.pack(fill="x")
        shell.field_label(row, "Car type").pack(side="left", padx=(0, 6))
        self.stat_car = ttk.Combobox(row, state="readonly", width=22)
        self.stat_car.pack(side="left")
        self.stat_car.bind("<<ComboboxSelected>>", lambda e: self.show_stats())
        self.stat_note = ttk.Label(body, text="", style="Muted.TLabel", justify="left")
        self.stat_note.pack(anchor="w", pady=(4, 8))
        grid = ttk.Frame(body)
        grid.pack(anchor="w")
        self.stat_vars = {}
        import hp2stats as st
        rows = list(zip(st.SPEC_KEYS, st.SPEC_TITLES)) + [
            ("Mass", "Mass (tonnes)"), ("power", "Power × (torque curve)"), ("grip", "Grip × (tyres)"),
            ("SpeedLimiter", "Top speed limiter (mph)"), ("Brake", "Brakes"), ("Steering", "Steering"),
            ("NumGears", "Gears (1–6)"), ("final", "Final drive"), ("Drag", "Drag")]
        for i, (k, title) in enumerate(rows):
            shell.field_label(grid, title).grid(row=i, column=0, sticky="w", pady=1)
            v = tk.StringVar()
            ttk.Entry(grid, textvariable=v, width=28 if k in ("full_name", "short_name") else 12).grid(
                row=i, column=1, sticky="w", padx=8)
            self.stat_vars[k] = v

        # ---- a disc image of the game as it is now
        disc = ttk.Frame(nb)
        nb.add(disc, text="Disc image")
        shell.autowrap(ttk.Label(disc, style="Muted.TLabel", justify="left", text=(
            "Builds a PS2 disc image with all your changes, for PCSX2, OPL or a burned disc. The boot files, the PS2 "
            "logo and the system modules come from the original image; the game's archive is rebuilt from the "
            "installed game."))).pack(fill="x", anchor="w")
        g = ttk.Frame(disc)
        g.pack(anchor="w", pady=10, fill="x")
        g.columnconfigure(1, weight=1)
        self.iso_src, self.iso_dst = tk.StringVar(value=app.settings.get("iso", "")), tk.StringVar()
        for r, (title, var, cmd) in enumerate((("Original image (.iso)", self.iso_src, self.pick_iso_src),
                                               ("New image", self.iso_dst, self.pick_iso_dst))):
            shell.field_label(g, title).grid(row=r, column=0, sticky="w", pady=2)
            ttk.Entry(g, textvariable=var).grid(row=r, column=1, sticky="we", padx=6)
            ttk.Button(g, text="Browse…", command=cmd).grid(row=r, column=2)
        ttk.Button(disc, text="Build disc image", style="Accent.TButton", command=self.make_iso).pack(anchor="w",
                                                                                                    pady=(4, 10))
        shell.autowrap(ttk.Label(disc, style="Muted.TLabel", justify="left", text=(
            "The original must be the disc the game was installed from; it is only read. Only the game's own files "
            "go in: the port's translations, menu pages and settings stay in the port. Resized textures are not "
            "recommended on a disc yet (they are listed before the image is built); models much denser than the "
            "originals may lose parts of a frame on a PS2. The image is read back and checked after it is built. "
            "Try it in PCSX2 before you burn a disc."))).pack(fill="x", anchor="w")
    # ---- the disc image
    def pick_iso_src(self):
        p = filedialog.askopenfilename(title="The original disc image", filetypes=[("Disc image", "*.iso")])
        if p:
            self.iso_src.set(p)
            if not self.iso_dst.get():
                base = os.path.splitext(p)[0]
                self.iso_dst.set(base + " (modded).iso")

    def pick_iso_dst(self):
        p = filedialog.asksaveasfilename(title="The new disc image", defaultextension=".iso",
                                         filetypes=[("Disc image", "*.iso")])
        if p:
            self.iso_dst.set(p)

    def make_iso(self):
        from tkinter import messagebox
        import hp2iso
        src, dst = self.iso_src.get().strip(), self.iso_dst.get().strip()
        if not src or not os.path.isfile(src):
            return self.app.say("select the original disc image first")
        if not dst:
            return self.app.say("choose where to save the new image")
        if os.path.abspath(src) == os.path.abspath(dst):
            return self.app.say("the new image must be a different file from the original")
        if os.path.exists(dst) and not messagebox.askyesno("Disc image", tr("%s already exists. Replace it?") % dst,
                                                           parent=self.app):
            return
        self.app.settings["iso"] = src
        self.app.save()
        data = self.app.data()

        def work():
            for line in hp2iso.ps2_warnings(data):
                print("warning: " + line)
            rep = hp2iso.build(src, data, dst, log=print)
            bad = hp2iso.check(dst, data, log=print)
            if rep["over_dvd5"]:
                print(("warning: the image is larger than a single-layer DVD (4.38 GB): fine for PCSX2 and OPL, "
                       "but burning needs a dual-layer disc"))
            return bad

        def done(bad):
            if bad is None:
                return
            self.app.say("disc image built: %s%s" % (dst, "" if not bad else
                                                             " — but %d files failed the read-back check" % bad))
        self.app.run("build disc image", work, done)

    # ---- stats
    def clear(self):
        self.stats = None
        self.stat_car["values"] = []
        self.stat_car.set("")
        self.stat_note.configure(text="")
        for v in self.stat_vars.values():
            v.set("")
        self.donor.clear()

    def load(self):
        import hp2stats as st
        data = self.app.data()
        self.stats = st.Stats(data)
        names = self.stats.car_names()
        self.donor.load(sorted(os.path.basename(os.path.dirname(p))
                               for p in glob.glob(os.path.join(data, "CARS", "*", "GEOMETRY.geo"))),
                        [r.name for r in self.stats.records])
        self.stat_car["values"] = names
        if not self.stat_car.get() and names:
            self.stat_car.set(self.SAFE if self.SAFE in names else names[0])
        self.show_stats()

    def show_stats(self):
        car = self.stat_car.get()
        if not car or self.stats is None:
            return
        texts, own = self.stats.texts(car)
        ph = self.stats.physics(car)
        v = self.stat_vars
        for k, s in texts.items():
            v[k].set(s)
        v["Mass"].set("%g" % ph["Mass"])
        v["power"].set("1")
        v["grip"].set("1")
        for k in ("SpeedLimiter", "Brake", "Steering", "Drag"):
            v[k].set("%g" % ph[k])
        v["NumGears"].set(str(ph["NumGears"]))
        v["final"].set("%g" % ph["FinalDriveRear"])
        shared = self.stats.shared_with(car)
        note = "" if own else tr("This car type has no texts of its own: it shows the first row's (the Corvette's).\n")
        if shared:
            note += tr("The same texts show for: %s") % ", ".join(shared[:6])
        self.stat_note.configure(text=note)

    def write_stats(self):
        import hp2stats as st
        car = self.stat_car.get()
        if not car:
            return
        v = self.stat_vars
        try:
            langs = self.stats.set_texts(car, {k: v[k].get() for k in st.SPEC_KEYS})
            cur = self.stats.physics(car)
            vals = {"Mass": float(v["Mass"].get()), "SpeedLimiter": float(v["SpeedLimiter"].get()),
                    "Brake": float(v["Brake"].get()), "Steering": float(v["Steering"].get()),
                    "Drag": float(v["Drag"].get()), "NumGears": int(v["NumGears"].get())}
            final = float(v["final"].get())
            if abs(final - cur["FinalDriveRear"]) > 1e-6:
                vals["FinalDriveRear"] = vals["FinalDriveFront"] = final
            vals = {k: x for k, x in vals.items() if abs(float(x) - float(cur[k])) > 1e-6}
            lines = self.stats.apply_physics(car, vals, float(v["power"].get()), float(v["grip"].get()))
        except ValueError as e:
            return self.app.say("error: %s" % e)
        for l in lines:
            self.app.say(l)
        self.stats.write(langs, bool(lines))
        self.app.say("%s: texts in %d languages, %s" % (car, len(langs), "physics saved" if lines else
                                                         "physics unchanged"))
        self.load()
