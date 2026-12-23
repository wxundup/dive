"""What agent.py does in many invented situations, for crates/agent/tests/golden.rs. Run it from the folder of the project.
The hands, the eyes, the models, the clock and the windows are pretend ones, and everything they are asked for is written down in order. The Rust test plays the same
situations (agent_cases.py) with the same pretend things and compares every line: the messages to the model word for word, the steps, the questions and the actions."""
import base64, copy, io, json, os, shutil, sys, tempfile, threading as real_threading, time as real_time
from types import SimpleNamespace as NS
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE)); sys.path[:0] = [ROOT, HERE]
import numpy as np
from PIL import Image
import agent as A, canvas, chatgpt, cloud, nemotron, reflex, research, screen, sight, sketch, wake
from hands import Hands, Stopped
from screen import View

G = None  # the situation being played
sketch.width = lambda text, size, family="": size * sum(3 + ord(c) % 7 for c in text) / 10


class Clock:
    """Time passes only when somebody waits, and what was planned for then happens."""
    def __init__(self): self.now, self.plan = 1000000.0, []
    def nap(self, s):
        self.now += s
        while self.plan and self.plan[0][0] <= self.now: G.do(self.plan.pop(0)[1])


FakeTime = NS(time=lambda: G.clock.now, perf_counter=lambda: G.clock.now, sleep=lambda s: G.clock.nap(s), strftime=lambda f: "It is Wednesday 23 December 2026, 14:05.")
class Inline:
    """A thread that is done before it has begun, so that the order is always the same."""
    def __init__(self, target, args=(), daemon=None): self.run = lambda: target(*args)
    def start(self): self.run()


def num(x): return round(float(x), 4)
def spots(p): return [[num(v) for v in q] for q in p]
def mark(m):
    name = lambda c: None if not c else str(c)
    full = dict(shape=m["shape"], box=[num(v) for v in m["box"]] if m.get("box") else None, points=spots(m.get("points") or []), color=name(m.get("color")), label=m.get("label"), n=None if m.get("n") is None else str(m["n"]), text=m.get("text"),
                wide=m.get("wide"), fill=m.get("fill"), within=m.get("within"), paper=m.get("paper", False), corners=m.get("corners", False), plain=m.get("plain", False), size=None if m.get("size") is None else num(m["size"]), halo=None if m.get("halo", True) else "no", left=m.get("left", False))
    return {k: v for k, v in full.items() if v not in (None, False, [])}
def cue(m):
    out = dict(k=m["k"], x=num(m.get("x", 0)), y=num(m.get("y", 0)), box=[num(v) for v in m["box"]] if m.get("box") else None, came=[num(v) for v in m["came"]] if "came" in m else None, dy=num(m.get("dy", 0)), points=spots(m.get("points") or []),
               marks=[mark(x) for x in m.get("marks") or []], hwnd=m.get("hwnd"), words=m.get("words"), ink=m.get("ink", False))
    return {k: v for k, v in out.items() if v not in (None, False, []) and v != 0}


class FakeHands(Hands):
    def __init__(self):
        self.stop, self.held_until, self.own_escape, self.expected = real_threading.Event(), 0.0, 0.0, None
        self.apps = {a: a for a in G.world["apps"]}
    def begin(self): self.stop.clear(); G.note("begin")
    def check(self):
        if self.stop.is_set(): raise Stopped()
    def pause(self, s): self.check(); G.clock.nap(s); self.check()
    def act(self, what, effect, *args): self.check(); G.note(what, *args); G.effect(effect)
    def click(self, x, y, button="left", count=1, hold=None):
        self.act("click", "click:" + (G.under(x, y) or ""), num(x), num(y), button, max(1, min(int(count), 3)), hold)
    def keys(self, combo): self.act("keys", "key:" + combo.lower(), combo)
    def press(self, combo, times=1, ms=0): self.act("press", "key:" + combo.lower(), combo, max(1, min(int(times), 200)), int(min(float(ms), 10000)))
    def type(self, text): self.act("type", "type", text)
    def move(self, x, y): self.act("move", "hover:" + (G.under(x, y) or ""), num(x), num(y))
    def drag(self, points, button="left", hold=None): self.act("drag", "drag", spots(points), button, hold)
    def scroll(self, x, y, amount): self.act("scroll", "scroll", num(x), num(y), int(amount))
    def windows(self): return [(w["h"], w["title"]) for w in G.world["windows"]]
    def find_window(self, title): return next((h for h, t in self.windows() if t.lower().startswith(title.lower())), None)
    def focus(self, h): self.act("focus", f"focus:{h}", h); G.world.get("stuck") or G.front(h)
    def to_screen(self, h, area): self.act("to_screen", "to_screen", h, list(area))
    def open_app(self, name):
        self.check(); G.note("open", name)
        h = next((h for h, t in self.windows() if name.lower() in t.lower()), None)
        if h: G.front(h); return True
        if not self.find_app(name): raise RuntimeError(f"no installed app called {name}")
        G.effect("open:" + self.find_app(name)); return False
    def open_url(self, url): self.act("url", "url", url)


