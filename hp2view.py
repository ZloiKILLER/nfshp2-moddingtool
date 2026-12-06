"""The car viewer: the car put together as the game draws it, in an OpenGL window inside Tk (PyOpenGL and pyopengltk).

Left drag turns the car, right drag or the wheel zooms, middle drag moves it. The light is an approximation of the game's:
the strips with normals are lit by a sun and a fill light and darkened by their vertex colour, the others take their vertex
colour; there are no reflections. The pictures, the skins, the slots the game fills at run time and the levels of detail are
the game's.
"""

import math
import tkinter as tk
from tkinter import ttk

import numpy as np

import hp2car as carinfo
import hp2hoodcam as hoodcam
import hp2core as core
import hp2model as model
from hp2i18n import tr

try:
    from OpenGL import GL, GLU
    from pyopengltk import OpenGLFrame
    HAVE_GL = True
    try:
        # pyopengltk asks Windows for a 16-bit depth buffer: over a track's kilometres the road and the ground beside it
        # then fight for the same depth and show through each other in the distance. 24 bits, as games have.
        import pyopengltk.win32 as _w32
        _w32.pfd.cDepthBits = 24
    except (ImportError, AttributeError):
        pass
except ImportError:          # the window says so instead of the view
    HAVE_GL = False
    OpenGLFrame = tk.Frame

SUN = np.array([0.45, 0.35, 0.82], np.float32)
SUN /= np.linalg.norm(SUN)
FILL = np.array([-0.5, -0.6, 0.3], np.float32)
FILL /= np.linalg.norm(FILL)

# Settings > Graphics: "basic", the tool's own light above; "advanced", the game's (hp2look): the strips lit as VU1's
# lighter lights them with the game's light materials and the car select screen's lights, the showroom's reflection
# added, and the GS's colour (0x80 is 1, a vertex goes to nearly 2) instead of colours cut at 1.
GRAPHICS = "basic"
LOOK = None
LOOK_DATA = None


def set_graphics(mode=None, data=None):
    """The viewers' graphics (mode None: kept) and the game folder their look is read from (None: kept). The look is
    read the first time a view draws with it."""
    global GRAPHICS, LOOK, LOOK_DATA
    if mode is not None:
        GRAPHICS = "advanced" if mode == "advanced" else "basic"
    if data is not None and data != LOOK_DATA:
        LOOK_DATA, LOOK = data, None


def look():
    global LOOK
    if LOOK is None and LOOK_DATA:
        import hp2look
        LOOK = hp2look.Look(LOOK_DATA)
    return LOOK


def redraw_all(root):
    """Every viewer under root drawn again (after the graphics change)."""
    def walk(w):
        for c in w.winfo_children():
            if isinstance(c, GLView):
                try:
                    c.show()
                except Exception:
                    pass
            walk(c)
    walk(root)


# VU1's fast inverse root's magic (its memory at 668): the float whose bits are 0x4ebe6189, 1597463040 (0x5f3759df's kin)
ROOT_B = __import__("struct").unpack("<f", (0x4EBE6189).to_bytes(4, "little"))[0]

GAME_VERT = """
#version 120
attribute vec4 a_raw;           // the vertex's colour as the GS has it, 0..255 (0x80 is 1)
attribute vec3 a_nrm;           // its normal in the car's space (none: 0)
attribute vec2 a_fm;            // the strip's flags (0x80 the lighter, 0x100 the sphere map) and its material's index
uniform vec4 u_mat[200];        // the scene's materials, four quads each (eLightMaterial::BuildDmaData)
uniform vec4 u_col[4];          // the three lights' colours and the ambient
uniform vec3 u_dir[3];          // the way to each light, in the car's space
uniform vec3 u_eye;             // the eye, in the car's space
uniform mat3 u_view;            // the car's space to the view's (OpenGL's: y up, z toward the eye)
uniform float u_gloss;          // the texture has a gloss map in its alpha
uniform float u_lighter;        // the scene has the game's materials
varying vec4 v_col;
varying vec4 v_env;
varying vec2 v_st;
varying vec2 v_est;
varying float v_sphere;

// VU1's fast power: m x^p as the float whose bits are p bits(x) + b (x > 0), the bits worked out as numbers
float bits_of(float x)
{
    float e = floor(log2(x));
    float m = x / exp2(e);
    if (m >= 2.0) { m *= 0.5; e += 1.0; }
    if (m < 1.0) { m *= 2.0; e -= 1.0; }
    return (e + 127.0 + (m - 1.0)) * 8388608.0;
}
float float_of(float b)
{
    float e = floor(b / 8388608.0);
    return (1.0 + (b / 8388608.0 - e)) * exp2(e - 127.0);
}
float fast_pow(float x, float p, float b) { return float_of(floor(bits_of(max(x, 1e-30)) * p + b)); }
float trunc_(float x) { return sign(x) * floor(abs(x)); }

void main()
{
    gl_Position = ftransform();
    vec4 col = a_raw;
    v_st = gl_MultiTexCoord0.xy;
    v_env = vec4(0.0);
    v_est = vec2(0.0);
    v_sphere = 0.0;
    float flags = a_fm.x;
    bool lit = mod(floor(flags / 128.0), 2.0) > 0.5, sphere = mod(floor(flags / 256.0), 2.0) > 0.5;
    if (u_lighter > 0.5 && (lit || sphere) && dot(a_nrm, a_nrm) > 0.0) {
        int k = int(a_fm.y + 0.5) * 4;
        vec4 m0 = u_mat[k], diffuse = u_mat[k + 1], specular = u_mat[k + 2], gloss = u_mat[k + 3];
        // vuiCalculateReflectionVectorsAndDecompressNormals
        vec3 n = a_nrm, v = gl_Vertex.xyz - u_eye;
        vec3 r = v - n * (2.0 * dot(v, n));
        r *= fast_pow(dot(r, r), -0.5, %(root)s);
        vec3 ld = vec3(dot(u_dir[0], n), dot(u_dir[1], n), dot(u_dir[2], n));
        vec3 ls = vec3(dot(u_dir[0], r), dot(u_dir[1], r), dot(u_dir[2], r));
        bool has_gloss = u_gloss > 0.5;
        vec2 power = has_gloss ? gloss.xy : m0.xy;
        vec3 s = max(ls, vec3(m0.z));
        s = vec3(fast_pow(s.x, power.x, power.y), fast_pow(s.y, power.x, power.y), fast_pow(s.z, power.x, power.y));
        vec3 shade = col.rgb;
        if (lit) {
            // vuiReferenceLighter
            vec3 d = max(ld, vec3(0.0));
            vec3 c = u_col[3].xyz;
            float a = u_col[3].w;
            for (int i = 0; i < 3; i++) {
                c += u_col[i].xyz * diffuse.xyz * d[i] + u_col[i].xyz * specular.xyz * s[i];
                a += u_col[i].w * d[i];
            }
            vec3 mix_ = 1.0 + (col.rgb - 255.0) * m0.w;
            shade = floor(clamp(c * mix_, 0.0, 255.0));
            col = vec4(shade, floor(clamp(has_gloss ? gloss.z + gloss.w * s.x : a, 0.0, 255.0)));
        }
        if (sphere) {
            // vuiSphericalEnvMapper: the reflection in the view's space, x and z of the game's view negated
            vec3 g = u_view * r;
            vec3 q = vec3(-g.x, -g.y, g.z);
            vec3 h = q + vec3(0.0, 0.0, 1.0);
            v_est = q.xy * fast_pow(dot(h, h), -0.5, %(root)s) * 0.5 + 0.5;
            v_env = vec4(has_gloss ? shade : vec3(128.0), mod(trunc_(diffuse.w + specular.w * q.z), 256.0));
            v_sphere = 1.0;
        }
    }
    v_col = col;
}
""" % {"root": "%.1f" % ROOT_B}

GAME_FRAG = """
#version 120
uniform sampler2D u_tex;
uniform sampler2D u_envmap;
uniform float u_textured;
uniform float u_cut;            // 0 none, 1 the game's alpha test (48 of 128), 2 anything not clear
uniform float u_blend;          // 0 solid, 1 over what is behind, 2 added to it
uniform float u_hasenv;
varying vec4 v_col;
varying vec4 v_env;
varying vec2 v_st;
varying vec2 v_est;
varying float v_sphere;

float gs_alpha(float a) { return a >= 255.0 ? 128.0 : floor(a / 2.0); }     // the tool's pictures keep the alpha doubled

void main()
{
    vec4 c = v_col;
    vec3 rgb;
    float a8;
    if (u_textured > 0.5) {
        vec4 t = texture2D(u_tex, v_st) * 255.0;
        t.a = gs_alpha(t.a);
        // TFX MODULATE: (Cv Ct) >> 7
        rgb = min(floor(c.rgb * t.rgb / 128.0), vec3(255.0));
        a8 = min(floor(c.a * t.a / 128.0), 255.0);
    } else {
        rgb = c.rgb;
        a8 = c.a;
    }
    if (u_cut > 1.5 && a8 < 1.0) discard;
    if (u_cut > 0.5 && u_cut < 1.5 && a8 <= 48.0) discard;
    vec3 add = vec3(0.0);
    if (v_sphere > 0.5 && u_hasenv > 0.5) {
        // the frontend's reflection pass: the showroom's map modulated, Cs As + Cd
        vec4 e = texture2D(u_envmap, v_est) * 255.0;
        e.a = gs_alpha(e.a);
        vec3 ec = min(floor(v_env.rgb * e.rgb / 128.0), vec3(255.0));
        float ea = min(floor(v_env.a * e.a / 128.0), 255.0);
        add = floor(ec * ea / 128.0);
    }
    if (u_blend > 0.5) {
        float f = a8 / 128.0;
        gl_FragColor = vec4((min(rgb * f, vec3(255.0)) + add) / 255.0, min(f, 1.0));
    } else {
        gl_FragColor = vec4((rgb + add) / 255.0, 1.0);
    }
}
"""


class Batch:
    """Triangles of one picture: positions (n,3), uv (n,2), colours (n,4) float32; rgba the picture or None."""

    def __init__(self, key, rgba, blend):
        self.key, self.rgba, self.blend = key, rgba, blend
        self.pos, self.uv, self.col = [], [], []

    def done(self):
        self.pos = np.asarray(self.pos, np.float32).reshape(-1, 3)
        self.uv = np.asarray(self.uv, np.float32).reshape(-1, 2)
        self.col = np.asarray(self.col, np.float32).reshape(-1, 4)
        return self


def build_scene(placed, names, rgba_of, car, skin):
    """[Batch] of the placed parts. rgba_of(label) gives the picture a material shows (skin and slots resolved) or None."""
    batches = {}
    pictures = {}
    mats = []                   # the scene's light materials by name hash (None: the default); a vertex has its index
    tris = 0
    texture_of = getattr(rgba_of, "texture_of", None)
    for p in placed:
        s, m = p.solid, p.matrix
        for e, st in zip(s.entries, s.strips):
            h = s.textures[e.texture] if 0 <= e.texture < len(s.textures) else None
            label = carinfo.skin_label(model.texture_label(h, names), car, skin)
            if label not in pictures:
                pictures[label] = rgba_of(label)
            rgba = pictures[label]
            blend = rgba is not None and int(rgba[..., 3].min()) < 250
            b = batches.get(label)
            if b is None:
                b = batches[label] = Batch(label, rgba, blend)
                t = texture_of(label) if texture_of else None
                b.gloss = bool(t is not None and getattr(t, "gloss", False))
                # Advanced: blended as the game decides it, by the texture's flag, not by its alpha (a skin's alpha is
                # its gloss); the game's opaque car list has no alpha test (a MetPaintBlack body's alpha is 0)
                b.semi = bool(getattr(t, "semi", blend)) if t is not None else blend
                b.tfx = getattr(t, "texture_fx", 0) if t is not None else 0
                b.mats = mats
                b.car, b.skin = car, skin
                b.raw, b.nrm, b.fm = [], [], []
            lit = st.verts[0].normal is not None
            # the game's look (Advanced): the strip's flags (0x80 the lighter, 0x100 the sphere map) and its material
            lm = e.raw[0x1F] - 256 if e.raw[0x1F] > 127 else e.raw[0x1F]
            mh = s.light_materials[lm] if 0 <= lm < len(s.light_materials) else None
            if mh not in mats:
                mats.append(mh)
            fm = (float(e.flags & 0x1C0 if lit else 0), float(mats.index(mh)))
            vp, vc, vt, vr, vn = [], [], [], [], []
            for v in st.verts:
                vp.append(carinfo.transform(m, v.pos))
                vt.append(v.st)
                c = np.array([v.rgba & 31, v.rgba >> 5 & 31, v.rgba >> 10 & 31], np.float32) * (8 / 128.0)
                vr.append((*(c * 128.0), 128.0 if v.rgba & 0x8000 else 0.0))
                vn.append(np.array(carinfo.rotate(m, v.normal), np.float32) / 127.0 if lit else np.zeros(3, np.float32))
                if lit:
                    n = np.array(carinfo.rotate(m, v.normal), np.float32)
                    ln = float(np.linalg.norm(n))
                    if ln > 0:
                        n /= ln
                        light = 0.38 + 0.62 * max(0.0, float(n @ SUN)) + 0.18 * max(0.0, float(n @ FILL))
                    else:
                        light = 0.8
                    shade = 0.45 + 0.55 * min(1.0, float(c.mean()))
                    c = np.full(3, light * shade, np.float32)
                vc.append((*np.minimum(c, 1.0), 1.0))
            for a, bb, cc in st.triangles():
                order = (a, cc, bb) if p.mirrored else (a, bb, cc)
                for i in order:
                    b.pos.append(vp[i])
                    b.uv.append(vt[i])
                    b.col.append(vc[i])
                    b.raw.append(vr[i])
                    b.nrm.append(vn[i])
                    b.fm.append(fm)
                tris += 1
    out = []
    for b in batches.values():
        if b.pos:
            b.done()
            b.raw = np.asarray(b.raw, np.float32).reshape(-1, 4)
            b.nrm = np.asarray(b.nrm, np.float32).reshape(-1, 3)
            b.fm = np.asarray(b.fm, np.float32).reshape(-1, 2)
            out.append(b)
    return out, tris


class ShareGroup:
    """Views of one window that share the pictures and the vertex arrays on the card (wglShareLists): four views of a
    track upload it once. A view that Windows will not let share keeps its own."""

    def __init__(self):
        self.ctx = None
        self.textures = {}
        self.vbos = {}


