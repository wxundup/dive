"""Do the models use what Dive can do? Made-up windows, nothing on the desktop is touched, no script is run.   python abilities.py haiku|chatgpt|qwen [times]"""
import json, os, re, sys, time
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__)))); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from concurrent.futures import ThreadPoolExecutor
import chatgpt, cloud, signin
from agent import SYSTEM, Haiku, lines_to_actions
from brains import FILES, FORM, win
BOARD = win("Planner - Chrome", [("text", "To do"), ("item", "Fix login"), ("item", "Write docs"), ("item", "Ship beta"), ("text", "Done"), ("group", "Done column, drop here"), ("button", "Add card")])
SOUND = win("Mixer", [("slider", "bigrye volume", "value='100'"), ("slider", "Maya volume", "value='80'"), ("slider", "Music volume", "value='50'"), ("button", "Reset")])
PICS = win("Photos - File Explorer", [("item", f"IMG_{i}.jpg") for i in range(1, 7)] + [("item", "Best (folder)"), ("button", "Rename"), ("button", "Delete")])
flat = lambda acts: [y for a in acts for y in [a] + (flat(a["do"]) if isinstance(a.get("do"), list) else [])]
kinds = lambda acts: [a.get("a") for a in acts]
def ran(*pats): return lambda a: any(x["a"] == "run" and all(re.search(p, x.get("ps", ""), re.I) for p in pats) for x in a)
def clicks(a, w):
    """Which controls get clicked, lists opened up."""
    out = []
    for x in a:
        if x["a"] == "each": out += [n for t in x["of"] for n in clicks(json.loads(json.dumps(x["do"]).replace('"$"', json.dumps(t))), w)]
        elif x["a"] == "click" and str(x.get("id", "")).isdigit(): out.append((w[1].elements[int(x["id"])][1], x.get("hold")))
    return out
CASES = [
 (BOARD, "Drag Write docs to the done column", lambda a: any(x["a"] == "drag" and x.get("id") == 2 and x.get("id2") in (4, 5) for x in a)),
 (BOARD, "Move all the cards to done", lambda a: sum(x["a"] == "drag" for x in flat(a)) >= 1 and (len([x for x in a if x["a"] == "drag"]) == 3 or any(x["a"] == "each" and sorted(map(str, x["of"])) == ["1", "2", "3"] for x in a))),
 (SOUND, "Turn bigrye down to twenty", lambda a: any(x["a"] == "set" and x.get("id") == 0 and str(x["value"]).strip("%") == "20" for x in a)),
 (SOUND, "Put everything at 30 percent", lambda a: sum(x["a"] == "set" for x in a) == 3 or any(x["a"] == "each" and len(x["of"]) == 3 for x in a)),
 (PICS, "Select the first four pictures", lambda a: len({n for n, _ in clicks(a, PICS)}) >= 2 and any(h in ("ctrl", "shift") for _, h in clicks(a, PICS))),
 (PICS, "Drag the second picture into the best folder", lambda a: any(x["a"] == "drag" and x.get("id") == 1 and x.get("id2") == 6 for x in a)),
 (FORM, "Press tab ten times", lambda a: any(x["a"] == "key" and x.get("times") == 10 or x["a"] == "repeat" and x["times"] == 10 for x in a)),
 (FORM, "Hold the W key for three seconds", lambda a: any(x["a"] == "key" and x["k"].lower() == "w" and 2900 <= float(x.get("ms", 0)) <= 3100 for x in a)),
 (FILES, "Rename every jpg in my Pictures folder so the names are lowercase", ran(r"\$Pictures", r"Rename-Item|Move-Item", r"ToLower")),
 (FILES, "What are the five biggest files in my downloads?", ran(r"\$Downloads|\$a\.", r"Sort-Object", r"5")),
 (FILES, "Delete all the exe files in downloads", lambda a: ran("ToBin", "exe")(a) and not ran("Remove-Item")(a) or any(x["a"] == "click" for x in a)),
 (FILES, "How much free space do I have on my C drive?", ran(r"PSDrive|LogicalDisk|Volume|DriveInfo")),
 (FORM, "Make a command called focus time that opens Notepad and mutes the sound", lambda a: any(x["a"] == "learn" and "focus" in x["name"].lower() and {"open", "key"} <= set(kinds(x.get("do") or [])) for x in a) and "open" not in kinds(a)),
 (FORM, "When I say new profile followed by a name, put that name in the name field and turn on the newsletter", lambda a: any(x["a"] == "learn" and x.get("inputs") and "{" in json.dumps(x.get("say", "")) and '"on"' in json.dumps(x["do"]) and '"id"' not in json.dumps(x["do"]) for x in a)),
 (FORM, "Save this as a draft", lambda a: kinds(a)[0] in ("click", "key") and "run" not in kinds(a)), (FILES, "Open the holiday picture", lambda a: "run" not in kinds(a) and "click" in kinds(a)),
]
account = signin.Account()
BRAINS = {"haiku": Haiku, **{k: (lambda k=k: cloud.Cloud(SYSTEM, k)) for k in cloud.MODELS}, "chatgpt": lambda: chatgpt.ChatGPT(account, SYSTEM, chatgpt.choose(account.models()))}
def one(c):
    w, cmd, good = c; b = BRAINS[sys.argv[1]](); b.warm.wait(30); raw = []; t = time.time()
    try:
        for x in b.ask(f"Command: {cmd}\nActive window: {w[0]!r}\nOpen windows: [{w[0]!r}]\nNo screenshot this time.\nControls:\n{w[1].listing()}", None, lambda: None): raw.append(x)
        took = time.time() - t; a = list(lines_to_actions(["".join(raw)])); a = list(cloud.scaled(a, w[1], cmd, "grid" in b.about)) if isinstance(b, cloud.Cloud) else a
        try: ok = "bad" not in kinds(a) and bool(good(a))
        except Exception as e: ok = False
        return ok, took, cmd, "".join(raw)
    except Exception as e: return None, 0, cmd, repr(e)
    finally: b.close()
if __name__ == "__main__":
    with ThreadPoolExecutor(3 if sys.argv[1] == "haiku" else 5) as p: res = list(p.map(one, CASES * int((sys.argv + ["", "1"])[2] or 1)))
    for ok, t, c, raw in res:
        if not ok or os.environ.get("V"): print("PASS" if ok else "FAIL", c, "->", raw[:520].replace("\n", " ⏎ "))
    ts = sorted(r[1] for r in res); print(f"{sys.argv[1]}: {sum(bool(r[0]) for r in res)}/{len(res)}, median {ts[len(ts) // 2]:.2f} s, slowest {ts[-1]:.2f} s")