class FakeEyes:
    def look(self, wait=0.35, screen=None, windows=()):
        front = hwnd = G.world["front"]; mine = screen_of(front); n = screen if screen and 1 <= screen <= len(G.world["screens"]) else mine
        if n != mine: hwnd = next((h for h, _ in windows if screen_of(h) == n), None)
        w = G.window(hwnd) or {}
        shot = w.get("shot", [400, 300]); mon = G.world["screens"][n - 1]
        return View("", tuple(shot or (mon[2] - mon[0], mon[3] - mon[1])), tuple(mon[:2]), 1.0, w.get("title", ""), hwnd or 0, [tuple(e) for e in w.get("elements", [])], Image.new("RGB", shot, (90, 120, 200)) if shot else None,
                    G.clock.now, n, tuple(G.world["mouse"]) if G.world.get("mouse") else None, w.get("selected", ""))
    def settle(self, check, longest=0.9): G.note("settle"); check()
    def wait_ready(self, check, longest): G.note("wait_ready", num(longest)); check()
    def name_at(self, x, y):
        n = G.under(int(x), int(y))
        return None if n in G.world.get("unreadable", ()) else n or ""
    def set_value(self, x, y, value):
        G.note("set_value", int(x), int(y), str(value)); G.effect("set")
        return str(value)


def screen_of(h): return (G.window(h) or {}).get("screen", 1)
def size_of(p):
    if not p: return ""
    im = Image.open(io.BytesIO(base64.b64decode(p))); return f"{im.width}x{im.height}"


class Mind:
    """A model that says what the situation has for it, piece by piece."""
    needs_end = False
    def __init__(self, line, system):
        self.line, self.system, self.turns, self.used, self.error, self.history = line, system, 0, G.clock.now, None, []
        self.warm = real_threading.Event(); self.warm.set(); self.dead = False; G.minds.append(self)
    def alive(self): return not self.dead
    def close(self): pass
    def ask(self, text, picture, check, think=False):
        self.turns, self.used = self.turns + 1, G.clock.now
        pictures = [p for p in ([picture] if isinstance(picture, str) else picture or []) if p]
        G.note("ask", self.line, len(self.system or ""), text, [size_of(p) for p in pictures], bool(think))
        queue = G.replies.get(self.line) or []
        reply = queue.pop(0) if queue else '{"a":"done"}'
        reply = [reply] if isinstance(reply, (str, dict)) else reply
        if reply and isinstance(reply[0], dict) and "refuses" in reply[0]: raise RuntimeError(reply[0]["refuses"])
        return self.words(reply, check)
    def words(self, reply, check):
        for x in reply:
            check()
            if isinstance(x, str): yield x
            else: G.do(x)
class FakeClaude(Mind):
    def __init__(self, tier="haiku", on_limits=None, system=None, fast=False):
        super().__init__("judge" if system else tier, system or A.persona(A.SYSTEM)); self.kind, self.fast = tier, bool(fast and A.TIERS[tier]["fast"])
class FakeGPT(Mind):
    kind, broad = "chatgpt", False
    def __init__(self, account, system, model): super().__init__("chatgpt" if system.startswith("You are Dive") else "judge", system); self.model = model
