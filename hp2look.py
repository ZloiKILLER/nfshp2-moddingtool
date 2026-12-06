"""The game's own look for the viewers' Advanced graphics (Settings > Graphics): what the car select screen draws a car
with, read from the game's files and from the retail code (SLUS_203.62).

- The light materials (CARSKIN, CHROME, WINDOWS ...): GLOBAL/GLOBALB.BUN, chunk 0x3401e, a header {pad, pad, Version 1,
  count} and then eLightMaterial records of 320 bytes from +16 of the payload's 16-aligned start: +8 the name hash, +12
  the name, +32 the frontend's eLightMaterialData (20 floats), +112 the race's. eLightMaterial::BuildDmaData (0x116828)
  packs each into the four quads VU1's lighter reads; that packing is done here the same way. A strip names its
  material by its entry's byte 0x1f, an index into its solid's light material table; none or not found: the default
  (name hash 0x2c420d64, as LoaderLightList takes it).
- The paint: a car's body strips name CARSKIN (0xd6d6080a), which CarRenderInfo's constructor (0x11ed20, 0x11f05c) replaces
  with the light material of the car's skin: SkinInfo (GLOBALB chunk 0x34601, LoaderCarInfo; 64-byte records {CarType,
  SkinNumber, PrettyName[32], PaintType, LightMaterialNameHash, ColourSwatchHash, ...}), found by GetSkinInfo (0x188180;
  none: the table's first).
- The lights: SetSelectCarLighting (0x1157c0), with the numbers the game's static initializer puts at 0x332820..0x3328c8
  (0x117098): three lights and an ambient, given in the view's own space, so they turn with the camera. elSetupLightContext
  (0x115978) takes their colours with no alpha and the ambient's alpha 128.
- The reflection: CARSELECTENVMAP (FRONTEND/FRONTB.BUN), which the frontend shows on the cars (pTextureInfoCarSelectEnvMap,
  0x103fa4), as a sphere map (vuiSphericalEnvMapper) added as Cs As + Cd (the frontend's ALPHA 0x48).
"""

import os
import struct

LIGHT_MATERIALS = 0x3401E
SKIN_INFO = 0x34601
DEFAULT_MATERIAL = 0x2C420D64
CARSKIN = 0xD6D6080A
RECORD = 320

# SetSelectCarLighting's lights with no fade (its third argument 0): (r, g, b) 0..255 each and the way to the light in
# the view's space (x right, y down, z ahead), then the ambient (r, g, b, alpha)
CAR_SELECT_LIGHTS = (
    ((80.0, 80.0, 80.0), (6.82, -6.1, -8.56)),
    ((64.0, 64.0, 64.0), (-5.0, -1.0, 0.0)),
    ((128.0, 128.0, 180.0), (1.28, -1.17, 1.28)),
)
CAR_SELECT_AMBIENT = (32.0, 32.0, 32.0, 128.0)

SPEC_MIN = 0.1                  # BuildDmaData's third word (gp-32656)
CBV_SCALE = 1.0 / 255.0         # its fourth: CBVMix times this (gp-32652)
ONE_BITS = 1065353216.0         # the bits of 1.0 as a number (0x4e7e0000 as a float)

_cache = {}


def _f2i(x):
    return struct.unpack("<i", struct.pack("<f", x))[0]