class GLView(OpenGLFrame):
    def __init__(self, master, share=None, **kw):
        super().__init__(master, **kw)
        self.batches = []
        self.textures = {}
        self.vbos = {}              # id(batch) -> its three buffers on the card
        self.share, self.shares = share, False
        self.stale = []
        self.yaw, self.pitch, self.dist = 35.0, 18.0, 7.0
        self.target = [0.0, 0.0, 0.5]
        self.wire = False
        self.width, self.height = 640, 480
        # first person (a track's driver's seat): the eye and where it looks, instead of the orbit round the target
        self.fp = False
        self.eye = [0.0, 0.0, 0.0]
        self.fyaw, self.fpitch = 0.0, 0.0
        self.exclude = 0            # batches whose excl shares a bit with it are not drawn (a track's other direction)
        # the port's Hood Camera (CarViewer): {eye, down (degrees), fovy (degrees), near}; the picture is then 16:9
        self.hood = None
        self.clear = (0.23, 0.25, 0.28, 1)     # the background; a view inside the main window follows the theme
        self.bind("<ButtonPress>", self.press)
        self.bind("<B1-Motion>", lambda e: self.drag(e, "turn"))
        self.bind("<B2-Motion>", lambda e: self.drag(e, "move"))
        self.bind("<B3-Motion>", lambda e: self.drag(e, "zoom"))
        self.bind("<MouseWheel>", self.wheel)
        self.bind("<KeyPress>", self.key)
        self.last = (0, 0)

    def set_batches(self, batches, keep_camera=False):
        if not self.shares and batches is not self.batches:
            # the old scene's pictures and arrays go (shared ones live as long as their window)
            self.stale += list(self.textures.values())
            self.textures = {}
            for b in self.batches:
                vb = self.vbos.pop(id(b), None)
                if vb:
                    self.stale_vbo = getattr(self, "stale_vbo", []) + [x for x in vb if x]
            self.vbos = {}
        self.batches = batches
        if batches:
            lo = np.min([b.pos.min(0) for b in batches], 0)
            hi = np.max([b.pos.max(0) for b in batches], 0)
            self.extent = float(np.linalg.norm(hi - lo))
            if not keep_camera:
                self.target = list((lo + hi) / 2)
                self.dist = max(2.0, self.extent * 1.15)
        self.show()

    def key(self, e):
        """Flying: W/S forward and back along the view, A/D aside, Q/E down and up; shift goes ten times faster."""
        if self.fp or self.hood:
            return                  # the window that put the view in first person moves it
        step = max(0.05, self.dist * 0.04) * (10 if e.state & 1 else 1)
        yr, pr = math.radians(self.yaw), math.radians(self.pitch)
        fwd = (-math.cos(pr) * math.cos(yr), -math.cos(pr) * math.sin(yr), -math.sin(pr))
        side = (-math.sin(yr), math.cos(yr), 0.0)
        d = {"w": fwd, "s": tuple(-x for x in fwd), "a": tuple(-x for x in side), "d": side, "e": (0, 0, 1),
             "q": (0, 0, -1)}.get(e.keysym.lower())
        if d is None:
            return
        self.target = [t + step * x for t, x in zip(self.target, d)]
        self.show()

    def show(self):
        if self.winfo_ismapped():
            self._display()

    def press(self, e):
        self.focus_set()
        self.last = (e.x, e.y)

    def drag(self, e, how):
        dx, dy = e.x - self.last[0], e.y - self.last[1]
        self.last = (e.x, e.y)
        if self.hood:
            return
        if self.fp:
            if how == "turn":
                self.fyaw -= dx * 0.3
                self.fpitch = max(-85, min(85, self.fpitch - dy * 0.3))
                self.show()
            return
        if how == "turn":
            self.yaw -= dx * 0.5
            self.pitch = max(-89, min(89, self.pitch + dy * 0.5))
        elif how == "zoom":
            self.dist = max(0.5, self.dist * (1 + dy * 0.01))
        else:
            k = self.dist * 0.0015
            yr = math.radians(self.yaw)
            self.target[0] += (-math.sin(yr) * dx) * k
            self.target[1] += (math.cos(yr) * dx) * k
            self.target[2] += dy * k
        self.show()

    def wheel(self, e):
        if self.fp or self.hood:
            return
        self.dist = max(0.5, self.dist * (0.9 if e.delta > 0 else 1.1))
        self.show()

    def initgl(self):
        GL.glClearColor(0.23, 0.25, 0.28, 1)
        GL.glEnable(GL.GL_DEPTH_TEST)
        if self.share is not None and not getattr(self, "_joined", False):
            # the first view's context holds the scene; the others share its names before they make any of their own
            self._joined = True
            ctx = getattr(self, "_OpenGLFrame__context", None)
            ok = False
            if self.share.ctx is None:
                self.share.ctx, ok = ctx, ctx is not None
            elif ctx is not None:
                try:
                    from OpenGL import WGL
                    ok = bool(WGL.wglShareLists(self.share.ctx, ctx))
                except Exception:       # a view of its own: it uploads the scene again
                    ok = False
            if ok:
                self.textures, self.vbos, self.shares = self.share.textures, self.share.vbos, True

    def texture(self, b):
        t = self.textures.get(b.key)
        if t is None and b.rgba is not None:
            t = GL.glGenTextures(1)
            GL.glBindTexture(GL.GL_TEXTURE_2D, t)
            img = np.ascontiguousarray(b.rgba, np.uint8)
            GL.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MIN_FILTER, GL.GL_LINEAR)
            GL.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_MAG_FILTER, GL.GL_LINEAR)
            GL.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_WRAP_S, GL.GL_REPEAT)
            GL.glTexParameteri(GL.GL_TEXTURE_2D, GL.GL_TEXTURE_WRAP_T, GL.GL_REPEAT)
            GL.glTexImage2D(GL.GL_TEXTURE_2D, 0, GL.GL_RGBA, img.shape[1], img.shape[0], 0, GL.GL_RGBA,
                            GL.GL_UNSIGNED_BYTE, img)
            self.textures[b.key] = t
        return t

    def drop_stale(self):
        if getattr(self, "stale_vbo", None):
            GL.glDeleteBuffers(len(self.stale_vbo), self.stale_vbo)
            self.stale_vbo = []
        if self.stale:
            GL.glDeleteTextures(self.stale)
            self.stale = []

    def redraw(self):
        self.drop_stale()
        w, h = max(1, self.winfo_width()), max(1, self.winfo_height())
        if self.hood:
            # the game's picture: 16:9 in the middle of the view, black round it
            GL.glViewport(0, 0, w, h)
            GL.glClearColor(0, 0, 0, 1)
            GL.glClear(GL.GL_COLOR_BUFFER_BIT | GL.GL_DEPTH_BUFFER_BIT)
            pw, ph = (w, round(w * 9 / 16)) if w * 9 <= h * 16 else (round(h * 16 / 9), h)
            GL.glViewport((w - pw) // 2, (h - ph) // 2, pw, ph)
            GL.glEnable(GL.GL_SCISSOR_TEST)
            GL.glScissor((w - pw) // 2, (h - ph) // 2, pw, ph)
            GL.glClearColor(0.45, 0.55, 0.68, 1)
            GL.glClear(GL.GL_COLOR_BUFFER_BIT)
            GL.glDisable(GL.GL_SCISSOR_TEST)
            w, h = pw, ph
        else:
            GL.glViewport(0, 0, w, h)
            GL.glClearColor(*self.clear)
            GL.glClear(GL.GL_COLOR_BUFFER_BIT | GL.GL_DEPTH_BUFFER_BIT)
        self.camera(w, h)
        if not self.fp:
            self.ground()
        self.draw_batches(self.batches)

    def eye_point(self):
        """Where the orbit's eye is."""
        yr, pr = math.radians(self.yaw), math.radians(self.pitch)
        tx, ty, tz = self.target
        return (tx + self.dist * math.cos(pr) * math.cos(yr), ty + self.dist * math.cos(pr) * math.sin(yr),
                tz + self.dist * math.sin(pr))

    def camera(self, w, h):
        """The projection and the eye: the driver's seat (fp) or the orbit round the target."""
        GL.glMatrixMode(GL.GL_PROJECTION)
        GL.glLoadIdentity()
        ext = getattr(self, "extent", 10.0)
        if self.hood:
            GLU.gluPerspective(self.hood["fovy"], w / h, self.hood["near"], 500.0)
            GL.glMatrixMode(GL.GL_MODELVIEW)
            GL.glLoadIdentity()
            ex, ey, ez = self.hood["eye"]
            d = math.radians(self.hood["down"])
            GLU.gluLookAt(ex, ey, ez, ex + math.cos(d), ey, ez - math.sin(d), 0, 0, 1)
            return
        if self.fp:
            # a driver's eye: 0.25 m to the far side of the track; 24-bit depth keeps the road and the verge apart
            GLU.gluPerspective(60, w / h, 0.25, max(2000.0, ext * 1.2))
        else:
            GLU.gluPerspective(40, w / h, max(0.05, self.dist * 0.002), max(200.0, self.dist * 4 + ext))
        GL.glMatrixMode(GL.GL_MODELVIEW)
        GL.glLoadIdentity()
        if self.fp:
            yr, pr = math.radians(self.fyaw), math.radians(self.fpitch)
            ex, ey, ez = self.eye
            GLU.gluLookAt(ex, ey, ez, ex + math.cos(pr) * math.cos(yr), ey + math.cos(pr) * math.sin(yr),
                          ez + math.sin(pr), 0, 0, 1)
        else:
            tx, ty, tz = self.target
            ex, ey, ez = self.eye_point()
            GLU.gluLookAt(ex, ey, ez, tx, ty, tz, 0, 0, 1)

    def buffers(self, b):
        """The batch's three buffers on the card, made the first time it is drawn (a track has a million vertices)."""
        vb = self.vbos.get(id(b))
        if vb is None:
            vb = self.vbos[id(b)] = list(GL.glGenBuffers(3))
            for buf, arr in zip(vb, (b.pos, b.col, b.uv)):
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, buf)
                GL.glBufferData(GL.GL_ARRAY_BUFFER, np.ascontiguousarray(arr, np.float32), GL.GL_STATIC_DRAW)
            GL.glBindBuffer(GL.GL_ARRAY_BUFFER, 0)
        return vb

    def game_program(self):
        """The game's look (GAME_VERT, GAME_FRAG) on this view's context, or None where the card will not take it."""
        if hasattr(self, "_prog"):
            return self._prog
        self._prog = None
        try:
            def stage(src, kind):
                sh = GL.glCreateShader(kind)
                GL.glShaderSource(sh, src)
                GL.glCompileShader(sh)
                if not GL.glGetShaderiv(sh, GL.GL_COMPILE_STATUS):
                    raise RuntimeError(GL.glGetShaderInfoLog(sh))
                return sh
            prog = GL.glCreateProgram()
            GL.glAttachShader(prog, stage(GAME_VERT, GL.GL_VERTEX_SHADER))
            GL.glAttachShader(prog, stage(GAME_FRAG, GL.GL_FRAGMENT_SHADER))
            for i, name in ((1, "a_raw"), (2, "a_nrm"), (3, "a_fm")):
                GL.glBindAttribLocation(prog, i, name)
            GL.glLinkProgram(prog)
            if not GL.glGetProgramiv(prog, GL.GL_LINK_STATUS):
                raise RuntimeError(GL.glGetProgramInfoLog(prog))
            self._loc = {n: GL.glGetUniformLocation(prog, n) for n in (
                "u_mat", "u_col", "u_dir", "u_eye", "u_view", "u_gloss", "u_lighter", "u_tex", "u_envmap",
                "u_textured", "u_cut", "u_blend", "u_hasenv")}
            self._prog = prog
        except Exception as e:      # the tool's own look then
            self.prog_error = str(e)
        return self._prog

    def game_buffers(self, b):
        """The batch's game arrays on the card (raw colour, normal, flags and material), after its three own."""
        vb = self.buffers(b)
        if len(vb) == 3:
            raw = getattr(b, "raw", None)
            if raw is None or len(raw) != len(b.pos):
                raw = np.concatenate([b.col[:, :3] * 128.0, np.full((len(b.pos), 1), 128.0, np.float32)], 1)
            arrays = [raw]
            for name, width in (("nrm", 3), ("fm", 2)):
                a = getattr(b, name, None)
                arrays.append(a if a is not None and len(a) == len(b.pos) else None)
            for arr in arrays:
                if arr is None:
                    vb.append(None)
                    continue
                buf = GL.glGenBuffers(1)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, buf)
                GL.glBufferData(GL.GL_ARRAY_BUFFER, np.ascontiguousarray(arr, np.float32), GL.GL_STATIC_DRAW)
                vb.append(buf)
            GL.glBindBuffer(GL.GL_ARRAY_BUFFER, 0)
        return vb

    def env_texture(self):
        t = self.textures.get("__carselectenvmap__")
        lk = look()
        if t is None and lk is not None and lk.env is not None:
            env = Batch("__carselectenvmap__", lk.env, False)
            t = self.texture(env)
        return t

    def draw_game(self, batches, skip=None):
        """The scene as the game draws it (GRAPHICS "advanced"); False when this card cannot, and the tool's look is
        drawn instead."""
        prog = self.game_program()
        if not prog:
            return False
        L = self._loc
        mv = np.array(GL.glGetFloatv(GL.GL_MODELVIEW_MATRIX), np.float64).reshape(4, 4)
        R = mv[:3, :3].T                            # the car's space (the scene's) to OpenGL's view
        eye = -R.T @ mv[3, :3]
        GL.glUseProgram(prog)
        first = next((b for b in batches if getattr(b, "mats", None)), None)
        mats = first.mats if first is not None else []
        lk = look()
        table = []
        for h in mats[:50]:
            d = lk.dma(h, first.car, first.skin) if lk is not None else None
            table += list(d) if d else [0.0] * 16
        lighter = bool(table) and lk is not None and bool(lk.materials)
        if lighter:
            import hp2look
            GL.glUniform4fv(L["u_mat"], len(table) // 4, np.array(table, np.float32))
            cols, dirs = [], []
            for (rgb, g) in hp2look.CAR_SELECT_LIGHTS:
                cols += [*rgb, 0.0]
                e = np.array([g[0], -g[1], -g[2]], np.float64)          # the game's view: y down, z ahead
                w = R.T @ e
                dirs += list(w / max(np.linalg.norm(w), 1e-9))
            cols += list(hp2look.CAR_SELECT_AMBIENT)
            GL.glUniform4fv(L["u_col"], 4, np.array(cols, np.float32))
            GL.glUniform3fv(L["u_dir"], 3, np.array(dirs, np.float32))
            GL.glUniform3f(L["u_eye"], *eye)
            GL.glUniformMatrix3fv(L["u_view"], 1, GL.GL_TRUE, np.array(R, np.float32))
        GL.glUniform1f(L["u_lighter"], 1.0 if lighter else 0.0)
        env = self.env_texture() if lighter else None
        GL.glUniform1f(L["u_hasenv"], 1.0 if env else 0.0)
        GL.glUniform1i(L["u_tex"], 0)
        GL.glUniform1i(L["u_envmap"], 1)
        if env:
            GL.glActiveTexture(GL.GL_TEXTURE1)
            GL.glBindTexture(GL.GL_TEXTURE_2D, env)
            GL.glActiveTexture(GL.GL_TEXTURE0)
        GL.glEnableClientState(GL.GL_VERTEX_ARRAY)
        GL.glEnableClientState(GL.GL_TEXTURE_COORD_ARRAY)
        for blend in (False, True):
            if blend:
                GL.glEnable(GL.GL_BLEND)
                GL.glDepthMask(GL.GL_FALSE)
                GL.glEnable(GL.GL_POLYGON_OFFSET_FILL)
                GL.glPolygonOffset(-1.0, -2.0)
            for b in batches:
                car = hasattr(b, "semi")
                if (b.semi if car else b.blend) != blend or getattr(b, "excl", 0) & self.exclude or (skip and skip(b)):
                    continue
                if blend:
                    GL.glBlendFunc(GL.GL_ONE, GL.GL_ONE if getattr(b, "add", False) else GL.GL_ONE_MINUS_SRC_ALPHA)
                cut = False if car else getattr(b, "cut", None)
                GL.glUniform1f(L["u_cut"], 0.0 if blend or cut is False else 1.0 if cut else 2.0)
                GL.glUniform1f(L["u_blend"], (2.0 if getattr(b, "add", False) else 1.0) if blend else 0.0)
                GL.glUniform1f(L["u_gloss"], 1.0 if getattr(b, "gloss", False) else 0.0)
                t = self.texture(b)
                GL.glUniform1f(L["u_textured"], 1.0 if t else 0.0)
                if t:
                    GL.glBindTexture(GL.GL_TEXTURE_2D, t)
                vb = self.game_buffers(b)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[0])
                GL.glVertexPointer(3, GL.GL_FLOAT, 0, None)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[2])
                GL.glTexCoordPointer(2, GL.GL_FLOAT, 0, None)
                for loc, buf, width in ((1, vb[3], 4), (2, vb[4], 3), (3, vb[5], 2)):
                    if buf:
                        GL.glBindBuffer(GL.GL_ARRAY_BUFFER, buf)
                        GL.glEnableVertexAttribArray(loc)
                        GL.glVertexAttribPointer(loc, width, GL.GL_FLOAT, GL.GL_FALSE, 0, None)
                    else:
                        GL.glDisableVertexAttribArray(loc)
                        GL.glVertexAttrib4f(loc, 0.0, 0.0, 0.0, 0.0)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, 0)
                GL.glDrawArrays(GL.GL_TRIANGLES, 0, len(b.pos))
            GL.glDisable(GL.GL_BLEND)
            GL.glDisable(GL.GL_POLYGON_OFFSET_FILL)
            GL.glDepthMask(GL.GL_TRUE)
        for loc in (1, 2, 3):
            GL.glDisableVertexAttribArray(loc)
        GL.glDisableClientState(GL.GL_VERTEX_ARRAY)
        GL.glDisableClientState(GL.GL_TEXTURE_COORD_ARRAY)
        GL.glUseProgram(0)
        GL.glBindTexture(GL.GL_TEXTURE_2D, 0)
        return True

    def u1_program(self):
        """Underground 1's car shader (hp2u1look) on this view's context, or None where the card will not take it."""
        if hasattr(self, "_u1prog"):
            return self._u1prog
        self._u1prog = None
        try:
            import hp2u1look
            def stage(src, kind):
                sh = GL.glCreateShader(kind)
                GL.glShaderSource(sh, src)
                GL.glCompileShader(sh)
                if not GL.glGetShaderiv(sh, GL.GL_COMPILE_STATUS):
                    raise RuntimeError(GL.glGetShaderInfoLog(sh))
                return sh
            prog = GL.glCreateProgram()
            GL.glAttachShader(prog, stage(hp2u1look.U1_VERT, GL.GL_VERTEX_SHADER))
            GL.glAttachShader(prog, stage(hp2u1look.U1_FRAG, GL.GL_FRAGMENT_SHADER))
            GL.glBindAttribLocation(prog, 2, "a_nrm")
            GL.glLinkProgram(prog)
            if not GL.glGetProgramiv(prog, GL.GL_LINK_STATUS):
                raise RuntimeError(GL.glGetProgramInfoLog(prog))
            self._u1loc = {n: GL.glGetUniformLocation(prog, n) for n in (
                "u_sh", "u_eye", "u_dmin", "u_drange", "u_smin", "u_srange", "u_emin", "u_erange", "u_spow",
                "u_epow", "u_view", "u_tex", "u_envmap", "u_hasenv", "u_textured", "u_cut")}
            self._u1prog = prog
        except Exception as e:      # the tool's own look then
            self.prog_error = str(e)
        return self._u1prog

    def u1_texture(self, b):
        """The picture U1 draws on a batch: its own where the batch names one (a lamp's glass), else the batch's."""
        if not hasattr(b, "u1_rgba"):
            return self.texture(b)
        if b.u1_rgba is None:
            return None
        t = self.textures.get(b.u1_key)
        if t is None:
            t = self.texture(Batch(b.u1_key, b.u1_rgba, True))
        return t

    def draw_u1(self, batches, skip=None):
        """Underground 1's car as its garage draws it (hp2u1look); False when this card cannot."""
        prog = self.u1_program()
        if not prog:
            return False
        import hp2u1look
        L = self._u1loc
        mv = np.array(GL.glGetFloatv(GL.GL_MODELVIEW_MATRIX), np.float64).reshape(4, 4)
        R = mv[:3, :3].T                            # the car's space to OpenGL's view
        eye = -R.T @ mv[3, :3]
        # the garage's lights are laid in the game's view space (x right, y down, z ahead): OpenGL's (x, -y, -z)
        view_to_car = R.T @ np.diag((1.0, -1.0, -1.0))
        GL.glUseProgram(prog)
        GL.glUniform4fv(L["u_sh"], 10, np.array(hp2u1look.harmonics(view_to_car), np.float32))
        GL.glUniform3f(L["u_eye"], *hp2u1look.local_eye(eye)[:3])
        GL.glUniformMatrix3fv(L["u_view"], 1, GL.GL_TRUE, np.array(R, np.float32))
        GL.glUniform1i(L["u_tex"], 0)
        GL.glUniform1i(L["u_envmap"], 1)
        env = self.env_texture()            # HP2's showroom in place of U1's cube map
        GL.glUniform1f(L["u_hasenv"], 1.0 if env else 0.0)
        if env:
            GL.glActiveTexture(GL.GL_TEXTURE1)
            GL.glBindTexture(GL.GL_TEXTURE_2D, env)
            GL.glActiveTexture(GL.GL_TEXTURE0)
        GL.glEnableClientState(GL.GL_VERTEX_ARRAY)
        GL.glEnableClientState(GL.GL_TEXTURE_COORD_ARRAY)
        for blend in (False, True):
            if blend:
                GL.glEnable(GL.GL_BLEND)
                GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
                GL.glDepthMask(GL.GL_FALSE)
                GL.glEnable(GL.GL_POLYGON_OFFSET_FILL)
                GL.glPolygonOffset(-1.0, -2.0)
            for b in batches:
                if b.blend != blend or getattr(b, "excl", 0) & self.exclude or (skip and skip(b)) or                         getattr(b, "u1_hide", False):
                    continue
                raw = getattr(b, "u1", None)
                if raw:
                    dmin, drange, smin, srange, emin, erange, spow, epow = hp2u1look.material(
                        raw, getattr(b, "u1_flags", 0x180), bool(env))
                else:
                    zero = (0, 0, 0, 0)
                    dmin, drange, smin, srange, emin, erange, spow, epow = (1, 1, 1, 1), zero, zero, zero, zero, zero, 1, 1
                for name, v in (("u_dmin", dmin), ("u_drange", drange), ("u_smin", smin), ("u_srange", srange),
                                ("u_emin", emin), ("u_erange", erange)):
                    GL.glUniform4f(L[name], *v)
                GL.glUniform1f(L["u_spow"], spow)
                GL.glUniform1f(L["u_epow"], epow)
                GL.glUniform1f(L["u_cut"], 1.0 if not blend and getattr(b, "cut", None) else 0.0)
                t = self.u1_texture(b)
                GL.glUniform1f(L["u_textured"], 1.0 if t else 0.0)
                if t:
                    GL.glBindTexture(GL.GL_TEXTURE_2D, t)
                vb = self.game_buffers(b)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[0])
                GL.glVertexPointer(3, GL.GL_FLOAT, 0, None)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[2])
                GL.glTexCoordPointer(2, GL.GL_FLOAT, 0, None)
                if vb[4]:
                    GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[4])
                    GL.glEnableVertexAttribArray(2)
                    GL.glVertexAttribPointer(2, 3, GL.GL_FLOAT, GL.GL_FALSE, 0, None)
                else:
                    GL.glDisableVertexAttribArray(2)
                    GL.glVertexAttrib4f(2, 0.0, 0.0, 0.0, 0.0)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, 0)
                GL.glDrawArrays(GL.GL_TRIANGLES, 0, len(b.pos))
            GL.glDisable(GL.GL_BLEND)
            GL.glDisable(GL.GL_POLYGON_OFFSET_FILL)
            GL.glDepthMask(GL.GL_TRUE)
        GL.glDisableVertexAttribArray(2)
        GL.glDisableClientState(GL.GL_VERTEX_ARRAY)
        GL.glDisableClientState(GL.GL_TEXTURE_COORD_ARRAY)
        GL.glUseProgram(0)
        GL.glBindTexture(GL.GL_TEXTURE_2D, 0)
        return True

    def draw_batches(self, batches, skip=None):
        """The scene: solid batches first with the alpha test, then the see-through ones over them. skip(b): leave
        a batch out (a top view leaves the sky out)."""
        if GRAPHICS == "advanced" and not self.wire:
            if any(hasattr(b, "u1") for b in batches):
                if self.draw_u1(batches, skip):
                    return
            elif self.draw_game(batches, skip):
                return
        GL.glPolygonMode(GL.GL_FRONT_AND_BACK, GL.GL_LINE if self.wire else GL.GL_FILL)
        GL.glEnableClientState(GL.GL_VERTEX_ARRAY)
        GL.glEnableClientState(GL.GL_COLOR_ARRAY)
        GL.glEnableClientState(GL.GL_TEXTURE_COORD_ARRAY)
        GL.glTexEnvi(GL.GL_TEXTURE_ENV, GL.GL_TEXTURE_ENV_MODE, GL.GL_MODULATE)
        for blend in (False, True):
            if blend:
                GL.glEnable(GL.GL_BLEND)
                GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
                GL.glDepthMask(GL.GL_FALSE)
                # see-through layers lie on what they cover (road lines, skid marks, shadows): drawn a hair nearer
                GL.glEnable(GL.GL_POLYGON_OFFSET_FILL)
                GL.glPolygonOffset(-1.0, -2.0)
            else:
                GL.glEnable(GL.GL_ALPHA_TEST)
                GL.glAlphaFunc(GL.GL_GREATER, 0.02)
            cut_now = None
            for b in batches:
                if b.blend != blend or getattr(b, "excl", 0) & self.exclude or (skip and skip(b)):
                    continue
                cut = getattr(b, "cut", None)
                if not blend and cut != cut_now:
                    # the game's alpha test: a texel of 48 of 128 or less is left out; a solid strip keeps them all
                    if cut is None:
                        GL.glEnable(GL.GL_ALPHA_TEST)
                        GL.glAlphaFunc(GL.GL_GREATER, 0.02)
                    elif cut:
                        GL.glEnable(GL.GL_ALPHA_TEST)
                        GL.glAlphaFunc(GL.GL_GREATER, 48 / 128.0)
                    else:
                        GL.glDisable(GL.GL_ALPHA_TEST)
                    cut_now = cut
                if blend:
                    GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE if getattr(b, "add", False) else GL.GL_ONE_MINUS_SRC_ALPHA)
                t = None if self.wire else self.texture(b)
                if t:
                    GL.glEnable(GL.GL_TEXTURE_2D)
                    GL.glBindTexture(GL.GL_TEXTURE_2D, t)
                else:
                    GL.glDisable(GL.GL_TEXTURE_2D)
                vb = self.buffers(b)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[0])
                GL.glVertexPointer(3, GL.GL_FLOAT, 0, None)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[1])
                GL.glColorPointer(4, GL.GL_FLOAT, 0, None)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[2])
                GL.glTexCoordPointer(2, GL.GL_FLOAT, 0, None)
                GL.glBindBuffer(GL.GL_ARRAY_BUFFER, 0)
                GL.glDrawArrays(GL.GL_TRIANGLES, 0, len(b.pos))
            GL.glDisable(GL.GL_BLEND)
            GL.glDisable(GL.GL_POLYGON_OFFSET_FILL)
            GL.glDisable(GL.GL_ALPHA_TEST)
            GL.glDepthMask(GL.GL_TRUE)
        GL.glDisableClientState(GL.GL_VERTEX_ARRAY)
        GL.glDisableClientState(GL.GL_COLOR_ARRAY)
        GL.glDisableClientState(GL.GL_TEXTURE_COORD_ARRAY)
        GL.glDisable(GL.GL_TEXTURE_2D)
        GL.glPolygonMode(GL.GL_FRONT_AND_BACK, GL.GL_FILL)

    def ground(self):
        """A grid on the road, where the tyres stand."""
        z = self.ground_z if hasattr(self, "ground_z") else 0.0
        GL.glDisable(GL.GL_TEXTURE_2D)
        if self.hood:
            # a road ahead: grey to the horizon, its lane lines (3.5 m lanes) and a mark every 5 m
            GL.glColor3f(0.30, 0.31, 0.33)
            GL.glBegin(GL.GL_QUADS)
            for x, y in ((-5, -400), (400, -400), (400, 400), (-5, 400)):
                GL.glVertex3f(x, y, z - 0.01)
            GL.glEnd()
            GL.glColor3f(0.85, 0.85, 0.8)
            GL.glBegin(GL.GL_LINES)
            for y in (-5.25, -1.75, 1.75, 5.25):
                for x in range(0, 200, 6):
                    GL.glVertex3f(x, y, z)
                    GL.glVertex3f(x + 3, y, z)
            GL.glColor3f(0.45, 0.46, 0.5)
            for x in range(5, 200, 5):
                GL.glVertex3f(x, -7, z)
                GL.glVertex3f(x, 7, z)
            GL.glEnd()
            return
        GL.glColor3f(0.36, 0.38, 0.42)
        GL.glBegin(GL.GL_LINES)
        for i in range(-6, 7):
            GL.glVertex3f(i * 0.5, -3, z)
            GL.glVertex3f(i * 0.5, 3, z)
            GL.glVertex3f(-3, i * 0.5, z)
            GL.glVertex3f(3, i * 0.5, z)
        GL.glEnd()


