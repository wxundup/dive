"""The scenes of tests/marks.py and tests/drawing.py, and every mark and cue at several moments, painted by the Python version without a window: glass_scenes.py FOLDER
crates/glass/examples/scenes.rs paints the same ones from the scenes.json it leaves there."""
import json, math, os, sys
from types import SimpleNamespace
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
from web import *
from PySide6.QtCore import QPointF, QRectF
from PySide6.QtGui import QColor, QPainter
import cues, glass, sketch
to, scenes = sys.argv[1], []; os.makedirs(to, exist_ok=True)
here = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "pages")

def scene(name, w, h, k, back, marks=(), acts=()):
    """back: a color or a picture. marks: (mark, how far it is). acts: what cues.py draws."""
    if isinstance(back, str): im = QImage(w, h, QImage.Format_RGB888); im.fill(QColor(back))
    else: im = QImage(back.data, w, h, w * 3, QImage.Format_RGB888).copy()
    im.save(os.path.join(to, name + "-back.png"))
    p = QPainter(im); p.setRenderHint(QPainter.Antialiasing); told = []
    for i, (m, f) in enumerate(marks):
        m = {"seed": (i * .377 + .11) % 1, "roof": 0, **{a: b for a, b in m.items() if b is not None}}
        p.save(); glass.draw(p, m, f, k); p.restore(); told.append({**m, "f": f})
    for a in acts:
        s, me = a["s"], SimpleNamespace(devicePixelRatioF=lambda s=a["s"]: s, at=lambda x, y, s=a["s"]: QPointF(x / s, y / s))
        p.save(); p.scale(s, s)
        if a["k"] == "outline": me.box, me.stay = a["box"], a["stay"]; cues.Outline.draw(me, p, a["at"])
        if a["k"] == "splash":
            x, y = a["x"] / s, a["y"] / s; p.translate(x - 54, y - 54); me.width = me.height = lambda: 108; me.dy, me.tail = a["dy"], a["tail"]; me.arrows = lambda *q: cues.Splash.arrows(me, *q); cues.Splash.draw(me, p, a["at"])
        if a["k"] == "trail": me.seen, me.start, me.MS, me.let_go = a["way"], a["way"][0], 220, 0; me.clock = SimpleNamespace(elapsed=lambda: (1 - a["fade"]) * 220); cues.Trail.draw(me, p, 0)
        p.restore()
    p.end(); im.save(os.path.join(to, name + "-python.png")); scenes.append(dict(name=name, k=k, marks=told, acts=list(acts)))

# --- the pages ---
def page(name, w, h): v = Page(QUrl.fromLocalFile(os.path.join(here, name + ".html")).toString(), w, h); spin(1300); return v
inbox = page("inbox", 1280, 900); where = lambda w: json.loads(inbox.js(f"where('{w}')")); pic = inbox.picture()
scene("inbox-gold", 1280, 900, 1, pic, [(dict(shape="circle", box=b), 1) for b in where("gold") if b[3] < 900])
b = where("friday")[0]
scene("inbox-note", 1280, 900, 1, pic, [(dict(shape="box", box=b, label="Lunch is here"), 1), (dict(shape="arrow", points=[(b[2] + 180, b[1] + 60), (b[2] + 12, b[3] - 4)]), 1)] + [(dict(shape="underline", box=c, color="blue"), 1) for c in where("friday")[1:]] + [(dict(shape="highlight", box=c), 1) for c in where("gold")[:6]])
sales = page("sales", 1280, 860); pic = sales.picture(); at = lambda q: json.loads(sales.js(f"(()=>{{const b={q}.getBoundingClientRect();return JSON.stringify([b.left,b.top,b.right,b.bottom])}})()"))
x, row = at("x"), at("t.rows[4]")
scene("sales-arrow", 1280, 860, 1, pic, [(dict(shape="arrow", points=[(x[0] - 100, x[3] + 110), (x[0] + 10, x[3] + 6)], label="Click here"), 1), (dict(shape="circle", box=row, color="red"), 1)])
FLOW = {"nodes": ["Customer asks for a refund", {"text": "Within 14 days?", "shape": "diamond"}, "Give the money back", {"text": "Is it broken?", "shape": "diamond"}, "Offer a voucher", {"text": "Say sorry", "shape": "ellipse"}], "links": [[0, 1], [1, 2, "yes"], [1, 3, "no"], [3, 2, "yes"], [3, 4, "no"], [2, 5], [4, 5], [5, 0, "again"]]}
for way in ("down", "right"): scene("flow-" + way, 1280, 860, 1, pic, [(m, 1) for m in sketch.marks(sketch.fit(sketch.flow({**FLOW, "way": way}), (90, 60, 1190, 800)), 1, card=True)])
ITEMS = [{"t": "rect", "x": 60, "y": 60, "w": 220, "h": 110, "text": "Kitchen", "color": "blue"}, {"t": "ellipse", "x": 340, "y": 60, "w": 200, "h": 120, "text": "Two\nlines", "fill": "yellow", "color": "orange"}, {"t": "diamond", "x": 600, "y": 50, "w": 180, "h": 150, "text": "Größe?", "fill": True, "color": "green"}, {"t": "triangle", "x": 840, "y": 50, "w": 160, "h": 140, "color": "#111"},
         {"t": "arrow", "points": [[280, 115], [340, 120]], "color": "white"}, {"t": "line", "x": 60, "y": 230, "x2": 1000, "y2": 250, "text": "a wall"}, {"t": "path", "points": [[80, 420], [160, 300], [260, 440], [380, 290], [470, 430], [560, 330]], "color": "pink"}, {"t": "text", "x": 620, "y": 300, "text": "Notes in black\n日本語 and naïve café", "color": "black", "size": 28}, {"t": "text", "x": 620, "y": 400, "text": "small and purple", "color": "purple", "size": 14}, {"t": "arrow", "points": [[80, 520], [300, 470], [500, 560], [800, 500]], "text": "the way", "color": "red"}]
