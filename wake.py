"""What the user says to call Dive: "Hey Dive" at first, and any words they pick after that.

A speech model writes an unusual word a little differently each time, so words are compared by how they sound. Spellings it was
taught (see Core.teach) always count.
"""
import difflib, re

DEFAULT = [{"say": "Hey Dive", "heard": []}]
MOST = 5  # phrases
GREET = r"(?:hey|hay|hi|ok|okay|yo|hello|a)"
_GREETED = re.compile(rf"^{GREET}[,.!]?\s+(?=\w)", re.I)
# Dive's own name, tuned by hand on many recordings: "Hi Dive" is nearly always written "High dive". Each spelling with what it takes to count:
# always, unless diving is meant; a request has to follow; or it may be a person, so the words after it tell.
_NOT_DIVE = r"(?!\W+(?:in|into|bars?|deep|deeper|down|under|below|right|head|headfirst|shops?|sites?|spots?|boats?|teams?|suits?|gear|trips?|instructors?|schools?|computers?|masters?|tours?|watch|watches|resorts?|lights?|times?|was|is|are|were|has|had|for|off|from|with|through|and|or|than|at|after|every|bomb|bombs|competition)\b)"
# "Hey Dive, in the chat with Mira type hello": a place first and what to do there after it. "Dive in the water" has no such word
_PLACE = r"(?=\W+(?:in|on|at|for|from|with|under|after|every)\s+(?!and\b|you\b|to\b)(?:[\w']+[\s,]+){1,7}?(?:open|close|play|pause|click|type|write|search|find|put|set|send|turn|scroll|select|choose|copy|paste|press|delete|remove|move|rename|create|make|add|show|read|tell|fill|clear|change|check|switch|mute|look|save)\b)"
_NAME = r"(?:sky[ -]?)?(?:dive|dyve|dives|diver|dive's|dives')"
_CALLS = [(re.compile(rf"\b(?:hey|hay|heya|hi|hiya|ok|okay|yo|hello)[\s,.!-]*{_NAME}\b(?:{_PLACE}|{_NOT_DIVE})", re.I), True),
          (re.compile(rf"(?<!the )(?<!a )(?<!first )(?<!her )(?<!his )(?<!my )(?<!that )\b(?:high|hide)[\s,.!-]*{_NAME}\b(?=\W*$)", re.I), True),
          (re.compile(rf"(?<!the )(?<!a )\b(?:high|hide)[\s,.!-]*{_NAME}\b", re.I), None),
          (re.compile(rf"^\W*(?:a|ay|eh|day|he|they|the|yeah|hate|had|her)[\s,.!-]+{_NAME}\b", re.I), None),
          (re.compile(rf"^\W*dive\b{_NOT_DIVE}(?=\W*(?:$|[,.!?:]))", re.I), True), (re.compile(rf"^\W*dive\b{_NOT_DIVE}", re.I), False), (re.compile(rf"^\W*{_NAME}\b", re.I), None),
          (re.compile(r"\b(?:hey|hay)[\s,]+(?:dave|five|die|drive|thive|di|dai|daive|dove|diva)\b(?=\W*$)", re.I), True),
          (re.compile(r"\b(?:hey|hay)[\s,]+(?:dave|five|die|drive|thive|di|dai|daive|dove|diva)\b", re.I), False),
          (re.compile(r"^\W*(?:ok|okay|hi|yo)[\s,]+(?:dave|five|die|drive|thive|di|dai|daive|dove|diva)\b", re.I), None)]
# Words that already mean something here, or turn up in every sentence.
TAKEN = set("""stop cancel wait pause no nope yes yeah yep sure okay ok please hey hi hello yo open close click type scroll search find go play send delete undo redo copy paste save
again continue next back the a an and or but so then it is that this these those what when where who why how you me my your i we they he she him her there here now just like not
do did does have has had was were are be been can could will would should of in on at to for with from by about out up down off all some one two three good really think know want get got""".split())


def words(text):
    return re.findall(r"[^\W_]+(?:['’][^\W_]+)*", text.lower())


def sound(text):
    """Roughly how it sounds: the consonants, with the ones that get mixed up counted as one."""
    t = re.sub(r"[^a-z]", "", text.lower())
    for a, b in (("tch", "j"), ("sch", "sk"), ("ph", "f"), ("ck", "k"), ("ch", "j"), ("sh", "j"), ("th", "t"), ("wh", "w"), ("gh", "g"), ("kn", "n"), ("wr", "r"), ("qu", "kw"), ("x", "ks"), ("dg", "j")):
        t = t.replace(a, b)
    t = re.sub(r"c(?=[eiy])", "s", t).translate(str.maketrans("czvbdgq", "ksfptkk"))
    t = t[:1].translate(str.maketrans("aeiouy", "aaaaaa")) + re.sub(r"[aeiouyhw]", "", t[1:])
    return re.sub(r"(.)\1+", r"\1", t)


def like(said, name):
    """0 to 1: how much what was heard is like the name."""
    a, b = re.sub(r"\W", "", said.lower()), re.sub(r"\W", "", name.lower())
    if a == b:
        return 1.0
    x, y = sound(a), sound(b)
    by_sound = difflib.SequenceMatcher(None, x, y, False).ratio() if x and y else 0
    return min(.99, .55 * by_sound + .45 * difflib.SequenceMatcher(None, a, b, False).ratio())


