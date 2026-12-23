"""Where the mouse counts as over Dive, and whether it holds still there. The real Shape window and page with invented
words, far off screen. GetCursorPos is replaced in this process only, so the real mouse never moves and no window takes
the keyboard. DIVE=folder tests another version, SCALE=1.5 another screen scale. Draws bench/shots/hover-<version>.png.
Coordinates below are page pixels in the 460 wide window. "Cold": the cursor came from far away. "Warm": it came from the bar."""
import ctypes, json, math, os, sys, time, types
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DIVE = os.path.abspath(os.path.join(ROOT, os.environ.get("DIVE") or "."))
VERSION = "now" if DIVE == ROOT else os.path.basename(DIVE)
os.environ["QT_ENABLE_HIGHDPI_SCALING"], os.environ["QT_SCALE_FACTOR"] = "0", os.environ.get("SCALE", "1")
sys.path.insert(0, DIVE)
import app as A
from ctypes.wintypes import HWND, RECT
from PIL import Image, ImageDraw
from PySide6.QtCore import QEvent, QPointF, QRect, Qt
from PySide6.QtGui import QMouseEvent
from PySide6.QtWidgets import QApplication

qt = QApplication([])
A.game_in_front = lambda: False  # whatever the user has on screen must not hide the test window
spot, began, failed = [0, 0], time.time(), []


def cursor(ref):
    ref._obj.x, ref._obj.y = spot
    return 1


A.user32.GetCursorPos = cursor
LEFT = A.user32.GetSystemMetrics(76)  # left edge of all screens together
AWAY, MID = (20, 420), 0  # MID, the middle of the window, is read from the window: versions differ in width


def check(name, good, detail=""):
    if not good:
        failed.append(name)
    print("PASS" if good else "FAIL", name + (f": {detail}" if detail else ""))


def spin(ms):
    end = time.time() + ms / 1000
    while True:
        qt.processEvents()
        if time.time() >= end:
            return
        time.sleep(.001)


class Window(A.Shape):
    """The real shape, kept off screen, with a cursor of its own and a note of every hover change."""
    def __init__(self, i):
        self.i, self.cur, self.changes, self.on, self.shaped, self.calls = i, AWAY, 0, False, 0.0, []
        bridge = A.Bridge()
        super().__init__(bridge)
        self.stub = types.SimpleNamespace(shape=self, core=None)
        bridge.called.connect(self.heard_page)
        bridge.event.connect(self.heard_app)

    def place(self):
        area = QApplication.primaryScreen().availableGeometry()  # sized like the real one, only far to the left
        wide, high = min(self.SIZE[0], area.width()), min(self.SIZE[1], area.height())
        self.setGeometry(QRect(LEFT - (self.i + 1) * (wide + 40), area.top(), wide, high))

    def open(self):  # the real one takes the keyboard: the same state and message, without that
        self.panel, self.style = True, None
        self.touch()
        self.tell(type="open")

    def heard_page(self, name, value):
        self.calls.append(name)
        if name == "shape":
            self.shaped = time.time()
        if name != "look":
            A.App.on_call(self.stub, name, value)

    def heard_app(self, s):
        m = json.loads(s)
        if m["type"] == "hover":
            self.changes, self.on = self.changes + 1, m["on"]

    def touch(self):
        r, at = self.devicePixelRatioF(), RECT()
        A.user32.GetWindowRect(HWND(int(self.winId())), ctypes.byref(at))
        spot[:] = [round(at.left + self.cur[0] * r), round(at.top + self.cur[1] * r)]
        super().touch()

    def through(self):
        return bool(A.user32.GetWindowLongPtrW(HWND(int(self.winId())), -20) & self.THROUGH)

    def send(self, **m):
        self.bridge.event.emit(json.dumps(m))

    def state(self, phase, text="", hint="", running=False, **k):
        m = dict(type="state", phase=phase, text=text, hint=hint, running=running, idleMark=True, **k)
        self.follow(m)
        self.send(**m)

    def js(self, code):
        got = []
        self.page().runJavaScript(code, got.append)
        end = time.time() + 3
        while not got and time.time() < end:
            spin(2)
        return json.loads(got[0]) if got and got[0] else None


