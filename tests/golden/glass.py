"""What the Python version of sketch.py, glass.py and cues.py answers on many invented inputs, for crates/glass/tests/golden.rs. Run it from the folder of the project.
Words are measured by a simple rule here, because Qt and DirectWrite differ by fractions of a pixel. Qt's own widths are kept apart, to be compared loosely."""
import json, math, os, random, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
from PySide6.QtWidgets import QApplication
qt = QApplication.instance() or QApplication([])
import cues, glass, sketch
real_width = sketch.width
sketch.width = lambda text, size, family="": size * sum(3 + ord(c) % 7 for c in text) / 10
dice, out = random.Random(77), []

def item(o):
    return dict(t=o["t"], color=o["color"], fill=o["fill"], size=o["size"], text=o.get("text"), box=o.get("box"), points=o.get("points") or [], node=o.get("node"), link=o.get("link"), bent=o.get("bent", False), seg=o.get("seg", 0))
def back(o):
    """An item from its JSON, as Rust gets it."""
    o = {k: v for k, v in o.items() if v is not None or k in ("color", "fill", "text")}
    if "box" in o: o.pop("points"); o["box"] = tuple(o["box"])
    else: o["points"] = [tuple(p) for p in o["points"]]
    if "link" in o: o["link"] = tuple(o["link"])
    return o
def mark(m):
    name = lambda c: None if not c else c if isinstance(c, str) else repr(c)
    return dict(shape=m["shape"], box=m.get("box"), points=m.get("points") or [], color=name(m.get("color")), text=m.get("text"), wide=m.get("wide"), fill=m.get("fill"), within=m.get("within"), paper=m.get("paper", False), corners=m.get("corners", False), plain=m.get("plain", False), size=m.get("size"), halo=m.get("halo", True), left=m.get("left", False))
def case(name, fn, *args):
    args = json.loads(json.dumps(args))
    try: got = {"ok": fn(*args)}
    except ValueError as e: got = {"error": str(e)}
    except Exception: got = {"error": None}  # Python fell over it. Any refusal will do.
    out.append({"f": name, "in": args, **json.loads(json.dumps(got))})
    return got.get("ok")

WORDS = ["Start", "is it so?", "New customer", "Größe prüfen", "日本語のテキスト", "naïve café", "🎉 party", "a", "", "averyveryverylongwordthatdoesnotbreakanywhere", "Read the mail, then answer it by noon", "x\ny", "  spaced   out  ", "tab\there", "“Quote” – it’s", "Ελληνικά", "مرحبا", "1,000 €", "O'Brien \"Bob\"", "end."]
text = lambda: " ".join(dice.choice(WORDS) for _ in range(dice.choice([1, 1, 1, 2, 3])))
COLORS = [None, "red", "Blue", "#123456", "#abc", "nonsense", "", "darkorchid", "GRAY", "white"]
FILLS = [None, None, True, False, "yellow", "#ffeedd", "none", "", 1, 0]

# --- lines, numbers ---
for t in WORDS + ["a b c d e f g h i j k l m n o p", "\n\n", "a\n\nb", "one\u00a0two\u2003three", "\x1cfoo\x1fbar", "word " * 60]:
    for w in (1, 5, 13, 20, 34): case("lines", sketch.lines, t, w)
    case("wrap", glass.wrap, t, 34); case("wrap", glass.wrap, t, 8)
for v in [1, 0, -5, 2.5, "3", " 4.5 ", "1e3", "1_000", "_1", "1__0", "1_", "abc", "", None, True, False, [1], {}, "inf", "-inf", "nan", "NaN", "Infinity", 1e5, 100000.5, -1e5, "1e400", 1e300, "+7", ".5", "5.", "0x10", "１２", "1 2"]: case("number", sketch.number, v, "x")

# --- items ---
def shape():
    t = dice.choice(["rect", "Rectangle", "box", "square", "ellipse", "circle", "OVAL", "diamond", "triangle", "arrow", "line", "path", "pen", "freedraw", "curve", "text", "label"]); it = {dice.choice(["t", "t", "shape", "type"]): t}
    n = lambda a=0, b=1500: dice.choice([dice.randint(a, b), round(dice.uniform(a, b), 3), str(dice.randint(a, b))])
    if t.lower() in ("arrow", "line", "path", "pen", "freedraw", "curve"):
        if dice.random() < .3: it.update(x=n(), y=n(), x2=n(), y2=n())
        else: it[dice.choice(["points", "path"])] = [[n(), n()] for _ in range(dice.randint(2, 7))]
    else:
        it.update(x=n(), y=n(), w=n(1, 600), h=n(1, 400))
    if t in ("text", "label") or dice.random() < .5: it[dice.choice(["text", "text", "label"])] = text() or "x"
    if dice.random() < .5: it["color"] = dice.choice(COLORS)
    if dice.random() < .5: it["fill"] = dice.choice(FILLS)
    if dice.random() < .4: it["size"] = dice.choice([2, 8, 14, 33.5, 500, "20", 0, None])
    return it
