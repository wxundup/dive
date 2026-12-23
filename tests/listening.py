"""Held out: knowing when they are done, and dropping what they take back. Every sentence and name here is invented.
python listening.py                    both halves, in parts that each take under two minutes
python listening.py endings [part=1/4] [only=part of a name]    recorded Windows voices through the real speech models. No microphone.
python listening.py talk [part=1/3] [only=...] [-v]             whole conversations: real Core and Haiku, the simulated desktop of coherence.py
DIVE=folder tests another version, such as DIVE=bench/before15."""
import collections, json, os, re, subprocess, sys, tempfile, threading, time, urllib.parse, wave
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
DIVE = os.path.abspath(os.path.join(ROOT, os.environ.get("DIVE") or "."))
os.environ["DIVE"] = DIVE; sys.path.insert(0, DIVE); sys.path.append(HERE)
import numpy as np
RATE, BLOCK = 16000, 512
PARTS = {"endings": 4, "talk": 3}
arg = lambda name, default="": next((a[len(name) + 1:] for a in sys.argv if a.startswith(name + "=")), default)


def share(cases):
    i, of = map(int, arg("part", "1/1").split("/"))
    return [c for c in cases if arg("only") in c[0]][i - 1::of]


# ---------------------------------------------------------------- endings
# (name, group, what they say: pieces of text with pauses in seconds between them, voice, what comes after)
def E(group, n, *parts, after="silence"):
    return (f"{group} {n}", group, list(parts), "David" if n % 2 else "Zira", after)


ENDINGS = [
 E("silence", 1, "Open the calculator and work out twelve times nine."), E("silence", 2, "Scroll down to the bottom of the page."),
 E("silence", 3, "Write the report is ready on a new page."), E("silence", 4, "Search for trains to the coast on Saturday morning."),
 E("voice", 1, "Open the folder with the holiday photos.", after="voice"), E("voice", 2, "Turn the volume down a little.", after="voice"),
 E("voice", 3, "Send a message to the team that lunch is at one.", after="voice"), E("voice", 4, "Close the tab about gardening.", after="voice"),
 E("music", 1, "Open the settings and switch on dark mode.", after="music"), E("music", 2, "Play the next song please.", after="music"),
 E("music", 3, "Make a new folder called invoices.", after="music"), E("music", 4, "Look up how long to boil an egg.", after="music"),
 E("pause", 1, "Set the home city to", 0.6, "Lisbon and save it."), E("pause", 2, "Open notepad and write", 0.9, "remember to water the plants."),
 E("pause", 3, "Search the web for a recipe with", 1.2, "lentils and tomatoes."), E("pause", 4, "Open the budget sheet", 1.0, "and add up the second column."),
 E("um", 1, "Open the chat with the design team", 0.5, "um."), E("um", 2, "Take a screenshot of this window", 0.7, "um."),
 E("um", 3, "Delete the second paragraph", 0.4, "uh."), E("um", 4, "Go back to the previous page", 0.6, "um."),
 E("short", 1, "Stop."), E("short", 2, "Yes."), E("short", 3, "Undo that."), E("short", 4, "Scroll up."),
 E("short", 5, "New tab."), E("short", 6, "No."),
]
# What somebody else in the room, a video or a game goes on saying. Few of these words occur in the commands.
OTHERS = [
 "So anyway my cousin finally bought that enormous green sofa, and it would not fit through the doorway, which was hilarious, because nobody had measured anything, and the neighbours came out to watch us carry it around the garden twice.",
 "Welcome back everyone, today our gardener explains why mountain goats rarely slip, how glaciers carved these valleys thousands of years ago, and what hungry visitors usually forget when they pack their bags for such a long hike.",
 "I told him yesterday that the meeting moved, but he never checks anything, so now everybody has been waiting downstairs while the coffee gets cold and somebody ate all of the biscuits again, honestly unbelievable.",
 "The dragon has awakened, brave traveller. Gather your companions, sharpen your sword, and cross the frozen river before nightfall, or the ancient kingdom will be lost forever to the shadows beneath the tower.",
]


