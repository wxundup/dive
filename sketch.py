"""Turns what a model describes into a drawing: shapes at places on the screen, or a flowchart that Dive lays out itself.
The same drawing becomes ink on the glass (glass.py) or real shapes on a whiteboard (canvas.py)."""
import math, random

from PySide6.QtGui import QFont, QFontMetricsF

SHAPES = {"rect": "rect", "rectangle": "rect", "box": "rect", "square": "rect", "ellipse": "ellipse", "circle": "ellipse", "oval": "ellipse", "diamond": "diamond", "triangle": "triangle",
          "arrow": "arrow", "line": "line", "path": "path", "pen": "path", "freedraw": "path", "curve": "path", "text": "text", "label": "text"}
LINE = 1.25  # height of a line of text


def number(v, name):
    try:
        v = float(v)
    except (TypeError, ValueError):
        raise ValueError(f"{name} is not a number")
    if not math.isfinite(v) or abs(v) > 1e5:
        raise ValueError(f"{name} is out of range")
    return v


def lines(text, wide):
    """The text in lines of at most that many letters."""
    out = []
    for part in str(text).split("\n"):
        row = ""
        for w in part.split():
            if row and len(row) + len(w) + 1 > wide:
                out.append(row)
                row = ""
            row = f"{row} {w}".strip()
        out.append(row)
    return out or [""]


def width(text, size, family="Segoe UI Variable Text"):
    font = QFont(family)
    font.setPixelSize(100)
    return QFontMetricsF(font).horizontalAdvance(text) * size / 100


def clean(items, k=1.0):
    """What the model wrote, checked and completed: {"t", "box" or "points", "text", "color", "fill", "size"}. k: screen pixels for each point of text size."""
    out = []
    for it in items[:200]:
        t = SHAPES.get(str(it.get("t") or it.get("shape") or it.get("type") or "").lower())
        if not t:
            raise ValueError(f"unknown shape {it.get('t')!r}. Use rect, ellipse, diamond, triangle, arrow, line, path or text")
        o = dict(t=t, color=it.get("color"), fill=it.get("fill"), size=max(8.0, min(200.0, number(it.get("size") or 18, "size"))) * k)
        if it.get("text") not in (None, "") or it.get("label"):
            o["text"] = str(it.get("text") or it.get("label"))[:400]
        if t in ("arrow", "line", "path"):
            p = it.get("points") or it.get("path") or [[it.get("x"), it.get("y")], [it.get("x2"), it.get("y2")]]
            o["points"] = [(number(q[0], "x"), number(q[1], "y")) for q in p[:400]]
            if len(o["points"]) < 2:
                raise ValueError(f"{t} needs two points")
        elif t == "text":
            if not o.get("text"):
                raise ValueError("text needs its words")
            rows = o["text"].split("\n")
            w, h = max(width(r, o["size"]) for r in rows), o["size"] * LINE * len(rows)
            x, y = number(it.get("x"), "x"), number(it.get("y"), "y")
            o["box"] = (x, y, x + max(w, number(it.get("w") or 0, "w")), y + h)
        else:
            x, y, w, h = (number(it.get(n), n) for n in ("x", "y", "w", "h"))
            if w <= 0 or h <= 0:
                raise ValueError("w and h must be more than 0")
            o["box"] = (x, y, x + w, y + h)
        out.append(o)
    if not out:
        raise ValueError("there is nothing in items to draw")
    return out


