"""The port's Hood Camera: where its eye goes on a car, from the car's own body.

The rule of tools/recomp/make_hoodcam.py (which writes the port's table with it), here so the car viewer can show the view:
the windscreen's foot is found on the body's top along its length; the eye goes `back` metres behind it, over the glass, as
low as the near plane lets the lens see the body whole (no part of it nearer than the near plane in the picture).
Lens: the port's units, 65536 a turn across a 4:3 picture; a wider picture keeps the 4:3 height (more at the sides).
Angle: down, 65536 a turn. Lag: metres behind the car's middle (ahead is negative). Height: metres up in the body's own frame.
"""
import math

import hp2car
from hp2i18n import tr

STEP = 0.05                 # the top's bins along x, metres
ANGLE = 700                 # down: half the bumper POV's 1400
LENS = 13020                # the views behind the car's
NEAR = 0.5 + 0.08           # the port's near plane for the hood, with room
BACK = 0.60                 # behind the windscreen's foot


# Each car's own numbers, set by the user in the car viewer (2026-12-04): (behind the windscreen m, higher m, looking down
# degrees, lens degrees across 16:9). A car not here has the rule's: BACK, 0, ANGLE, LENS.
SETTINGS = {
    "VIPERGTS": (0.00, 0.00, 3.3, 105),
    "VAUXHALL": (0.40, 0.00, 3.8, 106),
    "OPEL": (0.40, 0.00, 3.8, 106),
    "TS50": (0.45, 0.02, 3.8, 100),
    "SPIDER": (0.30, 0.00, 9.3, 110),
    "MUSTANG": (0.20, 0.00, 3.8, 100),
    "MUSTANGCOP": (0.20, 0.00, 3.8, 100),
    "MURCIELAGO": (0.00, 0.00, 3.8, 116),
    "LAMBOCOP": (0.00, 0.00, 3.8, 116),
    "MCLAREN": (0.00, 0.00, 3.8, 108),
    "MCLARENLM": (0.00, 0.00, 3.8, 108),
    "JAGUAR": (0.30, 0.00, 7.8, 98),
    "HOLDEN": (0.30, 0.00, 3.8, 100),
    "BMWZ8": (0.30, 0.00, 3.8, 88),
    "BMWM5": (0.40, 0.00, 3.8, 92),
    "BMWM5COP": (0.40, 0.00, 3.8, 92),
    "911TURBO": (0.30, 0.00, 3.8, 95),
}


def settings(car):
    """(back, up, down degrees, lens degrees across 16:9) of a car: its own, or the rule's."""
    return SETTINGS.get(car.upper(), (BACK, 0.0, ANGLE / 65536 * 360, across(LENS)))


def numbers(mid, wide, car):
    """(lag, height, angle, lens, how) of a car by its settings: the port's units (angle and lens 65536 a turn)."""
    back, up, down, lens_deg = settings(car)
    lens = round(lens_of(lens_deg))
    angle = round(down / 360 * 65536)
    lag, height, _, how = place(mid, wide, back=back, lens=lens, angle=angle)
    if lag is None:
        return None, None, None, None, how
    if car.upper() in SETTINGS:
        how += tr('; own: %.2f m back, %+.2f m, %.1f deg down, %d deg across 16:9') % (back, up, down, lens_deg)
    return lag, round(height + up, 3), angle, lens, how


def half_height(lens):
    """Half the picture's height (radians) for a lens across 4:3; the same on any wider picture."""
    return math.atan(math.tan(lens / 65536 * math.pi) * 0.75)


def across(lens, aspect=16 / 9):
    """The lens in degrees across a picture of that aspect."""
    return math.degrees(2 * math.atan(math.tan(half_height(lens)) * aspect))


def lens_of(degrees, aspect=16 / 9):
    """The port's lens for so many degrees across a picture of that aspect."""
    tv = math.tan(math.radians(degrees) / 2) / aspect
    return math.atan(tv / 0.75) / math.pi * 65536


def body_of(geo, car):
    return hp2car._solid(geo, car + '_A') or hp2car._lod_solid(geo, car, 'A')


def tops(geo, car):
    """({bin: highest z} near the middle (|y| < 0.3 m), the same across the fenders (|y| < 0.7 m)) of the A body."""
    body = body_of(geo, car.upper())
    mid, wide = {}, {}
    if body is None:
        return mid, wide
    n = 10
    for s in body.strips:
        v = [p.pos for p in s.verts]
        for a, b, c in s.triangles():
            A, B, C = v[a], v[b], v[c]
            for i in range(n + 1):
                for j in range(n + 1 - i):
                    u, w = i / n, j / n
                    t = 1 - u - w
                    x = A[0] * t + B[0] * u + C[0] * w
                    y = A[1] * t + B[1] * u + C[1] * w
                    z = A[2] * t + B[2] * u + C[2] * w
                    if abs(y) >= 0.7:
                        continue
                    k = round(x / STEP)
                    if z > wide.get(k, -9):
                        wide[k] = z
                    if abs(y) < 0.3 and z > mid.get(k, -9):
                        mid[k] = z
    return mid, wide


def place(mid, wide, back=BACK, lens=LENS, angle=ANGLE, near=NEAR):
    """(lag, height, angle, how) of the eye; lag None when the car has no hood to see."""
    if not mid:
        return None, None, None, 'no body'
    pitch = angle / 65536.0 * 2 * math.pi
    half_v = half_height(lens)
    front = max(mid)
    # the top's upper outline: a bin's highest with its neighbours' (gaps and seams in the mesh are filled)
    z = lambda k: max((mid[j] for j in range(k - 1, k + 2) if j in mid), default=-9.0)
    # The foot: going back from 0.6 m behind the nose to the middle (on every car the foot is ahead of it), the first place where
    # the top climbs at 0.4 m a metre or more (over 0.2 m) and goes on climbing (0.1 m over the next 0.3 m), on the outer skin only
    # (no lower than 90 % of the highest top ahead of it: an open car's seats are not it). A smooth car (McLaren, Murcielago) has
    # no bend between the hood and the glass, only the steeper slope.
    start = front - round(0.6 / STEP)
    base = None
    for k in range(start, -1, -1):
        zk = z(k)
        if zk < 0.9 * max(z(j) for j in range(k, start + 1)):
            continue
        if (z(k - 2) - z(k + 2)) / (4 * STEP) >= 0.4 and z(k - 6) - zk >= 0.10:
            base = k
            break
    roof = max(z(k) for k in mid)
    if base is None:
        return None, None, None, 'no windscreen'
    if z(base) > 0.85 * roof:           # a bus, a van: the front is the windscreen, no hood to see
        return None, None, None, tr('no hood (foot %.2f m up, roof %.2f m)') % (z(base), roof)
    xe = base * STEP - 0.05 - back
    ze = max(z(round(xe / STEP)), z(base)) + 0.05
    cp, sp = math.cos(pitch), math.sin(pitch)
    while ze < 3.0:
        ok = True
        for k, top in wide.items():
            dx = k * STEP - xe
            if dx <= 0:
                continue
            below = math.atan2(ze - top, dx)          # how far below the horizon the point is seen
            if below < pitch + half_v and dx * cp + (ze - top) * sp < near:
                ok = False
                break
        if ok:
            break
        ze += 0.01
    return (-round(xe, 3), round(ze, 3), angle, tr('foot %.2f m ahead, %.2f m up') % (base * STEP, z(base)))
