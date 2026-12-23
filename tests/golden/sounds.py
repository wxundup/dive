"""The recordings the ears are compared with. A case is a list of parts that follow each other: (file in bench/ or seconds of silence, gain). "under" lies below all of it."""
import json, os, wave
import numpy as np
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))


def wav(path):
    with wave.open(os.path.join(ROOT, path)) as f: return np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768


def line(parts):
    return np.concatenate([np.zeros(int(p[0] * 16000), np.float32) if not isinstance(p[0], str) else (wav(f"bench/say-{p[0]}.wav") * np.float32(p[1])).astype(np.float32) for p in parts])


def build(case):
    if "raw" in case: return np.fromfile(f"{case['folder']}/{case['raw']}.f32", np.float32)
    a = line(case["parts"])
    if "under" in case: b = line(case["under"])[:len(a)]; a[:len(b)] += b
    return a


S = lambda *parts: [[p, 1] if isinstance(p, (int, float, str)) else list(p) for p in parts]
FILES = ["after", "change", "chat", "danger", "del", "fill", "fix", "list", "long", "no", "stop", "story", "tab"]
CASES = [*({"name": n, "parts": S(n, 2.0)} for n in FILES),
         {"name": "names", "parts": S("fill", 2.0), "with": {"hints": ["Anna Smith", "Weekly Newsletter", "Notepad", "Lisbon"]}},
         {"name": "wrong names", "parts": S("fill", 2.0, "chat", 2.0), "with": {"hints": ["Hannah Smyth", "Weakly News Letter", "Dave Grohl"]}},
         {"name": "not for Dive", "parts": S("chat", 2.0, "story", 2.0), "with": {"worth": False}},
         {"name": "only with its name", "parts": S("chat", 1.0, "tab", 1.0, "no", 2.0), "with": {"worth_if": "dive"}},
         {"name": "key", "parts": S(.5, "change", 2.0), "with": {"hold": [[8, 170]]}},
         {"name": "key in silence", "parts": S(2.0), "with": {"hold": [[10, 30]]}},
         {"name": "key let go early", "parts": S("list", 2.0), "with": {"hold": [[20, 90]]}},
         {"name": "key twice", "parts": S("no", .3, "stop", 1.0, "tab", 1.5), "with": {"hold": [[0, 40], [60, 100]]}},
         {"name": "yes or no", "parts": S("no", 1.5, "stop", 1.5), "with": {"expecting": True}},
         {"name": "waits longer", "parts": S("tab", 1.0, "stop", 3.0), "with": {"wait": 1.5}},
         {"name": "waits shorter", "parts": S("fill", 2.0), "with": {"wait": .2}},
         {"name": "waits for nothing", "parts": S("list", 2.0), "with": {"wait": 0.0}},
         {"name": "on and on", "parts": S("fill", .25, "long", .3, "story", .2, "after", 2.0)},
         {"name": "somebody else after", "parts": S("tab", .35, ("chat", .2), ("story", .2), 2.0)},
         {"name": "somebody else at once", "parts": S("del", ("chat", .12), ("story", .12), 2.0)},
         {"name": "somebody a little quieter", "parts": S("fill", .2, ("story", .5), 2.0)},
         {"name": "near after far", "parts": S(("story", .08), .1, "tab", 2.0)},
         {"name": "near after far, may be them", "parts": S(("fill", .08), .1, "tab", 2.0)},
         {"name": "near after far, not them", "parts": S(("story", .08), .1, "tab", 2.0), "with": {"worth_if": "dive"}},
         {"name": "over a video", "parts": S(2.0, "fill", 3.0), "under": S(("story", .06), ("chat", .06), ("after", .06))},
         {"name": "goes on after a pause", "parts": S("tab", .5, "stop", .4, "fix", 2.0)},
         {"name": "loud then soft then loud", "parts": S("fix", .2, ("change", .15), .2, "tab", 2.0)},
         {"name": "very soft", "parts": S(("fill", .01), 2.0)},
         {"name": "silence", "parts": S(5.0)}]
