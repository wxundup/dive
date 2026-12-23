"""Films the clips of the README. Everything in them really happens: a Windows voice speaks, Dive hears it with its own speech models, decides and acts.
Only the desktop is made up. It is a page in a hidden window, so nothing here touches your screen, mouse, keyboard or microphone.

film.py order|yes|marks|chart [model]     writes bench/film/<name>.mkv, and prints when each thing happened"""
import json, os, queue, subprocess, sys, tempfile, threading, time, wave
os.environ["QT_SCALE_FACTOR"] = "1.6"; os.environ["QT_ENABLE_HIGHDPI_SCALING"] = "1"
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE)); sys.path[:0] = [ROOT, os.path.join(ROOT, "tests")]
from web import *
from PIL import Image
from PySide6.QtCore import QObject, QRectF, Signal
from PySide6.QtGui import QPainter, QPainterPath, QPen, QColor
import app as A, agent, core as C, cues, glass, screen
from hands import Hands, Stopped, parse_keys
from screen import View
from voice import say_files

name = sys.argv[1]; model = sys.argv[2] if len(sys.argv) > 2 else "haiku"
LW, LH, FPS = 900, 476, 25
OUT = os.path.join(ROOT, "bench", "film", name); os.makedirs(OUT, exist_ok=True)
page = Page(QUrl.fromLocalFile(os.path.join(HERE, "order.html" if name in ("order", "yes") else "sales.html")).toString(), LW, LH); spin(1200)
K = page.v.devicePixelRatioF(); W, H = round(LW * K), round(LH * K); TITLE = page.js("document.title") + " - Google Chrome"

# --- calls from Dive's threads run on the page's thread
jobs, main, pumping = queue.Queue(), threading.main_thread(), []
def ui(fn, *a):
    if threading.current_thread() is main: return fn(*a)
    r = queue.Queue(); jobs.put((fn, a, r)); ok, v = r.get()
    if not ok: raise v
    return v
def pump():
    if pumping: return
    pumping.append(1)
    try:
        while not jobs.empty():
            fn, a, r = jobs.get()
            try: r.put((True, fn(*a)))
            except Exception as e: r.put((False, e))
    finally: pumping.clear()
pumper = QTimer(interval=2, timeout=pump); pumper.start()

# --- the made-up desktop
FIND = """JSON.stringify([...document.querySelectorAll('button,input,td,th,p,h1,b')].map(e=>{const t=e.tagName,g=document.createRange();g.selectNodeContents(e);const b=(t=='BUTTON'||t=='INPUT'?e:g).getBoundingClientRect();return [t=='INPUT'?'edit':t=='BUTTON'?'button':'text',(e.getAttribute('aria-label')||e.innerText||'').trim().slice(0,160),b.left,b.top,b.right,b.bottom,t=='INPUT'?'value='+JSON.stringify(e.value):e.getAttribute('aria-pressed')=='true'?'on':'']}).filter(e=>e[1]&&e[4]-e[2]>4))"""
mouse = [W * .6, H * .9]
def photo(b=(0, 0, W, H)): return ui(lambda: Image.fromarray(np.ascontiguousarray(page.picture())).crop(tuple(int(v) for v in b)))
def found(): return [(r, n, *(round(v * K) for v in b), s) for r, n, *b, s in json.loads(ui(page.js, FIND) or "[]")]
class SimHands(Hands):
    def _load_apps(s): pass
    def begin(s): s.stop.clear()
    def check(s):
        s.wait_while_held()
        if s.stop.is_set(): raise Stopped()
    def _send(s, items): raise AssertionError("real input")
    def windows(s): return [(1, TITLE)]
    def focus(s, h): pass
    def move(s, x, y): s.check(); mouse[:] = x, y
    glide = move
    def click(s, x, y, button="left", count=1, hold=None): s.move(x, y); ui(page.click, x / K, y / K)
    def type(s, t): s.check(); ui(page.js, f"document.execCommand('insertText',false,{json.dumps(t)})")
    def keys(s, k):
        s.check(); c = parse_keys(k)
        if c == [0x11, ord("A")]: ui(page.js, "document.activeElement.select&&document.activeElement.select()")
        elif c[0] in (8, 0x2E): ui(page.js, "document.execCommand('delete')")
    def press(s, k, times=1, ms=0): [s.keys(k) for _ in range(times)]
    def scroll(s, *a): s.check()
    def drag(s, *a, **k): s.check()