class CarViewer(tk.Toplevel):
    """A window with the car. scenes: [(title, geo)] (one, or the game's and the import's to compare);
    names {hash: label}; rgba_of(label) the picture of a label; ctype the CarTypeInfo record or None."""

    def __init__(self, master, car, scenes, names, rgba_of, ctype, skins, skin=None, icon=None, actions=(),
                 scene_pictures=None):
        self.scene_pictures = scene_pictures      # [(rgba_of, ctype)] a scene: its own pictures and wheels
        super().__init__(master)
        self.title(tr("%s — viewer") % car)
        self.geometry("1000x700")
        if icon:
            try:
                self.iconbitmap(icon)
            except tk.TclError:
                pass
        self.car, self.scenes, self.names, self.rgba_of, self.ctype = car, scenes, names, rgba_of, ctype
        bar = ttk.Frame(self, padding=4)
        bar.pack(fill="x")
        self.which = tk.IntVar(value=len(scenes) - 1)
        if len(scenes) > 1:
            for i, (title, _) in enumerate(scenes):
                ttk.Radiobutton(bar, text=title, variable=self.which, value=i, command=self.rebuild).pack(side="left")
            ttk.Separator(bar, orient="vertical").pack(side="left", fill="y", padx=8)
        ttk.Label(bar, text="Detail").pack(side="left")
        self.lod = ttk.Combobox(bar, values=list(carinfo.LODS), width=3, state="readonly")
        self.lod.set("A")
        self.lod.pack(side="left", padx=4)
        self.lod.bind("<<ComboboxSelected>>", lambda e: self.rebuild())
        ttk.Label(bar, text="Skin").pack(side="left", padx=(10, 0))
        avail = set(ctype.available_skins) if ctype else set()
        self.skin_values = ["%d%s" % (k, "" if not avail or k in avail else tr(" (not in game)")) for k in skins] or ["1"]
        self.skin = ttk.Combobox(bar, values=self.skin_values, width=14, state="readonly")
        start = skin if skin in skins else (skins[0] if skins else 1)
        self.skin.set(self.skin_values[skins.index(start)] if start in skins else self.skin_values[0])
        self.skin.pack(side="left", padx=4)
        self.skin.bind("<<ComboboxSelected>>", lambda e: self.rebuild())
        self.wire = tk.BooleanVar()
        ttk.Checkbutton(bar, text="Wireframe", variable=self.wire, command=self.toggle_wire).pack(side="left", padx=10)
        self.hood_on = tk.BooleanVar()
        ttk.Checkbutton(bar, text="Hood camera", variable=self.hood_on, command=self.toggle_hood).pack(side="left")
        self.info = ttk.Label(bar, text="")
        self.info.pack(side="right")
        if not HAVE_GL:
            ttk.Label(self, text="3D view unavailable: PyOpenGL / pyopengltk not installed.", padding=20).pack()
            return
        # the port's Hood Camera (Options > Extras): its eye found by the port's own rule, which these numbers change
        self.hood_bar = ttk.Frame(self, padding=4)
        self.hood_vars = {}
        self.hood_tops = {}
        for key, text, lo, hi, step, fmt in (("back", "Behind the windscreen (m)", 0.0, 2.0, 0.05, "%.2f"),
                                             ("up", "Higher (m)", -0.5, 1.0, 0.01, "%.2f"),
                                             ("down", "Looking down (deg)", -10.0, 30.0, 0.5, "%.1f"),
                                             ("lens", "Lens across 16:9 (deg)", 40.0, 120.0, 1.0, "%.0f")):
            ttk.Label(self.hood_bar, text=text).pack(side="left", padx=(8, 2))
            v = tk.StringVar()
            sb = ttk.Spinbox(self.hood_bar, from_=lo, to=hi, increment=step, format=fmt, width=6, textvariable=v,
                             command=self.update_hood)
            sb.pack(side="left")
            sb.bind("<Return>", lambda e: self.update_hood())
            sb.bind("<FocusOut>", lambda e: self.update_hood())
            self.hood_vars[key] = (v, fmt)
        ttk.Button(self.hood_bar, text="The port's", command=self.reset_hood).pack(side="left", padx=8)
        self.hood_info = ttk.Label(self.hood_bar, text="")
        self.hood_info.pack(side="left", padx=8)
        self.reset_hood(show=False)
        bottom = ttk.Frame(self, padding=4)
        bottom.pack(side="bottom", fill="x")
        ttk.Label(bottom, text="Left drag: rotate   Right drag or wheel: zoom   Middle drag: pan").pack(side="left")
        for text, fn in reversed(actions):
            ttk.Button(bottom, text=text, command=lambda fn=fn: (fn(), self.destroy())).pack(side="right", padx=4)
        self.view = GLView(self)
        self.view.pack(fill="both", expand=True)
        self.after(50, self.rebuild)

    def toggle_wire(self):
        self.view.wire = self.wire.get()
        self.view.show()

    def reset_hood(self, show=True):
        """The numbers the port uses for this car (its own in hp2hoodcam.SETTINGS, or the rule's)."""
        for key, val in zip(("back", "up", "down", "lens"), hoodcam.settings(self.car)):
            v, fmt = self.hood_vars[key]
            v.set(fmt % val)
        if show:
            self.update_hood()

    def toggle_hood(self):
        if not HAVE_GL:
            return
        if self.hood_on.get():
            self.hood_bar.pack(fill="x", after=self.winfo_children()[0])
        else:
            self.hood_bar.pack_forget()
        self.update_hood()

    def update_hood(self):
        """Puts the view at the hood camera's eye (or back to the orbit)."""
        if not self.hood_on.get():
            self.view.hood = None
            self.view.show()
            return
        num = {}
        for key, (v, fmt) in self.hood_vars.items():
            try:
                num[key] = float(v.get().replace(",", "."))
            except ValueError:
                return
        title, geo = self.scenes[self.which.get()]
        if id(geo) not in self.hood_tops:
            self.hood_tops[id(geo)] = hoodcam.tops(geo, self.car)
        lens = hoodcam.lens_of(num["lens"])
        angle = num["down"] / 360 * 65536
        lag, height, _, how = hoodcam.place(*self.hood_tops[id(geo)], back=num["back"], lens=lens, angle=angle)
        if lag is None:
            self.view.hood = None
            self.hood_info.configure(text=tr("No hood view for this car (%s)") % how)
            self.view.show()
            return
        height += num["up"]
        fovy = math.degrees(2 * hoodcam.half_height(lens))
        self.view.hood = {"eye": (-lag, 0.0, height), "down": num["down"], "fovy": fovy, "near": 0.5}
        self.hood_info.configure(text=tr("eye %.2f m %s the middle, %.2f m up; lens %d (%s)") % (
            abs(lag), tr("ahead of" if lag < 0 else "behind"), height, round(lens), how))
        self.view.show()

    def rebuild(self):
        title, geo = self.scenes[self.which.get()]
        if self.scene_pictures:
            self.rgba_of, self.ctype = self.scene_pictures[self.which.get()]
        skin = int(self.skin.get().split()[0])
        lod = self.lod.get()
        placed = carinfo.assemble(geo, self.car, self.ctype, lod)
        batches, tris = build_scene(placed, self.names, self.rgba_of, self.car, skin)
        if self.ctype:
            self.view.ground_z = min(w[2] - w[3] for w in self.ctype.wheels())
        self.view.set_batches(batches)
        if self.hood_on.get():
            self.update_hood()
        body = next((p.solid for p in placed if not p.label.startswith(("WHEEL_", "BRAKE_"))), None)
        nb = sum(len(st.triangles()) for st in body.strips) if body else 0
        self.info.configure(text=tr("%s: %d triangles (body %d)") % (title, tris, nb))


