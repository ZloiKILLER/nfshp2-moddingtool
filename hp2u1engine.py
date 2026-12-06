"""Underground's engine sound made into an HP2 engine bank (Experimental).

Underground (Speed.exe, PC 1.4) plays a car's engine from two .abk files, Sound\\CAR_<c>\\ENG_UG_<u>\\C<c>U<u>_M0_ENG_MB.abk
and ..._EXH_MB.abk: c is the car's sound class (CLASS below: the table at 0x6f8100 through the switch at 0x520320, by
the car's record number), u the engine upgrade (0 stock). Each file holds four looping 16-bit PCM samples at 22050 Hz
(the PT header's default, 0x655c19; class 1's at 32000 Hz, in the header), samples 0/1 the coast loops low/high, 2/3 the
load loops low/high, and a patch: x86
code from 0xa8 that each tick calls Speed.exe's node evaluators (table 0x6e9ae8) on a stream of node descriptors and
stores their results into later nodes. Run here in Python (Patch): its inputs are the stream's 0x38 and 0x3c (engine rpm
* 0.1024 clamped 0..1024, written at 0x52bfc2 from the physics' rpm), 0x40/0x44 (throttle 0..1024), 0x48/0x4c (master
volumes 0..0x7fff); its outputs the four voices' pitch (1/4096 of the sample's rate) and volume (0..0x7fff).

HP2 (PlayerEngineSound) plays twelve looping samples of the car's bank (CarType +816 the bank, +854 the samples'
prefix): load/coast x engine/exhaust x three rpm bands (NAMES). Their volumes come from SOUND\\ENGINE.LTB (load) and
ENGINE.CTB (coast), one 0..127 curve per band over idx = min(440, 440 * rpm / MaxRPM); the camera chooses engine or
exhaust. Pitch in cents over the patch's rate = bias + detune[voice] + ((n - 64) * scale >> 6), n = idx * 127 / 440
(CarType +868 scale, +870 bias, +872 12 detunes, +896 12 gains).

The bank made: each HP2 voice plays the Underground loop of its kind (ENG for engine, EXH for exhaust; low for lo/id,
high for hi, md the one Underground plays louder over md's window). The loops are in the bank once each (at most eight;
the voices that play the same loop point at the same data, as a patch is only an offset), at their own rate, rounded to
whole ADPCM frames round the loop; resampled lower only if they pass the sound memory's room (engine_room). Scale and
the detunes fitted (weighted least squares, by HP2's own volume curves, over idle..MaxRPM) to Underground's pitch at the
same rpm: what the PS2 plays, HP2's line in cents against Underground's line in ratio (off by about a semitone). The
port plays Underground's own pitch: SOUND\\<bank>.PIT, cents per voice every 10 rpm, taken by PlayerEngineSound::
UpdateEngine (recomp/runtime/enginepitch.cpp). The gains so each voice is as loud as the replaced car's voice in the same
place; the horn the replaced car's.
"""

import os
import struct

import numpy as np

# the car's sound class by its record (GLOBALB 0x34600 order: the car's number the game switches on)
CLASS = {"GOLF": 2, "FOCUS": 0, "MIATA": 0, "NEON": 0, "CIVIC": 0, "PEUGOT": 0, "CELICA": 2, "ECLIPSE": 2, "RX7": 1,
         "SUPRA": 3, "S2000": 2, "RSX": 2, "IMPREZA": 3, "LANCER": 2, "INTEGRA": 2, "TIBURON": 3, "350Z": 1,
         "SENTRA": 0, "240SX": 2, "SKYLINE": 1}
