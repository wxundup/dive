"""How long answers and drawings stay, and research from start to report, in a real Core with made-up pages. No model, web, mouse or browser is used."""
import json, os, sys, tempfile, threading, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from PySide6.QtGui import QGuiApplication; qt = QGuiApplication([])
import agent, core as C, research, wake
from agent import CLEAR, RESEARCH, Agent
Agent._refill = lambda self: None  # no Claude needed here
events, cues, opened, ok = [], [], [], True
core = C.Core(events.append, cues.append, tempfile.mkdtemp(), listen=False); A = core.agent; clicks, core._clicks = core._clicks, lambda: None
A.model = core.cfg["model"] = "haiku"  # never the paid one
A.hands.show_file = opened.append; A.hands.check = lambda: None
def check(name, good, extra=""):
    global ok; ok &= bool(good); print("PASS" if good else "FAIL", name, extra, flush=True)
def until(f, s=4):
    end = time.time() + s
    while time.time() < end and not f(): time.sleep(.01)
    return f()
def order(text): core.submit(text); time.sleep(.05); return until(lambda: not core.running, 6)
raw = json.dumps({"title": "Purring", "answer": "Cats purr when calm, and also when hurt.", "findings": [{"head": "Purrs lie between 25 and 150 Hz.", "text": "Forty-four cats were recorded.", "sources": [1, 2]}, {"head": "Made up.", "text": "x", "sources": [3]}], "chart": {"title": "Pitch", "kind": "bars", "items": [["Low", 25], ["High", 150]], "unit": "Hz", "sources": [1]},
                  "diagram": {"title": "How", "nodes": ["Brain", "Throat", "Purr"], "links": [[0, 1], [1, 2]]}, "sources": [{"url": "https://a.org/1", "title": "One"}, {"url": "https://b.org/2", "title": "Two"}, {"url": "https://invented.org/3", "title": "Three"}]})
go = threading.Event(); asked = []
def reader(question, saw, stop):
    asked.append(question); saw("search", "cats purr"); [saw("found", u) for u in ("https://a.org/1", "https://b.org/2/")]; saw("open", "https://a.org/1"); saw("read", "https://a.org/1")
    while not go.is_set():
        if stop.is_set(): raise research.Stopped()
        time.sleep(.01)
    return "```json\n" + raw + "\n```"
A.reader = lambda ask=False: True if ask else reader
done = []
def step(self, text, kind, replies):  # stands in for the model
    done.append(text); self.said = "ok"
    if "chart" in text: self._do({"a": "show", "title": "Hours", "text": "Tuesday.", "view": {"kind": "bars", "items": [["Mon", 1], ["Tue", 2]]}})
    return self.said
real = Agent._loop; Agent._loop = step