class CarView(ttk.Frame):
    """The car viewer inside the main window (the Cars page and the garage): the view with a bar for the level of
    detail, the wireframe and a bigger window. show() gives it a car; the skin comes from outside (set_skin)."""

    def __init__(self, master, on_window=None, hint=True):
        super().__init__(master)
        self.car = None
        self.skin = 1
        bar = ttk.Frame(self, padding=(0, 0, 0, 6))
        bar.pack(fill="x")
        self.lod = tk.StringVar(value="A")
        ttk.Label(bar, text="Detail", style="Muted.TLabel").pack(side="left", padx=(0, 6))
        for l in carinfo.LODS:
            ttk.Radiobutton(bar, text=l, value=l, variable=self.lod, style="Toolbutton", width=3,
                            command=lambda: self.rebuild(True)).pack(side="left", padx=(0, 2))
        self.wire = tk.BooleanVar()
        ttk.Checkbutton(bar, text="Wireframe", variable=self.wire, command=self.toggle_wire).pack(side="left", padx=12)
        if on_window:
            ttk.Button(bar, text="Open in window", command=on_window).pack(side="right")
        self.info = ttk.Label(bar, text="", style="Muted.TLabel")
        self.info.pack(side="right", padx=10)
        if not HAVE_GL:
            self.view = None
            ttk.Label(self, text="3D view unavailable: PyOpenGL / pyopengltk not installed.", padding=20).pack()
            return
        if hint:
            ttk.Label(self, text="Left drag: rotate   Right drag or wheel: zoom   Middle drag: pan",
                      style="Muted.TLabel").pack(side="bottom", anchor="w", pady=(4, 0))
        self.view = GLView(self, width=480, height=300)
        self.view.pack(fill="both", expand=True)

    def set_background(self, rgba):
        if self.view:
            self.view.clear = rgba
            self.view.show()

    def show(self, car, geo, names, rgba_of, ctype, skin=None, keep_camera=None):
        """A car (or None to empty the view); the camera starts again for another car."""
        same = car == self.car if keep_camera is None else keep_camera
        self.car, self.geo, self.names, self.rgba_of, self.ctype = car, geo, names, rgba_of, ctype
        self.build = None
        if skin is not None:
            self.skin = skin
        self.rebuild(same)

    def show_mesh(self, key, build, keep_camera=None):
        """Something that is not an HP2 car (another game's car): build(lod) -> (batches, triangles, ground z or None).
        The camera stays while key does."""
        same = key == self.car if keep_camera is None else keep_camera
        self.car, self.build = key, build
        self.rebuild(same)

    def set_skin(self, skin):
        self.skin = skin
        self.rebuild(True)

    def toggle_wire(self):
        if self.view:
            self.view.wire = self.wire.get()
            self.view.show()

    def rebuild(self, keep_camera=False):
        if not self.view:
            return
        if not self.car:
            self.view.set_batches([])
            self.info.configure(text="")
            return
        if getattr(self, "build", None):
            batches, tris, ground = self.build(self.lod.get())
            if ground is not None:
                self.view.ground_z = ground
            self.view.set_batches(batches, keep_camera=keep_camera)
            self.info.configure(text=tr("%d triangles") % tris)
            return
        placed = carinfo.assemble(self.geo, self.car, self.ctype, self.lod.get())
        batches, tris = build_scene(placed, self.names, self.rgba_of, self.car, self.skin)
        if self.ctype:
            self.view.ground_z = min(w[2] - w[3] for w in self.ctype.wheels())
        self.view.set_batches(batches, keep_camera=keep_camera)
        self.info.configure(text=tr("%d triangles") % tris)


