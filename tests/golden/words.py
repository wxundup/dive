"""What the Python word functions make of many invented sentences, for crates/words/tests/golden.rs to compare exactly.
python tests/golden/words.py     writes crates/words/tests/golden/*.json"""
import ast, glob, itertools, json, os, random, sys
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
sys.stdout.reconfigure(encoding="utf-8")
import intent, judge, persona, plain, repair, wake
from screen import View

OUT = os.path.join(ROOT, "crates", "words", "tests", "golden")
R = random.Random(7)


def from_tests():
    """Every sentence-like text in the Python tests."""
    out = []
    for f in sorted(glob.glob(os.path.join(ROOT, "tests", "*.py"))):
        for n in ast.walk(ast.parse(open(f, encoding="utf-8").read())):
            if isinstance(n, ast.Constant) and isinstance(n.value, str) and len(n.value) <= 300:
                v = n.value
                low = v.lower()
                if not any(x in low for x in ("youtube", "sk-", "bearer", "://api")):
                    out.append(v)
    return out


HARD = ["", " ", ".", "...", "?!", "-", "…", "a", "A", "ok\n", "stop\n", "yes\n", "open notepad\n", "Hey Dive, open Notepad\n", "go to wikipedia please\n", "what's 2 plus 2\n",
        "\topen  notepad\t", "open\u00a0notepad", "open\x1cnotepad", "OPEN NOTEPAD", "Öffne den Editor", "open café menu", "open cafe\u0301 menu", "हे डाइव", "open नोटपैड", "İstanbul open İt", "ıt ſtop Kelvin",
        "stop ſtop", "open 📁 files 🙂", "👨\u200d👩\u200d👧 open it", "what's 5² times 2", "½ of that", "what's ٣ plus ٤", "what's 007 plus 1", "what's 1,000 times 1,000,000", "what is 99999999999 times 99999999999",
        "what is 1 divided by 3", "what is 10 divided by 4", "1 plus 2 times 3 minus 4 divided by 5", "what is 0.1 plus 0.2", "what's 100000 times 100000", "divide five by zero", "what's five over zero", "what's 5 over 0.5",
        "what's zero minus zero point five", "what's 0 times 5 minus 0", "what's 123456789 times 1000", "what's 1 over 1000000", "what's 0.000001 times 3", "what's one million times one million",
        "Don’t do that", "yeah, that’s fine", "“never mind”", "\"scratch that\"", "(open notepad)", "no — wait — the other one", "open notepad; then close it", "no,no,no", "wait...what", "so... um... never mind...",
        "never mind never mind never mind", "and and and then then", "open " + "very " * 80 + "big file", "no " * 60, "um, " * 50 + "open notepad", "open notepad and " * 30 + "close it", "word " * 400,
        "x" * 500, "Hey " + "Dive " * 40, "I mean I mean I mean", "hey,Josh,open it now", "! no", "? never mind", "and then, never mind the last one", "never mind the second part", "my name is Ann, not Anne",
        "please stop", "no, the other one", "Dive.", "dive", "High dive.", "Hide dive, open Notepad", "A dive open Notepad", "the high dive", "Dive in the water", "Dive, in the chat with Mira type hello",
        "Hey Dive, in the chat with Mira type hello", "open Notepad, Dive", "open Notepad Dive", "I want to learn to dive", "can you, Dive, open it", "open Notepad. Dive", "write hey Dive in the box",
        "hey Dive open, hey Dive open Notepad", "open Notepad, hey Dive", "set it, hey Dive, hey Dive, to five", "Sky dive scroll down", "dive's open", "OK Dave", "hey five, what time is it",
        "Hello thive open the settings", "Skydive Open File Explorer"]