def _round_f(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def build_dma(d):
    """The 16 floats BuildDmaData makes of an eLightMaterialData (20 floats): m0 (specular power, its magic, the floor,
    CBVMix), diffuse (rgb, the reflection's base), specular (rgb, the reflection's slope), gloss (power, magic, alpha min,
    alpha range)."""
    def magic(power, top):
        power, top = _round_f(power), _round_f(top)
        if top == 0.0:
            return 0.0, 0.0
        return power, _round_f(float(_f2i(top)) - power * ONE_BITS)
    spec_pow, spec_magic = magic(d[0] * d[2], d[1] * d[3])
    gloss_pow, gloss_magic = magic(d[12] * d[14], d[13] * d[15])
    half = (d[11] - d[7]) * 0.5
    return (spec_pow, spec_magic, SPEC_MIN, d[18] * CBV_SCALE,
            d[4], d[5], d[6], (d[7] + half) * 128.0,
            d[8], d[9], d[10], half * -128.0,
            gloss_pow, gloss_magic, d[16], d[17] - d[16])


def _chunks(b, p, end):
    while p + 8 <= end:
        cid, size = struct.unpack_from("<II", b, p)
        yield cid, p + 8, size
        p += 8 + size


def light_materials(data):
    """{name hash: (name, frontend 16 floats, race 16 floats)} of the game's light materials; {} when GLOBALB has none."""
    path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    try:
        key = ("mat", path, os.path.getmtime(path))
    except OSError:
        return {}
    if key in _cache:
        return _cache[key]
    b = open(path, "rb").read()
    out = {}

    def walk(p, end):
        for cid, q, size in _chunks(b, p, end):
            if cid == LIGHT_MATERIALS:
                start = (q + 15) & ~15
                version, count = struct.unpack_from("<II", b, start + 8)
                if version != 1:
                    continue
                for i in range(count):
                    r = start + 16 + RECORD * i
                    if r + RECORD > q + size:
                        break
                    h = struct.unpack_from("<I", b, r + 8)[0]
                    name = b[r + 12:r + 32].split(b"\0")[0].decode("latin-1")
                    fe = struct.unpack_from("<20f", b, r + 32)
                    ig = struct.unpack_from("<20f", b, r + 112)
                    out[h] = (name, build_dma(fe), build_dma(ig))
            elif cid & 0x80000000:
                walk(q, q + size)
    walk(0, len(b))
    _cache[key] = out
    return out


def skin_materials(data):
    """{(car type index, skin number): light material name hash} of SkinInfo, and the table's first hash (or None)."""
    path = os.path.join(data, "GLOBAL", "GLOBALB.BUN")
    try:
        key = ("skin", path, os.path.getmtime(path))
    except OSError:
        return {}, None
    if key in _cache:
        return _cache[key]
    b = open(path, "rb").read()
    out, first = {}, None

    def walk(p, end):
        nonlocal first
        for cid, q, size in _chunks(b, p, end):
            if cid == SKIN_INFO:
                for r in range(q, q + size - 63, 64):
                    ct, sn = struct.unpack_from("<ii", b, r)
                    h = struct.unpack_from("<I", b, r + 44)[0]
                    out.setdefault((ct, sn), h)
                    if first is None:
                        first = h
            elif cid & 0x80000000:
                walk(q, q + size)
    walk(0, len(b))
    _cache[key] = (out, first)
    return out, first


def car_select_env(data):
    """CARSELECTENVMAP as (h, w, 4) RGBA (the tool's alpha, doubled), or None."""
    import hp2tex as tex
    path = os.path.join(data, "FRONTEND", "FRONTB.BUN")
    try:
        key = ("env", path, os.path.getmtime(path))
    except OSError:
        return None
    if key in _cache:
        return _cache[key]
    img = None
    b = open(path, "rb").read()
    try:
        for t in tex.read_textures(b):
            if t.name.upper() == "CARSELECTENVMAP":
                img = tex.decode(t, b)
                break
    except Exception:
        img = None
    _cache[key] = img
    return img


class Look:
    """What the viewers' Advanced graphics read: the materials by name hash and the showroom's reflection."""

    def __init__(self, data):
        self.data = data
        self.materials = light_materials(data) if data else {}
        self.env = car_select_env(data) if data else None
        self.skins, self.first_skin = skin_materials(data) if data else ({}, None)
        self._types = {}

    def paint(self, car, skin):
        """The light material hash a car's CARSKIN takes with that skin (GetSkinInfo with its default), or None."""
        if not car:
            return None
        t = self._types.get(car)
        if t is None:
            try:
                import hp2assets
                t = hp2assets.car_type_of(self.data, car).index
            except Exception:
                t = -1
            self._types[car] = t
        return self.skins.get((t, int(skin or 1)), self.first_skin)

    def dma(self, h, car=None, skin=None):
        if h == CARSKIN:
            h = self.paint(car, skin) or h
        m = self.materials.get(h) or self.materials.get(DEFAULT_MATERIAL)
        return m[1] if m else None