def mesh_batches(meshes):
    """[Batch] of plain meshes: each (pos (n,3), normal (n,3) or None, uv (n,2), colour (n,4) or None,
    [(key, rgba or None, triangle indices[, mode])]); lit with the viewer's sun when there are normals. colour 0.5 is
    the picture as it is. mode "blend": see-through over what is behind it; "cut": solid, cut where the picture's alpha
    is under half (an alpha test); none: blended when the picture has any see-through texel."""
    batches = {}
    tris = 0
    for pos, normal, uv, colour, mats in meshes:
        pos = np.asarray(pos, np.float32)
        raw_n = np.asarray(normal, np.float32) if normal is not None else np.zeros((len(pos), 3), np.float32)
        if normal is not None:
            n = np.asarray(normal, np.float32)
            ln = np.linalg.norm(n, axis=1, keepdims=True)
            n = n / np.maximum(ln, 1e-6)
            light = 0.38 + 0.62 * np.maximum(0, n @ SUN) + 0.18 * np.maximum(0, n @ FILL)
            shade = np.repeat(light[:, None], 3, 1)
        else:
            shade = np.ones((len(pos), 3), np.float32)
        if colour is not None:
            shade = shade * np.clip(np.asarray(colour, np.float32)[:, :3] * 2.0, 0, 1)
        col = np.concatenate([np.clip(shade, 0, 1), np.ones((len(pos), 1), np.float32)], 1)
        for mat in mats:
            key, rgba, idx = mat[:3]
            mode = mat[3] if len(mat) > 3 else None
            idx = np.asarray(idx, np.int64).reshape(-1)
            idx = idx[:len(idx) // 3 * 3]
            if not len(idx):
                continue
            blend = mode == "blend" or (mode is None and rgba is not None and int(rgba[..., 3].min()) < 250)
            b = batches.get(key)
            if b is None:
                b = batches[key] = Batch(key, rgba, blend)
                b.pos, b.uv, b.col, b.nrm = [], [], [], []
                if mode == "cut":
                    b.cut = True
                u1 = mat[4] if len(mat) > 4 else None
                if u1 is not None:
                    # Underground 1's look (hp2u1look): its light material, and the picture it draws where that differs
                    b.u1 = u1.get("light")
                    b.u1_mode = mode
                    b.u1_hide = bool(u1.get("hide"))
                    b.u1_flags = u1.get("flags", 0x180)
                    if "rgba" in u1:
                        b.u1_rgba = u1["rgba"]
                        b.u1_key = u1.get("key", key + "/u1")
            b.pos.append(pos[idx])
            b.uv.append(np.asarray(uv, np.float32)[idx] if uv is not None else np.zeros((len(idx), 2), np.float32))
            b.col.append(col[idx])
            b.nrm.append(raw_n[idx])
            tris += len(idx) // 3
    out = []
    for b in batches.values():
        b.pos, b.uv, b.col = np.concatenate(b.pos), np.concatenate(b.uv), np.concatenate(b.col)
        b.nrm = np.concatenate(b.nrm)
        out.append(b)
    return out, tris


class MeshViewer(tk.Toplevel):
    """A window with prepared batches: scenes [(title, (batches, triangles))], switched by buttons."""

    def __init__(self, master, title, scenes, icon=None, actions=(), ground_z=None, camera=None):
        self.camera = camera            # (target, distance, pitch) to start from
        super().__init__(master)
        self.title(title)
        self.geometry("1000x700")
        if icon:
            try:
                self.iconbitmap(icon)
            except tk.TclError:
                pass
        self.scenes = scenes
        bar = ttk.Frame(self, padding=4)
        bar.pack(fill="x")
        self.which = tk.IntVar(value=len(scenes) - 1)
        if len(scenes) > 1:
            for i, (t, _) in enumerate(scenes):
                ttk.Radiobutton(bar, text=t, variable=self.which, value=i, command=self.rebuild).pack(side="left")
        self.wire = tk.BooleanVar()
        ttk.Checkbutton(bar, text="Wireframe", variable=self.wire, command=self.toggle_wire).pack(side="left", padx=10)
        self.info = ttk.Label(bar, text="")
        self.info.pack(side="right")
        if not HAVE_GL:
            ttk.Label(self, text="3D view unavailable: no OpenGL.", padding=20).pack()
            return
        bottom = ttk.Frame(self, padding=4)
        bottom.pack(side="bottom", fill="x")
        ttk.Label(bottom, text="Left drag: rotate   Right drag or wheel: zoom   Middle drag: pan").pack(side="left")
        for text, fn in reversed(actions):
            ttk.Button(bottom, text=text, command=lambda fn=fn: (fn(), self.destroy())).pack(side="right", padx=4)
        self.view = GLView(self)
        if ground_z is not None:
            self.view.ground_z = ground_z
        self.view.pack(fill="both", expand=True)
        self.after(50, self.rebuild)

    def toggle_wire(self):
        self.view.wire = self.wire.get()
        self.view.show()

    def rebuild(self):
        t, (batches, tris) = self.scenes[self.which.get()]
        self.view.set_batches(batches)
        if self.camera:
            self.view.target, self.view.dist, self.view.pitch = list(self.camera[0]), self.camera[1], self.camera[2]
            self.view.show()
        self.info.configure(text=tr("%s: %d triangles") % (t, tris))


# ---- the track viewer: up to four views of one track --------------------------------------------------------------------

# the collision's colours by terrain (hp2track.TERRAINS): roads grey-blue, verges tan, grass green, water blue, walls warm
TERRAIN_RGB = {0: (0.62, 0.36, 0.72), 1: (0.56, 0.60, 0.68), 2: (0.58, 0.42, 0.26), 3: (0.68, 0.54, 0.36),
               4: (0.38, 0.62, 0.86), 5: (0.16, 0.36, 0.78), 6: (0.36, 0.62, 0.30), 7: (0.86, 0.78, 0.50),
               8: (0.93, 0.95, 1.00), 9: (0.78, 0.64, 0.40), 10: (0.88, 0.80, 0.56), 11: (0.84, 0.88, 0.94),
               12: (0.74, 0.74, 0.76), 13: (0.86, 0.88, 0.92), 14: (0.52, 0.47, 0.44), 15: (0.86, 0.56, 0.26),
               16: (0.50, 0.70, 0.30), 17: (0.92, 0.36, 0.30), 18: (0.62, 0.46, 0.30), 19: (0.64, 0.58, 0.52),
               20: (0.46, 0.36, 0.26), 21: (0.50, 0.52, 0.60), 22: (0.56, 0.70, 0.40), 23: (0.80, 0.50, 0.20),
               24: (0.84, 0.62, 0.34), 25: (0.46, 0.34, 0.22), 26: (0.60, 0.46, 0.30), 27: (0.60, 0.58, 0.60),
               28: (0.30, 0.56, 0.24), 29: (0.96, 0.80, 0.20), 30: (0.46, 0.52, 0.58), 31: (0.34, 0.34, 0.38),
               32: (1.00, 0.20, 1.00)}
LANES = (("route", "Racing routes", (1.0, 0.69, 0.13), 1.0, 2.5),       # kind, name, colour, alpha, line width
         ("edges", "Road edges", (0.96, 0.96, 0.96), 0.85, 1.5),
         ("lines", "AI lines", (0.25, 0.85, 1.0), 0.6, 1.0),
         ("traffic", "Traffic lanes", (0.40, 0.92, 0.45), 0.9, 2.0))
KINDS = (("top", "Top"), ("free", "Free"), ("driver", "Driver"))
LAYERS = (("scene", "Scene"), ("collision", "Collision"), ("lanes", "Lanes"), ("marks", "Marks"))
DEFAULT_PANES = (("top", ("scene", "lanes", "marks")), ("free", ("scene",)), ("driver", ("scene",)),
                 ("driver", ("collision", "lanes")))
# what the Marks layer shows (the Show menu): kind, name, colour
MARKS = (("grid", "Starting grids", (1.0, 0.69, 0.13)), ("lines", "Start lines and split points", (0.95, 0.95, 0.95)),
         ("cameras", "Replay cameras", (0.82, 0.45, 1.0)), ("areas", "Camera trigger zones (map views)",
                                                             (0.82, 0.45, 1.0)))
RULER_RGB = (1.0, 0.92, 0.25)
PICK_RGB = (0.2, 1.0, 0.85)


def _hex(rgb):
    return "#%02x%02x%02x" % tuple(int(round(c * 255)) for c in rgb)


def _plain(name, pos, col):
    b = Batch(name, None, True)
    b.pos = np.ascontiguousarray(pos, np.float32).reshape(-1, 3)
    b.col = np.ascontiguousarray(col, np.float32).reshape(-1, 4)
    b.uv = np.zeros((len(b.pos), 2), np.float32)
    return b


def collision_batches(ground):
    """(ground, walls, see-through, edges) of the collision surface: triangles in their terrain's colour lit by the
    sun (the walls see-through, as they stand tens of metres high), all of it see-through to lie over the scene, and
    the polygons' outlines as lines. Under-sides (a tunnel's roof seen from below) are darker."""
    pos, terrain, kind = ground.triangles()
    if not len(pos):
        e, c = np.zeros((0, 3)), np.zeros((0, 4))
        return (_plain("coll", e, c), _plain("coll-walls", e, c), _plain("coll-glass", e, c),
                _plain("coll-edges", e, c))
    lut = np.tile(np.array(TERRAIN_RGB[0], np.float32), (256, 1))
    for t, c in TERRAIN_RGB.items():
        lut[t] = c
    tri = pos.reshape(-1, 3, 3)
    n = np.cross(tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0])
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-9)
    light = 0.5 + 0.5 * np.abs(n @ SUN)
    light[kind == 2] *= 0.6
    rgb = np.repeat(lut[terrain % 256] * light[:, None], 3, 0)
    wall = np.repeat(kind == 1, 3)
    solid = _plain("coll", pos[~wall], np.concatenate([rgb[~wall], np.ones((int((~wall).sum()), 1))], 1))
    walls = _plain("coll-walls", pos[wall], np.concatenate([rgb[wall], np.full((int(wall.sum()), 1), 0.42)], 1))
    glass = _plain("coll-glass", pos, np.concatenate([rgb, np.full((len(rgb), 1), 0.5)], 1))
    # the outlines: each polygon's own sides (a quad's diagonal is not one)
    v, nv = ground.v, ground.nv
    tri_i, quad_i = np.nonzero(nv == 3)[0], np.nonzero(nv == 4)[0]
    sides = [v[:, [0, 1]], v[:, [1, 2]], v[tri_i][:, [2, 0]], v[quad_i][:, [2, 3]], v[quad_i][:, [3, 0]]]
    edges = np.concatenate(sides).reshape(-1, 3)
    return solid, walls, glass, _plain("coll-edges", edges, np.tile([0.0, 0.0, 0.0, 0.35], (len(edges), 1)))


def lane_batches(routes):
    """{kind: Batch of lines} of the routes (LANES): racing routes' centrelines with arrows the way they run, the
    road's edges, the valid AI driving lines, and the traffic lanes, a hair over the road."""
    segs = {k[0]: [] for k in LANES}

    def strip(kind, p):
        p = p.astype(np.float32)
        p[:, 2] += 0.12
        segs[kind].append(np.stack([p[:-1], p[1:]], 1).reshape(-1, 3))

    def arrows(kind, r):
        idx = np.arange(5, r.n, 12)
        if not len(idx):
            return
        c = r.aside(0.0)[idx].astype(np.float32)
        c[:, 2] += 0.12
        zero = np.zeros((len(idx), 1))
        d = np.concatenate([r.dir[idx], zero], 1).astype(np.float32)
        s = np.concatenate([np.stack([r.dir[idx, 1], -r.dir[idx, 0]], 1), zero], 1).astype(np.float32)
        tip, back = c + d * 2.0, c - d * 1.0
        segs[kind].append(np.stack([back + s * 1.4, tip, tip, back - s * 1.4], 1).reshape(-1, 3))
    for r in routes:
        if r.n < 2:
            continue
        if r.traffic:
            strip("traffic", r.aside(0.0))
            arrows("traffic", r)
            continue
        strip("route", r.aside(0.0))
        arrows("route", r)
        strip("edges", r.aside(-r.left))
        strip("edges", r.aside(r.right))
        for k in r.lines:
            strip("lines", r.aside(r.offsets[:, k]))
    out = {}
    for kind, _, rgb, alpha, _ in LANES:
        pos = np.concatenate(segs[kind]) if segs[kind] else np.zeros((0, 3), np.float32)
        out[kind] = _plain("lanes-" + kind, pos, np.tile(np.array(rgb + (alpha,), np.float32), (len(pos), 1)))
    return out


