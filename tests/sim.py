"""Recorded speech and real Haiku against a simulated window. Never touches the desktop, so it can run any time."""
import base64, io, os, sys, tempfile, threading, time, wave
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE))
import numpy as np
from PIL import Image, ImageDraw, ImageFont
import agent, core as C
from hands import Hands, Stopped, parse_keys
from screen import View
F = ImageFont.truetype("segoeui.ttf", 18)

class World:
    def __init__(self): self.reset()
    def reset(self): self.name = self.city = ""; self.news = False; self.size = "Small"; self.open = False; self.focus = None; self.sel = False; self.clicks = []
    def items(self):
        out = [("edit", "Name", 200, 40, 900, 80), ("edit", "City", 200, 100, 900, 140), ("combobox", "Size", 200, 160, 500, 200), ("checkbox", "Weekly newsletter", 200, 220, 460, 250),
               ("button", "Save draft", 200, 300, 360, 340), ("button", "Delete account", 200, 400, 400, 440)]
        out = [e + ({'Name': f'value={self.name!r}', 'City': f'value={self.city!r}', 'Size': f'value={self.size!r}', 'Weekly newsletter': 'on' if self.news else 'off'}.get(e[1], ''),) for e in out]
        return out + ([("item", n, 200, 200 + 30 * i, 500, 230 + 30 * i) for i, n in enumerate(("Small", "Medium", "Large"))] if self.open else [])
    def hit(self, x, y): return next((e[1] for e in reversed(self.items()) if e[2] <= x <= e[4] and e[3] <= y <= e[5]), None)
    def click(self, x, y):
        n = self.hit(x, y); self.sel = False
        if self.open and n in ("Small", "Medium", "Large"): self.size = n; self.open = False
        elif self.open: self.open = False
        elif n in ("Name", "City"): self.focus = n
        elif n == "Size": self.open, self.focus = True, "Size"
        elif n == "Weekly newsletter": self.news = not self.news
        elif n: self.clicks.append(n)
    def type(self, t):
        if self.focus == "Size": self.size = next((s for s in ("Small", "Medium", "Large") if s.lower().startswith(t.strip().lower())), self.size)
        if self.focus in ("Name", "City"): k = self.focus.lower(); setattr(self, k, ("" if self.sel else getattr(self, k)) + t); self.sel = False
    def key(self, combo):
        c = parse_keys(combo); order = ["Small", "Medium", "Large"]
        if c == [0x11, ord("A")]: self.sel = True
        elif c[0] in (0x08, 0x2E) and self.sel: self.type("")
        elif c == [0x1B] or c == [0x0D]: self.open = False
        elif self.focus == "Size" and c[0] in (0x26, 0x28): self.size = order[max(0, min(2, order.index(self.size) + (1 if c[0] == 0x28 else -1)))]
    def view(self):
        im = Image.new("RGB", (1280, 720), "#f3f3f3"); d = ImageDraw.Draw(im)
        for r, n, l, t, rr, b, *_ in self.items():
            val = {"Name": self.name, "City": self.city, "Size": self.size}.get(n, n) if r != "item" else n
            if r in ("edit", "combobox"): d.text((60, t + 8), n, fill="#111", font=F)
            if r == "checkbox": d.rectangle((l, t + 4, l + 20, t + 24), outline="#333", fill="#1668c7" if self.news else "white"); d.text((l + 30, t + 2), n + (" (on)" if self.news else ""), fill="#111", font=F); continue
            d.rectangle((l, t, rr, b), fill="white", outline="#777"); d.text((l + 10, t + 8), val, fill="#111", font=F)
        b = io.BytesIO(); im.save(b, "JPEG", quality=80); return View(base64.b64encode(b.getvalue()).decode(), im.size, (0, 0), 1, "Profile", 0, self.items())