LEADS = ["", "and ", "so ", "um ", "okay ", "no ", "no, ", "oh ", "please ", "actually ", "wait, ", "can you ", "Hey Dive, ", "Dive, ", "hey Josh, ", "now ", "just ", "I ", "if it rains, ", "then "]
ACTS = ["open notepad", "close the tab", "play some jazz", "search for red pandas", "google otters", "go to wikipedia", "type hello", "write a list", "put Anna in the name field", "turn on the newsletter",
        "scroll down", "send it to Dana", "text Mira that I'm late", "delete the draft", "set the volume to five", "turn it up", "make it bigger", "rename the folder", "open the door", "call me later",
        "what time is it", "what does it say", "how are you", "the other one", "a bit lower", "again", "do it", "go ahead", "yes", "no", "never mind", "scratch that", "cancel that", "forget it",
        "stop", "wait", "hold on", "I have", "open the", "put", "it was fine", "send it", "don't send it", "that's wrong", "thank you", "Friday", "forget what I said", "disregard that", "I take that back",
        "skip that", "not that one", "the last one", "start over", "leave it", "don't bother", "on second thought", "my bad", "sorry", "I mean", "make that five", "or rather", "not Bergen", "instead",
        "thirty seven times forty three", "twelve plus one hundred and four", "calculate two thousand and twenty six minus nineteen eighty four", "open calculator", "open spotify", "go to spotify free",
        "switch to inbox", "open reports", "show me github", "take me to google maps in a new tab", "launch the calculator app", "look up glaciers on Wikipedia", "search amazon for socks",
        "google maps", "find cheap flights online", "enter Oslo into the home city box", "check the newsletter", "untick the newsletter", "switch newsletter off", "type yes as note", "open the reddit website"]
JOINS = [" ", ", ", ". ", " and ", " and then ", ", then ", " no wait ", ", no, ", " actually ", ", actually never mind, ", " scratch that ", ", I mean ", " or ", "... ", " um ", " sorry ", ", no, wait, ",
         " never mind the ", ", not ", ", forget the ", " oh ", " - ", "; ", ", wait, ", " you know what, ", " after that ", ", don't ", " hmm ", ", or rather ", ", make that ", " rather ", " wait ", " hang on "]
TAILS = ["", "", "", ".", "?", "!", ",", "...", " please", " for me", " thanks", " right now", " and", " the", " to", " um", " no wait", " actually", ", Dive", " Dive", " instead", " never mind",
         " part", " alone", " bit", " on the other site", " in the chat", " about cats", " like", ", you know"]
WORDS = sorted({w for s in ACTS + LEADS + JOINS for w in s.split()} | {"the", "a", "my", "that", "this", "it", "on", "off", "in", "into", "for", "seven", "point", "oh", "hundred", "million", "a.", "no.", "not", "it's", "i'm"})


def made(n):
    out = []
    for _ in range(n):
        kind = R.random()
        if kind < .75:
            s = R.choice(LEADS) + R.choice(ACTS)
            for _ in range(R.choice((0, 0, 1, 1, 1, 2, 3))):
                s += R.choice(JOINS) + R.choice(ACTS)
            s += R.choice(TAILS)
        else:
            s = ""
            for _ in range(R.randrange(1, 14)):
                s += R.choice(WORDS) + R.choice((" ", " ", " ", ", ", ". ", "? "))
            s = s.strip()
        if R.random() < .3:
            s = s[:1].upper() + s[1:]
        out.append(s)
    return out


repair_rows = []
sys.path.insert(0, os.path.join(ROOT, "tests"))
for f in ("test_repair.py",):
    tree = ast.parse(open(os.path.join(ROOT, "tests", f), encoding="utf-8").read())
    for n in tree.body:
        if isinstance(n, ast.Assign) and n.targets[0].id in ("OFF", "BARE", "LAST", "NEW", "FIX", "DICTATED", "ORDINARY"):
            repair_rows += [r if isinstance(r, str) else r[0] for r in ast.literal_eval(n.value)]

