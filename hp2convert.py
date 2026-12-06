"""A donor game's car made into an HP2 car, in the place of one of HP2's (the game has exactly 64 car types and
no free one). Experimental.

What is made:
- the target's bodies A..D from the donor's stock parts at the same level of detail (or the nearest it has);
- its mirrors from the donor's, its tyres from the donor's wheel (turned into a right wheel, as HP2's are);
- its skin pictures SKIN1..9 (and the small SKINnB): an atlas of the donor's paint slot as U1 composes it at run time
  (the paint with its door line picture over it: panel gaps, the black plastic, grilles, trim, reflectors, lettering),
  its own pictures (badges laid over the paint, lamps) and swatches of colour; one paint a skin (HP2 has no paint,
  its skins are pictures);
- each part coloured as its U1 light material says (the vertex colours carry it): INTERIOR and PLAINNOTHING black,
  WINDOWMASK (the frames round the glass) nearly black and solid, ALUMINUM 0.7; CHROME and the reflectors (black with
  a strong reflection in U1) keep their picture, HP2 has no reflection to give them;
- the target's lamp pictures (HEADLIGHT, _ON, _DAMAGE; BRAKELIGHT, _ON, _DAMAGE) from the donor's, so the HP2 lamp slots
  light up and break as they did;
- the windows on HP2's six window slots by where they face, the underside on CARBOTTOM;
- the position markers: the lamps, their light sprites (centred on the donor's lamps) and the exhausts onto the donor's
  own markers, the rest (the middle brake light, the cop lights) scaled from the old body to the new one;
- in "real size" the car type's wheels (position, radius) moved to the donor's arches; in "fit" the donor's body is
  scaled to the target's wheels and the physics stays as it was;
- with Physics (original size only): U1's stock car record as it is: tyres, mass, size, centre of gravity,
  suspension, gearbox and drive, engine (torque curve, inertia, engine braking), aero and controls (steering, brakes,
  no speed limiter, as U1);
- with Engine sound: U1's engine loops in a bank of the car's own (SOUND\\U1E<car>), its pitch fitted to HP2's engine
  formula (hp2u1engine), for the car type and its HP version.

The car's own GEOMETRY.geo starts from the game's original (<file>.orig), so converting again does not build on the
last conversion. CARS/TEXTURES.tex and GLOBALB.BUN are shared by every car: they start from the files as they are now,
and only this car's pictures (its skins and lamps) and its car type's wheels are put back to the original first, so
other cars' edits stay. Without Physics the car type's physics is left as it is now (an earlier conversion's
stays); restore_car puts it back.

What stays the target's: collision volume, the horn, damage keys (taken from the nearest old vertex), wipers, scuffs,
brakes, the menus' name and numbers (the Stats part of the tab changes those).
"""

import math
import os
import struct
import tempfile

import numpy as np

import hp2car as carinfo
import hp2core as core
import hp2model as model
import hp2tex as tex

PAINTS = [(0.62, 0.05, 0.05), (0.08, 0.16, 0.55), (0.85, 0.85, 0.82), (0.07, 0.07, 0.08), (0.75, 0.62, 0.05),
          (0.55, 0.57, 0.6), (0.08, 0.38, 0.12), (0.85, 0.35, 0.03), (0.35, 0.05, 0.4)]
TRIM_LEVELS = (0.06, 0.25, 0.5, 0.75, 1.0)


# ---- where the donor's wheels are ---------------------------------------------------------------------------------------

