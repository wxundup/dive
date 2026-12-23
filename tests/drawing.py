"""Spoken-style commands about drawing, with a real model, on made-up pages and the real Excalidraw in a hidden window. drawing.py sales | inbox | board [model] [names of the commands to run]
Pictures of the results go to bench/shots/draw-*.png."""
import json, queue, sys, tempfile, threading
from web import *
from PIL import Image
from PySide6.QtGui import QPainter
which = sys.argv[1] if len(sys.argv) > 1 else "sales"; model = sys.argv[2] if len(sys.argv) > 2 else "haiku"; only = sys.argv[3:]; W, H = 1280, 860
here = os.path.dirname(os.path.abspath(__file__)); sys.argv = ["x", "excalidraw"]
src = open(os.path.join(here, "live_canvas.py"), encoding="utf8").read()
if which == "board": exec(src.split("def check(")[0])
else: page = Page(QUrl.fromLocalFile(os.path.join(here, "pages", which + ".html")).toString(), W, H); spin(1200)
import agent, canvas, glass, screen, sketch
from screen import View
from hands import Hands, Stopped
jobs = queue.Queue(); main = threading.current_thread()
def ui(fn, *a, **k):
    """Runs on the page's thread and waits."""
    if threading.current_thread() is main: return fn(*a, **k)
    r = queue.Queue(); jobs.put((fn, a, k, r)); ok, v = r.get()
    if not ok: raise v
    return v
def pump():
    while not jobs.empty():
        fn, a, k, r = jobs.get()
        try: r.put((True, fn(*a, **k)))
        except Exception as e: r.put((False, e))
def photo(b=(0, 0, W, H)): return ui(lambda: Image.fromarray(np.ascontiguousarray(page.picture())).crop(tuple(int(v) for v in b)))
FIND = """JSON.stringify([...document.querySelectorAll('button,a,input,[role=button],#r > div')].map(e=>{const b=e.getBoundingClientRect();return [e.id=='r'||e.parentNode.id=='r'?'item':'button',(e.getAttribute('aria-label')||e.innerText||'').trim().slice(0,60),b.left,b.top,b.right,b.bottom,'']}).filter(e=>e[1]&&e[4]-e[2]>3&&e[3]>=0&&e[5]<=innerHeight))"""
title = {"sales": "Harbor Bakery, sales 2025 - Google Chrome", "inbox": "Inbox search - Google Chrome", "board": "Excalidraw Whiteboard - Google Chrome"}[which]
class SimHands(Hands):
    def _load_apps(s): pass
    def begin(s): s.stop.clear()
    def check(s):
        if s.stop.is_set(): raise Stopped()
    def _send(s, items): raise AssertionError("real input")
    def windows(s): return [(1, title)]
    def click(s, x, y, *a): ui(page.click, x, y)
    def keys(s, k): which == "board" and ui(desk.key, k)
class SimEyes:
    def look(s, *a, **k): im = photo(); return View("", (W, H), (0, 0), 1.0, title, 1, [tuple(e) for e in json.loads(ui(page.js, FIND) or "[]")][:60] + [("document", title, 0, 0, W, H, "")], im)
    def settle(s, *a): pass
    wait_ready = settle
    def name_at(s, x, y): return ""
agent.Hands, agent.Eyes, agent.is_elevated, agent.process_name, agent.grab, agent.screens, agent.screen_of, agent.describe_screens, agent.screen_scale = SimHands, SimEyes, lambda h: False, lambda h: "chrome", photo, lambda: [(0, 0, W, H)], lambda h: 1, lambda: "", lambda h: 1.0
agent.win32gui = type("G", (), {"GetForegroundWindow": staticmethod(lambda: 1), "GetWindowText": staticmethod(lambda h: title), "GetWindowRect": staticmethod(lambda h: (0, 0, W, H))})
if which == "board":
    class Far:
        """The page's own events, from the agent's thread."""
        def __init__(s, *a): pass
        def __enter__(s): return s
        def __exit__(s, *a): pass
        def __getattr__(s, n): return lambda *a: ui(getattr(desk, n), *a)
    desk = Hidden(); canvas.Desk = Far
marks, cues = [], []
def cue(m):
    cues.append(m)
    if m["k"] == "unmark": marks.clear()
    if m["k"] == "mark": marks.extend(m["marks"])