clean = lambda items, k: [item(o) for o in sketch.clean(items, k)]
drawings = []
for i in range(120):
    got = case("clean", clean, [shape() for _ in range(dice.randint(1, 6))], dice.choice([1.0, 1.25, 1.5, 2.0, .8163]))
    if got: drawings.append(got)
for bad in ([{"t": "blob"}], [{"t": "rect", "x": 1, "y": 1}], [{"t": "arrow", "points": [[1, 2]]}], [{"t": "text", "x": 1, "y": 2}], [{"t": "rect", "x": "a", "y": 1, "w": 2, "h": 2}], [{"t": "ellipse", "x": 1, "y": 1, "w": 1e9, "h": 2}], [], [{}], [{"t": None}], [{"t": 5}], [{"t": ["rect"]}], [{"t": "rect", "x": 1, "y": 1, "w": 0, "h": 3}],
            [{"t": "rect", "x": 1, "y": 1, "w": -4, "h": 3}], [{"t": "line", "points": [[1], [2, 3]]}], [{"t": "line", "points": [[None, 1], [2, 3]]}], [{"t": "arrow", "x": 1, "y": 2}], [{"t": "text", "text": "", "x": 1, "y": 1}], [{"t": "text", "text": 12.5, "x": 1, "y": 1}], [{"t": "text", "text": "a", "x": 1}], [{"t": "rect", "x": 1, "y": 1, "w": 5, "h": 5, "size": "big"}],
            [{"t": "it's"}], [{"t": "a'b\"c"}], [{"t": True}], [{"t": {"a": None, "b": [1, 2.0]}}], [{"t": "rect", "x": 1, "y": 1, "w": 5, "h": 5, "text": 0, "label": "L"}], [{"t": "rect", "x": 1, "y": 1, "w": 5, "h": 5, "text": "", "label": "L"}], [{"t": "text", "text": "ü" * 900, "x": 0, "y": 0}], [{"t": "rect", "x": 1, "y": 1, "w": 5, "h": 5}] * 230):
    case("clean", clean, bad, 1.0)

# --- flows ---
def chart(n):
    nodes = [dice.choice([text(), {"text": text(), **({"shape": dice.choice(["diamond", "ellipse", "rect", "Triangle", "blob", None, "Circle"])} if dice.random() < .7 else {}), **({"color": dice.choice(COLORS)} if dice.random() < .3 else {}), **({"fill": dice.choice(FILLS)} if dice.random() < .3 else {})}]) for _ in range(n)]
    links = [[dice.randrange(n), dice.randrange(n), *([dice.choice(["yes", "no", "again", "", None, "nächstes Mal", 5])] if dice.random() < .5 else [])] for _ in range(dice.randint(0, int(n * 1.6)))]
    if dice.random() < .5: links = [[i, i + 1] for i in range(n - 1)] + links[:3]
    return {"nodes": nodes, "links": links, **({"way": dice.choice(["down", "right", "r", "left", None, 3])} if dice.random() < .7 else {})}