class PaneView(GLView):
    """A view of the track viewer: Top (a map from above: drag moves it, the wheel zooms where the mouse is, a right
    click puts the driver there), Free (the orbit and fly of the other views) or Driver (the driver's seat the window
    moves), with the layers its pane shows."""

    def __init__(self, master, viewer, pane, share):
        super().__init__(master, share=share)
        self.viewer, self.pane = viewer, pane
        self.cx = self.cy = 0.0
        self.scale = None           # the top view's metres per pixel; None: fit the track at the next drawing
        self.down = None            # where the left button went down: a release near it is a click
        self.bind("<Double-Button-1>", lambda e: None if viewer.measure.get() else viewer.toggle_max(pane))
        self.bind("<ButtonRelease-1>", self.release, add="+")

    def to_world(self, x, y):
        w, h = max(1, self.winfo_width()), max(1, self.winfo_height())
        return self.cx + (x - w / 2) * self.scale, self.cy - (y - h / 2) * self.scale

    def fit(self):
        lo, hi = self.viewer.bbox
        w, h = max(1, self.winfo_width()), max(1, self.winfo_height())
        self.cx, self.cy = (lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2
        self.scale = max((hi[0] - lo[0]) / w, (hi[1] - lo[1]) / h, 0.01) * 1.08

    def press(self, e):
        self.focus_set()
        self.last = (e.x, e.y)
        self.down = (e.x, e.y) if e.num == 1 else None
        self.viewer.activate(self.pane)
        if self.pane.kind == "top" and e.num == 3 and self.scale:
            self.viewer.put_driver(*self.to_world(e.x, e.y))

    def release(self, e):
        """A click (the button let go where it went down): what is under the mouse, or a ruler's point."""
        if self.down is None or abs(e.x - self.down[0]) + abs(e.y - self.down[1]) > 4:
            return
        self.down = None
        o, d = self.ray(e.x, e.y)
        if o is None:
            return
        hit = self.viewer.pick(o, d)
        if hit is None and self.pane.kind == "top" and self.scale:
            x, y = self.to_world(e.x, e.y)
            hit = (None, (x, y, self.viewer.ground_z(x, y)))
        self.viewer.clicked(hit)

    def ray(self, x, y):
        """(origin, unit direction) in the world under the pixel, by this view's last matrices."""
        try:
            self.tkMakeCurrent()
            P = np.array(GL.glGetDoublev(GL.GL_PROJECTION_MATRIX), float).reshape(4, 4).T
            M = np.array(GL.glGetDoublev(GL.GL_MODELVIEW_MATRIX), float).reshape(4, 4).T
            inv = np.linalg.inv(P @ M)
        except Exception:           # no context yet, or a matrix that does not invert
            return None, None
        w, h = max(1, self.winfo_width()), max(1, self.winfo_height())
        nx, ny = 2.0 * (x + 0.5) / w - 1.0, 1.0 - 2.0 * (y + 0.5) / h
        a = inv @ np.array([nx, ny, -1.0, 1.0])
        b = inv @ np.array([nx, ny, 1.0, 1.0])
        a, b = a[:3] / a[3], b[:3] / b[3]
        d = b - a
        n = float(np.linalg.norm(d))
        return (a, d / n) if n > 1e-12 else (None, None)

    def drag(self, e, how):
        kind = self.pane.kind
        if kind == "free":
            return super().drag(e, how)
        dx, dy = e.x - self.last[0], e.y - self.last[1]
        self.last = (e.x, e.y)
        v = self.viewer
        if kind == "top":
            if how in ("turn", "move") and self.scale:
                self.cx -= dx * self.scale
                self.cy += dy * self.scale
                self.show()
        elif how == "turn":
            v.fyaw -= dx * 0.3
            v.fpitch = max(-85, min(85, v.fpitch - dy * 0.3))
            v.driver_moved()

    def wheel(self, e):
        kind = self.pane.kind
        if kind == "free":
            return super().wheel(e)
        if kind == "top" and self.scale:
            wx, wy = self.to_world(e.x, e.y)
            self.scale = max(0.01, min(60.0, self.scale * (0.85 if e.delta > 0 else 1 / 0.85)))
            w, h = max(1, self.winfo_width()), max(1, self.winfo_height())
            self.cx, self.cy = wx - (e.x - w / 2) * self.scale, wy + (e.y - h / 2) * self.scale
            self.show()

    def key(self, e):
        kind = self.pane.kind
        if kind == "free":
            return super().key(e)
        if kind == "top" and self.scale:
            step = 60 * self.scale * (4 if e.state & 1 else 1)
            d = {"w": (0, 1), "up": (0, 1), "s": (0, -1), "down": (0, -1), "a": (-1, 0), "left": (-1, 0),
                 "d": (1, 0), "right": (1, 0)}.get(e.keysym.lower())
            if d:
                self.cx += d[0] * step
                self.cy += d[1] * step
                self.show()

    def redraw(self):
        self.drop_stale()
        v, kind, layers = self.viewer, self.pane.kind, self.pane.layers
        w, h = max(1, self.winfo_width()), max(1, self.winfo_height())
        GL.glViewport(0, 0, w, h)
        GL.glClearColor(*self.clear)
        GL.glClear(GL.GL_COLOR_BUFFER_BIT | GL.GL_DEPTH_BUFFER_BIT)
        top = kind == "top"
        if top:
            if self.scale is None:
                self.fit()
            GL.glMatrixMode(GL.GL_PROJECTION)
            GL.glLoadIdentity()
            GL.glOrtho(-w / 2 * self.scale, w / 2 * self.scale, -h / 2 * self.scale, h / 2 * self.scale, -20000, 20000)
            GL.glMatrixMode(GL.GL_MODELVIEW)
            GL.glLoadIdentity()
            GL.glTranslatef(-self.cx, -self.cy, 0)
        else:
            self.fp = kind == "driver"
            if self.fp:
                self.eye, self.fyaw, self.fpitch = list(v.eye), v.fyaw, v.fpitch
            self.camera(w, h)
        if "scene" in layers:
            self.draw_batches(self.batches, skip=(lambda b: getattr(b, "sky", False)) if top else None)
        if "collision" in layers:
            self.draw_collision(over="scene" in layers, top=top)
        if "lanes" in layers:
            self.draw_lanes(top)
        if "marks" in layers:
            self.draw_track_marks(top)
        self.draw_tools(top)
        if top:
            self.draw_marks()

    def draw_track_marks(self, top):
        """The starting grids (the race's direction bright), the start lines and split points across the road, and
        the replay cameras: their eye's path, where a type 2 looks, and on a map the area that calls each in."""
        v = self.viewer
        GL.glDisable(GL.GL_TEXTURE_2D)
        GL.glEnable(GL.GL_BLEND)
        GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
        GL.glDepthMask(GL.GL_FALSE)
        if top:
            GL.glDisable(GL.GL_DEPTH_TEST)
        lift = 0.2
        if v.mark_on["areas"].get() and top:
            GL.glColor4f(0.82, 0.45, 1.0, 0.10)
            GL.glBegin(GL.GL_TRIANGLES)
            for c in v.cameras:
                for f in c.faces:
                    if f.max() < len(c.area) and f.min() >= 0:
                        for k in f:
                            GL.glVertex3f(c.area[k, 0], c.area[k, 1], 0)
            GL.glEnd()
        if v.mark_on["grid"].get():
            here = v.direction.get()
            for d, places in v.places.items():
                bright = d == here
                col = (1.0, 0.69, 0.13, 0.85) if bright else (0.75, 0.75, 0.78, 0.45)
                for k, (x, y, hd) in enumerate(places):
                    z = v.place_z.get((d, k), 0.0) + lift
                    fx, fy = math.cos(hd), math.sin(hd)
                    sx, sy = fy, -fx
                    L, W = 2.3, 1.0
                    pts = [(x + fx * L + sx * W, y + fy * L + sy * W), (x + fx * L - sx * W, y + fy * L - sy * W),
                           (x - fx * L - sx * W, y - fy * L - sy * W), (x - fx * L + sx * W, y - fy * L + sy * W)]
                    GL.glColor4f(*col[:3], col[3] * 0.45)
                    GL.glBegin(GL.GL_QUADS)
                    for px, py in pts:
                        GL.glVertex3f(px, py, z)
                    GL.glEnd()
                    GL.glColor4f(*col)
                    GL.glLineWidth(2.0 if bright else 1.0)
                    GL.glBegin(GL.GL_LINE_LOOP)
                    for px, py in pts:
                        GL.glVertex3f(px, py, z)
                    GL.glEnd()
                    # the nose
                    GL.glBegin(GL.GL_TRIANGLES)
                    GL.glVertex3f(x + fx * (L + 1.2), y + fy * (L + 1.2), z)
                    GL.glVertex3f(x + fx * L + sx * W, y + fy * L + sy * W, z)
                    GL.glVertex3f(x + fx * L - sx * W, y + fy * L - sy * W, z)
                    GL.glEnd()
        if v.mark_on["lines"].get():
            GL.glLineWidth(3.0)
            for kind, a, b in v.mark_lines:
                if kind == "split":
                    GL.glColor4f(0.3, 0.9, 1.0, 0.95)
                elif kind == "start-" + v.direction.get():
                    GL.glColor4f(1.0, 1.0, 1.0, 1.0)
                else:
                    GL.glColor4f(0.7, 0.7, 0.72, 0.6)
                GL.glBegin(GL.GL_LINES)
                GL.glVertex3f(a[0], a[1], a[2] + lift)
                GL.glVertex3f(b[0], b[1], b[2] + lift)
                GL.glEnd()
        if v.mark_on["cameras"].get():
            r = (4 * self.scale) if top and self.scale else 1.5
            for c in v.cameras:
                GL.glColor4f(0.82, 0.45, 1.0, 0.9)
                GL.glLineWidth(2.0)
                if len(c.eye) > 1:
                    GL.glBegin(GL.GL_LINE_STRIP)
                    for x, y, z in c.eye:
                        GL.glVertex3f(x, y, z)
                    GL.glEnd()
                x, y, z = c.eye[0] if len(c.eye) else (0, 0, 0)
                GL.glBegin(GL.GL_QUADS)
                for dx, dy in ((-r, -r), (r, -r), (r, r), (-r, r)):
                    GL.glVertex3f(x + dx, y + dy, z)
                GL.glEnd()
                if c.type == 2 and len(c.look):
                    GL.glColor4f(0.82, 0.45, 1.0, 0.45)
                    GL.glLineWidth(1.0)
                    GL.glBegin(GL.GL_LINES)
                    for (ex, ey, ez), (lx, ly, lz) in zip(c.eye, c.look):
                        GL.glVertex3f(ex, ey, ez)
                        GL.glVertex3f(lx, ly, lz)
                    GL.glEnd()
        GL.glLineWidth(1.0)
        GL.glEnable(GL.GL_DEPTH_TEST)
        GL.glDepthMask(GL.GL_TRUE)
        GL.glDisable(GL.GL_BLEND)

    def draw_tools(self, top):
        """The ruler and the polygon chosen by a click, over everything."""
        v = self.viewer
        if not v.ruler and v.picked is None:
            return
        GL.glDisable(GL.GL_TEXTURE_2D)
        GL.glDisable(GL.GL_DEPTH_TEST)
        GL.glEnable(GL.GL_BLEND)
        GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
        if v.picked is not None:
            g, i = v.ground, v.picked
            pts = g.v[i, :g.nv[i]]
            GL.glColor4f(*PICK_RGB, 0.35)
            GL.glBegin(GL.GL_POLYGON)
            for x, y, z in pts:
                GL.glVertex3f(x, y, z)
            GL.glEnd()
            GL.glColor4f(*PICK_RGB, 1.0)
            GL.glLineWidth(2.5)
            GL.glBegin(GL.GL_LINE_LOOP)
            for x, y, z in pts:
                GL.glVertex3f(x, y, z)
            GL.glEnd()
        if v.ruler:
            GL.glColor4f(*RULER_RGB, 1.0)
            GL.glLineWidth(2.5)
            GL.glBegin(GL.GL_LINE_STRIP)
            for x, y, z in v.ruler:
                GL.glVertex3f(x, y, z + 0.15)
            GL.glEnd()
            GL.glPointSize(7.0)
            GL.glBegin(GL.GL_POINTS)
            for x, y, z in v.ruler:
                GL.glVertex3f(x, y, z + 0.15)
            GL.glEnd()
            GL.glPointSize(1.0)
        GL.glLineWidth(1.0)
        GL.glDisable(GL.GL_BLEND)
        GL.glEnable(GL.GL_DEPTH_TEST)

    def draw_plain(self, b, mode):
        if not len(b.pos):
            return
        vb = self.buffers(b)
        GL.glEnableClientState(GL.GL_VERTEX_ARRAY)
        GL.glEnableClientState(GL.GL_COLOR_ARRAY)
        GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[0])
        GL.glVertexPointer(3, GL.GL_FLOAT, 0, None)
        GL.glBindBuffer(GL.GL_ARRAY_BUFFER, vb[1])
        GL.glColorPointer(4, GL.GL_FLOAT, 0, None)
        GL.glBindBuffer(GL.GL_ARRAY_BUFFER, 0)
        GL.glDrawArrays(mode, 0, len(b.pos))
        GL.glDisableClientState(GL.GL_VERTEX_ARRAY)
        GL.glDisableClientState(GL.GL_COLOR_ARRAY)

    def draw_collision(self, over, top):
        """Alone: solid, lit, with the polygons' outlines. Over the scene: see-through, a hair nearer than the road
        (on a map, over everything)."""
        v = self.viewer
        GL.glDisable(GL.GL_TEXTURE_2D)
        GL.glPolygonMode(GL.GL_FRONT_AND_BACK, GL.GL_LINE if self.wire else GL.GL_FILL)
        GL.glEnable(GL.GL_BLEND)
        GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
        if over:
            GL.glDepthMask(GL.GL_FALSE)
            if top:
                GL.glDisable(GL.GL_DEPTH_TEST)
            else:
                GL.glEnable(GL.GL_POLYGON_OFFSET_FILL)
                GL.glPolygonOffset(-1.0, -4.0)
            self.draw_plain(v.coll_glass, GL.GL_TRIANGLES)
        else:
            # pushed a hair back, so the outlines on it win the depth test
            GL.glEnable(GL.GL_POLYGON_OFFSET_FILL)
            GL.glPolygonOffset(1.0, 1.0)
            self.draw_plain(v.coll_solid, GL.GL_TRIANGLES)
            GL.glDisable(GL.GL_POLYGON_OFFSET_FILL)
            GL.glDepthMask(GL.GL_FALSE)
            self.draw_plain(v.coll_edges, GL.GL_LINES)
            # the walls over it, see-through: they would hide the road round the next bend
            self.draw_plain(v.coll_walls, GL.GL_TRIANGLES)
        GL.glDisable(GL.GL_POLYGON_OFFSET_FILL)
        GL.glEnable(GL.GL_DEPTH_TEST)
        GL.glDepthMask(GL.GL_TRUE)
        GL.glDisable(GL.GL_BLEND)
        GL.glPolygonMode(GL.GL_FRONT_AND_BACK, GL.GL_FILL)

    def draw_lanes(self, top):
        """The lanes over what is drawn: hidden behind hills and walls in 3D, over everything on a map."""
        v = self.viewer
        GL.glDisable(GL.GL_TEXTURE_2D)
        GL.glEnable(GL.GL_BLEND)
        GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
        GL.glDepthMask(GL.GL_FALSE)
        if top:
            GL.glDisable(GL.GL_DEPTH_TEST)
        for kind, _, _, _, width in (LANES[3], LANES[1], LANES[2], LANES[0]):
            if v.lane_on[kind].get():
                GL.glLineWidth(width)
                self.draw_plain(v.lanes[kind], GL.GL_LINES)
        GL.glLineWidth(1.0)
        GL.glEnable(GL.GL_DEPTH_TEST)
        GL.glDepthMask(GL.GL_TRUE)
        GL.glDisable(GL.GL_BLEND)

    def draw_marks(self):
        """On a map: the driver as an arrow with what it sees, the free views' eyes with a line to what they look at."""
        v, s = self.viewer, self.scale
        GL.glDisable(GL.GL_DEPTH_TEST)
        GL.glDisable(GL.GL_TEXTURE_2D)
        GL.glEnable(GL.GL_BLEND)
        GL.glBlendFunc(GL.GL_SRC_ALPHA, GL.GL_ONE_MINUS_SRC_ALPHA)
        x, y = v.eye[0], v.eye[1]
        hr = math.radians(v.fyaw)
        fx, fy, sx, sy = math.cos(hr), math.sin(hr), math.sin(hr), -math.cos(hr)
        # what the driver sees: a cone of 60 degrees
        reach = 90 * s
        a1, a2 = hr + math.radians(30), hr - math.radians(30)
        GL.glColor4f(1.0, 0.69, 0.13, 0.2)
        GL.glBegin(GL.GL_TRIANGLES)
        GL.glVertex3f(x, y, 0)
        GL.glVertex3f(x + math.cos(a1) * reach, y + math.sin(a1) * reach, 0)
        GL.glVertex3f(x + math.cos(a2) * reach, y + math.sin(a2) * reach, 0)
        GL.glEnd()
        # the arrow, on a dark edge
        length, width = 13 * s, 7 * s
        tip = (x + fx * length, y + fy * length)
        back = (x - fx * length * 0.55, y - fy * length * 0.55)
        mx, my = x - fx * length * 0.1, y - fy * length * 0.1
        corners = (tip, (back[0] + sx * width, back[1] + sy * width), (back[0] - sx * width, back[1] - sy * width))
        for col, grow in (((0.08, 0.08, 0.1, 1.0), 1.35), ((1.0, 0.69, 0.13, 1.0), 1.0)):
            GL.glColor4f(*col)
            GL.glBegin(GL.GL_TRIANGLES)
            for px, py in corners:
                GL.glVertex3f(mx + (px - mx) * grow, my + (py - my) * grow, 0)
            GL.glEnd()
        # the free views: their eye and a line to what they look at
        GL.glLineWidth(1.5)
        for p in v.panes:
            if p.kind != "free":
                continue
            ex, ey, _ = p.view.eye_point()
            tx, ty = p.view.target[0], p.view.target[1]
            GL.glColor4f(0.9, 0.95, 1.0, 0.9)
            GL.glBegin(GL.GL_LINES)
            GL.glVertex3f(ex, ey, 0)
            GL.glVertex3f(tx, ty, 0)
            GL.glEnd()
            r = 4 * s
            GL.glBegin(GL.GL_QUADS)
            for dx, dy in ((-r, -r), (r, -r), (r, r), (-r, r)):
                GL.glVertex3f(ex + dx, ey + dy, 0)
            GL.glEnd()
        GL.glLineWidth(1.0)
        GL.glDisable(GL.GL_BLEND)
        GL.glEnable(GL.GL_DEPTH_TEST)


class Pane:
    """One of the viewer's views: a head (its number, what it is, its layers, one view or four) over its GL view."""

    def __init__(self, viewer, parent, index, kind, layers, share):
        self.viewer, self.index, self.kind = viewer, index, kind
        self.layers = set(layers)
        self.frame = ttk.Frame(parent, style="Pane.TFrame", padding=1)
        head = ttk.Frame(self.frame, style="PaneHead.TFrame", padding=(6, 2, 4, 2))
        head.pack(fill="x")
        ttk.Label(head, text=str(index + 1), style="PaneNum.TLabel").pack(side="left", padx=(0, 4))
        self.kind_var = tk.StringVar(value=kind)
        self.kind_btn = ttk.Menubutton(head, text=dict(KINDS)[kind], style="PaneHead.TMenubutton", width=7)
        menu = tk.Menu(self.kind_btn, tearoff=0)
        for k, label in KINDS:
            menu.add_radiobutton(label=label, value=k, variable=self.kind_var, command=self.set_kind)
        self.kind_btn["menu"] = menu
        self.kind_btn.pack(side="left", padx=(0, 6))
        self.layer_vars = {}
        for k, label in LAYERS:
            var = tk.BooleanVar(value=k in self.layers)
            ttk.Checkbutton(head, text=label, variable=var, style="Small.Toolbutton",
                            command=self.set_layers).pack(side="left", padx=(0, 2))
            self.layer_vars[k] = var
        self.max_btn = ttk.Button(head, text="⤢", width=3, style="Small.Toolbutton",
                                  command=lambda: viewer.toggle_max(self))
        self.max_btn.pack(side="right")
        self.view = PaneView(self.frame, viewer, self, share)
        self.view.pack(fill="both", expand=True)
        for w in (head,) + tuple(head.winfo_children()):
            w.bind("<Button-1>", lambda e: viewer.activate(self), add="+")

    def set_kind(self):
        self.kind = self.kind_var.get()
        self.kind_btn.configure(text=dict(KINDS)[self.kind])
        if self.kind == "top":
            self.view.scale = None
        self.viewer.activate(self)
        self.viewer.remember()
        self.view.show()

    def set_layers(self):
        self.layers = {k for k, var in self.layer_vars.items() if var.get()}
        self.viewer.remember()
        self.view.show()


