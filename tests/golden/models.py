"""Runs the Python functions of the models on invented inputs and writes what they give, for crates/models/tests/golden.rs.
    ../dive/.venv/Scripts/python tests/golden/models.py"""
import json, os, random, sys, time
sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
import keystore
keystore.load = lambda: "invented-key"  # the real one is never read
import chatgpt, claude, cloud, decide, nemotron
from screen import View

OUT = os.path.join(ROOT, "crates", "models", "tests", "golden")
os.makedirs(OUT, exist_ok=True)


def write(name, data):
    with open(os.path.join(OUT, name + ".json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
    print(name, len(data) if isinstance(data, list) else {k: len(v) for k, v in data.items()})


def tried(f, *a, **k):
    try:
        return {"ok": f(*a, **k)}
    except Exception as e:
        return {"error": type(e).__name__}


ELEMENTS = [("edit", "Name", 0, 0, 9, 9, "value='Bob'"), ("checkbox", "Dark mode", 0, 20, 9, 29, "on"), ("button", "Save draft", 0, 40, 9, 49),
            ("item", "Björk: Jóga", 0, 60, 9, 69), ("combobox", "Size", 0, 80, 9, 89, "value='Small'"), ("tab", "Inbox (3)", 0, 90, 9, 99),
            ("edit", "Message Maya", 0, 100, 9, 109), ("button", "Delete all", 0, 110, 9, 119), ("text", "Name", 20, 0, 29, 9), ("switch", "Wi-Fi", 0, 130, 9, 139, "off"),
            ("radio", "Large", 0, 140, 9, 149, ""), ("link", "Sign out", 0, 150, 9, 159), ("button", "Submit order", 0, 160, 9, 169), ("button", "Empty trash", 0, 170, 9, 179),
            ("listitem", "Report (final).docx", 0, 180, 9, 189), ("tabitem", "Settings - General", 0, 190, 9, 199), ("button", "", 0, 200, 9, 209), ("document", "Text Editor", 0, 210, 900, 800),
            ("button", "OK", 0, 220, 9, 229), ("button", "Add tag", 0, 230, 9, 239), ("item", "Ärger ½ ﬁle №5", 0, 240, 9, 249), ("edit", "Search products", 0, 250, 9, 259), ("item", "Name", 0, 260, 9, 269)]
TITLES = ["Profile", "", "Inbox (3) - Mail", "YouTube - Browser", "Wikipedia, the free encyclopedia", "Notizblöcke: Ünïcode"]


def view(title="Profile", size=(1568, 882), origin=(0, 0), scale=1, elements=ELEMENTS):
    return View("", size, origin, scale, title, 0, elements)


def view_json(v):
    return {"title": v.title, "size": v.size, "origin": v.origin, "scale": v.scale, "elements": [list(e) + [""] * (7 - len(e)) for e in v.elements]}


TEXTS = ["", " ", "a", "Name", "name", "NAME!!", "Björk: Jóga", "bjork joga", "Ärger ½ ﬁle №5", "  spaces   and\ttabs\n", "under_score__here", "東京タワー", "naïve café", "Zoë's “quoted” text – dash",
         "Dark mode (checkbox, on)", "Inbox", "Inbox (3)", "Inbx", "Save", "Save draft", "save it", "okay", "Delete all", "delet all", "Message Maya", "message", "Print", "Message Tomasz",
         "Settings", "General", "Report (final).docx", "report final docx", "Wi Fi", "wifi", "Sign out", "Submit", "Add a tag", "Text Editor", "Search", "Search product", "x" * 500, "Name\n", "Size (dropdown)\n", "(only brackets)"]
COMMANDS = ["", "x", "Save it", "Set the name to Eva", "Search Reddit for chairs", "search youtube for cats", "Search Wikipedia", "How many mails are there?", "what's the weather", "Hey, who's calling", "and if it rains",
            "if the download finishes, open it", "Maybe open Notepad", "Archive the mail from Maya", "Get rid of all this", "delete everything", "empty the bin", "throw it away", "wipe it", "set the name to", "set the name to Rome",
            "Submit the form", "confirm", "upload the file", "never mind", "forget about that", "scratch that", "what are you looking at", "draw a house", "click the top left corner", "do it three times", "rename these files",
            "open notepad", "open the calculator and type five", "please open the settings window for me now", "actually, the other one", "no wait", "write a note to Priya", "reply to Maya saying yes", "Ünïcode café naïve",
            "a,b", "okay so is it done", "OK what now", "Am I online?", "do not send it", "color of the icon", "colour", "on the right side", "look like this", "command called cleanup", "keep it", "done", "store the draft", "finish up"]
write("plain", [{"in": t, "out": nemotron.plain(t)} for t in TEXTS + COMMANDS])
write("words", [{"in": c, "beyond": nemotron.beyond(c), "hard": nemotron.hard(c), "talking": nemotron.hard(c, True), "code": cloud.writes_code(c), "site": nemotron.site(c)}
                for c in TEXTS + COMMANDS + ["https://www.Wikipedia.org/", "youtube.com", "http://github.com", "WWW.amazon.com/", "Write the reflex now.", "The reflex ran twice", "maps.google.com\n"]])
write("unasked", [{"name": n, "role": r, "command": c, "out": nemotron.unasked(n, r, c)} for n in ["Save draft", "OK", "Okay then", "Delete all", "Empty trash", "Clear", "Format disk", "Publish", "Finish", "Name", "Remove Björk", "Submit order"]
                  for r in ["button", "item"] for c in COMMANDS])
finds = []
for name in TEXTS:
    for roles in [(), ("edit", "document", "combobox"), ("checkbox", "switch", "radio"), ("combobox",)]:
        got = tried(nemotron.find, name, view(), roles)
        if "error" in got:
            try:
                nemotron.find(name, view(), roles)
            except ValueError as e:
                got = {"why": str(e)}
        finds.append({"name": name, "roles": roles, **got})
write("find", finds)
write("listing", [{"view": view_json(v), "out": nemotron.listing(v)} for v in [view(), view(elements=[]), view(elements=ELEMENTS[:3] * 2), view(elements=[("edit", "Q", 0, 0, 1, 1, "value='x' on")])]])

ONS = ["Name", "Dark mode", "Save draft", "bjork joga", "Size", "Inbox", "Message Maya", "Delete all", "Wi-Fi", "Large", "Sign out", "Submit order", "Empty trash", "Add tag", "Search products", "Text Editor", "Nope", "OK", "", 7, None]
MADE = []
for on in ONS:
    MADE += [[{"do": d, "on": on, "text": "New York", "to": "off", "option": "Large"}] for d in ("press", "click", "select", "fill", "search", "message", "set", "switch", "choose", "window")]
MADE += [
    [], [{"do": "done"}], [{"do": "look"}], [{"do": "hold"}], [{"do": "say", "text": "Three."}], [{"do": "say"}], [{"do": "say", "text": None}], [{"do": "say", "text": 3.5}], [{"do": "say", "text": True}], [{"do": "say", "text": [1, "a"]}],
    [{"do": "press"}], [{"do": "fill", "text": "x"}], [{"do": "set", "on": "Dark mode"}], [{"do": "choose", "on": "Size"}], [{"do": "choose", "on": "Name", "option": "x"}],
    [{"do": "press", "on": "Name", "double": True}], [{"do": "press", "on": "Name", "right": 1, "double": 0}], [{"do": "message", "on": "Message Maya", "text": "hi" * 60, "send": False}],
    [{"do": "message", "on": "Message Maya", "text": "hé “there” " * 12}], [{"do": "set", "on": "Dark mode", "to": "on"}], [{"do": "set", "on": "Dark mode", "to": True}], [{"do": "set", "on": "Wi-Fi", "to": "OFF"}],
    [{"do": "set", "on": "Dark mode", "to": "off"}, {"do": "set", "on": "Dark mode", "to": "off"}], [{"do": "press", "on": "Dark mode"}, {"do": "set", "on": "Dark mode", "to": "off"}],
    [{"do": "press", "on": "Size"}, {"do": "choose", "on": "Size", "option": "Large"}], [{"do": "search", "on": "Name", "text": "chairs"}],
    [{"do": "web", "site": "Reddit", "text": "blue chairs & tables"}], [{"do": "web", "site": "example.com", "text": "ü ö/?#"}], [{"do": "web", "site": "Some Shop", "text": ""}], [{"do": "web", "site": "https://www.github.com/", "text": "a+b"}], [{"do": "web"}], [{"do": "web", "site": "maps"}],
    [{"do": "go", "to": "wikipedia.org"}, {"do": "search", "on": "Name", "text": "black holes"}], [{"do": "go", "to": "github.com"}], [{"do": "go", "to": "youtube"}], [{"do": "go", "to": "youtube"}, {"do": "go", "to": "amazon.com"}, {"do": "search", "text": "x"}],
    [{"do": "go", "to": "youtube"}, {"do": "press", "on": "Name"}], [{"do": "go", "to": "youtube"}, {"do": "search"}], [{"do": "go"}], [{"do": "go", "to": "example.org"}, {"do": "search", "on": "Name", "text": "y"}],
    [{"do": "open", "app": "Notepad"}, {"do": "fill", "on": "Name", "text": "x"}], [{"do": "open", "app": "Notepad"}, {"do": "type", "text": "x"}], [{"do": "open"}], [{"do": "window", "title": "Profile"}], [{"do": "window", "title": "Inbox"}], [{"do": "window", "title": "Calculator"}, {"do": "press", "on": "Name"}], [{"do": "window"}],
    [{"do": "move", "title": "Mail", "screen": 2}], [{"do": "move", "title": "Mail", "screen": "2"}], [{"do": "move", "title": "Mail", "screen": 2.9}], [{"do": "move", "title": "Mail", "screen": "two"}], [{"do": "move", "title": "Mail", "screen": None}], [{"do": "move", "title": "Mail"}],
    [{"do": "key", "keys": "Ctrl+W"}], [{"do": "key"}], [{"do": "scroll", "to": "up"}], [{"do": "scroll"}], [{"do": "type", "text": "Grüße 👋"}], [{"do": "fly"}], [{}], [{"do": None}], [{"do": 5}], [{"do": "it's"}], [{"on": "Nope"}], [{"text": "é" * 100, "do": "press"}], [{"do": "press", "extra": {"a": [1.5, None, True]}}],
    [{"do": "press", "on": "Inbox"}, {"do": "press", "on": "Nope"}], [{"do": "press", "on": "Nope"}, {"do": "press", "on": "Name"}], [{"do": "press", "on": "Add tag"}, {"do": "fill", "on": "Add tag", "text": "Urgent"}],
    [{"do": "press", "on": "Text Editor"}, {"do": "fill", "on": "Text Editor", "text": "a"}], [{"do": "press", "on": "Inbox"}, {"do": "say", "text": "3"}], [{"do": "open", "app": "x"}, {"do": "say", "text": "y", "on": None}],
    [{"do": "fill", "on": "Name", "text": ""}], [{"do": "fill", "on": "Name", "text": "Rome"}], [{"do": "type", "text": "something made up"}], [{"do": "message", "on": "Message Maya", "text": "Rome"}]]
steps = []
rng = random.Random(7)
for i, actions in enumerate(MADE):
    mine = [""] + rng.sample(COMMANDS, 4) + ["x"]
    for command in mine:
        talking = rng.random() < .25
        title = rng.choice(TITLES)
        steps.append({"actions": actions, "command": command, "talking": talking, "title": title, "out": list(nemotron.steps([dict(a) for a in actions], view(title), command, talking))})
for command in COMMANDS:
    for actions in (MADE[-3], MADE[-2], [{"do": "press", "on": "Save draft"}], [{"do": "press", "on": "Delete all"}], [{"do": "search", "on": "Name", "text": "q"}]):
        for talking in (False, True):
            steps.append({"actions": actions, "command": command, "talking": talking, "title": "Profile", "out": list(nemotron.steps(actions, view(), command, talking))})
write("steps", steps)

# --- cloud
SMALL = [("button", "Delete all", 10, 10, 200, 60), ("button", "Save", 300, 10, 400, 60), ("button", "Open", 500, 10, 600, 60), ("text", "Delete", 700, 10, 800, 60)]
views = [view(elements=SMALL), view(size=(1024, 576), origin=(-1920, 40), scale=0.53333, elements=SMALL)]
ACTIONS = [{"a": "click", "x": 100, "y": 50}, {"a": "click", "x": "250", "y": "500.5"}, {"a": "click", "x": 1000, "y": 1000}, {"a": "click", "x": 70, "y": 40}, {"a": "click", "x": 220, "y": 40}, {"a": "click", "x": 350, "y": 40},
           {"a": "click", "id": 0}, {"a": "click", "id": "1"}, {"a": "click", "id": 2}, {"a": "click", "id": 99}, {"a": "click", "id": 1.0}, {"a": "click", "id": -1}, {"a": "double", "x": 1, "y": 2}, {"a": "doubleclick", "id": 0}, {"a": "double_click", "x": 3, "y": 4},
           {"a": "click", "x": None, "y": None}, {"a": "click", "x": 5}, {"a": "click", "x": "left", "y": 1}, {"a": "click", "x": [1], "y": 1}, {"a": "scroll", "x": 333, "y": 777, "dy": -3}, {"a": "drag", "x": 1, "y": 2, "x2": 999, "y2": 998},
           {"a": "drag", "path": [[1, 2], [500, 500, 9], [999, "3"]]}, {"a": "drag", "path": [[1]]}, {"a": "drag", "path": []}, {"a": "drag", "path": [1, 2]},
           {"a": "mark", "x": 10, "y": 20, "w": 30, "h": 40}, {"a": "draw", "dx": 10, "dy": 20, "size": 30, "points": [[1, 1], [1000, 1000]], "items": [{"x": 1, "y": 2, "w": 3, "points": [[5, 5]]}, "text", None], "add": [{"x2": 7, "y2": 8}], "edit": "no"},
           {"a": "board", "items": []}, {"a": "board", "items": [{"x": "a"}]}, {"a": "repeat", "do": [{"a": "click", "x": 100, "y": 100}, {"b": 1, "x": 100}, 5], "times": 3},
           {"a": "each", "of": [[100, 200], [300, 400]], "do": [{"a": "click"}]}, {"a": "each", "of": ["one", "two"], "do": [{"a": "type", "text": "{}"}]}, {"a": "each", "of": [], "do": []}, {"a": "each", "do": [{"a": "key"}]},
           {"a": "each", "of": [[1, 2], [3]], "do": []}, {"a": "repeat", "do": "x", "x": 500}, {"a": "reflex", "code": "click(500, 500)", "x": 3}, {"a": "type", "text": "hi"}, {"a": "key", "k": "enter"}, {"a": "done"}]
scaled = []
for v in views:
    for command in ["", "x", "delete it all", "Save it", "open it"]:
        for grid in (True, False):
            for a in ACTIONS:
                got = tried(lambda: list(cloud.scaled([json.loads(json.dumps(a))], v, command, grid)))
                if "ok" in got:
                    scaled.append({"view": view_json(v), "action": a, "command": command, "grid": grid, "out": got["ok"]})
scaled.append({"view": view_json(views[0]), "action": [a for a in ACTIONS if a != {"a": "click", "x": 5}], "command": "", "grid": True, "out": list(cloud.scaled([json.loads(json.dumps(a)) for a in ACTIONS if a != {"a": "click", "x": 5}], views[0], "", True))})
write("scaled", scaled)

# --- what is sent
LIST = "\nActive window: 'X'\nControls:\n- Secret"


def history(n, rng, pictures=True):
    out = []
    for i in range(n):
        if i % 2 == 0 or rng.random() < .15:
            m = {"role": "user", "content": f"Command: {rng.choice(COMMANDS)} #{i}" + (LIST if rng.random() < .7 else "") + ("\n(none readable)" if rng.random() < .1 else "")}
            if pictures:
                m["picture"] = rng.choice([None, "AAA", ["B1", "B2"], []])
        else:
            m = {"role": "assistant", "content": rng.choice(['{"a":"done"}', "Grüße\nzwei", "x\nActive window: keep"])}
        out.append(m)
    return out


def msgs(h):
    return [{"role": m["role"], "content": m["content"], "pictures": [m["picture"]] if isinstance(m.get("picture"), str) else m.get("picture") or []} for m in h]


bodies = []
rng = random.Random(3)
sent = []
for c in (nemotron.Nemotron, cloud.Cloud, chatgpt.ChatGPT):
    c._fetch = lambda self, body, q, over: sent.append(body)
    c._reply = lambda self, q, check, patience: patience


class On:
    on = True


nemotron.Nemotron.room = classmethod(lambda cls, keep=0: True)
for n in [0, 1, 2, 5, 9, 10, 11, 12, 16, 25]:
    for _ in range(3):
        past = history(n, rng)
        text = rng.choice(["Command: now" + LIST, "look\n(none readable)", "Write the reflex now. Please", "The reflex ran", "Grüße 👋"])
        pictures = rng.choice([[], ["CUR"], ["C1", "C2"]])
        think = rng.random() < .5
        for kind in ["nemotron", "chatgpt", *cloud.MODELS]:
            for tools in ([None, [{"type": "t"}]] if kind != "nemotron" else [None]):
                if kind == "nemotron":
                    b = nemotron.Nemotron("SYSTEM PROMPT")
                    before = [{"role": m["role"], "content": m["content"]} for m in past]
                    b.history = [dict(m) for m in before]
                    patience = b.ask(text, None, None, think)
                elif kind == "chatgpt":
                    b = chatgpt.ChatGPT(On(), "SYS " + cloud.PIXELS, "gpt-x-luna")
                    b.history, b.tools = [dict(m) for m in past], tools
                    before = past
                    patience = b.ask(text, pictures, None)
                else:
                    b = cloud.Cloud("SYS\n" + cloud.PIXELS + "\nmore", kind)
                    b.history, b.tools = [dict(m) for m in past], tools
                    before = past
                    patience = b.ask(text, pictures, None)
                b.reading.set()
                for _ in range(200):
                    if sent:
                        break
                    time.sleep(.005)
                bodies.append({"kind": kind, "history": msgs(before), "text": text, "pictures": pictures, "think": think, "tools": tools, "body": json.loads(sent.pop()), "patience": patience, "whole": b.whole})
write("bodies", bodies)

choose = []
for models in [[], [["gpt-x-astra", "A"]], [["gpt-x-astra", "A"], ["gpt-x-terra", "T"], ["gpt-x-luna", "L"]], [["b-terra", ""], ["a-terra", ""]]]:
    for wanted in [None, "", "gpt-x-astra", "gpt-x-luna", "gone", "gpt-9"]:
        choose.append({"models": models, "wanted": wanted, "out": chatgpt.choose(models, wanted)})
write("choose", choose)

p = chatgpt.ChatGPT.__new__(chatgpt.ChatGPT)
p.model = "gpt-x"
problems = [None, {}, "text", {"code": ""}, {"code": None}, {"code": "subscription_sharing_usage_limit_exceeded"}, {"code": "subscription_sharing_user_not_eligible"}, {"code": "subscription_sharing_unsupported_capability"},
            {"code": "subscription_sharing_unsupported_capability", "param": "reasoning.effort" * 8}, {"code": "model_not_found", "param": None}, {"code": "server_error"}, {"code": "é" * 90}, {"code": 17}, {"message": "no"}]
write("problem", [{"e": e, "status": s, "out": str(p._problem(e, s))} for e in problems for s in (0, 400, 401, 403, 429, 503)])

fast = []
for tier in claude.TIERS:
    for state in [None, "off", "on", "cooldown"]:
        for reason in [None, "", "free", "preference", "extra_usage_disabled", "usage_credits_off", "overage_disabled", "out_of_credits", "credit", "limit", "limited", "paid_plan", "evaluation", "network_error", "connect", "unknown", "not_first_party",
                       "provider", "disabled_by_env", "model_not_allowed", "sdk_opt_in_required", "pending", "admin", "managed_org", "a_reason_added_next_year", "x_" * 40]:
            for speed in [None, "fast", "standard", "other"]:
                claude._slow, before = "before", "before"
                claude._fast_news(tier, state, reason, speed)
                fast.append({"tier": tier, "state": state, "reason": reason, "speed": speed, "out": claude._slow})
write("fast", fast)

# --- decide
known = [{}, {"told": ["open my mail"], "since": 0.4}, {"told": ["a", "b", "c", "d" * 400], "running": True}, {"told": ["x"], "since": -3}, {"told": ["x"], "since": 2.5}, {"told": ["x"]},
         {"told": ["x"], "asked": "Which one?" * 60, "window": "Ünïcode " * 30, "call": True, "called": "computer", "everyday": True, "since": 3.5, "aside": True}, {"called": "Dive"}, {"called": ""}]
write("reading", [{"words": w, "known": k, "state": decide.reading(w, **k)[0]} for w in ["", "could you pause that", "Grüße 👋 " * 300] for k in known])
write("questions", {"reading": [decide.READING], "harm": [decide.HARM], "holds": [decide.HOLDS]})
write("gate", [{"command": c, "step": s, "window": w, "state": decide.gate(c, s, w)[0]} for c in ["see the total", "é" * 1500] for s in ["Click Continue", "x" * 4000] for w in ["", "Payment - Shop" * 20]])
write("holds", [{"condition": c, "title": t, "listing": l, "state": decide.holds(c, t, l)[0]} for c in ["the download is done", "ü" * 700] for t in ["Downloads", "T" * 300]
                for l in ["", "0 button 'Cancel'", "é" * 12000, "é" * 12001, "\n".join(f"{i} button 'Item {i}' 10,{i}" for i in range(2000))]])
answers = [None, {}, {"dive": .9}, {"level": ["deep", .2]}, {"level": ["careful", .54]}, {"level": ["quick", .1]}, {"level": ["deep", .55]}, {"took_back": ["all", .3]}, {"finished": .1, "quiet": .7, "harm": .8, "true": .9, "dive": 0.0}]
write("read", [{"answers": a, "out": list(decide.read(a)) if decide.read(a) else None, "harm": decide.harm(a), "true": decide.true(a)} for a in answers])
Q = {"dive": {"type": "noul"}, "level": {"type": "choice", "criteria": {"quick": "", "deep": ""}}}
replies = [{}, {"answers": None}, {"answers": {}}, {"answers": []}, {"answers": [1]}, {"answers": "x"}, {"answers": {"dive": {"noul": 1.7}, "level": {"choice": "deep", "probabilities": {"deep": .4}}}}, {"answers": {"dive": {"noul": "-2"}, "level": {"choice": "deep"}}},
           {"answers": {"dive": {"noul": True}, "level": {"choice": "deep", "confidence": .3, "probabilities": {}}}}, {"answers": {"dive": {"noul": "yes"}, "level": {"choice": 3}}}, {"answers": {"dive": None, "level": None}},
           {"answers": {"dive": {"refusal": "no"}, "level": {"refusal": "no"}}}, {"answers": {"dive": "x", "level": {"choice": "maybe"}}}, {"answers": {"level": {"choice": "quick", "probabilities": {"quick": None}}}}, {"answers": {"level": {"choice": "quick", "probabilities": {"deep": 1}, "confidence": None}}}]
out = []
for r in replies:
    got = tried(decide._answers, r, Q)
    out.append({"reply": r, "out": {k: list(v) if isinstance(v, tuple) else v for k, v in got["ok"].items()} if "ok" in got else None})
write("answers", out)

# --- addresses
from urllib.parse import quote_plus, urlencode, parse_qsl
strings = TEXTS + ["a b+c&d=e?f#g/h%i", "100%", "~_.-", "€ 😀", "\x00\n"]
write("urls", [{"in": s, "quoted": quote_plus(s), "encoded": urlencode({"k k": s, "two": "2"}), "parsed": parse_qsl(s)} for s in strings + ["a=1&b=&c&d=%E2%82%AC&e=%zz&f=+x%2B&a=2&g=%", "code=abc%20def&state=x", "=v&k==v"]])