# What is on screen: the bar's rectangle and every solid pixel of the character, every second pixel.
DRAWN = """(()=>{const s=document.querySelector('.skin'),r=s.getBoundingClientRect(),pip=[];
for(const c of document.querySelectorAll('canvas.pip,canvas.paws')){const b=c.getBoundingClientRect(),k=c.width/b.width,d=c.getContext('2d').getImageData(0,0,c.width,c.height).data;
for(let y=0;y<b.height;y+=2)for(let x=0;x<b.width;x+=2){if(d[(Math.floor(y*k)*c.width+Math.floor(x*k))*4+3]>140)pip.push([Math.round(b.left+x),Math.round(b.top+y)])}}
return JSON.stringify({bar:+getComputedStyle(s).opacity>.5?[r.left,r.top,r.right,r.bottom]:null,pip,view:document.querySelector('.stage').dataset.view})})()"""


def far(d, x, y):
    """How far a point is from everything drawn, 0 when on it. The bar has corners of 24."""
    best = 1e9
    if d["bar"]:
        l, t, r, b = d["bar"]
        k = min(24, (r - l) / 2, (b - t) / 2)
        dx, dy = max(l + k - x, 0, x - (r - k)), max(t + k - y, 0, y - (b - k))
        best = max(0, math.hypot(dx, dy) - k)
    return min(best, min((math.hypot(x - a, y - b) for a, b in d["pip"]), default=1e9))


# --- resting the cursor, by hand: touch() is called as fast as the page answers ---
def until_still(w, least=0.0, answer=.25):
    """Calls touch until the page has answered every hover change and nothing has moved for a moment. A third change is a loop."""
    start, seen, waiting = time.time(), w.changes, 0.0
    first, stirred = w.changes, start
    while True:
        w.touch()
        now = time.time()
        if w.changes != seen:
            seen, waiting, stirred = w.changes, now, now
            if w.changes - first >= 3:
                return
        answered = not waiting or w.shaped >= waiting or now - waiting > answer
        if now - start >= least and answered and now - max(stirred, w.shaped) > .022:
            return
        yield


def together(jobs):
    """Runs one generator for each window at the same time."""
    jobs = list(jobs)
    while jobs:
        qt.processEvents()
        for j in list(jobs):
            if next(j, StopIteration) is StopIteration:
                jobs.remove(j)
        time.sleep(.001)


def move(w, p):
    w.cur = p


def to_bar(w, least=0.0):
    """The cursor on the bar with the bar showing, as after coming down from the character. If the version under test
    does not show it from there (the flicker leaves that to chance), hover is switched on by hand."""
    move(w, BAR)
    yield from until_still(w, least)
    if not w.on:
        w.over = True
        w.tell(type="hover", on=True)
    start = time.time()
    while w.through() and time.time() - start < .6:  # until the page has said how big the bar is
        w.touch()
        yield
    yield from until_still(w, least)


def sweep(w, points, warm, least, out, answer):
    """Rests on each point. out[p] = (hover changes, hovering, lets the click through, what a click would hit)."""
    for p in points:
        if warm and not (w.on and w.cur == BAR):
            yield from to_bar(w, least)
        elif not warm and w.on:
            move(w, AWAY)
            yield from until_still(w, least, answer)
        before = w.changes
        move(w, p)
        yield from until_still(w, least, answer)
        out[p] = (w.changes - before, w.on, w.through(), None)
    move(w, AWAY)
    yield from until_still(w, least, answer)


def grid(windows, points, warm, least=0.0, answer=.25):
    out, n = {}, len(windows)
    rows = sorted({y for _, y in points})
    # whole rows to each window, so that neighbours follow each other
    together(sweep(w, [p for y in rows[i::n] for p in points if p[1] == y], warm, least, out, answer) for i, w in enumerate(windows))
    return out