class Phrase:
    def __init__(self, say, heard=()):
        self.say = say
        self.greeted = bool(_GREETED.match(say))
        self.name = " ".join(words(_GREETED.sub("", say)))
        self.dive = self.name == "dive"
        self.many = len(self.name.split()) > 1  # several words in a row are hardly ever said by accident
        self.heard = {" ".join(words(_GREETED.sub("", h))) for h in heard} - {""}

    def fits(self, said, greeted):
        """Whether these words are the name. After "hey" a rougher likeness is enough."""
        if said == self.name or said in self.heard:
            return True
        short = len(self.name.replace(" ", "")) < 5
        return like(said, self.name) >= (.9 if short else .8 if greeted or self.many else .86)

    def at(self, tokens, i, greeted):
        """How many words from i on are the name, or 0. The model may split one word in two, or join two."""
        n = len(self.name.split())
        for size in sorted({n, n + 1, max(1, n - 1), *(len(h.split()) for h in self.heard)}, key=lambda s: (s != n, s)):
            if size > n and any(t[0] in self.name.split() for t in tokens[i:i + size]) and " ".join(t[0] for t in tokens[i:i + size]) not in self.heard:
                continue  # "my computer" is not a mishearing of "computer"
            if size and i + size <= len(tokens) and self.fits(" ".join(t[0] for t in tokens[i:i + size]), greeted):
                return size
        return 0


_phrases = [Phrase(**p) for p in DEFAULT]


def use(phrases):
    global _phrases
    _phrases = [Phrase(p["say"], p.get("heard") or ()) for p in phrases] or [Phrase(**p) for p in DEFAULT]


def phrases():
    return _phrases


def called():
    """What the user calls Dive, or None when it is just Dive."""
    return None if any(p.dive for p in _phrases) else _phrases[0].name


def problem(say, others=()):
    """Why this cannot be a wake phrase, or None."""
    say = " ".join(str(say).split())
    p = Phrase(say) if say else None
    if not p or not p.name:
        return "Type the words you want to say"
    if len(say) > 40 or len(p.name.split()) > 4:
        return "Use at most four words"
    if any(c.isdigit() for c in say):
        return "Write numbers as words"
    if len(p.name.replace(" ", "")) < 3:
        return "That is too short to hear reliably"
    if all(w in TAKEN for w in p.name.split()):
        return f"“{p.name.capitalize()}” comes up too often in normal talk. Pick a rarer word"
    if any(o.lower() == say.lower() for o in others):
        return "That phrase is already in the list"
    return None


def calls(text):
    """Every time the name was said, in order: (where it begins, where the words after it begin, what that is worth).

    True: the name alone is proof. False: an everyday word such as "computer" also begins ordinary sentences, so the words after it have to fit,
    see intent.hailed. None: it only counts before a request."""
    out = {}
    if any(p.dive for p in _phrases):
        for pattern, sure in _CALLS:
            for m in pattern.finditer(text):
                end = m.end() + len(re.match(r"[\s,.!?:;-]*", text[m.end():])[0])
                out.setdefault(end, (m.start(), end, sure))
    tokens = [(m[0].lower(), m.start(), m.end()) for m in re.finditer(r"[^\W_]+(?:['’][^\W_]+)*", text)]
    for p in _phrases:
        if p.dive and not p.heard:
            continue
        for i in range(len(tokens)):
            greeted = i > 0 and bool(re.fullmatch(GREET, tokens[i - 1][0], re.I)) and not re.search(r"[.?!]", text[tokens[i - 1][2]:tokens[i][1]])
            opens = i == 0 or (i == 1 and greeted) or bool(re.search(r"[.?!]\s*$", text[:tokens[i - 1 if greeted else i][1]]))
            if not (opens or greeted and tokens[i - 1][0] != "a" or p.many):
                continue
            size = p.at(tokens, i, greeted)
            if not size:
                continue
            end = tokens[i + size - 1][2]
            after = re.match(r"[\s,.!?:;]*", text[end:])
            sure = greeted or p.many or bool(re.search(r"[,.!?:;]", after[0])) or end + after.end() >= len(text)
            out.setdefault(end + after.end(), (tokens[i - 1 if greeted else i][1], end + after.end(), sure))
    return [out[k] for k in sorted(out)]


def aside(text):
    """The name at the end or in the middle, as in "open Notepad, Dive": (the words without it, whether a pause set it apart), or None."""
    names = "|".join(r"(?:sky ?)?dive" if p.dive else "|".join(re.escape(n) for n in (p.name, *p.heard)) for p in _phrases)
    if m := re.match(rf"^(.+?)([,.!?]?)\s+(?:{names})[\s,.!?]*$", text, re.I | re.S):
        return (m[1], True) if m[2] else None if _PART.search(m[1]) else (m[1], False)
    m = re.match(rf"^(.+?),\s*(?:{names})\s*,\s*(.+)$", text, re.I | re.S)
    return (f"{m[1]} {m[2]}", True) if m else None


_PART = re.compile(r"\b(?:a|an|the|to|of|for|my|your|our|his|her|this|that|first|next|last|best|deep|high|scuba|free|night|cave|sky|and|or|can|could|we|i|you|they|who|called|named|open|close|about)$", re.I)  # "learn to dive"


def maybe(text):
    """Does it sound somewhat like the name? Then it is worth hearing a second time, with the name as a hint."""
    if re.match(r"^\W*(?:hey|hay|hi|high|ok|okay|yo|hello|a|day)\b", text, re.I) or any(p.dive for p in _phrases) and re.search(r"dive\b", text, re.I):
        return True
    start = words(text)[:5]
    return any(re.match(r"dive\w*", " ".join(start)) if p.dive else any(like(" ".join(start[:n]), p.name) >= .5 for n in range(1, len(p.name.split()) + 2)) for p in _phrases)


def hints():
    """Names for the speech model to listen for. "Dive" needs none."""
    return [p.name.title() for p in _phrases if not p.dive]
