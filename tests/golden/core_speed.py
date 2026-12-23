"""How long core.py itself takes, without the models and the windows, and what it costs while nothing happens. The same as crates/core/tests/speed.rs."""
import json, os, shutil, sys, tempfile, threading, time, types
sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path = [os.path.dirname(os.path.dirname(HERE))] + [p for p in sys.path if os.path.abspath(p or ".") != HERE]
import core as C, keystore, judge, screen
keystore.load = lambda: ""  # the real one is never read
C.has_claude = lambda: True
C.microphones = lambda: []
judge.on_a_call = lambda: False
IDLE = 20
ran = []


class Mind:
    def __init__(self, on_step, confirm, on_cue, on_limits, folder, model, account, fast):
        self.hands = types.SimpleNamespace(stop=threading.Event(), held_until=0.0, own_escape=0.0, apps={}, windows=lambda: [(1, "Editor")], find_app=lambda *a, **k: None)
        self.eyes = types.SimpleNamespace(look=lambda **k: time.sleep(.021) or view())
        self.commands = types.SimpleNamespace(all={}, on_change=None)
        self.level, self.gpt, self.named, self.by_name, self.again, self.mended, self.tentative, self.kept, self.ink = "quick", "", True, True, "", "", "", "", []
        self.talking, self.recent, self.log, self.card, self.sent, self.refused, self.brain, self.small, self.aside, self.later = False, [], [], None, False, "", True, None, [], []
    def speaking(self, on=True): self.talking = on
    def run(self, text, view=None): ran.append(time.perf_counter()); return "Done"
    def who_for(self, text, prompt=""): time.sleep(.005); return "me"
    def answer_to(self, text): return ""
    def take_steers(self): return []
    def ask_once(self, *a): return ""
    def messaging(self): return False
    def __getattr__(self, name): return lambda *a, **k: None


def view(): return screen.View("", (1568, 882), (0, 0), 1, "Editor", 7, [("button", f"Control number {i}", 10, 30 * i, 300, 30 * i + 20, "") for i in range(60)], None, time.time())


C.Agent = Mind
folder = tempfile.mkdtemp(prefix="dive_speed_")
json.dump({"model": "haiku", "decider": "off"}, open(os.path.join(folder, "config.json"), "w"))
c = C.Core(lambda m: json.dumps(m, default=str), folder=folder, listen=False)
c.ears = types.SimpleNamespace(other="", expecting=False, done=.9, known=set(), listen=lambda on: None, hold=lambda d: None)
time.sleep(3)


def idle(what):
    cpu, at = time.process_time(), time.perf_counter()
    time.sleep(IDLE)
    print(f"{what}: {(time.process_time() - cpu) / (time.perf_counter() - at) * 100:.3f} % of one processor core")
def middle(what, all_):
    all_.sort()
    print(f"{what}: {all_[len(all_) // 2] * 1000:.3f} ms, 95% under {all_[len(all_) * 95 // 100] * 1000:.3f} ms")
def rest():
    while c.running or c.talking: time.sleep(.001)
    time.sleep(.02)
def spoken(what, said, before=lambda: None):
    all_ = []
    for i in range(100):
        before()
        text = said.replace("#", str(i))  # an answer about the same words would be remembered
        words = text.split()
        for n in range(1, len(words) + 1):
            c.on_partial(" ".join(words[:n]), False)
        ran.clear(); at = time.perf_counter()
        c.on_heard(text, False)
        while not ran: time.sleep(.0002)
        all_.append(ran[0] - at); rest()
    middle(what, all_)


idle("idle")
spoken("by name, from on_heard to run", "Hey Dive open the blue notebook")
def window(): c.window_until, c.named, c.question = time.time() + 60, False, False
spoken("right after an answer, a judge that takes 5 ms", "make line # a bit shorter", window)
all_ = []
for i in range(40):
    got = []
    t = threading.Thread(target=lambda: (c.confirm("send it"), got.append(time.perf_counter()))); c.running = True; t.start()
    time.sleep(.3 + i % 7 / 1000)  # sooner, it would count as something they were saying already
    at = time.perf_counter(); c.on_heard("yes", False); t.join(); all_.append(got[0] - at)
    c.running = False
middle("a yes, from on_heard to the step going on", all_)
shutil.rmtree(folder, ignore_errors=True)
os._exit(0)