class FakeCloud(Mind):
    kind, broad = "small", False
    def __init__(self, system, model): super().__init__(model if system.startswith("You are Dive") else "judge", system); self.model, self.about = model, cloud.MODELS[model]
class FakeSmall(Mind):
    kind, broad, model, room = "small", True, "nemotron", staticmethod(lambda keep=0: True)
    def __init__(self): super().__init__("nemotron", "")


class FakeDesk:
    """A whiteboard: white, with a dark box where something was pasted."""
    def __init__(self, hands, grab): self.hands, self.at, self.box = hands, (0, 0), G.world.get("drawn")
    def __enter__(self): G.note("desk", "open"); return self
    def __exit__(self, *a): G.note("desk", "close", not a[0])
    def grab(self, area):
        l, t, r, b = area; im = Image.new("RGB", (r - l, b - t), "white")
        if self.box: im.paste((20, 20, 20), tuple(int(v) - o for v, o in zip(self.box, (l, t, l, t))))
        return im
    def key(self, combo): self.hands.check(); G.note("desk", "key", combo); self.hands.pause(.02)
    def move(self, x, y): self.at = (x, y); G.note("desk", "move", num(x), num(y)); self.hands.pause(.03)
    def click(self, x, y): G.note("desk", "click", num(x), num(y)); self.hands.pause(.03)
    def press(self, combo, times): G.note("desk", "press", combo, times)
    def pause(self, s): self.hands.pause(s)
    def paste(self, text):
        all_ = json.loads(text)["elements"]; b = canvas.Board.around(all_); (x, y), w, h = self.at, b[2] - b[0], b[3] - b[1]
        G.note("desk", "paste", sorted(e["type"] for e in all_), round(w), round(h))
        if not G.world.get("deaf"): self.box = [int(x - w / 2), int(y - h / 2), int(x + w / 2), int(y + h / 2)]
    def copy(self): G.note("desk", "copy"); return json.dumps({"type": "excalidraw/clipboard", "elements": G.world.get("board", [])})