RATE = 22050
RPM_SCALE = 0.1024
NAMES = ["lelo", "lemd", "lehi", "lxlo", "lxmd", "lxhi", "ceid", "cemd", "cehi", "cxid", "cxmd", "cxhi"]
# Underground's samples: coast low, coast high, load low, load high
COAST_LO, COAST_HI, LOAD_LO, LOAD_HI = 0, 1, 2, 3
# the record's engine sound fields
BANK, BANK_LEN, PREFIX, PREFIX_LEN, SCALE, BIAS, DETUNE, GAINS = 816, 32, 854, 8, 868, 870, 872, 896
FIELDS_END = GAINS + 48
FRAME, SAMPLES = 16, 28
# The sound memory in a race (LoadSoundRegionsInGame 0x1ae798, bSnd_Debug_PrintMemoryMap 0x2664b0): two stream buffers of
# 128 KB at its top (0x1c0000..0x1fffff); from 0x5010 up the resident COMMON bank, INGAME, the track's bank
# (CurrentTrackInfo +132), then the players' engine banks, two in a split screen (one bank when both drive the same car).
# The port's sound memory is the same 2 MB.
SPU_TOP, SPU_START, SPU_MARGIN = 0x1c0000, 0x5010, 32 << 10
SHARED_BANKS = ("COMMON", "INGAME", "FRONTEND")
# the port's pitch table: cents per voice every PIT_STEP rpm from 0
PIT_MAGIC, PIT_STEP, PIT_POINTS = b"HP2P", 10, 1001      # 0..10000 rpm, Underground's own step (its input is rpm * 0.1024)


def engine_room(data):
    """Bytes an engine bank may take: half of what a race leaves on the largest track, less a margin."""
    import hp2sound as snd
    paths = snd.bank_paths(data)
    engines = set(snd.engine_banks(data))

    def size(n):
        return os.path.getsize(paths[n][1]) if n in paths and os.path.exists(paths[n][1]) else 0
    tracks = [size(n) for n in paths if n not in engines and n not in SHARED_BANKS
              and not n.startswith(("NEWE", "U1E"))]
    used = SPU_START + size("COMMON") + size("INGAME") + max(tracks, default=0)
    return (SPU_TOP - used) // 2 - SPU_MARGIN


# ---- the .abk ----------------------------------------------------------------------------------------------------------

def _pt(b, o):
    """An EA PT header: {key: value} (big-endian values)."""
    if b[o:o + 4] != b"PT\0\0":
        raise ValueError("no PT header at %x" % o)
    o += 4
    out = {}
    while True:
        t = b[o]
        o += 1
        if t == 0xFF:
            return out
        if t in (0xFC, 0xFD, 0xFE):
            continue
        n = b[o]
        o += 1
        out.setdefault(t, int.from_bytes(b[o:o + n], "big"))
        o += n


def loops(b):
    """The bank's samples in order, (int16 array, rate) each: its BNKl table's entries that are PT headers."""
    o = b.find(b"BNKl")
    if o < 0:
        raise ValueError("no BNKl")
    out = []
    for i in range(16):
        x = struct.unpack_from("<I", b, o + 12 + 4 * i)[0]
        p = o + 12 + 4 * i + x
        if x and b[p:p + 4] == b"PT\0\0":
            h = _pt(b, p)
            if h.get(0xa0, 8) != 8 or h.get(0x83, 0) != 0:
                raise ValueError("a sample not 16-bit PCM")
            out.append((np.frombuffer(b, "<i2", h[0x85], o + h[0x88]).copy(), int(h.get(0x84, RATE))))
        elif out:
            break
    return out


def _program(b):
    """The patch's x86 as ops: ('call', type, desc), ('store', off), ('load', off), ('addm', off); esi from the node
    stream's start. Only the forms the patches use."""
    ops, esi, p = [], 0, 0xa8
    while True:
        op = b[p]
        if op == 0x56 or op == 0x5e:                                # push / pop esi
            p += 1
        elif op == 0xc3:
            return ops
        elif op == 0x8b and b[p + 1] == 0x74 and b[p + 2] == 0x24:  # mov esi, [esp + x]
            p += 4
        elif op == 0x83 and b[p + 1] in (0xc6, 0xc4):               # add esi / esp, imm8
            if b[p + 1] == 0xc6:
                esi += struct.unpack_from("<b", b, p + 2)[0]
            p += 3
        elif op == 0xe8:
            ops.append(("call", struct.unpack_from("<i", b, p + 1)[0], esi))
            p += 5
        elif op in (0x89, 0x8b, 0x03):                              # mov [esi+d], eax / mov eax, [esi+d] / add eax
            m = b[p + 1]
            if m & 0x3f != 0x06:
                raise ValueError("patch code: %02x %02x at %x" % (op, m, p))
            mod = m >> 6
            if mod == 0:
                d, n = 0, 2
            elif mod == 1:
                d, n = struct.unpack_from("<b", b, p + 2)[0], 3
            else:
                d, n = struct.unpack_from("<i", b, p + 2)[0], 6
            ops.append(({0x89: "store", 0x8b: "load", 0x03: "addm"}[op], esi + d))
            p += n
        else:
            raise ValueError("patch code: %02x at %x" % (op, p))


