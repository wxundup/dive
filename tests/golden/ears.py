"""What the Python ears do, written down for the Rust ones. No microphone.
ears.py small            features of the voice, loudness, spelling of hints
ears.py sounds           the recordings in bench/ through the real models: every callback in order
ears.py wide [folder]    the same for the sentences of tests/listening.py and what else lies in ../dive/bench. The sound goes to that folder, it is too big to keep"""
import json, os, sys, threading, time, wave
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(HERE)); OUT = os.path.join(ROOT, "crates", "ears", "tests", "golden")
DIVE = os.environ.get("DIVE_HOME") or os.path.join(os.path.dirname(ROOT), "dive")
sys.path[:0] = [ROOT, os.path.join(ROOT, "tests")]
import numpy as np
import ears, turn
from sounds import CASES, build, wav
M = os.path.join(DIVE, "models")
ears.MODEL, ears.VAD, ears.TURN = os.path.join(M, "nemotron-speech-streaming-en-0.6b", ""), os.path.join(M, "silero_vad.onnx"), os.path.join(M, "smart-turn-v3.2-cpu.onnx")
ears.CAREFUL = [os.path.join(M, f"parakeet-tdt-0.6b-{v}", "") for v in ("v3", "v2")]
turn.Turn.__init__.__defaults__ = (ears.TURN,)
ears.sd.InputStream = lambda *a, **k: (_ for _ in ()).throw(AssertionError("the microphone stays closed"))
save = lambda name, data: json.dump(data, open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n"), ensure_ascii=False, separators=(",", ":"))


def small():
    r = np.random.default_rng(5); t = turn.Turn(ears.TURN); got = []
    for name, from_, upto, gain in (("fill", 0, None, 1), ("fill", 0, 40000, 1), ("long", 0, None, 1), ("story", 5000, 30000, .1), ("no", 0, None, 1), ("stop", 0, 9000, 3), ("chat", 100, 90100, .01), ("chat", 0, 1, 1), ("chat", 0, 0, 1)):
        a = (wav(f"bench/say-{name}.wav")[from_:upto] * np.float32(gain)).astype(np.float32); f = turn.features(a)
        rows = [0, 1, 17, 40, 79]; cols = list(range(0, 800, 37)) + [799]
        got.append({"file": f"say-{name}", "from": from_, "upto": upto, "gain": gain, "spots": f[np.ix_(rows, cols)].round(6).astype(float).tolist(), "sums": f.sum(1).astype(float).tolist(), "done": t.finished(a)})
    blocks = [wav("bench/say-chat.wav")[i * 512:(i + 1) * 512] for i in range(0, 120, 3)] + [np.zeros(512, np.float32), np.full(512, 1, np.float32)]
    nan = float("nan"); lists = [[], [nan], [-20.], [-20., nan, -30.], *(list(np.where(r.random(n) < .3, nan, r.uniform(-60, -5, n))) for n in (2, 3, 5, 6, 11, 16, 25, 38, 62, 160))]
    known = {"open", "file", "the", "home", "page"}
    names = ["Open File", "Anna Smith", "anna smith", "ANNA  SMITH", "Notepad", "abc", "abcd", "a b c d", "a b c d e", "one two three four", "one two three four five", "Report 2024", "v2 draft", "Ünal Müller", "O'Brien", "naïve café", "", "   ", "...", "Weekly_newsletter (draft)", "x" * 32, "x" * 33, "The Home Page", "the home pages", "日本語 text here", "Save\tAs\nnew", "e-mail settings", "'''' ''''", "home", "Home Budget"]
    pairs = [("a b c", "a b c d"), ("", "x"), ("x", ""), ("a b c d e f", "a b c d e f g"), ("a b c d e", "a b c d e f"), ("", ""), ("a  b\tc", "a b c d e")]
    clean = lambda v: [None if x != x else float(x) for x in v]
    save("small.json", {"features": got, "loud": [{"block": [float(x) for x in b[:0]], "at": i * 3, "loud": ears.loudness(b)} for i, b in enumerate(blocks[:-2])], "zeros": ears.loudness(blocks[-2]), "ones": ears.loudness(blocks[-1]),
                        "levels": [{"loud": clean(l), "level": ears.level(l), "voiced": ears.voiced(l)} for l in lists],
                        "spell": [{"names": n, "known": sorted(k), "out": ears.spell(n, k)} for n, k in ((names, known), (names, set()), ([f"Name {chr(65 + i // 26)}{chr(97 + i % 26)}x" for i in range(200)], known), ([], known))],
                        "settle": [{"in": p, "out": ears.settle(*p)} for p in pairs]})


class Clock:
    """The time of the recording instead of the one on the wall, so that nothing depends on how fast this PC is."""
    at = 0.0
    def time(self): return self.at
    def __getattr__(self, n): return getattr(time, n)


judged = []  # (samples, how finished they sounded) in order. The model gives another answer when the sound differs by a millionth, see ears.rs


def play(e, case, audio):
    judged.clear(); log, levels, clock = [], [], ears.time; at = 0; o = case.get("with", {})
    note = lambda kind: lambda text, forced: log.append([at, kind, text, forced])
    e.on_partial, e.on_early = note("partial"), note("early")
    e.on_heard = lambda text, forced: log.append([at, "heard", text, forced, e.other, round(e.done, 6), e._again])
    e.on_pause = lambda text, forced: (log.append([at, "pause", text, forced, e.other, round(e.done, 6), e._again]), o.get("wait"))[1]
    e.on_level = lambda v: levels.append(v)
    e.worth = lambda text, forced: (log.append([at, "worth", text, forced]), o.get("worth", True) if "worth_if" not in o else o["worth_if"] in text.lower())[1]
    e.hints = lambda: (log.append([at, "hints"]), o.get("hints", []))[1]
    e.expecting = o.get("expecting", False); e.held = False; e._reset(); e.vad.reset(); e.other, e.done, e._again, e._ended, e._stuck = "", 0.0, False, 0.0, 0.0
    hold = o.get("hold", [])
    for at in range(len(audio) // 512):
        clock.at = 1000 + at * .032; e.held = any(a <= at < b for a, b in hold); e.process(audio[at * 512:at * 512 + 512])
    return {"name": case["name"], "blocks": len(audio) // 512, "level": round(float(np.mean(levels)), 6), "judged": list(judged), "log": log}


def main(cases):
    class Still:  # the loop for the microphone would end sentences behind the back of play()
        def __init__(self, *a, **k): pass
        def start(self): pass
    ears.time = Clock(); ears.threading = type("Threading", (), {"Thread": Still, "Event": threading.Event}); e = ears.Ears(); began = time.time(); out = []; judge = e.turn.finished
    def finished(a): v = judge(a); judged.append([len(a), v]); return v
    e.turn.finished = finished
    for c in cases:
        out.append(play(e, c, build(c))); heard = [l for l in out[-1]["log"] if l[1] == "heard"]
        print(f"{time.time() - began:5.0f} s  {c['name']}: {[h[2] for h in heard]}", flush=True)
    return out


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8"); which = sys.argv[1]
    if which == "small": small()
    elif which == "sounds": save("sounds.json", [{**c, **r} for c, r in zip(CASES, main(CASES))])
    else:
        import glob, listening
        folder = sys.argv[2]; os.makedirs(folder, exist_ok=True); load, cases = listening.clips(), []
        for c in listening.ENDINGS:
            cases.append({"name": c[0], "raw": c[0].replace(" ", "-")}); listening.make(c, load)[0].tofile(f"{folder}/{cases[-1]['raw']}.f32")
        for f in sorted(glob.glob(os.path.join(ROOT, "..", "dive", "bench", "*.wav"))):
            n = os.path.splitext(os.path.basename(f))[0]
            if n.startswith("say-"): continue
            with wave.open(f) as w: form = w.getframerate(), w.getnchannels(), w.getsampwidth()
            if form != (16000, 1, 2): print("left out", n, form); continue
            cases.append({"name": n, "raw": n}); np.concatenate([wav(f), np.zeros(32000, np.float32)]).tofile(f"{folder}/{n}.f32")
        for f in sorted(glob.glob(os.path.join(folder, "more", "*.f32"))): cases.append({"name": "more " + os.path.basename(f)[:-4], "raw": "more/" + os.path.basename(f)[:-4]})
        for c in cases: c["folder"] = folder
        i, of = map(int, (sys.argv[3] if len(sys.argv) > 3 else "1/1").split("/"))
        json.dump(main(cases[i - 1::of]), open(f"{folder}/log-{i}.json", "w", encoding="utf-8"), ensure_ascii=False)
    sys.stdout.flush(); os._exit(0)