for back, name in (("#ffffff", "white"), ("#20242b", "dark")): scene("sketch-" + name, 1060, 620, 1, back, [(m, 1) for m in sketch.marks(sketch.clean(ITEMS))])

# --- every mark at several moments ---
def all_marks(k):
    out = []
    for c, f in enumerate((.12, .35, .6, .85, 1)):
        o = lambda x, y, w, h: [(20 + c * 250 + x) * k, y * k, (20 + c * 250 + x + w) * k, (y + h) * k]; q = lambda x, y: ((20 + c * 250 + x) * k, y * k)
        for m in (dict(shape="circle", box=o(20, 50, 80, 22)), dict(shape="circle", box=o(140, 40, 60, 50), color="red", fill=.3, within="blue"), dict(shape="box", box=o(20, 130, 90, 26), color="green", label="Here"), dict(shape="ellipse", box=o(140, 116, 70, 46), color="black"), dict(shape="underline", box=o(20, 190, 90, 18), color="blue"), dict(shape="strike", box=o(140, 190, 70, 18), color="red"),
                  dict(shape="highlight", box=o(20, 236, 90, 18)), dict(shape="highlight", box=o(140, 236, 70, 18), color="pink"), dict(shape="check", box=o(20, 280, 30, 26)), dict(shape="cross", box=o(80, 280, 26, 26)), dict(shape="number", box=o(150, 282, 50, 20), n=7), dict(shape="number", box=o(200, 282, 20, 20), n=12, color="white"), dict(shape="arrow", points=[q(20, 390), q(100, 340)], color="orange", label="Click here"), dict(shape="arrow", points=[q(130, 336), q(170, 392), q(215, 350)], color="purple"),
                  dict(shape="path", points=[q(20, 440), q(60, 410), q(90, 450), q(120, 415)], wide=3.2, color="yellow"), dict(shape="line", points=[q(140, 440), q(215, 412)], color="#3355aa"), dict(shape="text", text="A note", box=o(50, 480, 2, 2)), dict(shape="text", text="Plain", plain=True, box=o(140, 470, 70, 24), size=20, color="green"), dict(shape="polygon", points=[q(30, 520), q(90, 520), q(60, 560)], paper=True, color="blue"), dict(shape="arrow", points=[q(130, 525), q(170, 525), q(170, 560), q(215, 560)], corners=True)): out.append((m, f))
    return out
for back, name in (("#f4f5f7", "light"), ("#1e2126", "dark")): scene("marks-" + name, 1290, 590, 1, back, all_marks(1))
scene("marks-150", 1935, 885, 1.5, "#f4f5f7", all_marks(1.5))
LONG = "This is a long label that a model wrote and that has to be broken into several lines so that all of it can be read"
scene("labels", 1200, 520, 1, "#d9dee5", [(dict(shape="box", box=[420, 180, 560, 210], label=LONG), 1), (dict(shape="box", box=[60, 14, 160, 40], label="No room above"), 1), (dict(shape="arrow", points=[(300, 330), (120, 330)], label="From the right"), 1), (dict(shape="arrow", points=[(620, 330), (800, 340)], label="From the left"), 1), (dict(shape="arrow", points=[(1000, 420), (1010, 300)], label="From below"), 1), (dict(shape="arrow", points=[(1100, 200), (1090, 300)], label="From above 🎉"), 1),
      (dict(shape="text", text="日本語のメモ und “Größe”", box=[200, 450, 202, 452]), 1), (dict(shape="text", text=LONG, box=[640, 460, 642, 462], size=18), 1), (dict(shape="text", text="WAVE To AV", plain=True, box=[900, 100, 1100, 160], size=40, color="blue"), 1)])

# --- what Dive does ---
def acts(s):
    out, W = [], [[60 + i * 9, 40 + 22 * math.sin(i / 3)] for i in range(24)]
    for c, k in enumerate((.02, .1, .25, .4, .6, .85)):
        x = lambda v: (20 + c * 200 + v) * s
        out += [dict(k="outline", box=[x(20), 30 * s, x(150), 64 * s], stay=False, at=k, s=s), dict(k="splash", x=x(80), y=150 * s, dy=0, tail=[-.8, .6, 48], at=k, s=s), dict(k="splash", x=x(80), y=260 * s, dy=0, tail=None, at=k, s=s), dict(k="splash", x=x(80), y=360 * s, dy=-3, tail=None, at=k, s=s), dict(k="splash", x=x(140), y=360 * s, dy=3, tail=None, at=k, s=s)]
        if c < 3: out.append(dict(k="trail", way=[[x(20) + (a - 60) * s, (b + 400) * s] for a, b in W], fade=(1, .6, .2)[c], s=s))
        else: out.append(dict(k="outline", box=[x(20), 420 * s, x(150), 454 * s], stay=True, at=(.05, .15, 1)[c - 3], s=s))
    return out
for s, back in ((1, "#f4f5f7"), (1, "#1e2126"), (1.5, "#f4f5f7")): scene(f"cues-{int(s * 100)}-{'dark' if back[1] == '1' else 'light'}", int(1230 * s), int(490 * s), s, back, acts=acts(s))
json.dump(scenes, open(os.path.join(to, "scenes.json"), "w", encoding="utf-8"), ensure_ascii=False); print(len(scenes), "scenes"); sys.stdout.flush(); os._exit(0)
