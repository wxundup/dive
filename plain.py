"""Understands plain requests on this PC, without a model: at once, and the same way every time.

It only takes a sentence when every word of it is accounted for and every name in it is exactly one thing that is there: an installed app, an open window,
a control on the screen, a well-known site. Anything with a doubt in it goes to the model, which sees the screen.
"""
import re, urllib.parse

from intent import STEP

ONES = {w: i for i, w in enumerate("zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen".split())}
TENS = {w: 10 * i for i, w in enumerate("twenty thirty forty fifty sixty seventy eighty ninety".split(), 2)}
BIG = {"hundred": 100, "thousand": 1000, "million": 1000000}
NUMBER = "(?:" + "|".join([*ONES, *TENS, *BIG]) + ")"
SPOKEN = re.compile(rf"\b{NUMBER}(?:(?:[\s-]+(?:and[\s-]+)?|[\s-]+point[\s-]+|[\s-]+oh[\s-]+){NUMBER})*\b", re.I)


def _below_hundred(words):
    """(value, how many words) for "forty eight", "seven" or "twelve"."""
    if words[0] in TENS:
        return (TENS[words[0]] + ONES[words[1]], 2) if len(words) > 1 and 0 < ONES.get(words[1], 0) < 10 else (TENS[words[0]], 1)
    return (ONES[words[0]], 1) if words[0] in ONES else (None, 0)


def _whole(words):
    """The number these words make, or None when they are not one number."""
    if not words:
        return None
    first, n = _below_hundred(words)
    if first is not None and first >= 10 and n < len(words):  # said like a year: "twenty forty eight" is 2048
        rest = words[n + 1:] if words[n] == "oh" else words[n:]
        second, m = _below_hundred(rest) if rest else (None, 0)
        if second is not None and m == len(rest) and (second >= 10 or words[n] == "oh"):
            return first * 100 + second
    total = part = 0
    left, low = [w for w in words if w != "and"], 10 ** 9
    while left:
        value, n = _below_hundred(left)
        if value is not None:
            if part % 100:
                return None  # "three four" is two numbers
            part, left = part + value, left[n:]
        elif left[0] == "hundred" and 0 < part < 100:
            part, left = part * 100, left[1:]
        elif left[0] in BIG and left[0] != "hundred" and part and BIG[left[0]] < low:
            low = BIG[left[0]]
            total, part, left = total + part * low, 0, left[1:]
        else:
            return None
    return total + part


def digits(text):
    """The same words with the numbers as digits: "thirty seven times forty three point four" is "37 times 43.4". Small numbers on their own stay words."""
    def one(m):
        said, tail = m[0], ""
        words = re.split(r"[\s-]+", said.lower())
        whole, _, after = " ".join(words).partition(" point ")
        after = after.split()
        value = _whole(whole.split())
        if value is None or after and not all(w in ONES and ONES[w] < 10 for w in after):
            return said
        if after:
            tail = "." + "".join(str(ONES[w]) for w in after)
        return said if value < 10 and not after else f"{value}{tail}"
    return SPOKEN.sub(one, text)


POLITE = re.compile(r"^(?:(?:please|hey|okay|ok|so|now|just|uh|um|and|then|can you|could you|would you|will you|i want you to|i need you to|i'd like you to|go ahead and|let's|quickly)[, ]+)+", re.I)
ENDING = re.compile(r"(?:,? (?:please|for me|real quick|quickly|now|right now|thanks|thank you))+$", re.I)
DOUBT = re.compile(r"\b(?:this|that|it|its|these|those|them|they|here|there|one|ones|same|other|another|not|don't|actually|wait|no|mean|meant|uh|um|if|when|because|my|your|his|her|instead|sorry|again|every|all|or)\b", re.I)
SITES = {"wikipedia": "https://en.wikipedia.org", "google": "https://www.google.com", "github": "https://github.com", "reddit": "https://www.reddit.com", "gmail": "https://mail.google.com", "google maps": "https://www.google.com/maps",
         "google docs": "https://docs.google.com", "google drive": "https://drive.google.com", "excalidraw": "https://excalidraw.com", "tldraw": "https://www.tldraw.com", "stack overflow": "https://stackoverflow.com", "amazon": "https://www.amazon.com", "twitch": "https://www.twitch.tv"}
SEARCH = {"google": "https://www.google.com/search?q=", "the web": "https://www.google.com/search?q=", "the internet": "https://www.google.com/search?q=", "online": "https://www.google.com/search?q=",
          "wikipedia": "https://en.wikipedia.org/w/index.php?search=", "github": "https://github.com/search?q=", "reddit": "https://www.reddit.com/search/?q=", "amazon": "https://www.amazon.com/s?k="}
WHERE = "|".join(SEARCH)
OPERATORS = [(r"multiplied by|times", "*"), (r"divided by|over", "/"), (r"plus", "+"), (r"minus", "-")]
SUM = re.compile(r"(?:calculate|compute|work out|what's|what is|how much is|type in|type|enter)? ?((?:\d+(?:\.\d+)?)(?: [-+*/] \d+(?:\.\d+)?)+)$")


