"""Plays invented talks to core.py and quiet.py on a made-up clock (core_clock.py) and writes down every event to the interface and every call to the agent,
the hands, the ears and the background, in order and with its time. crates/core/tests/golden.rs plays the same talks to the Rust core and compares.
    ../dive/.venv/Scripts/python tests/golden/core.py [how many random talks]        talks are in core_talks.py. Every name and text is invented."""
import json, os, random, re, shutil, sys, tempfile, types
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path = [ROOT, HERE] + [p for p in sys.path if os.path.abspath(p or ".") != HERE]
sys.path.remove(HERE)
import core as C, agent, background, claude, decide, judge, keystore, memory, quiet, research, screen
sys.path.insert(0, HERE)
import core_clock as V, core_talks

OUT = os.path.join(ROOT, "crates", "core", "tests", "golden")
START = 1798020000.0
APPS = ["notepad", "calculator", "discord", "firefox", "spotify"]

keystore.load = lambda: ""  # the real one is never read
C.has_claude = agent.has_claude = lambda: NOW.get("claude", True)
C.microphones = lambda: []
claude.fast_problem = lambda: None
judge.on_a_call = lambda: NOW["call"]
C.webbrowser = types.SimpleNamespace(open=lambda url: note("pc", "open_page", url))
for m in (C, quiet, judge, memory):
    m.time = V.Time
    m.threading = V.Threading
# judge.py forgets answers after 30 seconds. The Rust one does it by the real clock, which does not move here
code = open(os.path.join(ROOT, "judge.py"), encoding="utf-8").read()
assert "time.time() - v[2] > 30" in code
space = {"__name__": "judge"}
exec(compile(code.replace("time.time() - v[2] > 30", "False"), "judge.py", "exec"), space)
space["time"], space["threading"] = V.Time, V.Threading
C.judge.Judge = space["Judge"]
sys.modules["comtypes"] = types.SimpleNamespace(CoInitialize=lambda: None, CoUninitialize=lambda: None)
C.win32gui = quiet.win32gui = types.SimpleNamespace(GetForegroundWindow=lambda: NOW["hwnd"], IsWindow=lambda h: not NOW["gone"])
C.win32api = types.SimpleNamespace(GetCursorPos=lambda: NOW["cursor"])


def pressed(vk):
    was, NOW["clicked"] = NOW["clicked"], False
    return (0x8000 if NOW["button"] else 0) | (1 if was else 0)


C.ctypes = types.SimpleNamespace(windll=types.SimpleNamespace(user32=types.SimpleNamespace(GetAsyncKeyState=pressed, GetSystemMetrics=lambda n: 0)))
C.Core._down = lambda self, vk: vk in NOW["down"]
quiet.Reader = lambda: lambda hwnd, name: NOW["screen"]
os.startfile = lambda path: note("pc", "open_file", os.path.basename(path))
NOW, LOG, FAST = {}, [], {}


def note(*what):
    if V.W and not V.W.dead:
        LOG.append([round(V.W.now - V.W.start, 3), *json.loads(json.dumps(what, ensure_ascii=False, default=str))])


def view():
    title, elements = NOW["front"]
    return screen.View("", (1568, 882), (0, 0), 1, title, NOW["hwnd"], [(r, n, 10, 30 * i, 300, 30 * i + 20, s) for i, (r, n, s) in enumerate(elements)], None, V.W.now, selected=NOW["selected"])


real_fast = agent.fast_actions


def fast_actions(command, hands, view=None):
    got = real_fast(command, hands, view)
    FAST[f"{command}|{view.title if view else '-'}"] = got
    return got


C.fast_actions = quiet.fast_actions = fast_actions


class Stop(V.Event):
    pass


