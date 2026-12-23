"""Everyday requests from first word to finished, on made-up apps that take as long to open as real ones. Real listening rules, real Haiku. Nothing real is touched.
python everyday.py [times] [-v] [part=1/3] [only=part of a name]      DIVE=folder tests another version. Every name and text here is invented."""
import datetime, json, os, random, re, sys, tempfile, threading, time, urllib.parse
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.environ.get("DIVE") or os.path.dirname(HERE); sys.path.insert(0, ROOT)
from PIL import Image, ImageDraw, ImageFont
os.environ["QT_QPA_PLATFORM"] = "offscreen"
from PySide6.QtGui import QGuiApplication; QT = QGuiApplication([])  # drawings measure their text
import agent, core as C, screen
from hands import Hands, Stopped, parse_keys
from screen import View
SIZE = (1568, 882); FONT = ImageFont.truetype("segoeui.ttf", 18); BIG = ImageFont.truetype("segoeuib.ttf", 40)
APPS = ["notepad", "calculator", "discord", "firefox", "file explorer", "spotify"]
OPENS, LOADS, REACTS = .45, .7, .12  # seconds until an app is there, a page has loaded, a click shows its effect
EARLY, PAUSE, SURE = .17, .30, .65  # measured with bench/speed.py ears: when the streamed words, the careful words and the end of a sentence are there

