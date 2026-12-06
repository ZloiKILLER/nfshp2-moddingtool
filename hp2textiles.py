"""The Textures page's pictures (since 0.16): the file's textures as tiles, and a window that zooms one with sharp
pixels, its see-through parts on a chequerboard, and the disc's picture beside the one now."""

import tkinter as tk
from tkinter import ttk

import numpy as np
from hp2i18n import tr

TILE = 96                   # a tile's picture, square
PAD = 10


def checker(w, h, cell=8, light=(70, 70, 76), dark=(52, 52, 58)):
    """An RGB chequerboard the see-through parts show over."""
    y, x = np.mgrid[0:h, 0:w]
    m = ((x // cell + y // cell) % 2).astype(bool)
    out = np.empty((h, w, 3), np.uint8)
    out[m] = light
    out[~m] = dark
    return out


def composite(rgba, cell=8):
    """The picture over a chequerboard, RGB."""
    a = rgba[..., 3:4].astype(np.float32) / 255.0
    bg = checker(rgba.shape[1], rgba.shape[0], cell).astype(np.float32)
    return (rgba[..., :3].astype(np.float32) * a + bg * (1 - a)).astype(np.uint8)


class TileView(ttk.Frame):
    """The textures as tiles in rows; a click chooses one (pick(iid)). Pictures are made a few at a time, so a big
    file shows at once and fills in."""

    def __init__(self, master, decode, pick, open_zoom):
        super().__init__(master)
        self.decode, self.pick, self.open_zoom = decode, pick, open_zoom
        self.canvas = tk.Canvas(self, highlightthickness=0, borderwidth=0)
        sb = ttk.Scrollbar(self, command=self.canvas.yview)
        self.canvas.configure(yscrollcommand=sb.set)
        sb.pack(side="right", fill="y")
        self.canvas.pack(side="left", fill="both", expand=True)
        self.canvas.bind("<Configure>", lambda e: self.layout())
        self.canvas.bind("<Enter>", lambda e: self.canvas.bind_all("<MouseWheel>", self.wheel))
        self.canvas.bind("<Leave>", lambda e: self.canvas.unbind_all("<MouseWheel>"))
        self.canvas.bind("<Button-1>", self.click)
        self.canvas.bind("<Double-Button-1>", lambda e: self.click(e) and self.open_zoom())
        self.items = []             # [(iid, name, texture)]
        self.images = {}            # iid -> PhotoImage
        self.pos = {}               # iid -> (x, y)
        self.chosen = None
        self.job = None
        self.colours = ("#2a2d33", "#ffb020", "#e8e8e8", "#8a8f98")

    def paint(self, p):
        self.colours = (p["panel"], p["accent"], p["fg"], p["muted"])
        self.canvas.configure(background=p["bg"])
        self.layout()

    def wheel(self, e):
        self.canvas.yview_scroll(-1 if e.delta > 0 else 1, "units")

    def set_items(self, items, key):
        """items [(iid, name, texture)]; key: the file, so its pictures are made again only for another file."""
        if key != getattr(self, "key", None):
            self.images = {}
            self.key = key
        self.items = items
        self.layout()

    def layout(self):
        c = self.canvas
        c.delete("all")
        self.pos = {}
        w = max(1, c.winfo_width())
        step = TILE + PAD * 2
        cols = max(1, (w - PAD) // step)
        panel, accent, fg, muted = self.colours
        for k, (iid, name, t) in enumerate(self.items):
            x, y = PAD + (k % cols) * step, PAD + (k // cols) * (step + 18)
            self.pos[iid] = (x, y)
            c.create_rectangle(x - 4, y - 4, x + TILE + 4, y + TILE + 22, fill=panel,
                               outline=accent if iid == self.chosen else panel, width=2, tags=("tile", iid))
            img = self.images.get(iid)
            if img is not None:
                c.create_image(x + TILE // 2, y + TILE // 2, image=img, tags=("tile", iid))
            c.create_text(x + TILE // 2, y + TILE + 10, text=self.short(name),
                          fill=fg if iid == self.chosen else muted, font=("Segoe UI", 8), tags=("tile", iid))
        rows = (len(self.items) + cols - 1) // cols
        c.configure(scrollregion=(0, 0, w, PAD + rows * (step + 18)))
        if self.job is None:
            self.job = self.after(10, self.make_some)

    def short(self, name):
        """The name cut to the tile's width."""
        cut = getattr(self, "_cut", None)
        if cut is None:
            from tkinter import font as tkfont
            f = tkfont.Font(family="Segoe UI", size=8)
            cut = self._cut = {}
            self._font = f
        if name not in cut:
            n = name
            while len(n) > 3 and self._font.measure(n if n == name else n + "…") > TILE + 12:
                n = n[:-1]
            cut[name] = n if n == name else n + "…"
        return cut[name]

    def make_some(self):
        """A few more pictures, the ones in sight first."""
        self.job = None
        if not self.winfo_ismapped():
            return
        c = self.canvas
        top, bottom = c.canvasy(0), c.canvasy(c.winfo_height())
        todo = [(iid, t) for iid, name, t in self.items if iid not in self.images]
        if not todo:
            return
        todo.sort(key=lambda it: 0 if top - TILE <= self.pos.get(it[0], (0, 1e9))[1] <= bottom else 1)
        from PIL import Image, ImageTk
        for iid, t in todo[:16]:
            rgba = self.decode(t)
            if rgba is None:
                self.images[iid] = None
                continue
            img = Image.fromarray(composite(rgba, 6), "RGB")
            img.thumbnail((TILE, TILE), Image.NEAREST if max(img.size) <= TILE else Image.LANCZOS)
            self.images[iid] = ImageTk.PhotoImage(img)
            x, y = self.pos.get(iid, (None, None))
            if x is not None:
                c.create_image(x + TILE // 2, y + TILE // 2, image=self.images[iid], tags=("tile", iid))
        self.job = self.after(15, self.make_some)

    def click(self, e):
        hit = self.canvas.find_overlapping(self.canvas.canvasx(e.x), self.canvas.canvasy(e.y),
                                           self.canvas.canvasx(e.x), self.canvas.canvasy(e.y))
        for h in hit:
            tags = [t for t in self.canvas.gettags(h) if t not in ("tile", "current")]
            if tags:
                self.choose(tags[0])
                self.pick(tags[0])
                return True
        return False

    def choose(self, iid):
        self.chosen = iid
        self.layout()
        if iid in self.pos:
            total = float(self.canvas.cget("scrollregion").split()[3] or 1)
            y = self.pos[iid][1]
            top, bottom = self.canvas.canvasy(0), self.canvas.canvasy(self.canvas.winfo_height())
            if not (top <= y and y + TILE <= bottom):
                self.canvas.yview_moveto(max(0.0, (y - 20) / max(1.0, total)))


class ZoomWindow(tk.Toplevel):
    """One texture big: the wheel zooms (whole steps keep the pixels sharp), a drag moves it; Space or the buttons
    show the disc's picture instead of the one now; A shows the picture without its see-through parts."""

    def __init__(self, master, name, now, disc=None, icon=None):
        super().__init__(master)
        self.title("%s — %d x %d" % (name, now.shape[1], now.shape[0]))
        if icon:
            try:
                self.iconbitmap(icon)
            except tk.TclError:
                pass
        self.now, self.disc = now, disc
        self.which = tk.StringVar(value="now")
        self.alpha = tk.BooleanVar(value=True)
        bar = ttk.Frame(self, padding=(10, 6))
        bar.pack(fill="x")
        if disc is not None:
            for v, t in (("now", "Current"), ("disc", "Original"), ("both", "Side by side")):
                ttk.Radiobutton(bar, text=t, value=v, variable=self.which, style="Toolbutton",
                                command=self.draw).pack(side="left")
            ttk.Label(bar, text="Space: switch", style="Muted.TLabel").pack(side="left", padx=8)
        ttk.Checkbutton(bar, text="Show transparency (A)", variable=self.alpha, command=self.draw).pack(side="left",
                                                                                                    padx=8)
        foot = ttk.Frame(self, padding=(10, 4))
        foot.pack(side="bottom", fill="x")
        self.info = ttk.Label(foot, text="", style="Muted.TLabel")
        self.info.pack(side="left")
        ttk.Label(foot, text="Wheel: zoom   Drag: pan", style="Muted.TLabel").pack(side="right")
        self.canvas = tk.Canvas(self, highlightthickness=0, borderwidth=0, background="#1e1f23")
        self.canvas._keep_bg = True
        self.canvas.pack(fill="both", expand=True)
        h, w = now.shape[:2]
        self.zoom = max(1, min(8, int(min(900 / w, 640 / h))))
        self.geometry("%dx%d" % (max(420, min(1400, w * self.zoom + 40)), max(300, min(900, h * self.zoom + 90))))
        self.off = [0, 0]
        self.canvas.bind("<Configure>", lambda e: self.draw())
        self.canvas.bind("<MouseWheel>", self.wheel)
        self.canvas.bind("<ButtonPress-1>", lambda e: setattr(self, "last", (e.x, e.y)))
        self.canvas.bind("<B1-Motion>", self.drag)
        self.bind("<space>", lambda e: self.flip())
        self.bind("<a>", lambda e: (self.alpha.set(not self.alpha.get()), self.draw()))
        self.bind("<Escape>", lambda e: self.destroy())
        self.focus_set()

    def flip(self):
        if self.disc is not None:
            self.which.set({"now": "disc", "disc": "now"}.get(self.which.get(), "now"))
            self.draw()

    def wheel(self, e):
        self.zoom = max(0.25, min(32, self.zoom * 2 if e.delta > 0 else self.zoom / 2))
        self.draw()

    def drag(self, e):
        self.off[0] += e.x - self.last[0]
        self.off[1] += e.y - self.last[1]
        self.last = (e.x, e.y)
        self.draw()

    def draw(self):
        c = self.canvas
        c.delete("all")
        cw, ch = max(1, c.winfo_width()), max(1, c.winfo_height())
        self.photos = []
        which = self.which.get() if self.disc is not None else "now"
        dz = self.zoom * self.now.shape[1] / self.disc.shape[1] if self.disc is not None else self.zoom
        if which == "both":
            half = cw // 2
            self.draw_one(self.now, 0, half, ch, "current", self.zoom)
            self.draw_one(self.disc, half + 2, cw - half - 2, ch, "original", dz)
            c.create_line(half + 1, 0, half + 1, ch, fill="#888888")
            src = self.now
        else:
            src = self.disc if which == "disc" else self.now
            self.draw_one(src, 0, cw, ch, None, dz if which == "disc" else self.zoom)
        h, w = self.now.shape[:2]
        size = "%d x %d" % (w, h)
        if self.disc is not None and self.disc.shape != self.now.shape:
            size += tr(" · original %d x %d") % (self.disc.shape[1], self.disc.shape[0])
        self.info.configure(text="%s · %g%%" % (size, self.zoom * 100))

    def draw_one(self, src, left, cw, ch, label, z):
        """One picture in a part of the canvas (left, width cw). Only the part in sight is made, so a big picture at
        32x stays quick; the chequerboard is the screen's size."""
        import math
        from PIL import Image, ImageTk
        h, w = src.shape[:2]
        x0, y0 = cw / 2 + self.off[0] - w * z / 2, ch / 2 + self.off[1] - h * z / 2
        sx0, sy0 = max(0, int(math.floor(-x0 / z))), max(0, int(math.floor(-y0 / z)))
        sx1, sy1 = min(w, int(math.ceil((cw - x0) / z))), min(h, int(math.ceil((ch - y0) / z)))
        if sx1 > sx0 and sy1 > sy0:
            part = Image.fromarray(np.ascontiguousarray(src[sy0:sy1, sx0:sx1]), "RGBA")
            size = (max(1, int(round((sx1 - sx0) * z))), max(1, int(round((sy1 - sy0) * z))))
            part = np.asarray(part.resize(size, Image.NEAREST if z >= 1 else Image.LANCZOS))
            px, py = int(x0 + sx0 * z), int(y0 + sy0 * z)
            # what reaches past the half is cut off, so the two never overlap
            part = part[:, :max(0, cw - px)] if px < cw else part[:, :0]
            if part.shape[1]:
                rgb = composite(part, 8) if self.alpha.get() else part[..., :3]
                photo = ImageTk.PhotoImage(Image.fromarray(np.ascontiguousarray(rgb), "RGB"))
                self.photos.append(photo)
                self.canvas.create_image(left + px, py, image=photo, anchor="nw")
        if label:
            self.canvas.create_text(left + 10, 10, text=label, anchor="nw", fill="#ffffff", font=("Segoe UI", 9, "bold"))