class TrackViewer(tk.Toplevel):
    """A track in up to four views at once (one, maximised, by a double click or the toolbar): a map from above, free
    cameras and the driver's seat, each with its layers: the scene as the game draws it, the collision surface the cars
    drive on (coloured by terrain) and the lanes (the AI's routes, the road's edges, its driving lines and the traffic
    lanes). The driver drives on the collision surface; a right click on a map puts it there.

    batches carry excl: their instances' direction bits (0, 0x04 or 0x08), and sky; ground is an hp2track.Ground;
    places {direction: [(x, y, heading)]}; routes [hp2track.Route]; prefs a dict the window keeps its choices in (and
    save() writes)."""

    EYE = 1.15                  # a driver's eye over the road, in metres
    STEP = 1.2                  # the highest kerb or step a car climbs

    def __init__(self, master, title, batches, tris, camera, ground, places, directions, icon=None, routes=(),
                 prefs=None, save=None, cameras=(), markers=None):
        super().__init__(master)
        self.name = title
        self.routes = list(routes)
        self.all_cameras = list(cameras)
        self.cameras = [c for c in cameras if c.in_world and len(c.eye)]
        self.markers = markers or {}
        self.ruler, self.picked = [], None
        self.title(tr("%s  —  %s triangles  ·  %s collision polygons  ·  %d routes, %d of them traffic") % (
            title, "{:,}".format(tris), "{:,}".format(ground.n), len(self.routes), sum(r.traffic for r in self.routes)))
        self.geometry("1400x900")
        if icon:
            try:
                self.iconbitmap(icon)
            except tk.TclError:
                pass
        self.batches, self.tris, self.camera = batches, tris, camera
        self.ground, self.places, self.directions = ground, places, directions
        self.prefs = prefs if prefs is not None else {}
        self.save = save or (lambda: None)
        self.panes = []
        if not HAVE_GL:
            ttk.Label(self, text="3D view unavailable: no OpenGL.", padding=20).pack()
            return
        theme = getattr(master, "theme", None)
        self.clear = tuple(theme.p["gl"]) if theme is not None and "gl" in theme.p else (0.23, 0.25, 0.28, 1)
        self.coll_solid, self.coll_walls, self.coll_glass, self.coll_edges = collision_batches(ground)
        self.lanes = lane_batches(self.routes)
        # what a click can hit: the collision's triangles and the polygon each comes from
        pos, _, _ = ground.triangles()
        self.pick_tris = pos.reshape(-1, 3, 3).astype(np.float64)
        if ground.n:
            self.pick_poly = np.concatenate([np.arange(ground.n), np.nonzero(ground.nv == 4)[0]])
        else:
            self.pick_poly = np.zeros(0, int)
        self.place_z = {(d, k): self.ground_z(x, y) for d, pl in places.items() for k, (x, y, _) in enumerate(pl)}
        self.mark_lines = self.across_lines()
        if ground.n:
            xy = ground.v[:, :, :2].reshape(-1, 2)
            self.bbox = (xy.min(0), xy.max(0))
        else:
            c, d = np.array(camera[0][:2], float), camera[1] / 1.2
            self.bbox = (c - d / 2, c + d / 2)

        # the toolbar
        bar = ttk.Frame(self, padding=(10, 6, 10, 6))
        bar.pack(fill="x")
        self.layout = tk.StringVar(value=self.prefs.get("layout", "four"))
        for value, text in (("one", "1 view"), ("four", "4 views")):
            ttk.Radiobutton(bar, text=text, value=value, variable=self.layout, style="Toolbutton",
                            command=self.relayout).pack(side="left")
        self._sep(bar)
        ttk.Label(bar, text="Direction", style="Muted.TLabel").pack(side="left", padx=(0, 6))
        self.direction = tk.StringVar(value="forward")
        for d in ("forward", "backward"):
            ttk.Radiobutton(bar, text=d.capitalize(), variable=self.direction, value=d, style="Toolbutton",
                            command=self.set_direction).pack(side="left")
        self._sep(bar)
        ttk.Label(bar, text="Grid position", style="Muted.TLabel").pack(side="left", padx=(0, 6))
        self.place = ttk.Combobox(bar, width=3, state="readonly")
        self.place.pack(side="left", padx=(0, 4))
        ttk.Button(bar, text="Go there", command=self.take_place).pack(side="left")
        self.collide = tk.BooleanVar(value=bool(ground.n))
        ttk.Checkbutton(bar, text="Drive on collision", variable=self.collide,
                        command=self.set_collision).pack(side="left", padx=8)
        self._sep(bar)
        lanes_btn = ttk.Menubutton(bar, text="Show", width=6)
        menu = tk.Menu(lanes_btn, tearoff=0)
        shown = self.prefs.get("lanes", [k for k, *_ in LANES])
        self.lane_on = {}
        menu.add_command(label="Lanes layer", state="disabled")
        for kind, name, *_ in LANES:
            self.lane_on[kind] = tk.BooleanVar(value=kind in shown)
            menu.add_checkbutton(label=name, variable=self.lane_on[kind], command=self.set_lanes)
        menu.add_separator()
        menu.add_command(label="Marks layer", state="disabled")
        marks = self.prefs.get("marks", ["grid", "lines", "cameras"])
        self.mark_on = {}
        for kind, name, _ in MARKS:
            self.mark_on[kind] = tk.BooleanVar(value=kind in marks)
            menu.add_checkbutton(label=tr(name) + (" (%d)" % len(self.cameras) if kind == "cameras" else ""),
                                 variable=self.mark_on[kind], command=self.set_lanes)
        menu.add_separator()
        self.wire = tk.BooleanVar()
        menu.add_checkbutton(label="Wireframe", variable=self.wire, command=self.toggle_wire)
        lanes_btn["menu"] = menu
        lanes_btn.pack(side="left")
        ttk.Button(bar, text="Overview", command=self.overview).pack(side="left", padx=6)
        self._sep(bar)
        self.measure = tk.BooleanVar()
        ttk.Checkbutton(bar, text="Measure", variable=self.measure, style="Toolbutton",
                        command=self.set_measure).pack(side="left")
        ttk.Button(bar, text="Export OBJ…", command=self.export_obj).pack(side="left", padx=6)
        self.bind("<Escape>", lambda e: self.clear_tools())
        self.bind("<BackSpace>", lambda e: self.ruler_back())

        # the help line and the status, the legend over them
        bottom = ttk.Frame(self, padding=(10, 2, 10, 6))
        bottom.pack(side="bottom", fill="x")
        self.help = ttk.Label(bottom, text="", style="Muted.TLabel")
        self.help.pack(side="bottom", anchor="w")
        self.status = ttk.Label(bottom, text="")
        self.status.pack(side="bottom", anchor="w")
        legend = ttk.Frame(self, padding=(10, 4, 10, 0))
        legend.pack(side="bottom", fill="x")

        def swatch(rgb, name, line):
            c = tk.Canvas(legend, width=16, height=10, highlightthickness=0, borderwidth=0)
            if line:
                c.create_rectangle(0, 3, 15, 7, fill=_hex(rgb), outline="#6b7280")
            else:
                c.create_rectangle(3, 1, 12, 9, fill=_hex(rgb), outline="#6b7280")
            c.pack(side="left", padx=(0, 3))
            ttk.Label(legend, text=name, style="Legend.TLabel").pack(side="left", padx=(0, 9))
        ttk.Label(legend, text="LANES", style="Head.TLabel").pack(side="left", padx=(0, 6))
        for kind, name, rgb, _, _ in LANES:
            swatch(rgb, name, True)
        if ground.n:
            from hp2track import TERRAINS
            ttk.Label(legend, text="COLLISION", style="Head.TLabel").pack(side="left", padx=(8, 6))
            _, terrain, _ = ground.triangles()
            seen = np.bincount(terrain % 256, minlength=256)
            for t in np.argsort(-seen)[:9]:
                if seen[t] and t < len(TERRAINS):
                    swatch(TERRAIN_RGB.get(int(t), TERRAIN_RGB[0]), TERRAINS[t], False)

        # the views
        self.grid_frame = ttk.Frame(self, padding=(10, 0, 10, 0))
        self.grid_frame.pack(fill="both", expand=True)
        for i in range(2):
            self.grid_frame.rowconfigure(i, weight=1, uniform="r")
            self.grid_frame.columnconfigure(i, weight=1, uniform="c")
        self.share = ShareGroup()
        saved = self.prefs.get("panes") or []
        for i in range(4):
            kind, layers = DEFAULT_PANES[i]
            if i < len(saved) and saved[i][0] in dict(KINDS):
                kind, layers = saved[i][0], [k for k in saved[i][1] if k in dict(LAYERS)]
            p = Pane(self, self.grid_frame, i, kind, layers, self.share)
            p.view.clear = self.clear
            p.view.bind("<KeyPress>", self.key_down, add="+")
            p.view.bind("<KeyRelease>", self.key_up)
            p.view.bind("<FocusOut>", lambda e: self.keys.clear(), add="+")
            self.panes.append(p)
        self.active = self.panes[min(3, max(0, int(self.prefs.get("active", 0))))]
        self.keys = set()
        self.eye, self.fyaw, self.fpitch = [0.0, 0.0, 0.0], 0.0, -4.0
        self.speed, self.feet, self.last, self.last_top = 0.0, None, None, 0.0
        self.relayout()
        self.after(50, self.start)

    @staticmethod
    def _sep(bar):
        ttk.Separator(bar, orient="vertical").pack(side="left", fill="y", padx=10)

    # -- the views
    def start(self):
        for p in self.panes:
            p.view.set_batches(self.batches)
        self.set_direction()
        self.overview(redraw=False)
        if self.places.get("forward"):
            self.take_place()
        else:
            self.put_start_of_route()
        self.activate(self.active)
        self.tick()

    def relayout(self):
        for p in self.panes:
            p.frame.grid_forget()
        one = self.layout.get() == "one"
        if one:
            self.active.frame.grid(row=0, column=0, rowspan=2, columnspan=2, sticky="nsew")
        else:
            for i, p in enumerate(self.panes):
                p.frame.grid(row=i // 2, column=i % 2, sticky="nsew", padx=(0, 4) if i % 2 == 0 else 0,
                             pady=(0, 4) if i < 2 else 0)
        for p in self.panes:
            p.max_btn.configure(text="⤡" if one else "⤢")
        self.remember()

    def toggle_max(self, pane):
        self.activate(pane)
        self.layout.set("four" if self.layout.get() == "one" else "one")
        self.relayout()

    def activate(self, pane):
        self.active = pane
        for p in self.panes:
            p.frame.configure(style="PaneOn.TFrame" if p is pane else "Pane.TFrame")
        self.update_help()
        self.prefs["active"] = pane.index

    def remember(self):
        self.prefs["layout"] = self.layout.get()
        self.prefs["panes"] = [[p.kind, sorted(p.layers)] for p in self.panes]
        self.prefs["lanes"] = [k for k, var in self.lane_on.items() if var.get()]
        self.prefs["marks"] = [k for k, var in self.mark_on.items() if var.get()]
        self.save()

    def update_help(self):
        kind = self.active.kind
        if kind == "top":
            text = tr("Map: drag to pan   Wheel: zoom   W A S D: move   Right-click: place the driver")
        elif kind == "free":
            text = tr("Left drag: rotate   Wheel or right drag: zoom   Middle drag: pan   W A S D Q E: fly (Shift: "
                      "faster)")
        elif self.collide.get():
            text = tr("Driver: W accelerate   S brake/reverse   A D steer   Shift: more power   Left drag: look around")
        else:
            text = tr("Driver: W A S D move   Q E down/up   Shift: faster   Left drag: look around")
        if self.measure.get():
            text = tr("Measuring: click to add a point   Backspace: remove the last point   Esc: clear")
        else:
            text += tr("   ·   Click: inspect")
        self.help.configure(text=text + ("" if self.measure.get() else tr("   ·   Double-click: one view / four views")))

    def redraw(self, kinds=None):
        for p in self.panes:
            if kinds is None or p.kind in kinds:
                p.view.show()

    def set_direction(self):
        d = self.direction.get()
        for p in self.panes:
            p.view.exclude = self.directions[d]
        n = len(self.places.get(d, []))
        self.place.configure(values=[str(i + 1) for i in range(n)])
        self.place.set("1" if n else "")
        self.redraw()

    def set_lanes(self):
        self.remember()
        self.redraw()

    def toggle_wire(self):
        for p in self.panes:
            p.view.wire = self.wire.get()
        self.redraw()

    def overview(self, redraw=True):
        for p in self.panes:
            v = p.view
            v.target, v.dist, v.pitch = list(self.camera[0]), self.camera[1], self.camera[2]
            v.scale = None
        if redraw:
            self.redraw()

    # -- the marks, the ruler, what a click finds, the export
    def ground_z(self, x, y):
        z, _ = self.ground.elevation(x, y) if self.ground.n else (None, None)
        return float(z) if z is not None else 0.0

    def across_lines(self):
        """[(kind, a, b)]: the start lines and the split points as lines across the road, by the nearest racing
        route's point (its direction and the road's width there); a short cross where no route is near."""
        out = []
        racing = [r for r in self.routes if not r.traffic and r.n > 1]
        for name, kind in (("ForwardStartLine", "start-forward"), ("BackwardStartLine", "start-backward"),
                           ("SplitTimeBoundary1", "split"), ("SplitTimeBoundary2", "split")):
            for _, x, y in self.markers.get(name, []):
                best = None
                for r in racing:
                    d = ((r.xy - (x, y)) ** 2).sum(1)
                    i = int(d.argmin())
                    if best is None or d[i] < best[0]:
                        best = (d[i], r, i)
                if best is not None and best[0] < 40 ** 2:
                    _, r, i = best
                    a = r.aside(-r.left)[i]
                    b = r.aside(r.right)[i]
                    out.append((kind, a, b))
                else:
                    z = self.ground_z(x, y)
                    out.append((kind, (x - 6, y, z), (x + 6, y, z)))
                    out.append((kind, (x, y - 6, z), (x, y + 6, z)))
        return out

    def pick(self, o, d):
        """(polygon, point) of the nearest collision triangle the ray o + t d meets, or None."""
        T = self.pick_tris
        if not len(T):
            return None
        e1, e2 = T[:, 1] - T[:, 0], T[:, 2] - T[:, 0]
        pv = np.cross(d, e2)
        det = (e1 * pv).sum(1)
        ok = np.abs(det) > 1e-12
        inv = np.where(ok, 1.0 / np.where(ok, det, 1.0), 0.0)
        tv = o - T[:, 0]
        u = (tv * pv).sum(1) * inv
        qv = np.cross(tv, e1)
        w = (qv * d).sum(1) * inv
        t = (qv * e2).sum(1) * inv
        hit = ok & (u >= 0) & (w >= 0) & (u + w <= 1) & (t > 0)
        if not hit.any():
            return None
        k = int(np.where(hit, t, np.inf).argmin())
        return int(self.pick_poly[k]), tuple(float(c) for c in o + d * t[k])

    def clicked(self, hit):
        if self.measure.get():
            if hit is None:
                return
            p = hit[1]
            if self.ruler and sum((a - b) ** 2 for a, b in zip(p, self.ruler[-1])) < 1e-4:
                return              # a double click's second half
            self.ruler.append(p)
            self.say_ruler()
        else:
            self.picked = hit[0] if hit else None
            self.status.configure(text=self.describe(hit) if hit else "no collision surface there")
        self.redraw()

    def describe(self, hit):
        from hp2track import TERRAINS, INFINITELY_HIGH, VERTICAL, Z_TIMES_FOUR, UPSIDE_DOWN
        i, (x, y, z) = hit
        if i is None:
            return tr("x %.1f  y %.1f: no collision polygon there") % (x, y)
        g = self.ground
        t = int(g.type[i])
        f = int(g.flags[i])
        what = [n for bit, n in ((VERTICAL, "wall"), (UPSIDE_DOWN, "underside"), (INFINITELY_HIGH, "infinitely high"),
                                 (Z_TIMES_FOUR, "tall (heights x4)")) if f & bit]
        slope = math.degrees(math.acos(min(1.0, abs(float(g.normal[i, 2])))))
        return tr("polygon %d · %s (terrain %d) · flags 0x%02x%s · %d corners · slope %.0f° · x %.1f  y %.1f  z %.2f") % (
            i, tr(TERRAINS[t % 256]) if t % 256 < len(TERRAINS) else "?", t, f, (": " + ", ".join(tr(w) for w in what)) if what else "",
            int(g.nv[i]), slope, x, y, z)

    def say_ruler(self):
        r = np.array(self.ruler, float)
        if len(r) < 2:
            self.status.configure(text=tr("ruler: x %.1f  y %.1f  z %.2f — click the next point") % tuple(r[0]))
            return
        seg = np.linalg.norm(np.diff(r, axis=0), axis=1)
        flat = np.linalg.norm(np.diff(r[:, :2], axis=0), axis=1)
        self.status.configure(text=(tr("ruler: %d points · last %.1f m · total %.1f m (%.1f m on the map) · height "
                                    "%+.1f m")) % (
            len(r), seg[-1], seg.sum(), flat.sum(), r[-1, 2] - r[0, 2]))

    def ruler_back(self):
        if self.ruler:
            self.ruler.pop()
            if self.ruler:
                self.say_ruler()
            else:
                self.status.configure(text="")
            self.redraw()

    def clear_tools(self):
        self.ruler, self.picked = [], None
        self.status.configure(text="")
        self.redraw()

    def set_measure(self):
        self.update_help()
        if not self.measure.get():
            self.ruler = []
            self.redraw()

    def export_obj(self):
        from tkinter import filedialog
        import os
        import hp2track
        master = self.master
        start = getattr(master, "settings", {}).get("out") if hasattr(master, "settings") else None
        path = filedialog.asksaveasfilename(parent=self, title=tr("Collision and lanes of %s") % self.name,
                                            defaultextension=".obj", initialfile="%s_collision.obj" % self.name,
                                            filetypes=[("OBJ", "*.obj")], initialdir=start)
        if not path:
            return
        try:
            hp2track.export_collision_obj(path, self.ground, self.routes, self.all_cameras, TERRAIN_RGB,
                                          log=lambda t: None)
        except OSError as e:
            self.status.configure(text=tr("can't save %s: %s") % (path, e))
            return
        self.status.configure(text=tr("saved %s (and %s.mtl), in the same space as the track's _world.obj") % (
            os.path.basename(path), os.path.splitext(os.path.basename(path))[0]))

    # -- the driver
    def driver_moved(self, force_top=False):
        """The driver's views now; the maps follow ten times a second."""
        import time
        self.redraw(("driver",))
        now = time.perf_counter()
        if force_top or now - self.last_top > 0.1:
            self.last_top = now
            self.redraw(("top",))

    def put_driver(self, x, y, heading=None):
        z, _ = self.ground.elevation(x, y) if self.ground.n else (None, None)
        if z is None:
            z = self.view_ground_guess(x, y)
        self.eye = [x, y, z + self.EYE]
        if heading is not None:
            self.fyaw, self.fpitch = math.degrees(heading), -4.0
        self.feet, self.speed = z, 0.0
        if self.ground.n and not self.collide.get() and self.ground.elevation(x, y)[0] is not None:
            self.collide.set(True)
        self.set_collision()
        self.driver_moved(force_top=True)

    def take_place(self):
        d = self.direction.get()
        pl = self.places.get(d, [])
        if not pl:
            self.status.configure(text=tr("this track has no %s starting grid") % d)
            return
        x, y, h = pl[max(0, int(self.place.get() or 1) - 1)]
        self.put_driver(x, y, h)
        for p in self.panes:
            if p.kind == "driver" and p.view.winfo_ismapped():
                p.view.focus_set()
                self.activate(p)
                break

    def put_start_of_route(self):
        racing = [r for r in self.routes if not r.traffic and r.n] or [r for r in self.routes if r.n]
        if racing:
            r = racing[0]
            self.put_driver(float(r.xy[0, 0]), float(r.xy[0, 1]), math.atan2(r.dir[0, 1], r.dir[0, 0]))
        else:
            c = self.camera[0]
            self.put_driver(float(c[0]), float(c[1]), 0.0)

    def view_ground_guess(self, x, y):
        """No collision surface under the place: the lowest drawn point near it."""
        best = None
        for b in self.batches:
            p = b.pos
            m = (np.abs(p[:, 0] - x) < 3) & (np.abs(p[:, 1] - y) < 3)
            if m.any():
                z = float(p[m, 2].min())
                best = z if best is None else min(best, z)
        return best if best is not None else 0.0

    def set_collision(self):
        if self.collide.get():
            ex, ey, ez = self.eye
            z, _ = self.ground.elevation(ex, ey, below=ez) if self.ground.n else (None, None)
            if z is None:
                self.collide.set(False)
                self.status.configure(text="no road under the driver: collision driving is off")
            else:
                self.feet = z
                self.eye[2] = z + self.EYE
        else:
            self.speed = 0.0
        self.update_help()
        self.redraw(("driver", "top"))

    def key_down(self, e):
        if e.widget is self.active.view and self.active.kind == "driver":
            self.keys.add(e.keysym.lower())

    def key_up(self, e):
        self.keys.discard(e.keysym.lower())

    def tick(self):
        if not self.winfo_exists():
            return
        import time
        now = time.perf_counter()
        dt = 0.016 if self.last is None else min(0.05, now - self.last)
        self.last = now
        k = self.keys
        fast = "shift_l" in k or "shift_r" in k
        moved = False
        if self.collide.get() and self.feet is not None:
            moved = self.drive(dt, k, fast)
        else:
            step = (60.0 if fast else 15.0) * dt
            yr, pr = math.radians(self.fyaw), math.radians(self.fpitch)
            fwd = (math.cos(pr) * math.cos(yr), math.cos(pr) * math.sin(yr), math.sin(pr))
            side = (math.sin(yr), -math.cos(yr), 0.0)
            for key, d, s in (("w", fwd, 1), ("s", fwd, -1), ("d", side, 1), ("a", side, -1),
                              ("e", (0, 0, 1), 1), ("q", (0, 0, 1), -1)):
                if key in k:
                    self.eye = [a + s * step * b for a, b in zip(self.eye, d)]
                    moved = True
            if moved:
                self.status.configure(text="x %.0f  y %.0f  z %.1f" % tuple(self.eye))
        if moved:
            self.driver_moved()
        self.after(16, self.tick)

    def drive(self, dt, k, fast):
        """A simple car on the track's collision surface: it climbs kerbs up to STEP, stays under bridges, slides
        along the walls and stops where the surface ends."""
        g = self.ground
        top = 70.0 if fast else 45.0
        if "w" in k:
            self.speed = min(top, self.speed + (16.0 if fast else 9.0) * dt)
        elif "s" in k:
            self.speed = self.speed - (25.0 if self.speed > 0 else 6.0) * dt
            self.speed = max(-12.0, self.speed)
        else:
            self.speed *= max(0.0, 1.0 - 0.5 * dt)
            if abs(self.speed) < 0.05:
                self.speed = 0.0
        if self.speed > top:
            self.speed = max(top, self.speed - 20.0 * dt)
        turn = 0.0
        if "a" in k:
            turn += 1
        if "d" in k:
            turn -= 1
        if turn and abs(self.speed) > 0.3:
            rate = 95.0 / (1.0 + abs(self.speed) / 18.0)
            self.fyaw += turn * rate * dt * (1 if self.speed > 0 else -1)
        if self.speed == 0.0:
            return bool(turn)
        x, y, _ = self.eye
        h = math.radians(self.fyaw)
        dx, dy = math.cos(h) * self.speed * dt, math.sin(h) * self.speed * dt
        nx, ny = x + dx, y + dy
        wall = g.wall_hit(x, y, nx, ny, self.feet + 0.3, self.feet + 1.6)
        if wall is not None:
            # along the wall with what is left of the move, a little off it; half the speed is lost
            along = dx * wall[0] + dy * wall[1]
            nx, ny = x + along * wall[0], y + along * wall[1]
            self.speed *= 0.5
            if g.wall_hit(x, y, nx, ny, self.feet + 0.3, self.feet + 1.6) is not None:
                nx, ny = x, y
                self.speed = 0.0
        z, terrain = g.elevation(nx, ny, below=self.feet + self.STEP)
        if z is None:
            self.speed = 0.0
            self.status.configure(text="the end of the road surface")
            return True
        self.feet = z
        self.eye = [nx, ny, z + self.EYE]
        from hp2track import TERRAINS
        t = terrain % 256 if terrain is not None else None
        name = TERRAINS[t] if t is not None and t < len(TERRAINS) else str(terrain)
        self.status.configure(text=tr("%d km/h   x %.0f  y %.0f  z %.1f   %s") % (
            round(abs(self.speed) * 3.6), nx, ny, z, name))
        return True