class SimEyes:
    def look(s, *a, **k): return View("", (W, H), (0, 0), 1.0, TITLE, 1, found(), photo())
    def settle(s, check, longest=0): time.sleep(.03); check()
    def wait_ready(s, check, longest): check()
    def name_at(s, x, y): return next((e[1] for e in reversed(found()) if e[2] <= x <= e[4] and e[3] <= y <= e[5]), "")
    def set_value(s, x, y, v): raise RuntimeError("this control does not take a value directly. Click it")
desk = [(0, 0, W, H)]
agent.Hands, agent.Eyes, agent.is_elevated, agent.process_name, agent.grab, agent.screens, agent.screen_of, agent.describe_screens, agent.screen_scale = SimHands, SimEyes, lambda h: False, lambda h: "chrome", photo, lambda: desk, lambda h: 1, lambda: "", lambda *a: K
agent.win32gui = type("G", (), {"GetForegroundWindow": staticmethod(lambda: 1), "GetWindowText": staticmethod(lambda h: TITLE), "GetWindowRect": staticmethod(lambda h: (0, 0, W, H))})
screen.screens = lambda: desk
C.Core._down = lambda s, vk: False

# --- what Dive draws on the screen, caught before it gets there
def place(s, l, t, r, b, masks): s.corner = (int(l), int(t)); s.resize(int((r - l) / K), int((b - t) / K)); s.clock.start(); s.live = True
cues.Mark.place, cues.Mark.end, cues.Mark.live = place, lambda s: setattr(s, "live", False), False
class Off(glass.Pane):
    def cover(s): pass
    def refresh(s): pass
glass.Pane = Off
class Relay(QObject):
    event = Signal(dict); cue = Signal(dict)
relay, bridge = Relay(), A.Bridge(); inks = cues.Cues(); inks.glass.follower = None
shape = A.Shape(bridge); shape.setAttribute(Qt.WA_DontShowOnScreen); shape.resize(*A.Shape.SIZE); shape.show(); spin(1500)
t0 = [None]; log = []
def note(what): log.append((round(time.time() - (t0[0] or time.time()), 2), what)); print(*log[-1], flush=True)
def deliver(m):
    if m["type"] == "step": note("step " + m["step"]["text"])
    if m["type"] == "state" and m["phase"] in ("asking", "done", "say", "error"): note(f"{m['phase']} {m['text'][:90]}")
    bridge.event.emit(json.dumps(m, ensure_ascii=False))
relay.event.connect(deliver); relay.cue.connect(lambda m: m["k"] != "away" and inks.show(m)); shape.resize(*A.Shape.SIZE)

# --- the camera
def arrow(p):
    x, y = mouse; path = QPainterPath(QPointF(0, 0))
    for q in ((0, 17), (4, 13.4), (6.6, 19.4), (9.4, 18.2), (6.8, 12.4), (12, 12)): path.lineTo(*q)
    path.closeSubpath(); p.save(); p.translate(x, y); p.scale(K * 1.15, K * 1.15); p.setPen(QPen(QColor("#fff"), 1.5)); p.setBrush(QColor("#111")); p.drawPath(path); p.restore()
