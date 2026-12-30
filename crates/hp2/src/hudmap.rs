//! The map on the HUD. No screen has it as an object: the game's code draws it over the race's HUD, at places and in sizes that
//! are in the code too (TrackMap::InitTrackMapModeInfo). Here it is drawn the same way for the page of the screens, from the
//! game's own pictures: the track's (TRACK<n>_MAP, in the track's file), the dark ground, the frame and the marks (MAPBACK,
//! TRACKMAPFRAME, CAR_MARKER and CAR_MARKERB, START_LINE, BKGBMP, in INGAMEB). Of the marks there is one of each kind along the
//! road, as an example. The PC port can have the map lower (Options > HUD > Minimap Position): its lower edge is then level with the gauges'.

use std::sync::Arc;

use crate::mapcolour::{MARKS, Marks, Pictures};
use crate::pic::Pic;
use crate::screens::Library;

/// One of the maps the game's options have.
#[derive(Debug, PartialEq)]
pub struct Kind {
    pub name: &'static str,
    /// Its middle on the screen of 640 x 480, and the side of its square.
    at: [f64; 2],
    side: f64,
    /// It lies back by this many of 65536 parts of a turn.
    lies: f64,
    /// How much of the track's picture is before the player and behind; none: the whole track stands still.
    view: Option<[f64; 2]>,
    /// A car's mark, of the side; it is turned as the car is on the maps that go with the player.
    mark: f64,
    /// The start line's and a roadblock's: along the road and across.
    line: [f64; 2],
    /// What is seen of it, with a ground and a frame: the middle and the size.
    window: Option<[f64; 4]>,
}
/// How far the eye is from the map.
const EYE: f64 = 200.0;
/// The lower edge of the gauges, where the port has the map end.
const LOW: f64 = 446.0;

static ALONE: [Kind; 3] = [
    Kind { name: "3D", at: [92.0, 228.0], side: 190.0, lies: 65536.0 - 54746.0, view: Some([0.441781, 0.202055]), mark: 0.09589, line: [0.024999, 0.134995], window: Some([92.0, 240.0, 139.0, 91.2864]) },
    Kind { name: "2D", at: [72.0, 243.0], side: 130.0, lies: 0.0, view: Some([0.33, 0.33]), mark: 0.1, line: [0.039982, 0.18498], window: Some([72.0, 243.0, 100.0, 100.0]) },
    Kind { name: "Fixed", at: [79.0, 256.0], side: 130.0, lies: 0.0, view: None, mark: 0.07, line: [0.044977, 0.149972], window: None },
];
static TWO: [Kind; 1] = [Kind { name: "On", at: [83.0, 245.0], side: 130.0, lies: 0.0, view: None, mark: 0.07, line: [0.044977, 0.149972], window: None }];

/// The maps a screen can have: only the HUD of a race has any. The two players' is one for both, across the middle.
pub fn kinds(screen: u32) -> &'static [Kind] {
    match screen {
        0xf1f1f8e5 => &ALONE,
        0xa8eb7af0 | 0x6283be92 => &TWO,
        _ => &[],
    }
}
/// A mark that is on the map only when the player is a policeman, or only when not; none: on both.
pub fn of_the_police(mark: usize) -> Option<bool> {
    match mark {
        COP_PLAYER | PURSUED => Some(true),
        PLAYER_1 | PLAYER_2 | RIVAL | GHOST => Some(false),
        _ => None,
    }
}
/// The port can have this screen's map lower.
pub fn goes_low(screen: u32) -> bool {
    kinds(screen) == ALONE
}