class Game:
    def __init__(self, case):
        global G
        G = self
        wake.use([{"say": "Hey Dive", "heard": []}])
        w = self.world = dict(screens=[[0, 0, 400, 300]], windows=[], front=0, apps=[], mouse=None, on={}, **{k: copy.deepcopy(v) for k, v in case["world"].items() if k not in ("screens", "windows", "front", "apps", "mouse", "on")})
        w.update({k: copy.deepcopy(v) for k, v in case["world"].items()})
        self.trace, self.minds, self.clock, self.replies, self.yes = [], [], Clock(), copy.deepcopy(case.get("replies", {})), list(case.get("yes", []))
        o = case.get("set", {})
        A.has_claude = lambda: o.get("claude", True)
        A.keystore = NS(load=lambda: "k" if o.get("key", True) else "")
        folder = self.folder = tempfile.mkdtemp(prefix="dive_golden_")
        self.agent = a = A.Agent(lambda text, kind: self.note("step", text, kind), self.confirm, lambda m: self.note("cue", cue(m)), folder=folder, model=o.get("model", "haiku"), account=NS(on=o.get("chatgpt", False)), fast=o.get("fast", False))
        if o.get("core", True):
            a.on_research = lambda q, then, instead: self.note("research", q, then, instead)
            a.on_when = lambda what, then, h, title: self.note("when", what, then, h, title)
            a.on_wake = lambda phrase, add: self.note("wake", phrase, add) or ("That name is taken" if phrase == "Hey Siri" else None)
        if "harm" in o: a.harmful = lambda act, view, title: self.note("harmful", act, title) or act["on"] in o["harm"]
        if "memory" in o: a.memory = NS(brief=lambda: o["memory"])
        for name, c in case.get("saved", {}).items(): a.commands.all[name] = c

    def note(self, *what): self.trace.append(json.loads(json.dumps(list(what))))
    def confirm(self, reason, code=""):
        self.note("confirm", reason, code); yes = self.yes.pop(0) if self.yes else True
        if isinstance(yes, dict): self.do(yes); yes = yes.get("yes", False)
        return yes
    def window(self, h): return next((w for w in self.world["windows"] if w["h"] == h), None)
    def under(self, x, y):
        w = self.window(self.world["front"]) or {}; hits = [e for e in w.get("elements", []) if e[2] <= x <= e[4] and e[3] <= y <= e[5]]
        return min(hits, key=lambda e: (e[4] - e[2]) * (e[5] - e[3]))[1] if hits else None
    def front(self, h):
        self.world["front"] = h; w = self.window(h)
        if w: self.world["windows"].remove(w); self.world["windows"].insert(0, w)
    def effect(self, what):
        ops = self.world["on"].get(what)
        if isinstance(ops, list) and ops and isinstance(ops[0], list): ops = ops.pop(0) if len(ops) > 1 else ops[0]  # another one each time
        for op in [ops] if isinstance(ops, dict) else ops or []: self.do(op)
    def do(self, op):
        a = getattr(self, "agent", None)
        for k, v in op.items():
            if k == "front": self.front(v)
            elif k == "title": self.window(self.world["front"])["title"] = v
            elif k == "elements": self.window(self.world["front"])["elements"] = v
            elif k == "add": self.world["windows"].append(copy.deepcopy(v)); self.front(v["h"])
            elif k == "remove": self.world["windows"] = [w for w in self.world["windows"] if w["h"] != v]
            elif k == "world": self.world.update(copy.deepcopy(v))
            elif k == "later":
                for t, x in v: self.clock.plan.append((self.clock.now + t, x))
                self.clock.plan.sort(key=lambda p: p[0])
            elif k == "nap": self.clock.nap(v)
            elif k == "fail": raise RuntimeError(v)
            elif k == "down": raise nemotron.Down(v)
            elif k == "steer": a.steer(v)
            elif k == "stop": a.stop()
            elif k == "hear": a.hear(v, op.get("last", False))
            elif k == "speaking": a.speaking(v)
            elif k == "tentative": a.tentative = v
            elif k == "level": a.level = v
            elif k == "later_open": a.later.append("")
            elif k == "kill":
                for m in self.minds: m.dead = m.dead or m.line == v
            elif k == "broken":
                for m in self.minds: m.error = "it ended" if m.line == v else m.error
            elif k == "called": wake.use([{"say": v, "heard": []}])

    def play(self, c):
        """One thing that Core asks of the agent."""
        a = self.agent; c = {"run": c} if isinstance(c, str) else c
        self.note("---"); self.clock.nap(1)
        for k in ("named", "by_name", "again", "mended", "level", "kept", "gpt"):
            if k in c: setattr(a, k, c[k])
        for op in c.get("before", []): self.do(op)
        try:
            if "guess" in c: a.guess(c["guess"], a.eyes.look(), c.get("early", False))
            if "after" in c: [self.do(op) for op in c["after"]]
            if "call" in c:
                got = getattr(a, c["call"]); got = got(*c.get("args", [])) if callable(got) else got
                self.note("got", got if isinstance(got, (str, int)) or c["call"] not in ("messaging", "take_steers", "spare") else bool(got))
            if "run" in c:
                view = a.eyes.look() if c.get("view") else None
                self.clock.nap(c.get("old", 0))
                got = a.run(c["run"], view)
                self.note("result", None if got is A.IGNORED else got)
        except Stopped: self.note("stopped")
        except Exception as e: self.note("failed", str(e))
        self.note("state", dict(who=a.who, recent=a.recent, aside=a.aside, later=list(a.later), news=list(a.news), ink=list(a.ink), kept=a.kept, card=a.card, sent=a.sent, refused=a.refused, log=[[t, x] for t, x in a.log], now=num(self.clock.now)))