order("Research why cats purr. Compile the findings in a way I can see with a diagram")
check("research starts at once and Dive is free again", core.jobs and not core.running and until(lambda: core.state["phase"] == "research"), core.state["text"])
order("tell me something"); check("another command runs meanwhile", done == ["tell me something"])
core.state["phase"] == "say" and setattr(core, "idle_at", 1); until(lambda: core.state["phase"] == "research"); check("then the research is back in view", core.state["phase"] == "research")
go.set(); until(lambda: not core.jobs and core.kept); card = core.kept[1]
check("the answer stays with a picture and the report", core.state["phase"] == "say" and card["view"]["kind"] == "flow" and card["report"].endswith(".html") and core.idle_at is None)
check("no page jumps to the front after they went on", not opened)
h = core.history[0]; page = open(os.path.join(core.reports, h["report"]), encoding="utf-8").read()
check("it is in the history with its report", h["command"].startswith("Research why") and h["status"] == "done" and len([x for x in core.history if "Research" in x["command"]]) == 1)
check("an invented source and its claim are left out", "invented.org" not in page and "Made up." not in page and "a.org/1" in page)
check("the model hears what was found", any("150 Hz" in n for n in A.news) and "150 Hz" in A.recent[-1])
order("tell me more about the pitch"); setattr(core, "idle_at", 1); check("a related question keeps it", until(lambda: core.state.get("card")) and core.kept)
order("move it away"); check("“move it away” clears it", not core.kept and not A.kept and done[-1] != "move it away")
order("show me a chart"); check("a chart stays without a time limit", core.kept and core.state.get("card") and core.idle_at is None)
core.dismiss(); check("a click beside it closes it", not core.kept and core.state["phase"] == "idle")
order("show me a chart"); A.hands.open_app = lambda n: False; A._wait_for_window = lambda b: None; A.hands.find_app = lambda *a, **k: "notepad"
order("open notepad"); check("opening another app closes it", not core.kept)
go.clear(); order("Research why dogs bark at night"); until(lambda: core.state["phase"] == "research"); core.submit("stop"); check("“stop” ends research", until(lambda: not core.jobs) and core.history[0]["status"] == "stopped")
go.set(); order("Research why birds sing in the morning"); until(lambda: not core.jobs and opened); check("undisturbed, the report opens by itself", len(opened) == 1)
def broken(*a): raise RuntimeError("Claude Code stopped. You are offline")
A.reader = lambda ask=False: True if ask else broken
order("Research why fish sleep at night"); until(lambda: not core.jobs and core.state["phase"] == "error"); check("a failure says why", "offline" in core.state["text"], core.state["text"])
check("wake phrase by voice", core.call_me("hey Jarvis") is None and C.strip_wake("Hey Jarvis, open Notepad") == (True, "open Notepad") and json.load(open(core.config_path))["wake"][0]["say"] == "Hey Jarvis" and "Jarvis" in agent.persona(agent.SYSTEM)[:80])
check("a word that is used all the time is refused", core.call_me("stop") and core.cfg["wake"][0]["say"] == "Hey Jarvis"); wake.use(wake.DEFAULT)
yes = ["wipe all of the drawings", "move it away", "clear the diagram", "take that away", "close that", "i'm done with that", "get rid of it", "hide the chart", "remove the circles", "i don't need it anymore", "take it off the screen", "clear the screen", "get that out of the way", "put it away"]
no = ["close the tab", "move it to the left", "clear the search field", "delete it", "remove the last line of text", "close notepad", "i'm done with the first page, open the next", "hide the sidebar"]
check("words that put drawings away", [t for t in yes if not CLEAR.match(t)] + [t for t in no if CLEAR.match(t)] == [], str([t for t in yes if not CLEAR.match(t)] + [t for t in no if CLEAR.match(t)]))
yes = ["Research the impact of music on students", "Can you research why the sky is blue", "do some research on electric cars in winter", "Okay so I want you to research how bees sleep"]; no = ["research this", "Research that phenomenon for me", "research folder please open", "open the research paper"]
check("what starts research without a model", all(RESEARCH.match(t) for t in yes) and not any(RESEARCH.match(t) for t in no))
# --- the real loop with a scripted model and two made-up windows
Agent._loop = real; from screen import View
front = [1]; did = []; asked = []
class Gui:
    def __getattr__(self, n): return getattr(win32gui, n)
    def GetForegroundWindow(self): return front[0]
    def GetWindowText(self, h): return {1: "Chat", 2: "Browser"}.get(h, "")
import win32gui; agent.win32gui = Gui(); agent.is_elevated = lambda h: False; agent.process_name = lambda h: "x"
look = lambda *a, **k: View({1: "Chat", 2: "Browser"}[front[0]], (1000, 700), (0, 0), 1, "", front[0], [("button", f"{'chat' if front[0] == 1 else 'page'} {i}", i * 50, 0, i * 50 + 40, 40) for i in range(9)])
class Eyes: look = staticmethod(look); settle = staticmethod(lambda c: None); name_at = staticmethod(lambda x, y: None); wait_ready = staticmethod(lambda c, t: None)
A.eyes = Eyes(); H = A.hands
H.click = lambda x, y, *a: did.append(("click", "chat" if front[0] == 1 else "page")); H.type = lambda t: did.append(("type", front[0], t)); H.keys = lambda k: did.append(("key", front[0], k)); H.press = lambda k, *a: did.append(("key", front[0], k)); H.pause = lambda s: None; H.scroll = lambda *a: did.append(("scroll",))
H.windows = lambda: [(1, "Chat"), (2, "Browser")]; H.find_window = lambda t: {"Browser": 2, "Chat": 1}.get(t); H.focus = lambda h: front.__setitem__(0, h); H.open_url = lambda u: None
View.picture = lambda self, w=0: "x"
class Brain:
    kind, turns, warm = "haiku", 1, type("W", (), {"is_set": lambda s: True})()
    def ask(self, text, picture, check): asked.append(text); return iter([script.pop(0) + "\n"])