def flow(chart, k=1.0, roomy=1.0, tight=False):
    """A flowchart, laid out in rows so that lines run one way. roomy: more space around the words, for wider letters. {"nodes": ["Start", {"text": "New?", "shape": "diamond"}], "links": [[0, 1], [1, 2, "yes"]], "way": "down" or "right"}."""
    nodes = [n if isinstance(n, dict) else {"text": str(n)} for n in (chart.get("nodes") or [])[:40]]
    if not nodes:
        raise ValueError("a flow needs nodes")
    links = []
    for e in chart.get("links") or []:
        a, b = int(e[0]), int(e[1])
        if not (0 <= a < len(nodes) and 0 <= b < len(nodes)):
            raise ValueError(f"the link {e} points to a node that is not there. Nodes count from 0")
        links.append((a, b, str(e[2]) if len(e) > 2 and e[2] else ""))
    if links:  # models lose count: a box without any line follows the one before it
        links += [(i - 1, i, "") for i in range(1, len(nodes)) if not any(i in e[:2] for e in links)]
    right, size = str(chart.get("way", "down")).startswith("r"), 16.0
    boxes = []
    for n in nodes:
        diamond = SHAPES.get(str(n.get("shape", "")).lower()) == "diamond"
        rows = lines(n.get("text", ""), 13 if diamond else 20)
        w, h = max(width(r, size) for r in rows) * roomy, len(rows) * size * LINE * roomy
        boxes.append((max(130, w * 2 + 30), max(74, h * 2 + 28), rows, diamond) if diamond else (max(96, w + 36), max(50, h + 26), rows, diamond))  # a diamond holds words of half its size
    # rows: as far from the start as the longest way there, leaving out links that go back
    level, state = [0] * len(nodes), [0] * len(nodes)
    back = set()

    def visit(i):
        state[i] = 1
        for n, (a, b, _) in enumerate(links):
            if a == i:
                if state[b] == 1:
                    back.add(n)
                elif state[b] == 0:
                    visit(b)
        state[i] = 2
    for i in range(len(nodes)):
        state[i] or visit(i)
    for _ in nodes:
        for n, (a, b, _) in enumerate(links):
            if n not in back:
                level[b] = max(level[b], level[a] + 1)
    rank = [[i for i in range(len(nodes)) if level[i] == n] for n in range(max(level) + 1)]
    for _ in range(4):  # beside what they are linked to, so that lines cross less
        for n, row in enumerate(rank):
            spot = {i: p / max(1, len(r) - 1) if len(r) > 1 else .5 for r in rank for p, i in enumerate(r)}
            near = lambda i: [spot[a] for a, b, _ in links if b == i and level[a] < n] or [spot[i]]
            n and row.sort(key=lambda i: sum(near(i)) / len(near(i)))
    along, across = (0, 1) if right else (1, 0)
    gap = (74 if any(t for *_, t in links) else 54) * (.72 if tight else 1)
    if right and any(t for *_, t in links):
        gap = max(gap, max(width(t, 13) for *_, t in links) + 44)
    beside = 62 if any(t for *_, t in links) and not right else 40
    at, pos = 0.0, {}
    for row in rank:
        deep = max(boxes[i][along] for i in row)
        whole = sum(boxes[i][across] for i in row) + beside * (len(row) - 1)
        above = [pos[a][across] + boxes[a][across] / 2 for i in row for n, (a, b, _) in enumerate(links) if b == i and a in pos and n not in back]
        c = (sum(above) / len(above) if above else 0) - whole / 2  # under what leads to them
        for i in row:
            a, b = at + (deep - boxes[i][along]) / 2, c
            pos[i] = (a, b) if right else (b, a)
            c += boxes[i][across] + beside
        at += deep + gap
    out = [dict(t="diamond" if d else SHAPES.get(str(nodes[i].get("shape", "")).lower(), "rect"), box=(pos[i][0], pos[i][1], pos[i][0] + w, pos[i][1] + h), text="\n".join(rows), color=nodes[i].get("color"), fill=nodes[i].get("fill"), size=size, node=i)
           for i, (w, h, rows, d) in enumerate(boxes)]
    sides = [min(o["box"][across] for o in out), max(o["box"][2 + across] for o in out)]
    for n, (a, b, text) in enumerate(links):
        p, q = out[a]["box"], out[b]["box"]
        mid = lambda r: ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
        if a == b:
            continue
        if n in back or level[b] - level[a] > 1 and any(i not in (a, b) and pos[i][across] < max(mid(p)[across], mid(q)[across]) + 10 and out[i]["box"][2 + across] > min(mid(p)[across], mid(q)[across]) - 10 for r in rank[level[a] + 1:level[b]] for i in r):
            # around the outside, on the side where both boxes are the last of their row; otherwise through the gap between the rows
            ends = [(rank[level[i]][0] == i, rank[level[i]][-1] == i) for i in (a, b)]
            s = 1 if sum(e[1] for e in ends) >= sum(e[0] for e in ends) else 0
            sides[s] += 34 if s else -34
            side, w, edge, lane = sides[s], 1 if s else -1, 2 + across if s else across, gap * .3
            pts = [(p[edge], mid(p)[along]), (side, mid(p)[along])] if ends[0][s] else [(mid(p)[across], p[2 + along] + 3), (mid(p)[across], p[2 + along] + lane), (side, p[2 + along] + lane)]
            seg = len(pts) - 1
            pts += [(side, mid(q)[along]), (q[edge] + 5 * w, mid(q)[along])] if ends[1][s] else [(side, q[along] - lane), (mid(q)[across], q[along] - lane), (mid(q)[across], q[along] - 5)]
            pts = [(y, x) if right else (x, y) for x, y in pts]
        else:
            seg = 0
            u, v = mid(p)[across], mid(q)[across]
            pts = [(u, p[2 + along] + 3), (v, q[along] - 5)] if level[b] > level[a] else [(u, p[along] - 3), (v, q[2 + along] + 5)]
            if level[b] == level[a]:
                s = 1 if mid(q)[across] > mid(p)[across] else -1
                pts = [((p[2 + across] + 3) if s > 0 else p[across] - 3, mid(p)[along]), ((q[across] - 5) if s > 0 else q[2 + across] + 5, mid(q)[along])]
            pts = [(y, x) if right else (x, y) for x, y in pts]
        out.append(dict(t="arrow", points=pts, text=text or None, color=None, fill=None, size=13.0, link=(a, b), bent=len(pts) > 2, seg=seg))
    return resize(out, k)


