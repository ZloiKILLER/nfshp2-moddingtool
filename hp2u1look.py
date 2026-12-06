"""Underground 1's own look for the Underground car page's Advanced graphics (Settings > Graphics): how U1 (PC, Speed.exe)
draws a car in its garage, read from its files and its code.

- The shader: fx/car.efx (the file XORed with 0xAA), technique "car": the light as ten spherical-harmonic vectors
  (HarmonicCoeff), the light material's diffuse, specular and reflection ends mixed by how squarely the surface faces the
  eye, the picture times twice the diffuse, the specular and the reflection added by the picture's alpha. U1_VERT and
  U1_FRAG are that file's vertex and pixel shaders in GLSL.
- The lights: the light context builder 0x542e40 (taken because 0x6f3edc is 1): in the frontend (game state 0x77a920 3,
  set once FRONTEND\\FRONTA.BUN and MU_Garage.fng are up) the seven sky lights of the table at 0x6f3e18 (azimuth,
  elevation, grey 0..255; three are lit), turned to vectors by 0x542360 (16-bit angles) and laid in the view's space as
  (-y, -z, x): x right, y down, z ahead. There are no world lights in the frontend. Their colours /255, their alpha the
  luminance (0.29 r + 0.54 g + 0.17 b), all scaled by 1 - e^-sum (0x542dc0's polynomial) or 2/sum past 2.
- The harmonics: each light by 0x541bf0: 0x5416e0 with the light, then again with -0.05 of it from the other side;
  0x5416e0 is the irradiance projection with U1's own weights (its y z term takes 0.429043, not twice that). Then
  0x541fc0 with its switch 0x735548 off (never written): only the alpha row is scaled, to length 0.8.
- The eye: 0x542c20 puts LocalEyePos 2.78 m from the car's centre toward the camera, in the car's space.
- The material: GLOBALB's light material (0x135200, floats from +48) as the light pack upload hands it to the shader
  (DiffuseMin, DiffuseRange, SpecularMin, SpecularRange, EnvmapMin, EnvmapRange, SpecularPower, EnvmapPower). That upload
  is read from Underground 2's recovered 0x5bd4a0 (the same fields, the same effect parameters); in U1's own binary it
  is not found yet. The paint takes the light material its paint part names (attribute 0x6ba02c05: REGPAINTRED ...).
- The reflection: U1 draws a cube map of the scene round the car each frame (EnvMapTex). The tool has no such scene; in
  its place the car reflects HP2's showroom (CARSELECTENVMAP, hp2look), looked up as the HP2 frontend's sphere map by
  the reflection in the view's space (the user's choice). The strength is U1's: the upload's flags rule (0x100 on a
  strip: reflects; on and 0x80 off: only reflects), EnvmapMin/Range by (v.n)^EnvmapPower, added as U1 adds it.
"""

import math
import struct

import numpy as np

# 0x6f3e18 + 12: the frontend's sky lights (azimuth, elevation, grey 0..255), as float32 in the exe
FRONTEND_SKY = ((40.0, 30.0, 221.82000732421875), (295.0, 15.0, 144.58999633789062), (180.0, 50.0, 67.66000366210938),
                (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0))
EYE_DISTANCE = 2.7799999713897705       # 0x6b6348 (= 0x6b634c): LocalEyePos's length
LUMA = (0.28999999165534973, 0.5400000214576721, 0.17000000178813934)  # 0x6cccc4, 0x6ccccc, 0x6cccc8
BACK = -0.05000000074505806             # 0x6cca98: the light from the other side
ALPHA_LENGTH = 0.800000011920929        # 0x6f3e0c
PAINT_LIGHT = 0x6BA02C05                # a paint part's attribute: its light material's name hash

# 0x542dc0's polynomial (1/p(x)^4 is e^-x)
_EXP = (1.0, 0.24999868869781494, 0.03125758469104767, 0.002591371303424239, 0.00017156200192403048,
        5.430199962574989e-06, 6.906000180606497e-07)


def _f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def _sincos(deg):
    """0x542360's angle: degrees * 65536 truncated, /360 truncated toward zero, as a 16-bit angle."""
    a = int(_f32(deg * 65536.0))
    a = int(a / 360) & 0xFFFF
    r = a * 9.58738019107841e-05
    return math.sin(r), math.cos(r)