A._conversation = lambda: (setattr(A, "brain", b) or (b, False)); b = Brain()
def play(text, *replies): global script; script = list(replies); did.clear(); asked.clear(); return A.run(text)
A.named = A.by_name = True; core.kept = None; A.kept = ""; A.ink = []; A.news = []
play("look at the page and press the third thing", '{"a":"focus","title":"Browser"}\n{"a":"click","id":3}\n{"a":"type","text":"hi"}\n{"a":"done"}', '{"a":"click","id":2}\n{"a":"done"}')
check("a number from the window before is never clicked", did == [("click", "page")] and len(asked) == 2 and "Browser" in asked[1], str(did))
front[0] = 1; agent.browser = lambda: "C:/b/browser.exe"; agent.process_name = lambda h: "chat" if h == 1 else "browser"; clock = [0.0]
A._wait_for_browser_real = A._wait_for_browser; import types
A._wait_for_browser = lambda before: setattr(A, "adrift", before)  # it never came to the front
play("go to example.org and write hello there", '{"a":"url","u":"https://example.org"}\n{"a":"type","text":"hello there"}\n{"a":"key","k":"enter"}\n{"a":"done"}', '{"a":"done"}')
check("nothing is typed into a chat when the browser stays behind", did == [] and "did not come to the front" in asked[1], str(did))
gone = lambda: any(c["k"] == "unmark" for c in cues)
def on_show(): cues.clear(); A.kept, A.kept_for = "the answer 'Hours'", "hours"; core.kept = ("x", {})
on_show(); play("turn that music in the back down a little for me", '{"a":"unmark"}\n{"a":"key","k":"volumedown","times":2}\n{"a":"done"}'); check("a quieter song leaves the answer open", not gone() and ("key", 1, "volumedown") in did, str(did))
on_show(); play("write my landlord about the heater", '{"a":"unmark"}\n{"a":"type","text":"Dear"}\n{"a":"done"}'); check("another task closes it", gone() and did)
on_show(); play("go over to the browser window for me", '{"a":"focus","title":"Browser"}\n{"a":"done"}'); check("so does going to another window", gone())
on_show(); play("tidy up those doodles you made", '{"a":"unmark"}\n{"a":"done"}'); check("asked for in other words, it closes too", gone() and len(asked) == 1)
on_show(); play("what was the longest day there", '{"a":"say","text":"Tuesday"}\n{"a":"done"}'); check("a question about it leaves it open", not gone() and "Still on show" in asked[0])
on_show(); A.ink = ["a diagram"]; play("make the arrows blue", '{"a":"say","text":"Sorry, I can\'t change the arrow colour."}\n{"a":"done"}', '{"a":"say","text":"redrawn"}\n{"a":"done"}'); check("it is told that it can change its own drawing", len(asked) == 2 and "You can change" in asked[1]); A.ink = []
front[0] = 1; got = []; A.on_research = lambda *a: got.append(a); play("research that phenomenon and put it together", '{"a":"say","text":"I can\'t access the browser."}\n{"a":"done"}', '{"a":"research","q":"Why does ball lightning happen?"}\n{"a":"done"}'); check("“I can't access the browser” is turned around", got and "ball lightning" in got[0][0] and "You can" in asked[1], str(got))
got.clear(); play("could you maybe research black holes", '{"a":"say","text":"I cannot browse the web."}\n{"a":"done"}'); check("and at once when the question is complete", got and "black holes" in got[0][0], str(got))
got.clear(); A.run("Research bees and draw it out in Excalidraw"); check("a drawing elsewhere follows the report", got and "Excalidraw" in got[0][1], str(got))
# --- clicking beside things, with a made-up mouse and screen
import app, glass, screen
from types import SimpleNamespace as N
mouse = N(down=0, at=(0, 0)); screens = [(0, 0, 1000, 800), (1000, 0, 2000, 800)]; screen.screens = lambda: screens
C.ctypes = N(windll=N(user32=N(GetAsyncKeyState=lambda k: mouse.down, GetSystemMetrics=lambda n: 0))); C.win32api = N(GetCursorPos=lambda: mouse.at)
def press(a, b=None): mouse.at, mouse.down = a, 0x8000; clicks(); mouse.at, mouse.down = b or a, 0; clicks()
core.running, core.ended_at, core.kept = False, 0, ("x", {}); cues.clear(); press((500, 500)); check("a click is noticed", cues == [{"k": "away", "x": 500, "y": 500}], str(cues))
cues.clear(); press((500, 500), (500, 700)); check("selecting text or pulling a scroll bar is no click", not cues)
core.running = True; press((5, 5)); check("Dive's own clicks do not count", not cues); core.running = False; core.kept, core.drawn = None, False; press((5, 5)); check("with nothing on show nobody looks at the mouse", not cues)
g = glass.Glass(follow=False); shut = []
fake = N(core=N(kept=1, dismiss=lambda: shut.append("answer"), wipe=lambda: shut.append("drawing")), cues=N(glass=g, show=None), shape=N(frame=lambda: (300, 0, 600, 300), isVisible=lambda: True))
def away(x, y): shut.clear(); app.App.on_cue(fake, {"k": "away", "x": x, "y": y}); return list(shut)
check("on the answer it stays", away(400, 100) == []); check("beside it, it closes", away(100, 700) == ["answer"]); check("on another screen it stays", away(1500, 700) == [])
fake.core.kept = None; g.show({"marks": [dict(shape="rect", box=(100, 400, 200, 450)), dict(shape="rect", box=(100, 600, 200, 650))], "hwnd": None})
check("inside a diagram it stays", away(150, 520) == []); check("beside the diagram it goes", away(700, 520) == ["drawing"]); check("a click on the other screen leaves it", away(1700, 520) == [])
for m in g.marks: m["on"] = False
check("a drawing hidden with its window waits for that window", away(700, 520) == [])
os._exit(0 if ok else 1)