PTR = 0x40000000
DT = 1000.0 / 60


class Patch:
    """The patch with its own memory (the file, its data pointers made PTR + file offset)."""

    def __init__(self, b, _cache={}):
        key = id(b)
        if key not in _cache or _cache[key][0] is not b:
            ops = _program(b)
            mem = bytearray(b)
            t2 = struct.unpack_from("<I", b, 0x34)[0]
            for k in range(struct.unpack_from("<I", b, t2)[0]):
                off = struct.unpack_from("<I", b, t2 + 4 + 4 * k)[0]
                struct.pack_into("<I", mem, off, (struct.unpack_from("<I", mem, off)[0] + PTR) & 0xffffffff)
            first = struct.unpack_from("<I", b, t2 + 4)[0]
            d = next(op[2] for op in ops if op[0] == "call" and op[1] == 0xf)
            _cache[key] = (b, ops, bytes(mem), first - d)
        _, self.ops, mem, self.base = _cache[key]
        self.mem = bytearray(mem)
        self.voices = {}

    def i(self, o):
        return struct.unpack_from("<i", self.mem, self.base + o)[0]

    def u(self, o):
        return struct.unpack_from("<I", self.mem, self.base + o)[0]

    def f(self, o):
        return struct.unpack_from("<f", self.mem, self.base + o)[0]

    def seti(self, o, v):
        struct.pack_into("<I", self.mem, self.base + o, int(v) & 0xffffffff)

    def setf(self, o, v):
        struct.pack_into("<f", self.mem, self.base + o, v)

    def byte(self, o):
        return self.mem[self.base + o]

    def table(self, ptr):
        t = ptr - PTR
        kind, count = self.mem[t], struct.unpack_from("<H", self.mem, t + 2)[0]
        lo, hi = struct.unpack_from("<ii", self.mem, t + 4)
        scale = struct.unpack_from("<f", self.mem, t + 12)[0]
        vals = struct.unpack_from("<%d%s" % (count, {2: "h", 1: "b"}.get(kind, "i")), self.mem, t + 16)
        return lo, hi, scale, vals

    def node(self, t, d):
        i, f = self.i, self.f
        if t == 0x0:
            v = i(d + 0x10)
            self.seti(d + 0x10, 0)
            return v
        if t == 0x1:
            return i(d + 0x14)
        if t == 0x4:
            return 0
        if t == 0xa:
            x = i(d + 0x14)
            if x < i(d) or i(d + 4) < x:
                if i(d + 8) <= x <= i(d + 12):
                    self.mem[self.base + d + 0x10] = 0
            elif self.byte(d + 0x10) == 0:
                self.mem[self.base + d + 0x10] = 1
                self.mem[self.base + d + 0x11] = 1
                return 1
            self.mem[self.base + d + 0x11] = 0
            return 0
        if t == 0xd:
            return int(any(i(d + 4 + 4 * k) for k in range(self.byte(d))))
        if t == 0xf:
            x = i(d + 12)
            if x != i(d + 4):
                self.seti(d + 4, x)
                lo, hi, scale, vals = self.table(self.u(d))
                x = min(max(x, lo), hi) - lo
                if scale == 1.0:
                    out = vals[x]
                else:
                    k = int(round(x * scale - 0.5))
                    k1 = min(k + 1, len(vals) - 1)
                    out = int(round((vals[k1] - vals[k]) * (x * scale - k) + vals[k]))
                self.seti(d + 8, out)
            return i(d + 8)
        if t == 0x11:
            n, k = self.byte(d), i(d + 4)
            return i(d + 4 + 4 * k) if 0 < k <= n else 0
        if t == 0x19:
            a, c = i(d), i(d + 4)
            return int(a / c) if c else 0
        if t == 0x1e:
            return min(sum(i(d + 8 + 4 * k) for k in range(self.byte(d))), i(d + 4))
        if t == 0x1f:
            return max(i(d), i(d + 4) - i(d + 8))
        if t == 0x23:
            return int(round(float(i(d + 8)) * float(i(d + 4)) * f(d)))
        if t == 0x24:
            return i(d) + i(d + 4)
        if t == 0x21:
            return min(i(d), i(d + 4))
        if t == 0x22:
            return max(i(d), i(d + 4))
        if t == 0x1d:
            cur, target = f(d), float(i(d + 0x18))
            if target == cur:
                return i(d + 0x18)
            if i(d + 0x18) != i(d + 8) or i(d + 0x10) != i(d + 12):
                self.seti(d + 8, i(d + 0x18))
                self.seti(d + 12, i(d + 0x10))
                if i(d + 0x10) < 1:
                    self.setf(d, target)
                    return i(d + 0x18)
                self.setf(d + 4, (target - cur) / i(d + 0x10) * DT * 0.000244140625)
            step = f(d + 4)
            v = i(d + 0x14) * step + cur
            if (step < 0 and v < target) or (step >= 0 and v > target):
                v = target
            self.setf(d, v)
            return int(round(v))
        if t == 0x1c:
            period = i(d + 8)
            if period <= 0:
                return 0
            amp, mode, ph = float(i(d + 12)), self.byte(d), f(d + 4)
            while ph >= 1.0:
                ph -= 1.0
            if mode == 0:
                out = np.sin(2 * np.pi * ph) * amp
            elif mode == 1:
                out = amp if ph >= 0.5 else 0.0
            elif mode == 2:
                out = amp * ph
            else:
                out = 2 * amp * (1 - ph if ph >= 0.5 else ph)
            self.setf(d + 4, ph + DT / period)
            return int(round(out))
        if t == 0x1b:
            n = self.byte(d + 0xe)
            params = {}
            for k in range(n):
                params.setdefault(self.byte(d + 0x1c + 12 * k), self.i(d + 0x1c + 12 * k + 8))
            self.voices[i(d + 0x14)] = params
            s = i(d + 0x18)
            return 0 if s < 0 else min(s, 2)
        raise ValueError("patch node type %x" % t)

    def tick(self):
        eax = 0
        for op in self.ops:
            if op[0] == "call":
                eax = self.node(op[1], op[2]) & 0xffffffff
            elif op[0] == "store":
                self.seti(op[1], eax)
            elif op[0] == "load":
                eax = self.u(op[1])
            else:
                eax = (eax + self.u(op[1])) & 0xffffffff

    def run(self, rpm, throttle=1.0, ticks=4):
        """{sample: {param kind: value}} after `ticks` ticks at rpm and throttle (0..1)."""
        x = min(max(int(round(rpm * RPM_SCALE)), 0), 1024)
        for _ in range(ticks):
            for o in (0x38, 0x3c):
                self.seti(o, x)
            for o in (0x40, 0x44):
                self.seti(o, int(round(throttle * 1024)))
            for o in (0x48, 0x4c):
                self.seti(o, 0x7fff)
            self.tick()
        return self.voices