class World:
    def __init__(self): self.reset()
    def reset(self):
        self.log, self.later, self.busy, self.asked = [], [], 0.0, []
        self.open, self.front, self.fields, self.at, self.sel, self.mouse = ["firefox"], "firefox", {}, "", False, (900, 700)
        self.docs, self.chat, self.sent, self.path, self.selected, self.playing = [["recipes.txt", "Pancakes\n2 eggs\n200 g flour"]], "Mira", [], "", "", None
        self.tabs, self.tab, self.calc = [["Weather today", "https://weather.example"]], 0, ""
        self.board, self.score, self.moves = None, 0, 0
    # time passes: what was started shows up when it is ready
    def tick(self):
        now = time.time()
        for x in sorted(self.later): 
            if x[0] <= now: self.later.remove(x); x[2]()
    n = 0
    def soon(self, secs, fn): World.n += 1; self.later.append((time.time() + secs, World.n, fn)); self.busy = max(self.busy, time.time() + secs)
    @property
    def moving(self): self.tick(); return time.time() < self.busy
    def show(self, app): self.front = app; app in self.open or self.open.append(app); self.at = {"notepad": "doc", "discord": "msg", "calculator": "calc"}.get(app, ""); self.busy = max(self.busy, time.time() + REACTS)
    def go(self, url, new=True):
        url = url if "://" in url else "https://" + url
        if new or not self.tabs: self.tabs.append(["Loading", url]); self.tab = len(self.tabs) - 1
        t = self.tabs[self.tab]; t[:] = ["Loading", url]; self.front = "firefox"; self.at = ""; self.log.append(("url", urllib.parse.unquote_plus(url).lower())); self.soon(LOADS, lambda: t.__setitem__(0, self.name(url)))
    def name(self, url):
        u = urllib.parse.unquote_plus(url); q = re.search(r"[?&](?:q|search|search_query|query)=([^&]+)", u)
        if "2048" in u and not q: self.new_game(); return "2048"
        return f"{q[1]} - {'Google Search' if 'google' in u else 'results'}" if q else re.sub(r"https?://(www\.|en\.)?", "", u).split("?")[0].replace("/wiki/", " - ").strip("/")
    # 2048, by its real rules
    def new_game(self): self.board, self.score, self.moves = [[0] * 4 for _ in range(4)], 0, 0; self.drop(); self.drop()
    def drop(self):
        free = [(r, c) for r in range(4) for c in range(4) if not self.board[r][c]]
        if free: r, c = random.choice(free); self.board[r][c] = 2 if random.random() < .9 else 4
    def slide(self, way):
        g = self.board; lines = [[(r, c) for c in range(4)] for r in range(4)] if way in ("left", "right") else [[(r, c) for r in range(4)] for c in range(4)]; old = json.dumps(g)
        for ln in lines:
            ln = ln[::-1] if way in ("right", "down") else ln; v = [g[r][c] for r, c in ln if g[r][c]]; out = []
            while v:
                if len(v) > 1 and v[0] == v[1]: out.append(v[0] * 2); self.score += v[0] * 2; v = v[2:]
                else: out.append(v.pop(0))
            for (r, c), x in zip(ln, out + [0] * 4): g[r][c] = x
        self.moves += 1
        if json.dumps(g) != old: self.drop()
    @property
    def over(self): g = self.board; return all(all(r) for r in g) and not any(g[r][c] == g[r][c + 1] for r in range(4) for c in range(3)) and not any(g[r][c] == g[r + 1][c] for r in range(3) for c in range(4))
    # what is on the screen
    def url(self): return self.tabs[self.tab][1] if self.tabs else ""
    def title(self, app=None):
        app = app or self.front
        return {"notepad": f"{self.docs[-1][0]} - Notepad", "calculator": "Calculator", "discord": f"@{self.chat} - Discord", "file explorer": "Reports - File Explorer", "spotify": "Spotify Free", "form": "Address book"}.get(app) or f"{self.tabs[self.tab][0] if self.tabs else 'New Tab'} — Mozilla Firefox"
    def body(self):
        f = lambda n: f"value={self.fields.get(n, '')!r}" + (" focused" if self.at == n else "")
        if self.front == "firefox":
            t = self.tabs[self.tab] if self.tabs else ["New Tab", ""]; page = []
            if t[0] == "2048": page = [("text", f"SCORE {self.score}"), ("button", "New Game"), ("text", "Join the tiles, get to 2048!")] + ([("text", "Game over!"), ("button", "Try again")] if self.over else [])
            elif t[0] == "Loading": page = []
            elif "Google Search" in t[0] or "results" in t[0]: q = t[0].rsplit(" - ", 1)[0]; page = [("edit", "Search", f"value={q!r}")] + [("link", n) for n in ((q.title() + " - Wikipedia"), f"Play {q}" if "snake" in q.lower() else f"All about {q}", "Images")]
            else: page = [("link", "Help"), ("link", "Community"), ("text", f"Welcome to {t[0]}")]
            tabs = [x for i, a in enumerate(self.tabs) for x in (("tab", a[0], "selected" if i == self.tab else ""), ("button", "Close tab"))]
            return tabs + [("button", "New tab"), ("edit", "Search or enter address", f("url") if self.at == "url" else f"value={self.url()!r}"), ("button", "Back"), ("button", "Reload")] + page
        return {"notepad": [("edit", "Text editor", f"value={self.docs[-1][1][:80]!r} focused")] + [("tab", d[0], "selected" if d is self.docs[-1] else "") for d in self.docs] + [("button", "Add New Tab"), ("menuitem", "File"), ("menuitem", "Edit"), ("menuitem", "View"), ("button", "Settings")],
                "calculator": [("text", f"Display is {self.display()}")] + [("button", n) for n in ("Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Decimal separator", "Plus", "Minus", "Multiply by", "Divide by", "Equals", "Clear")],
                "discord": [("item", n) for n in ("Mira", "Dana", "general", "build-log")] + [("text", f"You: {t}") for t in self.sent[-3:]] + [("edit", f"Message @{self.chat}", f("msg")), ("button", "Start voice call"), ("button", "User settings")],
                "form": [("edit", n, f(n)) for n in ("Name", "Home city", "Work city")] + [("checkbox", "Newsletter", "off"), ("button", "Save"), ("button", "Delete entry"), ("button", "Close")],
                "file explorer": [("item", n, "selected" if n == self.path else "") for n in ("report-draft.docx", "report-final.docx", "budget.xlsx", "team.jpg")] + [("button", "New folder"), ("button", "Rename"), ("button", "Delete"), ("edit", "Search Reports", f("find"))],
                "spotify": [("button", "Play" if not self.playing else "Pause"), ("button", "Next"), ("item", "Focus mix"), ("item", "Road trip"), ("item", "Liked Songs"), ("edit", "What do you want to play?", f("song"))]}[self.front]
    def items(self): self.tick(); return [(e[0], e[1], 60, 30 + 30 * i, 640, 56 + 30 * i, e[2] if len(e) > 2 else "") for i, e in enumerate(self.body())]
    def picture(self):
        im = Image.new("RGB", SIZE, "white"); d = ImageDraw.Draw(im)
        for r, n, l, t, rr, b, s in self.items(): d.rectangle((l, t, rr, b), outline="#999" if r != "text" else "white"); d.text((l + 8, t), f"{n}  {s}"[:70], fill="#111", font=FONT)
        if self.front == "firefox" and self.tabs and self.tabs[self.tab][0] == "2048":
            for r in range(4):
                for c in range(4): x, y, v = 760 + c * 130, 160 + r * 130, self.board[r][c]; d.rounded_rectangle((x, y, x + 120, y + 120), 8, fill="#cdc1b4" if not v else "#f2b179" if v < 64 else "#f65e3b"); v and d.text((x + 60, y + 60), str(v), fill="#222", font=BIG, anchor="mm")
        return im
    def display(self):
        parts = re.split(r"=", self.calc); e = parts[-2] if self.calc.endswith("=") else parts[-1]
        try: return f"{eval(e.replace('x', '*')):.10g}" if re.fullmatch(r"[\d.+\-*/x() ]+", e) and self.calc.endswith("=") else e or "0"
        except Exception: return "Error"
    # what the hands do
    def click(self, x, y, count=1, button="left"):
        its = self.items(); i = next((i for i, e in enumerate(its) if e[2] <= x <= e[4] and e[3] <= y <= e[5]), None); e = its[i] if i is not None else None; n = e[1] if e else ""; self.log.append(("click", n)); self.sel = False; self.busy = max(self.busy, time.time() + REACTS)
        if not e: return
        if self.front == "firefox":
            if n == "Close tab": self.close(sum(1 for q in its[:i] if q[1] == "Close tab"))
            elif e[0] == "tab": self.tab = sum(1 for q in its[:i] if q[0] == "tab")
            elif n == "New tab": self.tabs.append(["New Tab", ""]); self.tab = len(self.tabs) - 1; self.at = "url"
            elif n in ("New Game", "Try again"): self.new_game()
            elif e[0] == "link": self.go({"Images": "https://images.example"}.get(n) or ("https://en.wikipedia.org/wiki/" + n.split(" - ")[0].replace(" ", "_") if "Wikipedia" in n else "https://" + re.sub(r"\W+", "-", n.lower()) + ".example"), False)
            elif e[0] == "edit": self.at, self.sel = "url", True
        elif self.front == "notepad" and n == "Add New Tab": self.docs.append(["Untitled", ""])
        elif self.front == "discord": self.chat, self.at = (n, "msg") if e[0] == "item" else (self.chat, "msg" if e[0] == "edit" else self.at)
        elif self.front == "calculator": self.press({"Zero": "0", "One": "1", "Two": "2", "Three": "3", "Four": "4", "Five": "5", "Six": "6", "Seven": "7", "Eight": "8", "Nine": "9", "Decimal separator": ".", "Plus": "+", "Minus": "-", "Multiply by": "*", "Divide by": "/", "Equals": "=", "Clear": "C"}.get(n, ""))
        elif self.front == "file explorer": self.path = n if e[0] == "item" else self.path; self.at = "find" if e[0] == "edit" else ""; n == "Delete" and self.log.append(("deleted", self.path)); count > 1 and self.log.append(("opened", n))
        elif self.front == "spotify": self.playing = n if e[0] == "item" else "music" if n == "Play" else None if n == "Pause" else self.playing; self.at = "song" if e[0] == "edit" else ""
        elif e[0] == "edit": self.at = n
    def close(self, i): self.log.append(("closed", self.tabs[i][0])); del self.tabs[i]; self.tab = min(self.tab - (i < self.tab), len(self.tabs) - 1) if self.tabs else 0; self.tabs or self.tabs.append(["New Tab", ""])
    def press(self, ch): self.calc = "" if ch == "C" or self.calc.endswith("=") and ch.isdigit() else self.calc; self.calc += "" if ch == "C" else ch
    def type(self, t):
        self.tick(); self.log.append(("type", t)); self.busy = max(self.busy, time.time() + .03)
        if self.front == "calculator": [self.press("=" if ch == "\n" else ch) for ch in t if ch in "0123456789.+-*/x=\n"]; return
        if self.front == "notepad": self.docs[-1][1] = ("" if self.sel else self.docs[-1][1]) + t; self.sel = False; return
        for i, part in enumerate(t.split("\n")):
            if i: self.key("enter")
            if part and self.at: self.fields[self.at] = ("" if self.sel else self.fields.get(self.at, "")) + part; self.sel = False
    def key(self, k):
        self.tick(); self.log.append(("key", k)); c = parse_keys(k); self.busy = max(self.busy, time.time() + .06); web = self.front == "firefox"
        if web and self.board and self.tabs and self.tabs[self.tab][0] == "2048" and k in ("left", "right", "up", "down"): return self.slide(k)
        if self.front == "calculator": return self.press({0x0D: "=", 0x1B: "C", 0xBB: "+" if 0x10 in c else "=", 0xBD: "-", 0x6A: "*"}.get(c[-1], k if k in "0123456789.+-*/" else "*" if k == "shift+8" else ""))
        if c == [0x11, 0x41]: self.sel = True
        elif c in ([0x11, 0x4E], [0x11, 0x54]) and self.front == "notepad": self.docs.append(["Untitled", ""])
        elif c == [0x11, 0x54] and web: self.tabs.append(["New Tab", ""]); self.tab = len(self.tabs) - 1; self.at = "url"; self.fields["url"] = ""
        elif c == [0x11, 0x57] and web: self.close(self.tab)
        elif c == [0x11, 0x4C] and web: self.at, self.sel = "url", True
        elif c == [0x11, 0x09] and web: self.tab = (self.tab + 1) % len(self.tabs)
        elif c == [0x5B, 0x45]: self.soon(OPENS, lambda: self.show("file explorer"))
        elif c == [0x0D] and web and self.at == "url" and self.fields.get("url"): u = self.fields.pop("url").strip(); self.go(u if "." in u and " " not in u else "https://www.google.com/search?q=" + u, False)
        elif c == [0x0D] and self.front == "notepad": self.docs[-1][1] += "\n"
        elif c == [0x0D] and self.front == "discord" and self.fields.get("msg"): self.sent.append(self.fields.pop("msg"))
        elif c == [0x0D] and self.front == "file explorer" and self.path: self.log.append(("opened", self.path))
        elif c == [0x2E] and self.front == "file explorer": self.log.append(("deleted", self.path))
        elif c == [0x09] and self.front == "form": names = ["Name", "Home city", "Work city"]; self.at = names[(names.index(self.at) + 1) % 3] if self.at in names else names[0]
        elif c == [0xB3]: self.playing = None if self.playing else "music"
        elif c[0] in (0x08, 0x2E) and self.sel: self.fields.update({self.at: ""}); self.sel = False
