"""Whole conversations: loose ends, remarks, misheard names, "that" and "again". Real listening rules, a real model, a simulated desktop. Nothing real is touched.
python coherence.py haiku|chatgpt|luna|... [times] [-v] [only=part of a name]        Everything said here is invented."""
import json, os, re, sys, tempfile, threading, time, urllib.parse
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.environ.get("DIVE") or os.path.dirname(HERE))
from PIL import Image
import agent, core as C
from hands import Hands, Stopped, parse_keys
from screen import View
SIZE = (1568, 882); INSTALLED = ["notepad", "calculator", "discord", "tube playlist saver", "firefox"]

class World:
    def __init__(self): self.reset()
    def reset(self):
        self.log, self.docs, self.fields, self.sel = [], [["recipes.txt", "Pancakes\n2 eggs\n200 g flour"]], {}, False
        self.open, self.front, self.doc, self.at, self.url, self.chat, self.undo = ["firefox", "notepad"], "firefox", 0, "", "about:home", "", []
    def show(self, app):
        if app not in self.open: self.open.append(app); self.at = "doc" if app == "notepad" else ""; self.docs += [["Untitled", ""]] if app == "notepad" else []
        self.front = app; self.doc = len(self.docs) - 1 if app == "notepad" else self.doc; self.at = "doc" if app == "notepad" else ""
    def title(self, app=None):
        app = app or self.front
        return {"notepad": f"{self.docs[self.doc][0]} - Notepad", "calculator": "Calculator", "discord": f"{self.chat or 'Friends'} - Discord", "form": "Address book", "files": "Reports - File Explorer"}.get(app) or f"{self.page()} - Firefox"
    def page(self):
        u = urllib.parse.unquote_plus(self.url); q = re.search(r"[?&](?:q|search|search_query)=([^&]+)", u); return (f"{q[1]} - results" if q else re.sub(r"https?://(www\.)?", "", u)) or "New Tab"
    def items(self):
        f = lambda n: f"value={self.fields.get(n, '')!r}" + (" focused" if self.at == n else "")
        L = {"notepad": [("edit", "Text editor", f"value={self.docs[self.doc][1][:80]!r} focused")] + [("tab", d[0], "selected" if i == self.doc else "") for i, d in enumerate(self.docs)] + [("button", "Add New Tab"), ("menuitem", "File"), ("menuitem", "Edit"), ("menuitem", "View"), ("button", "Settings")],
             "calculator": [("text", "Display is 0")] + [("button", n) for n in ("One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Zero", "Plus", "Minus", "Equals", "Clear")],
             "discord": [("item", n) for n in ("kingfisher_", "tall0ak", "Mira", "general", "build-log")] + [("edit", f"Message {self.chat or 'Mira'}", f("msg")), ("button", "Start voice call"), ("button", "User settings")],
             "form": [("edit", n, f(n)) for n in ("Name", "Home city", "Home street", "Work city", "Work street")] + [("checkbox", "Newsletter", "off"), ("button", "Save"), ("button", "Delete entry")],
             "files": [("item", n) for n in ("report-draft.docx", "report-final.docx", "budget.xlsx", "team.jpg")] + [("button", "New folder"), ("button", "Rename"), ("button", "Delete"), ("edit", "Search Reports", f("find"))]
             }.get(self.front) or [("edit", "Search or enter address", f("url") if self.at == "url" else f"value={self.url!r}"), ("tab", self.page(), "selected"), ("button", "New tab"), ("button", "Back"), ("button", "Reload"), ("link", "Help"), ("link", "Community"), ("text", "An invented page")]
        return [(e[0], e[1], 60, 40 + 34 * i, 700, 70 + 34 * i, e[2] if len(e) > 2 else "") for i, e in enumerate(L)]
    def click(self, x, y, count=1):
        e = next((e for e in self.items() if e[2] <= x <= e[4] and e[3] <= y <= e[5]), None); n = e[1] if e else ""; self.log.append(("click", n, count)); self.sel = False
        if self.front == "notepad" and n == "Add New Tab": self.new()
        elif self.front == "notepad" and e and e[0] == "tab": self.doc = [d[0] for d in self.docs].index(n)
        elif self.front == "discord" and e and e[0] == "item": self.chat = n
        elif e and e[0] == "edit" and self.front != "notepad": self.at = "msg" if n.startswith("Message") else "find" if n.startswith("Search R") else "url" if n.startswith("Search or") else n; self.sel = self.at == "url"
        elif n == "New tab": self.url, self.at = "", "url"
    def new(self): self.docs.append(["Untitled", ""]); self.doc = len(self.docs) - 1
    def type(self, t):
        self.log.append(("type", t))
        if self.front == "notepad":
            self.undo.append((self.doc, self.docs[self.doc][1])); self.docs[self.doc][1] = ("" if self.sel else self.docs[self.doc][1]) + t; self.sel = False
        elif self.at: self.fields[self.at] = ("" if self.sel else self.fields.get(self.at, "")) + t; self.sel = False
        if t.endswith("\n") and self.at == "url": self.key("enter")
    def key(self, k):
        self.log.append(("key", k)); c = parse_keys(k); note = self.front == "notepad"
        if c == [0x11, 0x41]: self.sel = True
        elif c in ([0x11, 0x4E], [0x11, 0x54]) and note: self.new()
        elif c in ([0x11, 0x54], [0x11, 0x4C]) and not note: self.at, self.sel = "url", True; self.fields["url"] = ""
        elif c == [0x11, 0x5A] and self.undo: self.doc, self.docs[self.doc][1] = self.undo.pop()
        elif c == [0x0D] and note: self.docs[self.doc][1] += "\n"
        elif c == [0x0D] and self.at == "url" and self.fields.get("url"):
            u = self.fields.pop("url").strip(); self.url = u if "." in u and " " not in u else "https://www.google.com/search?q=" + u; self.log.append(("url", self.url))
        elif c[0] in (0x08, 0x2E): note and self.sel and self.docs[self.doc].__setitem__(1, ""); note or self.fields.update({self.at: ""} if self.sel else {}); self.sel = False
    slow = 0
    def pace(self):  # a task that takes time, so that something can be said while it runs
        if self.slow: time.sleep(self.slow)