def pitches(b, rpms):
    """{sample: array of its pitch (ratio of its rate) at each rpm}."""
    out = {}
    cache = {}
    for k, r in enumerate(rpms):
        x = min(max(int(round(r * RPM_SCALE)), 0), 1024)
        if x not in cache:
            cache[x] = {s: p.get(0, 0) / 4096.0 for s, p in Patch(b).run(r).items()}
        for s, v in cache[x].items():
            out.setdefault(s, np.zeros(len(rpms)))[k] = v
    return out


def volumes(b, rpm, throttle):
    """{sample: volume 0..1} once settled at rpm and throttle."""
    return {s: p.get(2, 0) / 32767.0 for s, p in Patch(b).run(rpm, throttle, ticks=200).items()}


# ---- HP2's side ---------------------------------------------------------------------------------------------------------

def crossfades(data):
    """{voice index 0..11: its volume curve (441 values 0..127)} from SOUND\\ENGINE.LTB and ENGINE.CTB."""
    out = {}
    for f in ("ENGINE.LTB", "ENGINE.CTB"):
        b = open(os.path.join(data, "SOUND", f), "rb").read()
        if b[:4] != b"CRDl":
            raise ValueError("%s: not an engine table" % f)
        nums = struct.unpack_from("<8b", b, 0x20)
        for slot, num in enumerate(nums):
            if num < 0:
                continue
            rel = struct.unpack_from("<I", b, 0x128 + 4 * slot)[0]
            if not rel:
                continue
            at = 0x128 + 4 * slot + rel
            out[num] = np.frombuffer(b, np.uint8, 441, at).astype(np.float64)
    return out