def sky_vector(azimuth, elevation):
    """A sky light's way in the view's space (x right, y down, z ahead): 0x542360(azimuth + 180, 90 - elevation, 1)
    and the (-y, -z, x) the builder makes of it."""
    sp, cp = _sincos(azimuth + 180.0)
    st, ct = _sincos(90.0 - elevation)
    x, y, z = st * cp, st * sp, ct
    return np.array((-y, -z, x), np.float64)


def _decay(x):
    p = 0.0
    for k, c in enumerate(_EXP):
        p += c * x ** k
    return 1.0 / p ** 4


def frontend_lights():
    """[(rgba, way in the view's space)] of the garage's lights, scaled as 0x542e40 scales them."""
    out = []
    total = 0.0
    for az, el, grey in FRONTEND_SKY:
        v = sky_vector(az, el)
        n = np.linalg.norm(v)
        v = v / n if n > 0 else np.array((1.0, 0.0, 0.0))
        c = grey / 255.0
        lum = c * LUMA[2] + c * LUMA[0] + c * LUMA[1]
        total += lum
        out.append([np.array((c, c, c, lum)), v])
    scale = 1.0 - _decay(total)
    if total > 2.0:
        scale = 2.0 / total
    return [(c * scale, v) for c, v in out]


def _add_light(coef, c, d):
    """0x5416e0: the light of colour c (rgba) from way d added to the ten harmonic vectors."""
    x, y, z = d
    zz = z * z * 3.0 - 1.0
    xy2 = x * x - y * y
    a = 0.2820949852466583 * c
    b = 0.48860299587249756 * c
    k = 1.0925480127334595 * c
    e30 = 0.31539198756217957 * c * zz
    e38 = 0.5462740063667297 * c * xy2
    coef[0] += 0.886227011680603 * a - 0.24770799279212952 * e30
    d38 = 0.4290429949760437 * e38
    coef[1] += d38
    coef[2] -= d38
    coef[3] += 0.7431250214576721 * e30
    coef[4] += 0.8580859899520874 * (k * x * y)
    coef[5] += 0.8580859899520874 * (k * x * z)
    coef[6] += 0.4290429949760437 * (k * y * z)
    coef[7] += 1.0233279466629028 * (b * x)
    coef[8] += 1.0233279466629028 * (b * y)
    coef[9] += 1.0233279466629028 * (b * z)


def harmonics(view_to_car):
    """The ten HarmonicCoeff vectors (10, 4) for the garage's lights with the camera turned by view_to_car (3x3: a way in
    the game's view space, x right y down z ahead, to the car's space)."""
    coef = np.zeros((10, 4), np.float64)
    for c, v in frontend_lights():
        d = view_to_car @ v
        _add_light(coef, c, d)                  # 0x541bf0
        _add_light(coef, c * BACK, -d)
    n = math.sqrt(float((coef[:, 3] ** 2).sum()))     # 0x541fc0, its colour half off
    if n > 0.0:
        coef[:, 3] *= ALPHA_LENGTH / n
    return coef


def local_eye(eye):
    """LocalEyePos: EYE_DISTANCE from the car's centre toward the eye (car space), w 1."""
    eye = np.asarray(eye, np.float64)
    n = np.linalg.norm(eye)
    v = eye / n if n > 0 else np.array((1.0, 0.0, 0.0))
    return (*(v * EYE_DISTANCE), 1.0)


def material(raw, flags=0x180, reflect=True):
    """The shader's material vectors from a light material's 28 floats (from +48) and the strip's flags, as the light
    pack upload makes them: DiffuseMin, DiffuseRange, SpecularMin, SpecularRange, EnvmapMin, EnvmapRange (each rgba),
    SpecularPower, EnvmapPower. No reflection (flag 0x100 off, or reflect False): its ends zero; a reflecting strip
    without 0x80: only the reflection."""
    f = raw
    a = [f[1] * f[0], f[2] * f[0], f[3] * f[0], f[8]]
    ar = [f[5] * f[4] - a[0], f[6] * f[4] - a[1], f[7] * f[4] - a[2], f[9] - a[3]]
    b = [f[12] * f[11], f[13] * f[11], f[14] * f[11], 0.0]
    br = [f[16] * f[15] - b[0], f[17] * f[15] - b[1], f[18] * f[15] - b[2], 0.0]
    c = [f[21] * f[20] * 0.5, f[22] * f[20] * 0.5, f[23] * f[20] * 0.5, 0.0]
    cr = [f[25] * f[24] * 0.5 - c[0], f[26] * f[24] * 0.5 - c[1], f[27] * f[24] * 0.5 - c[2], 0.0]
    if not (flags & 0x100) or not reflect:
        c = cr = [0.0] * 4
    elif not (flags & 0x80):
        a = ar = b = br = [0.0] * 4
    return a, ar, b, br, c, cr, f[10], f[19]