class Hands:
    own_escape = 0.0

    def __init__(self):
        self.stop, self.apps, self.held = Stop(), {a: a for a in APPS}, 0.0

    @property
    def held_until(self): return self.held

    @held_until.setter
    def held_until(self, at):
        if bool(at) != bool(self.held):
            note("hands", "hold" if at else "release")
        self.held = at

    def windows(self): return [(1, NOW["front"][0]), (2, "Inbox - Mail")]
    def find_app(self, name, strict=False): return name.lower().strip(" .") if name.lower().strip(" .") in self.apps else None
    def focus(self, hwnd):
        note("hands", "focus", hwnd)
        if NOW["gone"]: raise RuntimeError("no")
    def show_file(self, path): note("hands", "show_file", dated(os.path.basename(path)))


dated = lambda s: re.sub(r"\d{4}-\d\d-\d\d", "DATE", s)


class Eyes:
    def look(self, wait=0, **k):
        V.Time.sleep(.021)
        return view()


class Noted(list):
    def __init__(self, name): super().__init__(); self.name = name
    def append(self, x): note("agent", self.name, x); super().append(x)


class Watched:
    """Attributes that are written down when they are set."""
    def __init__(self, name): self.name = name
    def __get__(self, o, _=None): return o.__dict__.get(self.name, "")
    def __set__(self, o, v):
        o.__dict__[self.name] = v
        note("agent", self.name, v)