W = World()
class SimHands(Hands):
    def _load_apps(self): pass
    def begin(self): self.stop.clear()
    def check(self):
        self.wait_while_held()
        if self.stop.is_set(): raise Stopped()
    def _send(self, items): raise AssertionError("real input")
    def click(self, x, y, button="left", count=1, hold=None): self.check(); time.sleep(.03); W.click(x, y)
    def keys(self, k): self.check(); W.key(k)
    def type(self, t): self.check(); time.sleep(.03); W.type(t)
    def scroll(self, *a): self.check()
    drag = glide = scroll
    def press(self, k, times=1, ms=0): [self.keys(k) for _ in range(times)]
    def open_app(self, n): raise RuntimeError("no installed app called " + n)
    def open_url(self, u): raise RuntimeError("no browser here")
    def windows(self): return [(1, "Profile")]
    def focus(self, h): pass
class SimEyes:
    def look(self, wait=0, **k): return W.view()
    def settle(self, check, longest=0): check()
    def wait_ready(self, check, longest): check()
    def name_at(self, x, y): return W.hit(x, y) or ""
    def set_value(self, x, y, v): raise RuntimeError("this control does not take a value directly. Drag it, or click it and use the arrow keys")
agent.Hands, agent.Eyes, agent.is_elevated, agent.process_name = SimHands, SimEyes, lambda h: False, lambda h: ""
agent.win32gui = type("G", (), {"GetForegroundWindow": staticmethod(lambda: 0), "GetWindowText": staticmethod(lambda h: ""), "GetWindowRect": staticmethod(lambda h: (0, 0, 1280, 720))})
C.Core._down = lambda self, vk: False
folder, events, heard, ok = tempfile.mkdtemp(prefix="dive_sim_"), [], [], True
core = C.Core(lambda m: events.append((time.time(), m)), folder=folder); core.ears.listen(False); core.ears.listen = lambda on: None  # a question would open it
_h = core.ears.on_heard
saved = {}
def on_heard(t, f): heard.append(t); "not save" in t and saved.setdefault("before", len(W.clicks)); _h(t, f)  # a save before those words was asked for
core.ears.on_heard = on_heard
def say(name, tail=1.5):
    f = wave.open(os.path.join(HERE, "..", "bench", f"say-{name}.wav")); a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768
    loud = np.nonzero(abs(a) > .01)[0]; a = a[: loud[-1] + 800]; end = time.time() + len(a) / 16000; a = np.concatenate([a, np.zeros(int(16000 * tail), np.float32)])
    for i in range(0, len(a) - 512, 512): core.ears._audio.append(a[i:i + 512]); core.ears._wake.set(); time.sleep(512 / 16000)
    return end
def rest(limit=15):
    end = time.time() + limit
    while core.running and time.time() < end: time.sleep(.02)
def first(since): return next((t - since for t, m in events if t > since and m["type"] == "step"), 0)
def show(): t = core.history[0] if core.history else {}; return f"{[(s['t'], s['text'][:60]) for s in t.get('steps', [])]} -> {t.get('result')}"
def check(name, good, extra=""):
    global ok; ok &= bool(good); print("PASS" if good else "FAIL", name, "|", extra, flush=True)
core.agent.spare.warm.wait(20)
which = [x for x in sys.argv[1:] if x not in agent.SMALL] or ["a", "b"]
core.agent.use(next((x for x in sys.argv if x in agent.SMALL), "haiku"), core.agent.gpt)
who = []; _run = core.agent.run
def run(*a):
    try: return _run(*a)
    finally: who.append("+".join(core.agent.who) or "direct")
core.agent.run = run
if "a" in which:
    say("chat"); check("talk not meant for Dive is ignored, no model call", not core.history and not core.running and core.agent.brain is None, heard[-1:])
    d = say("fill"); rest(); check("hands-free command", "Anna" in W.name and W.news, f"{first(d):.2f} s from last word to first action {show()}")
    W.reset(); say("long", 0); t = threading.Thread(target=lambda: None)
    end = time.time() + 5
    core.ears._audio.extend([np.zeros(512, np.float32)] * 30); core.ears._wake.set()
    while not core.steps or not core.running:
        time.sleep(.005)
        if time.time() > end: break
    time.sleep(.1); n = len(W.clicks); say("fix"); rest(); check("spoken correction, no name needed", W.city == "Oslo" and len(W.clicks) <= saved.get("before", n), f"{show()} saved={W.clicks}")