def _cyclic(pcm, n):
    """A loop resampled round to n samples (it still loops without a seam)."""
    m = len(pcm)
    if n == m:
        return pcm.astype(np.int16)
    x = np.arange(n) * (m / n)
    ext = np.concatenate([pcm, pcm[:1]]).astype(np.float64)
    return np.clip(np.round(np.interp(x, np.arange(m + 1), ext)), -32768, 32767).astype(np.int16)


def _rms(pcm):
    return float(np.sqrt(np.mean(np.asarray(pcm, np.float64) ** 2))) if len(pcm) else 0.0


def donor_bank_paths(root, car, upgrade=0):
    """(ENG path, EXH path, class) of an Underground car's engine, or None."""
    import hp2donor as dn
    c = CLASS.get(car.upper())
    if c is None:
        return None
    d = dn._ci(root, "Sound")
    d = dn._ci(d, "CAR_%d" % c) if d else None
    d = dn._ci(d, "ENG_UG_%d" % upgrade) if d else None
    if not d:
        return None
    eng = dn._ci(d, "C%dU%d_M0_ENG_MB.abk" % (c, upgrade))
    exh = dn._ci(d, "C%dU%d_M0_EXH_MB.abk" % (c, upgrade))
    return (eng, exh, c) if eng and exh else None


