//! Underground 1's own look for the car in its garage (Settings > Graphics: Advanced): how U1 (PC, Speed.exe) draws it, read
//! from its files and its code. The shader itself is the window's (view.rs), from fx/car.efx, technique "car".
//!
//! - The lights: the light context builder 0x542e40 (taken because 0x6f3edc is 1): in the frontend (game state 0x77a920 3,
//!   set once FRONTEND\FRONTA.BUN and MU_Garage.fng are up) the seven sky lights of the table at 0x6f3e18 (azimuth,
//!   elevation, grey 0..255; three are lit), turned to vectors by 0x542360 (16-bit angles) and laid in the view's space as
//!   (-y, -z, x): x right, y down, z ahead. There are no world lights in the frontend. Their colours /255, their alpha the
//!   luminance (0.29 r + 0.54 g + 0.17 b), all scaled by 1 - e^-sum (0x542dc0's polynomial) or 2/sum past 2.
//! - The harmonics: each light by 0x541bf0: 0x5416e0 with the light, then again with -0.05 of it from the other side;
//!   0x5416e0 is the irradiance projection with U1's own weights (its y z term takes 0.429043, not twice that). Then
//!   0x541fc0 with its switch 0x735548 off (never written): only the alpha row is scaled, to length 0.8.
//! - The eye: 0x542c20 puts LocalEyePos 2.78 m from the car's centre toward the camera, in the car's space.
//! - The material: GLOBALB's light material (0x135200, floats from +48) as the light pack upload hands it to the shader. That
//!   upload is read from Underground 2's recovered 0x5bd4a0 (the same fields, the same effect parameters); in U1's own binary
//!   it is not found yet. The paint takes the light material its paint part names (attribute 0x6ba02c05: REGPAINTRED ...).
//! - The reflection: U1 draws a cube map of the scene round the car each frame (EnvMapTex). The tool has no such scene; in its
//!   place the car reflects HP2's showroom (CARSELECTENVMAP), looked up as the HP2 frontend's sphere map by the reflection in
//!   the view's space (the user's choice). The strength is U1's.

use std::sync::LazyLock;

use crate::vec3::{V3, div, dot, mul, norm};

/// 0x6f3e18 + 12: the frontend's sky lights that are lit (azimuth, elevation, grey 0..255).
const SKY: [[f64; 3]; 3] = [[40.0, 30.0, 221.82000732421875], [295.0, 15.0, 144.58999633789062], [180.0, 50.0, 67.66000366210938]];
/// 0x6b6348 (= 0x6b634c): LocalEyePos's length.
const EYE_DISTANCE: f64 = 2.7799999713897705;
/// 0x6cccc8, 0x6cccc4, 0x6ccccc: blue, red, green.
const LUMA: [f64; 3] = [0.17000000178813934, 0.28999999165534973, 0.5400000214576721];
/// 0x6cca98: the light from the other side.
const BACK: f64 = -0.05000000074505806;
/// 0x6f3e0c.
const ALPHA_LENGTH: f64 = 0.800000011920929;
/// 0x542dc0's polynomial: 1/p(x)^4 is e^-x.
const EXP: [f64; 7] =
    [1.0, 0.24999868869781494, 0.03125758469104767, 0.002591371303424239, 0.00017156200192403048, 5.430199962574989e-06, 6.906000180606497e-07];

type Colour = [f64; 4];

/// 0x542360's angle: degrees * 65536 truncated, /360 truncated toward zero, as a 16-bit angle.
fn sin_cos(degrees: f64) -> (f64, f64) {
    let a = (degrees * 65536.0) as f32 as i64 / 360 & 0xffff;
    (a as f64 * 9.58738019107841e-05).sin_cos()
}
/// A sky light's way in the view's space: 0x542360(azimuth + 180, 90 - elevation, 1) and the (-y, -z, x) made of it.
fn sky_vector(azimuth: f64, elevation: f64) -> V3 {
    let ((sp, cp), (st, ct)) = (sin_cos(azimuth + 180.0), sin_cos(90.0 - elevation));
    [-(st * sp), -ct, st * cp]
}
/// The garage's lights and their ways in the view's space, scaled as 0x542e40 scales them.
static LIGHTS: LazyLock<Vec<(Colour, V3)>> = LazyLock::new(|| {
    let lights = SKY.map(|[azimuth, elevation, grey]| {
        let (v, c) = (sky_vector(azimuth, elevation), grey / 255.0);
        ([c, c, c, LUMA.iter().map(|l| c * l).sum()], div(v, norm(v)))
    });
    let total: f64 = lights.iter().map(|l| l.0[3]).sum();
    let p: f64 = EXP.iter().enumerate().map(|(k, c)| c * total.powi(k as i32)).sum();
    let scale = if total > 2.0 { 2.0 / total } else { 1.0 - 1.0 / p.powi(4) };
    lights.map(|(c, v)| (c.map(|x| x * scale), v)).into()
});