class Mind:
    """Stands in for the agent. What it does with a command is in the talk."""
    tentative, kept, ink = Watched("tentative"), Watched("kept"), Watched("ink")

    def __init__(self, on_step, confirm, on_cue, on_limits, folder, model, account, fast):
        self.on_step, self.confirm, self.on_cue, self.on_limits = on_step, confirm, on_cue, on_limits
        self.hands, self.eyes, self.commands = Hands(), Eyes(), types.SimpleNamespace(all={}, on_change=None, forget=lambda n: note("agent", "forget", n))
        self.level, self.gpt, self.named, self.by_name, self.again, self.mended = "quick", "", True, True, "", ""
        self.talking, self.stopped, self.steers, self.recent, self.log = False, False, [], [], []
        self.card, self.sent, self.refused, self.brain, self.small = None, False, "", True, None
        self.aside, self.later = Noted("aside"), Noted("later")

    def close(self): pass
    def use(self, model, gpt, fast): note("agent", "use", model, fast)
    def renamed(self): note("agent", "renamed")
    def ready_to_ask(self): note("agent", "ready_to_ask")
    def reader(self): return None
    def messaging(self): return NOW["chat"]

    def ask_once(self, system, text):
        note("agent", "ask_once")
        V.Time.sleep(1.13)
        return ""

    def how(self): return [self.level, self.named, self.by_name, self.again, self.mended]

    def guess(self, text, view, early=False): note("agent", "guess", text, view.title, early, *self.how())

    def speaking(self, on=True):
        if on != self.talking:
            note("agent", "speaking", on)
        self.talking = on

    def steer(self, text):
        note("agent", "steer", text, *self.how())
        self.steers.append(text)

    def hear(self, text, last=False):
        note("agent", "hear", text, last, *self.how())
        self.steers.append(text)

    def take_steers(self):
        out, self.steers = self.steers, []
        return out

    def stop(self):
        note("agent", "stop")
        self.stopped = True
        self.hands.stop.set()

    def who_for(self, text, prompt=judge.PROMPT):
        note("agent", "who_for", text, "judge" if prompt == judge.PROMPT else "holds")
        V.Time.sleep(NOW["judge_takes"])
        if prompt == judge.PROMPT:
            words = text.split("\n")[-1].lower()
            return next((said for part, said in NOW["judge"] if part in words), NOW["judge_else"]) or fail("no model")
        if NOW["true"] is None:
            fail("no model")
        return "yes" if NOW["true"] in text.split("\n", 1)[1] else "no"

    def answer_to(self, text):
        note("agent", "answer_to", text)
        V.Time.sleep(NOW["reply_takes"])
        words = text.split("\n")[-1].lower()
        return next((said for part, said in NOW["replies"] if part in words), "") or fail("no model")

    def say_first(self, line, why="They called you by name and said nothing else", yes=""): note("agent", "say_first", line, why, yes)
    def learn_about(self, question, found, asked="research"): note("agent", "learn_about", question, found, asked)

    # --- a command ---
    def pause(self, secs):
        end = V.W.now + secs
        while True:
            if self.stopped:
                raise C.Stopped()
            if V.W.now >= end - 1e-6:
                return
            V.Time.sleep(min(.01, end - V.W.now))

    def plan(self, text):
        return next((p for part, p in NOW["plans"] if part in text.lower()), NOW["plan"])

    def play(self, text):
        """Returns how it ends."""
        for op in self.plan(text):
            if op[0] == "do":
                self.pause(op[1])
                if len(op) > 4:
                    self.log.append((V.W.now, op[4]))
                self.on_step(op[2], op[3])
            elif op[0] == "ask":
                self.pause(.1)
                if not self.confirm(op[1], op[2]):
                    if self.steers:
                        return ("goes on",)
                    self.refused = "no"
                    raise C.Stopped()
                self.pause(0)
            elif op[0] == "when":
                self.core.quiet.when(op[1], op[2], 7, NOW["front"][0])
            elif op[0] == "research":
                self.sent = True
                self.core.research(op[1], op[2], op[3])
            elif op[0] == "wake":
                self.core.call_me(op[1], op[2])
            elif op[0] == "mark":
                self.on_cue({"k": "mark"})
            elif op[0] == "limits":
                self.on_limits(op[1])
            else:
                return op
        return ("end", "Done")

    def run(self, text, view=None):
        note("agent", "run", text, view.title if view else None, *self.how(), list(self.aside))
        self.aside.clear()
        self.later.clear()
        self.stopped, self.refused, self.card, self.sent, self.log = False, "", None, False, []
        self.hands.stop.clear()
        self.recent.append(text)
        while True:
            end = self.play(text)
            while self.talking:
                self.pause(.01)
            if NOW["deaf"] and end[0] != "goes on" or not self.steers:
                break
            text = " ".join(self.take_steers())
            note("agent", "goes on", text)
        if end[0] == "ignored":
            return C.IGNORED
        if end[0] == "fail":
            fail(end[1])
        if end[0] == "card":
            self.card = end[2]
        return end[1]

    def fake_research(self, question, step, stop):
        note("agent", "research", question)
        for secs, text, kind in ((.52, f"Search {question}", "search"), (.93, "Read example.org", "read")):
            V.Time.sleep(secs)
            if stop.is_set():
                raise research.Stopped()
            step(text, kind)
        V.Time.sleep(1.07)
        if stop.is_set():
            raise research.Stopped()
        if "nowhere" in question:
            fail("The research found no pages it could use")
        return {"title": f"About {question}", "answer": f"It is {question}, mostly.", "findings": [{"head": "First", "text": "One thing.", "sources": [1]}], "unsure": [], "sources": [{"url": "https://example.org/a", "title": "A", "who": "Example", "year": "2025", "read": True}], "chart": None, "diagram": None}


def fail(why):
    raise RuntimeError(why)


class Decider:
    problem = None
    def __init__(self, model=None): self.model = model
    def warm(self): pass
    def close(self): pass

    def ask(self, state, questions, wait=1.2):
        if not self.model:
            return None
        words = str(state.get("newest_words", "") or state.get("on_the_screen", "")).lower()
        got = next((a for part, a in NOW["reads"] if part in words), None)
        V.Time.sleep(min(wait, NOW["reads_take"]))
        return {k: tuple(v) if isinstance(v, list) else v for k, v in got.items()} if got and NOW["reads_take"] <= wait else None