def build(data, target_raw, root, car, upgrade=0, log=print):
    """(bank name, msh, msb, {offset: bytes} for the car record, the port's pitch table) of the donor's engine for the
    target's record (its MaxRPM, IdleRPM, bank and gains as they are in target_raw), or None."""
    import hp2sound as snd
    paths = donor_bank_paths(root, car, upgrade)
    if paths is None:
        log("engine sound: %s has no Underground engine bank, %s's stays" % (car, target_raw[:32].split(b"\0")[0]
                                                                              .decode("latin-1")))
        return None
    eng_path, exh_path, c = paths
    banks = {"e": open(eng_path, "rb").read(), "x": open(exh_path, "rb").read()}
    samples = {k: loops(b) for k, b in banks.items()}
    if any(len(s) < 4 for s in samples.values()):
        log("engine sound: %s's bank has fewer than four loops, not taken" % car)
        return None
    idle, maxrpm = struct.unpack_from("<f", target_raw, 688)[0], struct.unpack_from("<f", target_raw, 696)[0]
    fades = crossfades(data)
    idx = np.arange(441)
    rpm = idx / 440.0 * maxrpm
    n = (idx * 127 * 0.0022727272007614374).astype(np.int64)
    reach = (rpm >= idle * 0.9).astype(np.float64)

    # which Underground loop each HP2 voice plays
    choice = {}
    for v, name in enumerate(NAMES):
        mic = name[1]
        load = name[0] == "l"
        lo, hi = (LOAD_LO, LOAD_HI) if load else (COAST_LO, COAST_HI)
        band = name[2:]
        if band in ("lo", "id"):
            choice[v] = (mic, lo)
        elif band == "hi":
            choice[v] = (mic, hi)
        else:
            w = fades[v] * reach
            centre = float((w * rpm).sum() / w.sum()) if w.sum() else maxrpm / 2
            vol = volumes(banks[mic], centre, 1.0 if load else 0.0)
            choice[v] = (mic, lo if vol.get(lo, 0) >= vol.get(hi, 0) else hi)

    # pitch: scale and the twelve detunes by weighted least squares over the reachable rpm
    curves = {k: pitches(b, rpm) for k, b in banks.items()}
    rows, rhs, wts = [], [], []
    for v in range(12):
        mic, s = choice[v]
        ratio = curves[mic].get(s)
        if ratio is None:
            raise ValueError("%s: no voice plays sample %d" % (car, s))
        w = fades[v] * reach
        for k in np.nonzero((w > 0) & (ratio > 0))[0]:
            row = np.zeros(13)
            row[0] = (n[k] - 64) / 64.0
            row[1 + v] = 1.0
            rows.append(row)
            rhs.append(1200.0 * np.log2(ratio[k]))
            wts.append(w[k])
    A, y, W = np.array(rows), np.array(rhs), np.sqrt(np.array(wts))
    sol = np.linalg.lstsq(A * W[:, None], y * W, rcond=None)[0]
    scale = int(round(sol[0]))
    det = [int(round(x)) for x in sol[1:]]
    errs = []
    for v in range(12):
        mic, s = choice[v]
        w = fades[v] * reach
        ks = np.nonzero(w > 0)[0]
        got = det[v] + ((n[ks] - 64) * scale >> 6)
        want = 1200.0 * np.log2(np.maximum(curves[mic][s][ks], 1e-6))
        errs.append(float(np.average(np.abs(got - want), weights=w[ks])) if len(ks) else 0.0)

    # the bank: the replaced car's bank for names, levels and its horn
    tname = target_raw[BANK:BANK + BANK_LEN].split(b"\0")[0].decode("latin-1").upper()
    tprefix = target_raw[PREFIX:PREFIX + PREFIX_LEN].split(b"\0")[0].decode("latin-1")
    tbank = snd.load_bank(data, tname)
    by_name = {p.name.upper(): p for p in tbank.patches}
    tgains = struct.unpack_from("<12f", target_raw, GAINS)
    horn = by_name.get((tprefix + "Horn").upper())
    horn_bytes = len(tbank.audio[horn.index]) + FRAME if horn else 0

    # each loop once, at its own rate; all of them resampled lower by one factor if they pass the room
    keys = sorted(set(choice.values()))
    room = engine_room(data)

    def frames(n):
        return (n + SAMPLES - 1) // SAMPLES * FRAME + 2 * FRAME     # the lead-in frame and the alignment
    whole = sum(frames(len(samples[m][s][0])) for m, s in keys)
    factor = min(1.0, (room - horn_bytes) / float(whole)) if whole else 1.0
    loop_pcm, loop_rate, loop_audio = {}, {}, {}
    for m, s in keys:
        src, src_rate = samples[m][s]
        size = max(SAMPLES, int(round(len(src) * factor / SAMPLES)) * SAMPLES)
        pcm = _cyclic(src, size)
        loop_pcm[m, s] = pcm
        loop_rate[m, s] = int(round(src_rate * size / len(src)))
        loop_audio[m, s] = snd.set_flags(snd.encode_mono(pcm), True)
    msb = bytearray()
    loop_at = {}
    for k in keys:
        msb += bytes((-len(msb)) & 15)
        loop_at[k] = len(msb)
        msb += loop_audio[k]

    prefix = "U%d%d" % (c, upgrade)
    recs, gains = [], []
    for v, name in enumerate(NAMES):
        k = choice[v]
        tp = by_name.get((tprefix + name).upper())
        if tp is None:
            raise ValueError("%s has no %s%s" % (tname, tprefix, name))
        raw = bytearray(tp.raw)
        raw[0:32] = (prefix + tp.name[len(tprefix):]).encode("latin-1").ljust(32, b"\0")
        struct.pack_into("<H", raw, 34, loop_rate[k])
        struct.pack_into("<I", raw, 40, loop_at[k])
        recs.append(bytes(raw))
        theirs = _rms(tbank.pcm([tp.index])[:, 0])
        ours = _rms(loop_pcm[k])
        gains.append(float(np.clip(tgains[v] * theirs / ours, 0.1, 8.0)) if ours else tgains[v])
    if horn:
        msb += bytes((-len(msb)) & 15)
        raw = bytearray(horn.raw)
        raw[0:32] = (prefix + horn.name[len(tprefix):]).encode("latin-1").ljust(32, b"\0")
        struct.pack_into("<I", raw, 40, len(msb))
        recs.append(bytes(raw))
        msb += tbank.audio[horn.index]
    body = b"".join(recs)
    n_head = 12 + len(body)
    pad = (-n_head) & 63
    msh = struct.pack("<III", n_head + pad, pad, len(recs)) + body + bytes(pad)
    msb = bytes(msb)

    # the port's table: Underground's own pitch of each voice, every PIT_STEP rpm
    grid = np.arange(PIT_POINTS) * float(PIT_STEP)
    on_grid = {k: pitches(b, grid) for k, b in banks.items()}
    table = []
    for v in range(12):
        m, s = choice[v]
        ratio = on_grid[m].get(s, np.zeros(PIT_POINTS))
        cents = np.where(ratio > 0, 1200.0 * np.log2(np.maximum(ratio, 1e-6)), np.nan)
        ok = np.nonzero(~np.isnan(cents))[0]
        if not len(ok):
            raise ValueError("%s: no pitch for %s" % (car, NAMES[v]))
        cents = np.interp(np.arange(PIT_POINTS), ok, cents[ok])       # silent stretches: the neighbours' pitch
        table.append(np.clip(np.round(cents), -32768, 32767).astype("<i2"))
    pit = PIT_MAGIC + struct.pack("<HHHH", 1, 12, PIT_POINTS, PIT_STEP) + b"".join(t.tobytes() for t in table)

    name = ("U1E" + target_raw[:32].split(b"\0")[0].decode("latin-1")).upper()[:BANK_LEN - 1]
    fields = {BANK: name.encode("latin-1").ljust(BANK_LEN, b"\0"),
              PREFIX: prefix.encode("latin-1").ljust(PREFIX_LEN, b"\0"),
              SCALE: struct.pack("<hh", max(-32768, min(32767, scale)), 0),
              DETUNE: struct.pack("<12h", *[max(-32768, min(32767, d)) for d in det]),
              GAINS: struct.pack("<12f", *gains)}
    rates = sorted(set(loop_rate.values()))
    log("engine sound: %s's (C%dU%d, %s and %s), %d loops, %d bytes of %d room, %s" % (
        car, c, upgrade, os.path.basename(eng_path), os.path.basename(exh_path), len(keys), len(msb), room,
        "at their own rate (%s Hz)" % "/".join(str(r) for r in rates) if factor >= 1.0 else
        "resampled to %d..%d Hz to fit the sound memory" % (rates[0], rates[-1])))
    log("engine sound: the port plays Underground's own pitch (SOUND\\%s.PIT); the PS2's line in cents is off it by "
        "%.0f cents on average (worst voice %s %.0f): scale %d, detunes %s; gains %s" % (
            name, float(np.mean(errs)), NAMES[int(np.argmax(errs))], max(errs), scale,
            " ".join("%s %d" % (NAMES[v], det[v]) for v in range(12)), " ".join("%.2f" % g for g in gains)))
    log("engine sound: the middle bands play %s" % ", ".join(
        "%s the %s loop" % (NAMES[v], "low" if choice[v][1] in (LOAD_LO, COAST_LO) else "high")
        for v in range(12) if NAMES[v].endswith("md")))
    return name, msh, msb, fields, pit


def put_fields(raw, fields):
    b = bytearray(raw)
    for off, val in fields.items():
        b[off:off + len(val)] = val
    return bytes(b)


def index_lines(data, name):
    """data\\index.txt's bytes with the bank's two files listed (as they are if they are), or None."""
    import hp2core as core
    p = os.path.join(data, "index.txt")
    text = open(p, "rb").read()
    add = b""
    for ext in ("MSB", "MSH"):
        rel = "SOUND/%s.%s" % (name, ext)
        if rel.encode("latin-1").upper() not in text.upper():
            add += b"%08x %s\n" % (core.bhash("SOUND\\%s.%s" % (name, ext)), rel.encode("latin-1"))
    if not add:
        return None
    if text and not text.endswith(b"\n"):
        text += b"\n"
    return text + add