U1_VERT = """
#version 120
attribute vec3 a_nrm;           // the vertex's normal in the car's space
uniform vec4 u_sh[10];          // HarmonicCoeff
uniform vec3 u_eye;             // LocalEyePos
uniform vec4 u_dmin, u_drange, u_smin, u_srange;
uniform float u_spow;
uniform float u_epow;
uniform mat3 u_view;            // the car's space to the view's (OpenGL's)
varying vec4 v_diffuse;
varying vec4 v_specular;
varying vec2 v_st;
varying vec3 v_refl;

vec4 harmonic(vec3 n)
{
    vec3 sq = n * n;
    vec3 cr = vec3(n.x * n.y, n.z * n.x, n.y * n.z);
    return u_sh[0] + u_sh[1] * sq.x + u_sh[2] * sq.y + u_sh[3] * sq.z
         + u_sh[4] * cr.x + u_sh[5] * cr.y + u_sh[6] * cr.z
         + u_sh[7] * n.x + u_sh[8] * n.y + u_sh[9] * n.z;
}

void main()
{
    gl_Position = ftransform();
    v_st = gl_MultiTexCoord0.xy;
    vec3 n = a_nrm;
    vec3 view = u_eye - gl_Vertex.xyz;
    view *= inversesqrt(dot(view, view));
    float vdotn = max(0.01, dot(view, n));
    float specvdotn = pow(vdotn, u_spow);
    float envvdotn = pow(vdotn, u_epow);
    vec4 diffuse_scale = u_dmin + vdotn * u_drange;
    vec4 specular_scale = u_smin + specvdotn * u_srange;
    vec4 d = harmonic(n) * diffuse_scale;
    d.w = diffuse_scale.w;
    v_diffuse = clamp(d * 0.5, 0.0, 1.0);           // vs_1_1's colour outputs: 0..1
    vec3 r = 2.0 * vdotn * n - view;
    v_refl = u_view * -r;                           // the way the eye's ray leaves, in the view's space
    vec4 s = harmonic(r);
    s.w = clamp(s.w, 0.0, 1.0);
    float lum = s.w > 0.0 ? pow(s.w, u_spow) : 0.0;
    v_specular = clamp(vec4(s.xyz * lum * specular_scale.xyz * 0.5, envvdotn), 0.0, 1.0);
}
"""

U1_FRAG = """
#version 120
uniform sampler2D u_tex;
uniform sampler2D u_envmap;     // HP2's showroom, a sphere map
uniform float u_textured;
uniform float u_cut;            // the picture's alpha under half left out
uniform float u_hasenv;
uniform vec4 u_emin, u_erange;
varying vec4 v_diffuse;
varying vec4 v_specular;
varying vec2 v_st;
varying vec3 v_refl;

void main()
{
    vec4 t = u_textured > 0.5 ? texture2D(u_tex, v_st) : vec4(1.0);
    if (u_cut > 0.5 && t.a < 0.5) discard;
    vec4 dc = t * v_diffuse;
    vec4 o = 2.0 * dc;
    vec3 env = vec3(0.0);
    if (u_hasenv > 0.5) {
        // the HP2 frontend's sphere map lookup (x and y of the game's view negated)
        vec3 g = normalize(v_refl);
        vec3 q = vec3(-g.x, -g.y, g.z);
        vec2 st = q.xy * inversesqrt(max(dot(q + vec3(0.0, 0.0, 1.0), q + vec3(0.0, 0.0, 1.0)), 1e-6)) * 0.5 + 0.5;
        env = texture2D(u_envmap, st).rgb * (2.0 * (u_emin.rgb + v_specular.w * u_erange.rgb));
    }
    o.rgb += 2.0 * dc.a * (v_specular.rgb + 2.0 * env);
    gl_FragColor = clamp(o, 0.0, 1.0);
}
"""