# --- the app's own 40 ms timer ---
def rest(windows, points, warm, ms=1000):
    """The same as a person holding the mouse still for a second. Several windows rest on several points at once."""
    out = {}
    for w in windows:
        w.mouse.start()
    for i in range(0, len(points), len(windows)):
        now = list(zip(windows, points[i:i + len(windows)]))
        for w, _ in now:
            move(w, AWAY)
        if warm:
            together(to_bar(w, .1) for w, _ in now)
        spin(350)
        before = [w.changes for w, _ in now]
        for w, p in now:
            move(w, p)
        spin(ms)
        for (w, p), b in zip(now, before):
            out[p] = (w.changes - b, w.on, w.through())
    for w in windows:
        w.mouse.stop()
        move(w, AWAY)
    together(until_still(w, .2) for w in windows)
    return out


def walk(w, corners, out, name, speed=150):
    """Moves along straight lines at a calm speed with the app's own timer, and counts hover changes. Run with together()."""
    def pause(secs):
        end = time.time() + secs
        while time.time() < end:
            yield
    w.mouse.stop()
    move(w, AWAY)
    yield from until_still(w, .15)
    move(w, corners[0])
    w.mouse.start()
    yield from pause(.4)
    before = w.changes
    for a, b in zip(corners, corners[1:]):
        took, start = max(.05, math.dist(a, b) / speed), time.time()
        while (part := (time.time() - start) / took) < 1:
            move(w, (a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part))
            yield
        move(w, b)
    yield from pause(.5)
    w.mouse.stop()
    out[name] = w.changes - before, w.on


def click(w, p):
    """A click made inside this program, handed to the page. It only counts if the window would have taken it."""
    if w.through():
        return "passes through the window"
    target, at = w.focusProxy(), QPointF(*p)
    for kind, held in ((QEvent.MouseMove, Qt.NoButton), (QEvent.MouseButtonPress, Qt.LeftButton), (QEvent.MouseButtonRelease, Qt.NoButton)):
        button = Qt.NoButton if kind == QEvent.MouseMove else Qt.LeftButton
        QApplication.sendEvent(target, QMouseEvent(kind, at, target.mapToGlobal(at), button, held, Qt.NoModifier))
        spin(25)
    return None


def waited(w, name, ms=500):
    end = time.time() + ms / 1000
    while name not in w.calls and time.time() < end:
        spin(5)
    return name in w.calls


windows = [Window(i) for i in range(10)]
for w in windows:
    w.appear()
    w.mouse.stop()
for _ in range(100):
    spin(100)
    if all("shape" in w.calls for w in windows):
        break
spin(600)
for w in windows:
    w.send(type="settings", settings=dict(mode="wake", talk_key="f10", idle_mark=True, model="haiku"), keys=[], mics=[], commands=[])
    w.state("idle")
spin(900)
w = windows[0]
MID = w.width() // 2
idle = w.js(DRAWN)
pipx, pipy = [p[0] for p in idle["pip"]], [p[1] for p in idle["pip"]]
BUNNY = (MID, round(sum(pipy) / len(pipy)))
BAR = (MID, 76)
print(f"{VERSION}: {DIVE}  scale {w.devicePixelRatioF()}  window {w.width()} by {w.height()} at left {w.geometry().left()} (off screen)")
print(f"character drawn x {min(pipx)}..{max(pipx)}  y {min(pipy)}..{max(pipy)}")


def timed(p, want, limit=1.5):
    """Seconds of the app's own timer until hover becomes what is wanted, so that a delayed version is given its time."""
    move(w, p)
    start = time.time()
    while w.on != want and time.time() - start < limit:
        spin(5)
    return time.time() - start


w.send(type="hover", on=True)  # asked of the page directly, so the bar is measured even if the mouse cannot hold it open
spin(900)
peek = w.js(DRAWN)
w.send(type="hover", on=False)
spin(700)
w.mouse.start()
move(w, AWAY)
spin(400)
enter = timed(BUNNY, True)
spin(600)
leave = timed(AWAY, False)
w.mouse.stop()
spin(300)
LEAST = max(enter, leave)
LEAST = 0.0 if LEAST < .1 else LEAST + .05
print(f"hover on after {enter * 1000:.0f} ms, off after {leave * 1000:.0f} ms; bar drawn {[round(v) for v in peek['bar'] or []]} ({peek['view']})")