class Ears:
    def __init__(self): self.other, self.done, self.known, self._e, self._m = "", NOW["done"], {"dive", "computer", "hello", "friday"}, False, None
    def listen(self, on): note("ears", "listen", on)
    def hold(self, down): note("ears", "hold", down)
    expecting = property(lambda s: s._e, lambda s, v: note("ears", "expecting", v))
    mic = property(lambda s: s._m, lambda s, v: note("ears", "mic", v))


class Jobs:
    """Stands in for background.Jobs. What a job does is in the talk."""
    def __init__(self, on_change, on_done, confirm, folder, claude):
        self.on_change, self.on_done, self.confirm, self.all, self.closed, self._fast = on_change, on_done, confirm, [], False, False
    fast = property(lambda s: s._fast, lambda s, v: note("work", "fast", v))

    def start(self, task, tier="opus", context=""):
        note("work", "start", task, tier, context)
        j = types.SimpleNamespace(id=f"job{len(self.all) + 1}", task=task, tier=tier, title=background.name_of(task), status="working", steps=[], result="", files=[], began=V.W.now, ended=None, model=tier, folder="C:/made/" + background.name_of(task))
        self.all.append(j)
        plans = NOW["jobs"]
        V.Thread(target=self.play, args=(j, plans[min(len(self.all), len(plans)) - 1] if plans else [])).start()
        return j

    def end(self, j, status, result, files=()):
        if j.status not in quiet.OVER:
            j.status, j.result, j.files, j.ended = status, result, list(files), V.W.now
            self.on_done(j)

    def play(self, j, plan):
        for op in plan:
            V.Time.sleep(op[1])
            if j.status in quiet.OVER:
                return
            if op[0] == "do":
                j.steps.append({"text": op[2], "kind": op[3], "t": V.W.now})
                self.on_change(j)
            elif op[0] == "ask":
                j.status = "asking"
                self.on_change(j)
                yes = self.confirm(f"{op[2]} (for “{j.title}”)", op[3])
                note("work", "answer", yes)
                if j.status in quiet.OVER:
                    return
                j.status = "working"
                self.on_change(j)
            else:
                return self.end(j, *op[2:])

    def add(self, one, text, theirs=None):
        note("work", "add", one, text, theirs)
        return any(j.id == one and j.status not in quiet.OVER for j in self.all)

    def stop(self, one):
        note("work", "stop", one)
        for j in self.all:
            if j.id == one:
                self.end(j, "stopped", "Stopped")

    def close(self): self.closed = True


C.Agent = Mind
C.deciding.Decider = Decider
quiet.background = types.SimpleNamespace(Jobs=Jobs, claude_exe=None)
research_now = []
C.research = types.SimpleNamespace(**{k: getattr(research, k) for k in ("Stopped", "save", "told")}, run=lambda question, step, stop, reader: research_now[0].fake_research(question, step, stop))

DEFAULTS = {"call": False, "hwnd": 5, "gone": False, "cursor": [700, 500], "button": False, "clicked": False, "down": [], "screen": "", "front": ["Address book", [["edit", "Name", ""], ["button", "Close", ""], ["item", "build-log", ""], ["text", "The end", ""]]],
            "selected": "", "chat": False, "judge_takes": .351, "judge": [], "judge_else": "", "true": None, "reply_takes": .713, "replies": [], "plans": [], "plan": [["do", .413, "Open it", "open"], ["do", .377, "Click it", "click"], ["end", "Done"]],
            "deaf": False, "reads": [], "reads_take": .257, "done": 1, "jobs": [], "other": {}, "ears": True, "claude": True, "cfg": {}, "history": [], "memory": None}
KEYS = {"right ctrl": 0xA3, "f8": 0x77, "escape": 0x1B}
WORD, EARLY, PAUSE, SURE = .27, .163, .312, .9  # seconds: a word, and from the last word to the streamed words, the careful words and the end