A.Hands, A.Eyes, A.Claude, A.time, A.threading = FakeHands, FakeEyes, FakeClaude, FakeTime, NS(Thread=Inline, Lock=real_threading.Lock)
A.chatgpt, A.cloud = NS(ChatGPT=FakeGPT), NS(Cloud=FakeCloud, MODELS=cloud.MODELS, WEB=cloud.WEB, scaled=cloud.scaled)
A.nemotron = NS(Nemotron=FakeSmall, **{k: getattr(nemotron, k) for k in dir(nemotron) if not k.startswith("__") and k != "Nemotron"})
A.Body.key = lambda b, name, down: (G.note("raw_key", name, down), G.effect("raw"))[0]
A.Body.click = lambda b, x, y: G.note("raw_click", num(int(x)), num(int(y)))
A.Body.move = lambda b, x, y: G.note("raw_move", num(int(x)), num(int(y)))
A.base64 = base64  # agent.py forgot to import it, so a reflex that did not finish broke the command
A.is_elevated = lambda h: bool((G.window(h) or {}).get("elevated")); A.process_name = lambda h: (G.window(h) or {}).get("process", "")
A.browser = lambda: G.world.get("browser"); A.screens = lambda: [tuple(s) for s in G.world["screens"]]; A.screen_of = screen_of
screen.screens = A.screens
A.grab = lambda area: Image.new("RGB", (area[2] - area[0], area[3] - area[1]), (200, 30, 30))
A.screen_scale = lambda h: G.world.get("dpi", 1.0)
A.glass = NS(owner=lambda x, y: G.world.get("owner", 0), MOST=A.glass.MOST)
A.sight = NS(read=lambda im: [[tuple(w) for w in line] for line in G.world.get("words", [])], find=sight.find)
def inside(h): return (G.window(h) or {}).get("rect", [0, 0, 400, 300])
A.win32gui = NS(GetForegroundWindow=lambda: G.world["front"], GetWindowText=lambda h: (G.window(h) or {}).get("title", ""), GetWindowRect=lambda h: tuple(inside(h)), GetClientRect=lambda h: (0, 0, inside(h)[2] - inside(h)[0], inside(h)[3] - inside(h)[1]),
                ClientToScreen=lambda h, p: (p[0] + inside(h)[0], p[1] + inside(h)[1]))
A.win32api = NS(GetCursorPos=lambda: tuple(G.world.get("mouse") or (0, 0)), MonitorFromRect=lambda r: r, GetMonitorInfo=lambda r: {"Work": (r[0], r[1], r[2], r[3] - 40)})
A.canvas = NS(which=canvas.which, Board=canvas.Board, Desk=FakeDesk); canvas.time = reflex.time = FakeTime
real_read = canvas.sight.read; canvas.sight = NS(read=lambda im: [])
def run_script(script, given, check):
    G.note("script", script, given); got = G.world.get("script", "")
    if isinstance(got, dict): G.do(got); return ""
    return got
A.run_script = run_script
def read_web(question, saw, *rest):
    G.note("web", question); saw("search", "tea sleep"); saw("found", "https://example.org/a"); saw("open", "https://example.org/a"); saw("read", "https://example.org/a")
    return json.dumps(G.world["report"])
A.claude_exe = lambda: "claude.exe"
A.research = NS(**{k: getattr(research, k) for k in dir(research) if not k.startswith("__")}); A.research.with_claude = read_web; A.research.with_model = lambda brain, question, saw, stop: read_web(question, saw)


def play(case):
    g = Game(case)
    for c in case["say"]: g.play(c)
    shutil.rmtree(g.folder, ignore_errors=True)
    return g.trace


if __name__ == "__main__":
    import agent_cases, agent_pure
    out = os.path.join(ROOT, "crates", "agent", "tests", "golden"); os.makedirs(out, exist_ok=True)
    begun, names = real_time.time(), set()
    with open(os.path.join(out, "cases.jsonl"), "w", encoding="utf-8", newline="\n") as f:
        for case in agent_cases.CASES:
            assert case["name"] not in names, case["name"]; names.add(case["name"])
            f.write(json.dumps({**case, "trace": play(case)}, ensure_ascii=False) + "\n")
    print(len(names), "situations,", round(real_time.time() - begun, 1), "s")
    with open(os.path.join(out, "pure.json"), "w", encoding="utf-8", newline="\n") as f: json.dump(agent_pure.make(), f, ensure_ascii=False)