/// A map to be drawn.
#[derive(Clone)]
pub struct Map {
    pub kind: &'static Kind,
    pub pictures: Pictures,
    pub marks: Marks,
    /// The player is a policeman after somebody.
    pub cop: bool,
    pub low: bool,
}
/// A mark on the map: which of MARKS, where on the track's picture, and which way the road goes there.
struct Put {
    which: usize,
    at: [f64; 2],
    way: [f64; 2],
}
impl Map {
    fn down(&self) -> f64 {
        if self.low { LOW - self.kind.place()[3] } else { 0.0 }
    }
    /// Its left, top, right and bottom on the screen.
    pub fn place(&self) -> [f64; 4] {
        let ([x0, y0, x1, y1], d) = (self.kind.place(), self.down());
        [x0, y0 + d, x1, y1 + d]
    }
    /// Whether there is road at each point of the track's picture.
    fn road(&self) -> Vec<bool> {
        let light = |c: [u8; 4]| c[..3].iter().map(|v| *v as u32).sum::<u32>();
        let of = light(self.pictures.road());
        self.pictures.track.pixels().map(|c| c[3] > 200 && light(c) * 10 >= of * 8).collect()
    }
    /// The player: where the road is farthest to the left it goes straight up the picture.
    fn player(&self, road: &[bool]) -> [f64; 2] {
        let (w, h) = (self.pictures.track.w, self.pictures.track.h);
        let first = (0..w).find_map(|x| {
            let on: Vec<usize> = (0..h).filter(|y| road[y * w + x]).collect();
            (!on.is_empty()).then(|| (x, on[on.len() / 2]))
        });
        first.map_or([w as f64 / 2.0, h as f64 / 2.0], |(x, y)| [x as f64 + 1.5, y as f64 + 0.5])
    }
    /// The middle of the road from the player on, a step a point of the picture; back: behind him.
    fn along(&self, road: &[bool], me: [f64; 2], back: bool) -> Vec<[f64; 2]> {
        let (w, h) = (self.pictures.track.w as i64, self.pictures.track.h as i64);
        let mut seen = road.to_vec();
        let mut now: Vec<(i64, i64)> = Vec::new();
        // (its own line of the road, and nothing on the other side of that)
        for x in 0..w {
            let y = me[1] as i64;
            if (x as f64 - me[0]).abs() < 8.0 {
                if std::mem::take(&mut seen[(y * w + x) as usize]) {
                    now.push((x, y));
                }
                let wall = y + if back { -1 } else { 1 };
                if (0..h).contains(&wall) {
                    seen[(wall * w + x) as usize] = false;
                }
            }
        }
        let mut out = vec![me];
        while !now.is_empty() && out.len() < 120 {
            let mut next = Vec::new();
            for (x, y) in now {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (x, y) = (x + dx, y + dy);
                    if (0..w).contains(&x) && (0..h).contains(&y) && std::mem::take(&mut seen[(y * w + x) as usize]) {
                        next.push((x, y));
                    }
                }
            }
            // (where it parts the marks stay on one of the roads)
            let last = *out.last().unwrap();
            next.retain(|(x, y)| (*x as f64 + 0.5 - last[0]).hypot(*y as f64 + 0.5 - last[1]) < 9.0);
            if !next.is_empty() {
                let n = next.len() as f64;
                out.push([next.iter().map(|p| p.0 as f64 + 0.5).sum::<f64>() / n, next.iter().map(|p| p.1 as f64 + 0.5).sum::<f64>() / n]);
            }
            now = next;
        }
        out
    }
    /// One mark of each kind, the lowest first (the layers of TrackMap::Render).
    fn put(&self) -> Vec<Put> {
        let road = self.road();
        let me = self.player(&road);
        let (on, back) = (self.along(&road, me, false), self.along(&road, me, true));
        let two = self.kind == &TWO[0];
        let who: &[(usize, i64)] = match (self.cop, two) {
            (true, _) => &[(START, 64), (ROADBLOCK, 44), (COP, -24), (PURSUED, 22), (COP_PLAYER, 0)],
            (_, true) => &[(START, 66), (ROADBLOCK, 88), (COP, -24), (RIVAL, 44), (PLAYER_2, 22), (PLAYER_1, 0)],
            _ => &[(START, 44), (ROADBLOCK, 60), (COP, -24), (RIVAL, 18), (GHOST, 32), (PLAYER_1, 0)],
        };
        who.iter().filter_map(|&(which, steps)| {
            let line = if steps < 0 { &back } else { &on };
            let k = steps.unsigned_abs() as usize;
            let (at, a, b) = (*line.get(k)?, line[k.saturating_sub(3)], line[(k + 3).min(line.len() - 1)]);
            let d = if steps < 0 { [a[0] - b[0], a[1] - b[1]] } else { [b[0] - a[0], b[1] - a[1]] };
            let long = d[0].hypot(d[1]);
            Some(Put { which, at, way: if steps == 0 || long < 1e-6 { [0.0, -1.0] } else { d.map(|v| v / long) } })
        }).collect()
    }
    pub fn draw(&self, canvas: &mut Pic, lib: &Library, scale: f64) {
        let k = self.kind;
        let picture = |n: &str| lib.pics.hashes.get(n).and_then(|h| lib.pics.shared(*h));
        let (ground, track, frame) = (Some(self.pictures.ground.clone()), Some(self.pictures.track.clone()), picture("TRACKMAPFRAME"));
        let (car, start, block) = (picture(if k.view.is_some() { "CAR_MARKERB" } else { "CAR_MARKER" }), picture("START_LINE"), picture("BKGBMP"));
        let (w, h) = (self.pictures.track.w as f64, self.pictures.track.h as f64);
        let (marks, place) = (self.put(), self.place());
        let me = marks.last().map_or([0.5, 0.5], |m| [m.at[0] / w, m.at[1] / h]);
        let (sin, cos) = (k.lies / 65536.0 * std::f64::consts::TAU).sin_cos();
        // where a point of the track's picture is on the map's own square, whose middle is its 0
        let on_map = |at: [f64; 2]| {
            let at = [at[0] / w, at[1] / h];
            match k.view {
                Some([before, behind]) => [(at[0] - me[0]) / (before + behind), (at[1] - me[1] + before) / (before + behind) - 0.5],
                None => [at[0] - 0.5, at[1] - 0.5],
            }
        };
        let marks: Vec<(&Put, [f64; 2], [f64; 3])> = marks.iter().map(|m| (m, on_map(m.at), MARKS[m.which].times(self.marks[m.which])))
            .filter(|m| m.1.iter().all(|v| v.abs() <= 0.5)).collect();
        let edge = |v: f64, n: usize| ((v * scale).round().max(0.0) as usize).min(n);
        for y in edge(place[1], canvas.h)..edge(place[3], canvas.h) {
            for x in edge(place[0], canvas.w)..edge(place[2], canvas.w) {
                let (sx, sy) = ((x as f64 + 0.5) / scale, (y as f64 + 0.5) / scale);
                let window = [(sx - place[0]) / (place[2] - place[0]), (sy - place[1]) / (place[3] - place[1])];
                // the point of the lying square that is seen there
                let (dx, dy) = (sx - k.at[0], sy - self.down() - k.at[1]);
                let v = dy * EYE / (cos * EYE + dy * sin);
                let far = -v * sin;
                let u = dx * (EYE + far) / EYE;
                let faded = if far > 0.0 { (1.0 - far / (k.side / 1.5)).max(0.0) } else { 1.0 };
                let on = [u / k.side, v / k.side];
                let of_track = match k.view {
                    Some([before, behind]) => [me[0] + on[0] * (before + behind), me[1] + (on[1] + 0.5) * (before + behind) - before],
                    None => [on[0] + 0.5, on[1] + 0.5],
                };
                let mut put = |p: &Option<Arc<Pic>>, at: [f64; 2], colour: [f64; 3], much: f64| if let Some(p) = p {
                    over(canvas, x, y, sample(p, at), colour, much);
                };
                if k.window.is_some() {
                    put(&ground, window, PLAIN, 1.0);
                }
                if on[0].abs() <= 0.5 && on[1].abs() <= 0.5 {
                    put(&track, of_track, PLAIN, faded);
                }
                for (m, at, colour) in &marks {
                    let d = [on[0] - at[0], on[1] - at[1]];
                    let is_line = matches!(m.which, START | ROADBLOCK);
                    let way = if is_line || k.view.is_some() { m.way } else { [0.0, -1.0] };
                    // along the road, and to its right
                    let (ahead, right) = (d[0] * way[0] + d[1] * way[1], d[1] * way[0] - d[0] * way[1]);
                    let (p, size) = if is_line { (if m.which == START { &start } else { &block }, k.line) } else { (&car, [k.mark; 2]) };
                    put(p, [0.5 - right / size[1], 0.5 + ahead / size[0]], *colour, faded);
                }
                if k.window.is_some() {
                    put(&frame, window, PLAIN, 1.0);
                }
            }
        }
    }
}
impl Kind {
    fn place(&self) -> [f64; 4] {
        let [x, y, w, h] = self.window.unwrap_or([self.at[0], self.at[1], self.side, self.side]);
        [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0]
    }
}