FOUND = list(dict.fromkeys(from_tests()))
TEXTS = list(dict.fromkeys(repair_rows + HARD + R.sample(FOUND, min(1700, len(FOUND))) + made(2200)))
# The same sentences with what two pattern engines read differently put in: marks, joiners, raised digits, dotted and dotless i, a last newline
ODD = ["\u0301", "\u200d", "\u00b2", "\u00bd", "\u0130", "\u0131", "\u017f", "\u212a", "\u203f", "\u093e", "\x1c", "\x85", "\u00a0", "\u3000", "\u2009", "\n", "\r\n", "\u2019", "\u24b6", "\u00df", "\u03a3", "\u0663", "_", "'", "\u2014"]


def spoiled(s):
    for _ in range(R.choice((1, 1, 1, 2, 3))):
        at = R.choice((R.randrange(len(s) + 1), len(s)))
        s = s[:at] + R.choice(ODD) + s[at:]
    if R.random() < .2:
        s = s.replace("i", R.choice(("\u0130", "\u0131", "I")))
    return s


TEXTS = list(dict.fromkeys(TEXTS + [spoiled(s) for s in R.sample([t for t in TEXTS if 0 < len(t) < 120], 1500)]))
skipped = []


def safe(f, *a, **k):
    try:
        return f(*a, **k)
    except Exception as e:  # Python fails on a few inputs; Rust goes on, see the report
        skipped.append((f.__name__, a, type(e).__name__))
        return "raised"


class Hands:
    def find_app(self, name, strict=False): return name if name in ("spotify", "notepad", "calculator") else None
    def windows(self): return [(1, "Inbox - Mozilla Firefox"), (2, "Spotify Free"), (3, "Reports - File Explorer"), (4, "Ménu — Café"), (5, "Notes | GitHub"), (6, "a: Spotify Free")]


ELEMENTS = [("edit", "Name", "value=''"), ("edit", "Home city", ""), ("checkbox", "Newsletter", "off"), ("button", "Save", ""), ("edit", "Note", ""), ("edit", "Note", ""), ("checkbox", "Dark mode", "on"), ("edit", "note", "")]
VIEW = View("", (1568, 882), (0, 0), 1, "Address book", 1, [(r, n, 0, 0, 9, 9, s) for r, n, s in ELEMENTS[:6]] + [("checkbox", "Dark mode", 0, 0, 9, 9, "on")])
PATTERNS = ["STOP", "CHANGE", "PLAINLY", "ADDS", "COMMAND", "QUESTION", "PEOPLE", "BY_HAND", "WEAK", "PADDING", "THINKING", "YES", "SHORT_YES", "NO", "DANGLING", "FIX", "FIX_COMING", "WAITS", "ASKS", "TOOK_BACK",
            "CALLS_OFF", "FREE", "OPENER", "LONE_VERB", "AND_VERB", "PHRASAL", "SUBJECT", "CORRECTING", "OVER", "HUMMING", "NAMED_OTHER"]
FULL = ["AGREES", "REFUSAL"]  # without ^, always used with match()


def marks(t):
    bits = ""
    for n in PATTERNS:
        p = getattr(intent, n)
        bits += "1" if (p.search(t) if n in ("PEOPLE", "BY_HAND", "DANGLING", "FIX_COMING", "TOOK_BACK", "CALLS_OFF", "AND_VERB", "PHRASAL", "CORRECTING", "OVER", "HUMMING") else p.match(t)) else "0"
    return bits + "".join("1" if getattr(intent, n).match(t) else "0" for n in FULL)


STATES = [{}, {"mode": "open"}, {"mode": "key"}, {"forced": True}, {"running": True}, {"asking": True, "running": True}, {"window": True}, {"window": True, "question": True}, {"mode": "key", "forced": True}, {"mode": "open", "running": True}]


