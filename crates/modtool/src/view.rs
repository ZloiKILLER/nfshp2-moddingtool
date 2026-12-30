//! The 3D views: the scenes of hp2::scene drawn with OpenGL in the window's own context.
//!
//! A view is drawn once into a picture of its own with smoothed edges, and again only when something of it changed; the
//! window's repaints only copy it.

use crate::theme::p;
use eframe::egui::{self, PaintCallback, Rect, Sense, Ui, vec2};
use eframe::egui_glow::CallbackFn;
use eframe::glow::{self, HasContext};
use hp2::look::{AMBIENT, LIGHTS, Look};
use hp2::pic::Pic;
use hp2::scene::{Cut, Scene, Vert};
use hp2::u1look;
use hp2::vec3::{V3, add, cross, dot, mul, sub};
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::mem::offset_of;
use std::sync::{Arc, Weak};

/// ROOT is VU1's fast inverse root's magic (its memory at 668): the float whose bits are 0x4ebe6189, a kin of 0x5f3759df.
const VERTEX: &str = r"
in vec3 a_pos;
in vec2 a_uv;
in vec3 a_nrm;                  // the normal in the car's space (none: 0)
in vec4 a_col;                  // the tool's own light, 0..1
in vec4 a_raw;                  // the vertex's colour as the GS has it, 0..255 (0x80 is 1)
in vec4 a_kind;                 // bit 2 the lighter, bit 4 the sphere map; the material's index
uniform mat4 u_all;             // the scene's space to the picture's
uniform float u_game;           // the game's look, or the tool's own
uniform vec4 u_mat[200];        // the scene's materials, four quads each (eLightMaterial::BuildDmaData)
uniform vec4 u_col[4];          // the three lights' colours and the ambient
uniform vec3 u_dir[3];          // the way to each light, in the car's space
uniform vec3 u_eye;             // the eye, in the car's space
uniform mat3 u_view;            // the car's space to the view's (OpenGL's: y up, z toward the eye)
uniform float u_gloss;          // the texture has a gloss map in its alpha
uniform float u_lighter;        // the scene has the game's materials
out vec4 v_col;
out vec4 v_env;
out vec2 v_st;
out vec2 v_est;
out float v_sphere;

const float ROOT = 1597031552.0;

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
float whole(float x) { return sign(x) * floor(abs(x)); }

void main()
{
    gl_Position = u_all * vec4(a_pos, 1.0);
    v_st = a_uv;
    v_env = vec4(0.0);
    v_est = vec2(0.0);
    v_sphere = 0.0;
    if (u_game < 0.5) {
        v_col = a_col;
        return;
    }
    vec4 col = a_raw;
    bool lit = mod(floor(a_kind.x / 2.0), 2.0) > 0.5, sphere = mod(floor(a_kind.x / 4.0), 2.0) > 0.5;
    if (u_lighter > 0.5 && (lit || sphere) && dot(a_nrm, a_nrm) > 0.0) {
        int k = int(a_kind.y + 0.5) * 4;
        vec4 m0 = u_mat[k], diffuse = u_mat[k + 1], specular = u_mat[k + 2], gloss = u_mat[k + 3];
        // vuiCalculateReflectionVectorsAndDecompressNormals
        vec3 n = a_nrm, v = a_pos - u_eye;
        vec3 r = v - n * (2.0 * dot(v, n));
        r *= fast_pow(dot(r, r), -0.5, ROOT);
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
            vec3 mixed = 1.0 + (col.rgb - 255.0) * m0.w;
            shade = floor(clamp(c * mixed, 0.0, 255.0));
            col = vec4(shade, floor(clamp(has_gloss ? gloss.z + gloss.w * s.x : a, 0.0, 255.0)));
        }
        if (sphere) {
            // vuiSphericalEnvMapper: the reflection in the view's space, x and z of the game's view negated
            vec3 g = u_view * r;
            vec3 q = vec3(-g.x, -g.y, g.z);
            vec3 h = q + vec3(0.0, 0.0, 1.0);
            v_est = q.xy * fast_pow(dot(h, h), -0.5, ROOT) * 0.5 + 0.5;
            v_env = vec4(has_gloss ? shade : vec3(128.0), mod(whole(diffuse.w + specular.w * q.z), 256.0));
            v_sphere = 1.0;
        }
    }
    v_col = col;
}
";
const FRAGMENT: &str = r"
uniform sampler2D u_tex;
uniform sampler2D u_envmap;
uniform float u_game;
uniform float u_textured;
uniform float u_cut;            // 0 none, 1 the game's alpha test (48 of 128), 2 anything not clear
uniform float u_blend;          // 0 solid, 1 over what is behind, 2 added to it
uniform float u_hasenv;
in vec4 v_col;
in vec4 v_env;
in vec2 v_st;
in vec2 v_est;
in float v_sphere;
out vec4 result;

float gs_alpha(float a) { return a >= 255.0 ? 128.0 : floor(a / 2.0); }     // the tool's pictures keep the alpha doubled