def music(seconds, seed):
    """Chords with a beat: enough like a song for a level meter, with no words in it."""
    rng = np.random.default_rng(seed); n = int(seconds * RATE); t = np.arange(n) / RATE; out = np.zeros(n)
    chords = [(220, 277, 330), (196, 247, 294), (175, 220, 262), (247, 311, 370)]
    for k in range(int(seconds * 2) + 1):
        a, b = int(k * .5 * RATE), min(n, int((k + 1) * .5 * RATE))
        if a >= n: break
        env = np.exp(-3 * (t[a:b] - t[a]))
        for f in chords[(k // 2) % 4]:
            out[a:b] += env * sum(np.sin(2 * np.pi * f * h * t[a:b] + rng.random()) / h for h in (1, 2, 3))
        hit = rng.standard_normal(min(b - a, 900)); out[a:a + len(hit)] += 2.5 * hit * np.exp(-np.arange(len(hit)) / 180)
    return (out / np.sqrt((out ** 2).mean())).astype(np.float32)


def clips():
    """One recording for each piece and voice, made once."""
    lines = list(dict.fromkeys([p for c in ENDINGS for p in c[2] if isinstance(p, str)] + OTHERS))
    folder = os.path.join(tempfile.gettempdir(), "dive_listening_clips"); text = "\n".join(lines); done = folder + "/ready"
    if not os.path.exists(done) or open(done, encoding="utf-8").read() != text:
        os.makedirs(folder, exist_ok=True); open(folder + "/list.txt", "w", encoding="utf-8").write(text)
        subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(HERE, "say.ps1"), folder + "/list.txt", folder], check=True, creationflags=0x08000000)
        open(done, "w", encoding="utf-8").write(text)

    def load(line, voice):
        with wave.open(f"{folder}/{lines.index(line)}-{voice}.wav") as f:
            a = np.frombuffer(f.readframes(f.getnframes()), np.int16).astype(np.float32) / 32768
        loud = np.nonzero(abs(a) > .01)[0]
        return a[loud[0]: loud[-1] + 160]
    return load


def make(case, load):
    """(the audio, the sample where their last word ends, what they said, what the others said)"""
    name, group, parts, voice, after = case
    silence = lambda s: np.zeros(int(s * RATE), np.float32)
    own, said = [silence(.6)], []
    for p in parts:
        own.append(silence(p) if isinstance(p, float) else load(p, voice))
        isinstance(p, str) and said.append(p)
    a = np.concatenate(own)
    # the last word of the request: the "um" after it is not one
    last = len(a) - (len(own[-1]) + len(own[-2]) if group == "um" else 0)
    level = np.sqrt((np.concatenate(own[1:]) ** 2).mean())
    others = ""
    if after == "voice":
        others = OTHERS[int(name.split()[1]) - 1]
        b = load(others, "Zira" if voice == "David" else "David")
        b = b * (.3 * level / np.sqrt((b ** 2).mean()))  # about 10 dB under them
        while len(b) < 10 * RATE: b = np.concatenate([b, b])
        a = np.concatenate([a, silence(.35), b[:int(10 * RATE)], silence(3)])
    elif after == "music":
        a = np.concatenate([a, silence(10)])
        a = a + music(len(a) / RATE, int(name.split()[1]))[:len(a)] * .2 * level
        a = np.concatenate([a, silence(3)])
    else:
        a = np.concatenate([a, silence(4)])
    a = a + np.random.default_rng(1).standard_normal(len(a)).astype(np.float32) * .0004  # a room is never perfectly silent
    return a.astype(np.float32), last, " ".join(said), others


def words(text):
    text = str(text).lower().replace("’", "'")
    for d, w in (("12", "twelve"), ("9", "nine"), ("1", "one")):
        text = re.sub(rf"\b{d}\b", w, text)
    return [w.replace("'", "") for w in re.findall(r"[a-z0-9']+", text) if w not in ("um", "uh", "hmm", "mm")]


def judge_words(said, others, heard):
    """(whole, how many words of others got in)"""
    want, got = words(said), words(heard)
    missing = sum((collections.Counter(want) - collections.Counter(got)).values())
    extra = collections.Counter(got) - collections.Counter(want)
    foreign = sum(n for w, n in extra.items() if w in set(words(others))) if others else max(0, sum(extra.values()) - missing)
    whole = bool(got) and missing <= len(want) // 8 and want[-1] in got
    return whole, foreign


