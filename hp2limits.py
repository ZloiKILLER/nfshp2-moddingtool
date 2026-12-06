"""The PS2's limits checked against the game's data (Settings > Limits PS2).

With the setting on, the tool looks at the files it can change after every job that wrote the game and warns about
what is over the PS2's room: pictures wider or taller than the GS draws, pictures over the game's texture memory, engine
banks over the sound memory's room, the jukebox past the game's own counts, the cars' files grown past a race's free
memory. With it off the tool works for the PC port: no such warnings (what the tool itself refuses, as a picture past
the game's texture memory, it still refuses).

Each limit says whether the port has it too: the port draws pictures up to 2048 a side and lifts the jukebox's counts,
but keeps the PS2's 2 MB of sound memory and its 32 MB of main memory, and the game's own texture memory manager."""

import glob
import os
import struct
from hp2i18n import tr

GS_SIDE = 1024              # the PS2's GS draws a picture at most this wide and high
RACE_CARS_FREE = 5 << 20    # a race's free main memory for all the cars together (about)
JUKEBOX_GENRES, JUKEBOX_PER_GENRE, JUKEBOX_ALL = 6, 20, 32

TEXTURE_GLOBS = ("CARS/TEXTURES.tex", "GLOBAL/*.tex", "GLOBAL/*.BUN", "FRONTEND/*.tex", "FRONTEND/*.BUN",
                 "TRACKS/*.tex", "TRACKS/*.BUN")


class Issue:
    def __init__(self, path, text, port, args=()):
        self.path, self.fmt, self.port, self.args = path, text, port, args     # port: the PC port has this limit too

    text = property(lambda s: s.fmt % s.args if s.args else s.fmt)

    def line(self):
        """In English, for the log."""
        return "%s: %s%s" % (self.path, self.text, "" if self.port else " (PS2 only; the port takes it)")

    def shown(self):
        """In the window's language (hp2i18n)."""
        text = tr(self.fmt) % self.args if self.args else tr(self.fmt)
        return "%s: %s%s" % (self.path, text, "" if self.port else tr(" (PS2 only; the port takes it)"))

    key = property(lambda s: (s.path, s.text))


def watched(data):
    """The files the check reads: {path: (size, mtime)}, to see whether a job changed any."""
    out = {}
    pats = TEXTURE_GLOBS + ("CARS/*/GEOMETRY.geo", "SOUND/*.MSB", "SOUND/JUKEBOXM.JBC", "GLOBAL/GLOBALB.BUN")
    for pat in pats:
        for p in glob.glob(os.path.join(data, pat)):
            try:
                st = os.stat(p)
            except OSError:
                continue
            out[p] = (st.st_size, st.st_mtime)
    return out


def _rel(data, p):
    return os.path.relpath(p, data).replace("\\", "/")


def textures(data):
    import hp2tex as tex
    out = []
    for pat in TEXTURE_GLOBS:
        for p in glob.glob(os.path.join(data, pat)):
            if not os.path.exists(p + ".orig"):
                continue                    # the disc's own file: as the PS2 has it
            try:
                ts = tex.read_textures(open(p, "rb").read())
            except Exception:
                continue
            for t in ts:
                if t.parent:
                    continue
                if t.width > GS_SIDE or t.height > GS_SIDE:
                    out.append(Issue(_rel(data, p), "%s is %dx%d; the PS2's GS draws at most %d a side", False, (
                        t.name, t.width, t.height, GS_SIDE)))
                if not tex.fits(t, t.width, t.height):
                    out.append(Issue(_rel(data, p), "%s (%dx%d, %d-bit) is over the game's texture memory for one "
                                                    "picture (%d blocks)", True, (t.name, t.width, t.height, t.bpp,
                                                                             tex.MAX_VRAM_BLOCKS)))
    return out


