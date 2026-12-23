"""Scores vision models on made-up screens: clicking what is described, reading, and using two screens. Dive's own instructions, no list of controls.
python eyes.py haiku model/id model/id ...      Paid models cost money; it stops at BUDGET dollars over all runs (tests/eyes_data/spent.json)."""
import base64, http.client, io, json, os, re, sys, threading, time
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.dirname(HERE)); D = HERE + "/eyes_data/"
from concurrent.futures import ThreadPoolExecutor
from PIL import Image
import cloud, keystore
from agent import SYSTEM, Haiku, lines_to_actions
BUDGET = .5
# Many models were trained on a grid of 1000 by 1000 rather than pixels. "+k" after a model asks for that.
GRID = SYSTEM.replace(cloud.PIXELS, cloud.GRID)
TRUTH = json.load(open(D + "truth.json")); PIC = {}
for n in TRUTH:
    b = io.BytesIO(); Image.open(D + n + ".png").convert("RGB").resize((1568, 882), Image.BILINEAR).save(b, "JPEG", quality=72); PIC[n] = base64.b64encode(b.getvalue()).decode()
CLICKS = [("draw", "Pick the eraser", "eraser"), ("draw", "Choose the text tool", "text-t"), ("draw", "Select the diamond shape tool", "diamond"), ("draw", "Take the hand tool", "hand"), ("draw", "Undo with the button on the screen", "undo"), ("draw", "Zoom in with the button", "zoom in"),
 ("draw", "Close the Weather tab with its x", "close Weather Oslo"), ("draw", "Close the Lifesteal tab with its x", "close Lifesteal"), ("draw", "Bookmark this with the star", "bookmark"), ("draw", "Click the box that is connected to the error, the one that shows 418", "box Error"), ("draw", "Click the orange box", "box Home"),
 ("call", "Hang up the call", "call phone-x"), ("call", "Click my microphone button in the call", "call microphone"), ("call", "Open the red server", "server DV"), ("call", "Click the person who is muted", "voice bigrye"), ("call", "Go to the help channel", "channel help"), ("call", "Click the green button on the stream", "stream button"),
 ("sheet", "Click the cell with the February repairs", "cell C11"), ("sheet", "Click cell F14", "cell F14"), ("sheet", "Click the March gifts amount", "cell D9"), ("sheet", "Open the Savings sheet", "sheet Savings"),
 ("shop", "Add the umbrella to the cart", "add Umbrella"), ("shop", "Put the desk lamp on my wishlist with its heart", "heart Desk lamp"), ("shop", "Add the cheapest product to the cart", "add Notebook")]
READS = [("call", "What does the headline on the stream say?", r"ship weather apps in a weekend"), ("call", "Until when is it free?", r"march 14"), ("call", "How many builders joined?", r"2,?481"), ("sheet", "What did I spend on food in March?", r"455"), ("sheet", "Which month had the highest travel cost?", r"feb"),
 ("shop", "Which product has the best rating?", r"wool socks"), ("draw", "What error number is on the board?", r"418"), ("shop", "What do the travel mug and the notebook cost together?", r"31")]
TWO = [("draw", "call", "Put in text what's in the center of the stream", r"ship weather apps"), ("draw", "sheet", "Write how much the rent was in March, from my budget", r"1,?250")]
def text(c, two=False):
    s = "Screens: 1 (main, 2560x1440), 2 (left of main, 2560x1440). You see screen 2. The second picture shows screen 1: read from it, coordinates belong to the first picture only.\n" if two else ""
    return f"Command: {c}\n{s}Active window: 'Window'\nOpen windows: ['Window']\nControls:\n(none readable, use the screenshot)"