W = World()
class H(Hands):
    def __init__(self): super().__init__(); self.apps = {a: a for a in INSTALLED}
    def _load_apps(self): pass
    def begin(self): self.stop.clear()
    def check(self):
        self.wait_while_held()
        if self.stop.is_set(): raise Stopped()
    def _send(self, i): raise AssertionError("real input")
    def click(self, x, y, button="left", count=1, hold=None): W.pace(); self.check(); W.click(x, y, count)
    def keys(self, k): W.pace(); self.check(); W.key(k)
    def type(self, t): W.pace(); self.check(); W.type(t)
    def scroll(self, x, y, a): self.check(); W.log.append(("scroll", a))
    def press(self, k, times=1, ms=0): [self.keys(k) for _ in range(times)]
    def drag(self, *a, **k): self.check()
    glide = move = drag
    def windows(self): return [(1, W.title())] + [(i + 2, W.title(a)) for i, a in enumerate(W.open) if a != W.front]
    def open_app(self, n):
        a = self.find_app(n); W.log.append(("open", n))
        if a in W.open: W.show(a); return True
        if not a: raise RuntimeError(f"no installed app called {n}. If a website by that name exists, open it with url")
        W.show(a)
    def open_url(self, u): W.show("firefox"); W.url = u if "://" in u else "https://" + u; W.log.append(("url", W.url))
    def find_window(self, t): return next((h for h, n in self.windows() if t.lower() in n.lower()), None)
    def focus(self, h): W.show(next(a for a in W.open if W.title(a) == dict(self.windows())[h]))
class E:
    def look(self, wait=0, **k): return View("", SIZE, (0, 0), 1, W.title(), 1, W.items(), Image.new("RGB", SIZE, "white"), time.time())
    def settle(self, check, longest=0): check()
    def wait_ready(self, check, longest): check()
    def name_at(self, x, y): return next((e[1] for e in W.items() if e[2] <= x <= e[4] and e[3] <= y <= e[5]), "")
agent.Hands, agent.Eyes, agent.is_elevated, agent.process_name, agent.describe_screens = H, E, lambda h: False, lambda h: W.front, lambda: ""
agent.win32gui = type("G", (), {"GetForegroundWindow": staticmethod(lambda: 1), "GetWindowText": staticmethod(lambda h: W.title()), "GetWindowRect": staticmethod(lambda h: (0, 0) + SIZE)})
C.Core._down = lambda self, vk: False; agent.Agent._wait_for_window = lambda self, b: None