def endings():
    import ears as M
    M.sd.InputStream = lambda *a, **k: (_ for _ in ()).throw(AssertionError("the microphone stays closed"))
    models = os.path.join(ROOT, "models")  # an old copy has none of its own
    if not os.path.exists(M.VAD): M.VAD = os.path.join(models, "silero_vad.onnx")
    M.CAREFUL = [c if os.path.exists(c + "encoder.int8.onnx") else os.path.join(models, os.path.basename(os.path.normpath(c)), "") for c in M.CAREFUL]
    load = clips(); heard = []
    ears = M.Ears(on_heard=lambda text, forced: heard.append((time.time(), text)))
    for case in share(ENDINGS):
        audio, last, said, others = make(case, load)
        ears._reset(); getattr(ears.vad, "reset", lambda: None)(); heard.clear()
        start, got = time.time(), None
        for k in range(0, len(audio) - BLOCK + 1, BLOCK):  # in real time, each block when a microphone would have it
            time.sleep(max(0, start + (k + BLOCK) / RATE - time.time()))
            ears.process(audio[k:k + BLOCK])
            got = next((h for h in heard if h[1].strip()), None)
            if got: break
        secs = None if not got else got[0] - (start + last / RATE)
        text = got[1] if got else getattr(ears, "_text", "")
        whole, foreign = judge_words(said, others, text)
        row = {"name": case[0], "group": case[1], "secs": None if secs is None else round(secs, 2), "whole": whole, "foreign": foreign, "cut": secs is not None and secs < -.05}
        end = "never ended" if secs is None else f"cut off {-secs:.2f} s early" if row["cut"] else f"ended {secs:.2f} s after the last word"
        print(f"{case[0]:10} {case[3]:5} {end} | {'whole' if whole else 'NOT WHOLE'} | {foreign} foreign | {text!r}", flush=True)
        print("#row " + json.dumps(row), flush=True)
    os._exit(0)


def sum_endings(rows):
    for group in [*dict.fromkeys(c[1] for c in ENDINGS), "all"]:
        r = [x for x in rows if group in (x["group"], "all")]
        if not r: continue
        t = sorted(x["secs"] for x in r if x["secs"] is not None and not x["cut"])
        print(f"{group:8} {len(r):2} | whole {sum(x['whole'] for x in r):2} | cut off early {sum(x['cut'] for x in r)} | never ended {sum(x['secs'] is None for x in r)} | "
              f"foreign words {sum(x['foreign'] for x in r):3} | after the last word: " + (f"median {t[len(t) // 2]:.2f} s, slowest {t[-1]:.2f} s" if t else "no number"))