LOW = ["thinkingmachines/inkling-2-small", "mistralai/mistral-5-flash", "z-ai/glm-5.3-flash", "meta/muse-ember-1.1"]  # these refuse to answer without reasoning
MIN = os.environ.get("MINIMAL", "").split(); lock = threading.Lock(); S = D + "spent.json"; spent = json.load(open(S)) if os.path.exists(S) else 0
def ask(model, pics, t):
    """(text, first word, whole, tokens out, provider)"""
    global spent
    if spent > BUDGET: raise RuntimeError("budget reached")
    m, _, opt = model.partition("@"); m, grid = m.removesuffix("+k"), m.endswith("+k")
    body = {"model": m, "stream": True, "max_tokens": 400, "temperature": 0, "usage": {"include": True}, "provider": {"data_collection": "deny", **({"only": [opt], "allow_fallbacks": False} if opt else {"sort": "latency"}), "max_price": {"prompt": .35, "completion": 2.6}},
            "messages": [{"role": "system", "content": GRID if grid else SYSTEM}, {"role": "user", "content": [{"type": "image_url", "image_url": {"url": "data:image/jpeg;base64," + p}} for p in pics] + [{"type": "text", "text": t}]}], "reasoning": {"effort": "minimal" if m in MIN else "low"} if m in LOW + MIN else {"enabled": False}}
    c = http.client.HTTPSConnection("openrouter.ai", timeout=20); c.connect(); at = time.time(); first = None; out = ""; use = {}; who = ""
    c.request("POST", "/api/v1/chat/completions", json.dumps(body), {"Authorization": "Bearer " + keystore.load(), "Content-Type": "application/json"}); r = c.getresponse()
    if r.status != 200: raise RuntimeError(f"{r.status} {r.read()[:170]}")
    for l in r:
        if l.startswith(b"data: {"):
            d = json.loads(l[6:]); who = d.get("provider") or who; use = d.get("usage") or use
            if d.get("error"): raise RuntimeError(str(d["error"])[:150])
            x = ((d.get("choices") or [{}])[0].get("delta") or {}).get("content")
            if x: first = first or time.time() - at; out += x
    with lock: spent += use.get("cost") or 0; json.dump(spent, open(S, "w"))
    return out, first or 0, time.time() - at, use.get("completion_tokens", 0), who
pool = []
def haiku(pics, t):
    b = Haiku(); b.warm.wait(30)
    try:
        img = [{"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": p}} for p in pics]; at = time.time(); b._send(img + [{"type": "text", "text": t}]); out = ""; first = None
        for x in b._reply(): first = first or time.time() - at; out += x
        return out, first or 0, time.time() - at, 0, "Claude Code"
    finally: b.close()
def run(model):
    if os.environ.get("CLICKS"): READS.clear(); TWO.clear()
    jobs = [("click", (s,), c, t) for s, c, t in CLICKS] + [("read", (s,), c, t) for s, c, t in READS] + [("two", (a, b), c, t) for a, b, c, t in TWO]
    def one(j):
        kind, ps, c, good = j; t = text(c, kind == "two"); pics = [PIC[p] for p in ps]
        for n in (0, 1):
            try: return j, haiku(pics, t) if model == "haiku" else ask(model, pics, t)
            except Exception as e:
                err = str(e)
                if "429" not in err: break
                time.sleep(2)
        return j, err
    with ThreadPoolExecutor(3 if model == "haiku" else 4) as p: got = list(p.map(one, jobs))
    ok = [g for g in got if not isinstance(g[1], str)]; errs = [g[1] for g in got if isinstance(g[1], str)]
    hits = {"raw": [], "1000": []}; miss = []; words = {"read": 0, "two": 0}
    for (kind, ps, c, good), (out, *_r) in ok:
        acts = list(lines_to_actions([out]))
        if kind == "click":
            a = next((a for a in acts if a["a"] == "click"), {}); box = [v * .784 for v in TRUTH[ps[0]][good]]
            try: x, y = float(a["x"]), float(a["y"])
            except Exception: x = y = -1
            for k, (px, py) in {"raw": (x, y), "1000": (x * 1.568, y * .882)}.items(): hits[k].append(box[0] - 2 <= px <= box[2] + 2 and box[1] - 2 <= py <= box[3] + 2)
            miss.append((c, out[:70]))
        else:
            said = " ".join(str(a.get("text", "")) for a in acts if a["a"] in (("say",) if kind == "read" else ("type",))).lower(); w = bool(re.search(good, said)); words[kind] += w
            if not w: miss.append((c, out[:160], "WRONG"))
    conv = max(hits, key=lambda k: sum(hits[k])); f = sorted(r[1] for _, r in ok) or [0]; w = sorted(r[2] for _, r in ok) or [0]
    tps = sorted(r[3] / max(.05, r[2] - r[1]) for _, r in ok if r[3] > 25) or [0]
    line = f"{model:44} clicks {sum(hits[conv])}/{len(CLICKS)} ({conv}) read {words['read']}/{len(READS)} two {words['two']}/2 | first {f[len(f)//2]:.2f}s whole {w[len(w)//2]:.2f}s slowest {w[-1]:.2f}s ~{tps[len(tps)//2]:.0f} tok/s | errors {len(errs)} {errs[:1]} | {sorted({r[4] for _, r in ok})}"
    detail = [f"     miss: {c} -> {o}" for (c, o, *z), h in zip([m for m in miss if len(m) == 2], hits[conv]) if not h] + [f"     wrong: {m[0]} -> {m[1]}" for m in miss if len(m) == 3]
    return line, detail
if __name__ == "__main__":
    with ThreadPoolExecutor(4) as p:
        for line, detail in p.map(run, sys.argv[1:]): print(line, *(detail if "-v" in os.environ.get("EYES", "") else []), sep="\n", flush=True)
    print(f"spent so far ${spent:.4f}")