SOLID_STRIP = 0x4000           # a strip drawn whole: its picture's alpha cuts nothing (the road's edges into the verge)


def solid_arrays(s):
    """{(texture hash, solid): (pos, uv, colour, normal) per triangle corner} of an HP2 solid, as numpy arrays (normal 0:
    none); solid is whether the strips have SOLID_STRIP."""
    out = {}
    for e, st in zip(s.entries, s.strips):
        h = s.textures[e.texture] if 0 <= e.texture < len(s.textures) else None
        h = (h, bool(e.flags & SOLID_STRIP))
        tri = st.triangles()
        if not tri:
            continue
        idx = np.array(tri, np.int64).reshape(-1)
        pos = np.array([v.pos for v in st.verts], np.float32)[idx]
        uv = np.array([v.st for v in st.verts], np.float32)[idx]
        rgba = np.array([v.rgba for v in st.verts], np.int64)[idx]
        col = np.stack([rgba & 31, rgba >> 5 & 31, rgba >> 10 & 31], 1).astype(np.float32) * (8 / 128.0)
        if st.verts[0].normal is not None:
            nrm = np.array([v.normal or (0, 0, 0) for v in st.verts], np.float32)[idx] / 127.0
        else:
            nrm = np.zeros_like(pos)
        a = out.setdefault(h, [[], [], [], []])
        for k, x in enumerate((pos, uv, col, nrm)):
            a[k].append(x)
    return {h: tuple(np.concatenate(x) for x in v) for h, v in out.items()}


def see_through(rgba):
    """Whether a picture is drawn blended (shadows, road paint, glass) rather than solid with its cut-outs kept by the
    alpha test (leaves, fences). The game's alpha is 0..128 for 0..1, and solid pictures are not all 128: the asphalt
    is 112..127. Taken as see-through, a road went without depth and showed through or under what stands on it in the
    distance. A picture is see-through when a good part of it is neither clear nor nearly solid."""
    if rgba is None:
        return False
    a = rgba[..., 3]
    return float(((a > 24) & (a < 200)).mean()) > 0.04


def placed_batches(placed, rgba_of_hash, bits_of_hash=None):
    """[Batch] of placed solids [(label, solid, matrix rows + offset or None, mirrored)]: a track, or any scene.

    As the game draws them: the picture's AlphaBits (GS ALPHA's low byte, bits_of_hash) give the blending, 10 none, 68
    over what is behind, 72 added to it (the sun, glows); without them it is guessed from the alpha. The strips with
    SOLID_STRIP are drawn whole, the others cut where the picture's alpha is 48 of 128 or less, as the game's alpha
    test does (leaves, fences)."""
    cache, groups = {}, {}
    for label, s, m, mirrored in placed:
        arr = cache.get(id(s))
        if arr is None:
            arr = cache[id(s)] = solid_arrays(s)
        for h, (pos, uv, col, nrm) in arr.items():
            if m is not None:
                R = np.array(m[:3], np.float32)
                p = pos @ R.T + np.array(m[3], np.float32)
                n = nrm @ R.T
            else:
                p, n = pos, nrm
            shade = np.clip(col, 0, 1)
            raw = col * 128.0           # Advanced: the GS's colour, not cut at 1 (0x80 is 1, the vertex goes to 248)
            lit = np.abs(n).sum(1) > 0
            if lit.any():
                nn = n[lit] / np.maximum(np.linalg.norm(n[lit], axis=1, keepdims=True), 1e-6)
                light = 0.38 + 0.62 * np.maximum(0, nn @ SUN) + 0.18 * np.maximum(0, nn @ FILL)
                shade[lit] = np.repeat(light[:, None], 3, 1)
                raw[lit] = np.repeat(light[:, None], 3, 1) * 128.0
            g = groups.setdefault(h, ([], [], [], []))
            g[0].append(p)
            g[1].append(uv)
            g[2].append(np.concatenate([shade, np.ones((len(p), 1), np.float32)], 1))
            g[3].append(np.concatenate([raw, np.full((len(p), 1), 128.0, np.float32)], 1))
    out, tris = [], 0
    for (h, solid), (ps, uvs, cols, raws) in groups.items():
        rgba = rgba_of_hash(h)
        bits = bits_of_hash(h) if bits_of_hash else None
        if bits is None:
            blend = see_through(rgba)
        else:
            blend = (bits >> 6 & 3) == 1 and (bits & 3) != (bits >> 2 & 3)      # D = Cd, A != B: a blend
        b = Batch(h, rgba, blend)
        b.add = bits is not None and blend and (bits >> 2 & 3) == 2              # (Cs - 0) As + Cd
        b.cut = not solid
        b.pos, b.uv, b.col = np.concatenate(ps), np.concatenate(uvs), np.concatenate(cols)
        b.raw = np.concatenate(raws).astype(np.float32)
        tris += len(b.pos) // 3
        out.append(b)
    return out, tris