void main()
{
    if (u_game < 0.5) {
        vec4 c = v_col;
        if (u_textured > 0.5) c *= texture(u_tex, v_st);
        if (u_cut > 1.5 && c.a <= 0.02) discard;
        if (u_cut > 0.5 && u_cut < 1.5 && c.a <= 0.375) discard;
        if (u_blend > 0.5) c.rgb *= c.a;
        result = c;
        return;
    }
    vec3 rgb = v_col.rgb;
    float a8 = v_col.a;
    if (u_textured > 0.5) {
        vec4 t = texture(u_tex, v_st) * 255.0;
        t.a = gs_alpha(t.a);
        // TFX MODULATE: (Cv Ct) >> 7
        rgb = min(floor(v_col.rgb * t.rgb / 128.0), vec3(255.0));
        a8 = min(floor(v_col.a * t.a / 128.0), 255.0);
    }
    if (u_cut > 1.5 && a8 < 1.0) discard;
    if (u_cut > 0.5 && u_cut < 1.5 && a8 <= 48.0) discard;
    vec3 more = vec3(0.0);
    if (v_sphere > 0.5 && u_hasenv > 0.5) {
        // the frontend's reflection pass: the showroom's map modulated, Cs As + Cd
        vec4 e = texture(u_envmap, v_est) * 255.0;
        e.a = gs_alpha(e.a);
        vec3 ec = min(floor(v_env.rgb * e.rgb / 128.0), vec3(255.0));
        float ea = min(floor(v_env.a * e.a / 128.0), 255.0);
        more = floor(ec * ea / 128.0);
    }
    if (u_blend > 0.5) {
        float f = a8 / 128.0;
        result = vec4((min(rgb * f, vec3(255.0)) + more) / 255.0, min(f, 1.0));
    } else {
        result = vec4((rgb + more) / 255.0, 1.0);
    }
}
";
/// Underground 1's own shaders (fx/car.efx, technique "car": diffuse, specular and reflection in one pass) in GLSL; what they
/// are given is hp2::u1look's.
const GARAGE_VERTEX: &str = r"
in vec3 a_pos;
in vec2 a_uv;
in vec3 a_nrm;                  // the normal in the car's space
uniform mat4 u_all;
uniform vec4 u_sh[10];          // HarmonicCoeff
uniform vec3 u_eye;             // LocalEyePos
uniform vec4 u_dmin, u_drange, u_smin, u_srange;
uniform float u_spow, u_epow;
uniform mat3 u_view;            // the car's space to the view's (OpenGL's)
out vec4 v_diffuse;
out vec4 v_specular;
out vec2 v_st;
out vec3 v_refl;

vec4 harmonic(vec3 n)
{
    vec3 sq = n * n, cr = vec3(n.x * n.y, n.z * n.x, n.y * n.z);
    return u_sh[0] + u_sh[1] * sq.x + u_sh[2] * sq.y + u_sh[3] * sq.z + u_sh[4] * cr.x + u_sh[5] * cr.y + u_sh[6] * cr.z
         + u_sh[7] * n.x + u_sh[8] * n.y + u_sh[9] * n.z;
}

void main()
{
    gl_Position = u_all * vec4(a_pos, 1.0);
    v_st = a_uv;
    vec3 n = a_nrm;
    vec3 view = u_eye - a_pos;
    view *= inversesqrt(dot(view, view));
    float vdotn = max(0.01, dot(view, n));
    vec4 diffuse_scale = u_dmin + vdotn * u_drange;
    vec4 specular_scale = u_smin + pow(vdotn, u_spow) * u_srange;
    vec4 d = harmonic(n) * diffuse_scale;
    d.w = diffuse_scale.w;
    v_diffuse = clamp(d * 0.5, 0.0, 1.0);           // vs_1_1's colour outputs: 0..1
    vec3 r = 2.0 * vdotn * n - view;
    v_refl = u_view * -r;                           // the way the eye's ray leaves, in the view's space
    vec4 s = harmonic(r);
    s.w = clamp(s.w, 0.0, 1.0);
    float lum = s.w > 0.0 ? pow(s.w, u_spow) : 0.0;
    v_specular = clamp(vec4(s.xyz * lum * specular_scale.xyz * 0.5, pow(vdotn, u_epow)), 0.0, 1.0);
}
";
const GARAGE_FRAGMENT: &str = r"
uniform sampler2D u_tex;
uniform sampler2D u_envmap;     // HP2's showroom, a sphere map
uniform float u_textured;
uniform float u_cut;            // the picture's alpha under half left out
uniform float u_blend;
uniform float u_hasenv;
uniform vec4 u_emin, u_erange;
in vec4 v_diffuse;
in vec4 v_specular;
in vec2 v_st;
in vec3 v_refl;
out vec4 result;

void main()
{
    vec4 t = u_textured > 0.5 ? texture(u_tex, v_st) : vec4(1.0);
    if (u_cut > 0.5 && t.a < 0.5) discard;
    vec4 dc = t * v_diffuse;
    vec4 o = 2.0 * dc;
    vec3 env = vec3(0.0);
    if (u_hasenv > 0.5) {
        // the HP2 frontend's sphere map lookup (x and y of the game's view negated)
        vec3 g = normalize(v_refl);
        vec3 h = vec3(-g.x, -g.y, g.z + 1.0);
        vec2 st = h.xy * inversesqrt(max(dot(h, h), 1e-6)) * 0.5 + 0.5;
        env = texture(u_envmap, st).rgb * (2.0 * (u_emin.rgb + v_specular.w * u_erange.rgb));
    }
    o.rgb += 2.0 * dc.a * (v_specular.rgb + 2.0 * env);
    o = clamp(o, 0.0, 1.0);
    result = u_blend > 0.5 ? vec4(o.rgb * o.a, o.a) : vec4(o.rgb, 1.0);
}
";
const GARAGE_UNIFORMS: [&str; 18] = ["u_all", "u_sh", "u_eye", "u_view", "u_dmin", "u_drange", "u_smin", "u_srange", "u_spow", "u_epow", "u_tex", "u_envmap",
    "u_textured", "u_cut", "u_blend", "u_hasenv", "u_emin", "u_erange"];
const UNIFORMS: [&str; 16] = ["u_all", "u_game", "u_mat", "u_col", "u_dir", "u_eye", "u_view", "u_gloss", "u_lighter", "u_tex", "u_envmap",
    "u_textured", "u_cut", "u_blend", "u_hasenv", "u_none"];