def one(t, i):
    m = safe(repair.mend, t)
    words = t.split()
    start, pause = R.choice((0, 0, 0, 1, 2)), R.randrange(0, max(1, len(words)))
    done = [None, 0.0, .1, .15, .3, .5, .84, .85, .99]
    before = TEXTS[(i * 7 + 3) % len(TEXTS)][:80]
    states = [0, 1 + i % 9, 1 + (i // 9) % 9]
    steps = safe(plain.steps, t, Hands(), VIEW)
    return {
        "t": t,
        "marks": marks(t),
        "approval": intent.approval(t),
        "decide": [[s, list(safe(intent.decide, t, **STATES[s]))] for s in states],
        "hailed": list(intent.hailed(t)),
        "fits": intent.fits(t), "requests": intent.requests(t), "someone_else": safe(intent.someone_else, t),
        "instructs": intent.instructs(t), "clean": intent.clean(t), "dangles": intent.dangles(t), "loose": intent.loose(t), "unfinished": intent.unfinished(t),
        "interrupts": [before, intent.interrupts(t, before)],
        "silence": [done[i % len(done)], intent.silence_needed(t, done[i % len(done)])],
        "step_end": [start, pause, safe(intent.step_end, words, start, pause)],
        "mend": list(m) if m != "raised" else m,
        "takes_back": repair.takes_back(t),
        "note": repair.note(m) if m != "raised" else m,
        "follows": [before, (lambda f: list(f) if f else None)(safe(repair.follows, before, t))] if i % 2 == 0 or repair.CUE.match(t.strip()) else None,
        "digits": plain.digits(t), "split": plain.split(t), "plain": plain.plain(t), "sum_of": plain.sum_of(t),
        "steps": steps,
        "steps_no_view": safe(plain.steps, t, Hands()),
        "open_ended": plain.open_ended(steps) if isinstance(steps, list) else None,
        "plainer": persona.plainer(t), "awaits": persona.awaits(t), "opener": [i % 24, persona.opener(t, i % 24)],
        "reply": (lambda r: list(r) if r else None)(judge.reply(t)), "jplain": judge.plain(t), "verdict": judge.verdict(t),
    }


def dump(name, what):
    with open(os.path.join(OUT, name), "w", encoding="utf-8", newline="\n") as f:
        f.write("[\n" + ",\n".join(json.dumps(x, ensure_ascii=False, separators=(",", ":")) for x in what) + "\n]\n")
    print(name, len(what), os.path.getsize(os.path.join(OUT, name)) // 1024, "kB")


os.makedirs(OUT, exist_ok=True)
dump("texts.json", [one(t, i) for i, t in enumerate(TEXTS)])

# Other wake phrases
CONFIGS = [[("Hey Jarvis", [])], [("Assistant", [])], [("Invoking Computer", [])], [("Hey Dive", []), ("Zorblax", ["zor blacks", "so black"])], [("Computer", ["com pewter", "hey computa"])], [("Oi Max", [])],
           [("Hey Dive", ["die of", "Hey dai v"])], [("Ok Zoë", []), ("Jarvis", ["service"])], [("hey Mister O'Brien", [])], [("Hi there Nova Star", ["novastar"])], [("yo, İrem", [])]]
NAMES = ["Jarvis", "Jervis", "Jar vis", "Travis", "service", "assistant", "Assistant", "assist", "computer", "Computer", "com pewter", "computer science", "Zorblax", "zor blacks", "so black", "zorblacks", "invoking computer",
         "Max", "Macs", "die of", "Dive", "Dave", "Zoë", "Zoe", "O'Brien", "O’Brien", "mister o brien", "Nova Star", "novastar", "nova", "İrem", "Irem", "my computer"]
FRAMES = ["{}", "{}.", "Hey {}, open Notepad.", "{}, open Notepad", "Hey {} open Notepad", "OK {} scroll down", "So anyway. Hey {}, open Notepad", "open Notepad, {}", "open Notepad {}", "can you, {}, open it",
          "I told {} to open it", "The {} was good", "{} what does this say", "{} coaches get paid less", "okay so {}, open Notepad", "a {}", "the {} manager called", "Is that {}? {} stop", "hey {}, hey {} open Notepad",
          "write hey {} in the box", "{} {} stop", "I need a {} to open the door", "yeah {} never mind", "Hey Josh, open your {} real quick"]
wake_texts = list(dict.fromkeys([f.replace("{}", n) for f in FRAMES for n in NAMES] + TEXTS[:400]))
rows = []
for k, c in enumerate(CONFIGS):
    wake.use([{"say": s, "heard": h} for s, h in c])
    rows.append({"config": [{"say": s, "heard": h} for s, h in c], "called": wake.called(), "hints": wake.hints(), "phrases": [[p.say, p.greeted, p.name, p.dive, p.many, sorted(p.heard)] for p in wake.phrases()]})
    chosen = R.sample(wake_texts, 260) + [f.replace("{}", n) for f in FRAMES[:10] for s, h in c for n in [wake.Phrase(s).name, wake.Phrase(s).name.title(), *h]]
    for t in dict.fromkeys(chosen):
        a = wake.aside(t)
        rows.append({"t": t, "calls": wake.calls(t), "aside": list(a) if a else None, "maybe": wake.maybe(t), "hailed": list(intent.hailed(t)), "someone_else": safe(intent.someone_else, t),
                     "decide": list(safe(intent.decide, t)), "unfinished": intent.unfinished(t)})
wake.use(wake.DEFAULT)
dump("wake.json", rows)

every = list(dict.fromkeys(NAMES + [s for c in CONFIGS for s, _ in c] + HARD[:40] + ACTS + ["", " ", "stop", "Hey", "ok", "up", "yes", "one two three four five", "R2D2", "Hey go", "x²y", "①②③", "straße", "  spaced   out  ",
                             "a" * 41, "abcdefghij " * 4, "Hey Hey", "hey, jarvis!", "tch sch ph ck ch sh th wh gh kn wr qu x dg", "knight wrack Phone judge", "ccc gce cie cy vvbbddggqq", "aeiou yawh"]))
pairs = [(a, R.choice(every)) for a in every for _ in range(3)] + [(a, b) for a in NAMES for b in NAMES]
dump("sound.json", [{"t": t, "words": wake.words(t), "sound": wake.sound(t), "problem": wake.problem(t), "taken": wake.problem(t, ["hey jarvis", "Computer"])} for t in every]
     + [{"a": a, "b": b, "like": repr(wake.like(a, b))} for a, b in pairs])

# judge's questions
jr = []
for i in range(400):
    t = [TEXTS[R.randrange(len(TEXTS))] for _ in range(R.randrange(0, 6))]
    kw = dict(told=t, running=R.random() < .3, asked=R.choice(("", "", "Which one?", TEXTS[i])), window=R.choice(("", "Inbox", "x" * 100, "Ménu — Café\u00a0'\"\u2009\u3000\n" * 8, TEXTS[i * 3 % len(TEXTS)])),
              names=R.choice(([], ["Save"], ["It's", 'say "a"', "a\tb\\", "é\u200b\x7f"], [f"n{j}" for j in range(40)])), aside=R.random() < .3, call=R.random() < .3,
              since=R.choice((None, 0, -0.4, 0.5, 1.5, 2.5, 3.4999, 61.7)), called=R.choice((None, "", "jarvis", "o'brien")), everyday=R.random() < .4)
    w = TEXTS[(i * 11) % len(TEXTS)]
    code = R.choice(("", "print(1)\n", "é" * 3000))
    jr.append({"words": w, "c": kw, "question": judge.question(w, **kw), "code": code, "heard": TEXTS[i], "asked": judge.asked(kw["asked"], code, w, TEXTS[i], kw["call"])})
dump("judge.json", jr)
dump("texts_fixed.json", [{"PERSONA": persona.PERSONA, "WORKER": persona.WORKER, "PROMPT": judge.PROMPT, "ALLOWED": judge.ALLOWED, "STEP": intent.STEP}])
print(len(TEXTS), "sentences; Python raised on", len(skipped), sorted({(n, str(a)[:60], e) for n, a, e in skipped})[:12])
