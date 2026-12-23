"""Draws on the screen itself, over any window: circles, arrows, labels, highlights and sketches. The mouse goes through, and it can be recorded and shared.

Marks belong to what they are drawn on. Follower watches the picture under them and moves them along when a page scrolls or a window moves,
hides them when something else is in front, and finds new places when they were made for words, such as "everything that says gold"."""
import ctypes, math, os, random, threading, time
from concurrent.futures import ThreadPoolExecutor
from ctypes import wintypes
from functools import partial

import numpy as np
from PIL import Image
from PySide6.QtCore import QElapsedTimer, QObject, QPointF, QRect, QRectF, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFont, QFontMetricsF, QImage, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QWidget

import cues, screen, sight

u32 = ctypes.windll.user32
COLORS = {"red": "#ff5a4d", "orange": "#ff9a3d", "yellow": "#ffd23f", "green": "#4fcf7f", "blue": "#4da3ff", "purple": "#b07cff", "pink": "#ff7fb4", "white": "#ffffff", "black": "#1b1816", "gray": "#9aa3ad"}
MOST = 80
ease = lambda k: 1 - (1 - min(1, max(0, k))) ** 3


def ink(name):
    return QColor(COLORS.get(str(name or "").lower()) or (name if QColor.isValidColorName(str(name or "x-")) else cues.ACCENT))


def loop(box, seed, k=1.0):
    """A circle as a hand draws it: once round and a little further, never quite closed. k: pixels for each point of size."""
    l, t, r, b = box
    w, h = r - l, b - t
    rx, ry = w / 2 + max(9 * k, w * .06), h / 2 + max(7 * k, h * .1)
    if w > 3 * h:
        rx += h * .25
    dice = random.Random(seed)
    cx, cy, begin, turn = (l + r) / 2, (t + b) / 2, math.radians(-118 + dice.uniform(-14, 14)), math.radians(384 + dice.uniform(-8, 10))
    tilt, grow = dice.uniform(-.03, .03), dice.uniform(.05, .09)
    n = max(28, min(90, int((rx + ry) / 5)))
    out = []
    for i in range(n + 1):
        f = i / n
        a, s = begin + turn * f, 1 + grow * (f - .5)
        x, y = math.cos(a) * rx * s, math.sin(a) * ry * s
        out.append((cx + x - y * tilt, cy + y + x * tilt * .4))
    return out


def rounded(l, t, r, b, q):
    out = []
    for x, y, a in ((r - q, t + q, -90), (r - q, b - q, 0), (l + q, b - q, 90), (l + q, t + q, 180)):
        out += [(x + math.cos(math.radians(a + i * 15)) * q, y + math.sin(math.radians(a + i * 15)) * q) for i in range(7)]
    return out + [out[0]]


def smooth(points, n=10):
    """A soft line through the points."""
    if len(points) < 3:
        return points
    p, out = [points[0], *points, points[-1]], []
    for i in range(1, len(p) - 2):
        a, b, c, d = p[i - 1:i + 3]
        for j in range(n):
            f = j / n
            out.append(tuple(.5 * (2 * b[q] + (c[q] - a[q]) * f + (2 * a[q] - 5 * b[q] + 4 * c[q] - d[q]) * f * f + (3 * b[q] - a[q] - 3 * c[q] + d[q]) * f ** 3) for q in (0, 1)))
    return out + [points[-1]]


def bounds(m):
    """The area a mark is about, in screen pixels."""
    if m.get("box"):
        return m["box"]
    xs, ys = [p[0] for p in m["points"]], [p[1] for p in m["points"]]
    return min(xs), min(ys), max(xs), max(ys)