/// Where a picture is taken from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Eye {
    pub at: V3,
    /// Rows: right, up, back.
    pub turn: [V3; 3],
    /// Up and down, degrees; or for a view from above without depth, metres from its middle to its top.
    pub lens: Lens,
    pub near: f64,
    pub far: f64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lens {
    Degrees(f64),
    Metres(f64),
}
impl Eye {
    pub fn looking(at: V3, to: V3, up: V3, lens: Lens, near: f64, far: f64) -> Eye {
        let one = |v: V3| mul(v, 1.0 / dot(v, v).sqrt().max(1e-12));
        let back = one(sub(at, to));
        let right = one(cross(up, back));
        Eye { at, turn: [right, cross(back, right), back], lens, near, far }
    }
    /// The scene's space to the picture's, by columns.
    pub fn matrix(&self, aspect: f64) -> [f64; 16] {
        let (n, f) = (self.near, self.far);
        // x and y a unit of the picture, z and w from the depth
        let (sx, sy, zz, zw, wz, ww) = match self.lens {
            Lens::Degrees(d) => {
                let k = 1.0 / (d.to_radians() / 2.0).tan();
                (k / aspect, k, (f + n) / (n - f), 2.0 * f * n / (n - f), -1.0, 0.0)
            }
            Lens::Metres(m) => (1.0 / (m * aspect), 1.0 / m, -2.0 / (f - n), -(f + n) / (f - n), 0.0, 1.0),
        };
        let shift = self.turn.map(|r| -dot(r, self.at));
        let row = |r: usize, k: f64| [self.turn[r][0] * k, self.turn[r][1] * k, self.turn[r][2] * k, shift[r] * k];
        let (x, y, z) = (row(0, sx), row(1, sy), row(2, 1.0));
        let mut m = [0.0; 16];
        for c in 0..4 {
            let last = if c == 3 { 1.0 } else { 0.0 };
            m[c * 4] = x[c];
            m[c * 4 + 1] = y[c];
            m[c * 4 + 2] = z[c] * zz + last * zw;
            m[c * 4 + 3] = z[c] * wz + last * ww;
        }
        m
    }
    /// Where a place falls in a picture of 0..1 across and down; None: behind the eye.
    pub fn place(&self, v: V3, aspect: f64) -> Option<[f64; 2]> {
        let m = self.matrix(aspect);
        let of = |r: usize| m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r];
        let w = of(3);
        (w > 1e-9).then(|| [of(0) / w * 0.5 + 0.5, 0.5 - of(1) / w * 0.5])
    }
    /// The line through a place of the picture (0..1 across and down): where it starts, and its unit direction.
    pub fn ray(&self, x: f64, y: f64, aspect: f64) -> (V3, V3) {
        let (x, y) = ((2.0 * x - 1.0) * aspect, 1.0 - 2.0 * y);
        let [right, up, back] = self.turn;
        let on = |k: f64| add(mul(right, x * k), mul(up, y * k));
        match self.lens {
            Lens::Degrees(d) => {
                let way = sub(on((d.to_radians() / 2.0).tan()), back);
                (self.at, mul(way, 1.0 / dot(way, way).sqrt()))
            }
            Lens::Metres(m) => (add(self.at, on(m)), mul(back, -1.0)),
        }
    }
    /// What of a flat shape is ahead of the eye.
    pub fn clip(&self, shape: &[V3]) -> Vec<V3> {
        let ahead = |v: V3| dot(sub(self.at, v), self.turn[2]) - self.near;
        let mut out = Vec::new();
        for (i, a) in shape.iter().enumerate() {
            let b = &shape[(i + 1) % shape.len()];
            let (da, db) = (ahead(*a), ahead(*b));
            if da >= 0.0 {
                out.push(*a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                out.push(add(*a, mul(sub(*b, *a), da / (da - db))));
            }
        }
        out
    }
}

/// One scene of a picture, and what of it is left out.
#[derive(Clone)]
pub struct Drawn {
    pub scene: Arc<Scene>,
    /// Strips of the other direction of a track (track::Direction).
    pub excluded: u16,
    pub no_sky: bool,
    /// Its materials for the game's look.
    pub table: Option<Arc<Vec<[f32; 16]>>>,
    /// Over everything before it, whatever is nearer.
    pub on_top: bool,
    /// In its own colours in the game's look too: a grid, a road.
    pub plain: bool,
}
impl Drawn {
    pub fn of(scene: &Arc<Scene>) -> Drawn {
        Drawn { scene: scene.clone(), excluded: 0, no_sky: false, table: None, on_top: false, plain: false }
    }
}
/// A whole picture.
#[derive(Clone)]
pub struct Shot {
    pub scenes: Vec<Drawn>,
    pub eye: Eye,
    pub clear: [f32; 3],
    pub wire: bool,
    /// The game's look instead of the tool's own.
    pub game: bool,
    pub reflection: Option<Arc<Pic>>,
    /// 16:9 in the middle, black round it (the game's own picture).
    pub wide: bool,
}
impl Shot {
    fn key(&self, w: i32, h: i32) -> u64 {
        let mut k = rustc_hash::FxHasher::default();
        for d in &self.scenes {
            (Arc::as_ptr(&d.scene) as usize, d.excluded, d.no_sky, d.on_top, d.plain, d.table.as_ref().map(|t| Arc::as_ptr(t) as usize)).hash(&mut k);
        }
        let e = &self.eye;
        let lens = match e.lens { Lens::Degrees(d) => (0, d.to_bits()), Lens::Metres(m) => (1, m.to_bits()) };
        (e.at.map(f64::to_bits), e.turn.map(|r| r.map(f64::to_bits)), lens, e.near.to_bits(), e.far.to_bits()).hash(&mut k);
        (self.clear.map(f32::to_bits), self.wire, self.game, self.wide, self.reflection.is_some(), w, h).hash(&mut k);
        k.finish()
    }
}