class Player:
    def __init__(self, c, ears): self.c, self.ears, self.forced = c, ears, False

    def hear(self, *a):
        self.ears and setattr(self.ears, "other", NOW["other"].get(a[0], a[0]))

    def say(self, text):
        """Word by word, as fast as people talk. |1.2 is a silence of that many seconds."""
        c, said = self.c, []
        for w in text.split() + ["|9"]:
            if w[0] != "|":
                V.Time.sleep(WORD)
                said.append(w)
                c.on_partial(" ".join(said), self.forced)
                continue
            quiet_for, words = float(w[1:]), " ".join(said)
            if quiet_for <= EARLY or not said:
                V.Time.sleep(quiet_for)
                continue
            V.Time.sleep(EARLY)
            self.hear(words)
            c.on_early(words, self.forced)
            if quiet_for <= PAUSE:
                V.Time.sleep(quiet_for - EARLY)
                continue
            V.Time.sleep(PAUSE - EARLY)
            self.hear(words)
            need = c.on_pause(words, self.forced)
            note("pause", need)
            need = max(PAUSE, SURE if need is None else need)
            if quiet_for < need:
                V.Time.sleep(quiet_for - PAUSE)
                continue
            V.Time.sleep(need - PAUSE)
            self.hear(words)
            c.on_heard(words, self.forced)
            said = []
            if quiet_for < 9:
                V.Time.sleep(quiet_for - need)

    def play(self, step):
        c = self.c
        if isinstance(step, str):
            return self.say(step)
        if isinstance(step, (int, float)):
            return V.Time.sleep(step)
        what, *a = step
        if what == "key":  # held or let go
            if a[0] != "escape":
                self.forced = a[1]
            NOW["down"] = NOW["down"] + [KEYS[a[0]]] if a[1] else [k for k in NOW["down"] if k != KEYS[a[0]]]
        elif what == "tap":
            NOW["down"] = NOW["down"] + [KEYS[a[0]]]
            V.Time.sleep(a[1])
            NOW["down"] = [k for k in NOW["down"] if k != KEYS[a[0]]]
        elif what == "now":
            NOW[a[0]] = a[1]
        elif what == "click":
            NOW["cursor"], NOW["button"] = a[:2], True
            V.Time.sleep(.09)
            NOW["cursor"], NOW["button"] = a[2:] or a[:2], False
        elif what == "stop_watch":
            c.quiet.stop(c.quiet.watches[a[0]].id)
        elif what == "mic":
            c.on_mic(a[0])
        elif what == "heard":
            c.on_heard(a[0], self.forced)
        elif what == "worth":
            note("worth", bool(c.worth(a[0], self.forced)))
        elif what == "names":
            note("names", c.names())
        elif what == "ink":
            c.ink(a[0])
        else:  # what the interface calls
            getattr(c, {"run": "submit"}.get(what, what))(*[a[0]] if a and a[0] is not None else [])


SETTINGS = ("settings", "memory", "notes", "claude", "cloud", "fast_problem", "decider_problem")


def event(m):
    if m["type"] == "settings":
        return {"type": "settings", **{k: m[k] for k in SETTINGS}}
    if m["type"] == "history":
        return {"type": "history", "of": len(m["tasks"]), "tasks": m["tasks"][:1]}
    return m