const PLAIN: [f64; 3] = [1.0; 3];
/// Places in MARKS.
const PLAYER_1: usize = 0;
const PLAYER_2: usize = 1;
const COP_PLAYER: usize = 2;
const RIVAL: usize = 3;
const COP: usize = 4;
const GHOST: usize = 5;
const START: usize = 6;
const PURSUED: usize = 7;
const ROADBLOCK: usize = 8;

/// The picture between its points; nothing outside of it.
fn sample(p: &Pic, at: [f64; 2]) -> [f64; 4] {
    if at.iter().any(|t| !(0.0..=1.0).contains(t)) {
        return [0.0; 4];
    }
    let (x, y) = (at[0] * p.w as f64 - 0.5, at[1] * p.h as f64 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let point = |dx: f64, dy: f64| p.at((x.floor() + dx).clamp(0.0, p.w as f64 - 1.0) as usize, (y.floor() + dy).clamp(0.0, p.h as f64 - 1.0) as usize);
    let four = [(point(0.0, 0.0), (1.0 - fx) * (1.0 - fy)), (point(1.0, 0.0), fx * (1.0 - fy)), (point(0.0, 1.0), (1.0 - fx) * fy), (point(1.0, 1.0), fx * fy)];
    std::array::from_fn(|i| four.iter().map(|(c, k)| c[i] as f64 * k).sum())
}
fn over(canvas: &mut Pic, x: usize, y: usize, c: [f64; 4], colour: [f64; 3], much: f64) {
    let (at, a) = ((y * canvas.w + x) * 4, (c[3] / 255.0 * much).min(1.0));
    if a > 0.0 {
        for i in 0..3 {
            let was = canvas.px[at + i] as f64;
            canvas.px[at + i] = (was + ((c[i] * colour[i]).min(255.0) - was) * a).round() as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn where_the_map_is() {
        let nothing = Arc::new(Pic::plain(4, 4, [0; 4]));
        let pictures = Pictures { track: nothing.clone(), ground: nothing };
        let map = |n: usize, low| Map { kind: &ALONE[n], pictures: pictures.clone(), marks: [[0; 3]; 9], cop: false, low };
        let near = |a: [f64; 4], b: [f64; 4]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05), "{a:?} {b:?}");
        near(map(0, false).place(), [22.5, 194.4, 161.5, 285.6]);
        near(map(1, false).place(), [22.0, 193.0, 122.0, 293.0]);
        near(map(2, false).place(), [14.0, 191.0, 144.0, 321.0]);
        assert!((0..3).all(|n| (map(n, true).place()[3] - 446.0).abs() < 1e-9));
        near(map(0, true).place(), [22.5, 354.7, 161.5, 446.0]);
        assert!(kinds(0xae0f8aa1).is_empty() && goes_low(0xf1f1f8e5) && !goes_low(0xa8eb7af0) && !goes_low(0));
    }
}