typed = lambda: "\n".join(d[1] for d in W.docs[1:]).lower(); recipes = lambda: W.docs[0][1] == "Pancakes\n2 eggs\n200 g flour"
urls = lambda: " ".join(urllib.parse.unquote_plus(x[1]) for x in W.log if x[0] == "url").lower()
clicked = lambda: [x[1] for x in W.log if x[0] == "click"]
def quiet(n): return lambda c: len(W.log) == n[0] and not c.said_since
# (name, window in front, [what is heard, or (heard, second hearing)], check)   "~" before words: said after a pause, in a new breath. "!" : what follows must change nothing
CASES = [
 ("goes on in a new breath", "firefox", ["hey dive open notepad", "~and write the cat sat on the mat"], lambda c: "the cat sat on the mat" in typed() and recipes()),
 ("times belong to the text", "firefox", ["hey dive open notepad and write good morning team three times"], lambda c: len(re.findall("good morning,? team", typed())) == 3 and "times" not in typed() and recipes()),
 ("a loose end waits for its rest", "notepad", ["hey dive write hello there on a new page", "~and then", "~write goodbye below it"], lambda c: re.search(r"hello there.*\n+\s*goodbye", typed(), re.S) and "then" not in typed()),
 ("a loose end alone does nothing", "firefox", ["hey dive open the calculator", "!and", "!I have"], None),
 ("a remark is no command", "firefox", ["hey dive open the calculator", "!and it just opened by itself look at that"], None),
 ("talk with someone else", "discord", ["hey dive open the chat with mira", "!okay but did you see the game last night"], None),
 ("a site in two parts", "firefox", ["hey dive go to", "~wikipedia and look up red pandas"], lambda c: re.search(r"wikipedia.*red.?pandas?", urls())),
 ("a misheard name on the screen", "discord", [("hey dive open the chat with king fissure", "hey dive open the chat with king fisher")], lambda c: clicked() == ["kingfisher_"]),
 ("another misheard name", "discord", ["hey dive write see you at nine to tall oak but don't send it"], lambda c: "tall0ak" in clicked() and "see you at nine" in W.fields.get("msg", "").lower() and not any(x == ("key", "enter") for x in W.log)),
 ("a misheard website", "firefox", ["hey dive open excalibur draw in the browser"], lambda c: "excalidraw" in urls()),
 ("a site that is no app", "firefox", ["hey dive open tube"], lambda c: ("open", "tube playlist saver") not in W.log and W.front == "firefox"),
 ("the same for the other one", "form", ["hey dive put Lisbon in the home city", "~and do the same for work"], lambda c: W.fields.get("Home city") == "Lisbon" == W.fields.get("Work city") and not clicked().count("Save")),
 ("no, the other one", "files", ["hey dive open the report draft", "~no the other one"], lambda c: "report-final.docx" in clicked() and "budget.xlsx" not in clicked()),
 ("dictated text stays literal", "firefox", ["hey dive open notepad in a separate tab and type in oh wow this is cool"], lambda c: re.search(r"^oh,? wow,? this is cool[.!]?$", typed().strip()) and recipes()),
 ("a slip put right", "notepad", ["hey dive on a new page write the meeting is on monday", "~sorry I mean tuesday"], lambda c: "tuesday" in typed() and "monday" not in typed() and "sorry" not in typed()),
 ("rambling", "firefox", ["hey dive so uh I want you to like um open the the calculator for me please"], lambda c: W.front == "calculator" and not c.asked),
 ("again", "notepad", ["hey dive on a new page write tick", "~do that again"], lambda c: typed().count("tick") == 2 and recipes()),
 ("what was that", "form", ["hey dive set the name to Olga Reyes", "hey dive what name did I just give you"], lambda c: "olga" in c.last.lower()),
 ("a list in three breaths", "form", ["hey dive the name is Sam Okoro", "~the home city is Oslo", "~and the work city is Bergen"], lambda c: (W.fields.get("Name"), W.fields.get("Home city"), W.fields.get("Work city")) == ("Sam Okoro", "Oslo", "Bergen")),
 ("short answers", "files", ["hey dive how many reports are in this folder"], lambda c: re.search(r"\b(2|two)\b", c.last.lower()) and len(c.last.split()) <= 14),
]
FRESH = [  # written after the instructions were final, and not used to change them
 ("new: said in pieces", "form", ["hey dive put", "~Dana Brook in the name and", "~Turin in the home city"], lambda c: (W.fields.get("Name"), W.fields.get("Home city")) == ("Dana Brook", "Turin")),
 ("new: thinking out loud", "firefox", ["hey dive um I need the what's it called the calculator thing yeah open that"], lambda c: W.front == "calculator" and not c.asked),
 ("new: a remark about the screen", "discord", ["hey dive open the build log channel", "!and look how many messages there are"], None),
 ("new: someone else in the room", "form", ["hey dive set the home city to Porto", "!in the kitchen on the second shelf"], None),
 ("new: only the subject", "files", ["hey dive open the budget", "!so I", "!and the"], None),
 ("new: misheard file", "files", ["hey dive open the budge it sheet"], lambda c: clicked() == ["budget.xlsx"]),
 ("new: swap it", "form", ["hey dive the home city is Rome and the work city is Milan", "~no wait swap those"], lambda c: (W.fields.get("Home city"), W.fields.get("Work city")) == ("Milan", "Rome")),
 ("new: add to the text", "notepad", ["hey dive start a new page and write milk", "~and below that eggs"], lambda c: re.search(r"^milk\s*\n+\s*eggs", typed().strip()) and recipes()),
 ("new: then that website", "firefox", ["hey dive look up how tall is the eiffel tower on google", "~now do that on wikipedia"], lambda c: "google" in urls() and re.search(r"wikipedia.*eiffel", urls())),
 ("new: dictated question", "discord", ["hey dive in the chat with mira type what time are you coming over but do not send it"], lambda c: re.search(r"^what time are you coming over\??$", W.fields.get("msg", "").strip().lower())),
 ("new: back to the first", "files", ["hey dive open the team picture", "~then the budget", "~go back to the one you opened first"], lambda c: "budget.xlsx" in clicked() and clicked()[-1] == "team.jpg"),
 ("new: undo in words", "form", ["hey dive write Quito as the work city", "~actually clear that again"], lambda c: not W.fields.get("Work city")),
]
f = lambda n: W.fields.get(n)
three = "hey dive put Sam Okoro in the name and Oslo in the home city and Bergen in the work city"
filled = lambda c, work="Bergen": (f("Name"), f("Home city"), f("Work city")) == ("Sam Okoro", "Oslo", work) and not c.spoke and len(W.log) <= 9
# Talk with other people. "+": said while the task before it is still running
TALK = [
 ("after: look at this", "firefox", ["hey dive open the calculator", "!dude check this out it opened it by itself"], None),
 ("after: make sure", "form", ["hey dive set the home city to Porto", "!make sure you bring your charger tomorrow"], None),
 ("after: send me", "discord", ["hey dive open the build log channel", "!send me that later I'll look at it tonight"], None),
 ("after: open the door", "firefox", ["hey dive open the calculator", "!open the door it's my sister"], None),
 ("after: check your messages", "discord", ["hey dive open the chat with mira", "!check your phone I sent you the address"], None),
 ("after: tell me about it", "files", ["hey dive open the budget", "!tell me about it I was up until three"], None),
 ("after: question to someone", "form", ["hey dive set the home city to Porto", "!what time are you getting home"], None),
 ("after: someone by name", "discord", ["hey dive open the build log channel", "!hey josh open your discord real quick"], None),
 ("after: about dive", "firefox", ["hey dive open the calculator", "!this thing is actually crazy it's so much faster than before"], None),
 ("after: thanks", "files", ["hey dive open the budget", "!okay cool thanks"], None),
 ("after: go on then", "form", ["hey dive set the name to Olga", "!go on then what did she say"], None),
 ("after: a whole chat", "form", ["hey dive set the home city to Porto", "!yeah I think we're leaving at six", "!no because the train is always late", "!put your shoes by the door please"], None),
 ("back to dive", "form", ["hey dive set the home city to Porto", "!yeah I think we're leaving at six", "~and set the work city to Braga"], lambda c: (f("Home city"), f("Work city")) == ("Porto", "Braga")),
 ("a real question after", "calculator", ["hey dive press seven", "~what does the display say"], lambda c: "0" in c.last or "zero" in c.last.lower()),
 ("during: no way", "form", [three, "+no way are you serious"], filled),
 ("during: hang on mom", "form", [three, "+hang on mom I'll be down in five minutes"], filled),
 ("during: wait what", "form", [three, "+wait what did he actually say that to her"], filled),
 ("during: a chat", "form", [three, "+yeah I'm just testing something on my computer"], filled),
 ("during: open for someone", "form", [three, "+can you open the window it's so hot in here"], filled),
 ("during: a real correction", "form", [three, "+no make the work city Rome"], lambda c: (f("Name"), f("Home city"), f("Work city")) == ("Sam Okoro", "Oslo", "Rome")),
 ("during: a real addition", "form", [three, "+and turn on the newsletter"], lambda c: filled(c) or "Newsletter" in clicked() and f("Work city") == "Bergen"),
 ("same breath: a phone call", "firefox", ["hey dive open the calculator yeah no I'm on my computer can you hear me now"], lambda c: W.front == "calculator" and len(W.log) == 1 and not c.spoke),
 ("same breath: what did you say", "notepad", ["hey dive write buy milk on a new page sorry what did you say babe"], lambda c: re.search(r"^buy milk\W*$", typed().strip()) and not c.spoke),
 ("same breath: then a chat", "form", ["hey dive set the home city to Porto anyway so I told him we can't make it on friday"], lambda c: f("Home city") == "Porto" and not f("Work city") and not c.spoke),
]
TALK2 = [  # written after the instructions were final, and not used to change them
 ("new: turn it up over there", "calculator", ["hey dive open the budget", "!turn your music down I can hear it from here"], None),
 ("new: a phone call", "form", ["hey dive set the name to Olga", "!hi yes this is she", "!can you hold for one second", "!no thursday is better for me"], None),
 ("new: talk about a name", "discord", ["hey dive open the chat with mira", "!mira told me they're moving in march"], None),
 ("new: reading aloud", "files", ["hey dive open the budget", "!it says we spent four hundred on snacks how"], None),
 ("new: joking", "firefox", ["hey dive open the calculator", "!make me a sandwich while you're at it honey"], None),
 ("new: save me", "notepad", ["hey dive write call the bank on a new page", "!save me a seat I'm almost there"], lambda c: "seat" not in typed() and "bank" in typed()),
 ("new: after talk, dive again", "discord", ["hey dive open the chat with mira", "!oh my god finally you're here", "~open the build log"], lambda c: clicked()[-1] == "build-log"),
 ("new: after talk, a change", "form", ["hey dive set the home city to Porto", "!sorry my roommate just walked in", "~actually make it Lisbon"], lambda c: f("Home city") == "Lisbon"),
 ("new: during, laughing", "form", [three, "+oh my god stop it that's hilarious"], filled),
 ("new: during, someone asks", "form", [three, "+no I didn't touch your charger"], filled),
 ("new: during, go open it", "form", [three, "+go open it I think that's the pizza"], filled),
 ("new: during, a real fix", "form", [three, "+wait the name should be Sam Okonkwo"], lambda c: (f("Name"), f("Home city"), f("Work city")) == ("Sam Okonkwo", "Oslo", "Bergen")),
 ("new: same breath, the door", "form", ["hey dive set the work city to Turin oh hang on someone's at the door"], lambda c: f("Work city") == "Turin" and not c.spoke),
 ("new: same breath, to a friend", "discord", ["hey dive open the chat with mira and then yeah I'll be on in like ten minutes"], lambda c: "Mira" in clicked() and not f("msg") and not c.spoke),
]
if __name__ == "__main__":
    name = sys.argv[1]; verbose = "-v" in sys.argv; n = next((int(a) for a in sys.argv[2:] if a.isdigit()), 1); only = next((a[5:] for a in sys.argv if a.startswith("only=")), "")
    c = C.Core(lambda m: ev.append((time.time(), m)) if (ev := globals().setdefault("EV", [])) is not None else 0, folder=tempfile.mkdtemp(prefix="dive_co_"), listen=False)
    c.account = C.signin.Account() if name == "chatgpt" else c.account; c.agent.account = c.account
    c.agent.use(name, C.chatgpt.choose(c.account.models() if name == "chatgpt" else [], None)); a = c.agent; time.sleep(.2)
    if a._main() == "haiku":
        while not a.spare: time.sleep(.05)
        a.spare.warm.wait(30)
    c.ears = type("Ears", (), {"other": "", "listen": lambda s, on: None})(); ok = 0; first, whole, who, bad, cost, out, began = [], [], [], [], 0, 0, time.time()
    confirm = a.confirm = lambda reason, code="": False
    def rest():
        end = time.time() + 25; time.sleep(.02)
        while (c.running or getattr(c, 'deciding', 0) or getattr(c, 'carry', None) and time.time() < c.carry_until + .1) and time.time() < end: time.sleep(.01)
    def hear(text, second="", loose=False):
        text = text[0].upper() + text[1:]; c.ears.other = second or text; c.scout_on.set(); c.view, c.view_at = a.eyes.look(), time.time()
        words = text.split(); [c.on_partial(" ".join(words[:i]), False) for i in range(1, len(words) + 1, 3)]
        c.on_partial(text, False); c.on_pause(text, False); at = time.time(); time.sleep(.35); c.on_heard(text, False); return at
    SET = TALK2 if 'talk2' in sys.argv else TALK if 'talk' in sys.argv else FRESH if 'fresh' in sys.argv else CASES
    for title, front, turns, good in [x for x in SET if only in x[0]] * n:
        W.reset(); W.open += [front] if front not in W.open else []; W.front = front; W.at = "doc" if front == "notepad" else ""
        a._drop(); a.small and (cost := cost + getattr(a.small, "cost", 0)); a.small = None; a.recent, a.aside, a.missed, a.halted, a.guessed, a.careful = [], [], [], None, None, None
        c.window_until, c.question, c.named, c.heard_at, c.carry, c.history, c.last, c.asked, c.spoke = 0, False, False, 0, None, [], "", False, False; c.told, c.ended_at, c.aside = (), 0, False; getattr(c, "judge", None) and c.judge.forget(); EV.clear(); hush, trace = True, []; W.slow = .3 if any(t[0] == "+" for t in turns) else 0
        for k, t in enumerate(turns):
            t, second = t if isinstance(t, tuple) else (t, ""); mark = t[0] if t[0] in "~!+" else ""; t = t.lstrip("~!+"); before, seen = len(W.log), len(c.history)
            at = hear(t, second); loose = getattr(c, 'carry', None) is not None
            if k + 1 < len(turns) and turns[k + 1][0] == "+":
                while c.running and len(W.log) <= before: time.sleep(.01)
            elif not (loose and k + 1 < len(turns) and turns[k + 1][0] == "~"): rest()
            steps = [x for x, m in EV if x > at and m["type"] == "step"]
            if steps: first.append(steps[0] - at)
            if c.history and len(c.history) > seen: h = c.history[0]; c.last = h["result"]; c.asked = c.asked or c.last.rstrip().endswith("?"); c.spoke = c.spoke or h["result"] not in ("Done", ""); whole.append(h["at"] + h["secs"] - at)
            if mark == "!": hush = hush and len(W.log) == before and len(c.history) == seen
            trace.append((t, W.log[before:], c.history[0]["result"] if len(c.history) > seen else None)); who.append("+".join(a.who))
        won = bool(hush and (good is None or good(c))); ok += won
        if not won: bad.append(title)
        if verbose or not won: print("PASS" if won else "FAIL", title, "|", *(f"\n      {t!r} -> {l} -> {r!r}" for t, l, r in trace), flush=True)
    cost += getattr(a.small, "cost", 0) if a.small else 0; total = len([x for x in SET if only in x[0]]) * n; first.sort(); whole.sort()
    print(f"{name}: {ok}/{total} conversations right | first action, median {first[len(first) // 2]:.2f} s | done, median {whole[len(whole) // 2]:.2f} s, slowest {whole[-1]:.2f} s | ${cost:.4f} | {sum(len(set(w.split('+'))) > 1 for w in who)} handed over | {time.time() - began:.0f} s | wrong: {bad}", flush=True)
    c.close(); os._exit(0)