struct Mesh {
    of: Weak<Scene>,
    all: glow::VertexArray,
    verts: glow::Buffer,
    corners: glow::Buffer,
}
/// What one view last drew.
struct Kept {
    size: [i32; 2],
    key: u64,
    seen: u64,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
}
struct Smooth {
    size: [i32; 2],
    fbo: glow::Framebuffer,
    colour: glow::Renderbuffer,
    depth: glow::Renderbuffer,
}
struct Program {
    id: glow::Program,
    at: FxHashMap<&'static str, glow::UniformLocation>,
}
/// Everything of the views on the card.
#[derive(Default)]
pub struct Card {
    program: Option<Result<Program, String>>,
    /// Underground's.
    garage: Option<Result<Program, String>>,
    meshes: FxHashMap<usize, Mesh>,
    textures: FxHashMap<usize, (Weak<Pic>, glow::Texture)>,
    kept: FxHashMap<u64, Kept>,
    smooth: Option<Smooth>,
    samples: i32,
    turn: u64,
}
pub type Gpu = Arc<Mutex<Card>>;

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: plain numbers without holes (Vert, u32, f32)
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

impl Card {
    /// Why nothing is drawn, if the card will not take the program.
    pub fn error(&self) -> Option<&str> {
        [&self.program, &self.garage].into_iter().flatten().find_map(|p| p.as_ref().err()).map(String::as_str)
    }
    unsafe fn build(gl: &glow::Context, vertex: &str, fragment: &str, uniforms: &[&'static str]) -> Result<Program, String> {
        unsafe {
            let version = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 140\n" };
            let id = gl.create_program()?;
            let mut stages = Vec::new();
            for (kind, src) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
                let s = gl.create_shader(kind)?;
                gl.shader_source(s, &format!("{version}{src}"));
                gl.compile_shader(s);
                if !gl.get_shader_compile_status(s) {
                    return Err(gl.get_shader_info_log(s));
                }
                gl.attach_shader(id, s);
                stages.push(s);
            }
            for (i, name) in ["a_pos", "a_uv", "a_nrm", "a_col", "a_raw", "a_kind"].iter().enumerate() {
                gl.bind_attrib_location(id, i as u32, name);
            }
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                return Err(gl.get_program_info_log(id));
            }
            stages.into_iter().for_each(|s| gl.delete_shader(s));
            let at = uniforms.iter().filter_map(|n| Some((*n, gl.get_uniform_location(id, n)?))).collect();
            Ok(Program { id, at })
        }
    }
    unsafe fn mesh(&mut self, gl: &glow::Context, s: &Arc<Scene>) -> glow::VertexArray {
        let key = Arc::as_ptr(s) as usize;
        if let Some(m) = self.meshes.get(&key).filter(|m| m.of.strong_count() > 0) {
            return m.all;
        }
        unsafe {
            let (all, verts, corners) = (gl.create_vertex_array().unwrap(), gl.create_buffer().unwrap(), gl.create_buffer().unwrap());
            gl.bind_vertex_array(Some(all));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(verts));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&s.verts), glow::STATIC_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(corners));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&s.corners), glow::STATIC_DRAW);
            let step = size_of::<Vert>() as i32;
            for (i, (n, kind, unit, at)) in [(3, glow::FLOAT, false, offset_of!(Vert, pos)), (2, glow::FLOAT, false, offset_of!(Vert, uv)),
                (3, glow::FLOAT, false, offset_of!(Vert, normal)), (4, glow::UNSIGNED_BYTE, true, offset_of!(Vert, colour)),
                (4, glow::UNSIGNED_BYTE, false, offset_of!(Vert, raw)), (4, glow::UNSIGNED_BYTE, false, offset_of!(Vert, kind))]
                .into_iter().enumerate()
            {
                gl.enable_vertex_attrib_array(i as u32);
                gl.vertex_attrib_pointer_f32(i as u32, n, kind, unit, step, at as i32);
            }
            gl.bind_vertex_array(None);
            if let Some(old) = self.meshes.insert(key, Mesh { of: Arc::downgrade(s), all, verts, corners }) {
                drop_mesh(gl, &old);
            }
            all
        }
    }
    unsafe fn texture(&mut self, gl: &glow::Context, pic: &Arc<Pic>) -> glow::Texture {
        let key = Arc::as_ptr(pic) as usize;
        if let Some((_, t)) = self.textures.get(&key).filter(|t| t.0.strong_count() > 0) {
            return *t;
        }
        unsafe {
            let t = gl.create_texture().unwrap();
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            for (what, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                              (glow::TEXTURE_WRAP_S, glow::REPEAT), (glow::TEXTURE_WRAP_T, glow::REPEAT)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, what, v as i32);
            }
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, pic.w as i32, pic.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE,
                            glow::PixelUnpackData::Slice(Some(&pic.px)));
            if let Some((_, old)) = self.textures.insert(key, (Arc::downgrade(pic), t)) {
                gl.delete_texture(old);
            }
            t
        }
    }
    /// What no scene uses any more goes.
    unsafe fn sweep(&mut self, gl: &glow::Context) {
        unsafe {
            self.meshes.retain(|_, m| m.of.strong_count() > 0 || { drop_mesh(gl, m); false });
            self.textures.retain(|_, t| t.0.strong_count() > 0 || { gl.delete_texture(t.1); false });
            let turn = self.turn;
            self.kept.retain(|_, k| turn - k.seen < 600 || { gl.delete_framebuffer(k.fbo); gl.delete_texture(k.tex); false });
        }
    }
    /// The view's picture, drawn if it is not the one kept, copied to where the window has it.
    unsafe fn show(&mut self, gl: &glow::Context, id: u64, shot: &Shot, at: [i32; 4]) {
        unsafe {
            let window = gl.get_parameter_framebuffer(glow::DRAW_FRAMEBUFFER_BINDING);
            self.turn += 1;
            let [w, h] = [at[2].max(1), at[3].max(1)];
            let key = shot.key(w, h);
            if self.kept.get(&id).is_none_or(|k| k.size != [w, h]) {
                let (fbo, tex) = (gl.create_framebuffer().unwrap(), gl.create_texture().unwrap());
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
                if let Some(old) = self.kept.insert(id, Kept { size: [w, h], key: !key, seen: 0, fbo, tex }) {
                    gl.delete_framebuffer(old.fbo);
                    gl.delete_texture(old.tex);
                }
            }
            let turn = self.turn;
            let k = self.kept.get_mut(&id).unwrap();
            k.seen = turn;
            let (kept, new) = (k.fbo, k.key != key);
            k.key = key;
            if new {
                gl.disable(glow::SCISSOR_TEST);
                self.room(gl, w, h);
                let smooth = self.smooth.as_ref().unwrap().fbo;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(smooth));
                self.draw(gl, shot, w, h);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(smooth));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(kept));
                gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                gl.enable(glow::SCISSOR_TEST);
            }
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(kept));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, window);
            gl.blit_framebuffer(0, 0, w, h, at[0], at[1], at[0] + w, at[1] + h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, window);
            if self.turn % 64 == 0 {
                self.sweep(gl);
            }
        }
    }
    /// Room for a picture with smoothed edges and its depth.
    unsafe fn room(&mut self, gl: &glow::Context, w: i32, h: i32) {
        if self.smooth.as_ref().is_some_and(|s| s.size[0] >= w && s.size[1] >= h) {
            return;
        }
        unsafe {
            let mut size = [w, h];
            if let Some(s) = self.smooth.take() {
                size = [w.max(s.size[0]), h.max(s.size[1])];
                gl.delete_framebuffer(s.fbo);
                gl.delete_renderbuffer(s.colour);
                gl.delete_renderbuffer(s.depth);
            }
            if self.samples == 0 {
                self.samples = gl.get_parameter_i32(glow::MAX_SAMPLES).clamp(1, 4);
            }
            let (fbo, colour, depth) = (gl.create_framebuffer().unwrap(), gl.create_renderbuffer().unwrap(), gl.create_renderbuffer().unwrap());
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            for (buf, kind, to) in [(colour, glow::RGBA8, glow::COLOR_ATTACHMENT0), (depth, glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)] {
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(buf));
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, if self.samples > 1 { self.samples } else { 0 }, kind, size[0], size[1]);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, to, glow::RENDERBUFFER, Some(buf));
            }
            self.smooth = Some(Smooth { size, fbo, colour, depth });
        }
    }
    unsafe fn draw(&mut self, gl: &glow::Context, shot: &Shot, w: i32, h: i32) {
        unsafe {
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.viewport(0, 0, w, h);
            let [r, g, b] = shot.clear;
            let (mut w, mut h) = (w, h);
            if shot.wide {
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
                let (pw, ph) = if w * 9 <= h * 16 { (w, w * 9 / 16) } else { (h * 16 / 9, h) };
                let (x, y) = ((w - pw) / 2, (h - ph) / 2);
                gl.viewport(x, y, pw, ph);
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(x, y, pw, ph);
                gl.clear_color(r, g, b, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT);
                gl.disable(glow::SCISSOR_TEST);
                (w, h) = (pw.max(1), ph.max(1));
            } else {
                gl.clear_color(r, g, b, 1.0);
                gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            }
            if self.program.is_none() {
                self.program = Some(Card::build(gl, VERTEX, FRAGMENT, &UNIFORMS));
            }
            let Some(Ok(prog)) = &self.program else { return };
            let id = prog.id;
            gl.use_program(Some(id));
            let at = prog.at.clone();
            let u = |n: &str| at.get(n);
            let m = shot.eye.matrix(w as f64 / h as f64).map(|x| x as f32);
            gl.uniform_matrix_4_f32_slice(u("u_all"), false, &m);
            let game = shot.game && !shot.wire;
            gl.uniform_1_i32(u("u_tex"), 0);
            gl.uniform_1_i32(u("u_envmap"), 1);
            let env = match &shot.reflection {
                Some(p) if game => Some(self.texture(gl, p)),
                _ => None,
            };
            gl.uniform_1_f32(u("u_hasenv"), env.is_some() as u8 as f32);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, env);
            gl.active_texture(glow::TEXTURE0);
            if game {
                let t = &shot.eye.turn;
                let (mut cols, mut dirs) = (Vec::new(), Vec::new());
                for (rgb, d) in LIGHTS {
                    cols.extend([rgb[0], rgb[1], rgb[2], 0.0]);
                    // the game's view has y down and z ahead
                    let e = [d[0], -d[1], -d[2]];
                    let v: V3 = std::array::from_fn(|i| t[0][i] * e[0] + t[1][i] * e[1] + t[2][i] * e[2]);
                    dirs.extend(mul(v, 1.0 / dot(v, v).sqrt()).map(|x| x as f32));
                }
                cols.extend(AMBIENT);
                gl.uniform_4_f32_slice(u("u_col"), &cols);
                gl.uniform_3_f32_slice(u("u_dir"), &dirs);
                gl.uniform_3_f32_slice(u("u_eye"), &shot.eye.at.map(|x| x as f32));
                let view: Vec<f32> = (0..3).flat_map(|c| t.map(|r| r[c] as f32)).collect();
                gl.uniform_matrix_3_f32_slice(u("u_view"), false, &view);
            }
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LESS);
            gl.disable(glow::CULL_FACE);
            for d in &shot.scenes {
                let s = &d.scene;
                if s.corners.is_empty() {
                    continue;
                }
                if d.on_top {
                    gl.clear(glow::DEPTH_BUFFER_BIT);
                }
                if game && !d.plain && s.parts.iter().any(|p| p.donor.is_some()) {
                    self.garage(gl, s, &shot.eye, &m, env);
                    gl.use_program(Some(id));
                    continue;
                }
                let mesh = self.mesh(gl, s);
                let game = game && !d.plain;
                gl.uniform_1_f32(u("u_game"), game as u8 as f32);
                let table = d.table.as_ref().filter(|t| game && !t.is_empty());
                gl.uniform_1_f32(u("u_lighter"), table.is_some() as u8 as f32);
                if let Some(t) = table {
                    let all: Vec<f32> = t.iter().take(50).flatten().copied().collect();
                    gl.uniform_4_f32_slice(u("u_mat"), &all);
                }
                // the solid parts first, then those one sees through over them
                for blend in [false, true] {
                    if blend {
                        gl.enable(glow::BLEND);
                        gl.blend_equation(glow::FUNC_ADD);
                        gl.depth_mask(false);
                        // they lie on what they cover (road lines, skid marks, shadows): drawn a hair nearer
                        gl.enable(glow::POLYGON_OFFSET_FILL);
                        gl.polygon_offset(-1.0, -2.0);
                    }
                    for part in &s.parts {
                        let through = if game { part.semi.unwrap_or(part.blend) } else { part.blend };
                        if through != blend || part.excluded & d.excluded != 0 || (d.no_sky && part.sky) {
                            continue;
                        }
                        if blend {
                            gl.blend_func(glow::ONE, if part.add { glow::ONE } else { glow::ONE_MINUS_SRC_ALPHA });
                        }
                        let whole = blend || part.cut == Cut::Whole;
                        gl.uniform_1_f32(u("u_cut"), if whole { 0.0 } else if part.cut == Cut::Test { 1.0 } else { 2.0 });
                        gl.uniform_1_f32(u("u_blend"), if !blend { 0.0 } else if part.add { 2.0 } else { 1.0 });
                        gl.uniform_1_f32(u("u_gloss"), part.gloss as u8 as f32);
                        let t = part.pic.as_ref().filter(|_| !shot.wire).map(|p| self.texture(gl, p));
                        gl.uniform_1_f32(u("u_textured"), t.is_some() as u8 as f32);
                        gl.bind_texture(glow::TEXTURE_2D, t);
                        gl.bind_vertex_array(Some(mesh));
                        let n = part.at.len() as i32;
                        if part.lines {
                            gl.line_width(part.width.max(1.0));
                        } else if shot.wire {
                            gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE);
                        }
                        let kind = if part.lines { glow::LINES } else { glow::TRIANGLES };
                        gl.draw_elements(kind, n, glow::UNSIGNED_INT, part.at.start as i32 * 4);
                        if shot.wire && !part.lines {
                            gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
                        }
                    }
                    if blend {
                        gl.disable(glow::BLEND);
                        gl.disable(glow::POLYGON_OFFSET_FILL);
                        gl.depth_mask(true);
                    }
                }
            }
            gl.line_width(1.0);
            gl.bind_vertex_array(None);
            gl.disable(glow::DEPTH_TEST);
        }
    }
    /// A car of Underground as its garage draws it.
    unsafe fn garage(&mut self, gl: &glow::Context, s: &Arc<Scene>, eye: &Eye, all: &[f32], env: Option<glow::Texture>) {
        unsafe {
            if self.garage.is_none() {
                self.garage = Some(Card::build(gl, GARAGE_VERTEX, GARAGE_FRAGMENT, &GARAGE_UNIFORMS));
            }
            let Some(Ok(prog)) = &self.garage else { return };
            gl.use_program(Some(prog.id));
            let at = prog.at.clone();
            let u = |n: &str| at.get(n);
            let t = &eye.turn;
            gl.uniform_matrix_4_f32_slice(u("u_all"), false, all);
            // the garage's lights are laid in the game's view space (x right, y down, z ahead): OpenGL's (x, -y, -z)
            let light = u1look::harmonics(std::array::from_fn(|k| [t[0][k], -t[1][k], -t[2][k]]));
            gl.uniform_4_f32_slice(u("u_sh"), &light.concat().iter().map(|x| *x as f32).collect::<Vec<_>>());
            gl.uniform_3_f32_slice(u("u_eye"), &u1look::eye(eye.at).map(|x| x as f32));
            gl.uniform_matrix_3_f32_slice(u("u_view"), false, &(0..3).flat_map(|c| t.map(|r| r[c] as f32)).collect::<Vec<_>>());
            gl.uniform_1_i32(u("u_tex"), 0);
            gl.uniform_1_i32(u("u_envmap"), 1);
            gl.uniform_1_f32(u("u_hasenv"), env.is_some() as u8 as f32);
            let mesh = self.mesh(gl, s);
            for blend in [false, true] {
                if blend {
                    gl.enable(glow::BLEND);
                    gl.blend_equation(glow::FUNC_ADD);
                    gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                    gl.depth_mask(false);
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(-1.0, -2.0);
                }
                gl.uniform_1_f32(u("u_blend"), blend as u8 as f32);
                for part in s.parts.iter().filter(|p| p.blend == blend) {
                    let Some(own) = &part.donor else { continue };
                    let m = u1look::material(&own.light.unwrap_or_default(), own.flags, env.is_some());
                    let ends = [("u_dmin", "u_drange", m.diffuse), ("u_smin", "u_srange", m.specular), ("u_emin", "u_erange", m.reflection)];
                    for (min, range, v) in ends {
                        gl.uniform_4_f32_slice(u(min), &v[0].map(|x| x as f32));
                        gl.uniform_4_f32_slice(u(range), &v[1].map(|x| x as f32));
                    }
                    gl.uniform_1_f32(u("u_spow"), m.specular_power as f32);
                    gl.uniform_1_f32(u("u_epow"), m.reflection_power as f32);
                    gl.uniform_1_f32(u("u_cut"), (!blend && part.cut == Cut::Test) as u8 as f32);
                    let t = own.pic.as_ref().map(|p| self.texture(gl, p));
                    gl.uniform_1_f32(u("u_textured"), t.is_some() as u8 as f32);
                    gl.bind_texture(glow::TEXTURE_2D, t);
                    gl.bind_vertex_array(Some(mesh));
                    gl.draw_elements(glow::TRIANGLES, part.at.len() as i32, glow::UNSIGNED_INT, part.at.start as i32 * 4);
                }
                if blend {
                    gl.disable(glow::BLEND);
                    gl.disable(glow::POLYGON_OFFSET_FILL);
                    gl.depth_mask(true);
                }
            }
        }
    }
}
unsafe fn drop_mesh(gl: &glow::Context, m: &Mesh) {
    unsafe {
        gl.delete_vertex_array(m.all);
        gl.delete_buffer(m.verts);
        gl.delete_buffer(m.corners);
    }
}