/// 0x5416e0: a light of colour c from way d added to the ten harmonic vectors.
fn add_light(to: &mut [Colour; 10], c: Colour, [x, y, z]: V3) {
    for (k, c) in c.into_iter().enumerate() {
        let (b, q) = (0.48860299587249756 * c, 1.0925480127334595 * c);
        let up = 0.31539198756217957 * c * (z * z * 3.0 - 1.0);
        let across = 0.4290429949760437 * (0.5462740063667297 * c * (x * x - y * y));
        let of = [
            0.886227011680603 * (0.2820949852466583 * c) - 0.24770799279212952 * up,
            across,
            -across,
            0.7431250214576721 * up,
            0.8580859899520874 * (q * x * y),
            0.8580859899520874 * (q * x * z),
            0.4290429949760437 * (q * y * z),
            1.0233279466629028 * (b * x),
            1.0233279466629028 * (b * y),
            1.0233279466629028 * (b * z),
        ];
        to.iter_mut().zip(of).for_each(|(t, x)| t[k] += x);
    }
}
/// The ten HarmonicCoeff vectors for the garage's lights with the camera turned by view_to_car (its rows: a way in the
/// game's view space, x right, y down, z ahead, to the car's space).
pub fn harmonics(view_to_car: [V3; 3]) -> [Colour; 10] {
    let mut out = [[0.0; 4]; 10];
    for (c, v) in LIGHTS.iter() {
        let d = view_to_car.map(|r| dot(r, *v));
        add_light(&mut out, *c, d);
        add_light(&mut out, c.map(|x| x * BACK), mul(d, -1.0));
    }
    let n = out.iter().map(|c| c[3] * c[3]).sum::<f64>().sqrt();
    if n > 0.0 {
        out.iter_mut().for_each(|c| c[3] *= ALPHA_LENGTH / n);
    }
    out
}
/// LocalEyePos: that far from the car's centre toward the eye (car space).
pub fn eye(at: V3) -> V3 {
    let n = norm(at);
    mul(if n > 0.0 { div(at, n) } else { [1.0, 0.0, 0.0] }, EYE_DISTANCE)
}

/// The shader's material vectors: at the side of the car turned away, and what is added to that where it faces the eye.
pub struct Material {
    pub diffuse: [Colour; 2],
    pub specular: [Colour; 2],
    pub reflection: [Colour; 2],
    pub specular_power: f64,
    pub reflection_power: f64,
}
/// The strip reflects.
pub const REFLECTS: u32 = 0x100;
/// The strip shows its picture too, not only the reflection.
pub const SHOWS: u32 = 0x80;
/// A light material's 28 floats (from +48) and the strip's flags, as the light pack upload makes them.
pub fn material(raw: &[f32; 28], flags: u32, reflect: bool) -> Material {
    let f = raw.map(f64::from);
    // two ends: a strength and its colour each
    let ends = |a: usize, b: usize, k: f64, alpha: [f64; 2]| {
        let of = |i: usize| [f[i + 1] * f[i] * k, f[i + 2] * f[i] * k, f[i + 3] * f[i] * k];
        let (p, q) = (of(a), of(b));
        [[p[0], p[1], p[2], alpha[0]], [q[0] - p[0], q[1] - p[1], q[2] - p[2], alpha[1] - alpha[0]]]
    };
    let none = [[0.0; 4]; 2];
    let reflects = reflect && flags & REFLECTS != 0;
    let shows = !reflects || flags & SHOWS != 0;
    Material {
        diffuse: if shows { ends(0, 4, 1.0, [f[8], f[9]]) } else { none },
        specular: if shows { ends(11, 15, 1.0, [0.0; 2]) } else { none },
        reflection: if reflects { ends(20, 24, 0.5, [0.0; 2]) } else { none },
        specular_power: f[10],
        reflection_power: f[19],
    }
}