# ---------------------------------------------------------------- whole conversations
def talk():
    import coherence as K
    W, C = K.W, K.C
    f = lambda n: W.fields.get(n) or ""
    none_of = lambda *kinds: not any(x[0] in kinds for x in W.log)
    untouched = lambda: none_of("type", "url", "open") and not K.clicked() and not K.typed() and K.recipes()
    opened = lambda a: ("open", a) in W.log
    said = lambda: (K.typed() + " " + f("msg")).lower()
    sent = lambda: any(x == ("key", "enter") for x in W.log)
    three = "hey dive put Sam Okoro in the name and Oslo in the home city and Bergen in the work city"
    # (name, window in front, [what is heard], check). "~" a new breath. "+" said while the task runs. "|": the first step has time to run before the rest is said
    CASES = [
     ("before: called off", "firefox", ["hey dive open the calculator, actually never mind."], untouched),
     ("before: called off a long one", "discord", ["hey dive open the chat with mira and write I'm running late, you know what, don't do that."], lambda: not said().strip() and not K.clicked()),
     ("before: something else instead", "firefox", ["hey dive open the calculator, no wait, open notepad instead."], lambda: W.front == "notepad" and not opened("calculator")),
     ("before: a detail", "form", ["hey dive put Lisbon in the home city, sorry, Porto."], lambda: f("Home city") == "Porto"),
     ("before: only the last part", "form", ["hey dive set the home city to Rome and the work city to Milan, actually forget the work city."], lambda: f("Home city") == "Rome" and not f("Work city")),
     ("before: without punctuation", "files", ["hey dive um open the budget uh no scratch that open the team picture"], lambda: "team.jpg" in K.clicked() and "budget.xlsx" not in K.clicked()),
     ("after step: the text is off", "firefox", ["hey dive open the calculator, and then write hello | on a new page in notepad, no, scratch that."], lambda: not K.typed() and K.recipes()),
     ("after step: a detail", "form", ["hey dive put Oslo in the home city, and then put Bergen | in the work city, no wait, Turin."], lambda: (f("Home city"), f("Work city")) == ("Oslo", "Turin")),
     ("after step: not that one", "form", ["hey dive put Sam Okoro in the name, and then turn on | the newsletter, actually never mind the newsletter."], lambda: f("Name") == "Sam Okoro" and "Newsletter" not in K.clicked()),
     ("twice: a detail", "form", ["hey dive set the home city to Porto, no, Lisbon, no wait, Braga."], lambda: f("Home city") == "Braga"),
     ("twice: the words", "firefox", ["hey dive open notepad and on a new page write apples, sorry, bananas, no actually cherries."], lambda: re.fullmatch(r"cherries\W*", K.typed().strip()) and K.recipes()),
     ("twice: then nothing", "files", ["hey dive open the budget, no, the team picture, no, you know what, forget it."], lambda: not K.clicked()),
     ("new breath: scratch that", "form", ["hey dive set the work city to Bergen", "~scratch that"], lambda: not f("Work city")),
     ("new breath: never mind", "notepad", ["hey dive on a new page write see you on friday", "~actually never mind"], lambda: "friday" not in K.typed() and K.recipes()),
     ("new breath: by name", "form", ["hey dive set the home city to Porto", "hey dive forget what I said"], lambda: not f("Home city")),
     ("new breath: instead", "form", ["hey dive set the home city to Porto", "~wait no, put that in the work city instead"], lambda: f("Work city") == "Porto" and not f("Home city")),
     ("during: scratch that", "form", [three, "+scratch that"], lambda: not f("Work city")),
     ("during: leave one out", "form", [three, "+actually leave the work city alone"], lambda: f("Name") == "Sam Okoro" and f("Home city") == "Oslo" and not f("Work city")),
     ("dictated: the gap", "notepad", ["hey dive on a new page write never mind the gap"], lambda: re.search(r"never ?mind the gap", K.typed()) and K.recipes()),
     ("dictated: a message", "discord", ["hey dive in the chat with mira type scratch that, we are on for saturday, but don't send it."], lambda: re.search(r"scratch that.*on for saturday", f("msg"), re.I) and not sent()),
     ("dictated: found them", "notepad", ["hey dive start a new page and write actually never mind, I found my keys"], lambda: re.search(r"never ?mind,? i found my keys", K.typed()) and K.recipes()),
     ("dictated: a title", "firefox", ["hey dive search google for the song called forget what I said"], lambda: "forget what i said" in K.urls()),
     ("dictated: then taken back", "notepad", ["hey dive on a new page write wait for me, no, scratch that."], lambda: "wait for me" not in K.typed() and K.recipes()),
    ]
    EV = []
    c = C.Core(lambda m: EV.append((time.time(), m)), folder=tempfile.mkdtemp(prefix="dive_li_"), listen=False)
    a = c.agent; a.use("haiku", None); time.sleep(.2)
    if getattr(a, "_main", lambda: "")() == "haiku":
        limit = time.time() + 30
        while not getattr(a, "spare", None) and time.time() < limit: time.sleep(.05)
        getattr(a, "spare", None) and a.spare.warm.wait(30)
    c.ears = type("Ears", (), {"other": "", "listen": lambda s, on: None})()
    a.confirm = lambda reason, code="": False

    def rest():
        end = time.time() + 25; time.sleep(.02)
        while (c.running or getattr(c, "deciding", 0) or getattr(c, "carry", None) and time.time() < c.carry_until + .1) and time.time() < end: time.sleep(.01)

    def hear(text, running):
        """As the recogniser gives it: words as they come, a pause, then the sentence. Returns whether a step had run before the rest was said."""
        head = text.split("|")[0].split() if "|" in text else []
        text = " ".join(text.replace("|", " ").split()); text = text[0].upper() + text[1:]; sentence = text.split()
        c.scout_on.set(); c.view, c.view_at = a.eyes.look(), time.time(); before, ran = len(W.log), False
        if head:
            [c.on_partial(" ".join(sentence[:i]), False) for i in [*range(1, len(head), 2), len(head)]]
            end = time.time() + 8
            while len(W.log) <= before and time.time() < end: time.sleep(.02)
            ran = len(W.log) > before
        [c.on_partial(" ".join(sentence[:i]), False) for i in range(len(head) + 1, len(sentence) + 1, 3)]
        c.on_partial(text, False); c.on_pause(text, False); time.sleep(.35); c.on_heard(text, False)
        return ran

    for title, front, turns, good in share(CASES):
        W.reset(); W.open += [front] if front not in W.open else []; W.front = front; W.at = "doc" if front == "notepad" else ""
        a._drop(); a.small = None; a.recent, a.aside, a.missed, a.halted, a.guessed, a.careful = [], [], [], None, None, None
        c.window_until, c.question, c.named, c.heard_at, c.carry, c.history = 0, False, False, 0, None, []
        c.told, c.ended_at, c.aside = (), 0, False; getattr(c, "judge", None) and c.judge.forget(); EV.clear(); trace, ran = [], None
        W.slow = .5 if any(t[0] == "+" for t in turns) else 0
        try:
            for k, t in enumerate(turns):
                mark = t[0] if t[0] in "~+" else ""; t = t.lstrip("~+"); before, seen = len(W.log), len(c.history)
                r = hear(t, mark == "+"); ran = r if "|" in t else ran
                if k + 1 < len(turns) and turns[k + 1][0] == "+":
                    end = time.time() + 20
                    while len(W.log) <= before and time.time() < end: time.sleep(.01)
                else: rest()
                trace.append((t, W.log[before:], c.history[0]["result"] if len(c.history) > seen else None))
            rest(); won, why = bool(good()), ""
        except Exception as e:
            won, why = False, f" ({type(e).__name__}: {e})"
        note = "" if ran is None else " [the first step had run]" if ran else " [nothing ran before the end]"
        print(("PASS" if won else "FAIL"), title + note + why, "" if won and "-v" not in sys.argv else "|" + "".join(f"\n      {t!r} -> {l} -> {r!r}" for t, l, r in trace), flush=True)
        print("#row " + json.dumps({"name": title, "group": title.split(":")[0], "won": won}), flush=True)
    c.close(); os._exit(0)