def bounds(items):
    xs = [v for o in items for v in ([o["box"][0], o["box"][2]] if "box" in o else [p[0] for p in o["points"]])]
    ys = [v for o in items for v in ([o["box"][1], o["box"][3]] if "box" in o else [p[1] for p in o["points"]])]
    return min(xs), min(ys), max(xs), max(ys)


def resize(items, k, dx=0.0, dy=0.0):
    """Every place times k, then moved."""
    f = lambda p: (p[0] * k + dx, p[1] * k + dy)
    return [{**o, "size": o["size"] * k, **({"box": (*f(o["box"][:2]), *f(o["box"][2:]))} if "box" in o else {"points": [f(p) for p in o["points"]]})} for o in items]


def fit(items, area, most=1.0):
    """In the middle of an area, smaller if it has to be."""
    l, t, r, b = bounds(items)
    k = min(most, (area[2] - area[0]) / max(1, r - l), (area[3] - area[1]) / max(1, b - t))
    return resize(items, k, (area[0] + area[2]) / 2 - (l + r) / 2 * k, (area[1] + area[3]) / 2 - (t + b) / 2 * k)


def corners(o):
    """The outline of a shape as points."""
    if "points" in o:
        return o["points"]
    l, t, r, b = o["box"]
    x, y = (l + r) / 2, (t + b) / 2
    if o["t"] == "diamond":
        return [(x, t), (r, y), (x, b), (l, y), (x, t)]
    if o["t"] == "triangle":
        return [(x, t), (r, b), (l, b), (x, t)]
    if o["t"] == "ellipse":
        return [(x + math.cos(a / 40 * math.tau) * (r - l) / 2, y + math.sin(a / 40 * math.tau) * (b - t) / 2) for a in range(41)]
    return [(l, t), (r, t), (r, b), (l, b), (l, t)]