def sound(data):
    """Engine banks past a race's room for them (hp2u1engine.engine_room), and other banks grown past the disc's."""
    import hp2sound as snd
    import hp2u1engine as eng
    out = []
    engines = set(snd.engine_banks(data))
    room = eng.engine_room(data)
    for name, (msh, msb) in snd.bank_paths(data).items():
        size = os.path.getsize(msb)
        if name.upper() in engines or os.path.basename(msb).upper().startswith(("NEWE", "U1E")):
            if size > room:
                out.append(Issue(_rel(data, msb), "engine bank of %d KB, a race's sound memory has room for %d KB "
                                                  "(two players on the largest track)", True, (size // 1024, room // 1024)))
        elif os.path.exists(msb + ".orig"):
            grown = size - os.path.getsize(msb + ".orig")
            if grown > 0:
                out.append(Issue(_rel(data, msb), "grew by %d KB; the 2 MB of sound memory holds the disc's banks "
                                                  "with little to spare", True, (grown // 1024,)))
    return out


def jukebox(data):
    import hp2sound as snd
    p = os.path.join(data, *snd.MUSIC.split("/"))
    if not os.path.exists(p) or not os.path.exists(p + ".orig"):
        return []
    with open(p, "rb") as f:
        head = f.read(32)
        isize = struct.unpack_from("<I", head, 16)[0]
        index = f.read(isize)
    n = struct.unpack_from("<I", index, 0)[0]
    counts = {}
    for i in range(n):
        name = index[64 + 96 * i + 12:64 + 96 * i + 96].split(b"\0")[0].decode("latin-1")
        g = (snd.name_fields(name) + [""] * 5)[3]
        if g:
            counts[g] = counts.get(g, 0) + 1
    out = []
    rel = _rel(data, p)
    if len(counts) > JUKEBOX_GENRES:
        out.append(Issue(rel, "%d genres; the game has room for %d", False, (len(counts), JUKEBOX_GENRES)))
    for g, k in counts.items():
        if k > JUKEBOX_PER_GENRE:
            out.append(Issue(rel, "%d tracks in %s; the game has room for %d a genre", False, (k, g, JUKEBOX_PER_GENRE)))
    if n > JUKEBOX_ALL:
        out.append(Issue(rel, "%d tracks; the game has room for %d in all", False, (n, JUKEBOX_ALL)))
    return out


def cars(data):
    """The cars' files grown past a race's free memory: every car's GEOMETRY.geo and the shared CARS/TEXTURES.tex."""
    grown, parts = 0, []
    for p in glob.glob(os.path.join(data, "CARS", "*", "GEOMETRY.geo")) + [os.path.join(data, "CARS", "TEXTURES.tex")]:
        if os.path.exists(p) and os.path.exists(p + ".orig"):
            g = os.path.getsize(p) - os.path.getsize(p + ".orig")
            if g > 0:
                grown += g
                parts.append((g, _rel(data, p)))
    if grown <= RACE_CARS_FREE:
        return []
    parts.sort(reverse=True)
    return [Issue("CARS", "the car files grew by %.1f MB, a race has about %d MB free for all the cars (most: %s)", True, (
        grown / 1048576.0, RACE_CARS_FREE >> 20, ", ".join("%s +%d KB" % (r, g // 1024) for g, r in parts[:3])))]


def check(data):
    """[Issue] of everything over the PS2's room."""
    out = []
    for part in (textures, sound, jukebox, cars):
        try:
            out += part(data)
        except Exception as e:      # a file the check cannot read is not a reason to stop the others
            out.append(Issue(part.__name__, "not checked (%s)", True, (e,)))
    return out


# ---- the PS2 bar (the pages' Nero-like strip: how full each of the PS2's rooms is) ------------------------------------

class Meter:
    """One room and how full it is: used of room (in unit), drawn as parts [(name, size)] in that order, a yellow line
    at warn (the tool's own margin) and the red end at room. port: the PC port has this room too."""

    def __init__(self, label, room, unit, parts, warn=None, port=True, note=""):
        self.label, self.room, self.unit, self.parts = label, room, unit, parts
        self.warn, self.port, self.note = warn, port, note

    used = property(lambda s: sum(n for _, n in s.parts))

    def amount(self, n):
        if self.unit == "MB":
            return tr("%.2f MB") % (n / 1048576.0)
        if self.unit == "KB":
            return tr("%d KB") % (n // 1024)
        return "%d %s" % (n, tr(self.unit))

    def text(self):
        """'1.41 MB of 1.75 MB', its note after it."""
        return tr("%s of %s%s") % (self.amount(self.used), self.amount(self.room),
                                   " · " + tr(self.note) if self.note else "")

    def level(self):
        """ok, warn (past the margin) or over (past the room)."""
        used = self.used
        return "over" if used > self.room else "warn" if self.warn is not None and used > self.warn else "ok"


def sound_meter(data):
    """The race's sound memory: the system's start, COMMON, INGAME, the largest track's bank and two players' engines
    (the largest bank twice: a split screen on two cars that use it), up to the stream buffers at SPU_TOP."""
    import hp2sound as snd
    import hp2u1engine as eng
    paths = snd.bank_paths(data)
    engines = set(snd.engine_banks(data))

    def size(n):
        return os.path.getsize(paths[n][1]) if n in paths and os.path.exists(paths[n][1]) else 0
    tracks = [(size(n), n) for n in paths if n not in engines and n not in eng.SHARED_BANKS
              and not n.startswith(("NEWE", "U1E"))]
    motors = [(size(n), n) for n in paths if n.upper() in engines or n.upper().startswith(("NEWE", "U1E"))]
    track, tname = max(tracks, default=(0, ""))
    motors.sort(reverse=True)
    parts = [(tr("system"), eng.SPU_START), ("COMMON", size("COMMON")), ("INGAME", size("INGAME")),
             (tr("track %s") % tname, track)] + [(tr("engine %s") % n, k) for k, n in motors[:2]]
    return Meter(tr("Sound memory"), eng.SPU_TOP, "KB", parts, eng.SPU_TOP - 2 * eng.SPU_MARGIN, True,
                 "largest track, two players on the two largest engines")


def jukebox_meter(data):
    import hp2sound as snd
    p = os.path.join(data, *snd.MUSIC.split("/"))
    if not os.path.exists(p):
        return None
    with open(p, "rb") as f:
        head = f.read(32)
        isize = struct.unpack_from("<I", head, 16)[0]
        index = f.read(isize)
    n = struct.unpack_from("<I", index, 0)[0]
    counts = {}
    for i in range(n):
        name = index[64 + 96 * i + 12:64 + 96 * i + 96].split(b"\0")[0].decode("latin-1")
        g = (snd.name_fields(name) + [""] * 5)[3]
        if g:
            counts[g] = counts.get(g, 0) + 1
    most = max(counts.values(), default=0)
    return Meter(tr("Jukebox"), JUKEBOX_ALL, "tracks", [(tr("tracks"), n)], None, False,
                 tr("%d of %d genres, at most %d of %d in a genre") % (len(counts), JUKEBOX_GENRES, most,
                                                                     JUKEBOX_PER_GENRE))


def cars_meter(data):
    """What the cars' files grew by against the disc's, of a race's free memory for them (about)."""
    parts = []
    for p in glob.glob(os.path.join(data, "CARS", "*", "GEOMETRY.geo")) + [os.path.join(data, "CARS", "TEXTURES.tex")]:
        if os.path.exists(p) and os.path.exists(p + ".orig"):
            g = os.path.getsize(p) - os.path.getsize(p + ".orig")
            if g > 0:
                parts.append((_rel(data, p), g))
    parts.sort(key=lambda x: -x[1])
    return Meter(tr("Car files grown"), RACE_CARS_FREE, "MB", parts, None, True, "a race's free memory, about")


def picture_blocks(t):
    """The GS blocks texture t takes with its levels (what tex.fits sums)."""
    import hp2tex as tex
    levels = max(1, min(t.levels, min(t.width, t.height).bit_length()))
    return sum(tex.vram_blocks(t.bpp, max(1, t.width >> l), max(1, t.height >> l)) for l in range(levels))


_pictures_cache = {}


def pictures_meter(data, rels, label, prefix=None):
    """The largest picture of the files rels (only names starting with prefix), its blocks of the most the game takes
    for one picture; its sides against the GS's in the note. None when there is no picture."""
    import hp2tex as tex
    best = None
    for rel in rels:
        p = os.path.join(data, rel)
        try:
            st = os.stat(p)
        except OSError:
            continue
        key = (p, st.st_size, st.st_mtime)
        ts = _pictures_cache.get(key)
        if ts is None:
            try:
                ts = [(t.name, t.width, t.height, picture_blocks(t))
                      for t in tex.read_textures(open(p, "rb").read()) if not t.parent]
            except Exception:
                ts = []
            for k in [k for k in _pictures_cache if k[0] == p]:
                del _pictures_cache[k]
            _pictures_cache[key] = ts
        for name, w, h, blocks in ts:
            if prefix and not name.upper().startswith(prefix):
                continue
            if best is None or blocks > best[3]:
                best = (name, w, h, blocks)
    if best is None:
        return None
    name, w, h, blocks = best
    side = tr("PS2 only: over the GS's %d a side") % GS_SIDE if max(w, h) > GS_SIDE else tr("sides up to %d") % GS_SIDE
    return Meter(label, tex.MAX_VRAM_BLOCKS, "blocks", [(name, blocks)], None, True,
                 tr("largest %s %dx%d, %s") % (name, w, h, side))


# the pages' meters: page -> the meters it shows (item: the car or file the page has chosen)
def meters(data, page, item=None):
    import hp2assets as cli
    out = []
    if page in ("Cars", "Garage", "Car physics", "Underground car"):
        out.append(cars_meter(data))
        if item and page in ("Cars", "Garage"):
            out.append(pictures_meter(data, cli.CAR_TEXTURE_FILES, tr("Pictures of %s") % item, item.upper() + "_"))
    if page == "Textures" and item:
        out.append(pictures_meter(data, [item], tr("Pictures")))
    if page == "Menu screens":
        out.append(pictures_meter(data, [_rel(data, p) for pat in ("FRONTEND/*.tex", "FRONTEND/*.BUN")
                                         for p in glob.glob(os.path.join(data, pat))], tr("Menu pictures")))
    if page in ("Sounds", "Tracks", "Underground car"):
        out.append(sound_meter(data))
    if page == "Music":
        out.append(jukebox_meter(data))
    return [m for m in out if m is not None]