if "b" in which:
    say("del", 1.5); end = time.time() + 5
    while not core.asking and core.running and time.time() < end: time.sleep(.02)
    asked, text = core.asking, core.state["text"]; say("no"); rest(); check("asks before deleting, a spoken no cancels", asked and not W.clicks, text)
    W.reset(); core.submit("Set the size to large"); rest(); check("typed command", W.size == "Large", show())
    say("after"); rest(); check("follow-up afterwards, no name needed", W.size == "Medium", show())
    core.submit("Write Rome in the city field and turn on the newsletter")
    end = time.time() + 5
    while not core.steps and time.time() < end: time.sleep(.002)
    core.stop(); rest(); n = core.history[0]["status"]; core.submit("no, Paris"); rest(); check("stopped, then corrected: keeps the context", n == "stopped" and W.city == "Paris", show())
    core.submit("continue"); rest(); check("continue picks the task back up", W.city == "Paris" and W.news, show())
if "c" in which:
    core.submit("Set the size to large"); rest(); h = core.agent.hands  # a correction in progress holds the next action
    core.running = True; core.on_partial("no make the", False); t = time.time(); threading.Timer(.4, lambda: core.on_heard("the weather is nice", False)).start(); h.check(); waited = time.time() - t; core.running = False
    check("holds still while being corrected, then carries on", .35 < waited < 1, f"{waited:.2f} s")
def along(name):
    """Plays a long sentence. Returns the step times relative to its last word, and what was asked."""
    W.reset(); core.window_until = 0; core.agent._drop(); core.agent.recent = []; n = len(events); d = say(name); asked = ""
    end = time.time() + 15
    while core.running and time.time() < end:
        if core.asking: asked = core.state["text"]; core.answer(False)
        time.sleep(.01)
    got = [(round(t - d, 1), m["step"]["text"][:44]) for t, m in events[n:] if m["type"] == "step"]
    return got, asked, f"early {sum(t < 0 for t, _ in got)}/{len(got)} {got} asked={asked!r} -> {core.history[0]['result'] if core.history else ''} | {W.name},{W.city},{W.size},{W.news},{W.clicks}"
if "g" in which or "g1" in which:
    got, asked, x = along("list"); check("a list is worked on while it is being said", W.name == "Anna Smith" and W.size == "Large" and W.city == "Lisbon" and W.news and not W.clicks and got and got[0][0] < -4, x)
if "g" in which or "g2" in which:
    got, asked, x = along("change"); check("a change of mind mid-sentence", W.city == "Oslo" and W.news and W.size == "Small", x)
if "g" in which or "g3" in which:
    got, asked, x = along("story"); check("background talk is understood, not acted on", W.name == "Anna Smith" and not W.city and not W.news and not W.clicks and W.size == "Small", x)
    got, asked, x = along("danger"); check("a risky step taken back never happens and is never asked", W.news and not W.clicks and not asked, x)
if "f" in which:
    import statistics
    for name in ("fill", "tab"):
        r, whole = [], []
        for _ in range(4 if name == "fill" else 3):
            W.reset(); core.window_until = 0; d = say(name); rest(); r.append(first(d)); whole.append(core.history[0]["at"] + core.history[0]["secs"] - d)
        print(name, "last word to first action", [round(x, 2) for x in r], "median", round(statistics.median(r), 2), "| to finished, median", round(statistics.median(whole), 2), show())
print("who:", who); print("heard:", heard); core.close(); sys.stdout.flush(); os._exit(not ok)