flow = lambda c, k, roomy, tight: [item(o) for o in sketch.flow(c, k, roomy, tight)]
charts = [chart(dice.choice([1, 2, 3, 4, 5, 6, 8, 12])) for _ in range(150)] + [chart(45)]
charts += [{"way": w, "nodes": ["a", {"text": "is it so?", "shape": "diamond"}, "b", "c", "d", "left out"], "links": [[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [0, 4], [4, 0, "again"], [3, 3]]} for w in ("down", "right")]
for c in charts:
    got = case("flow", flow, c, dice.choice([1.0, 1.0, 1.5]), dice.choice([1.0, 1.25]), dice.random() < .3)
    if got: drawings.append(got)
for bad in ({}, {"nodes": []}, {"nodes": None}, {"nodes": ["a"], "links": [[0, 4]]}, {"nodes": ["a"], "links": [[-1, 0]]}, {"nodes": ["a", "b"], "links": [["0", "1"]]}, {"nodes": ["a", "b"], "links": [["a", "b"]]}, {"nodes": ["a", "b"], "links": [[0]]}, {"nodes": ["a", "b"], "links": [[0, None]]}, {"nodes": ["a", "b"], "links": [[0.9, 1.9, "x"]]}, {"nodes": [1, 2.5, None, True]}, {"nodes": ["a", "b"], "links": [[0, 7, "it's"]]}):
    case("flow", flow, bad, 1.0, 1.0, False)

# --- what becomes of them ---
for i, d in enumerate(drawings):
    if i % 3 == 0: case("marks", lambda d, k, card: [mark(m) for m in sketch.marks([back(o) for o in d], k, card)], d, dice.choice([1.0, 1.5]), dice.random() < .5)
    if i % 4 == 0: case("bounds", lambda d: sketch.bounds([back(o) for o in d]), d)
    if i % 6 == 0: case("fit", lambda d, area, most: [item(o) for o in sketch.fit([back(o) for o in d], area, most)], d, [dice.randint(0, 300), dice.randint(0, 300), dice.randint(400, 2000), dice.randint(400, 1400)], dice.choice([1.0, 1.0, 2.0]))
    if i % 5 == 0: case("corners", lambda d: [sketch.corners(back(o)) for o in d], d[:4])
    if i % 4 == 1: case("excalidraw", lambda d, k, seed, tl: sketch.excalidraw([back(o) for o in d], k, random.Random(seed), tl), d[:14], dice.choice([1.0, .75, 1 / 1.3]), dice.randint(0, 2 ** 40), i % 8 == 1)

# --- answers ---
CARDS = [{"title": "T", "view": {"kind": "bars", "items": [["a", "3"]]}}, {}, {"view": {"kind": "pie", "items": []}}, {"title": "x"}, {"text": "x"}, {"view": {"kind": "bars", "items": [["a", "many"]]}}, {"view": {"kind": "table"}}, {"view": {"kind": "steps"}}, {"view": {"kind": "steps", "items": ["one", 2, None, " a  b ", "x" * 300]}},
         {"title": "Sales", "text": "By  month\n\nin 2025 " + "ä" * 500, "view": {"kind": "Line", "points": [[i, i * 1.5] for i in range(30)], "unit": "million dollars"}}, {"view": {"kind": "line", "items": [["a", 1]]}}, {"view": {"kind": "bars", "items": [[2024, -3], [2.5, 0], [1e-5, 1], [1e17, 2], [True, 3], [None, 4], ["日本", 5]], "unit": "%"}}, {"view": {"kind": "bars", "items": [["a"]]}}, {"view": {"kind": "bars", "items": []}},
         {"title": "Bakery " * 30, "view": {"kind": "table", "columns": ["Month", "Loaves", 3, 4, 5], "rows": [["Jan", 1240, 1.0, None, 9], [], ["y" * 90, [1, "a"], {"k": 0.1}]] + [["r"]] * 9}}, {"title": 5, "text": 7.25}, {"title": None, "text": None, "view": None}, {"text": "0", "view": {"kind": ""}}, {"view": {"kind": "bars", "items": [["a", 1e9]]}}, {"view": {"kind": "table", "rows": [["a"]]}}, {"text": " \n ", "view": {}}]
for a in CARDS: case("card", sketch.card, a)
for c in charts[::2]: case("card", sketch.card, {"title": "Flow", "view": {**c, "kind": "flow"}})
case("card", sketch.card, {"view": {"kind": "flow"}})

# --- the hand on the glass ---
def area():
    l, t = dice.uniform(-2000, 3000), dice.uniform(-500, 1500); return [l, t, l + dice.choice([4, 30, 80, 400, 1900]) * dice.uniform(.8, 1.2), t + dice.choice([4, 14, 30, 200, 900]) * dice.uniform(.8, 1.2)]
for i in range(60): case("loop", glass.loop, area(), dice.choice([dice.random(), dice.random(), 0.0, 1.0, 3, 12345678.75, -.4, 1e-9]), dice.choice([1.0, 1.25, 1.5, 2.0]))
for i in range(20): case("rounded", glass.rounded, *area(), dice.uniform(1, 12))
for i in range(30): case("smooth", glass.smooth, [[dice.uniform(0, 900), dice.uniform(0, 900)] for _ in range(dice.choice([1, 2, 3, 4, 9]))], dice.choice([10, 10, 4]))
for v in (-1, 0, .1, .5, .99, 1, 7): case("ease", glass.ease, v)
def ink(name): c = glass.ink(name); return [c.red(), c.green(), c.blue(), c.alpha(), c.lightness()]
for n in [None, "", "red", "RED", "Orange", "yellow", "green", "blue", "purple", "pink", "white", "black", "gray", "grey", "x-", "nonsense", "#123", "#12345", "#123456", "#80ff0000", "#123456789", "#123456789abc", "#12345g", "#", "transparent", "Dark Orchid", "darkorchid", "rebeccapurple", "lightgoldenrodyellow", "navy", "#1b1816", "#000", "#464646", "#454545", "color-mix(in srgb, red)", "tomato "]: case("ink", ink, n)
from PySide6.QtGui import QColor
for n in QColor.colorNames(): case("ink", ink, n)
for s in (0, 1, 5, 2 ** 31, 2 ** 40 + 3, .25, .1, 1 / 3, -2.5, 1e300, 5e-324):
    case("random", lambda s: (lambda r: [r.random(), r.uniform(-3, 8), r.choice(range(36)), r.randrange(1, 2 ** 31), r.random()])(random.Random(s)), s)

here = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))), "crates", "glass", "tests", "golden"); os.makedirs(here, exist_ok=True)
json.dump(out, open(os.path.join(here, "glass.json"), "w", encoding="utf-8"), ensure_ascii=False, separators=(",", ":"))
json.dump([[t, s, real_width(t, s)] for t in WORDS + ["WAVE To", "fi ffl", "The quick brown fox jumps over the lazy dog", "iiiiiiii", "MMMMMM"] if "\n" not in t and "\t" not in t for s in (13.0, 16.0, 40.0)], open(os.path.join(here, "widths.json"), "w", encoding="utf-8"), ensure_ascii=False)
print(len(out), "cases", {n: sum(o["f"] == n for o in out) for n in dict.fromkeys(o["f"] for o in out)})