/// A picture of the scenes in a rectangle of the window.
pub fn paint(ui: &Ui, gpu: &Gpu, id: egui::Id, rect: Rect, shot: Shot) {
    let gpu = gpu.clone();
    let id = id.value();
    let callback = CallbackFn::new(move |info, painter| {
        let v = info.viewport_in_pixels();
        // SAFETY: the library's context is the current one here, and what it has set it sets again after this
        unsafe { gpu.lock().show(painter.gl(), id, &shot, [v.left_px, v.from_bottom_px, v.width_px, v.height_px]) }
    });
    ui.painter().add(PaintCallback { rect, callback: Arc::new(callback) });
}

/// The eye that goes round a thing.
#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    pub target: V3,
    pub yaw: f64,
    pub pitch: f64,
    pub dist: f64,
    pub extent: f64,
}
impl Default for Orbit {
    fn default() -> Orbit {
        Orbit { target: [0.0; 3], yaw: 35.0, pitch: 18.0, dist: 7.0, extent: 5.0 }
    }
}
impl Orbit {
    /// Back to where a thing of this size is seen whole.
    pub fn whole(&mut self, bounds: Option<(V3, V3)>) {
        let Some((lo, hi)) = bounds else { return };
        let extent = dot(sub(hi, lo), sub(hi, lo)).sqrt();
        *self = Orbit { target: mul(add(lo, hi), 0.5), extent, dist: (extent * 1.15).max(2.0), ..Orbit::default() };
    }
    /// The eye for a picture of this shape: one narrower than 1.1 sees as much across as that.
    pub fn eye(&self, aspect: f64) -> Eye {
        let lens = 2.0 * (20f64.to_radians().tan() * (1.1 / aspect).max(1.0)).atan();
        let (y, p) = (self.yaw.to_radians(), self.pitch.to_radians());
        let at = add(self.target, mul([p.cos() * y.cos(), p.cos() * y.sin(), p.sin()], self.dist));
        Eye::looking(at, self.target, [0.0, 0.0, 1.0], Lens::Degrees(lens.to_degrees()), (self.dist * 0.002).max(0.05), (self.dist * 4.0 + self.extent).max(200.0))
    }
    /// The mouse and the keys over the view; true: it moved.
    pub fn steer(&mut self, ui: &Ui, r: &egui::Response) -> bool {
        use egui::PointerButton::*;
        let was = (self.target, self.yaw, self.pitch, self.dist);
        let d = r.drag_delta();
        let (dx, dy) = (d.x as f64, d.y as f64);
        if r.dragged_by(Primary) {
            self.yaw -= dx * 0.5;
            self.pitch = (self.pitch + dy * 0.5).clamp(-89.0, 89.0);
        } else if r.dragged_by(Secondary) {
            self.dist = (self.dist * (1.0 + dy * 0.01)).max(0.5);
        } else if r.dragged_by(Middle) {
            let (k, y) = (self.dist * 0.0015, self.yaw.to_radians());
            self.target = add(self.target, [-y.sin() * dx * k, y.cos() * dx * k, dy * k]);
        }
        if r.contains_pointer() {
            let wheel = wheel(ui);
            if wheel != 0.0 {
                self.dist = (self.dist * 0.9f64.powf(wheel)).max(0.5);
            }
        }
        if r.has_focus() {
            let k = keys(ui);
            if k != [0.0; 3] {
                let s = (self.dist * 0.04).max(0.05) * if ui.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 } * ui.input(|i| i.stable_dt as f64) * 30.0;
                let y = self.yaw.to_radians();
                let (ahead, right) = ([-y.cos(), -y.sin(), 0.0], [-y.sin(), y.cos(), 0.0]);
                self.target = add(self.target, add(mul(ahead, k[0] * s), add(mul(right, k[1] * s), [0.0, 0.0, k[2] * s])));
                ui.ctx().request_repaint();
            }
        }
        was != (self.target, self.yaw, self.pitch, self.dist)
    }
}
/// Notches of the wheel since the last picture.
pub fn wheel(ui: &Ui) -> f64 {
    ui.input_mut(|i| {
        let mut n = 0.0;
        for e in &i.events {
            if let egui::Event::MouseWheel { unit, delta, .. } = e {
                n += delta.y as f64 / if *unit == egui::MouseWheelUnit::Point { 50.0 } else { 1.0 };
            }
        }
        i.smooth_scroll_delta = egui::Vec2::ZERO;
        n
    })
}
/// W S, D A, E Q held: ahead, to the right, up.
pub fn keys(ui: &Ui) -> [f64; 3] {
    use egui::Key::*;
    ui.input(|i| [(W, S), (D, A), (E, Q)].map(|(a, b)| i.key_down(a) as i32 as f64 - i.key_down(b) as i32 as f64))
}