# 1. Every 4 px around the character and the bar, coming from far away and coming from the bar.
points = [(x, y) for y in range(0, 161, 4) for x in range(MID - 168, MID + 173, 4)]
maps = {}
grace = getattr(type(w), "GRACE", 0)
type(w).GRACE, quick = 0, max(0.0, LEAST - grace)  # the grids look for places that flicker without the moment of grace, which is stricter and quicker
for warm, name in ((False, "cold"), (True, "warm")):
    t = time.time()
    # from the bar only the points within 32 px of the drawing can differ from coming from far away
    asked = [p for p in points if far(peek, *p) <= 32] if warm else points
    maps[name] = grid(windows, asked, warm, min(quick, .25))
    print(f"grid {name}: {len(asked)} points in {time.time() - t:.0f} s")
for name, got in maps.items():
    flick = [p for p, r in got.items() if r[0] > 1]
    check(f"holds still at every resting point ({name})", not flick, f"{len(flick)} points flicker" + (f", x {min(p[0] for p in flick)}..{max(p[0] for p in flick)} y {min(p[1] for p in flick)}..{max(p[1] for p in flick)}" if flick else ""))
    wrong = [p for p, r in got.items() if r[0] <= 1 and not r[2] and far(peek if r[1] else idle, *p) > 16.5]
    check(f"further than 16 px from everything drawn the click goes through ({name})", not wrong, f"{len(wrong)} points do not" + (f", worst {max(far(peek if got[p][1] else idle, *p) for p in wrong):.0f} px at {max(wrong, key=lambda p: far(peek if got[p][1] else idle, *p))}" if wrong else ""))
    style = [p for p, r in got.items() if r[0] <= 1 and r[1] == r[2]]
    check(f"hover and click-through agree ({name})", not style, f"{len(style)} points")
    where = idle if name == "cold" else peek
    # 2 px of slack at the outline, where the drawing is soft
    on = [p for p in points if far(where, *p) <= 1.5]
    dead = [p for p in on if p in got and got[p][0] > 1 or not got[p][1]]
    check(f"all that is drawn counts as hovering ({name}, {'character' if name == 'cold' else 'character and bar'})", not dead, f"{len(dead)} of {len(on)} points do not" + (f", e.g. {dead[:4]}" if dead else ""))

