"""Where the page of the Python version puts everything on an answer card: the golden data for crates/ui/tests/cards.rs.
Run with the Python of the old version, from its folder's neighbour: ../dive/.venv/Scripts/python tests/golden/ui.py
ui.py <folder> <states | cards | research | ...>: instead, the pictures of tests/shots.py one by one, to lay beside those of crates/ui/examples/shots.rs.
The window is far off the screen and never gets the keyboard."""
import json, os, random, sys
HERE = os.path.dirname(os.path.abspath(__file__))
OLD = os.path.abspath(os.path.join(HERE, "..", "..", "..", "dive"))
sys.path.insert(0, OLD)
FOLDER = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else ""
os.chdir(OLD)
sys.stdout.reconfigure(encoding="utf-8")
import sketch

short = [["Monday", 6], ["Tuesday", 9], ["Wednesday", 7.5], ["Thursday", 4], ["Friday, the day of the summer party", 2.25]]
visits = [["March", 1200], ["April", 1310], ["May", 1490], ["June", 1280], ["July", 1520], ["August", 1610]]
mail = dict(kind="flow", nodes=["Mail arrives", {"text": "From a person?", "shape": "diamond"}, "Reply today", "Archive it", "Done"], links=[[0, 1], [1, 2, "yes"], [1, 3, "no"], [2, 4], [3, 4], [4, 0, "next"]])
CARDS = [
    dict(title="Hours this week", text="Tuesday was the longest day, with 9 hours.", view=dict(kind="bars", unit="h", items=short)),
    dict(title="Visitors since March", text="Up by about a third, with one dip in June.", view=dict(kind="line", items=visits)),
    dict(title="The two plans compared", text="The yearly plan saves $24.", view=dict(kind="table", columns=["", "Monthly", "Yearly"], rows=[["Price a year", "$120", "$96"], ["Cancel any time", "Yes", "No"], ["Storage", "50 GB", "200 GB"]])),
    dict(title="Turn on two-step sign-in", view=dict(kind="steps", items=["Open Settings and choose Security", "Select Two-step sign-in, then Turn on", "Scan the code with your phone and type the six digits it shows"])),
    dict(title="How a mail is handled", text="Only mail from people needs you.", view=mail),
    dict(title="Profit by quarter", text="The second quarter lost money.", view=dict(kind="bars", unit="$", items=[["Q1", 1400], ["Q2", -620], ["Q3", 880]])),
    dict(title="Build steps", view=dict(kind="flow", way="right", nodes=["Code", "Test", "Ship"], links=[[0, 1], [1, 2, "passes"]])),
    dict(title="A very long title that the model wrote although it was asked for a short one", text="And a text without spaces: " + "abcdefghij" * 9, view=dict(kind="table", columns=["Name"], rows=[["x" * 60, "12"]])),
]
WORDS = "a of is to Pay Bill Mira table Office reading Thursday invoice 12 $4.50 1,204 91% GmbH übergroß Donaudampfschiff (new) e-mail 2026-01-04 user@example.com https://example.com/a/b 日本語 yes/no and/or".split()