def frame():
    im = page.v.grab().toImage().convertToFormat(QImage.Format_RGB32); im.setDevicePixelRatio(1); p = QPainter(im); p.setRenderHint(QPainter.Antialiasing)
    for m in sorted(inks.glass.marks, key=lambda m: m["shape"] != "highlight"):
        if m["seen"] > 0: p.save(); p.setOpacity(m["seen"]); glass.draw(p, m, glass.ease((time.perf_counter() - m["born"]) / m["takes"]), K); p.restore()
    for m in (inks.outline, inks.splash):
        if m.live:
            if m.over(): m.live = False; continue
            p.save(); p.translate(*m.corner); p.scale(K, K); m.draw(p, min(1, m.clock.elapsed() / m.MS)); p.restore()
    p.setOpacity(1); arrow(p); top = shape.grab().toImage(); top.setDevicePixelRatio(1); p.drawImage(round((W - top.width()) / 2), 0, top); p.end(); return im
film = [None, 0]
def shoot():
    if not film[0]: return
    im = frame(); due = int((time.time() - t0[0]) * FPS) + 1; data = bytes(im.constBits())
    while film[1] < due: film[0].stdin.write(data); film[1] += 1
camera = QTimer(interval=1000 // FPS, timeout=shoot); camera.setTimerType(Qt.PreciseTimer)
def roll():
    im = frame(); film[0] = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", f"{im.width()}x{im.height()}", "-r", str(FPS), "-i", "-", "-c:v", "libx264rgb", "-crf", "4", "-preset", "ultrafast", f"{OUT}/{name}.mkv"], stdin=subprocess.PIPE)
    t0[0] = time.time(); camera.start()

# --- Dive
folder = tempfile.mkdtemp(prefix="dive_film_"); json.dump(dict(model=model, decider="off", memory=False, wake=C.wake.DEFAULT), open(os.path.join(folder, "config.json"), "w"))
core = C.Core(relay.event.emit, relay.cue.emit, folder=folder); core.ears.listen(False); core.ears.listen = lambda on: None
[relay.event.emit(m) for m in core.snapshot()]
ready = threading.Thread(target=core.agent.spare.warm.wait, args=(20,)); ready.start()
while ready.is_alive(): spin(50)
heard = core.ears.on_heard
def on_heard(t, f): note("heard " + t); heard(t, f)
core.ears.on_heard = on_heard
def speak(wav, tail=1.4):
    f = wave.open(wav); a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768; loud = np.nonzero(abs(a) > .01)[0]
    a = np.concatenate([a[loud[0]:loud[-1] + 800], np.zeros(int(16000 * tail), np.float32)]); begin = time.time()
    for i in range(0, len(a) - 512, 512):
        core.ears._audio.append(a[i:i + 512]); core.ears._wake.set(); time.sleep(max(0, begin + (i + 512) / 16000 - time.time()))
def until(ok, most=20):
    end = time.time() + most
    while not ok() and time.time() < end: spin(20)
def say(wav, wait=True):
    note("voice"); t = threading.Thread(target=speak, args=(wav,), daemon=True); t.start()
    while t.is_alive(): spin(20)
    if wait: until(lambda: core.asking or not core.running)

SCRIPT = {
    "order": ["Hey Dive, put Anna Smith in the name field, then set the size to large, pick up on Saturday, and turn on gift wrap."],
    "yes": ["Hey Dive, place the order.", "Yes, but make it a lemon cake.", "Yes, go ahead."],
    "marks": ["Hey Dive, circle the month with the most refunds in red.", "Also point an arrow at the export button that says click here."],
    "chart": ["Hey Dive, show me a chart of the loaves sold each month."],
}[name]
if name == "yes": page.js("$('name').value='Anna Smith';s.size='Large';s.day='Saturday';show()")
files = say_files(SCRIPT, OUT); spin(1200); roll(); spin(900)
for w in files: say(w); spin(1500 if len(files) > 1 else 200)
spin(2600 if name != "chart" else 3500); camera.stop(); film[0].stdin.close(); film[0].wait()
print(json.dumps(log)); print("page", page.js("typeof s=='undefined'?'':JSON.stringify(s)+name.value")); sys.stdout.flush(); os._exit(0)
