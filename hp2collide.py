"""A car's collision volume: the convex solid <CAR>_CV in its GEOMETRY.geo that the game tests against the world and the
other cars (not the drawn body, and not the CarType record's box, which only gives the physics its inertia).

The solid sits in a container chunk 0x80034020 as five chunks, each one's data 16-aligned from the file's start:
  0x34021 header: 48 bytes of zeros, u32 the name's hash, the name;
  0x34024 vertices, 20 bytes: u8 0, u8 edges, u16 0, f32 x y z, u32 the first of its planes;
  0x34023 edges, 12 bytes: u8 1, u8 4, s16 x y z (the direction from its first vertex to its second, a unit vector in
          1/8192), u32 the first of its four planes (two vertices, then two faces);
  0x34022 faces, 24 bytes: u8 2, u8 edges, u16 0, f32 the normal, f32 the plane's offset, u32 the first of its planes;
  0x34025 planes, 24 bytes: u32 0, f32 the normal, f32 offset, u32 the feature on its other side (index << 4 | kind).
The planes are each feature's Voronoi region (V-Clip). In every car of the game their numbers are (0, 0, 1) and 0: the
game makes them at load from the rest, so only their links matter and they are left as they are.

Every racer's volume is one shape (36 vertices, 102 edges, 68 faces) fitted to its body. A replacement body takes
the target's volume moved and stretched axis by axis from the old body's box to the new one's (fit), so it keeps the
same relation to the body that the original had.
"""

import struct

import numpy as np

CONTAINER = 0x80034020
IDS = (0x34021, 0x34024, 0x34023, 0x34022, 0x34025)
SIZES = (20, 12, 24, 24)
UNIT = 8192.0


def _chunks(b, o, end):
    out = []
    while o + 8 <= end:
        i, s = struct.unpack_from("<II", b, o)
        out.append((i, o + 8, o + 8 + s))
        o += 8 + s
    return out


class Volume:
    """One collision solid, read from its five chunks: arrays the solid's numbers, the raw record bytes kept for the
    fields this does not change."""

    def __init__(self, buf, group):
        self.group = group
        starts = [(p + 15) & ~15 for _, p, _ in group]
        self.starts = starts
        h = starts[0]
        self.name = bytes(buf[h + 52:group[0][2]]).split(b"\0")[0].decode("latin-1")
        n = [(group[k + 1][2] - starts[k + 1]) // SIZES[k] for k in range(4)]
        self.nv, self.ne, self.nf, self.np = n
        rv, re, rf, rp = (bytes(buf[starts[k + 1]:starts[k + 1] + n[k] * SIZES[k]]) for k in range(4))
        self.v = np.array([struct.unpack_from("<3f", rv, 20 * i + 4) for i in range(self.nv)], np.float32)
        self.v_count = [rv[20 * i + 1] for i in range(self.nv)]
        self.v_link = [struct.unpack_from("<I", rv, 20 * i + 16)[0] for i in range(self.nv)]
        self.e = np.array([struct.unpack_from("<3h", re, 12 * i + 2) for i in range(self.ne)], np.int32)
        self.e_link = [struct.unpack_from("<I", re, 12 * i + 8)[0] for i in range(self.ne)]
        self.f_n = np.array([struct.unpack_from("<3f", rf, 24 * i + 4) for i in range(self.nf)], np.float32)
        self.f_d = np.array([struct.unpack_from("<f", rf, 24 * i + 16)[0] for i in range(self.nf)], np.float32)
        self.f_count = [rf[24 * i + 1] for i in range(self.nf)]
        self.f_link = [struct.unpack_from("<I", rf, 24 * i + 20)[0] for i in range(self.nf)]
        self.p_n = np.array([struct.unpack_from("<3f", rp, 24 * i + 4) for i in range(self.np)], np.float32)
        self.p_d = np.array([struct.unpack_from("<f", rp, 24 * i + 16)[0] for i in range(self.np)], np.float32)
        self.p_code = [struct.unpack_from("<I", rp, 24 * i + 20)[0] for i in range(self.np)]
        self.raw = (rv, re, rf, rp)

    # the features each one touches
    def _feat(self, plane):
        c = self.p_code[plane]
        return c & 15, c >> 4

    def edge_ends(self, e):
        a, b = (self._feat(self.e_link[e] + k) for k in (0, 1))
        return a[1], b[1]

    def edge_faces(self, e):
        return tuple(self._feat(self.e_link[e] + k)[1] for k in (2, 3))

    def face_edges(self, f):
        return [self._feat(self.f_link[f] + k)[1] for k in range(self.f_count[f])]

    def vertex_edges(self, v):
        return [self._feat(self.v_link[v] + k)[1] for k in range(self.v_count[v])]

    def directions(self):
        return self.e.astype(np.float32) * np.float32(1.0 / UNIT)

    def stretch(self, scale, offset):
        """Every point p goes to p * scale + offset (scale per axis, all > 0): the vertices, the faces' normals and
        offsets, the edges' directions."""
        scale = np.asarray(scale, np.float32)
        offset = np.asarray(offset, np.float32)
        self.v = (self.v * scale + offset).astype(np.float32)
        fn = self.f_n / scale
        fn /= np.linalg.norm(fn, axis=1)[:, None]
        self.f_n = fn.astype(np.float32)
        for f in range(self.nf):
            ends = {x for e in self.face_edges(f) for x in self.edge_ends(e)}
            self.f_d[f] = np.mean([np.dot(self.f_n[f], self.v[x]) for x in ends])
        for e in range(self.ne):
            a, b = self.edge_ends(e)
            d = self.v[b] - self.v[a]
            d = d / max(1e-9, float(np.linalg.norm(d)))
            self.e[e] = np.trunc(d * UNIT).astype(np.int32)

    def write_into(self, buf):
        """The solid's numbers back into buf (a bytearray, same layout)."""
        rv, re, rf, rp = self.raw
        s = self.starts
        for i in range(self.nv):
            struct.pack_into("<3f", buf, s[1] + 20 * i + 4, *map(float, self.v[i]))
        for i in range(self.ne):
            struct.pack_into("<3h", buf, s[2] + 12 * i + 2, *map(int, self.e[i]))
        for i in range(self.nf):
            struct.pack_into("<3f", buf, s[3] + 24 * i + 4, *map(float, self.f_n[i]))
            struct.pack_into("<f", buf, s[3] + 24 * i + 16, float(self.f_d[i]))


def volumes(buf):
    """Every collision solid of a file (GEOMETRY.geo), as Volumes."""
    out = []
    for i, p, e in _chunks(buf, 0, len(buf)):
        if i != CONTAINER:
            continue
        ch = _chunks(buf, p, e)
        for g in range(0, len(ch) - 4, 5):
            group = ch[g:g + 5]
            if tuple(c[0] for c in group) == IDS:
                out.append(Volume(buf, group))
    return out


def volume(buf, name):
    return next((v for v in volumes(buf) if v.name.upper() == name.upper()), None)


def fit(buf, name, old_box, new_box):
    """(new bytes, Volume) with the solid <name> stretched from old_box to new_box ((min xyz, max xyz) each); (None,
    None) if the file has no such solid."""
    b = bytearray(buf)
    v = volume(b, name)
    if v is None:
        return None, None
    o0, o1 = (np.asarray(x, float) for x in old_box)
    n0, n1 = (np.asarray(x, float) for x in new_box)
    scale = (n1 - n0) / np.maximum(1e-6, o1 - o0)
    offset = n0 - o0 * scale
    v.stretch(scale, offset)
    v.write_into(b)
    return bytes(b), v