def more():
    """Odd ones: signs, units, huge and tiny numbers, empty cells, letters of other scripts, long words, every shape."""
    yield dict(title="", text="Only words, and no title.", view=None)
    yield dict(title="A title", text="And its text, which is long enough that it needs a second line on the card. " * 3, view=None)
    yield dict(title="", text="W" * 400, view=None)
    yield dict(title="W" * 80, text="i" * 400, view=None)
    for unit in ("", "%", "°C", "€", "£", "km/h", "kilograms or", "WWWWWWWWWWWW", "$", "s"):
        yield dict(title=f"Unit {unit}", view=dict(kind="bars", unit=unit, items=[["All", 100000], ["None", 0], ["Little", .004], ["Below", -99999.95], ["Some words in a row that are long", 1234.56], ["Donaudampfschifffahrtsgesellschaft", 9.995]]))
    yield dict(title="All below", view=dict(kind="bars", unit="%", items=[["a", -1], ["b", -2.5], ["c", -10]]))
    yield dict(title="Nothing", view=dict(kind="bars", items=[["a", 0], ["", 0]]))
    yield dict(title="One", text="1", view=dict(kind="bars", items=[["日本語の長い名前がここにあります", 5]]))
    yield dict(title="Eight", view=dict(kind="bars", items=[[f"Row number {n} of the eight", (n - 3) ** 3 / 7] for n in range(12)]))
    for items, unit in (([["a", 1], ["b", 1]], ""), ([["a", 0], ["b", 0], ["c", 0]], "%"), ([["Start", -5], ["End", 5]], "°C"), ([[f"Day {n}", (n * 37 % 11) - 4.5] for n in range(30)], "$"), ([["low", 90], ["high", 100]], "km"), ([["low", 10], ["high", 100]], "km"),
                        ([["A name that is as long as names can be he", 1], ["Another name that is as long as they get.", 99999]], "kilograms or"), ([["", 3], ["", 1], ["", 2]], "")):
        yield dict(title="A line", text="With words.", view=dict(kind="line", items=items, unit=unit))
    r = random.Random(7)
    text = lambda n: " ".join(r.choice(WORDS) for _ in range(r.randint(0, n)))
    for n in range(60):
        cols, rows = r.randint(1, 4), r.randint(1, 8 if n % 6 == 0 else 4)
        number = [r.random() < .4 for _ in range(cols)]
        cell = lambda c: r.choice(["$12", "1,204.5", "-3", "91%", "50 GB", "€4", "", "7"]) if number[c] else text(r.choice([1, 2, 4, 12]))
        yield dict(title=f"Table {n}", text=text(9), view=dict(kind="table", columns=[text(2) for _ in range(cols)] if n % 4 else [], rows=[[cell(c) for c in range(cols if r.random() < .85 else r.randint(1, cols))] for _ in range(rows)]))
    yield dict(title="Empty cells", view=dict(kind="table", columns=["", ""], rows=[["", ""], ["", ""]]))
    yield dict(title="More columns than cells", view=dict(kind="table", columns=["a", "b", "c", "d"], rows=[["1"], ["2", "3"]]))
    yield dict(title="As full as it gets", text="t" * 400, view=dict(kind="table", columns=["Column heads can be long too" + "x" * 9] * 4, rows=[["word " * 12] * 4] * 8))
    for n in range(8):
        yield dict(title=f"Steps {n}", text=text(5), view=dict(kind="steps", items=[text(r.choice([1, 6, 24])) or "x" for _ in range(r.randint(1, 8))]))
    yield dict(title="No spaces", view=dict(kind="steps", items=["m" * 160, "Wörter und 日本語" * 9]))
    shapes = ["rect", "diamond", "ellipse", "circle", "triangle", "box", "", "text"]
    for n in range(40):
        count = r.choice([1, 2, 3, 4, 5, 6, 8, 12]) if n % 9 else 1
        nodes = [{"text": text(r.choice([1, 3, 7])), "shape": r.choice(shapes)} if r.random() < .6 else text(3) or "x" for _ in range(count)]
        links = [[r.randrange(count), r.randrange(count), r.choice(["", "", "yes", "no", "when it is late", "日本"])] for _ in range(r.randint(0, count + 1))]
        yield dict(title=r.choice(["Flow", "How the work goes from one to the next, all of it"]), text=text(20), view=dict(kind="flow", way=r.choice(["down", "right"]), nodes=nodes, links=links))


# every line of text, and every mark, from the left top corner of the card
LOOK = r"""(() => {
  const root = document.querySelector('.card'); root.getAnimations({ subtree: true }).forEach((a) => a.finish());
  const o = root.getBoundingClientRect(), n = (v) => Math.round(v * 100) / 100, at = (r) => [n(r.left - o.left), n(r.top - o.top), n(r.width), n(r.height)];
  const words = [], walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const t = walk.currentNode, g = document.createRange(); if (!t.data) continue; g.selectNodeContents(t);
    const rows = []; for (const r of g.getClientRects()) { const a = at(r), last = rows[rows.length - 1]; if (last && Math.abs(last[1] - a[1]) < 2) { const x = Math.min(last[0], a[0]); last[2] = n(Math.max(last[0] + last[2], a[0] + a[2]) - x); last[0] = x; } else rows.push(a); }
    words.push([t.data, rows]);
  }
  const some = (s) => [...root.querySelectorAll(s)].map((e) => at(e.getBoundingClientRect()));
  const shapes = [...root.querySelectorAll('svg:not(.i) :is(rect, ellipse, polygon, polyline, circle, line):not(marker *)')].map((e) => { const b = e.getBBox(), m = e.getScreenCTM(); return [e.tagName, n(b.x * m.a + m.e - o.left), n(b.y * m.d + m.f - o.top), n(b.width * m.a), n(b.height * m.d)]; });
  return JSON.stringify({ w: root.offsetWidth, h: root.offsetHeight, words, shapes, bars: some('.c-bars b'), cells: some('th, td'), svg: some('svg:not(.i)'), buttons: some('button') });
})()"""