def play(talk, phase=0.0):
    """Returns what happened, as [seconds, who, what ...]."""
    NOW.clear()
    NOW.update(json.loads(json.dumps({**DEFAULTS, **{k: v for k, v in talk.items() if k not in ("name", "steps")}})))
    LOG.clear()
    V.begin(START)
    folder = tempfile.mkdtemp(prefix="dive_golden_")
    os.makedirs(os.path.join(folder, "data"))
    for name, value in (("config.json", {"model": "auto", "decider": "free" if NOW["reads"] else "off", **NOW["cfg"]}), ("data/history.json", [{**h, "at": START + h["at"]} for h in NOW["history"]]), ("data/memory.json", NOW["memory"])):
        if value:
            with open(os.path.join(folder, name), "w", encoding="utf-8") as f:
                json.dump(value, f)
    quiet.uuid = types.SimpleNamespace(uuid4=lambda n=iter(range(1, 99)): types.SimpleNamespace(hex=f"a{next(n):07x}"))
    c = C.Core(lambda m: note("send", event(m)), on_cue=lambda m: note("cue", m["k"], m.get("x", 0), m.get("y", 0)), folder=folder, listen=False)
    c.agent.core = c
    research_now[:] = [c.agent]
    c.ears = ears = Ears() if NOW["ears"] else None
    V.Time.sleep(1 + phase)
    p = Player(c, ears)
    for step in talk["steps"]:
        p.play(step)
    V.Time.sleep(talk.get("rest", 12))
    log, files = list(LOG), {}
    for name in ("config.json", "data/history.json"):
        path = os.path.join(folder, name)
        if os.path.exists(path):
            with open(path, encoding="utf-8", newline="") as f:
                files[name] = dated(f.read())
    LOG.clear()
    for m in c.snapshot():
        note("snapshot", event(m))
    log += LOG
    log = json.loads(dated(json.dumps(log, ensure_ascii=False)))
    V.W.end()
    shutil.rmtree(folder, ignore_errors=True)
    return log, files


def alike(a, b):
    """The same, whatever moment in the ten milliseconds between two looks at the keyboard it began at."""
    number = re.compile(r"-?\d+(?:\.\d+)?(?:e-?\d+)?")
    flat = [json.dumps([e[1:] for e in x], ensure_ascii=False) for x in (a, b)]
    if number.sub("#", flat[0]) != number.sub("#", flat[1]):
        return False
    return all(abs(float(x) - float(y)) <= 1.01 for x, y in zip(number.findall(flat[0]), number.findall(flat[1])))


