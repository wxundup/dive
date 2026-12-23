"""Marks on a made-up inbox in a hidden window: do they land on the words, follow while it scrolls, and leave when it changes? marks.py [-v]"""
import json, queue, sys, threading
from web import *
from PIL import Image
import glass, screen, sight
W, H = 1280, 900
class Off(glass.Pane):  # never on the user's screen
    def cover(self): self.resize(int(W / self.devicePixelRatioF()), int(H / self.devicePixelRatioF()))
    def refresh(self): pass
glass.Pane = Off; screen.screens = lambda: [(0, 0, W, H)]
page = Page(QUrl.fromLocalFile(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pages", "inbox.html")).toString(), W, H); spin(1200)
state = dict(now=page.picture(), front=1, frame=(0, 0, W, H)); G = glass.Glass(follow=False)
def seen():
    """The page with the ink on it, as a recording would show it."""
    a = page.picture(); im = QImage(a.data, W, H, W * 3, QImage.Format_RGB888).copy()
    from PySide6.QtGui import QPainter
    p = QPainter(im); p.setRenderHint(QPainter.Antialiasing)
    for m in list(G.marks):
        if m["seen"] > 0: p.save(); p.translate(m["dx"], m["dy"]); p.setOpacity(m["seen"]); glass.draw(p, m, glass.ease((time.perf_counter() - m["born"]) / m["takes"]), 1); p.restore()
    p.end(); return np.frombuffer(im.constBits(), np.uint8).reshape(H, im.bytesPerLine())[:, :W * 3].reshape(H, W, 3).copy()
def tick():
    if "-v" in sys.argv: state["y"] = -page.js('scrollY')
    state["now"] = seen()
timer = QTimer(interval=8, timeout=tick); timer.start()
def grab(b): return Image.fromarray(state["now"][max(0, b[1]):b[3], max(0, b[0]):b[2]])
if "-v" in sys.argv:
    _s, _f = glass.Follower.shift, glass.Follower.found
    def loud(self, g, new):
        a = time.perf_counter(); d = _s(self, g, new); b = time.perf_counter()
        if d != 0 or g["speed"]: print(f"    {a:.3f} shift {d} sum {g['sum']} real {state.get('y')} rich {int(g['ref']['rich'].sum())} free {new['free'].mean():.2f} {1000*(b-a):.0f} ms", flush=True)
        return d
    def told(self, g, spots, since, area): print(f"    {time.perf_counter():.3f} found {len(spots)} since {since} doubt {g['doubt']} lost {bool(g['lost'])}", flush=True); return _f(self, g, spots, since, area)
    glass.Follower.shift, glass.Follower.found = loud, told
G.follower = glass.Follower(G, grab, lambda x, y: state["front"], lambda h: state["frame"])
bad = 0
def check(name, ok, more=""): global bad; bad += not ok; print("PASS" if ok else "FAIL", name, more, flush=True)
def truth(w="gold"): return [b for b in json.loads(page.js(f"where('{w}')"))]  # at the start of a word, so not marigold
def placed(): return [[v + m["dx" if i % 2 == 0 else "dy"] for i, v in enumerate(glass.bounds(m))] for m in G.marks if m["on"] and not m.get("gone")]
def fit(limit=9):
    t, p = [b for b in truth() if 12 < b[1] and b[3] < H - 12], placed(); mid = lambda b: ((b[0] + b[2]) / 2, (b[1] + b[3]) / 2)
    miss = [min((max(abs(mid(a)[0] - mid(b)[0]), abs(mid(a)[1] - mid(b)[1])) for b in p), default=999) for a in t]; stray = [min((max(abs(mid(a)[0] - mid(b)[0]), abs(mid(a)[1] - mid(b)[1])) for a in truth()), default=999) for b in p]
    if "-v" in sys.argv and limit == 9: print("    strays", [([round(v) for v in b], round(q)) for q, b in zip(stray, p) if q >= limit])
    return sum(m < limit for m in miss), len(t), sum(s >= limit and 12 < b[1] and b[3] < H - 12 for s, b in zip(stray, p)), max([m for m in miss if m < 60], default=0)
def scroll(px, ms):
    """Scrolls like a mouse wheel and watches how far the marks are behind."""
    page.js(f"(()=>{{const a=scrollY,t=performance.now();(function f(){{const k=Math.min(1,(performance.now()-t)/{ms});scrollTo(0,a+{px}*k);k<1&&requestAnimationFrame(f)}})()}})()"); off, t0 = [], time.time()
    first, m = -page.js("scrollY"), next(m for m in G.marks if m["on"]); was = m["dy"]
    while time.time() - t0 < ms / 1000: spin(25); off.append(abs((m["dy"] - was) - (-page.js("scrollY") - first)))
    return sorted(off)
t = time.time(); spots = [tuple(b) for b in sight.find(sight.read(grab((0, 0, W, H))), "gold")]; found = time.time() - t
G.show(dict(marks=[dict(shape="circle", box=b) for b in spots], hwnd=1, words="gold")); spin(1400)
a = fit(); check("every gold on the page is circled", a[0] == a[1] and not a[2], f"{a[0]} of {a[1]}, {a[2]} stray, found in {found * 1000:.0f} ms"); Image.fromarray(state["now"]).save("bench/shots/marks-1.png")
off = scroll(300, 700); Image.fromarray(state["now"]).save("bench/shots/marks-2.png"); check("they keep up while it scrolls 430 px a second", off[len(off) // 2] < 28, f"half the time at most {off[len(off) // 2]:.0f} px behind, worst {off[-1]:.0f} px"); spin(900)
a = fit(); check("after scrolling they are on the words again, new ones too", a[0] == a[1] and not a[2], f"{a[0]} of {a[1]}, {a[2]} stray"); Image.fromarray(state["now"]).save("bench/shots/marks-3.png")
page.js("scrollTo(0,900)"); spin(1200); a = fit(); check("after a jump", a[0] == a[1] and not a[2], f"{a[0]} of {a[1]}, {a[2]} stray")
page.js("scrollTo(0,0)"); spin(1200); a = fit(); Image.fromarray(state['now']).save('bench/shots/marks-4.png'); check("back at the top", a[0] == a[1] and not a[2], f"{a[0]} of {a[1]}, {a[2]} stray")
state["front"] = 2; spin(500); check("hidden while another window is in front", not placed()); state["front"] = 1; spin(500); a = fit(); check("back when it is gone", a[0] == a[1], f"{a[0]} of {a[1]}")
page.js("document.body.dataset.o=r.style.display;r.style.display='none'"); spin(900); check("gone when the page shows something else", not placed(), str(len(placed())))
page.js("r.style.display=''"); spin(1500); a = fit(); check("back with the page", a[0] == a[1], f"{a[0]} of {a[1]}")
G.wipe(); spin(400); check("cleared", not G.marks and not G.follower.groups)
b = truth("friday")[0]; G.show(dict(marks=[dict(shape="box", box=b, label="Lunch is here"), dict(shape="arrow", points=[(b[2] + 180, b[1] + 60), (b[2] + 12, b[3] - 4)])], hwnd=1)); spin(900); scroll(200, 500); spin(500); n = truth("friday")
p = placed(); check("a mark without words follows as well", bool(p) and min(abs(p[0][1] - q[1]) for q in n) < 4, f"{min(abs(p[0][1] - q[1]) for q in n) if p else None} px off")
print("all good" if not bad else f"{bad} failed"); sys.stdout.flush(); os._exit(bool(bad))