def main():
    import app as A
    from PySide6.QtCore import QEventLoop, Qt, QTimer
    from PySide6.QtWidgets import QApplication
    qt = QApplication([])
    qt.setQuitOnLastWindowClosed(False)
    bridge = A.Bridge()
    w = A.Shape(bridge)
    w.setAttribute(Qt.WA_ShowWithoutActivating)
    w.move(-6000, 80)
    w.resize(*w.SIZE)
    w.show()

    def spin(ms):
        l = QEventLoop()
        QTimer.singleShot(ms, l.quit)
        l.exec()

    def ask(code):
        out, l = [], QEventLoop()
        w.page().runJavaScript(code, lambda v: (out.append(v), l.quit()))
        QTimer.singleShot(5000, l.quit)
        l.exec()
        return out[0] if out else None
    send = lambda **m: bridge.event.emit(json.dumps(m))
    st = lambda phase, text="", hint="", running=False, **k: send(type="state", phase=phase, text=text, hint=hint, running=running, **k)
    spin(1500)
    send(type="settings", settings=dict(mode="wake", talk_key="right ctrl", idle_mark=True, model="glm"), cloud=True, claude=True)
    st("idle")
    spin(300)
    out = []
    wanted = [(c, {}) for c in CARDS + list(more())]
    wanted += [(dict(c, text=c.get("text") or "x"), k) for c, k in (
        (dict(CARDS[4], text="The evidence comes from small studies, mostly with college students, so it points in a direction and settles nothing. " * 3), dict(report="a.html")), (dict(CARDS[0], text="Lyrics lowered every score a little. " * 9), dict(report="a.html")),
        (dict(title="Lyrics and instrumental music while studying", text="Music with lyrics lowered memory scores a little in a study of 136 students. Instrumental music made no clear difference, although many students feel that it helps. " + "The evidence comes from small studies, mostly with college students, so it points in a direction and settles nothing. " * 3, view=dict(kind="flow", nodes=["Lyrics playing", "Speech competes for attention", "Recall drops a little"], links=[[0, 1], [1, 2, "so"]])), dict(report="a.html")),
        (dict(title="Lyrics against silence, drop in score", text="Lyrics lowered every score a little. " * 9, view=dict(kind="bars", items=[["Recall", -.32], ["Pictures", -.33], ["Reading", -.19]], unit="d")), dict(report="a.html")),
        (dict(title="Compare the three printers", text="The cheaper printer wins. Its price is from March, so check it before you order."), dict(job="1", files=1)), (dict(title="Both", text="Words."), dict(job="1", files=3, report="a.html")), (dict(title="", text="Only words"), dict(job="1", files=2)), (dict(CARDS[6]), dict(report="b.html")))]
    for n, (c, k) in enumerate(wanted):
        card = {**sketch.card(c), **k}
        st("say", "x", card=card)
        spin(400 if not n else 45)
        got = ask(LOOK)
        out.append(dict(card=card, page=json.loads(got)))
    to = os.path.join(HERE, "..", "..", "crates", "ui", "tests", "golden", "cards.json")
    with open(to, "w", encoding="utf-8", newline="\n") as f:
        f.write("[\n" + ",\n".join(json.dumps(o, ensure_ascii=False, separators=(",", ":")) for o in out) + "\n]\n")
    print(len(out), "cards,", os.path.getsize(to) // 1024, "KB, dpr", w.devicePixelRatioF())


def pictures(folder, which):
    path = os.path.join(OLD, "tests", "shots.py")
    with open(path, encoding="utf-8") as f:
        code = f.read()
    for a, b in (('s.save(f"{OUT}/{name}.png")', '[im.save(f"{OUT}/{name}-{n}.png") for n, im in enumerate(shots)]'), ('os.path.join(os.path.dirname(__file__), "..", "bench", "shots")', repr(folder))):
        assert a in code
        code = code.replace(a, b)
    sys.argv = [path, which]
    exec(compile(code, path, "exec"), {"__name__": "__main__", "__file__": path})


if len(sys.argv) > 2:
    pictures(FOLDER, sys.argv[2])
main()
sys.stdout.flush()
os._exit(0)