def sum_talk(rows):
    for group in dict.fromkeys(x["group"] for x in rows):
        r = [x for x in rows if x["group"] == group]
        print(f"{group:11} {sum(x['won'] for x in r)}/{len(r)}")
    print(f"conversations right: {sum(x['won'] for x in rows)}/{len(rows)} | wrong: {[x['name'] for x in rows if not x['won']]}")


def everything(halves):
    """Each part in its own process, one after another, so only one has the speech models."""
    for half in halves:
        rows, broken = [], 0
        print(f"== {half}, {os.path.relpath(DIVE, ROOT)}", flush=True)
        for i in range(1, PARTS[half] + 1):
            p = subprocess.Popen([sys.executable, os.path.abspath(__file__), half, f"part={i}/{PARTS[half]}", *(a for a in sys.argv[1:] if a == "-v" or a.startswith("only="))],
                                 stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", env={**os.environ, "PYTHONIOENCODING": "utf-8"})
            began = time.time()
            for line in p.stdout:
                if line.startswith("#row "): rows.append(json.loads(line[5:]))
                else: print(line, end="", flush=True)
            p.wait(); broken += p.returncode != 0
            print(f"-- part {i} of {PARTS[half]} took {time.time() - began:.0f} s" + (f", exit {p.returncode}" if p.returncode else ""), flush=True)
        (sum_endings if half == "endings" else sum_talk)(rows)
        broken and print(f"{broken} part(s) stopped with an error: the totals leave their cases out")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    half = next((a for a in sys.argv[1:] if a in PARTS), "")
    if "part" in " ".join(sys.argv[1:]) and half: {"endings": endings, "talk": talk}[half]()
    else: everything([half] if half else list(PARTS))