def look(name):
    im = photo().convert("RGB"); a = np.asarray(im).copy(); q = QImage(a.data, W, H, W * 3, QImage.Format_RGB888); p = QPainter(q); p.setRenderHint(QPainter.Antialiasing)
    for i, m in enumerate(marks): p.save(); glass.draw(p, dict(glass.Glass.mark(m["shape"], **{k: v for k, v in m.items() if k != "shape"}), seen=1), 1, 1); p.restore()
    p.end(); Image.fromarray(a).save(f"bench/shots/draw-{name}.png")
folder = tempfile.mkdtemp(); steps = []
A = agent.Agent(on_step=lambda t, k: steps.append(t), confirm=lambda *a: False, on_cue=cue, folder=folder, model=model); A.speaking(False)
bad = 0
def say(text, ok, name):
    if only and name not in only: return
    global bad; steps.clear(); out = []; t = time.time()
    def go():
        try: out.append(A.run(text))
        except Exception as e: out.append(repr(e))
    th = threading.Thread(target=go, daemon=True); th.start()
    while th.is_alive() and time.time() - t < 45: pump(); spin(5)
    secs = time.time() - t; good = False
    try: good = bool(ok(out[0] if out else ""))
    except Exception as e: print("   ", repr(e))
    bad += not good; look(name); print("PASS" if good else "FAIL", f"{secs:.1f} s", repr(text), "|", steps, "|", str(out[0] if out else "no answer")[:140], json.dumps(A.card)[:300] if A.card else "", flush=True)
box = lambda q: ui(page.js, f"(()=>{{const e={q},b=e.getBoundingClientRect();return [b.left,b.top,b.right,b.bottom].join()}})()")
at = lambda q: [float(v) for v in box(q).split(",")]; on = lambda m, b, room=30: b[0] - room < (m["box"][0] + m["box"][2]) / 2 < b[2] + room and b[1] - room < (m["box"][1] + m["box"][3]) / 2 < b[3] + room
spin(2500)
if which == "sales":
    say("Point an arrow at the export button and write click here", lambda r: any(m["shape"] == "arrow" and (m.get("label") or any("click" in str(q.get("text", "")).lower() for q in marks)) and at("x")[0] - 20 < m["points"][-1][0] < at("x")[2] + 20 for m in marks), "arrow")
    say("Circle the month with the most refunds", lambda r: any("box" in m and on(m, at("t.rows[4]"), 8) for m in marks) and len(marks) < 4, "circle")
    say("Show me a chart of the loaves sold each month", lambda r: A.card["view"]["kind"] in ("bars", "line") and [i[1] for i in A.card["view"]["items"]] == [1240, 1180, 1395, 760, 1420, 2130], "chart")
    say("Draw the refund policy as a flow chart on the screen", lambda r: len([m for m in marks if m.get("paper")]) >= 5, "flow")
    say("Clear the drawings", lambda r: not marks, "clear")
    say("Why was April so low?", lambda r: "oven" in (r + json.dumps(A.card)).lower(), "why")
elif which == "inbox":
    say("Can you circle all the gold mentions in real time", lambda r: len(marks) >= 30 and cues[-1].get("words", "").lower() == "gold", "gold")
    say("Now also underline Friday in blue", lambda r: len(marks) >= 31 and any(m["shape"] == "underline" for m in marks), "friday")
    say("Get rid of the circles please", lambda r: not marks, "gone")
else:
    B = lambda: canvas.Board("excalidraw", desk, (0, 0, W, H))
    say("Draw a flow chart of how to make tea", lambda r: len(B().read()) >= 6, "tea")
    say("Clear the whole board and write Hello Dive in big letters", lambda r: "Hello" in " ".join(e.get("text", "") for g in B().read() for e in g), "hello")
    def middle(r): b = B(); b.read(); d = b.drawn(); print("    middle", [(d[0] + d[2]) / 2, (d[1] + d[3]) / 2]); return abs((d[0] + d[2]) / 2 - W / 2) < 25 and H / 2 - 200 < (d[1] + d[3]) / 2 < H / 2 - 15
    say("Center it and put it slightly above", middle, "center")
    say("Draw a little person waving below it", lambda r: len(B().read()) >= 6, "person")
print("all good" if not bad else f"{bad} failed"); sys.stdout.flush(); os._exit(bool(bad))
