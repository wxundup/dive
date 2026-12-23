"""Shows on the screen itself what Dive does: an outline around the control it uses, a splash where it clicks, arrows for scrolling and a trail for dragging.

Every mark is a small window that lets the mouse through. Dive acts at the same moment and never waits for them. They can be recorded and shared."""
import ctypes, math
from ctypes import wintypes

from PySide6.QtCore import QElapsedTimer, QObject, QPointF, QRectF, Qt, QTimer
from PySide6.QtGui import QColor, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QWidget

import screen

u32 = ctypes.windll.user32
ACCENT, ASK, DEEP = "#f7b27f", "#ffd23f", QColor(38, 22, 12, 150)
out = lambda k: 1 - (1 - min(1, max(0, k))) ** 3


def paint(color):
    """The marks have the color of the character."""
    global ACCENT
    ACCENT = color


class Mark(QWidget):
    """One mark. x, y and boxes are physical pixels, as Windows uses them."""
    name, MS = "mark", 450

    def __init__(self):
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool | Qt.WindowDoesNotAcceptFocus | Qt.WindowTransparentForInput | Qt.NoDropShadowWindowHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.clock, self.timer = QElapsedTimer(), QTimer(self, interval=16, timeout=self.step)
        self.timer.setTimerType(Qt.PreciseTimer)

    def place(self, l, t, r, b, masks):
        """masks: the parts that Dive itself must not mistake for a change on the screen."""
        if not self.isVisible():
            self.show()
        self.corner = (int(l), int(t))
        u32.SetWindowPos(ctypes.c_void_p(int(self.winId())), ctypes.c_void_p(-1), int(l), int(t), int(r - l), int(b - t), 0x0010)
        for i in range(4):
            screen.own[f"{self.name}{i}"] = masks[i] if i < len(masks) else None
        self.clock.start()
        self.timer.start()
        self.update()

    def at(self, x, y):
        k = self.devicePixelRatioF()
        return QPointF((x - self.corner[0]) / k, (y - self.corner[1]) / k)

    def over(self):
        return self.clock.elapsed() > self.MS

    def step(self):
        if self.over():
            self.end()
        else:
            self.update()

    def end(self):
        self.timer.stop()
        self.hide()
        for i in range(4):
            screen.own[f"{self.name}{i}"] = None

    def paintEvent(self, _):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        self.draw(p, min(1, self.clock.elapsed() / self.MS))
        p.end()


class Outline(Mark):
    """Closes around a control, then fades. Yellow and lasting while Dive waits for a yes."""
    name, MS, ROOM = "outline", 620, 16

    def around(self, box, stay=False):
        l, t, r, b = self.box = [int(v) for v in box]
        self.stay, e = stay, 9
        self.place(l - self.ROOM, t - self.ROOM, r + self.ROOM, b + self.ROOM,
                   [(l - e, t - e, r + e, t + 2), (l - e, b - 2, r + e, b + e), (l - e, t - e, l + 2, b + e), (r - 2, t - e, r + e, b + e)])

    def over(self):
        return not self.stay and super().over()

    def draw(self, p, k):
        s = self.devicePixelRatioF()
        near, fade = out(k / 0.28), 1 if self.stay else 1 - max(0, (k - 0.45) / 0.55) ** 1.4
        gap = (4 + 8 * (1 - near)) / s if s else 4
        a, b = self.at(*self.box[:2]), self.at(*self.box[2:])
        r = QRectF(a, b).adjusted(-gap, -gap, gap, gap)
        round_ = min(9, r.height() / 2)
        p.setOpacity(min(1, k / 0.06) * fade if not self.stay else 1)
        for pen in (QPen(DEEP, 4.5), QPen(QColor(ASK if self.stay else ACCENT), 2.4)):
            p.setPen(pen)
            p.drawRoundedRect(r, round_, round_)