class Pane(QWidget):
    """One see-through window over a whole screen. It only repaints where something changes."""

    def __init__(self, glass, area):
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool | Qt.WindowDoesNotAcceptFocus | Qt.WindowTransparentForInput | Qt.NoDropShadowWindowHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.glass, self.area, self.dirty = glass, area, QRect()

    def cover(self):
        if not self.isVisible():
            self.show()
            l, t, r, b = self.area
            u32.SetWindowPos(ctypes.c_void_p(int(self.winId())), ctypes.c_void_p(-1), l, t, r - l, b - t, 0x0010)

    def refresh(self):
        """Repaints where marks are now and where they were."""
        k, now = self.devicePixelRatioF(), QRect()
        for m in self.glass.marks:
            if m["seen"] > 0 or m["on"]:
                l, t, r, b = self.reach(m, k)
                now = now.united(QRect(int((l - self.area[0]) / k), int((t - self.area[1]) / k), int((r - l) / k) + 2, int((b - t) / k) + 2))
        self.update(self.dirty.united(now))
        self.dirty = now

    @staticmethod
    def reach(m, k):
        l, t, r, b = bounds(m)
        room = 26 * k + max(r - l, b - t) * .12
        long = (len(m.get("label") or "") * 9 + 40) * k if m.get("label") else 0
        return l + m["dx"] - room - long, t + m["dy"] - room - (46 * k if long else 0), r + m["dx"] + room + long, b + m["dy"] + room + (46 * k if long else 0)

    def paintEvent(self, e):
        p, k = QPainter(self), self.devicePixelRatioF()
        p.setRenderHint(QPainter.Antialiasing)
        p.scale(1 / k, 1 / k)
        p.translate(-self.area[0], -self.area[1])
        for m in sorted(self.glass.marks, key=lambda m: m["shape"] == "highlight", reverse=True):
            if m["seen"] > 0:
                p.save()
                p.translate(m["dx"], m["dy"])
                p.setOpacity(m["seen"])
                draw(p, m, ease((time.perf_counter() - m["born"]) / m["takes"]), k)
                p.restore()
        p.end()


def stroke(p, points, color, wide, k, part=1.0, halo=True, close=False, fill=None, paper=False, within=None):
    n = max(2, int(math.ceil(len(points) * part)))
    path = QPainterPath(QPointF(*points[0]))
    for q in points[1:n]:
        path.lineTo(QPointF(*q))
    if close and part >= 1:
        path.closeSubpath()
    if fill and part > .5:
        f = QColor(within or color)
        f.setAlphaF(fill * min(1, (part - .5) * 2))
        p.fillPath(path, f)
    dark = color.lightness() < 70
    if paper and part > .3:
        f = QColor("#1b1816")
        f.setAlphaF(.95 * min(1, (part - .3) * 2))
        p.fillPath(path, f)
    for c, w in (((QColor(255, 255, 255, 170) if dark else QColor(24, 16, 10, 120)), wide + 2.6 * k), (color, wide)) if halo else ((color, wide),):
        p.strokePath(path, QPen(c, w, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))


def chip(p, text, x, y, color, k, how="center", size=14):
    """A label in the same dark style as Dive's bar."""
    font = QFont("Segoe UI Variable Text")
    font.setWeight(QFont.DemiBold)
    font.setPixelSize(max(8, int(size * k)))
    room, lines = QFontMetricsF(font), wrap(text, 34)
    w, h = max(room.horizontalAdvance(s) for s in lines) + 20 * k, room.height() * len(lines) + 10 * k
    l = x - w / 2 if how == "center" else x if how == "left" else x - w
    box = QRectF(l, y - h / 2, w, h)
    p.setPen(QPen(QColor(250, 225, 200, 60), k))
    p.setBrush(QColor("#1b1816"))
    p.drawRoundedRect(box, 9 * k, 9 * k)
    p.setFont(font)
    p.setPen(QColor("#f8f2ec") if color is None else color)
    for i, s in enumerate(lines):
        p.drawText(QRectF(box.left(), box.top() + 5 * k + i * room.height(), w, room.height()), Qt.AlignCenter, s)
    return box


def wrap(text, wide):
    out = [""]
    for part in str(text).split("\n"):
        for w in part.split():
            if out[-1] and len(out[-1]) + len(w) + 1 > wide:
                out.append("")
            out[-1] = f"{out[-1]} {w}".strip()
        out.append("")
    return [s for s in out if s][:6] or [" "]