def estimate_wheels(parts, wheel):
    """(x front, x rear, half track, centre z, radius, width) from the body's arches and the wheel's size. The arches are
    where the lowest edge of the body's sides is high: each 2 cm slice across x is cut through the side triangles."""
    r = float((wheel.pos[:, 2].max() - wheel.pos[:, 2].min()) / 2) if wheel is not None else 0.32
    width = float(wheel.pos[:, 1].max() - wheel.pos[:, 1].min()) if wheel is not None else 0.22
    tris = []
    for p in parts:
        for m in p.materials:
            idx = m.indices[:len(m.indices) // 3 * 3].reshape(-1, 3)
            tris.append(p.pos[idx])
    tris = np.concatenate(tris).astype(np.float64)              # (n, 3 corners, 3)
    half_w = float(np.abs(tris[..., 1]).max())
    side = tris[(np.abs(tris[..., 1]) > half_w * 0.75).all(1)]
    x0, x1 = float(tris[..., 0].min()), float(tris[..., 0].max())
    bins = np.arange(x0 + 0.01, x1, 0.02)
    lowest = np.full(len(bins), np.nan)
    for k, xc in enumerate(bins):
        zs = []
        for a_, b_ in ((0, 1), (1, 2), (2, 0)):
            pa, pb = side[:, a_], side[:, b_]
            cross = (pa[:, 0] - xc) * (pb[:, 0] - xc) <= 0
            d = pb[cross, 0] - pa[cross, 0]
            t = np.where(np.abs(d) > 1e-9, (xc - pa[cross, 0]) / np.where(np.abs(d) > 1e-9, d, 1), 0)
            zs.append(pa[cross, 2] + t * (pb[cross, 2] - pa[cross, 2]))
        z = np.concatenate(zs)
        if len(z):
            lowest[k] = z.min()
    mid = (x0 + x1) / 2
    sill = np.nanmedian(lowest[np.abs(bins - mid) < (x1 - x0) * 0.12])
    high = np.nan_to_num(lowest, nan=-1e9) > sill + 0.12

    def run(lo, hi):
        best, cur = None, None
        for i in range(len(bins)):
            if not (lo <= bins[i] <= hi):
                continue
            if high[i]:
                cur = [i, i] if cur is None else [cur[0], i]
                if best is None or cur[1] - cur[0] > best[1] - best[0]:
                    best = list(cur)
            else:
                cur = None
        return best
    front, rear = run(mid, x1), run(x0, mid)
    if front is None or rear is None:
        raise ValueError("the wheel arches were not found")
    xf = float(bins[front[0]] + bins[front[1]]) / 2
    xr = float(bins[rear[0]] + bins[rear[1]]) / 2
    top = float(np.nanmax(np.concatenate([lowest[front[0]:front[1] + 1], lowest[rear[0]:rear[1] + 1]])))
    zc = top - r - 0.05
    half_track = half_w - width / 2 - 0.03
    return xf, xr, half_track, zc, r, width


# ---- the skin atlas -----------------------------------------------------------------------------------------------------

class Atlas:
    """Regions of the skin picture: swatches (flat colours) and the donor's pictures, packed in shelves."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.swatches = {}          # key -> (x, y, size), colour set per skin
        self.regions = {}           # texture hash -> (x, y, w, h, rgba)
        self.dynamic = {}           # key -> picture(paint): a region drawn anew for each skin (U1's composed skin)
        self.over_paint = set()     # keys of pictures laid over the paint (badges: see-through where nothing is drawn)

    def layout(self, pictures, swatch_keys):
        """pictures {hash: rgba}; swatch keys: 'paint', ('trim', level)... The swatches take a row of 16 px cells."""
        cell = 16
        y = self.h - cell
        x = 0
        for k in swatch_keys:
            self.swatches[k] = (x, y, cell)
            x += cell
        room_h = self.h - cell - 2
        items = sorted(pictures.items(), key=lambda kv: -kv[1].shape[0])
        lo, hi = 0.01, 4.0
        best = None
        for _ in range(30):
            f = (lo + hi) / 2
            placed = self._shelves(items, f, room_h)
            if placed is None:
                hi = f
            else:
                lo, best = f, placed
        if best is None:
            best = self._shelves(items, 0.01, room_h) or {}
        self.regions = best

    def _shelves(self, items, f, room_h):
        """The pictures scaled by f, tallest first, each put where it ends highest up (a skyline of the filled height
        across the width), 2 px apart; None when they do not fit in room_h. A tall picture leaves the room beside it
        to the smaller ones."""
        out = {}
        sky = np.zeros(self.w, np.int64)
        for hsh, img in items:
            w = max(8, int(img.shape[1] * f))
            h = max(8, int(img.shape[0] * f))
            w, h = min(w, self.w), min(h, room_h)
            tops = np.lib.stride_tricks.sliding_window_view(sky, w).max(1)
            x = int(np.argmin(tops))
            y = int(tops[x])
            if y + h > room_h:
                return None
            out[hsh] = (x, y, w, h, img)
            sky[x:x + w + 2] = y + h + 2
        return out

    def uv(self, key, uv):
        """New UVs (n, 2) for a material: a swatch's centre, or the picture's region (UVs clamped to it)."""
        if key in self.swatches:
            x, y, s = self.swatches[key]
            return np.tile([(x + s / 2) / self.w, (y + s / 2) / self.h], (len(uv), 1))
        x, y, w, h, _ = self.regions[key]
        u = np.clip(uv[:, 0], 0, 1)
        v = np.clip(uv[:, 1], 0, 1)
        return np.stack([(x + 0.5 + u * (w - 1)) / self.w, (y + 0.5 + v * (h - 1)) / self.h], 1)

    def picture(self, paint):
        from PIL import Image
        img = np.zeros((self.h, self.w, 4), np.uint8)
        img[..., :3] = 96
        img[..., 3] = 255
        for k, (x, y, s) in self.swatches.items():
            c = paint if k == "paint" else (k[1],) * 3
            img[y:y + s, x:x + s, :3] = (np.array(c) * 255).astype(np.uint8)
        for hsh, (x, y, w, h, pic) in self.regions.items():
            if hsh in self.dynamic:
                pic = self.dynamic[hsh](paint)
            p = np.asarray(Image.fromarray(pic, "RGBA").resize((w, h), Image.LANCZOS)).astype(np.float64)
            if hsh in self.over_paint:
                a = p[..., 3:4] / 255
                p[..., :3] = p[..., :3] * a + np.array(paint, np.float64) * 255 * (1 - a)
            img[y:y + h, x:x + w, :3] = np.clip(p[..., :3] + 0.5, 0, 255).astype(np.uint8)
            img[y:y + h, x:x + w, 3] = 255          # the body is solid; HP2 draws its skins opaque
        return img


# ---- the conversion -----------------------------------------------------------------------------------------------------

class Options:
    def __init__(self, fit="real", donor_wheels=True, paints=None, lights=True, physics=False, menu=True, specs=None,
                 engine=True):
        self.fit = fit                      # "real": the donor's size, the wheels follow; "fit": scaled to the target
        self.donor_wheels = donor_wheels
        self.paints = paints              # None: the donor game's own paints
        self.lights = lights
        self.physics = physics              # the donor's own physics (in "real" size only)
        self.menu = menu                    # its name in the menus: the car select's name picture, badge and texts
        self.specs = specs                  # {"bhp", "zero_to_60", "top_mph"}: its specs in the menus; None: they stay
        self.engine = engine                # its engine sound (hp2u1engine): a bank of its own, the record pointed at it


class Result:
    def __init__(self):
        self.geo_before = self.geo_after = None
        self.geo_bytes = self.tex_bytes = self.globalb_bytes = None
        self.more = {}                      # {path: bytes} of the other files it changes (the menus' FRONTB, texts)
        self.menu_logo = None               # the car select's new name picture (rgba), for the page to show
        self.menu_name = ""                 # its new full name, English
        self.collision = None               # (old size, new size) of the collision volume, m
        self.engine = None                  # the engine sound's bank, when the donor's was taken
        self.lines = []


def _window_slot(n, c, xmid):
    # a windscreen leans back and faces up more than forward: whatever faces forward or back more than sideways is the
    # windscreen or the rear window, the rest the side windows
    if abs(n[0]) > abs(n[1]):
        return "WINDOW_FRONT" if n[0] > 0 else "WINDOW_REAR"
    side = "LEFT" if c[1] > 0 else "RIGHT"
    return "WINDOW_%s_%s" % (side, "FRONT" if c[0] > xmid else "REAR")


def convert(data, target, donor, opts=None, log=print):
    """Answers a Result with the new GEOMETRY.geo, CARS/TEXTURES.tex and (in "real" fit) GLOBALB.BUN bytes."""
    import hp2assets as cli
    import hp2physics as ph
    opts = opts or Options()
    res = Result()
    T = target.upper()
    gpath = cli.car_file(data, T)
    gbuf = _source(gpath)
    geo = core.read_geometry(gbuf)
    res.geo_before = core.read_geometry(gbuf)
    names, by_name, packs = cli.texture_names(data)
    ctype = cli.car_type_of(data, T)
    if ctype is None:
        raise SystemExit("%s has no car type record" % T)
    gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    if os.path.exists(gb_path + ".orig"):
        # the target's own wheels as the game has them: an earlier conversion may have moved them
        ctype = carinfo.car_type(carinfo.car_type_records(open(gb_path + ".orig", "rb").read()), T) or ctype
    tpath = os.path.join(data, cli.CAR_TEXTURES)
    tbuf = bytearray(open(tpath, "rb").read())
    textures = {t.name.upper(): t for t in tex.read_textures(tbuf)}
    _own_pictures_back(tbuf, textures, tpath, T, log)

    lods = donor.lods() or ["A"]
    parts_a = donor.stock_parts(lods[0])
    wheel_a = donor.wheel(lods[0])
    import hp2donor as dn
    own = dn.car_wheels(donor.root, donor.car)
    if own:
        # the game's own record of the car: exact
        xf, xr = own[0][0], own[2][0]
        half_track, zc, radius, width = abs(own[0][1]), (own[0][2] + own[2][2]) / 2, own[0][3], own[0][4]
        log("donor %s: wheels from its car record: x %.3f and %.3f, half track %.3f, z %.3f, radius %.3f" % (
            donor.car, xf, xr, half_track, zc, radius))
    else:
        xf, xr, half_track, zc, radius, width = estimate_wheels(parts_a, wheel_a)
        log("donor %s: wheels from the arches: x %.2f and %.2f, half track %.2f, z %.2f, radius %.2f" % (
            donor.car, xf, xr, half_track, zc, radius))
    if opts.paints is None:
        # the donor game's own paints, the first nine (its stock gloss colours): a colour a skin
        ps = [c for n, c in dn.paints(donor.root)]
        opts.paints = ps[:9] if len(ps) >= 9 else PAINTS
        log("skins: the donor's first %d paints" % min(9, len(ps)))
    wheels = ctype.wheels()
    txf, txr, tz = wheels[0][0], wheels[2][0], (wheels[0][2] + wheels[2][2]) / 2
    if opts.fit == "fit":
        s = (txf - txr) / (xf - xr)
        off = np.array([txf - xf * s, 0.0, tz - zc * s])
        log("fit: the donor scaled %.3f to the target's wheelbase %.2f m" % (s, txf - txr))
    else:
        s, off = 1.0, np.zeros(3)

    def place(p):
        return p * s + off

    # pictures for the atlas: the donor's own textures that the body parts show, and its paint slot as U1 composes it
    # (the paint with the door line picture: that is where the trim, grille, reflectors and lettering are drawn)
    pictures, swatch_keys = {}, ["paint"] + [("trim", l) for l in TRIM_LEVELS]
    lamp, decals = {}, set()
    for lod in lods:
        for part in donor.stock_parts(lod):
            for m in part.materials:
                rgba, kind = donor.picture(m.texture)
                name = (donor.texture_name(m.texture) or "").upper()
                if kind == "texture" and rgba is not None and not _special(name):
                    pictures[m.texture] = rgba
                    lm = donor.light(m.light)
                    if lm is not None and lm.name == "DECAL" and rgba.shape[2] == 4 and rgba[..., 3].min() < 255:
                        decals.add(m.texture)
    composed = donor.skin(opts.paints[0]) if hasattr(donor, "skin") else None
    if composed is not None:
        pictures["skin"] = composed
    brake = donor.brake("A") if opts.donor_wheels else None
    if opts.donor_wheels:
        # the stock wheel (tyre, rim and hub in one part, all on <CAR>_TIRE): its picture goes into the skin. HP2's
        # <CAR>_TIRE pictures are shared between cars (VANQUISH_TIRE shows DIABLO_TIRE's pixels, as do the Elise's,
        # the Holden's and the TS50's), so changing one would change the others' wheels too
        for lod in lods:
            w = donor.wheel(lod)
            for m in (w.materials if w is not None else ()):
                rgba, kind = donor.picture(m.texture)
                if rgba is not None:
                    pictures[m.texture] = rgba
    if brake is not None:
        # the stock brake (disc and caliper) shows through the rim's spokes: its pictures go into the skin too
        for m in brake.materials:
            rgba, kind = donor.picture(m.texture)
            if rgba is not None:
                pictures[m.texture] = rgba
    skin = textures.get(T + "_SKIN1")
    if skin is None:
        raise SystemExit("%s has no %s_SKIN1 picture" % (T, T))
    atlas = Atlas(skin.width, skin.height)
    atlas.layout(pictures, swatch_keys)
    if composed is not None:
        atlas.dynamic["skin"] = donor.skin
    atlas.over_paint = decals
    log("skin atlas %dx%d: %d pictures, %d swatches%s" % (
        skin.width, skin.height, len(atlas.regions), len(atlas.swatches),
        "; the paint slot as U1 composes it (door lines, trim, grilles) at %dx%d" % atlas.regions["skin"][2:4]
        if "skin" in atlas.regions else ""))

    # the OBJ the import reads
    lines = ["mtllib none.mtl"]
    vcount = [0]
    # the brake lamps lit as the target's own are: its stock lamp strips' vertex level (the Vanquish's 23 of 31, not
    # the plain 15), so their ON picture is as bright as its own
    levels = {}
    level = _lamp_level(geo, names, T, "BRAKELIGHT")
    if level is not None:
        for side in ("LEFT", "RIGHT"):
            levels["%s_BRAKELIGHT_%s" % (T, side)] = level
        log("lamps: brake lights at the vertex level %d of 31, as %s's own" % (round(level * 31), T))

    def emit(obj_name, tris):
        """tris: [(label, (p, n, uv[, shade[, tint]]) x3)]. HP2 keeps the light baked into its vertex colours (RGB555:
        15 of 31 shows the picture as it is, 31 twice as bright). A corner with a shade (U1's own darkening, 0 none ..
        1 black) is lit the way the stock cars' paint is (brighter facing up, 14 + 9 * the normal's up) and darkened by
        it; the others (glass, lamps, wheels) get the plain 15 the stock glass has. A tint (the light material's
        colour, r g b: what U1 multiplies the picture by) multiplies either."""
        lines.append("o %s" % obj_name)
        by_mat = {}
        for label, corners in tris:
            by_mat.setdefault(label, []).append(corners)
        plain = 15 / 31
        for label, cs in by_mat.items():
            lines.append("usemtl %s" % label)
            for c in cs:
                idx = []
                for corner in c:
                    p, n, uv = corner[:3]
                    vcount[0] += 1
                    k = levels.get(label, plain)
                    if len(corner) > 3 and corner[3] is not None:
                        k = (14 + 9 * float(n[2])) * (1 - 0.6 * float(corner[3])) / 31
                        k = min(1.0, max(3 / 31, k))
                    rgb = (k, k, k)
                    if len(corner) > 4 and corner[4] is not None:
                        rgb = tuple(min(1.0, max(0.0, k * float(t))) for t in corner[4])
                    lines.append("v %.6f %.6f %.6f %.4f %.4f %.4f" % (p[0], p[1], p[2], *rgb))
                    lines.append("vt %.6f %.6f" % (uv[0], 1 - uv[1]))
                    lines.append("vn %.5f %.5f %.5f" % tuple(n))
                    idx.append(vcount[0])
                lines.append("f %d/%d/%d %d/%d/%d %d/%d/%d" % tuple(i for i in idx for _ in range(3)))

    def body_tris(parts, part_filter=None, glass_lm=-1):
        tris = []
        wins = []
        for part in parts:
            pos = place(part.pos.astype(np.float64))
            nrm = part.normal if part.normal is not None else np.zeros_like(part.pos)
            uv = part.uv if part.uv is not None else np.zeros((len(part.pos), 2))
            col = part.colour if part.colour is not None else np.ones((len(part.pos), 4))
            pname = part.name.upper()
            lamp_part = "HEADLIGHT" in pname or "BRAKELIGHT" in pname
            for m in part.materials:
                rgba, kind = donor.picture(m.texture)
                name = (donor.texture_name(m.texture) or "").upper()
                idx = m.indices[:len(m.indices) // 3 * 3].reshape(-1, 3)
                if not len(idx):
                    continue
                if name.startswith("DRIVER") or "ENGINE" in name:
                    continue
                # the light material says how U1 draws the part: its colour multiplies the picture (DULLPLASTIC as
                # it is, ALUMINUM 0.7, INTERIOR and PLAINNOTHING black); a mirror-like one (CHROME, the reflectors:
                # black with a strong reflection) keeps its picture as it is, HP2 has no reflection to give it
                lm = donor.light(m.light)
                mirror = lm is not None and lm.reflection >= 1 and max(lm.diffuse) < 0.05
                tint = None if lm is None or mirror else lm.diffuse
                shade = col[:, :3].mean(1)
                if kind == "paint" and "skin" in atlas.regions:
                    # the paint slot as U1 composes it; its vertex colour darkens (0 none, 1 black: the bonnet ~0,
                    # the sills ~0.3) and the part is lit like the paint
                    tuv, held = _wrapped_uv(atlas, "skin", uv, idx)
                    if held.any():
                        tris += _tris(idx[held], pos, nrm, tuv[held], T + "_SKIN1", None if mirror else shade, tint)
                    if (~held).any():
                        tris += _tris(idx[~held], pos, nrm, atlas.uv("paint", uv), T + "_SKIN1", shade, tint)
                elif kind == "paint":
                    area = np.ptp(uv[m.indices], axis=0)
                    # no composed skin: on a trim (a paint material with no picture: the seats, the dash, the seals)
                    # the vertex colour is the trim's darkness
                    if area.max() < 1e-3:
                        lvl = 1.0 - float(col[m.indices, :3].mean())
                        key = ("trim", min(TRIM_LEVELS, key=lambda l: abs(l - lvl)))
                        tris += _tris(idx, pos, nrm, atlas.uv(key, uv), T + "_SKIN1", None, tint)
                    else:
                        tris += _tris(idx, pos, nrm, atlas.uv("paint", uv), T + "_SKIN1", shade, tint)
                elif kind == "texture" and m.texture in atlas.regions:
                    # a badge lies on the paint (its see-through part is the paint) and is lit like it
                    lit = shade if m.texture in atlas.over_paint else None
                    tris += _tris(idx, pos, nrm, atlas.uv(m.texture, uv), T + "_SKIN1", lit, tint)
                elif name == "CARBOTTOM":
                    tris += _tris(idx, pos, nrm, uv, "CARBOTTOM")
                elif kind == "glass":
                    # the lamp's glass, drawn as HP2 draws its windows: blended (flags 0xc180, after the body) with the
                    # windows' light material, so the game's reflection pass lays the reflection on it. Its picture
                    # has to be one the game draws see-through (IsAnySemitransparencyFlag): on the skin it drew black
                    tris += _lamp_glass(idx, pos, nrm, rgba, glass_lm)
                elif kind == "slot" and opts.lights:
                    what = donor.slot_of(m.texture)          # ("HEADLIGHT"|"BRAKELIGHT", "LEFT"|"RIGHT"|"CENTRE")
                    # HP2 has no centre slot; U1 draws the same picture on every side, so the left one's will do
                    side = "LEFT" if what[1] == "CENTRE" else what[1]
                    tris += _tris(idx, pos, nrm, uv, "%s_%s_%s" % (T, what[0], side))
                    lamp[what[0]] = True
                elif kind == "unknown" and not lamp_part and lm is not None and not _glass(lm.name):
                    # a solid part on the window pictures (WINDOWMASK: the black frames round the glass)
                    key, rest = _grey_swatch(tint or (1.0, 1.0, 1.0))
                    tris += _tris(idx, pos, nrm, atlas.uv(key, uv), T + "_SKIN1", None, rest)
                elif name.startswith("WINDOW") or (kind == "unknown" and not lamp_part):
                    wins.append((idx, pos, nrm, uv))
                elif kind == "unknown" and lamp_part and lm is not None and _glass(lm.name):
                    tris += _lamp_glass(idx, pos, nrm, None, glass_lm)      # the lamps' clear glass
                elif kind == "unknown" and lamp_part:
                    continue
                else:
                    tris += _tris(idx, pos, nrm, uv if rgba is None else atlas.uv("paint", uv), T + "_SKIN1")
        if wins:
            allc = np.concatenate([p[i].mean(1) for i, p, _, _ in wins])
            xmid = float((allc[:, 0].min() + allc[:, 0].max()) / 2)
            for idx, pos, nrm, uv in wins:
                for t in idx:
                    a, b, c = pos[t]
                    n = np.cross(b - a, c - a)
                    slot = _window_slot(n, (a + b + c) / 3, xmid)
                    tris += _tris(t[None], pos, nrm, uv, slot)
        return tris

    mirror_names = [s.full_name for s in geo.solids() if "SIDE_MIRROR" in s.full_name]
    for i, lod in enumerate("ABCD"):
        dl = lod if lod in lods else lods[min(i, len(lods) - 1)]
        parts = [p for p in donor.stock_parts(dl) if "SIDE_MIRRO" not in p.name.upper() or not mirror_names]
        if geo.solid("%s_%s" % (T, lod)) is None:
            continue
        emit("%s_%s" % (T, lod), body_tris(parts, glass_lm=_window_light(geo.solid("%s_%s" % (T, lod)))))
    for side in ("LEFT", "RIGHT"):
        tname = "%s_SIDE_MIRROR_%s" % (T, side)
        if tname in mirror_names:
            mp = [p for p in donor.stock_parts(lods[0]) if p.name.upper().startswith(
                "%s_KIT00_%s_SIDE_MIRRO" % (donor.car, side))]
            if mp:
                emit(tname, body_tris(mp))

    # tyres: as U1 draws them (Speed.exe 0x56f9b2) when the car record is there: the model's own radius, its y (a right
    # wheel: the outer face at 0, inwards +y) stretched by the record's width / 0.184 and centred on the wheel; the
    # outer face then goes to the record's +28 by each wheel's DrawY (below). Otherwise the donor's wheel, centred,
    # turned round into a right wheel. HP2 draws the front model on the rear wheels when the car has no rear one.
    tire_tex = None
    faces = dn.wheel_faces(donor.root, donor.car) if own and hasattr(dn, "wheel_faces") else None
    drawn = {}                  # end -> the width its tyre model is drawn with (U1's way)
    if faces is not None and opts.donor_wheels:
        has_rear = geo.solid("%s_TIRE_REAR_A" % T) is not None
        drawn = {"FRONT": own[0][4], "REAR": own[2][4] if has_rear else own[0][4]}
    if opts.donor_wheels:
        for i, lod in enumerate("ABC"):
            for end in ("FRONT", "REAR"):
                tname = "%s_TIRE_%s_%s" % (T, end, lod)
                if geo.solid(tname) is None:
                    continue
                w = donor.wheel(lod) or donor.wheel(lods[0])
                if w is None:
                    continue
                wf = wheel_frame(w, donor)
                if drawn:
                    p, n = u1_tyre(wf.pos, wf.normal, drawn[end])
                else:
                    p = wf.pos - wf.centre
                    n = wf.normal.copy()
                    if wf.outer_plus:
                        p[:, :2] *= -1
                        n[:, :2] *= -1
                p *= s
                tris = []
                for texture, idx, disc, light in wf.mats:
                    if texture in atlas.regions:
                        tris += _tris(idx, p, n, atlas.uv(texture, wf.uv), T + "_SKIN1", tint=donor.tint(light))
                        tire_tex = tire_tex or disc
                emit(tname, tris)
        # the stock brake right behind the rim's spokes (where U1 draws it), its disc a real circle; HP2 draws the right
        # one and mirrors it in y for the left
        wa = donor.wheel(lods[0])
        if brake is not None and wa is not None:
            wf = wheel_frame(wa, donor)
            if not drawn:
                # the tyre above was turned round when its outer face was +y: the brake goes to the same (inner) side
                bp, bn, buv, bmats = brake_arrays(brake, wf, donor, mirror_y=wf.outer_plus)
                bp *= s
            for end in ("FRONT", "REAR"):
                bname = "%s_BRAKE_%s" % (T, end)
                if geo.solid(bname) is None:
                    continue
                if drawn:
                    k = 0 if end == "FRONT" else 2
                    bp, bn, buv, bmats = u1_brake(brake, wa, donor, own[k][4], drawn[end])
                    bp *= s
                tris = []
                for texture, idx, disc, light in bmats:
                    if texture in atlas.regions:
                        tris += _tris(idx, bp, bn, atlas.uv(texture, buv), T + "_SKIN1", tint=donor.tint(light))
                emit(bname, tris)
            if drawn:
                log("brake: the donor's stock disc and calliper where U1 puts them (its wheel's brake marker, %.1f cm "
                    "in from the outer face), the disc a solid circle" % (100 * _brake_depth(wa) * own[0][4] / U1_WHEEL_Y))
            else:
                log("brake: the donor's stock disc and calliper %.1f cm behind the spokes, the disc a solid circle" % (
                    100 * BRAKE_GAP))
        if drawn:
            log("tyres: as U1 draws them: %.3f m radius, %.0f / %.0f mm wide, the outer faces at %.3f / %.3f m%s" % (
                float(np.abs(wa.pos[:, 0]).max()) * s, 1000 * own[0][4], 1000 * own[2][4], abs(faces[0]), abs(faces[2]),
                "" if geo.solid("%s_TIRE_REAR_A" % T) is not None else
                " (%s has one tyre model: the rear ones drawn %.0f mm wide too)" % (T, 1000 * own[0][4])))

    # the plate where the donor's is
    plate = donor.marker("REAR_LICENSE_PLATE")
    plate_solid = geo.solid("%s_LICENSE_PLATE_REAR" % T) or next(
        (x for x in geo.solids() if x.full_name == "%s_LICENSE_PLATE_REAR" % T), None)
    frame = donor.marker_frame("REAR_LICENSE_PLATE") if hasattr(donor, "marker_frame") else None
    quad = donor.plate_model() if hasattr(donor, "plate_model") and frame is not None else None
    if quad is not None and plate_solid is not None and plate_solid.entries:
        # the donor's own plate, as U1 lays it: its quad (US size, 0.30 x 0.14 m, the whole picture) hung from the
        # marker by its top edge, tilted as the marker is (up, side, facing), on the target's plate material
        qpos, quv, qtri = quad
        up, side, facing, at = frame[0, :3], frame[1, :3], frame[2, :3], frame[3, :3]
        world = at + qpos[:, 2:3] * up + qpos[:, 1:2] * side - qpos[:, 0:1] * facing
        world = place(world)
        n = facing / np.linalg.norm(facing)
        label = model.texture_label(plate_solid.textures[plate_solid.entries[0].texture], names)
        emit(plate_solid.full_name, [(label, [(world[k], n, tuple(quv[k])) for k in t]) for t in qtri])
        log("plate: %s's own plate (%.2f x %.2f m) on the marker, tilted %.0f degrees back" % (
            donor.car, np.ptp(qpos[:, 1]), np.ptp(qpos[:, 2]), np.degrees(np.arctan2(up[0], up[2]))))
    elif plate is not None and plate_solid is not None:
        pp = np.array([v.pos for st in plate_solid.strips for v in st.verts], float)
        delta = place(np.array(plate)) - (pp.max(0) + pp.min(0)) / 2
        tris = []
        names_ = names
        for e, st in zip(plate_solid.entries, plate_solid.strips):
            label = model.texture_label(plate_solid.textures[e.texture], names_)
            for a, b, c in st.triangles():
                tris.append((label, [(np.array(st.verts[k].pos) + delta,
                                      np.array(st.verts[k].normal or (0, 0, 0)) / 127.0, st.verts[k].st)
                                     for k in (a, b, c)]))
        emit(plate_solid.full_name, tris)

    tmp = tempfile.NamedTemporaryFile("w", suffix=".obj", delete=False, newline="\n")
    tmp.write("\n".join(lines) + "\n")
    tmp.close()
    try:
        for line in model.import_obj(geo, tmp.name, by_name):
            if "skipped" in line or "light material" in line:
                log(line)
    finally:
        os.unlink(tmp.name)

    # markers: the donor's lamps, exhausts and plate; the others moved with the body's box
    _move_markers(geo, res_geo_box(res.geo_before, T), np.array(_box(parts_a, place)), donor, place, log)
    res.geo_bytes = core.write_geometry(geo)
    # the collision volume: the target's, stretched from its body's box to the new one's
    import hp2collide as hc
    cv_name = next((v.name for v in hc.volumes(res.geo_bytes) if v.name.upper() == T + "_CV"), None) or next(
        (v.name for v in hc.volumes(res.geo_bytes) if v.name.upper().endswith("_CV")), None)
    if cv_name:
        before = hc.volume(res.geo_bytes, cv_name)
        new, vol = hc.fit(res.geo_bytes, cv_name, res_geo_box(res.geo_before, T), _box(parts_a, place))
        res.geo_bytes = new
        res.collision = (np.ptp(before.v, 0), np.ptp(vol.v, 0))
        log("collision: %s from %.2f x %.2f x %.2f m to %.2f x %.2f x %.2f m, with the body's box" % (
            (cv_name,) + tuple(res.collision[0]) + tuple(res.collision[1])))
    else:
        log("collision: %s has no collision volume, nothing to fit" % T)
    res.geo_after = core.read_geometry(res.geo_bytes)

    # pictures
    changed = []
    for k in range(1, 10):
        paint = opts.paints[(k - 1) % len(opts.paints)]
        big = atlas.picture(paint)
        for name, img in (("%s_SKIN%d" % (T, k), big), ("%s_SKIN%dB" % (T, k), big)):
            t = textures.get(name)
            if t is None or t.parent:
                continue
            tex.encode_into(tbuf, t, _resize(img, t.width, t.height))
            changed.append(name)
    if opts.lights:
        tsrc = _source(tpath)                 # the game's own lamp pictures, not the last conversion's
        own_tex = {t.name.upper(): t for t in tex.read_textures(tsrc)}
        for kind in ("HEADLIGHT", "BRAKELIGHT"):
            dim = _off_dim(donor, kind, own_tex, tsrc, T) if kind == "BRAKELIGHT" else 1.0
            if dim < 1.0:
                log("lamps: %s's brake lights OFF and broken at %.2f, so they are as much darker than ON as %s's own"
                    % (donor.car, dim, T))
            for state in ("OF", "ON", "DA"):
                src = donor.lamp_picture(kind, state)
                if src is None:
                    continue
                if state != "ON" and dim < 1.0:
                    src = src.copy()
                    src[..., :3] = np.clip(src[..., :3].astype(np.float64) * dim + 0.5, 0, 255).astype(np.uint8)
                for t in textures.values():
                    n = t.name.upper()
                    if not n.startswith("%s_%s" % (T, kind)) or t.parent:
                        continue
                    rest = n[len(T) + len(kind) + 1:]
                    if (state == "OF" and rest == "") or (state == "ON" and rest.startswith("_ON")) or \
                            (state == "DA" and rest.startswith("_DA")):
                        tex.encode_into(tbuf, t, _resize(src, t.width, t.height))
                        changed.append(t.name)
    if tire_tex:
        log("wheels: the donor's stock wheel in the skin; its see-through inner disc drawn as a solid circle")
    log("pictures changed: %s" % ", ".join(changed))
    res.tex_bytes = bytes(tbuf)

    # physics: in real size the wheels go where the donor's are; in fit they stay (or go back to) the game's own
    gb = open(gb_path, "rb").read()
    if opts.fit == "fit":
        new, plines = wheels_back(data, ctype.name, gb)
        if new is not None:
            res.globalb_bytes = new
            res.lines += plines
            log("%s: the wheels back to the game's own (%d values)" % (ctype.name, len(plines)))
        if opts.physics:
            log("physics: only with the original size, not taken")
    else:
        vals = {}
        for i, w in enumerate(("FL", "FR", "RR", "RL")):
            if own:
                x, y, z, rad, wid = own[i]
                vals.update({"Wheel%s.X" % w: x, "Wheel%s.Y" % w: y, "Wheel%s.Z" % w: z, "Wheel%s.Radius" % w: rad,
                             "Wheel%s.Width" % w: wid})
                if drawn:
                    # HP2 moves the drawn wheel (and brake) sideways by DrawY: the tyre's outer face to U1's +28
                    dw = drawn["FRONT" if i in (0, 1) else "REAR"]
                    vals["Wheel%s.DrawY" % w] = float(np.sign(y) * (abs(faces[i]) - dw / 2) - y)
                continue
            x = xf if i in (0, 1) else xr
            y = half_track if i in (0, 3) else -half_track
            vals.update({"Wheel%s.X" % w: x, "Wheel%s.Y" % w: y, "Wheel%s.Z" % w: zc, "Wheel%s.Radius" % w: radius})
        if opts.physics:
            theirs = dn.car_physics(donor.root, donor.car) if hasattr(dn, "car_physics") else None
            game = _game_values(data, ctype.name)
            if theirs is None or game is None:
                log("physics: %s has no car record, %s's stays" % (donor.car, T))
            else:
                adapted = adapt_physics(theirs, game)
                vals.update(adapted)
                log("physics: %s's own, as U1 has it: tyres, mass, size, centre of gravity, suspension, gearbox (%s, "
                    "%d gears), engine (%d-%d rpm, peak torque %.3f), drag and downforce, steering %.2f, brakes %.2f, "
                    "%s" % (
                        donor.car, _drive(adapted["TorqueSplit"]), adapted["NumGears"], adapted["IdleRPM"],
                        adapted["MaxRPM"], _peak(adapted), adapted["Steering"], adapted["Brake"],
                        "no speed limiter" if not adapted["SpeedLimiter"] else
                        "speed limiter %.0f mph" % adapted["SpeedLimiter"]))
        # the HP version shows the same model: its wheels (and physics) go with it
        group = [r.name for r in ph.records(gb) if r.name.upper() in (ctype.name.upper(), ctype.name.upper() + "HP")]
        res.globalb_bytes, plines = ph.apply(gb, {n: vals for n in group})
        res.lines += plines
        log("%s: %d values changed (the wheels moved to the donor's%s)" % (
            " and ".join(group), len(plines), ", physics" if opts.physics else ""))
    plate_picture(data, T, donor, res, log)
    skin_swatches(data, T, opts.paints, res, log)
    if opts.engine:
        engine_sound(data, ctype.name, donor, res, log)
    if opts.menu:
        menu_pictures(data, T, donor, res, log)
    if opts.menu or opts.specs:
        menu_texts(data, T, donor, res, log, names=opts.menu, specs=opts.specs)
    return res


def plate_picture(data, T, donor, res, log):
    """The donor's number plate on the car's own plate picture (GLOBALB's <T>_LICENSE_PLATE, 64x32), into
    res.globalb_bytes."""
    pic = donor.plate_picture() if hasattr(donor, "plate_picture") else None
    if pic is None:
        return
    gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    buf = bytearray(res.globalb_bytes or open(gb_path, "rb").read())
    t = next((t for t in tex.read_textures(buf) if t.name.upper() == T + "_LICENSE_PLATE"), None)
    if t is None or t.parent:
        log("plate: %s has no plate picture of its own, it stays" % T)
        return
    how = tex.encode_into(buf, t, _resize(pic, t.width, t.height))
    res.globalb_bytes = bytes(buf)
    log("plate: %s's number plate on %s (%s)" % (donor.car, t.name, how))


SKIN_INFO = 0x34601          # GLOBALB: 64-byte records {CarType index, SkinNumber, PrettyName[32], PaintType,
                             # LightMaterialNameHash, ColourSwatchHash, ...}, read by GetSkinInfo (0x188180)


def _skin_info(b):
    """(offset, size) of GLOBALB's SkinInfo chunk, or None."""
    def walk(p, end):
        while p + 8 <= end:
            cid, size = struct.unpack_from("<II", b, p)
            if cid == SKIN_INFO:
                return p + 8, size
            if cid & 0x80000000:
                got = walk(p + 8, p + 8 + size)
                if got:
                    return got
            p += 8 + size
        return None
    return walk(0, len(b))


def _skin_records(b, types):
    """[(record offset, car type index, skin number)] of SkinInfo's records of those car type indices."""
    at = _skin_info(b)
    if at is None:
        return []
    q, size = at
    out = []
    for r in range(q, q + size - 63, 64):
        ct, sn = struct.unpack_from("<ii", b, r)
        if ct in types:
            out.append((r, ct, sn))
    return out


def _type_indices(gb, T):
    """The car type indices (SkinInfo's CarType: the records' order) of T and its HP version."""
    names = (T.upper(), T.upper() + "HP")
    return {i for i, r in enumerate(carinfo.car_type_records(gb)) if r.name.upper() in names}


def _lab(rgb):
    """CIE L*a*b* of sRGB colours 0..1, (n, 3)."""
    c = np.asarray(rgb, np.float64).reshape(-1, 3)
    c = np.where(c > 0.04045, ((c + 0.055) / 1.055) ** 2.4, c / 12.92)
    xyz = c @ np.array([[0.4124, 0.3576, 0.1805], [0.2126, 0.7152, 0.0722], [0.0193, 0.1192, 0.9505]]).T
    xyz /= (0.9505, 1.0, 1.089)
    f = np.where(xyz > 0.008856, np.cbrt(xyz), 7.787 * xyz + 16 / 116)
    return np.stack([116 * f[:, 1] - 16, 500 * (f[:, 0] - f[:, 1]), 200 * (f[:, 1] - f[:, 2])], 1)


def _swatch_choices(gb):
    """[(name, colour 0..1, paint type, light material hash)] of the plain colour swatches (COLORSWATCH_<colour>: not a
    car's own NFS one, the cops', a stripe or the frame) that some skin of the game uses: the colour the car select
    shows (its 16x16 picture's middle; most share BLACK's pixels with a palette of their own), and the paint type and
    light material the game's skins with it have most."""
    import collections
    ts = {t.hash: t for t in tex.read_textures(gb)}
    at = _skin_info(gb)
    if at is None:
        return []
    q, size = at
    used = collections.defaultdict(collections.Counter)
    for r in range(q, q + size - 63, 64):
        pt, lm, sw = struct.unpack_from("<III", gb, r + 40)
        used[sw][(pt, lm)] += 1
    out = []
    for h, t in ts.items():
        n = t.name.upper()
        if not n.startswith("COLORSWATCH_") or h not in used:
            continue
        rest = n[len("COLORSWATCH_"):]
        if rest.startswith("NFS") or rest in ("COP", "FRAME") or "STRIP" in rest:
            continue
        src = ts.get(t.parent, t)
        if src.parent or src.bpp not in (4, 8):
            continue
        idx = tex.indices(src, gb)[4:12, 4:12].reshape(-1)
        pal = tex.palette(t, gb)
        c = pal[np.where(idx < len(pal), idx, 0)][:, :3].mean(0) / 255.0
        (pt, lm), _ = used[h].most_common(1)[0]
        out.append((n, tuple(c), pt, lm, h))
    return out


def _colour_name(swatch):
    """A swatch's colour as a skin's PrettyName: DARKSILVER -> Dark Silver, PURPLESILVE -> Purple Silver."""
    n = swatch.upper()
    if n.endswith("SILVE"):
        n += "R"
    for first in ("DARK", "DEEP", "DULL", "LIGHT", "MID", "FOREST", "SKY", "TAN", "BLUE", "GREEN", "PURPLE"):
        if n.startswith(first) and len(n) > len(first):
            return first.title() + " " + n[len(first):].title()
    return n.title()


def skin_swatches(data, T, paints, res, log):
    """The car select's colour swatches of the car type and its HP version matched to the paints its skins now have
    (skin k: paints[k-1]): each skin's SkinInfo takes the nearest plain swatch (CIE L*a*b*, lightness at half) and the paint type and light
    material the game's skins with that swatch have (the light material is how CARSKIN is lit), and the swatch's colour
    as its name. Into
    res.globalb_bytes."""
    gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    b = bytearray(res.globalb_bytes or open(gb_path, "rb").read())
    choices = _swatch_choices(_source(gb_path))
    recs = _skin_records(b, _type_indices(b, T))
    if not choices or not recs or not paints:
        log("swatches: no SkinInfo for %s, the car select's colours stay" % T)
        return
    labs = _lab([c[1] for c in choices])
    done = []
    for r, ct, sn in recs:
        paint = paints[(sn - 1) % len(paints)]
        d = labs - _lab([paint])[0]
        d[:, 0] *= 0.5              # lightness counts half (as CIE94 has it): a dark orange is an orange, not a red
        k = int(np.argmin((d ** 2).sum(1)))
        name, _, pt, lm, h = choices[k]
        struct.pack_into("<III", b, r + 40, pt, lm, h)
        pretty = _colour_name(name[len("COLORSWATCH_"):])
        b[r + 8:r + 40] = pretty.encode("latin-1")[:31].ljust(32, b"\0")
        done.append("%d %s" % (sn, pretty))
    res.globalb_bytes = bytes(b)
    log("swatches: %s" % ", ".join(done))


def _skins_back(gb, gb_path, T):
    """GLOBALB with the SkinInfo records of the car type and its HP version as GLOBALB.BUN.orig has them, or None."""
    if not os.path.exists(gb_path + ".orig"):
        return None
    orig = open(gb_path + ".orig", "rb").read()
    o = {(ct, sn): r for r, ct, sn in _skin_records(orig, _type_indices(orig, T))}
    b = bytearray(gb)
    for r, ct, sn in _skin_records(b, _type_indices(b, T)):
        if (ct, sn) in o:
            b[r:r + 64] = orig[o[(ct, sn)]:o[(ct, sn)] + 64]
    return bytes(b) if bytes(b) != bytes(gb) else None


def _plate_back(gb, gb_path, T):
    """GLOBALB with <T>_LICENSE_PLATE as GLOBALB.BUN.orig has it, or None when it is so already."""
    if not os.path.exists(gb_path + ".orig"):
        return None
    orig = open(gb_path + ".orig", "rb").read()
    o = next((t for t in tex.read_textures(orig) if t.name.upper() == T + "_LICENSE_PLATE"), None)
    buf = bytearray(gb)
    t = next((t for t in tex.read_textures(buf) if t.name.upper() == T + "_LICENSE_PLATE"), None)
    if o is None or t is None or t.parent or o.parent or list(o.mips()) != list(t.mips())             or o.palette_size != t.palette_size:
        return None
    # byte for byte: its pixels and palette as they were (a picture encoded again can order its palette otherwise)
    spans = [(off, n) for _, _, _, off, n in t.mips()] + [(t.palette_at, t.palette_size)]
    for off, n in spans:
        buf[t.base + off:t.base + off + n] = orig[o.base + off:o.base + off + n]
    return bytes(buf) if bytes(buf) != bytes(gb) else None


def engine_sound(data, name, donor, res, log):
    """The donor's engine sound for the car type and its HP version: a bank of their own (SOUND\\U1E<car>.MSB/.MSH,
    listed in data\\index.txt) and the records' sound fields; the fit by the car's rpm as the conversion leaves it.
    The replaced car's own bank, horn and levels are read from the game's original record."""
    import hp2u1engine as eng
    gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    gb = res.globalb_bytes or open(gb_path, "rb").read()
    recs = carinfo.car_type_records(gb)
    origs = carinfo.car_type_records(_source(gb_path))
    group = [r for r in recs if r.name.upper() in (name.upper(), name.upper() + "HP")]
    own = next((r for r in group if r.name.upper() == name.upper()), None)
    first = next((o for o in origs if o.name.upper() == name.upper()), None)
    if own is None or first is None:
        log("engine sound: no %s record, not taken" % name)
        return
    raw = bytearray(own.raw)
    raw[eng.BANK:eng.FIELDS_END] = first.raw[eng.BANK:eng.FIELDS_END]
    try:
        made = eng.build(data, bytes(raw), donor.root, donor.car, log=log)
    except (OSError, ValueError) as e:
        log("engine sound: not taken (%s)" % e)
        return
    if made is None:
        return
    bank, msh, msb, fields, pit = made
    b = bytearray(gb)
    for r in group:
        b[r.offset:r.offset + len(r.raw)] = eng.put_fields(r.raw, fields)
    res.globalb_bytes = bytes(b)
    res.more[os.path.join(data, "SOUND", bank + ".MSH")] = msh
    res.more[os.path.join(data, "SOUND", bank + ".MSB")] = msb
    res.more[os.path.join(data, "SOUND", bank + ".PIT")] = pit       # the port's pitch (the PS2 never reads it)
    idx = eng.index_lines(data, bank)
    if idx is not None:
        res.more[os.path.join(data, "index.txt")] = idx
    res.engine = bank
    log("engine sound: %s -> SOUND\\%s for %s" % (donor.car, bank, " and ".join(r.name for r in group)))


# ---- the car's name in the menus ----------------------------------------------------------------------------------------

FRONTB = os.path.join("FRONTEND", "FRONTB.BUN")
# the car select's name picture (CARLOGO_<CAR>, 832x80: the maker small over the model, left-aligned) is drawn at most
# 200 of 255 opaque on the disc; the maker's badge (<CAR>, 256x256) fills most of its square
LOGO_ALPHA = 200
LOGO_BOX = (6, 5, 820, 70)          # x, y, w, h: where the stock names lie (x 2..15, 60 to 75 high)
BADGE_BOX = (16, 16, 224, 224)
THUMB_INSIDE = (3, 3, 58, 34)       # x, y, w, h: the car select strip icon's picture inside its frame (64x40) ...
THUMB_CORNER = 20                   # ... less its cut corner: x + y below this is the frame
THUMB_GROUND = (75, 75, 75)         # what the badge lies on: the game's own icon inside (THUMBNAIL_UNKNOWN's grey)


def _thumbnail(buf, T):
    """(the picture the car select strip shows for the target, [the other cars' icons that show it too]): the screens'
    THUMBNAIL_<car type> objects name their picture (SetupThumbnails, 0x196040, shows THUMBNAIL_<the car type's name>);
    the Vanquish's THUMBNAIL_ASTON is its own, BMWM5's THUMBNAIL_BMW_4 is the cop M5's too. (None, []) if none."""
    import hp2screens as sc
    own = {"THUMBNAIL_" + T, "THUMBNAIL_%sHP" % T}
    uses = {}
    for screen in sc.read_screens(FRONTB, buf):
        for o in screen.objects:
            if o.kind != sc.BITMAP:
                continue
            name = bytes(buf[o.at + 16:o.at + 40]).split(b"\0")[0].decode("latin-1").upper()
            if name.startswith("THUMBNAIL_"):
                uses.setdefault(struct.unpack_from("<I", buf, o.at + 80)[0], set()).add(name)
    mine = {h for h, names in uses.items() if names & own}
    if len(mine) != 1:
        return None, []
    h = mine.pop()
    return h, sorted(n[len("THUMBNAIL_"):] for n in uses[h] - own)


def _thumb_picture(frame, badge):
    """The strip icon: the game's own frame (its 64x40 icon with the picture inside replaced) round the middle band of
    the maker's badge, cut as wide as the badge and as high as the inside allows (as the game's own icons are close
    cuts of their makers' badges), on the game's grey."""
    from PIL import Image
    x0, y0, w, h = THUMB_INSIDE
    a = badge[..., 3] > 16
    ys, xs = np.nonzero(a)
    if not len(xs):
        return None
    bx0, bx1, by0, by1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
    cw = bx1 - bx0
    ch = cw * h / w
    cy = (by0 + by1) / 2
    crop = Image.fromarray(badge, "RGBA").crop((int(bx0), int(round(cy - ch / 2)), int(bx1), int(round(cy + ch / 2))))
    pic = Image.new("RGBA", (w, h), THUMB_GROUND + (255,))
    pic.alpha_composite(crop.resize((w, h), Image.LANCZOS))
    pic = np.asarray(pic)
    out = frame.copy()
    yy, xx = np.mgrid[y0:y0 + h, x0:x0 + w]
    inside = xx + yy >= THUMB_CORNER
    out[y0:y0 + h, x0:x0 + w, :3][inside] = pic[..., :3][inside]
    return out


def _content(rgba, th=8):
    """The picture cut to its texels that show (alpha over th)."""
    ys, xs = np.where(rgba[..., 3] > th)
    if not len(xs):
        return rgba
    return rgba[ys.min():ys.max() + 1, xs.min():xs.max() + 1]


def _fit(rgba, w, h, box, centre=False, alpha_max=255):
    """A w x h see-through picture with rgba's content scaled to fit box (left-aligned, or centred) and its alpha at
    most alpha_max."""
    from PIL import Image
    c = _content(rgba)
    bx, by, bw, bh = box
    k = min(bw / c.shape[1], bh / c.shape[0])
    nw, nh = max(1, int(round(c.shape[1] * k))), max(1, int(round(c.shape[0] * k)))
    img = np.asarray(Image.fromarray(c, "RGBA").resize((nw, nh), Image.Resampling.LANCZOS)).copy()
    if alpha_max < 255:
        img[..., 3] = (img[..., 3].astype(np.uint16) * alpha_max // 255).astype(np.uint8)
    out = np.zeros((h, w, 4), np.uint8)
    x = bx + ((bw - nw) // 2 if centre else 0)
    y = by + (bh - nh) // 2
    out[y:y + nh, x:x + nw] = img
    return out


def _with_decor(name, base, hp):
    """CARLOGO_<CAR>HP made for a new name: the HP picture is the plain name with a decor to its right (a red line from
    the name to the NFS letters at the end). That decor (the HP picture right of the plain name) goes over the new
    name where it stands; a longer new name shortens the line from its left end, the letters stay."""
    cols = np.where((base[..., 3] > 8).any(0))[0]
    start = int(cols.max()) + 4 if len(cols) else 0
    right = np.where((name[..., 3] > 8).any(0))[0]
    start = max(start, int(right.max()) + 12 if len(right) else 0)
    out = name.copy()
    if start < hp.shape[1]:
        out[:, start:] = hp[:, start:]
    return out


def menu_pictures(data, T, donor, res, log):
    """The car select's pictures of the target made the donor's: CARLOGO_<T> (and CARLOGO_<T>HP, with its decor) from
    the donor game's name picture, <T> (the maker's badge) from its maker's. A badge other cars show too (BMWZ8 shows
    BMWM5's pixels) stays: it would change theirs. Into res.more[FRONTB]."""
    path = os.path.join(data, FRONTB)
    if not os.path.isfile(path):
        log("menus: no %s, the name pictures stay" % FRONTB)
        return
    if not hasattr(donor, "menu_pictures"):
        return
    logo, badge = donor.menu_pictures()
    buf = bytearray(res.more.get(path) or open(path, "rb").read())
    orig = _source(path)
    texs = tex.read_textures(buf)
    by = {t.name.upper(): t for t in texs}
    oby = {t.name.upper(): t for t in tex.read_textures(orig)}
    done = []
    if logo is not None:
        t = by.get("CARLOGO_" + T)
        if t is not None and not t.parent:
            name = _fit(logo, t.width, t.height, LOGO_BOX, alpha_max=LOGO_ALPHA)
            buf, how = tex.replace(buf, t, name, textures=texs)
            res.menu_logo = name
            done.append(t.name)
            h, ob = by.get("CARLOGO_%sHP" % T), oby.get("CARLOGO_%sHP" % T)
            if h is not None and not h.parent and ob is not None and ("CARLOGO_" + T) in oby:
                hp_pic = _with_decor(name, tex.decode(oby["CARLOGO_" + T], orig), tex.decode(ob, orig))
                buf, how = tex.replace(buf, h, hp_pic, textures=texs)
                done.append(h.name)
    else:
        log("menus: %s has no name picture in its game, CARLOGO_%s stays" % (donor.car, T))
    t = by.get(T)
    if badge is not None and t is not None and not t.parent:
        sharing = [k.name for k in texs if k.parent == t.hash]
        if sharing:
            log("menus: the badge %s stays: %s show%s it too" % (T, ", ".join(sharing), "" if len(sharing) > 1 else "s"))
        else:
            buf, how = tex.replace(buf, t, _fit(badge, t.width, t.height, BADGE_BOX, centre=True), textures=texs)
            done.append(t.name)
    elif t is not None and badge is None:
        log("menus: %s's maker (%s) has no badge in its game, %s stays" % (donor.car, donor.make() or "?", T))
    th, others = _thumbnail(buf, T)
    t = next((k for k in texs if k.hash == th), None)
    ot = oby.get(t.name.upper()) if t is not None else None
    if badge is not None and t is not None and ot is not None and not t.parent and (t.width, t.height) == (64, 40):
        if others:
            log("menus: the strip icon %s stays: %s show%s it too" % (t.name, ", ".join(others),
                                                                       "" if len(others) > 1 else "s"))
        else:
            pic = _thumb_picture(tex.decode(ot, orig), badge)
            if pic is not None:
                buf, how = tex.replace(buf, t, pic, textures=texs)
                done.append(t.name)
    if done:
        res.more[path] = bytes(buf)
        log("menus: %s from %s's" % (", ".join(done), donor.car))


MENU_KEYS = ("full_name", "short_name")


def _menu_rows(stats, T):
    """[(car type, its row's ids)] of the target and its HP version (they show one model), as far as the row is a car's
    own: a row shared with another car would change that car's texts too; and the cars that leave theirs."""
    rows, kept = [], []
    group = [n for n in (T, T + "HP") if any(r.name == n for r in stats.records)]
    for car in group:
        ids, own = stats.row_of(car)
        others = [o for o in stats.shared_with(car) if o not in group]
        if own and not others:
            rows.append((car, ids))
        else:
            kept.append((car, others))
    return rows, kept


def spec_texts(specs, lang):
    """{key: text} of the specs as the language shows them: in English 0-60 mph and bhp; the others 0-100 km/h (a
    little longer), the French and Swedish power in metric horsepower; the French decimal comma. As HP2's own rows."""
    bhp, t, mph = float(specs["bhp"]), float(specs["zero_to_60"]), float(specs["top_mph"])
    kph = 250 if round(mph) == 155 else int(round(mph * 1.609344))
    if lang != "ENGLISH":
        t = t * 1.025
    time = "%.1f" % t
    if lang == "FRENCH":
        time = time.replace(".", ",")
    elif lang != "ENGLISH" and time.endswith(".0"):
        time = time[:-2]
    power = bhp * 1.0139 if lang in ("FRENCH", "SWEDISH") else bhp
    return {"zero_to_60": time, "top_mph": "%d" % round(mph), "top_kph": "%d" % kph, "bhp": "%d" % round(power)}


def menu_texts(data, T, donor, res, log, names=True, specs=None):
    """The target's (and its HP version's) full and short names made the donor's, from its game's own texts in each
    language (English where a language has none or the game's letters cannot show it), and with specs its 0-60, top
    speed and power. Only rows of the car's own: a shared one would change the others. Into res.more."""
    import hp2stats as st
    import hp2text as tx
    stats = st.Stats(data)
    try:
        rows, kept = _menu_rows(stats, T)
    except StopIteration:
        return
    for car, others in kept:
        log("menus: %s has no texts of its own (%s), they stay" % (car, ", ".join(others) or "it shows another car's"))
    if not rows:
        return
    names = names and hasattr(donor, "menu_texts")
    theirs = donor.menu_texts() if names else {}
    eng = theirs.get("ENGLISH", {})
    short = eng.get("short_name") or donor.car
    fallback = {"short_name": short, "full_name": eng.get("full_name") or (
        "%s %s" % (donor.make().title(), short) if donor.make() and donor.make() != "GENERIC" else short)}
    for lang, lf in stats.langs.items():
        mine = theirs.get(lang, {})
        want = {}
        if names:
            for key in MENU_KEYS:
                for s in (mine.get(key), fallback[key]):
                    if not s:
                        continue
                    # U1's names carry an article in some languages ("la Nissan 350Z"); HP2's never do ("BMW M5")
                    first = s.split(" ", 1)
                    if len(first) == 2 and first[0].isalpha() and first[0].islower():
                        s = first[1]
                    try:
                        want[key] = tx.from_text(s, lf.cyrillic)
                    except ValueError:
                        continue
                    break
        if specs:
            for key, s in spec_texts(specs, lang).items():
                want[key] = tx.from_text(s, lf.cyrillic)
        changed = False
        for car, ids in rows:
            for key, b in want.items():
                i = ids.get(key)
                if i is not None and i in lf.texts and lf.texts[i] != b:
                    lf.texts[i] = b
                    changed = True
        if changed:
            res.more[tx.lang_path(data, lang)] = lf.build()
    if names:
        res.menu_name = fallback["full_name"]
    done = (["names %s / %s" % (fallback["full_name"], fallback["short_name"])] if names else []) + (
        ["specs %s bhp, 0-60 %s s, %s mph" % (specs["bhp"], specs["zero_to_60"], specs["top_mph"])] if specs else [])
    log("menus: %s now: %s, in %d languages" % (
        " and ".join(c for c, _ in rows), "; ".join(done), sum(1 for p in res.more if p.endswith(".lang"))))


def menus_back(data, T, log=print):
    """{path: bytes} with the target's name pictures and texts as the game's originals have them (the others untouched)."""
    import hp2stats as st
    import hp2text as tx
    out = {}
    path = os.path.join(data, FRONTB)
    if os.path.exists(path + ".orig"):
        buf = bytearray(open(path, "rb").read())
        orig = open(path + ".orig", "rb").read()
        texs = tex.read_textures(buf)
        by = {t.name.upper(): t for t in texs}
        oby = {t.name.upper(): t for t in tex.read_textures(orig)}
        back = []
        th, _ = _thumbnail(buf, T)
        thumb = next((k.name.upper() for k in texs if k.hash == th), None)
        for name in ("CARLOGO_" + T, "CARLOGO_%sHP" % T, T) + ((thumb,) if thumb else ()):
            t, o = by.get(name), oby.get(name)
            if t is None or o is None or t.parent:
                continue
            same = (t.width, t.height, t.bpp, t.image_size, t.palette_size) == \
                (o.width, o.height, o.bpp, o.image_size, o.palette_size)
            if same:
                # the disc's bytes as they were (pixels, then palette): exact, not encoded again
                changed = False
                for at, size, oat in ((t.image_at, t.image_size, o.image_at), (t.palette_at, t.palette_size, o.palette_at)):
                    a, b = t.base + at, o.base + oat
                    if size and buf[a:a + size] != orig[b:b + size]:
                        buf[a:a + size] = orig[b:b + size]
                        changed = True
                if changed:
                    back.append(t.name)
                continue
            was = tex.decode(o, orig)
            if was is not None and not np.array_equal(was, tex.decode(t, buf)):
                buf, _ = tex.replace(buf, t, was, textures=texs)
                back.append(t.name)
        if back:
            out[path] = bytes(buf)
            log("menus: %s put back" % ", ".join(back))
    try:
        stats = st.Stats(data)
        rows, _ = _menu_rows(stats, T)
    except (StopIteration, OSError):
        return out
    for lang, lf in stats.langs.items():
        p = tx.lang_path(data, lang)
        if not os.path.exists(p + ".orig"):
            continue
        o = tx.LangFile(open(p + ".orig", "rb").read())
        changed = False
        for car, ids in rows:
            for key in st.SPEC_KEYS:
                i = ids.get(key)
                if i in lf.texts and i in o.texts and lf.texts[i] != o.texts[i]:
                    lf.texts[i] = o.texts[i]
                    changed = True
        if changed:
            out[p] = lf.build()
    return out


# the physics the donor's own takes the place of (hp2physics groups): the rest (aero, controls, class) stays the target's
PHYSICS_GROUPS = ("Body", "Tyres", "Suspension", "Gearbox", "Engine", "Aero", "Control")


def _peak(v):
    return max(v["Torque%d" % i] for i in range(9))


def _drive(split):
    return "rear drive" if split > 0.99 else "front drive" if split < 0.01 else "four-wheel drive"


def adapt_physics(theirs, game):
    """{field: value}: the donor's physics (hp2donor.car_physics) for the target's car type, every value as U1's stock
    car record has it (the two games' records read the same, U1's shifted): nothing scaled to the target (game, the
    target's values, is not used)."""
    import hp2physics as ph
    names = [n for _, _, n, g, _ in ph.FIELDS if g in PHYSICS_GROUPS]
    return {n: theirs[n] for n in names if n in theirs}


def _game_values(data, ctype_name):
    """{field: value} of the car type as the game has it (GLOBALB.BUN.orig, kept the first time it changed), or None."""
    import hp2physics as ph
    gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    p = gb_path + ".orig" if os.path.exists(gb_path + ".orig") else gb_path
    rec = next((r for r in ph.records(open(p, "rb").read()) if r.name.upper() == ctype_name.upper()), None)
    return ph.read_values(rec.raw) if rec is not None else None


LAMPS = ("HEADLIGHT", "BRAKELIGHT")


def _own_pictures_back(tbuf, textures, tpath, T, log, kinds=LAMPS):
    """The target's lamp pictures (or the kinds given) in the shared pack as the game's original has them (its skins
    are all drawn anew): a lamp an earlier conversion changed and this one does not (lights off, or a state the donor has
    no picture of) is the game's again. Other cars' pictures are not touched. Answers the names put back."""
    orig = tpath + ".orig"
    if not os.path.exists(orig):
        return []
    obuf = open(orig, "rb").read()
    back = []
    for t in tex.read_textures(obuf):
        n = t.name.upper()
        if t.parent or not any(n.startswith("%s_%s" % (T, k)) for k in kinds):
            continue
        now = textures.get(n)
        if now is None or now.parent:
            continue
        rgba = tex.decode(t, obuf)
        if rgba is None:
            continue
        if (now.width, now.height) != (t.width, t.height):
            rgba = _resize(rgba, now.width, now.height)
        if tex.encode_into(tbuf, now, rgba) != "unchanged":
            back.append(now.name)
    if back:
        log("put back as the game has them: %s" % ", ".join(back))
    return back


def wheels_back(data, ctype_name, gb=None, physics=False):
    """(GLOBALB bytes, lines) with the car type's and its HP version's wheels (and with physics, the physics a
    conversion takes: tyres, body, suspension, gearbox, engine, aero and controls) as the game's original has them;
    (None, []) when they are."""
    import hp2physics as ph
    gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    if not os.path.exists(gb_path + ".orig"):
        return None, []
    new = gb if gb is not None else open(gb_path, "rb").read()
    orig = ph.records(open(gb_path + ".orig", "rb").read())
    groups = {n: g for _, _, n, g, _ in ph.FIELDS}
    lines = []
    for name in (ctype_name.upper(), ctype_name.upper() + "HP"):
        rec = next((r for r in orig if r.name.upper() == name), None)
        if rec is None:
            continue
        vals = {k: v for k, v in ph.read_values(rec.raw).items()
                if (k.startswith("Wheel") and k.split(".")[-1] in ("X", "Y", "Z", "Radius", "Width", "DrawY")) or
                (physics and (groups.get(k) in PHYSICS_GROUPS or k == "SpeedLimiter"))}
        new, ls = ph.apply(new, {rec.name: vals})
        lines += ls
        if physics and ls:
            # the mass and size back, the inertia the game's own: made again from them it can differ in its last bit
            now = next(r for r in ph.records(new) if r.name.upper() == name)
            if all(ph.read_values(now.raw)[k] == ph.read_values(rec.raw)[k] for k in ("Mass", "LengthX", "WidthY", "HeightZ")):
                new = bytearray(new)
                new[now.offset + INERTIA[0]:now.offset + INERTIA[1]] = rec.raw[INERTIA[0]:INERTIA[1]]
                new = bytes(new)
    return (new, lines) if lines else (None, [])


INERTIA = (496, 540)     # the CarType record's inertia (three rows, hp2physics.write_values makes them from the box)


def restore_car(data, target, log=print):
    """A converted car put back as the game has it, without touching the other cars: its GEOMETRY.geo, its skins and
    lamps in CARS/TEXTURES.tex, its car type's wheels and physics in GLOBALB. Answers {path: new bytes} of what
    differs."""
    import hp2assets as cli
    T = target.upper()
    out = {}
    gpath = cli.car_file(data, T)
    if os.path.exists(gpath + ".orig"):
        o = open(gpath + ".orig", "rb").read()
        if o != open(gpath, "rb").read():
            out[gpath] = o
    tpath = os.path.join(data, cli.CAR_TEXTURES)
    tbuf = bytearray(open(tpath, "rb").read())
    textures = {t.name.upper(): t for t in tex.read_textures(tbuf)}
    if _own_pictures_back(tbuf, textures, tpath, T, log, kinds=("SKIN",) + LAMPS):
        out[tpath] = bytes(tbuf)
    ctype = cli.car_type_of(data, T)
    if ctype is not None:
        gb_path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
        new, lines = wheels_back(data, ctype.name, physics=True)
        for l in lines:
            log(l)
        sound = _engine_back(new or open(gb_path, "rb").read(), gb_path, ctype.name)
        if sound is not None:
            new = sound
            log("%s: engine sound back to the game's own" % ctype.name)
        plate = _plate_back(new or open(gb_path, "rb").read(), gb_path, T)
        if plate is not None:
            new = plate
            log("%s: number plate back to the game's own" % T)
        skins = _skins_back(new or open(gb_path, "rb").read(), gb_path, T)
        if skins is not None:
            new = skins
            log("%s: the car select's colour swatches back to the game's own" % T)
        if new is not None:
            out[gb_path] = new
    out.update(menus_back(data, T, log))
    return out


def _engine_back(gb, gb_path, name):
    """GLOBALB with the car type's (and its HP version's) engine sound fields as the original has them, or None."""
    import hp2u1engine as eng
    if not os.path.exists(gb_path + ".orig"):
        return None
    origs = {o.name.upper(): o for o in carinfo.car_type_records(open(gb_path + ".orig", "rb").read())}
    b = bytearray(gb)
    for r in carinfo.car_type_records(gb):
        o = origs.get(r.name.upper())
        if o is None or r.name.upper() not in (name.upper(), name.upper() + "HP"):
            continue
        if r.raw[eng.BANK:eng.FIELDS_END] != o.raw[eng.BANK:eng.FIELDS_END]:
            b[r.offset + eng.BANK:r.offset + eng.FIELDS_END] = o.raw[eng.BANK:eng.FIELDS_END]
    return bytes(b) if bytes(b) != bytes(gb) else None


def _source(path):
    """The disc's copy of a game file (<file>.orig, kept the first time it was changed) or the file: a car converted
    again starts from the game's own files, not from the last conversion."""
    orig = path + ".orig"
    return open(orig if os.path.exists(orig) else path, "rb").read()


def _wheel_arrays(w, donor, segments=24):
    """(pos, normal, uv, [(texture, triangles (k, 3), disc)]) of a donor wheel. A flat quad whose picture is see-through
    at its corners (U1's dark disc behind the rim, cut round by its alpha) becomes a real circle: HP2 draws the skin
    opaque, and the quad's corners would stand out of the tyre."""
    pos = w.pos.astype(np.float64)
    nrm = w.normal.astype(np.float64) if w.normal is not None else np.zeros_like(pos)
    uv = w.uv.astype(np.float64) if w.uv is not None else np.zeros((len(pos), 2))
    P, N, U, mats = [pos], [nrm], [uv], []
    count = len(pos)
    for m in w.materials:
        idx = m.indices[:len(m.indices) // 3 * 3].reshape(-1, 3)
        if not len(idx):
            continue
        rgba = donor.picture(m.texture)[0]
        vs = np.unique(idx)
        flat = np.ptp(pos[vs], 0)
        disc = False
        if rgba is not None and len(idx) <= 4 and rgba.shape[2] == 4:
            h, wd = rgba.shape[:2]
            px = np.clip((uv[vs] % 1.0) * [wd, h], 0, [wd - 1, h - 1]).astype(int)
            axis = int(np.argmin(flat))
            disc = flat[axis] < 1e-4 and (rgba[px[:, 1], px[:, 0], 3] == 0).all()
        if not disc:
            mats.append((m.texture, idx, False, m.light))
            continue
        # the circle in the quad's plane, its UVs by the quad's own affine mapping
        a, b = [k for k in range(3) if k != axis]
        q = pos[vs]
        centre = (q.max(0) + q.min(0)) / 2
        r = min(np.ptp(q[:, a]), np.ptp(q[:, b])) / 2
        M = np.c_[q[:, a], q[:, b], np.ones(len(q))]
        A = np.linalg.lstsq(M, uv[vs], rcond=None)[0]
        t = np.linspace(0, 2 * np.pi, segments, endpoint=False)
        ring = np.repeat(centre[None], segments + 1, 0)
        ring[1:, a] += r * np.cos(t)
        ring[1:, b] += r * np.sin(t)
        ring_uv = np.c_[ring[:, a], ring[:, b], np.ones(len(ring))] @ A
        n0 = nrm[vs].mean(0)
        e1, e2 = pos[idx[0, 1]] - pos[idx[0, 0]], pos[idx[0, 2]] - pos[idx[0, 0]]
        face = np.cross(e1, e2)                        # the quad's own winding, kept
        fan = np.array([[0, 1 + k, 1 + (k + 1) % segments] for k in range(segments)])
        f1 = np.cross(ring[fan[0, 1]] - ring[0], ring[fan[0, 2]] - ring[0])
        if np.dot(f1, face) < 0:
            fan = fan[:, [0, 2, 1]]
        P.append(ring)
        N.append(np.repeat(n0[None], len(ring), 0))
        U.append(ring_uv)
        mats.append((m.texture, fan + count, True, m.light))
        count += len(ring)
    return np.concatenate(P), np.concatenate(N), np.concatenate(U), mats


class WheelFrame:
    """A donor wheel as _wheel_arrays gives it (pos, normal, uv, mats [(texture, triangles, disc, light)]) with its box's
    centre and which way its outer face looks: outer_plus, +y (U1's wheels are right ones, the outer face at y ~0 and
    the hub's back at +y: outer_plus False)."""

    def __init__(self, pos, normal, uv, mats, own):
        self.pos, self.normal, self.uv, self.mats = pos, normal, uv, mats
        self.centre = (pos.max(0) + pos.min(0)) / 2
        p = pos[:own] - self.centre
        # the dark disc behind the rim (made a circle by _wheel_arrays) is on the hub's back, so the outer face is the
        # other side; a wheel without one: by the normals of its outermost tenth in y (the RX7's and the Eclipse's rims
        # reach the back, where that rule reads them the wrong way round)
        disc_v = np.unique(np.concatenate([idx.reshape(-1) for t, idx, disc, l in mats if disc] or [np.zeros(0, int)]))
        if len(disc_v):
            self.outer_plus = bool(pos[disc_v, 1].mean() < self.centre[1])
        else:
            self.outer_plus = bool(normal[:own][p[:, 1] > np.percentile(p[:, 1], 90), 1].mean() > 0) \
                if np.abs(normal[:own]).sum() else True
        # how deep the spokes reach from the outer face (their back), inwards from the centre: the rim's vertices
        # between the hub and the barrel
        r = np.hypot(p[:, 0], p[:, 2])
        rmax = np.ptp(p[:, 0]) / 2                  # the tyre's (a square's corners would make r larger)
        spokes = (r > 0.15 * rmax) & (r < 0.6 * rmax)
        inward = -p[:, 1] if self.outer_plus else p[:, 1]
        self.spoke_back = float(np.percentile(inward[spokes], 95)) if spokes.any() else 0.0
        self.inner = float(inward.max())


def wheel_frame(w, donor):
    return WheelFrame(*_wheel_arrays(w, donor), len(w.pos))


BRAKE_GAP = 0.01        # the brake disc this far behind the spokes' back (m)
U1_WHEEL_Y = 0.184      # U1 stretches its wheel model's y by the record's width / this (Speed.exe 0x6f1ccc)


def u1_tyre(pos, normal, width):
    """(pos, normal) of a U1 wheel model as U1 draws it, about the wheel's centre: y * width / 0.184 - width / 2
    (its outer face at -width / 2, a right wheel), x and z as they are (its own radius; the solid's pivot, 0.961 on
    the 350Z, is not applied: U1 does not apply pivots, its spoilers' are metres off)."""
    k = width / U1_WHEEL_Y
    p = pos.astype(np.float64).copy()
    p[:, 1] = p[:, 1] * k - width / 2
    n = normal.astype(np.float64).copy()
    n[:, 1] /= k
    ln = np.linalg.norm(n, axis=1, keepdims=True)
    n = np.where(ln > 1e-9, n / np.maximum(ln, 1e-9), n)
    return p, n


def _brake_depth(wheel):
    """The y of the U1 wheel model's brake marker (0 without one)."""
    import hp2donor as dn
    for h, m in getattr(wheel, "frames", None) or []:
        if h == dn.BRAKE_MARKER:
            return float(np.asarray(m, np.float64).reshape(4, 4)[3, 1])
    return 0.0


def u1_brake(brake, wheel, donor, width, drawn_width):
    """(pos, normal, uv, mats) of the donor's stock brake as U1 draws it (Speed.exe 0x56fb6b), about the drawn
    wheel's centre: as it is (a right one, HP2 mirrors it in y for the left as U1 does), moved in by the wheel's brake
    marker stretched with the tyre (marker y * width / 0.184), or to the tyre's middle without a marker. width: the
    wheel's own (the record's), drawn_width: that of the tyre model HP2 draws there."""
    bp, bn, buv, bmats = _wheel_arrays(brake, donor)
    d = _brake_depth(wheel)
    h = d * width / U1_WHEEL_Y if d else width / 2
    p = bp.astype(np.float64).copy()
    p[:, 1] += h - drawn_width / 2
    return p, bn.astype(np.float64), buv, bmats


def brake_arrays(brake, wf, donor, mirror_y=False):
    """(pos, normal, uv, mats) of the donor's stock brake (CARS\\BRAKES BRAKE_KIT00, disc and calliper) in the wheel's
    frame, centred as the wheel (pos - wf.centre): its disc BRAKE_GAP behind the spokes, the calliper further in. U1's
    brake has the disc near y 0 and the calliper at -y (behind it), so it is turned to the wheel's inner side; its disc
    (a quad cut round by its alpha) becomes a real circle. mirror_y: then mirrored in y (the other side's)."""
    bp, bn, buv, bmats = _wheel_arrays(brake, donor)
    # the disc's plane: the BRAKEDISC material's, else the brake's middle
    disc_y = None
    for texture, idx, disc, light in bmats:
        lm = donor.light(light)
        if lm is not None and lm.name.upper().startswith("BRAKEDISC"):
            disc_y = float(bp[np.unique(idx), 1].mean())
    if disc_y is None:
        disc_y = float(np.median(bp[:, 1]))
    sigma = -1.0 if wf.outer_plus else 1.0          # the wheel's inner side (centred): +y when its outer face is -y
    depth = min(wf.spoke_back + BRAKE_GAP, max(wf.spoke_back, wf.inner - 0.05))
    m = -1.0 if mirror_y else 1.0
    p = bp.astype(np.float64).copy()
    p[:, 0] -= wf.centre[0]
    p[:, 2] -= wf.centre[2]
    p[:, 1] = m * sigma * (depth - (bp[:, 1] - disc_y))
    n = bn.astype(np.float64).copy()
    n[:, 1] *= -m * sigma
    flip = (-m * sigma) < 0                         # y turned the other way: the triangles' winding with it
    mats = [(t, idx[:, [0, 2, 1]] if flip else idx, d, l) for t, idx, d, l in bmats]
    return p, n, buv, mats


def _special(name):
    return name.startswith("WINDOW") or name in ("CARBOTTOM", "DRIVER") or "ENGINE" in name or name.endswith("_TIRE")


def _tris(idx, pos, nrm, uv, label, shade=None, tint=None):
    """[(label, corners)]; uv per vertex (n, 2) or per corner (k, 3, 2), shade per vertex or None, tint (r, g, b)."""
    out = []
    corner_uv = uv.ndim == 3
    for i, t in enumerate(idx):
        out.append((label, [(pos[k], nrm[k], uv[i][j] if corner_uv else uv[k],
                             None if shade is None else shade[k], tint) for j, k in enumerate(t)]))
    return out


# The lamps' glass. U1 draws it with its own picture (<CAR>_KIT00_<KIND>_GLASS_OFF: the headlights' clear, the brake
# lights' black at 136 of 255) and a strong reflection (light materials HEADLIGHTGLASS, BRAKELIGHTGLASS). HP2's cars
# have no lamp glass, only windows: GLOBALB's WINDOW, black at 146, see-through, with the reflection pass of their
# light material. So a dark glass takes WINDOW's picture and a clear one a clear texel of GLOBALB's HEADLIGHTGLOW
# (its corners: alpha 0, one level), both pinned on one texel: the reflection is all that shows of a clear one.
GLASS_DARK = ("WINDOW", (64.5 / 128, 64.5 / 128))
GLASS_CLEAR = ("HEADLIGHTGLOW", (2.5 / 64, 2.5 / 64))
WINDOW_LIGHT = 0x09A915B2           # the side windows' light material on the stock cars


def _lamp_glass(idx, pos, nrm, rgba, lm):
    dark = rgba is not None and float(np.median(rgba[..., 3])) >= 64
    name, st = GLASS_DARK if dark else GLASS_CLEAR
    label = "%s__fC180__l%d__n1" % (name, lm)
    return _tris(idx, pos, nrm, np.tile(np.array(st), (len(pos), 1)), label)


def _window_light(solid):
    """The index of the windows' light material in a solid's table (the side windows' one, else its glass strips'
    most common), or -1."""
    if solid is None:
        return -1
    if WINDOW_LIGHT in solid.light_materials:
        return solid.light_materials.index(WINDOW_LIGHT)
    lms = [st.light_material for e, st in zip(solid.entries, solid.strips) if e.flags & 0x8000 and st.light_material >= 0]
    return max(set(lms), key=lms.count) if lms else -1


def _wrapped_uv(atlas, key, uv, idx):
    """(per-corner atlas UVs (k, 3, 2), mask of the triangles they hold): U1 repeats the skin and an atlas region
    cannot, so each triangle is moved by whole tiles into the picture; one that spans more than a tile is not held."""
    t = uv[idx].astype(np.float64)
    t = t - np.floor(t.min(1, keepdims=True))
    held = t.max((1, 2)) <= 1.0 + 1e-6
    return atlas.uv(key, t.reshape(-1, 2)).reshape(-1, 3, 2), held


def _lamp_level(geo, names, T, kind):
    """The vertex level (0..1, the mean of the RGB555 channels / 31) of the target's own lamp strips of that kind
    (<T>_BRAKELIGHT_LEFT / _RIGHT) in its stock body, or None."""
    s = geo.solid("%s_A" % T)
    if s is None:
        return None
    vals = []
    for e, st in zip(s.entries, s.strips):
        h = s.textures[e.texture] if 0 <= e.texture < len(s.textures) else None
        if (names.get(h) or "").upper().startswith("%s_%s" % (T, kind)):
            for v in st.verts:
                c = int(v.rgba)
                vals.append(((c & 31) + ((c >> 5) & 31) + ((c >> 10) & 31)) / 3.0)
    return float(np.mean(vals)) / 31 if vals else None


def _bright(img):
    """How bright a lamp picture's lit part is: the 90th percentile of its pixels' brightest channel."""
    a = img[..., 3] > 0 if img.shape[2] == 4 else np.ones(img.shape[:2], bool)
    return float(np.percentile(img[..., :3][a].max(1), 90)) if a.any() else 0.0


def _off_dim(donor, kind, own, tbuf, T):
    """How much the donor's OFF lamp picture is darkened (1: not at all) so that OFF is as much darker than ON as the
    target's own pair is (the Vanquish: 0.43). U1's OFF brake light is the plain lit red, nearly as bright as its ON,
    and HP2 draws lamps unlit: it looked always on."""
    t_off, t_on = own.get("%s_%s" % (T, kind)), own.get("%s_%s_ON" % (T, kind))
    off, on = donor.lamp_picture(kind, "OF"), donor.lamp_picture(kind, "ON")
    if t_off is None or t_on is None or off is None or on is None or t_off.parent or t_on.parent:
        return 1.0
    a, b = tex.decode(t_off, tbuf), tex.decode(t_on, tbuf)
    if a is None or b is None or _bright(b) <= 0 or _bright(off) <= 0:
        return 1.0
    return min(1.0, _bright(a) / _bright(b) * _bright(on) / _bright(off))


def _grey_swatch(tint):
    """(trim swatch key, the tint left): the grey swatch nearest the colour, so the picture itself is about right (the
    tool's view shows the picture more than the vertex colours), the vertex colour making up the rest."""
    g = max(1e-3, float(np.mean(tint)))
    level = min(TRIM_LEVELS, key=lambda l: abs(l - g))
    return ("trim", level), tuple(min(2.0, float(t) / level) for t in tint)


def _glass(light_name):
    n = light_name.upper()
    return "MASK" not in n and any(k in n for k in ("WINDSHIELD", "GLASS", "WINDOW", "CLEAR"))


def _resize(img, w, h):
    from PIL import Image
    if img.shape[1] == w and img.shape[0] == h:
        return img
    return np.asarray(Image.fromarray(img, "RGBA").resize((w, h), Image.LANCZOS)).copy()


def _box(parts, place):
    p = place(np.concatenate([x.pos for x in parts]).astype(np.float64))
    return p.min(0), p.max(0)


def res_geo_box(geo, T):
    s = geo.solid("%s_A" % T)
    p = np.array([v.pos for st in s.strips for v in st.verts], float)
    return p.min(0), p.max(0)


MARKER_NAMES = {"HEADLIGHT_LEFT": "LEFT_HEADLIGHT", "HEADLIGHT_RIGHT": "RIGHT_HEADLIGHT",
                "BRAKELIGHT_LEFT": "LEFT_BRAKELIGHT", "BRAKELIGHT_RIGHT": "RIGHT_BRAKELIGHT"}
# the light sprites (glows) of a lamp, and the donor marker their group is centred on; the reverse lights' have no
# marker of their own in U1 and go with the brake lights of their side
FLARE_GROUPS = {"FLARE_HEADLIGHT_LEFT": "LEFT_HEADLIGHT", "FLARE_HEADLIGHT_RIGHT": "RIGHT_HEADLIGHT",
                "FLARE_BRAKELIGHT_LEFT": "LEFT_BRAKELIGHT", "FLARE_BRAKELIGHT_RIGHT": "RIGHT_BRAKELIGHT"}
FLARE_WITH = {"FLARE_REVERSELIGHT_LEFT": "FLARE_BRAKELIGHT_LEFT", "FLARE_REVERSELIGHT_RIGHT": "FLARE_BRAKELIGHT_RIGHT"}
FLARE_MIDDLE = "FLARE_BRAKELIGHT_MIDDLE"


def _centre_brakelight(donor):
    """The middle of the donor's high centre brake lamp, or None: of its stock body's brake light strips (a BRAKE
    picture or light material) in the rear half, centred in y and narrower than a pair of lamps (0.9 m), the highest
    (the Skyline's bumper strip and the Sentra's lower bar are lower)."""
    best = None
    lods = donor.lods() or ["A"]
    for part in donor.stock_parts(lods[0]):
        for m in part.materials:
            name = (donor.texture_name(m.texture) or "").upper()
            lm = donor.light(m.light)
            if "BRAKE" not in name and not (lm is not None and "BRAKE" in lm.name.upper()):
                continue
            idx = np.unique(m.indices)
            if not len(idx):
                continue
            q = part.pos[idx].astype(np.float64)
            c = (q.min(0) + q.max(0)) / 2
            if c[0] < 0 and abs(c[1]) < 0.05 and np.ptp(q[:, 1]) < 0.9 and (best is None or c[2] > best[2]):
                best = c
    return best


def _move_markers(geo, old_box, new_box, donor, place, log):
    """HP2's position markers (0x34013, 32 bytes: +8 name hash, +16 position) moved from the old body's box to the new
    one's; the lamps and exhausts to the donor's own markers. A lamp's light sprites (one or more FLARE_ markers: the
    M5 has two a headlight) keep their spread, scaled with the box, and their centre goes onto the donor's lamp; the
    reverse lights move with their side's brake lights; the middle brake light's onto the donor's high centre brake
    lamp (U1 has no marker for it: the middle of its lamp strip), and without one it is renamed so the game skips it
    (CreateCarLightFlares makes sprites of the names it knows only); the cop lights stay scaled."""
    (o0, o1), (n0, n1) = old_box, new_box
    scale = (n1 - n0) / np.maximum(o1 - o0, 1e-6)
    want = {core.bhash(k): v for k, v in MARKER_NAMES.items()}
    groups = {core.bhash(k): k for k in list(FLARE_GROUPS) + list(FLARE_WITH) + [FLARE_MIDDLE]}
    middle = _centre_brakelight(donor)
    exh = [place(np.array(p)) for p in donor.markers("LEFT_EXHAUST") + donor.markers("RIGHT_EXHAUST")]
    exhaust = core.bhash("EXHAUST")
    for i, it in enumerate(geo.items):
        if it[0] != "raw":
            continue
        raw = bytearray(it[1])
        cid, size = struct.unpack_from("<II", raw, 0)
        if cid != 0x34013:
            continue
        p = 8
        while p < len(raw) and raw[p] == core.FILLER and (p % 16):
            p += 1
        rows = []
        for r in range(p, len(raw) - 31, 32):
            h = struct.unpack_from("<I", raw, r + 8)[0]
            pos = np.array(struct.unpack_from("<3f", raw, r + 16))
            new = n0 + (pos - o0) * scale
            if h in want:
                ms = donor.markers(want[h])
                if ms:
                    new = place(np.array(ms[0]))
            elif h == exhaust and exh:
                new = min(exh, key=lambda e: abs(e[1] - pos[1]))
            rows.append((r, h, new))
        shift = {}
        for name, lamp in FLARE_GROUPS.items():
            h = core.bhash(name)
            ps = [new for _, hh, new in rows if hh == h]
            m = donor.marker(lamp)
            if ps and m is not None:
                shift[name] = place(np.array(m)) - np.mean(ps, 0)
        for name, other in FLARE_WITH.items():
            if other in shift:
                shift[name] = shift[other]
        mid = core.bhash(FLARE_MIDDLE)
        ps = [new for _, hh, new in rows if hh == mid]
        if ps and middle is not None:
            shift[FLARE_MIDDLE] = place(middle) - np.mean(ps, 0)
        on_lamps = dropped = 0
        for r, h, new in rows:
            if h in groups and groups[h] in shift:
                new = new + shift[groups[h]]
                on_lamps += 1
            elif h == mid and middle is None:
                struct.pack_into("<I", raw, r + 8, core.bhash(FLARE_MIDDLE + "_NONE"))
                dropped += 1
            struct.pack_into("<3f", raw, r + 16, *new)
        geo.items[i] = ("raw", bytes(raw))
        log("%d position markers moved (%d light sprites onto the donor's lamps)" % (len(rows), on_lamps))
        if ps:
            log("middle brake light: %s" % (
                "its light sprite on %s's high centre brake lamp (%.2f, %.2f, %.2f)" % ((donor.car,) + tuple(place(middle)))
                if middle is not None else "%s has no centre brake lamp, its light sprite left out" % donor.car))