def marks(items, k=1.0, card=False):
    """The drawing as ink for glass.py. card: boxes are filled dark, so a flowchart can be read over anything."""
    out = []
    for o in items:
        style = dict(color=o["color"], wide=2.6)
        solid = card and o["t"] in ("rect", "ellipse", "diamond", "triangle")
        if solid:
            style["paper"] = True
        elif o.get("fill"):
            style["fill"] = .3
            style["within"] = o["fill"] if isinstance(o["fill"], str) else None
        if o["t"] in ("rect", "ellipse"):
            out.append(dict(shape=o["t"], box=o["box"], **style))
        elif o["t"] in ("diamond", "triangle"):
            out.append(dict(shape="polygon", points=corners(o)[:-1], **style))
        elif o["t"] != "text":
            out.append(dict(shape="arrow" if o["t"] == "arrow" else "path" if o["t"] == "path" else "line", points=list(o["points"]), corners=o.get("bent", False), **{**style, "wide": 2.6 if o["t"] != "path" else 3.2}))
        if o.get("text"):
            box = o.get("box")
            if not box:
                p = o["points"]
                a, b = (p[o["seg"]], p[o["seg"] + 1]) if o.get("bent") else (p[len(p) // 2 - 1], p[len(p) // 2]) if len(p) > 2 else (p[0], p[-1])
                x, y = (a[0] + b[0]) / 2, (a[1] + b[1]) / 2
                out.append(dict(shape="text", text=o["text"], box=(x - 1, y - 1, x + 1, y + 1), size=o["size"] / k))
                continue
            out.append(dict(shape="text", plain=True, text=o["text"], box=box, size=o["size"] / k, color="#f8f2ec" if solid else o["color"], halo=not solid, left=o["t"] == "text"))
    return out


# --- whiteboards --------------------------------------------------------------
INK = {"red": "#e03131", "orange": "#e8590c", "yellow": "#f08c00", "green": "#2f9e44", "blue": "#1971c2", "purple": "#6741d9", "pink": "#c2255c", "white": "#ffffff", "black": "#1e1e1e", "gray": "#868e96"}
WASH = {"red": "#ffc9c9", "orange": "#ffd8a8", "yellow": "#ffec99", "green": "#b2f2bb", "blue": "#a5d8ff", "purple": "#d0bfff", "pink": "#fcc2d7", "white": "#ffffff", "black": "#ced4da", "gray": "#e9ecef"}


def excalidraw(items, k=1.0, dice=None, tldraw=False):
    """The drawing as Excalidraw's own elements, which tldraw reads too. k: units on the whiteboard for each screen pixel.
    tldraw knows four sizes of text, and arrows without corners."""
    if tldraw:
        plain = []
        for o in items:
            if o.get("bent"):
                p = o["points"]
                plain += [dict(o, t="line", points=[a, b], text=o["text"] if i == o["seg"] else None, link=None, bent=False) for i, (a, b) in enumerate(zip(p[:-2], p[1:-1]))] + [dict(o, points=p[-2:], text=None, link=None, bent=False)]
            else:
                plain.append(o)
        items = [dict(o, size=min((16, 20, 28, 36), key=lambda v: abs(v - o["size"] * k)) / k) for o in plain]
    dice, out, ids = dice or random.Random(), [], {}
    name = lambda: "".join(dice.choice("abcdefghijklmnopqrstuvwxyz0123456789") for _ in range(18))
    paint = lambda c, table, other: table.get(str(c).lower(), c if str(c).startswith("#") else other) if c else other
    base = lambda t, x, y, w, h, o: dict(id=name(), type=t, x=x, y=y, width=w, height=h, angle=0, strokeColor=paint(o["color"], INK, "#1e1e1e"), backgroundColor=paint(o["fill"] if isinstance(o.get("fill"), str) else o["color"] if o.get("fill") else None, WASH, "transparent"),
                                         fillStyle="solid", strokeWidth=2, strokeStyle="solid", roughness=1, opacity=100, groupIds=[], frameId=None, roundness=None, seed=dice.randrange(1, 2 ** 31), version=1, versionNonce=dice.randrange(1, 2 ** 31), isDeleted=False, boundElements=[], updated=1, link=None, locked=False)

    def words(o, text, x, y, inside=None):
        size = max(6, round(o["size"] * k, 1) if not tldraw else round(o["size"] * k))
        rows = text.split("\n")
        w, h = max(width(r, size) for r in rows) * 1.06, size * LINE * len(rows)
        e = base("text", x - (w / 2 if inside else 0), y - (h / 2 if inside else 0), w, h, {**o, "fill": None})
        return {**e, "text": text, "originalText": text, "fontSize": size, "fontFamily": 5, "textAlign": "center" if inside else "left", "verticalAlign": "middle" if inside else "top", "containerId": inside, "lineHeight": LINE, "autoResize": True}

    for o in items:
        if o["t"] == "text":
            out.append(words(o, o["text"], o["box"][0] * k, o["box"][1] * k))
            continue
        if "box" in o and o["t"] != "triangle":
            l, t, r, b = (v * k for v in o["box"])
            e = base({"rect": "rectangle"}.get(o["t"], o["t"]), l, t, r - l, b - t, o)
            e["roundness"] = {"type": 3} if o["t"] == "rect" else {"type": 2} if o["t"] == "diamond" else None
            if "node" in o:
                ids[o["node"]] = e
            middle = (l + r) / 2, (t + b) / 2
        else:
            pts = [(x * k, y * k) for x, y in corners(o)]
            xs, ys = [p[0] for p in pts], [p[1] for p in pts]
            e = base("freedraw" if o["t"] == "path" else "arrow" if o["t"] == "arrow" else "line", *pts[0], max(xs) - min(xs), max(ys) - min(ys), o)
            e["points"] = [[x - pts[0][0], y - pts[0][1]] for x, y in pts]
            if o["t"] == "path":
                e.update(pressures=[], simulatePressure=True, lastCommittedPoint=None)
            else:
                e.update(startBinding=None, endBinding=None, startArrowhead=None, endArrowhead="arrow" if o["t"] == "arrow" else None, lastCommittedPoint=None)
                if o["t"] == "arrow" and not o.get("bent") and len(pts) > 2:
                    e["roundness"] = {"type": 2}
            if o.get("link") and all(i in ids for i in o["link"]):
                a, b = (ids[i] for i in o["link"])
                e["startBinding"], e["endBinding"] = ({"elementId": n["id"], "focus": 0, "gap": 4} for n in (a, b))
                for n in (a, b):
                    n["boundElements"].append({"id": e["id"], "type": "arrow"})
            middle = ((pts[0][0] + pts[-1][0]) / 2, (pts[0][1] + pts[-1][1]) / 2)
        out.append(e)
        if o.get("text"):
            s = words(o, o["text"], *middle, inside=e["id"])
            e["boundElements"].append({"id": s["id"], "type": "text"})
            out.append(s)
    return out


# --- answers with a picture ---------------------------------------------------
def card(a):
    """What the model wants to show in Dive's bar, checked and shortened for the page: {"title", "text", "view"}."""
    v, short = a.get("view") or {}, lambda s, n: " ".join(str(s).split())[:n]
    kind = str(v.get("kind") or "").lower()
    out = {"title": short(a.get("title") or "", 80), "text": short(a.get("text") or "", 400), "view": None}
    if kind in ("bars", "line"):
        items = [(short(i[0], 40), number(i[1], "a value")) for i in (v.get("items") or v.get("points") or [])[:24 if kind == "line" else 8]]
        if len(items) < (2 if kind == "line" else 1):
            raise ValueError(f"{kind} needs items as [name, number]")
        out["view"] = {"kind": kind, "items": items, "unit": short(v.get("unit") or "", 12)}
    elif kind == "table":
        rows = [[short(c, 60) for c in r[:4]] for r in (v.get("rows") or [])[:8]]
        if not rows:
            raise ValueError("a table needs rows")
        out["view"] = {"kind": kind, "columns": [short(c, 30) for c in (v.get("columns") or [])[:4]], "rows": rows}
    elif kind == "steps":
        items = [short(i, 160) for i in (v.get("items") or [])[:8]]
        if not items:
            raise ValueError("steps needs items")
        out["view"] = {"kind": kind, "items": items}
    elif kind == "flow":
        items = flow(v, tight=True)
        l, t, r, b = bounds(items)
        l = min([l] + [(o["points"][o["seg"]][0] + o["points"][o["seg"] + 1][0]) / 2 - len(o["text"]) * 3.6 - 4 for o in items if o.get("bent") and o.get("text")])
        r = max([r] + [(o["points"][o["seg"]][0] + o["points"][o["seg"] + 1][0]) / 2 + len(o["text"]) * 3.6 + 4 for o in items if o.get("bent") and o.get("text")])
        items = resize(items, 1.0, 8 - l, 8 - t)
        out["view"] = {"kind": kind, "w": round(r - l + 16), "h": round(b - t + 16), "items": [{"t": o["t"], "text": o.get("text"), "seg": o.get("seg", 0), **({"box": [round(x, 1) for x in o["box"]]} if "box" in o else {"points": [[round(x, 1) for x in p] for p in o["points"]]})} for o in items]}
    elif kind:
        raise ValueError("kind is bars, line, table, steps or flow")
    if not (out["view"] or out["text"]):
        raise ValueError("show needs a text or a view")
    return out
