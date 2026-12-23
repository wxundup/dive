"""How long agent.py itself takes, without the models and the windows. The same as crates/agent/tests/speed.rs."""
import importlib.util, os, sys, threading, time
spec = importlib.util.spec_from_file_location("game", os.path.join(os.path.dirname(os.path.abspath(__file__)), "agent.py"))
sys.path.pop(0); G = importlib.util.module_from_spec(spec); spec.loader.exec_module(G)  # the pretend PC. It loads the real agent.py as G.A
A = G.A


def middle(all_):
    all_.sort()
    return f"{all_[len(all_) // 2] * 1000:.3f} ms, 95% under {all_[len(all_) * 95 // 100] * 1000:.3f} ms"
def world(shot):
    return dict(front=1, windows=[dict(h=1, title="A window", process="planner", shot=shot, elements=[["button", f"Control number {i}", 10 + i % 6 * 250, 40 * (i // 6), 200 + i % 6 * 250, 40 * (i // 6) + 30, ""] for i in range(60)]), dict(h=2, title="Another one")])
times = []
note, words = G.Game.note, G.Mind.words
def noted(self, *what): times.append((what[0], time.perf_counter())); note(self, *what)
def spoken(self, reply, check):
    for x in reply:
        check(); times.append(("line", time.perf_counter())); yield x
seen = G.FakeEyes.look
def look(self, *a, **k):
    times.append(("look", time.perf_counter())); v = seen(self, *a, **k); times.append(("looked", time.perf_counter())); return v
G.Game.note, G.Mind.words, G.FakeEyes.look = noted, spoken, look
def between(start, end):
    out, at, began = [], None, 0
    for kind, t in times:
        if kind == start: at = at or t
        if kind == "look": began = t
        if kind == "looked" and at: at += t - began  # making the pretend window does not count
        if kind == end and at: out.append(t - at); at = None
    return out


for what, say, shot in (("words only", "press number seven now", [1600, 900]), ("with a picture", "what does this say", [2560, 1440])):
    times.clear()
    G.play(dict(world=world(shot), say=[say] * 40, replies={"haiku": ['{"a":"click","id":7}\n{"a":"done"}'] * 40}))
    print(f"{what}: from run to the message {middle(between('begin', 'ask'))}")
    print(f"{what}: from a line to the click {middle(between('line', 'click'))}")

g = G.Game(dict(world=world([1600, 900]), say=[]))
A.time, A.threading, G.Mind.words = time, threading, words
g.clock.now = time.time()
G.FakeHands.pause = lambda self, s: (self.check(), time.sleep(s), self.check())
a, all_ = g.agent, []
for i in range(30):
    times.clear(); a.speaking(True)
    work = threading.Thread(target=a.run, args=("press number seven now",)); work.start()
    while not any(t[0] == "ask" for t in times): time.sleep(.001)
    time.sleep(.04 + i % 7 / 1000)
    at = time.perf_counter(); a.hear("and then number eight", True); work.join()
    all_.append([t for k, t in times if k == "ask"][1] - at)
print("from their next words to the message", middle(all_))
