"""Paints the city's textures. No noise functions, no filters, no photos: every mark is a brush stroke.

    python tools/paint.py            all of them
    python tools/paint.py brick tin  just those

A texture is not a colour. Channel one is how light or dark the surface is (128 = as mixed),
channel two is how much of a second material shows (moss, mortar, rust). The lamps decide the rest.
Everything wraps, because the city is bigger than 2048 pixels.
"""
import math, random, sys, time
from multiprocessing import Pool
from pathlib import Path
from PIL import Image, ImageDraw

S = 2048
OUT = Path(__file__).resolve().parent.parent / "crates/vampire/textures"


class Canvas:
    def __init__(self, name, metres):
        self.r = random.Random(name)
        self.m = S / metres  # pixels per metre
        self.tone, self.other = Image.new("L", (S, S), 128), Image.new("L", (S, S), 0)
        self.dt, self.do = ImageDraw.Draw(self.tone), ImageDraw.Draw(self.other)
        self.strokes = 0

    def line(self, pts, width, tone, other):
        """One bristle. Drawn again on the far side if it falls off the edge."""
        tone = max(0, min(255, round(tone * 128 / 6) * 6))  # a real palette has only so many tones on it
        other = max(0, min(255, round(other * 255 / 17) * 17))
        xs, ys = [p[0] for p in pts], [p[1] for p in pts]
        for ox in (-S, 0, S):
            if max(xs) + ox < -width or min(xs) + ox > S + width: continue
            for oy in (-S, 0, S):
                if max(ys) + oy < -width or min(ys) + oy > S + width: continue
                q = [(x + ox, y + oy) for x, y in pts]
                self.dt.line(q, tone, width, "curve")
                self.do.line(q, other, width, "curve")

    def stroke(self, x, y, angle, length, width, tone, other=0.0, bend=0.15, rag=0.12, streak=0.07):
        """A loaded brush: bristles side by side, each a bit off, lifting at slightly different times."""
        r = self.r
        self.strokes += 1
        bristle = max(2, int(width / 7))
        n = max(1, int(width / bristle))
        ca, sa = math.cos(angle), math.sin(angle)
        curve = r.uniform(-bend, bend) * length
        for i in range(n):
            side = (i - (n - 1) / 2) * bristle
            a, b = -length / 2 + r.random() * rag * length, length / 2 - r.random() * rag * length
            pts = []
            for k in range(5):
                t = a + (b - a) * k / 4
                s = side + curve * (1 - (2 * t / length) ** 2)
                pts.append((x + ca * t - sa * s, y + sa * t + ca * s))
            self.line(pts, bristle + 2, tone * (1 + r.gauss(0, streak)), other)

    def cover(self, length, width, tone, spread, angle=None, wobble=0.3, other=0.0, x0=0, y0=0, w=S, h=S, **kw):
        """Fill an area the way you would fill a wall: overlapping strokes, not in order."""
        r = self.r
        step_x, step_y = length * 0.55, width * 0.7
        spots = [(x0 + (i + 0.5) * step_x, y0 + (j + 0.5) * step_y) for i in range(max(1, int(w / step_x) + 1)) for j in range(max(1, int(h / step_y) + 1))]
        r.shuffle(spots)
        for x, y in spots:
            if x > x0 + w or y > y0 + h: continue
            a = r.uniform(0, math.pi) if angle is None else angle + r.gauss(0, wobble)
            self.stroke(x + r.gauss(0, step_x * 0.2), y + r.gauss(0, step_y * 0.2), a, length * r.uniform(0.7, 1.2), width * r.uniform(0.7, 1.2), tone + r.gauss(0, spread), other, **kw)

    def dabs(self, n, size, tone, spread, other=0.0):
        r = self.r
        for _ in range(n):
            s = r.uniform(*size)
            self.stroke(r.random() * S, r.random() * S, r.uniform(0, math.pi), s * 1.8, s, tone + r.gauss(0, spread), other, rag=0.3)

    def crack(self, x, y, angle, steps, step, width, tone, other=0.0, kink=0.5, fork=0.12):
        r = self.r
        for _ in range(steps):
            nx, ny = x + math.cos(angle) * step, y + math.sin(angle) * step
            self.stroke((x + nx) / 2, (y + ny) / 2, angle, step * 1.25, width * r.uniform(0.6, 1.3), tone, other, rag=0.05)
            if r.random() < fork: self.crack(nx, ny, angle + r.choice((-1, 1)) * r.uniform(0.5, 1.2), steps // 3, step, width * 0.7, tone, other, kink, 0)
            x, y, angle = nx, ny, angle + r.gauss(0, kink)

    def spot(self):
        return self.r.random() * S, self.r.random() * S


def asphalt(c):  # second: soot and tar
    r, m = c.r, c.m
    c.cover(1.9 * m, 0.42 * m, 1.0, 0.13)
    c.dabs(9000, (0.05 * m, 0.14 * m), 1.05, 0.28)
    for _ in range(2):  # the council was here
        x, y = c.spot(); w, h = r.uniform(1.5, 4) * m, r.uniform(1, 2.5) * m
        c.cover(1.1 * m, 0.3 * m, 0.72, 0.05, 0, 0.06, 0.25, x, y, w, h)
        for (px, py, a, l) in ((x + w / 2, y, 0, w), (x + w / 2, y + h, 0, w), (x, y + h / 2, math.pi / 2, h), (x + w, y + h / 2, math.pi / 2, h)):
            c.stroke(px, py, a, l * 1.1, 0.12 * m, 0.5, 0.7, bend=0.02)
    for _ in range(16): c.crack(*c.spot(), r.uniform(0, 6.3), r.randint(8, 24), 0.35 * m, 0.07 * m, 0.45, 0.6)
    for _ in range(14):  # somebody's sump
        x, y = c.spot()
        for _ in range(26): c.stroke(x + r.gauss(0, 0.16 * m), y + r.gauss(0, 0.16 * m), r.uniform(0, 3.1), 0.16 * m, 0.1 * m, r.uniform(0.66, 0.8), 0.3)


def pavement(c):  # second: moss
    r, m = c.r, c.m
    slab = 2 * m
    for j in range(8):
        for i in range(8):
            x, y, tone = i * slab, j * slab, r.gauss(1.0, 0.09)
            c.cover(1.0 * m, 0.24 * m, tone, 0.055, r.choice((0, math.pi / 2)), 0.2, 0, x, y, slab, slab)
            if r.random() < 0.18: c.crack(x + r.random() * slab, y, r.uniform(0.8, 2.3), 7, 0.3 * m, 0.05 * m, 0.55, kink=0.3)
    c.dabs(2600, (0.04 * m, 0.1 * m), 0.95, 0.2)
    for k in range(8):  # joints, by hand, so not straight
        for i in range(26):
            t = (i + 0.5) * S / 26
            for (x, y, a) in ((t, k * slab, 0), (k * slab, t, math.pi / 2)):
                c.stroke(x, y, a + r.gauss(0, 0.02), 0.72 * m, 0.085 * m, r.uniform(0.42, 0.6), 0.0, bend=0.02)
                if r.random() < 0.3: c.stroke(x + r.gauss(0, 0.06 * m), y + r.gauss(0, 0.06 * m), a, 0.3 * m, 0.11 * m, r.uniform(0.8, 1.2), 0.8)
    for _ in range(420): c.dabs(1, (0.05 * m, 0.09 * m), 0.5, 0.05)  # gum


def yard(c):  # second: weeds
    r, m = c.r, c.m
    c.cover(1.6 * m, 0.45 * m, 1.0, 0.14)
    c.dabs(5200, (0.06 * m, 0.18 * m), 1.0, 0.25)
    for _ in range(26): c.crack(*c.spot(), r.uniform(0, 6.3), r.randint(6, 18), 0.4 * m, 0.08 * m, 0.55, 0.0)
    for _ in range(70):
        x, y = c.spot()
        for _ in range(r.randint(8, 34)): c.stroke(x + r.gauss(0, 0.35 * m), y + r.gauss(0, 0.35 * m), r.uniform(0, 6.3), r.uniform(0.2, 0.45) * m, 0.06 * m, r.uniform(0.9, 2.0), 0.95, bend=0.4)


def grass(c):  # second: dead grass
    r, m = c.r, c.m
    c.cover(0.9 * m, 0.3 * m, 0.72, 0.1)
    for _ in range(17000):
        x, y = c.spot()
        dry = 0.8 if r.random() < 0.35 else 0.0  # where it is allowed to be dead is up to the shader
        c.stroke(x, y, -1.57 + r.gauss(0, 0.6), r.uniform(0.22, 0.6) * m, r.uniform(0.035, 0.07) * m, r.gauss(1.12, 0.26), dry, bend=0.35, rag=0.3)
    for _ in range(500): c.dabs(1, (0.05 * m, 0.08 * m), 1.9, 0.1, 0.3)


def brick(c):  # second: mortar
    r, m = c.r, c.m
    c.cover(0.8 * m, 0.16 * m, 0.8, 0.08, 0, 0.1, 1.0)
    bw, bh = S / 16, S / 40
    for j in range(40):
        for i in range(16):
            x, y = (i + 0.5 * (j % 2)) * bw, j * bh
            tone = r.gauss(1.0, 0.16) * (0.6 if r.random() < 0.07 else 1)
            for k in range(3):
                c.stroke(x + bw / 2 + r.gauss(0, 2), y + bh * (0.26 + 0.24 * k), r.gauss(0, 0.025), bw * 0.86, bh * 0.34, tone * (1.12 - 0.12 * k), 0.0, bend=0.02, rag=0.05)
    for _ in range(34):  # rain has been down here before
        x, y = c.spot()
        for _ in range(4): c.stroke(x + r.gauss(0, 0.1 * m), y, math.pi / 2, r.uniform(0.6, 1.8) * m, 0.05 * m, 0.62, 0.15, bend=0.03, rag=0.5)


def render(c):  # concrete walls. second: rust stains
    r, m = c.r, c.m
    c.cover(1.3 * m, 0.3 * m, 1.0, 0.07, math.pi / 2, 0.22)
    for k in range(4):
        for i in range(20): c.stroke((i + 0.5) * S / 20, k * S / 4, r.gauss(0, 0.01), S / 17, 0.05 * m, 0.62, 0, bend=0.01)
    for _ in range(80):
        x, y = c.spot(); rusty = r.random() < 0.35
        for _ in range(5): c.stroke(x + r.gauss(0, 0.08 * m), y + r.random() * 0.4 * m, math.pi / 2, r.uniform(0.5, 1.7) * m, 0.045 * m, 0.95 if rusty else 0.72, 0.6 if rusty else 0, bend=0.03, rag=0.5)
    c.dabs(900, (0.04 * m, 0.1 * m), 0.85, 0.15)


def felt(c):  # flat roofs. second: gravel
    r, m = c.r, c.m
    for j in range(10):  # rolled out in strips
        c.cover(2.2 * m, 0.4 * m, r.gauss(1.0, 0.09), 0.08, 0, 0.12, 0, 0, j * S / 10, S, S / 10)
    for j in range(10):
        for i in range(16): c.stroke((i + 0.5) * S / 16, j * S / 10, r.gauss(0, 0.012), S / 13, 0.12 * m, r.uniform(0.5, 0.65), 0, bend=0.01)
    c.dabs(5200, (0.05 * m, 0.11 * m), 0.9, 0.25, 0.5)
    for _ in range(16):
        x, y = c.spot()
        for k in range(14): c.stroke(x + r.gauss(0, 0.5 * m), y + r.gauss(0, 0.35 * m), r.gauss(0, 0.4), 0.9 * m, 0.25 * m, r.uniform(0.62, 0.78), 0)


def tin(c):  # second: rust
    r, m = c.r, c.m
    ribs = 32
    for i in range(ribs):
        x = i * S / ribs
        for (dx, tone) in ((0.15, 1.18), (0.4, 1.02), (0.65, 0.86), (0.9, 0.62)):
            for j in range(12): c.stroke(x + dx * S / ribs, (j + r.random()) * S / 12, math.pi / 2, S / 9, S / ribs * 0.3, tone + r.gauss(0, 0.05), 0, bend=0.005)
    for j in range(4):
        for i in range(24): c.stroke((i + 0.5) * S / 24, j * S / 4, r.gauss(0, 0.01), S / 20, 0.07 * m, 0.55, 0.3, bend=0.01)
    for _ in range(60):
        x, y = c.spot()
        for _ in range(r.randint(5, 22)): c.stroke(x + r.gauss(0, 0.25 * m), y + abs(r.gauss(0, 0.6 * m)), math.pi / 2, r.uniform(0.3, 1.1) * m, 0.09 * m, r.uniform(0.8, 1.3), r.uniform(0.5, 1), bend=0.05, rag=0.4)


# order matters: it is the layer number in scene.wgsl. metres = how much city one texture covers
WORKS = {"asphalt": (asphalt, 24), "pavement": (pavement, 16), "yard": (yard, 20), "grass": (grass, 12), "brick": (brick, 8), "render": (render, 8), "felt": (felt, 20), "tin": (tin, 16)}


def paint(name):
    t = time.time()
    how, metres = WORKS[name]
    c = Canvas(name, metres)
    how(c)
    f = OUT / f"{name}.png"
    Image.merge("LA", (c.tone, c.other)).save(f, optimize=True)
    return f"{name:9} {c.strokes:6} strokes  {f.stat().st_size / 1e6:.1f} MB  {time.time() - t:.0f}s", c.strokes


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    names = sys.argv[1:] or list(WORKS)
    with Pool(min(8, len(names))) as p:
        done = 0
        for line, n in p.imap_unordered(paint, names):
            print(line, flush=True)
            done += n
    print(f"{done} strokes. my wrist hurts")