class Splash(Mark):
    """Where the mouse clicks or scrolls, with a short tail from where it came."""
    name, MS, SIZE = "splash", 460, 108

    def hit(self, x, y, came=None, dy=0):
        self.dy, self.tail, h = dy, None, self.SIZE / 2 * self.devicePixelRatioF()
        if came and (far := math.hypot(came[0] - x, came[1] - y)) > 24:
            self.tail = ((came[0] - x) / far, (came[1] - y) / far, min(48, far / self.devicePixelRatioF()))
        self.place(x - h, y - h, x + h, y + h, [(x - h, y - h, x + h, y + h)])

    def draw(self, p, k):
        c = QPointF(self.width() / 2, self.height() / 2)
        if self.dy:
            return self.arrows(p, c, k)
        if self.tail and k < 0.5:
            x, y, long = self.tail
            for i in range(10):
                f = i / 10
                p.setOpacity((1 - f) * 0.55 * (1 - k * 2))
                p.setPen(QPen(QColor(ACCENT), 7 * (1 - f) + 1, Qt.SolidLine, Qt.RoundCap))
                p.drawLine(c + QPointF(x, y) * long * f, c + QPointF(x, y) * long * (f + 0.1))
        for lag, wide in ((0, 4.5), (0.2, 2.6)):
            g = out((k - lag) / (1 - lag)) if k > lag else 0
            if g:
                r = 5 + 31 * g
                p.setOpacity((1 - k) ** 1.1)
                for pen in (QPen(DEEP, wide * (1 - g * 0.55) + 2), QPen(QColor(ACCENT), wide * (1 - g * 0.55))):
                    p.setPen(pen)
                    p.drawEllipse(c, r, r)
        p.setOpacity(max(0, 1 - k * 1.7))
        p.setPen(QPen(DEEP, 1.5))
        p.setBrush(QColor(ACCENT))
        p.drawEllipse(c, 6.5 - 3 * k, 6.5 - 3 * k)

    def arrows(self, p, c, k):
        way = -1 if self.dy > 0 else 1
        for i in range(3):
            f = (k - i * 0.12) / 0.64
            if 0 < f < 1:
                y = c.y() + way * (-20 + i * 15 + 16 * out(f))
                p.setOpacity(math.sin(math.pi * f))
                shape = QPainterPath(QPointF(c.x() - 11, y - way * 5))
                shape.lineTo(c.x(), y + way * 5)
                shape.lineTo(c.x() + 11, y - way * 5)
                for pen in (QPen(DEEP, 7), QPen(QColor(ACCENT), 4)):
                    pen.setCapStyle(Qt.RoundCap)
                    pen.setJoinStyle(Qt.RoundJoin)
                    p.strokePath(shape, pen)


class Trail(Mark):
    """Follows the mouse while something is dragged or drawn."""
    name, MS = "trail", 220

    def follow(self, points):
        xs, ys = [q[0] for q in points], [q[1] for q in points]
        self.seen, self.let_go, self.start = [tuple(points[0])], None, points[0]
        m = 26
        self.place(min(xs) - m, min(ys) - m, max(xs) + m, max(ys) + m, [])

    def step(self):
        at = wintypes.POINT()
        u32.GetCursorPos(ctypes.byref(at))
        if self.let_go is None:
            self.seen.append((at.x, at.y))
            down = u32.GetAsyncKeyState(1) & 0x8000 or u32.GetAsyncKeyState(2) & 0x8000
            if (not down and self.clock.elapsed() > 350) or self.clock.elapsed() > 30000:
                self.let_go = self.clock.elapsed()
        elif self.clock.elapsed() - self.let_go > self.MS:
            return self.end()
        self.update()

    def draw(self, p, _):
        fade = 1 if self.let_go is None else max(0, 1 - (self.clock.elapsed() - self.let_go) / self.MS)
        line = QPainterPath(self.at(*self.seen[0]))
        for q in self.seen[1:]:
            line.lineTo(self.at(*q))
        for pen, o in ((QPen(DEEP, 6), 0.5), (QPen(QColor(ACCENT), 3.2), 0.95)):
            pen.setCapStyle(Qt.RoundCap)
            pen.setJoinStyle(Qt.RoundJoin)
            p.setOpacity(fade * o)
            p.strokePath(line, pen)
        p.setOpacity(fade)
        p.setPen(QPen(QColor(ACCENT), 2.4))
        p.drawEllipse(self.at(*self.start), 9, 9)


class Cues(QObject):
    """show({...}) with "k": click, type, scroll, drag, ask or clear, and mark or unmark for drawings that stay (glass.py)."""

    def __init__(self):
        super().__init__()
        import glass  # it takes its color from here
        self.outline, self.splash, self.trail, self.glass = Outline(), Splash(), Trail(), glass.Glass()

    def show(self, m):
        kind, box = m["k"], m.get("box")
        if kind == "mark":
            return self.glass.show(m)
        if kind == "unmark":
            return self.glass.show({"clear": True})
        if kind == "clear":
            return self.outline.end()
        if box:
            self.outline.around(box, kind == "ask")
        elif not self.outline.isHidden():
            self.outline.end()
        if kind in ("click", "scroll"):
            self.splash.hit(m["x"], m["y"], m.get("came"), m.get("dy", 0))
        if kind == "drag":
            self.trail.follow(m["points"])