def functions():
    """What the functions without a state make of many sentences."""
    r = random.Random(5)
    said = sorted({s.lstrip("|") for t in core_talks.WRITTEN for x in t["steps"] for s in ([x] if isinstance(x, str) else [a for a in x[1:] if isinstance(a, str)] if isinstance(x, tuple) else [])} | {s for all in core_talks.SAID.values() for s in all} | set(core_talks.BITS))
    lines = said + [f"{a} {b}" for a in ("please", "okay,", "and", "Hey") for b in said[::3]] + [s.upper() for s in said[::7]] + [s + "." for s in said[::5]] + ["", " ", "…", "stop waiting", "cancel the timer", "don't close it anymore", "don't close it any more", "no need to watch it", "don't wait for that", "no don't tell me when it is done", "keep an eye on it", "stop looking out for it", "tell me", "let me know", "say so", "- remind me", "Sam replies", "the page changes",
             "the game exits", "it is gone", "shut down", "a new message", "10 minutes", "it's 5", "it's five o'clock", "3:20", "time is up", "half past two", "at noon", "2 p.m"]
    names = ("MAYBE", "PLAIN", "NOT_WORK", "MODE_ON", "MODE_OFF", "STOP_JOB", "HOW_JOB", "TELL_JOB", "TELL_ME", "CALLED_OFF", "NOT_ANY_MORE", "CHANGES", "CLOSES", "TIMED")
    found = []
    for s in lines:
        tell, verb = quiet.TELL_JOB.search(s), quiet.NOT_ANY_MORE.search(s)
        found.append([s, "".join("x" if getattr(quiet, n).search(s) else "." for n in names), tell and (tell["what"] or tell["what2"]), verb and verb["verb"], C.Core._plainly_small(s), bool(C.THINK.search(s))])
    words = "open the Calculator, and then write hello there. again no wait goodbye below it".split()
    places = []
    for _ in range(3000):
        old = [r.choice(words) for _ in range(r.randint(0, 12))]
        new = [w for w in old if r.random() < .8]
        for _ in range(r.randint(0, 3)):
            new.insert(r.randint(0, len(new)), r.choice(words))
        new = [w.upper() if r.random() < .1 else w + "," if r.random() < .1 else w for w in new]
        at = r.randint(0, len(old))
        places.append([old, new, at, C.moved(old, new, at)])
    numbers = [*quiet.NUMBERS, "2", "7", "11", "12", "13", "24", "25", "2.5", "0", "5.30", "17"]
    times = [f.format(n) for n in numbers for f in ("in {} minutes", "{} hours", "after {} secs", "{} hours and a half", "{} hr and a half", "it's {}", "it is {} o'clock", "at {}", "{}", "half past {}", "quarter to {}", "it is quarter past {} pm", "{}:05", "at {}.45 am", "{} pm", "once it's been {} minutes", "when {} minutes have passed", "another {} seconds from now", "the clock strikes {}", "{} people joined")]
    times += ["an hour and a half", "It’s half-past three", "in  ten   minutes", "ten minutes are over", "in ten minutes or so", "noon", "midnight", "at noon", "it's midnight", "the download is done", "Mira answers at five", "", "in a minute", "half an hour", "in half an hour", "forty-five minutes"]
    import time
    moments = [time.mktime((2026, 12, 23, 15, 20, 0, 0, 0, -1)), time.mktime((2026, 3, 28, 23, 50, 12, 0, 0, -1)), time.mktime((2026, 10, 25, 0, 30, 0, 0, 0, -1)), time.mktime((2026, 6, 1, 0, 0, 0, 0, 0, -1)) + .25]
    due = [[t, [quiet.due(t, now) for now in moments]] for t in times]
    odd = ["right ctrl", "f8", "o'neill's cat", "3d paint", "visual studio code", "élan vital", "", "A-B c_d"]
    text = json.dumps(value := {"a": [], "b": {}, "c": [1, 2.5, None, True, {"x": "“é” \n\t\"q\" \\ /"}], "d": 1798020000.123456, "e": 0.5, "f": "日本"}, ensure_ascii=False, indent=1)
    data = {"names": names, "lines": found, "moved": places, "moments": moments, "due": due, "cap": [[s, quiet.cap(s)] for s in ["", "a", "éa", "ßa", "it’s time"]], "title": [[s, s.title()] for s in odd], "json": [value, text.replace("\n", "\r\n")]}
    with open(os.path.join(OUT, "functions.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
    print({k: len(v) for k, v in data.items()})


def main():
    os.makedirs(OUT, exist_ok=True)
    functions()
    wanted = int(sys.argv[1]) if len(sys.argv) > 1 else 400
    written, by_chance = core_talks.WRITTEN, core_talks.by_chance(random.Random(11))
    out, unsteady, n = [], [], 0
    while n < len(written) + wanted:
        talk = written[n] if n < len(written) else next(by_chance)
        n += 1
        log, files = play(talk)
        if not (alike(log, play(talk, .0037)[0]) and alike(log, play(talk, .0071)[0])):
            unsteady.append(talk["name"])
            continue
        out.append({"talk": talk, "log": log, "files": files})
    names = [t["name"] for t in written]
    assert len(set(names)) == len(names)
    with open(os.path.join(OUT, "talks.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write('{"defaults":' + json.dumps(DEFAULTS, ensure_ascii=False) + ',\n"start":' + str(START) + ',\n"fast":' + json.dumps(FAST, ensure_ascii=False, separators=(",", ":")) + ',\n"talks":[\n' + ",\n".join(json.dumps(x, ensure_ascii=False, separators=(",", ":")) for x in out) + "\n]}\n")
    print(len(out), "talks,", sum(len(x["log"]) for x in out), "events,", len(unsteady), "left out because they depend on chance:", unsteady[:12], os.path.getsize(os.path.join(OUT, "talks.json")) // 1024, "KB")


if __name__ == "__main__":
    main()
