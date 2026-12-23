"""The Python side of cargo run --release -p dive-words --example bench: microseconds per call on the same sentences."""
import json, os, sys, time
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
import intent, plain, repair, wake

with open(os.path.join(ROOT, "crates", "words", "tests", "golden", "texts.json"), encoding="utf-8") as f:
    TEXTS = [r["t"] for r in json.load(f)]
TEXTS = [t for t in TEXTS if t.isascii() and 8 <= len(t) < 120 and "\n" not in t][:1000]


def lasts(t):  # Python raises on a sentence or two, see tests/golden/words.py
    try:
        repair.mend(t)
        return True
    except IndexError:
        return False
WORDS = [t.split() for t in TEXTS]


def run(name, f, over=TEXTS):
    for x in over:
        f(x)
    t = time.perf_counter()
    for _ in range(5):
        for x in over:
            f(x)
    print(f"{name:14} {(time.perf_counter() - t) * 2e5 / len(over):8.2f} us")


run("wake::calls", wake.calls)
run("hailed", intent.hailed)
run("decide", intent.decide)
run("unfinished", intent.unfinished)
run("silence_needed", lambda t: intent.silence_needed(t, .5))
run("step_end", lambda w: intent.step_end(w, 0, 0), WORDS)
run("approval", intent.approval)
run("mend", repair.mend, [t for t in TEXTS if lasts(t)])
run("takes_back", repair.takes_back)
run("digits", plain.digits)
run("maybe", wake.maybe)
LONG = "open notepad and write the list, no wait, the other one, then send it to Dana " * 26
for name, f in (("long decide", intent.decide), ("long mend", repair.mend)):
    t = time.perf_counter()
    f(LONG)
    print(f"{name:14} {(time.perf_counter() - t) * 1e3:8.2f} ms")