def draw(p, m, f, k):
    """One mark, f of the way through being drawn. Everything in screen pixels."""
    pen = partial(stroke, halo=not m.get("bare") and not m.get("paper"), paper=m.get("paper"), within=m.get("within") and ink(m["within"]))
    c, shape, wide = ink(m.get("color")), m["shape"], (m.get("wide") or 3.2) * k
    l, t, r, b = bounds(m)
    if shape == "circle":
        pen(p, loop((l, t, r, b), m["seed"], k), c, wide, k, f, fill=m.get("fill"))
    elif shape == "ellipse":
        pts = [((l + r) / 2 + math.cos(a / 48 * math.tau - 1.6) * (r - l) / 2, (t + b) / 2 + math.sin(a / 48 * math.tau - 1.6) * (b - t) / 2) for a in range(49)]
        pen(p, pts, c, wide, k, f, fill=m.get("fill"))
    elif shape in ("box", "rect"):
        g = 6 * k if shape == "box" else 0
        pen(p, rounded(l - g, t - g, r + g, b + g, min(9 * k, (b - t) / 3)), c, wide, k, f, fill=m.get("fill"))
    elif shape == "polygon":
        pen(p, [*m["points"], m["points"][0]], c, wide, k, f, close=True, fill=m.get("fill"))
    elif shape in ("underline", "strike"):
        y, dice = b + 3 * k if shape == "underline" else (t + b) / 2, random.Random(m["seed"])
        pen(p, smooth([(l - 2 * k, y + dice.uniform(-1, 1) * k), ((l + r) / 2, y + dice.uniform(-1.6, 1.6) * k), (r + 2 * k, y + dice.uniform(-1, 1) * k)]), c, wide, k, f)
    elif shape == "highlight":
        c = QColor(COLORS["yellow"]) if not m.get("color") else c
        c.setAlphaF(.38)
        p.fillRect(QRectF(l - 3 * k, t - 2 * k, (r - l + 6 * k) * f, b - t + 4 * k), c)
    elif shape in ("arrow", "line", "path"):
        pts = smooth(m["points"]) if shape != "line" and len(m["points"]) > 2 and not m.get("corners") else m["points"]
        if len(pts) == 2:
            pts = [(pts[0][0] + (pts[1][0] - pts[0][0]) * i / 24, pts[0][1] + (pts[1][1] - pts[0][1]) * i / 24) for i in range(25)]
        pen(p, pts, c, wide, k, f)
        if shape == "arrow" and f > .8:
            (x, y), (u, v) = pts[-1], pts[-2 if m.get("corners") else -min(len(pts), 5)]
            a, s = math.atan2(y - v, x - u), min(15 * k, math.hypot(pts[0][0] - x, pts[0][1] - y) * .4) * min(1, (f - .8) * 5)
            pen(p, [(x - math.cos(a - .5) * s, y - math.sin(a - .5) * s), (x, y), (x - math.cos(a + .5) * s, y - math.sin(a + .5) * s)], c, wide, k)
    elif shape == "check":
        w, h = r - l, b - t
        pen(p, [(l + w * .1, t + h * .55), (l + w * .4, t + h * .88), (l + w * .95, t + h * .1)], c if m.get("color") else QColor(COLORS["green"]), wide * 1.3, k, f)
    elif shape == "cross":
        c = c if m.get("color") else QColor(COLORS["red"])
        pen(p, [(l, t), (r, b)], c, wide * 1.2, k, min(1, f * 2))
        f > .5 and pen(p, [(r, t), (l, b)], c, wide * 1.2, k, f * 2 - 1)
    elif shape == "number":
        s = 12 * k * f
        x, y = l - 15 * k, (t + b) / 2
        p.setPen(QPen(QColor(24, 16, 10, 150), 1.6 * k))
        p.setBrush(c)
        p.drawEllipse(QPointF(x, y), s, s)
        font = QFont("Segoe UI Variable Text")
        font.setWeight(QFont.Bold)
        font.setPixelSize(max(6, int(14 * k * max(.4, f))))
        p.setFont(font)
        p.setPen(QColor("#1b1816"))
        p.drawText(QRectF(x - s, y - s, 2 * s, 2 * s), Qt.AlignCenter, str(m.get("n", "")))
    elif shape == "text":
        if m.get("plain"):  # writing in a sketch
            font = QFont("Segoe UI Variable Text")
            font.setWeight(QFont.DemiBold)
            font.setPixelSize(max(8, int(m.get("size", 18) * k)))
            path, high = QPainterPath(), QFontMetricsF(font)
            rows = m["text"].split("\n")
            for i, s in enumerate(rows):
                path.addText(QPointF(l if m.get("left") else (l + r) / 2 - high.horizontalAdvance(s) / 2, (t + b) / 2 + high.ascent() / 2 - high.descent() / 2 + (i - (len(rows) - 1) / 2) * high.height()), font, s)
            p.setOpacity(p.opacity() * f)
            m.get("halo", True) and p.strokePath(path, QPen(QColor(255, 255, 255, 190) if c.lightness() < 70 else QColor(24, 16, 10, 170), 4 * k, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            p.fillPath(path, c)
        else:
            p.setOpacity(p.opacity() * f)
            chip(p, m["text"], (l + r) / 2, (t + b) / 2, None, k, size=m.get("size", 14))
    if m.get("label") and f > .5:
        p.setOpacity(p.opacity() * (f - .5) * 2)
        x, y, how = (l + r) / 2, t - 28 * k, "center"
        if shape in ("arrow", "line"):
            (x, y), (u, v) = m["points"][0], m["points"][-1]
            x, y, how = (x, y + (-20 if v > y else 20) * k, "center") if abs(v - y) > abs(u - x) * .6 else (x + (8 if x > u else -8) * k, y, "left" if x > u else "right")
        elif m.get("roof", -1e9) > y - 16 * k:  # no room above it
            y = b + 28 * k
        chip(p, m["label"], x, y, None, k)


def without(picture, area, marks):
    """The picture with Dive's own lines painted over in the color behind them, so words can be read through them."""
    a = np.array(picture.convert("RGB"))
    high, wide = a.shape[:2]
    im = QImage(a.data, wide, high, wide * 3, QImage.Format_RGB888)
    p = QPainter(im)
    p.translate(-area[0], -area[1])
    for m in marks:
        if m["seen"] > 0 and m["shape"] in ("circle", "ellipse", "box", "rect", "underline"):
            l, t, r, b = bounds(m)
            x, y = int(l + m["dx"] - area[0]), int(t + m["dy"] - area[1])
            part = a[max(0, y):max(0, y + int(b - t)), max(0, x):max(0, x + int(r - l))].reshape(-1, 3)
            if len(part):
                kinds, many = np.unique(part >> 3, axis=0, return_counts=True)
                behind = part[(part >> 3 == kinds[many.argmax()]).all(1)][0]
                p.save()
                p.translate(m["dx"], m["dy"])
                draw(p, {**m, "color": "#%02x%02x%02x" % tuple(int(v) for v in behind), "wide": (m.get("wide") or 3.2) + 4, "bare": True, "label": None, "fill": None}, 1, 1)
                p.restore()
    p.end()
    return Image.fromarray(a)


def owner(x, y):
    """The window at a place on the screen. The glass itself lets everything through, so it does not count."""
    u32.WindowFromPoint.restype = u32.GetAncestor.restype = ctypes.c_void_p
    return u32.GetAncestor(ctypes.c_void_p(u32.WindowFromPoint(wintypes.POINT(int(x), int(y)))), 2)


def frame(hwnd):
    r = wintypes.RECT()
    return (r.left, r.top, r.right, r.bottom) if u32.IsWindow(ctypes.c_void_p(hwnd)) and u32.GetWindowRect(ctypes.c_void_p(hwnd), ctypes.byref(r)) else None


class Follower:
    """Keeps marks on what they were drawn on. It compares a strip of the window with how it looked before, leaving out Dive's own ink:
    what changed and is found again higher or lower has scrolled. grab(box) gives a picture of a part of the screen; owner and frame can be replaced for tests."""
    BAND = 16

    def __init__(self, glass, grab=screen.grab, owner=owner, frame=frame):
        self.glass, self.grab, self.owner, self.frame, self.wake = glass, grab, owner, frame, threading.Event()
        self.groups, self.dice, self.readers = {}, np.random.default_rng(1), ThreadPoolExecutor(1, "hunt")
        threading.Thread(target=self.run, daemon=True).start()

    def add(self, marks, hwnd, hunt=None):
        """hunt: {"words", "make"} finds the same words again as the page moves; make(box) gives a new mark."""
        with self.glass.lock:
            old = None if hunt else next((g for g in self.groups.values() if g["hwnd"] == hwnd and not g["hunt"] and not g["lost"] and time.time() - g["moved"] > .5), None)
            if old:
                old["marks"], old["strip"], old["ref"] = old["marks"] + marks, None, None
                return self.wake.set()
        g = dict(hwnd=hwnd, at=self.frame(hwnd), marks=marks, hunt=hunt, ref=None, base={}, strip=None, speed=0, sum=0, moved=0.0, looked=0.0, read=None, job=None, lost=0.0, doubt=False, again=False)
        with self.glass.lock:
            self.groups[id(g)] = g
        self.wake.set()

    def clear(self):
        with self.glass.lock:
            self.groups = {}

    def run(self):
        while True:
            self.wake.wait()
            begun, rest = time.perf_counter(), .25
            with self.glass.lock:
                groups = list(self.groups.items())
            if not groups:
                self.wake.clear()
                continue
            for key, g in groups:
                try:
                    rest = min(rest, self.follow(g))
                except Exception as e:
                    print("follow:", repr(e))
                if g["at"] is None or not g["marks"] and not g["hunt"]:  # the window was closed, or nothing is left
                    with self.glass.lock:
                        self.groups.pop(key, None)
                    self.glass.drop(g["marks"])
            time.sleep(max(.002, rest - (time.perf_counter() - begun)))

    # --- one step ---------------------------------------------------------------
    def follow(self, g):
        """Returns how long to wait before the next look."""
        now, at = time.time(), self.frame(g["hwnd"])
        if at is None:
            g["at"] = None
            return .25
        if at != g["at"] and at[0] > -30000:
            dx, dy = at[0] - g["at"][0], at[1] - g["at"][1]
            if (at[2] - at[0], at[3] - at[1]) != (g["at"][2] - g["at"][0], g["at"][3] - g["at"][1]):
                g["ref"] = g["strip"] = None  # another size: look at it anew
                g["doubt"] = True
            g["at"] = at
            for m in g["marks"]:
                m["dx"] += dx
                m["dy"] += dy
            g["base"] = {k: v + dy for k, v in g["base"].items()}
        with self.glass.lock:
            alive = {id(m) for m in self.glass.marks if not m.get("gone")}
        g["marks"] = [m for m in g["marks"] if id(m) in alive]
        area = self.area(g)
        if area is None:
            self.show(g, False)
            return .12
        if g["strip"] is None:
            g["strip"] = self.strip(g, area)
        new = self.look(g, area)
        if g["ref"] is None or g["ref"]["cells"].shape != new["cells"].shape:
            self.keep(g, new)
        d = self.shift(g, new)
        if g["lost"] and now - g["lost"] > 600:  # ten minutes without the page they were on
            self.glass.drop(g["marks"])
            g["marks"], g["hunt"] = [], None
        if d is None:  # what they were drawn on is not there
            g["lost"] = g["lost"] or now
            if now - g["lost"] > .1:
                self.show(g, False)
        else:
            g["lost"] = 0.0
            was = g["sum"]
            g["sum"] = g["ref"]["sum"] + d
            g["speed"] = g["sum"] - was
            if d:
                g["moved"] = now
            away = self.place(g, new, d)
            self.show(g, True)
            if not away:
                self.keep(g, new)
        self.hunt(g, new, area, now)
        if g["moved"] and now - g["moved"] > .4 and not g["lost"]:
            g["moved"], g["strip"] = 0.0, None
        return .012 if now - g["moved"] < .4 else .07 if not g["lost"] or now - g["lost"] < 3 else .25

    def area(self, g):
        """The part of the window that is on its screen. None while something else covers it."""
        l, t, r, b = g["at"]
        mon = next((s for s in screen.screens() if s[0] <= (l + r) / 2 < s[2] and s[1] <= (t + b) / 2 < s[3]), None) or (l, t, r, b)
        l, t, r, b = max(l, mon[0]), max(t, mon[1]), min(r, mon[2]), min(b, mon[3])
        spots = [((l + r) / 2, (t + b) / 2)] + [((a + c) / 2 + m["dx"], (u + v) / 2 + m["dy"]) for m in g["marks"][:12] for a, u, c, v in (bounds(m),)]
        spots = [s for s in spots if l <= s[0] < r and t <= s[1] < b]
        if r - l < 60 or b - t < 60 or not any(self.owner(*s) == g["hwnd"] for s in spots):
            return None
        return int(l), int(t), int(r), int(b)

    def strip(self, g, area):
        """Which columns to watch: those around the marks, at least 480 pixels wide."""
        l, _, r, _ = area
        xs = [x + m["dx"] for m in g["marks"] for x in (bounds(m)[0], bounds(m)[2])] or [(l + r) / 2]
        a, b = max(l, min(xs) - 160), min(r, max(xs) + 160)
        if b - a < 480:
            mid = min(max((a + b) / 2, l + 240), r - 240)
            a, b = max(l, mid - 240), min(r, mid + 240)
        wide = max(self.BAND * 4, int(b - a) // self.BAND * self.BAND)
        return int(a) - l, min(wide, (r - l) // self.BAND * self.BAND)

    def look(self, g, area, picture=None):
        """The strip as cells of 16 x 1 pixels, which of them are free of Dive's ink, and which show something."""
        x, wide = area[0] + g["strip"][0], g["strip"][1]
        part = picture.crop((x - area[0], 0, x - area[0] + wide, picture.height)) if picture else self.grab((x, area[1], x + wide, area[3]))
        px = np.asarray(part.convert("L"), np.float32)
        cells = px.reshape(px.shape[0], -1, self.BAND).mean(2)
        free, late = np.ones(cells.shape, bool), abs(g["speed"]) + 4
        for m in g["marks"]:
            if m["seen"] > 0 or m["on"]:
                l, t, r, b = Pane.reach(m, 1)
                a, c = int((l - x) // self.BAND), int((r - x) // self.BAND) + 1
                if c > 0 and a < cells.shape[1]:
                    free[max(0, int(t - area[1] - late)):max(0, int(b - area[1] + late)), max(0, a):c] = False
        rich = np.zeros(cells.shape, bool)
        rich[3:-3] = (np.abs(cells[3:-3] - cells[:-6]) > 5) | (np.abs(cells[3:-3] - cells[6:]) > 5)
        return dict(cells=cells, free=free, rich=rich & free, x=x, y=area[1])

    def keep(self, g, new):
        g["ref"], g["base"] = {**new, "sum": g["sum"]}, {id(m): m["dy"] for m in g["marks"]}

    def shift(self, g, new):
        """How many pixels the page has moved up or down since the kept look: 0, or None when nothing fits any more."""
        ref = g["ref"]
        a, b = ref["cells"], new["cells"]
        differ = ref["rich"] & new["free"] & (np.abs(a - b) > 5)
        some, all_ = int(differ.sum()), int((ref["rich"] & new["free"]).sum())
        if some < max(12, all_ * .03):
            return 0
        ys, xs = np.nonzero(differ)
        if len(ys) > 700:
            take = self.dice.choice(len(ys), 700, replace=False)
            ys, xs = ys[take], xs[take]
        high, want = a.shape[0], a[ys, xs]
        guess = g["sum"] - ref["sum"] + g["speed"]

        def score(ds):
            to = ys[None, :] + ds[:, None]
            inside = (to >= 0) & (to < high)
            to = np.where(inside, to, 0)
            inside &= new["free"][to, xs[None, :]]
            n = inside.sum(1)
            hit = ((np.abs(b[to, xs[None, :]] - want) < 5) & inside).sum(1)
            return np.where(n >= max(30, len(ys) * .12), hit / np.maximum(n, 1), 0)

        near = np.arange(int(guess) - 50, int(guess) + 51)
        for ds in (near, np.arange(-high + 40, high - 40)):
            got = score(ds)
            top = got.max()
            if top > (.86 if ds is near else .92):
                good = ds[got >= top - .02]
                return int(good[np.abs(good - guess).argmin()])
        return 0 if some < all_ * .35 else None  # a video or a menu beside them

    def place(self, g, new, d):
        """Moves the marks. True if what is around some of them is gone."""
        ref, away, now = g["ref"], False, time.time()
        high, many = ref["cells"].shape
        for m in g["marks"]:
            base = g["base"].get(id(m))
            if base is None:
                g["base"][id(m)] = base = m["dy"] - d
            l, t, r, b = bounds(m)
            x0, x1 = max(0, int((l + m["dx"] - 70 - ref["x"]) // self.BAND)), min(many, int((r + m["dx"] + 70 - ref["x"]) // self.BAND) + 1)
            y0, y1 = max(0, int(t + base - 34 - ref["y"])), min(high, int(b + base + 34 - ref["y"]))
            here = moved = None
            if x1 > x0 and y1 > y0:
                rich = ref["rich"][y0:y1, x0:x1]
                same = rich & new["free"][y0:y1, x0:x1]
                if same.sum() >= 10:
                    here = float((np.abs(ref["cells"][y0:y1, x0:x1] - new["cells"][y0:y1, x0:x1]) < 5)[same].mean())
                if d:
                    a, c = max(y0, -d), min(y1, high - d)
                    if c > a:
                        same = ref["rich"][a:c, x0:x1] & new["free"][a + d:c + d, x0:x1]
                        if same.sum() >= 10:
                            moved = float((np.abs(ref["cells"][a:c, x0:x1] - new["cells"][a + d:c + d, x0:x1]) < 5)[same].mean())
            stays = d and here is not None and here > .85 and here > (moved or 0)  # a menu beside the page that does not scroll
            m["dy"] = base + (0 if stays else d)
            fits = here if stays or not d else moved
            if fits is not None and fits < .3:
                m["away"] = m.get("away") or now
                away |= now - m["away"] < 1.5
            else:
                m["away"] = 0
        old = [m for m in g["marks"] if m.get("away") and now - m["away"] >= 1.5]
        if old:
            self.glass.drop(old)
        return away

    # --- words --------------------------------------------------------------------
    def hunt(self, g, new, area, now):
        """Reads the window again when it looks different: marks land exactly on the words, new places get one, and places that are gone lose theirs.
        The reading happens on the side, so marks keep following meanwhile."""
        if not g["hunt"]:
            return
        if g["job"] and g["job"][0].done():
            job, then, g["job"] = g["job"][0], g["job"][1], None
            if not job.exception():
                self.found(g, job.result(), g["sum"] - then, area)
        if g["job"] or now - g["looked"] < (.12 if now - g["moved"] < .3 else .3):
            return
        old = g["read"]
        if old is not None and old["cells"].shape == new["cells"].shape and old["x"] == new["x"]:
            both = old["free"] & new["free"] & (old["rich"] | new["rich"])
            if (np.abs(old["cells"] - new["cells"])[both] > 5).sum() < max(8, both.sum() * .004) and not (g["again"] and now - max(g["moved"], g["looked"]) > .35):
                return
        elif old is not None and not g["doubt"] and g["sum"] == old["sum"] and not g["lost"]:
            g["read"] = {**new, "sum": g["sum"]}  # only other columns
            return
        g["read"], g["looked"], g["again"] = {**new, "sum": g["sum"]}, now, now - g["moved"] < .4 or bool(g["lost"])  # read in motion: read once more when it rests
        picture, words = self.grab(area), g["hunt"]["words"]
        marks = [dict(m) for m in g["marks"]]
        d = self.shift(g, self.look(g, area, picture)) if g["ref"] else None  # the page may have moved on since the last look
        g["job"] = self.readers.submit(lambda: [(l + area[0], t + area[1], r + area[0], b + area[1]) for l, t, r, b in sight.find(sight.read(without(picture, area, marks)), words)]), g["sum"] if d is None else g["ref"]["sum"] + d

    def found(self, g, spots, since, area):
        left, fresh, still = [m for m in g["marks"]], [], since == 0 and time.time() - g["moved"] > .3
        for s in spots:
            fits = lambda m, off: abs(bounds(m)[0] + m["dx"] - s[0]) < 14 and abs(bounds(m)[1] + m["dy"] - s[1] - off) < 14
            m = next((m for m in left if fits(m, since)), None) or next((m for m in left if since and fits(m, 0)), None)
            if m:
                left.remove(m)
                m["away"] = m["missed"] = 0
                if still:
                    m["dx"] += s[0] - bounds(m)[0] - m["dx"]
                off = s[1] + since - bounds(m)[1] - m["dy"]
                if still and 1.5 < abs(off) < 14:
                    m["dy"] += off
                    g["base"][id(m)] = g["base"].get(id(m), m["dy"] - off) + off
            else:
                l, t, r, b = s
                fresh.append((l, t + since, r, b + since))
        unsure = g["lost"] or g["doubt"]
        if unsure and not spots:
            return
        room = MOST - len(g["marks"]) + len(left)
        made = [g["hunt"]["make"](s) for s in fresh[:max(0, room)]]
        for m in left:
            m["missed"] = m.get("missed", 0) + still
            g["again"] |= m["missed"] == 1 and area[1] < bounds(m)[1] + m["dy"] < area[3] - 20
        gone = [m for m in left if unsure or m["missed"] > 1 and area[1] < bounds(m)[1] + m["dy"] < area[3] or m.get("away") or not area[1] - 400 < bounds(m)[1] + m["dy"] < area[3] + 400]
        with self.glass.lock:
            if id(g) not in self.groups:  # cleared meanwhile
                return
            self.glass.drop(gone)
            if made:
                self.glass.put(made)
        out = {id(m) for m in gone}
        g["marks"] = [m for m in g["marks"] if id(m) not in out] + made
        for m in made:
            g["base"][id(m)] = m["dy"] - (g["sum"] - g["ref"]["sum"])
        if unsure:
            g["ref"], g["lost"], g["doubt"], g["strip"] = None, 0.0, False, None

    def show(self, g, on):
        for m in g["marks"]:
            l, t, r, b = bounds(m)
            x, y = (l + r) / 2 + m["dx"], (t + b) / 2 + m["dy"]
            inside = g["at"][0] <= x <= g["at"][2] and g["at"][1] <= y <= g["at"][3]
            m["on"] = on and inside and not m.get("away") and not m.get("gone") and (not g["hwnd"] or self.owner(x, y) == g["hwnd"])
        self.glass.changed = True


class Glass(QObject):
    """put() and drop() may be called from any thread. Painting happens on the interface's thread, only while something changes."""
    emptied = Signal()

    def __init__(self, follow=True):
        super().__init__()
        self.lock, self.marks, self.panes, self.changed, self.last = threading.RLock(), [], {}, False, None
        self.timer = QTimer(self, interval=16, timeout=self.step)
        self.timer.setTimerType(Qt.PreciseTimer)
        self.follower = Follower(self) if follow else None

    @staticmethod
    def mark(shape, born=0.0, **how):
        size = 1.0
        if how.get("box"):
            size = max(how["box"][2] - how["box"][0], how["box"][3] - how["box"][1]) / 400
        return dict(shape=shape, dx=0, dy=0, seen=0.0, on=True, born=time.perf_counter() + born, takes=.26 + min(.3, size * .12), seed=random.random(), **how)

    def show(self, m):
        """{"marks": [...], "hwnd": window they belong to or None, "words": found by these words}, or {"clear": True}."""
        if m.get("clear"):
            return self.wipe()
        gap = min(.09, .8 / max(1, len(m["marks"])))
        roof = next((s[1] for s in screen.screens() if s[0] <= bounds(m["marks"][0])[0] < s[2]), 0) if m["marks"] else 0
        made = [self.mark(born=i * gap, roof=roof, **{k: v for k, v in one.items() if k != "shape"}, shape=one["shape"]) for i, one in enumerate(m["marks"])]
        if len(made) > 1 and not m.get("words"):  # one drawing: the space between its parts belongs to it too
            boxes = [bounds(o) for o in made]
            for o in made:
                o["zone"] = min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes), max(b[3] for b in boxes)
        self.put(made)
        if m.get("hwnd") and self.follower:
            style = {k: v for k, v in (m["marks"][0] if m["marks"] else {}).items() if k not in ("box", "points")}
            hunt = m.get("words") and dict(words=m["words"], make=lambda box: self.mark(roof=roof, box=box, **style))
            self.follower.add(made, m["hwnd"], hunt)

    def put(self, marks):
        with self.lock:
            self.marks = (self.marks + marks)[-200:]
            self.changed = True
        if threading.current_thread() is threading.main_thread():
            self.start()
        else:
            QTimer.singleShot(0, self, self.start)

    def drop(self, marks):
        with self.lock:
            for m in marks:
                m["on"], m["gone"] = False, True
            self.changed = True

    def beside(self, x, y, area):
        """Whether there are drawings to be seen on that screen and this place is on none of them."""
        with self.lock:
            here = [(m, m.get("zone") or bounds(m)) for m in self.marks if m["on"] and not m.get("gone")]
        here = [(l + m["dx"], t + m["dy"], r + m["dx"], b + m["dy"]) for m, (l, t, r, b) in here]
        here = [b for b in here if b[0] < area[2] and b[2] > area[0] and b[1] < area[3] and b[3] > area[1]]
        return bool(here) and not any(l - 8 <= x <= r + 8 and t - 8 <= y <= b + 8 for l, t, r, b in here)

    def wipe(self):
        if self.follower:
            self.follower.clear()
        self.drop(self.marks)

    def start(self):
        if not self.timer.isActive():
            self.last = time.perf_counter()
            self.timer.start()

    def step(self):
        now = time.perf_counter()
        gone, self.last = now - self.last, now
        busy, self.changed = self.changed, False
        with self.lock:
            for m in self.marks:
                want = 1.0 if m["on"] and not m.get("gone") else 0.0
                if m["seen"] != want:
                    m["seen"], busy = (min(1.0, m["seen"] + gone / .07) if want else max(0.0, m["seen"] - gone / .12)), True
                busy |= now - m["born"] < m["takes"] + .05
            self.marks = [m for m in self.marks if not (m.get("gone") and m["seen"] <= 0)]
            marks = list(self.marks)
        if busy or not marks:
            for area in screen.screens():
                here = any(bounds(m)[0] + m["dx"] < area[2] and bounds(m)[2] + m["dx"] > area[0] and bounds(m)[1] + m["dy"] < area[3] and bounds(m)[3] + m["dy"] > area[1] for m in marks)
                pane = self.panes.get(area)
                if here and not pane:
                    pane = self.panes[area] = Pane(self, area)
                if pane:
                    if marks:
                        pane.cover()
                    pane.refresh()
                    if not marks:
                        pane.hide()
        if not marks:
            self.timer.stop()
            self.emptied.emit()