def split(text):
    """The parts of a request, cut before each new instruction: "open notepad and then open spotify"."""
    return [p for p in re.split(rf"[,.;]?\s+(?:and then|and also|after that|then|and)\s+(?={STEP})|[,.;]\s+(?={STEP})", text, flags=re.I) if p and p.strip()]


def plain(name):
    return re.sub(r"[\W_]+", " ", name).strip().lower()


def only(name, view, roles):
    """The number of the one control with exactly this name, or None."""
    hits = [i for i, e in enumerate(view.elements) if e[0] in roles and plain(e[1]) == plain(name)]
    return hits[0] if len(hits) == 1 else None


def sum_of(text):
    """"37 times 43.4" as "37*43.4", or None."""
    low = digits(text).lower().replace(",", "")
    low = re.sub(r"\b(" + "|".join(ONES) + r")\b", lambda m: str(ONES[m[0]]), low)
    for words, sign in OPERATORS:
        low = re.sub(rf"\s+(?:{words})\s+", f" {sign} ", low)
    m = SUM.match(low.strip(" ?."))
    return m[1].replace(" ", "") if m else None


def _one(part, hands, view, before):
    """The actions for one part, or None. before: what the parts before it came to."""
    c = ENDING.sub("", POLITE.sub("", part.strip(" ,.!?;")))
    low = c.lower()
    if expression := sum_of(c):
        if before and before[-1] == {"a": "open", "app": "calculator"}:
            return [{"a": "type", "text": expression + "\n"}]
        if before:
            return None
        value = eval(expression) if not re.search(r"/0+(?:\.0*)?(?![\d.])", expression) else None  # only digits and signs get here, see SUM
        return None if value is None else [{"a": "say", "text": f"{re.sub(r'([-+*/])', r' \1 ', expression).replace('*', '×').replace('/', '÷')} = {value:,.10g}"}]
    if m := re.match(rf"(?:google (?!maps|docs|drive)(?P<a>.+)|(?:search|look) (?:on |up |in |through )?(?P<on>{WHERE}) for (?P<b>.+)|(?:search(?: for)?|look up|find|look for) (?P<c>.+?) (?:on |in )?(?P<at>{WHERE}))$", low):
        what = c[m.start(m.lastgroup if m.lastgroup in ("a", "b") else "c"):m.end("a" if m["a"] else "b" if m["b"] else "c")]
        if DOUBT.search(what) or len(what.split()) > 12 or before:
            return None
        return [{"a": "url", "u": SEARCH[m["on"] or m["at"] or "google"] + urllib.parse.quote_plus(digits(what))}]
    if m := re.match(r"(?:open|launch|start|go to|pull up|bring up|take me to|switch to|go back to|show me)(?: up)?(?: the)? (.+?)(?: (?:website|site|app|page))?(?: in (?:a|the) (?:new tab|browser))?$", low):
        name = digits(m[1])
        opens = re.match(r"(?:open|launch|start|pull up|bring up)", low)
        if DOUBT.search(name):
            return None
        if opens and hands.find_app(name, strict=True) and " in a" not in low:
            return [{"a": "open", "app": name}]
        there = [h for h, t in hands.windows() if plain(name) in [plain(p) for p in re.split(r"\s[-|–—:•·]\s", t)]]
        if not opens and len(there) == 1:
            return [{"a": "focus", "title": next(t for h, t in hands.windows() if h == there[0])}]
        if name in SITES and not there and not low.startswith(("switch", "go back", "show")):
            return [{"a": "url", "u": SITES[name]}]
        return None
    if not view or before:
        return None  # what comes after another step may be about a different screen
    if m := re.match(r"(?:put|type|write|enter) (.+) (?:in|into|as|for)(?: the)? (.+?)(?: (?:field|box))?$", c, re.I):
        i = only(m[2], view, ("edit",))
        if i is not None and not DOUBT.search(m[1]) and len(m[1].split()) <= 5 and not re.search(r"\b(?:and|in|into)\b", m[1], re.I):
            return [{"a": "type", "id": i, "text": m[1], "clear": True}]
    if m := re.match(r"(?:turn|switch) (on|off)(?: the)? (.+)$|(?:turn|switch)(?: the)? (.+) (on|off)$|(check|tick|enable|uncheck|untick|disable)(?: the)? (.+)$", low):
        on = (m[1] or m[4]) == "on" if m[1] or m[4] else m[5] in ("check", "tick", "enable")
        i = only(m[2] or m[3] or m[6], view, ("checkbox",))
        if i is not None:
            state = view.elements[i][6].split() if len(view.elements[i]) > 6 else []
            if ("off" if on else "on") in state:
                return [{"a": "click", "id": i}]
    return None


def steps(text, hands, view=None):
    """All of the request as actions, or None when any part of it needs a closer look."""
    out = []
    for part in split(text):
        got = _one(part, hands, view, out)
        if not got:
            return None
        out += got
    return out or None


def open_ended(actions):
    """The words may go on, as in "google cheap flights ... to Lisbon", so a short pause is not the end yet."""
    return any(a["a"] == "type" or a["a"] == "url" and "=" in a["u"] for a in actions)