# 2. A click wherever it hovers. First what the page has under each such point, then real clicks on the outline of the area.
type(w).GRACE = grace
hovering = [p for p in points if any(p in maps[n] and maps[n][p][1] and maps[n][p][0] <= 1 for n in maps)]
together([to_bar(w, LEAST)])
spin(500)
miss = w.js("JSON.stringify(%s.filter(p=>!document.elementFromPoint(p[0],p[1])?.closest('button')))" % json.dumps(hovering)) or []
check("every hovering point has something to click under it (bar showing)", not miss, f"{len(miss)} of {len(hovering)} points have nothing" + (f", e.g. {miss[:4]}" if miss else ""))
steady = {p for p in hovering if maps["cold"][p][:2] in ((0, True), (1, True))}
edge = sorted(p for p in steady if any((p[0] + dx, p[1] + dy) not in steady for dx, dy in ((4, 0), (-4, 0), (0, 4), (0, -4))))
tries = [BUNNY] + edge[::max(1, len(edge) // 16)]
for name in ("cold", "warm"):
    bad = []
    places = tries if name == "cold" else [BUNNY, (BUNNY[0] - 14, BUNNY[1]), (BUNNY[0] + 14, BUNNY[1]), (BUNNY[0], min(pipy) + 3), BAR]
    for p in places:
        w.mouse.stop()
        move(w, AWAY)
        together([until_still(w, LEAST)])
        if name == "warm":
            together([to_bar(w, LEAST)])
        move(w, p)
        w.mouse.start()
        spin(max(250, LEAST * 1000 + 100))
        w.calls.clear()
        why = click(w, p) or (None if waited(w, "open") else "the page did nothing")
        if why:
            bad.append((p, why))
        else:
            spin(60)
            w.send(type="close")
            waited(w, "panel")
            w.panel, w.style = False, None
            spin(150)
    w.mouse.stop()
    check(f"a click opens the panel ({name}, {len(places)} places)", not bad, f"{len(bad)} did not: {bad[:4]}" if bad else "")

# 3. A second of real time at places round the character and between it and the bar.
spots = [(MID + dx, y) for y in (14, 26, 38, 48, 56, 76) for dx in (-60, -24, -10, 0, 10, 24, 60)]
for warm, name in ((False, "cold"), (True, "warm")):
    got = rest(windows, spots, warm)
    flick = {p: r[0] for p, r in got.items() if r[0] > 1}
    check(f"holds still for a second on the app's own timer ({name}, {len(spots)} places)", not flick, f"{len(flick)} flicker, up to {max(flick.values())} changes a second at {max(flick, key=flick.get)}" if flick else "")
    differs = [p for p in got if p in maps[name] and (got[p][0] > 1) != (maps[name][p][0] > 1)]
    if differs:
        print(f"note: the real timer and the grid differ at {len(differs)} places ({name}): {differs[:5]}")

# 4. Walking. One change is coming on (or going off). More is the flicker.
top, pl, pr = min(pipy), min(pipx), max(pipx)
bl, bt, br, bb = [round(v) for v in peek["bar"]]
mid, low = (bt + bb) // 2, bb - 4
walks = (
        ("from above", [(MID, -30), BUNNY], 1), ("from the left", [(MID - 110, BUNNY[1]), BUNNY], 1), ("from the right", [(MID + 110, BUNNY[1]), BUNNY], 1),
        ("from below", [(MID, bb + 60), BUNNY], 1), ("diagonally", [(MID - 100, 150), BUNNY, (MID + 100, 0)], 2),
        ("bunny to bar and back three times", [BUNNY] + [(MID, mid), BUNNY] * 3, 0),
        ("along the top of the character", [(pl + 4, top + 4), (pr - 4, top + 4), (pl + 4, top + 4)], 1),
        ("down the left side of the character into the bar", [(pl + 4, top + 6), (pl + 4, mid), (pl + 4, top + 6)], 1),
        ("down the right side of the character into the bar", [(pr - 4, top + 6), (pr - 4, mid), (pr - 4, top + 6)], 1),
        ("along the bottom of the bar", [BUNNY, (MID, low), (bl + 14, low), (br - 14, low)], 0),
        ("along the top of the bar, across the character", [BUNNY, (bl + 14, bt + 3), (br - 14, bt + 3), (bl + 14, bt + 3)], 2),
        ("down both ends of the bar", [BUNNY, (bl + 5, mid), (bl + 12, low), (bl + 5, mid), (br - 5, mid), (br - 12, low)], 0))
walked = {}
for i in range(0, len(walks), len(windows)):
    together(walk(v, corners, walked, name) for v, (name, corners, _) in zip(windows, walks[i:i + len(windows)]))
for name, _, most in walks:
    n, on = walked[name]
    check(f"walk {name}", n <= most, f"{n} hover changes, at most {most} expected" + ("" if on else ", ends off"))

# 5. Taller states: the same rules, every 8 px over a bigger area.
LONG = "I found three train times for Saturday morning. The first leaves at 8:12 and gets in at 9:47, the second at 9:03 with one change, and the third at 10:30, which is the cheapest of them."
states = (("a long message", lambda w: w.state("say", LONG, "Invented for a test")),
          ("the ask view", lambda w: w.state("asking", "Delete 14 files in the Old drafts folder", "Say yes or no", code="Remove-Item drafts\\*.txt")),
          ("the panel", lambda w: (w.state("idle"), w.open())))
extra = {}
for name, show in states:
    for v in windows:
        v.panel, v.style = False, None
        v.state("idle")
    spin(250)
    for v in windows:
        show(v)
    spin(900)
    d = w.js(DRAWN)
    if not d or not d["bar"]:
        check(f"{name} shows", False)
        continue
    l, t, r, b = d["bar"]
    area = [(x, y) for y in range(0, min(w.height() - 2, int(b) + 33), 8) for x in range(max(2, int(l) - 40) // 8 * 8 + 6, min(w.width() - 1, int(r) + 41), 8)]
    got = grid(windows, area, False, min(quick, .25), .04)  # the view does not change with hover here
    flick = [p for p, g in got.items() if g[0] > 1]
    wrong = [p for p, g in got.items() if not g[2] and far(d, *p) > 16.5]
    dead = [p for p in area if far(d, *p) <= 1.5 and (got[p][2] or not got[p][1])]
    check(f"{name}, bar {r - l:.0f} by {b - t:.0f}: holds still", not flick, f"{len(flick)} of {len(area)} points flicker" if flick else "")
    check(f"{name}: further than 16 px goes through", not wrong, f"{len(wrong)} points do not, e.g. {wrong[:4]}" if wrong else "")
    check(f"{name}: all that is drawn takes the mouse", not dead, f"{len(dead)} points do not, e.g. {dead[:6]}" if dead else "")
    extra[name] = (d, got)
    if name == "the ask view":
        move(w, AWAY)
        together([until_still(w, LEAST)])
        yes = w.js("JSON.stringify((r=>[r.left+r.width/2,r.top+r.height/2])(document.querySelector('.yes').getBoundingClientRect()))")
        move(w, tuple(yes))
        together([until_still(w, LEAST)])
        w.calls.clear()
        check("the ask view: a click on Allow arrives", not click(w, yes) and waited(w, "answer"))
check("the real mouse was never read or moved, and no test window has the keyboard", A.user32.GetCursorPos is cursor and A.user32.GetForegroundWindow() not in [int(v.winId()) for v in windows])

# The map. Green: hovering and still. Red: flickers. Blue outline: hovering but the click would go through. White outline: what is drawn.
S, SW, SH = 3, 344, 164


def panel(got, d, label):
    img = Image.new("RGB", (SW * S, SH * S + 26), (58, 62, 68))
    pen, ox = ImageDraw.Draw(img), MID - 170
    at = lambda x, y: ((x - ox) * S, y * S + 26)
    for (x, y), g in got.items():
        colour = (226, 76, 60) if g[0] > 1 else (66, 160, 92) if g[1] else None
        if colour:
            pen.rectangle([at(x - 2, y - 2), at(x + 2 - 1 / S, y + 2 - 1 / S)], fill=colour)
    for x, y in d["pip"]:
        pen.rectangle([at(x, y), at(x + 1, y + 1)], fill=(247, 178, 127))
    if d["bar"]:
        l, t, r, b = d["bar"]
        pen.rounded_rectangle([at(l, t), at(r, b)], radius=min(24, (b - t) / 2) * S, outline=(255, 255, 255), width=2)
    pen.text((8, 7), label, fill=(255, 255, 255))
    return img


flicks = {n: sum(1 for r in g.values() if r[0] > 1) for n, g in maps.items()}
parts = [panel(maps["cold"], idle, f"{VERSION}: coming from far away, {flicks['cold']} flicker points. Green hovers, red flickers. Drawn: character at rest"),
         panel(maps["warm"], peek, f"{VERSION}: coming from the bar, {flicks['warm']} flicker points. Drawn: character and bar")]
sheet = Image.new("RGB", (parts[0].width, sum(p.height for p in parts) + 8), (0, 0, 0))
sheet.paste(parts[0], (0, 0))
sheet.paste(parts[1], (0, parts[0].height + 8))
out = os.path.join(ROOT, "bench", "shots", f"hover-{VERSION}.png")
sheet.save(out)
print(f"map {out}")
print(f"{'FAILED ' + str(len(failed)) if failed else 'ALL PASS'} in {time.time() - began:.0f} s")
sys.stdout.flush()
os._exit(1 if failed else 0)
