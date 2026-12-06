"""The Sound page's picture of a sound (since 0.16): its waveform, and the disc's under it when the sound was replaced,
so the two can be heard one after the other (A/B). A click on a lane plays that one from the place clicked; a line runs
along while it plays."""

import os
import tempfile
import time
import tkinter as tk
from tkinter import ttk

import numpy as np

LANE = 64                   # a lane's height
GAP = 18                    # room for a lane's name


def peaks(pcm, columns):
    """(lo, hi) per column of the sound's channels mixed, -1..1."""
    if pcm.ndim == 2:
        mono = pcm.astype(np.float32).mean(1)
    else:
        mono = pcm.astype(np.float32)
    n = len(mono)
    if n == 0 or columns < 1:
        return np.zeros(0), np.zeros(0)
    edges = np.linspace(0, n, columns + 1).astype(np.int64)
    edges[-1] = n
    starts = np.minimum(edges[:-1], n - 1)
    lo = np.minimum.reduceat(mono, starts) / 32768.0
    hi = np.maximum.reduceat(mono, starts) / 32768.0
    return lo, hi


def play_pcm(pcm, rate, start=0.0):
    """Plays pcm (n, ch) from `start` seconds on, by itself; answers the seconds it lasts."""
    import hp2movie as mv
    first = int(start * rate)
    part = pcm[first:] if pcm.ndim == 2 else pcm[first:, None]
    p = os.path.join(tempfile.gettempdir(), "hp2mm_play.wav")
    stop()
    mv.write_wav(p, part, rate)
    import winsound
    winsound.PlaySound(p, winsound.SND_FILENAME | winsound.SND_ASYNC)
    return len(part) / float(rate)


def stop():
    try:
        import winsound
        winsound.PlaySound(None, 0)
    except ImportError:
        pass


class WaveView(ttk.Frame):
    """Lanes [(name, pcm, rate)]; play(k, start) plays lane k."""

    def __init__(self, master, on_error=print):
        super().__init__(master)
        self.on_error = on_error
        self.canvas = tk.Canvas(self, height=LANE + GAP + 6, highlightthickness=0, borderwidth=0, cursor="hand2")
        self.canvas.pack(fill="both", expand=True)
        self.canvas.bind("<Configure>", lambda e: self.draw())
        self.canvas.bind("<Button-1>", self.click)
        self.lanes = []
        self.note = ""
        self.playing = None         # (lane, started at, from second, lasts)
        self.job = None
        self.colours = dict(bg="#17181b", wave="#ffb020", wave2="#7ab4ff", fg="#9a9ea6", line="#ffffff", mid="#2c2e33")

    def paint(self, p):
        self.colours = dict(bg=p["field"], wave=p["accent"], wave2=p["link"], fg=p["muted"], line=p["strong"],
                            mid=p["border"])
        self.canvas.configure(background=p["field"])
        self.draw()

    def set(self, lanes, note=""):
        self.halt()
        self.lanes = lanes
        self.note = note
        self.canvas.configure(height=max(1, len(lanes)) * (LANE + GAP) + 6)
        self.draw()

    def draw(self):
        c = self.canvas
        c.delete("all")
        w = max(10, c.winfo_width())
        col = self.colours
        if not self.lanes:
            c.create_text(12, 12, anchor="nw", text=self.note or "Select a sound to see its waveform", fill=col["fg"],
                          font=("Segoe UI", 9))
            return
        longest = max(len(pcm) / float(rate) for name, pcm, rate in self.lanes if rate) or 1.0
        for k, (name, pcm, rate) in enumerate(self.lanes):
            top = k * (LANE + GAP) + 4
            secs = len(pcm) / float(rate) if rate else 0
            c.create_text(8, top, anchor="nw", fill=col["fg"], font=("Segoe UI", 8),
                          text="%s · %.2f s%s" % (name, secs, "" if k else ("   " + self.note if self.note else "")))
            mid = top + GAP + LANE // 2
            c.create_line(0, mid, w, mid, fill=col["mid"])
            lo, hi = peaks(pcm, int((w - 16) * secs / longest))
            colour = col["wave"] if k == 0 else col["wave2"]
            pts = []
            for x in range(len(lo)):
                y0, y1 = mid - hi[x] * LANE / 2, mid - lo[x] * LANE / 2
                pts.append((8 + x, y0, 8 + x, max(y1, y0 + 1)))
            for p in pts:
                c.create_line(*p, fill=colour)
        self.draw_cursor()

    def lane_at(self, y):
        k = int((y - 4) // (LANE + GAP))
        return k if 0 <= k < len(self.lanes) else None

    def click(self, e):
        k = self.lane_at(e.y)
        if k is None:
            return
        name, pcm, rate = self.lanes[k]
        at = (e.x - 8) / float(self.px_per_second())
        self.play(k, max(0.0, min(len(pcm) / float(rate) - 0.05, at)))

    def px_per_second(self):
        longest = max([len(pcm) / float(rate) for name, pcm, rate in self.lanes if rate] or [1.0]) or 1.0
        return (max(10, self.canvas.winfo_width()) - 16) / longest

    def play(self, k=0, start=0.0):
        if k >= len(self.lanes):
            return
        name, pcm, rate = self.lanes[k]
        try:
            lasts = play_pcm(pcm, rate, start)
        except (ImportError, RuntimeError) as e:
            self.on_error("can't play: %s" % e)
            return
        self.playing = (k, time.monotonic(), start, lasts)
        self.tick()

    def halt(self):
        stop()
        self.playing = None
        if self.job is not None:
            self.after_cancel(self.job)
            self.job = None
        self.canvas.delete("cursor")

    def tick(self):
        self.job = None
        if self.playing is None:
            return
        k, t0, start, lasts = self.playing
        if time.monotonic() - t0 > lasts:
            self.playing = None
            self.canvas.delete("cursor")
            return
        self.draw_cursor()
        self.job = self.after(30, self.tick)

    def draw_cursor(self):
        c = self.canvas
        c.delete("cursor")
        if self.playing is None:
            return
        k, t0, start, lasts = self.playing
        name, pcm, rate = self.lanes[k]
        at = min(len(pcm) / float(rate), start + time.monotonic() - t0)
        x = 8 + at * self.px_per_second()
        top = k * (LANE + GAP) + 4 + GAP
        c.create_line(x, top - 2, x, top + LANE + 2, fill=self.colours["line"], width=2, tags="cursor")