/// A view of a car or another thing on its grid.
pub struct View {
    id: egui::Id,
    pub eye: Orbit,
    pub wire: bool,
    /// Where the tyres stand.
    pub ground: f64,
    grid: Option<(u64, Arc<Scene>)>,
}
impl View {
    pub fn new(id: &str) -> View {
        View { id: egui::Id::unique(id), eye: Orbit::default(), wire: false, ground: 0.0, grid: None }
    }
    fn grid(&mut self) -> Arc<Scene> {
        let key = self.ground.to_bits();
        if self.grid.as_ref().is_none_or(|g| g.0 != key) {
            let z = self.ground;
            let lines = (-6..7).flat_map(|i| {
                let k = i as f64 * 0.5;
                [[[k, -3.0, z], [k, 3.0, z]], [[-3.0, k, z], [3.0, k, z]]]
            });
            self.grid = Some((key, Arc::new(Scene::of_lines(lines, [0.36, 0.38, 0.42], 1.0, 1.0))));
        }
        self.grid.as_ref().unwrap().1.clone()
    }
    /// Drawn in all the room there is.
    pub fn show(&mut self, ui: &mut Ui, gpu: &Gpu, look: &Look, game: bool, scene: Option<Drawn>) -> egui::Response {
        let (rect, r) = ui.allocate_exact_size(ui.available_size().max(vec2(80.0, 60.0)), Sense::click_and_drag());
        if r.clicked() || r.drag_started() {
            r.request_focus();
        }
        self.eye.steer(ui, &r);
        let mut scenes = vec![Drawn { plain: true, ..Drawn::of(&self.grid()) }];
        let has = scene.is_some();
        scenes.extend(scene);
        let shot = Shot {
            scenes, eye: self.eye.eye((rect.width() / rect.height()) as f64), clear: p().gl, wire: self.wire, game: game && has,
            reflection: look.reflection.clone().filter(|_| game), wide: false,
        };
        paint(ui, gpu, self.id, rect, shot);
        if let Some(e) = gpu.lock().error() {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("OpenGL: {e}"), crate::theme::font(crate::theme::BODY), p().err);
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_eye_sees_its_target_in_the_middle() {
        let mut o = Orbit::default();
        o.whole(Some(([-2.0, -1.0, 0.0], [2.0, 1.0, 1.5])));
        assert_eq!((o.target, o.extent), ([0.0, 0.0, 0.75], 22.25f64.sqrt()));     // the box's diagonal
        let e = o.eye(1.5);
        let [x, y] = e.place(o.target, 1.5).unwrap();
        assert!((x - 0.5).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
        // up is up, and what is behind the eye is not seen
        assert!(e.place([0.0, 0.0, 1.5], 1.5).unwrap()[1] < 0.5);
        assert_eq!(e.place(add(e.at, mul(e.turn[2], 1.0)), 1.5), None);
        // the depth of the near and the far end
        let m = e.matrix(1.0);
        let z = |d: f64| {
            let v = add(e.at, mul(e.turn[2], -d));
            let of = |r: usize| m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r];
            of(2) / of(3)
        };
        assert!((z(e.near) + 1.0).abs() < 1e-6 && (z(e.far) - 1.0).abs() < 1e-6);
    }
    #[test]
    fn a_narrow_picture_sees_as_much_across() {
        let mut o = Orbit::default();
        o.whole(Some(([-2.0, -1.0, 0.0], [2.0, 1.0, 1.5])));
        let x = |a: f64| o.eye(a).place([-2.0, 1.0, 0.0], a).unwrap()[0];
        assert!((x(1.0) - x(0.6)).abs() < 1e-9 && x(2.5) < x(1.5) && x(1.5) < x(1.0) && x(1.0) < 1.0);
    }
    #[test]
    fn a_ray_goes_through_its_place() {
        let mut o = Orbit::default();
        o.whole(Some(([-2.0, -1.0, 0.0], [2.0, 1.0, 1.5])));
        let above = Eye::looking([5.0, 6.0, 90.0], [5.0, 6.0, 0.0], [0.0, 1.0, 0.0], Lens::Metres(40.0), 1.0, 100.0);
        for e in [o.eye(1.7), above] {
            for (x, y) in [(0.5, 0.5), (0.1, 0.8), (0.9, 0.05)] {
                let (from, way) = e.ray(x, y, 1.7);
                let [a, b] = e.place(add(from, mul(way, 12.0)), 1.7).unwrap();
                assert!((a - x).abs() < 1e-9 && (b - y).abs() < 1e-9, "{a} {b} for {x} {y}");
            }
        }
    }
    #[test]
    fn a_line_past_the_eye_is_cut() {
        let e = Eye::looking([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], Lens::Degrees(60.0), 1.0, 100.0);
        assert_eq!(e.clip(&[[11.0, 0.0, 0.0], [-9.0, 0.0, 0.0]])[..2], [[11.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
        assert_eq!(e.clip(&[[-9.0, 0.0, 0.0], [-3.0, 0.0, 0.0]]), Vec::<V3>::new());
    }
    #[test]
    fn a_view_from_above_keeps_metres() {
        let e = Eye::looking([10.0, 20.0, 500.0], [10.0, 20.0, 0.0], [0.0, 1.0, 0.0], Lens::Metres(100.0), 1.0, 1000.0);
        let [x, y] = e.place([110.0, 70.0, 3.0], 2.0).unwrap();
        assert!((x - 0.75).abs() < 1e-9 && (y - 0.25).abs() < 1e-9, "{x} {y}");
    }
}