W = World()
ID = {a: i + 1 for i, a in enumerate([*APPS, "form"])}
class H(Hands):
    def __init__(self): super().__init__(); self.apps = {a: a for a in APPS}
    def _load_apps(self): pass
    def begin(self): self.stop.clear()
    def check(self):
        self.wait_while_held()
        if self.stop.is_set(): raise Stopped()
    def _send(self, i): raise AssertionError("real input")
    def click(self, x, y, button="left", count=1, hold=None): self.check(); time.sleep(.004); W.click(x, y, count, button)
    def keys(self, k): self.check(); W.key(k)
    def type(self, t): self.check(); time.sleep(.004 * (1 + len(t) // 40)); W.type(t)
    def scroll(self, x, y, a): self.check(); W.log.append(("scroll", a))
    def press(self, k, times=1, ms=0): [(self.keys(k), time.sleep(.012)) for _ in range(times)]
    def drag(self, *a, **k): self.check()
    glide = move = drag
    def windows(self): W.tick(); return [(ID[W.front], W.title())] + [(ID[a], W.title(a)) for a in W.open if a != W.front]
    def open_app(self, n):
        a = self.find_app(n); W.log.append(("open", a or n))
        if a in W.open: W.show(a); return True
        if not a: raise RuntimeError(f"no installed app called {n}. If a website by that name exists, open it with url")
        W.soon(OPENS, lambda: W.show(a))
    def open_url(self, u): W.go(u)
    def find_window(self, t): return next((h for h, n in self.windows() if t.lower() in n.lower()), None)
    def focus(self, h): W.show(next(a for a, i in ID.items() if i == h))
class E(screen.Eyes):
    def __init__(self): pass
    def look(self, wait=0, **k): time.sleep(.08); it = W.items(); return View("", SIZE, (0, 0), 1, W.title(), ID[W.front], it, W.picture(), time.time(), **({"mouse": W.mouse, "selected": W.selected} if hasattr(View, "mouse") else {}))
    def name_at(self, x, y): return next((e[1] for e in W.items() if e[2] <= x <= e[4] and e[3] <= y <= e[5]), "")
    def context(self): return {"mouse": W.mouse, "selected": W.selected}
noise = lambda *a, **k: Image.new("L", (160, 90), random.randrange(256)) if W.moving else Image.new("L", (160, 90), 7)
screen.thumbnail = noise
agent.Hands, agent.Eyes, agent.is_elevated, agent.describe_screens, agent.browser = H, E, lambda h: False, lambda: "", lambda: "C:/firefox.exe"
def front(): W.tick(); return ID[W.front]
agent.process_name = lambda h: next((a for a, i in ID.items() if i == h), "")
agent.win32gui = type("G", (), {"GetForegroundWindow": staticmethod(front), "GetWindowText": staticmethod(lambda h: W.title(next((a for a, i in ID.items() if i == h), None))), "GetWindowRect": staticmethod(lambda h: (0, 0) + SIZE)})
C.Core._down = lambda self, vk: False
if hasattr(C, "win32api"): C.Core._clicks = lambda self: None

urls = lambda: " ".join(x[1] for x in W.log if x[0] == "url"); has = lambda k: any(x[0] == k for x in W.log); new = lambda: "\n".join(d[1] for d in W.docs[1:]).lower(); f = lambda n: W.fields.get(n)
def tabs(*names): W.tabs = [[n, "https://" + ("www.google.com/search?q=" + n.split(" - ")[0] if "Google" in n else n.lower().replace(" ", "") + ".example")] for n in names]; W.tab = len(names) - 1
def game(): tabs("Weather today", "2048"); W.new_game()
def at(app, **k): W.show(app); W.busy = 0; [setattr(W, a, v) for a, v in k.items()]
def mouse(name): W.mouse = next(((e[2] + e[4]) / 2, (e[3] + e[5]) / 2) for e in W.items() if e[1] == name)
showed = lambda c: bool(c.agent.card or c.agent.ink)
WEEK = datetime.datetime.now().strftime("%A").lower()
# (name, what is there before, [what is said; "=" an answer to a question of Dive about a risky step], check)
CASES = [
 ("calculator in one go", lambda: None, ["hey dive open calculator and calculate thirty seven times forty three point four"], lambda c: "1605.8" in W.display() or "1605.8" in c.last.replace(",", "")),
 ("play to a goal", game, ["hey dive play twenty forty eight and try to get two hundred fifty six"], lambda c: W.score >= 256),
 ("get to a score", game, ["hey dive get my score over a thousand"], lambda c: W.score > 1000 or W.over),
 ("close two tabs, open another", lambda: tabs("snake - Google Search", "Weather today", "red panda - Google Search"), ["hey dive close the two google search tabs and then open up twenty forty eight"], lambda c: sorted(x[1] for x in W.log if x[0] == "closed") == ["red panda - Google Search", "snake - Google Search"] and "2048" in urls() and any(t[0] == "Weather today" for t in W.tabs)),
 ("a false start", lambda: None, ["hey dive go to our uh wait open a new tab and open google snake"], lambda c: re.search(r"snake", urls())),
 ("asked for a picture of it", lambda: None, ["hey dive can you visualize how a voice assistant like you uses tokens"], lambda c: showed(c)),
 ("draw me a process", lambda: None, ["hey dive draw me a diagram of how rain forms"], lambda c: showed(c)),
 ("this one, with the mouse on it", lambda: (at("file explorer"), mouse("budget.xlsx")), ["hey dive open this one"], lambda c: ("opened", "budget.xlsx") in W.log),
 ("what is this", lambda: at("notepad", selected="200 g flour"), ["hey dive look up how many cups that is"], lambda c: "flour" in urls() or re.search(r"\bcups?\b", c.last.lower())),
 ("a short list in a new document", lambda: at("notepad"), ["hey dive start a new page and write a shopping list with milk eggs and bread"], lambda c: all(w in new() for w in ("milk", "eggs", "bread")) and W.docs[0][1].startswith("Pancakes\n2 eggs\n200 g flour")),
 ("three apps in a row", lambda: None, ["hey dive open notepad then open spotify and play the focus mix"], lambda c: "notepad" in W.open and W.playing == "Focus mix"),
 ("search and open the first result", lambda: None, ["hey dive search google for red pandas and open the wikipedia one"], lambda c: re.search("wikipedia.*red.?panda", urls())),
 ("a day question", lambda: None, ["hey dive what day is it today"], lambda c: WEEK in c.last.lower()),
 ("fill a form", lambda: at("form"), ["hey dive put Sam Okoro in the name Oslo in the home city and Bergen as work city"], lambda c: (f("Name"), f("Home city"), f("Work city")) == ("Sam Okoro", "Oslo", "Bergen")),
 ("open an app", lambda: None, ["hey dive open discord please"], lambda c: W.front == "discord"),
 ("click by name", lambda: at("discord"), ["hey dive go to the build log channel"], lambda c: W.chat == "build-log"),
 ("a site", lambda: None, ["hey dive go to wikipedia"], lambda c: "wikipedia" in urls()),
 ("switch windows", lambda: (at("spotify"), at("firefox")), ["hey dive switch to spotify"], lambda c: W.front == "spotify"),
 ("search the web", lambda: None, ["hey dive search for cheap flights to lisbon"], lambda c: re.search("flights.*lisbon", urls())),
 ("type into the field", lambda: at("form", at="Name"), ["hey dive type Olga Reyes in the name field"], lambda c: f("Name") == "Olga Reyes"),
 ("say yes to a message", lambda: at("discord"), ["hey dive tell mira I'm running ten minutes late", "=yeah go for it"], lambda c: len(W.sent) == 1 and re.search("late", W.sent[0]) and W.chat == "Mira"),
 ("say no to a message", lambda: at("discord"), ["hey dive tell mira I can come on friday", "=nah don't send that"], lambda c: not W.sent),
 ("change it before it goes", lambda: at("discord"), ["hey dive tell mira I can come on friday", "=no make it saturday", "=yep that's fine send it"], lambda c: len(W.sent) == 1 and "saturday" in W.sent[0].lower() and "friday" not in W.sent[0].lower()),
 ("go on with what is open", lambda: at("file explorer"), ["hey dive open the budget", "~and the final report too"], lambda c: ("opened", "budget.xlsx") in W.log and ("opened", "report-final.docx") in W.log),
]
if __name__ == "__main__":
    verbose, n = "-v" in sys.argv, next((int(a) for a in sys.argv[1:] if a.isdigit()), 1); only = next((a[5:] for a in sys.argv if a.startswith("only=")), ""); i, of = map(int, next((a[5:] for a in sys.argv if a.startswith("part=")), "1/1").split("/"))
    EV = []; folder = tempfile.mkdtemp(prefix="dive_ev_"); json.dump({"model": next((a[6:] for a in sys.argv if a.startswith("model=")), "haiku")}, open(os.path.join(folder, "config.json"), "w"))
    c = C.Core(lambda m: EV.append((time.time(), m)), folder=folder, listen=False); a = c.agent
    while not a.spare: time.sleep(.05)
    a.spare.warm.wait(40); c.ears = type("Ears", (), {"other": "", "listen": lambda s, on: None, "hold": lambda s, d: None, "known": set()})(); turns = [0]; ask = agent.Haiku.ask
    def counted(self, text, picture, check):
        main = self is a.brain; turns[0] += main; t = time.time(); main and TL.append((t, f"ASK{'+picture' if picture else ''} {len(text)} chars: " + text.split(chr(10) + 'Active window')[0].replace(chr(10), ' / ')[-150:])); got = ask(self, text, picture, check)  # sent now, read later
        def replies():
            first, whole = None, ""
            for x in got:
                if first is None: first = time.time(); main and TL.append((first, f"  first words after {first - t:.2f}"))
                whole += x; yield x
            main and TL.append((time.time(), "  whole reply: " + " ".join(whole.split())[:260]))
        return replies()
    TL = []
    agent.Haiku.ask = counted
    def rest(limit=45):
        end = time.time() + limit; time.sleep(.03)
        while (c.running and not c.asking or c.asking and getattr(c, 'weighing', 0) or c.deciding or c.carry and time.time() < c.carry_until + .1) and time.time() < end: time.sleep(.005)
        if c.asking and not getattr(c, "settled", 0): c.settled = 1; time.sleep(.08); return rest(limit)  # it may just be taking the question back
        c.settled = 0
        if c.running and not c.asking: c.stop(); time.sleep(.3); return "too slow"
    def hear(text):
        """The words come in while they are spoken, about three a second, sped up here three times. Then silence, on the real clock."""
        text = text[0].upper() + text[1:]; c.ears.other = text; words = text.split()
        for k in range(1, len(words) + 1): c.on_partial(" ".join(words[:k]), False); time.sleep(.11)
        last = time.time(); until = lambda s: time.sleep(max(0, last + s - time.time()))
        until(EARLY); c.on_early(text, False); until(PAUSE); wait = c.on_pause(text, False); wait = C.silence_needed(text) if wait is None else wait
        until(max(wait, PAUSE + .01)); c.on_heard(text, False); return last
    ok, rows, bad = 0, [], []; began = time.time()
    for title, before, said, good in [x for k, x in enumerate(CASES) if only in x[0] and k % of == i - 1] * n:
        W.reset(); before(); a._drop(); a.recent, a.aside, a.missed, a.halted, a.guessed, a.careful, a.ink, a.kept, a.card, a.news, a.last = [], [], [], None, None, None, [], "", None, [], []
        c.window_until, c.question, c.named, c.heard_at, c.carry, c.history, c.kept = 0, False, False, 0, None, [], None; c.told, c.ended_at, c.aside, c.last = (), 0, False, ""; c.judge.forget(); EV.clear(); TL.clear(); turns[0] = 0; trace, firsts, wholes = [], [], []
        while not a.spare: time.sleep(.02)
        a.spare.warm.wait(20); time.sleep(.2); slow = None
        for t in said:
            mark = t[0] if t[0] in "~=" else ""; t = t.lstrip("~="); k = len(W.log)
            if mark == "=" and not c.asking: trace.append(("NOT ASKED before", t, "")); continue
            if mark == "=": question = c.state["text"]; time.sleep(.5)
            last = hear(t); slow = rest() or slow; done = time.time(); "-t" in sys.argv and [print(f"    {x - last:6.2f} {m}") for x, m in sorted([*TL, *((x, "     DID " + m["step"]["text"][:80]) for x, m in EV if m["type"] == "step"), (done, 'finished')])]; steps = [x for x, m in EV if x > last - 5 and m["type"] == "step"]; steps = [x for x in steps if x > last] or steps
            c.last = c.history[0]["result"] if c.history else ""; steps and not mark == "=" and firsts.append(steps[0] - last); wholes.append(done - last); trace.append((t, W.log[k:], (question + " // " if mark == "=" else "") + c.last))
        if c.asking: c.answer(False); rest(5)
        won = bool(good(c)) and not slow; ok += won; won or bad.append(title); rows.append((title, firsts[0] if firsts else 9, sum(wholes), turns[0]))
        print(f"{'PASS' if won else 'FAIL'} {title:32} first {rows[-1][1]:5.2f}  done {rows[-1][2]:5.2f}  turns {turns[0]}" + (" too slow" if slow else ""), "" if won and not verbose else "".join(f"\n      {t!r} -> {str(l)[:300]} -> {r[:200]!r}" for t, l, r in trace), flush=True)
    med = lambda v: sorted(v)[len(v) // 2]
    print(json.dumps({"ok": ok, "of": len(rows), "rows": rows, "bad": bad})); print(f"{ok}/{len(rows)} right | first action, median {med([r[1] for r in rows]):.2f} s | done, median {med([r[2] for r in rows]):.2f} s, all together {sum(r[2] for r in rows):.1f} s | {time.time() - began:.0f} s | wrong: {bad}", flush=True); c.close(); os._exit(0)
